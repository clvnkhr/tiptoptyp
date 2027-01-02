#import "host.h"
#import <sys/stat.h>
#import <sys/file.h>
#import <sys/fcntl.h>
#import <unistd.h>
#import <iconv.h>
#import <fts.h>

static NSString *fileStamp(NSString *path) {
    if (![path.stringByResolvingSymlinksInPath isEqual:path]) return @"";
    struct stat st;
    if (lstat(path.fileSystemRepresentation,&st)) return errno == ENOENT ? @"missing" : @"";
    if (!S_ISREG(st.st_mode)) return @"";
    return [NSString stringWithFormat:@"%d-%llu-%lld-%ld-%ld-%ld-%ld",st.st_dev,(unsigned long long)st.st_ino,
        st.st_size,st.st_mtimespec.tv_sec,st.st_mtimespec.tv_nsec,st.st_ctimespec.tv_sec,st.st_ctimespec.tv_nsec];
}

// An installation is identified by both its directory and the manifest
// the user saw. Never follow a replacement link or touch a different copy.
static NSString *packageStamp(NSString *folder) {
    struct stat st;
    if (!folder.isAbsolutePath || ![folder.stringByResolvingSymlinksInPath isEqual:folder] ||
        lstat(folder.fileSystemRepresentation,&st) || !S_ISDIR(st.st_mode)) return @"";
    NSString *file=fileStamp([folder stringByAppendingPathComponent:@"typst.toml"]);
    if (!file.length || [file isEqual:@"missing"]) return @"";
    return [NSString stringWithFormat:@"%d-%llu-%ld-%ld-%@",st.st_dev,(unsigned long long)st.st_ino,
        st.st_ctimespec.tv_sec,st.st_ctimespec.tv_nsec,file];
}

static NSString *readRegularText(int fd, size_t limit, BOOL singleLink) {
    if (fd<0) return @"";
    struct stat st;
    if (fstat(fd,&st) || !S_ISREG(st.st_mode) || (singleLink && st.st_nlink!=1) ||
        st.st_size<=0 || st.st_size>limit) { close(fd); return @""; }
    NSMutableData *bytes=[NSMutableData dataWithLength:st.st_size];
    size_t used=0;
    while (used<bytes.length) {
        ssize_t n=read(fd,(char *)bytes.mutableBytes+used,bytes.length-used);
        if (n<0 && errno==EINTR) continue;
        if (n<=0) break;
        used+=(size_t)n;
    }
    close(fd);
    if (used!=bytes.length || memchr(bytes.bytes,0,used)) return @"";
    return [[NSString alloc] initWithData:bytes encoding:NSUTF8StringEncoding] ?: @"";
}

static NSString *packageText(NSString *path, size_t limit) {
    if (!path.isAbsolutePath || ![path.stringByResolvingSymlinksInPath isEqual:path]) return @"";
    return readRegularText(open(path.fileSystemRepresentation,O_RDONLY|O_CLOEXEC|O_NONBLOCK|O_NOFOLLOW),limit,NO);
}

// A selected file can have been replaced since discovery. Walk beneath
// the original workspace, refusing links at every level and special files.
static NSString *contextText(NSString *root, NSString *relative) {
    if (!root.isAbsolutePath || [root isEqual:@"/"] || !relative.length || relative.isAbsolutePath ||
        ![root.stringByResolvingSymlinksInPath isEqual:root]) return @"";
    int fd=open(root.fileSystemRepresentation,O_RDONLY|O_DIRECTORY|O_NOFOLLOW|O_CLOEXEC);
    NSArray<NSString *> *parts=[relative componentsSeparatedByString:@"/"];
    for (NSUInteger i=0; fd>=0 && i<parts.count; ++i) {
        NSString *part=parts[i];
        const char *name=part.fileSystemRepresentation;
        if (!name || !*name || *name=='.' || strchr(name,'/')) { close(fd); return @""; }
        int flags=O_RDONLY|O_NONBLOCK|O_NOFOLLOW|O_CLOEXEC;
        int next=openat(fd,name,flags|(i+1<parts.count ? O_DIRECTORY : 0));
        close(fd);
        fd=next;
    }
    return readRegularText(fd,196608,YES);
}

static NSString *readText(NSString *path, NSStringEncoding encoding) {
    NSError *error;
    NSDictionary *attrs = [NSFileManager.defaultManager attributesOfItemAtPath:path error:&error];
    if (!attrs) return error.localizedDescription;
    if (![attrs[NSFileType] isEqual:NSFileTypeRegular] || attrs.fileSize > 128 * 1024 * 1024)
        return @"Select a regular file smaller than 128 MiB.";
    NSData *bytes = [NSData dataWithContentsOfFile:path options:0 error:&error];
    if (!bytes) return error.localizedDescription;
    NSString *text = [[NSString alloc] initWithData:bytes encoding:encoding];
    if (!text || [text rangeOfString:@"\0"].location != NSNotFound) return @"encoding";
    return [@"+" stringByAppendingString:text];
}

// A leading success byte distinguishes empty input from a failed read.
// The Blood menu retains these bytes until it is dismissed or accepted.
NSData *TTLegacyBytes(NSString *path) {
    if (!path.isAbsolutePath) return nil;
    int fd = open(path.fileSystemRepresentation,O_RDONLY|O_NONBLOCK|O_CLOEXEC);
    if (fd<0) return nil;
    struct stat st;
    if (fstat(fd,&st) || !S_ISREG(st.st_mode) || st.st_size<0 || st.st_size>128*1024*1024) {
        close(fd);
        return nil;
    }
    NSMutableData *data = [NSMutableData dataWithLength:(size_t)st.st_size+1];
    uint8_t *bytes = data.mutableBytes;
    bytes[0] = '+';
    size_t used=1;
    while (used<data.length) {
        ssize_t count = read(fd,bytes+used,data.length-used);
        if (count<0 && errno==EINTR) continue;
        if (count<=0) break;
        used+=count;
    }
    close(fd);
    return used==data.length ? data : nil;
}

NSData *TTLegacyText(NSString *encoding, const uint8_t *raw, size_t size) {
    if (!size || *raw!='+' || size>128*1024*1024+1) return nil;
    iconv_t cd = iconv_open("UTF-8",encoding.UTF8String);
    if (cd==(iconv_t)-1) return nil;
    // One conversion keeps the BOM-selected byte order and any shift state
    // intact. Restarting at an output boundary can silently swap UTF-16 words.
    size_t left = size-1;
    size_t space = MIN(3*left+8,128*1024*1024);
    NSMutableData *output = [NSMutableData dataWithLength:space+1];
    char *in = (char *)raw+1, *start=output.mutableBytes, *out=start+1;
    *start='+';
    size_t count=iconv(cd,&in,&left,&out,&space);
    iconv_close(cd);
    if (count!=0 || left || memchr(start,0,out-start)) return nil;
    output.length=out-start;
    return output;
}

static NSString *stageFile(NSString *tmp, NSData *data) {
    int fd = open(tmp.fileSystemRepresentation, O_CREAT | O_EXCL | O_WRONLY | O_CLOEXEC, 0600);
    if (fd < 0) return [NSString stringWithUTF8String:strerror(errno)];
    const uint8_t *bytes = data.bytes;
    NSUInteger offset = 0;
    while (offset < data.length) {
        ssize_t n = write(fd, bytes + offset, MIN(data.length - offset, 1048576));
        if (n == -1 && errno == EINTR) continue;
        if (n <= 0) break;
        offset += n;
    }
    BOOL ready = offset == data.length && fsync(fd) == 0;
    if (close(fd) || !ready) {
        unlink(tmp.fileSystemRepresentation);
        return @"Could not finish writing the temporary file.";
    }
    return nil;
}

// The ticket is only addressed on the main queue. A worker may be cancelled
// until it claims the atomic exchange. Never report cancellation past it.
typedef NS_ENUM(NSUInteger, TTWritePhase) { TTPreparing, TTInstalling, TTAborted };
@interface TTLocalWrite : NSObject
@property NSFileCoordinator *coordinator;
@property TTWritePhase phase;
@end
@implementation TTLocalWrite
@end

BOOL TTCancelWrite(TTContext *host, NSNumber *ticket) {
    TTLocalWrite *job=host.writes[ticket];
    if (!job) return NO;
    @synchronized(job) {
        if (job.phase!=TTPreparing) return NO;
        job.phase=TTAborted;
    }
    [job.coordinator cancel];
    return YES;
}

// Stage in the same directory. Compare the original bytes inside coordination,
// then atomically exchange with an existing file or exclusively install a new one.
static NSString *install(NSString *path, NSData *data, TTDict spec, TTLocalWrite *job) {
    if (!data || !path.isAbsolutePath) return @"Invalid save destination.";
    NSFileManager *fm = NSFileManager.defaultManager;
    NSString *dir = path.stringByDeletingLastPathComponent;
    NSString *tmp = [dir stringByAppendingPathComponent:[@".tiptoptyp-" stringByAppendingString:NSUUID.UUID.UUIDString]];
    NSString *stagingError = stageFile(tmp, data);
    if (stagingError) return stagingError;
    __block NSString *reply;
    NSError *error;
    NSURL *target = [NSURL fileURLWithPath:path];
    NSFileCoordinator *coordinator = job ? job.coordinator : [[NSFileCoordinator alloc] initWithFilePresenter:nil];
    if (job) @synchronized(job) {
        if (job.phase==TTAborted) { [fm removeItemAtPath:tmp error:nil]; return @"cancelled"; }
    }
    [coordinator coordinateWritingItemAtURL:target options:NSFileCoordinatorWritingForReplacing error:&error byAccessor:^(NSURL *url) {
        struct stat st;
        const char *dest = url.fileSystemRepresentation;
        BOOL exists = lstat(dest, &st) == 0;
        if ((exists && !S_ISREG(st.st_mode)) || (!exists && errno != ENOENT)) {
            reply = @"Cannot replace a symbolic link, directory, or inaccessible file.";
            return;
        }
        NSString *expected = [spec[@"expected"] isKindOfClass:NSString.class] ? spec[@"expected"] : nil;
        NSString *stamp = spec[@"stamp"];
        if (stamp.length && ![fileStamp(url.path) isEqual:stamp]) { reply = @"conflict"; return; }
        if (![spec[@"force"] boolValue]) {
            if ((expected != nil) != exists) { reply = @"conflict"; return; }
            if (exists && ![[NSData dataWithContentsOfURL:url] isEqualToData:[expected dataUsingEncoding:NSUTF8StringEncoding]]) {
                reply = @"conflict";
                return;
            }
        }
        if (exists && chmod(tmp.fileSystemRepresentation, st.st_mode & 0777) != 0) {
            reply = @"Could not preserve the file permissions.";
            return;
        }
        // A restore may proceed only after the previous bytes have their own
        // native revision. Ordinary saves remain available on unversioned disks.
        if (exists && [spec[@"recoverable"] boolValue]) {
            NSString *draft = [spec[@"draft"] isKindOfClass:NSString.class] ? spec[@"draft"] : nil;
            if (!expected || !fileStamp(url.path).length) { reply = @"conflict"; return; }
            NSArray *copies = draft && ![draft isEqual:expected] ? @[expected, draft] : @[expected];
            NSString *copy = [tmp stringByAppendingString:@"-previous"];
            for (NSString *text in copies) {
                reply = stageFile(copy, [text dataUsingEncoding:NSUTF8StringEncoding]);
                if (reply) return;
                NSError *failure;
                NSFileVersion *saved = [NSFileVersion addVersionOfItemAtURL:url
                    withContentsOfURL:[NSURL fileURLWithPath:copy] options:0 error:&failure];
                unlink(copy.fileSystemRepresentation);
                if (!saved) {
                    reply = failure.localizedDescription ?: @"Could not create a recoverable version.";
                    return;
                }
            }
            if (!fileStamp(url.path).length ||
                ![[NSData dataWithContentsOfURL:url] isEqualToData:[expected dataUsingEncoding:NSUTF8StringEncoding]]) {
                reply = @"conflict";
                return;
            }
        }
        if (job) @synchronized(job) {
            if (job.phase==TTAborted) { reply=@"cancelled";return; }
            job.phase=TTInstalling;
        }
        if (renamex_np(tmp.fileSystemRepresentation, dest, exists ? RENAME_SWAP : RENAME_EXCL)) {
            reply = [NSString stringWithUTF8String:strerror(errno)];
            return;
        }
        if (exists && [spec[@"version"] boolValue]) {
            [NSFileVersion addVersionOfItemAtURL:url withContentsOfURL:[NSURL fileURLWithPath:tmp] options:0 error:nil];
        }
        int folder = open(dir.fileSystemRepresentation, O_RDONLY | O_DIRECTORY | O_CLOEXEC);
        BOOL durable = folder >= 0 && fsync(folder) == 0;
        if (folder >= 0) close(folder);
        reply = durable ? @"ok" : @"uncertain";
    }];
    [fm removeItemAtPath:tmp error:nil];
    return reply ?: error.localizedDescription ?: @"File coordination failed.";
}

static NSString *commit(NSString *path, NSData *data, TTDict spec) {
    return install(path,data,spec,nil);
}

NSString *TTSubmitWrite(TTContext *host, TTDict request, NSString *body) {
    NSNumber *ticket=request[@"ticket"];
    TTDict spec=request[@"spec"];
    if (!host || !ticket.unsignedLongLongValue || host.writes[ticket] ||
        ![spec[@"path"] isAbsolutePath] || [spec[@"force"] boolValue]) return @"Invalid save request.";
    if (!host.writes) host.writes=[NSMutableDictionary dictionary];
    TTLocalWrite *job=[TTLocalWrite new];
    job.coordinator=[[NSFileCoordinator alloc] initWithFilePresenter:nil];
    host.writes[ticket]=job;
    __weak TTContext *target=host;
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED,0), ^{
        @autoreleasepool {
            NSData *bytes=[body dataUsingEncoding:NSUTF8StringEncoding];
            NSString *result=install(spec[@"path"],bytes,spec,job);
            dispatch_async(dispatch_get_main_queue(), ^{
                TTContext *current=target;
                if (current.writes[ticket]!=job) return;
                [current.writes removeObjectForKey:ticket];
                NSString *reply=job.phase==TTAborted ? @"cancelled" : result;
                TTEnqueue(current,@"disk.saved",reply,nil,NSMakeRange(0,0),ticket.unsignedLongLongValue);
            });
        }
    });
    return @"ok";
}

static NSString *readPreferences(NSString *path) {
    int fd = open(path.fileSystemRepresentation, O_RDONLY | O_CLOEXEC | O_NONBLOCK | O_NOFOLLOW);
    if (fd < 0) return errno == ENOENT ? @"missing" : @"Cannot open preferences.";
    const size_t limit = 16 * 1024 * 1024;
    struct stat st;
    if (fstat(fd, &st) || !S_ISREG(st.st_mode) || st.st_size > limit) {
        close(fd);
        return @"Expected a regular preferences file of at most 16 MiB.";
    }
    NSMutableData *bytes = [NSMutableData data];
    uint8_t buffer[65536];
    ssize_t n = 0;
    while (bytes.length <= limit) {
        n = read(fd, buffer, sizeof(buffer));
        if (n < 0 && errno == EINTR) continue;
        if (n <= 0) break;
        [bytes appendBytes:buffer length:n];
    }
    close(fd);
    if (n < 0 || bytes.length > limit) return @"Could not read preferences.";
    NSString *s = [[NSString alloc] initWithData:bytes encoding:NSUTF8StringEncoding];
    return s ? [@"+" stringByAppendingString:s] : @"Preferences require UTF-8.";
}

// ICU supplies Unicode case folding, capture expansion and zero-width progress.
// A timeout or excessive result set invalidates the entire operation.
static NSString *scan(NSString *text, TTDict spec) {
    NSString *needle = spec[@"query"];
    if (!needle.length) return @"[]";
    NSString *replacement = spec[@"replacement"];
    BOOL regex = [spec[@"regex"] boolValue];
    NSRegularExpressionOptions options = [spec[@"sensitive"] boolValue] ? 0 : NSRegularExpressionCaseInsensitive;
    if (!regex) options |= NSRegularExpressionIgnoreMetacharacters;
    NSError *error;
    NSRegularExpression *pattern = [NSRegularExpression regularExpressionWithPattern:needle options:options error:&error];
    if (!pattern) return [@"!" stringByAppendingString:error.localizedDescription ?: @"Invalid regular expression"];
    NSMutableArray *matches = [NSMutableArray array];
    __block NSString *failure = nil;
    __block NSUInteger size = 0;
    NSTimeInterval end = NSProcessInfo.processInfo.systemUptime + 0.22;
    [pattern enumerateMatchesInString:text options:NSMatchingReportProgress range:NSMakeRange(0, text.length)
        usingBlock:^(NSTextCheckingResult *hit, NSMatchingFlags flags, BOOL *stop) {
            if (flags & NSMatchingInternalError || NSProcessInfo.processInfo.systemUptime > end) {
                failure = @"Search took too long. Narrow the pattern.";
                *stop = YES;
                return;
            }
            if (!hit) return;
            if (matches.count >= 50000) {
                failure = @"More than 50,000 matches. Narrow the pattern.";
                *stop = YES;
                return;
            }
            NSString *insert = replacement;
            if (regex && replacement.length)
                insert = [pattern replacementStringForResult:hit inString:text offset:0 template:replacement];
            size += insert.length;
            if (size > 8*1024*1024) {
                failure = @"Replacement is too large.";
                *stop = YES;
                return;
            }
            [matches addObject:@{@"start":@(hit.range.location), @"end":@(NSMaxRange(hit.range)), @"text":insert ?: @""}];
        }];
    return failure ? [@"!" stringByAppendingString:failure] : TTJSON(matches);
}

static NSString *importTheme(NSString *path) {
    NSFileManager *fm = NSFileManager.defaultManager;
    NSDictionary *attrs = [fm attributesOfItemAtPath:path error:nil];
    if (![attrs[NSFileType] isEqual:NSFileTypeRegular] || attrs.fileSize > 4*1024*1024) return @"";
    NSData *bytes = [NSData dataWithContentsOfFile:path];
    if (!bytes) return @"";
    id value;
    if ([path.pathExtension.lowercaseString isEqual:@"tmtheme"])
        value = [NSPropertyListSerialization propertyListWithData:bytes options:0 format:nil error:nil];
    else value = [NSJSONSerialization JSONObjectWithData:bytes options:NSJSONReadingJSON5Allowed error:nil];
    return [value isKindOfClass:NSDictionary.class] && [NSJSONSerialization isValidJSONObject:value] ? TTJSON(value) : @"";
}

// Blood UI writes its private render target. Reserve an owner-only path first.
// The renderer writes only to a newly reserved file. Publish a complete PNG
// in the same directory, never following a user-supplied directory symlink.
static NSString *reservedPNG, *captureName;
static int captureFolder = -1;
// A nil label denotes the explicit, replaceable latest name.
static NSString *numberedLabel;
static unsigned long long captureSerial;
static NSString *nextCaptureName(void) {
    return [NSString stringWithFormat:@"%013llu-%04llu-%@.png",
        (unsigned long long)(NSDate.date.timeIntervalSince1970 * 1000),++captureSerial,numberedLabel];
}
static BOOL pngComponent(NSString *name) {
    NSCharacterSet *allowed = [NSCharacterSet characterSetWithCharactersInString:@"abcdefghijklmnopqrstuvwxyz0123456789-"];
    return name.length && [name rangeOfCharacterFromSet:allowed.invertedSet].location == NSNotFound;
}
static NSString *capturePath(TTDict spec, NSString *label) {
    NSString *folder = spec[@"directory"], *variant = spec[@"variant"];
    BOOL latest = [spec[@"latest"] boolValue];
    if (reservedPNG || ![spec[@"enabled"] boolValue] || !folder.length || folder.isAbsolutePath ||
        !pngComponent(label) || (latest && !pngComponent(variant))) return @"";
    NSString *dir = NSFileManager.defaultManager.currentDirectoryPath;
    int parent = open(".", O_RDONLY|O_DIRECTORY|O_CLOEXEC);
    if (parent < 0) return @"";
    for (NSString *part in [@[@".tiptoptyp"] arrayByAddingObjectsFromArray:[folder componentsSeparatedByString:@"/"]]) {
        if (!part.length || [part isEqual:@"."]) continue;
        const char *name = part.fileSystemRepresentation;
        if (!name || [part isEqual:@".."] || (mkdirat(parent,name,0700) && errno != EEXIST)) { close(parent); return @""; }
        int child = openat(parent,name,O_RDONLY|O_DIRECTORY|O_NOFOLLOW|O_CLOEXEC);
        close(parent);
        if (child < 0) return @"";
        struct stat st;
        if (fstat(child,&st) || st.st_uid != getuid()) { close(child); return @""; }
        parent = child;
        dir = [dir stringByAppendingPathComponent:part];
    }
    NSString *tmp = [NSString stringWithFormat:@".%@.partial", NSUUID.UUID.UUIDString];
    int fd = openat(parent,tmp.fileSystemRepresentation,O_CREAT|O_EXCL|O_WRONLY|O_CLOEXEC,0600);
    if (fd < 0) { close(parent); return @""; }
    close(fd);
    captureFolder = parent;
    reservedPNG = [dir stringByAppendingPathComponent:tmp];
    numberedLabel = latest ? nil : label;
    captureName = latest ? [NSString stringWithFormat:@"%@--%@.png",label,variant] : nextCaptureName();
    return reservedPNG;
}
static BOOL ownedPNG(int parent, const char *name, BOOL writing) {
    int fd = openat(parent,name,O_RDONLY|O_NOFOLLOW|O_NONBLOCK|O_CLOEXEC);
    if (fd < 0) return NO;
    struct stat st;
    unsigned char header[8];
    BOOL ok = !fstat(fd,&st) && st.st_uid==getuid() && st.st_nlink==1 && S_ISREG(st.st_mode) &&
        read(fd,header,8)==8 && !memcmp(header,"\x89PNG\r\n\x1a\n",8) && (!writing || !fchmod(fd,0600));
    close(fd);
    return ok;
}
static NSString *finishCapture(NSString *path, BOOL success) {
    if (!reservedPNG || ![path isEqual:reservedPNG]) return @"";
    const char *tmp = path.lastPathComponent.fileSystemRepresentation;
    const char *name = captureName.fileSystemRepresentation;
    NSString *result = @"";
    if (success && ownedPNG(captureFolder,tmp,YES)) {
        int status = renameatx_np(captureFolder,tmp,captureFolder,name,RENAME_EXCL);
        // Two CLI processes can reach the same label and serial in one
        // millisecond. Keep the completed image and retry only the exclusive
        // publication, without inspecting or overwriting the winning file.
        if (numberedLabel) {
            for (int retry = 0; status && errno == EEXIST && retry < 32; ++retry) {
                captureName = nextCaptureName();
                status = renameatx_np(captureFolder,tmp,captureFolder,captureName.fileSystemRepresentation,RENAME_EXCL);
            }
        } else if (status && errno == EEXIST && ownedPNG(captureFolder,name,NO)) {
            status = renameat(captureFolder,tmp,captureFolder,name);
        }
        if (!status) result = [path.stringByDeletingLastPathComponent stringByAppendingPathComponent:captureName];
    }
    if (!result.length) unlinkat(captureFolder,tmp,0);
    close(captureFolder);
    captureFolder = -1;
    reservedPNG = captureName = numberedLabel = nil;
    return result;
}

// Record directory entries without following symbolic links in the JRE.
// This runs only in the scanner or on the file work queue. Include names,
// inode identities and nanosecond timestamps, even for same-size edits.
static int entryOrder(const FTSENT **a, const FTSENT **b) {
    return strcmp((*a)->fts_name,(*b)->fts_name);
}
static TTDict resourceInfo(NSString *path) {
    if (!path.isAbsolutePath || ![path.stringByResolvingSymlinksInPath isEqual:path]) return nil;
    struct stat root;
    if (lstat(path.fileSystemRepresentation,&root) || (!S_ISREG(root.st_mode) && !S_ISDIR(root.st_mode))
        || root.st_uid!=getuid()) return nil;
    char *paths[] = {(char *)path.fileSystemRepresentation,NULL};
    FTS *tree=fts_open(paths,FTS_NOCHDIR|FTS_PHYSICAL|FTS_XDEV,entryOrder);
    if (!tree) return nil;
    NSMutableData *entries=[NSMutableData data];
    uint64_t total=0, count=0;
    BOOL ok=YES;
    while (ok) {
        errno=0;
        FTSENT *e=fts_read(tree);
        if (!e) { ok=!errno;break; }
        if (e->fts_info==FTS_DP) continue;
        if ((e->fts_info!=FTS_D && e->fts_info!=FTS_F && e->fts_info!=FTS_SL && e->fts_info!=FTS_SLNONE) ||
            e->fts_level>32 || ++count>100000 || entries.length>32*1024*1024) { ok=NO;break; }
        const struct stat *st=e->fts_statp;
        if (st->st_dev!=root.st_dev || st->st_uid!=getuid()) { ok=NO;break; }
        if (e->fts_info!=FTS_D) total+=st->st_size;
        int64_t meta[]={e->fts_pathlen,st->st_mode,st->st_dev,(int64_t)st->st_ino,st->st_size,
            st->st_mtimespec.tv_sec,st->st_mtimespec.tv_nsec,st->st_ctimespec.tv_sec,st->st_ctimespec.tv_nsec};
        [entries appendBytes:meta length:sizeof(meta)];
        [entries appendBytes:e->fts_path length:e->fts_pathlen];
    }
    if (fts_close(tree) || !ok) return nil;
    NSString *stamp=TTDataDigest(entries);
    if (!stamp.length) return nil;
    NSDate *when=[NSDate dateWithTimeIntervalSince1970:root.st_mtimespec.tv_sec];
    NSString *date=[NSDateFormatter localizedStringFromDate:when dateStyle:NSDateFormatterMediumStyle timeStyle:NSDateFormatterShortStyle];
    return @{@"stamp":stamp,@"bytes":@(total),@"date":date};
}

static BOOL resourceName(NSString *name,BOOL ltex) {
    NSString *pattern=ltex ? @"^ltex\\.[a-zA-Z0-9]{8}$" : @"^gh-[0-9]{1,6}\\.[0-9]{1,6}\\.[0-9]{1,6}$";
    return name.length && [name rangeOfString:pattern options:NSRegularExpressionSearch].length==name.length;
}

// Keep a shared lease on the current generation while Java uses it. The
// parent lease protects startup until an installation has a ready pointer.
NSFileHandle *TTResourceLease(NSArray<NSString *> *args) {
    NSString *root=TTHelpers();
    if (!root.isAbsolutePath || ![NSFileManager.defaultManager createDirectoryAtPath:root
            withIntermediateDirectories:YES attributes:@{NSFilePosixPermissions:@0700} error:nil]) return nil;
    if ([args[1] isEqual:@"serve"]) {
        NSString *marker=[root stringByAppendingPathComponent:@TT_LTEX_MARKER];
        NSString *name=[packageText(marker,64) stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet];
        if (resourceName(name,YES)) {
            NSString *folder=[root stringByAppendingPathComponent:name];
            if ([NSFileManager.defaultManager fileExistsAtPath:folder]) root=folder;
        }
    }
    int fd=open(root.fileSystemRepresentation,O_RDONLY|O_CLOEXEC|O_DIRECTORY|O_NOFOLLOW);
    if (fd<0) return nil;
    if (flock(fd,LOCK_SH|LOCK_NB)) { close(fd);return nil; }
    return [[NSFileHandle alloc] initWithFileDescriptor:fd closeOnDealloc:YES];
}

static NSString *trashResource(TTDict request,BOOL isolated) {
    NSFileManager *fm=NSFileManager.defaultManager;
    NSString *profile=request[@"profile"];
    TTDict item=request[@"item"];
    NSString *kind=item[@"kind"];
    BOOL ltex=[kind isEqual:@"Ltex"], lens=[kind isEqual:@"EditLens"];
    BOOL directory=ltex || lens;
    NSString *name=item[@"name"];
    NSString *root;
    if ([kind isEqual:@"Tool"]) {
        NSString *digest=name.pathExtension;
        name=name.stringByDeletingPathExtension;
        if (digest.length!=64 || [digest rangeOfCharacterFromSet:[NSCharacterSet characterSetWithCharactersInString:@"0123456789abcdef"].invertedSet].location!=NSNotFound ||
            ![@[@"typst",@"tinymist",@"tectonic",@"texlab",@"badness",@"tex-fmt",@"libpdfium.dylib"] containsObject:name]) return @"changed";
        root=[(isolated ? [profile stringByAppendingPathComponent:@"tools"] : TTToolCache()) stringByAppendingPathComponent:digest];
    } else {
        if (lens ? ![name isEqual:@"editlens-llama-3b-v1"] :
            ((!ltex && ![kind isEqual:@"GitHub"]) || !resourceName(name,ltex))) return @"changed";
        root=isolated ? [profile stringByAppendingPathComponent:directory ? @"helpers" : @"GitHub"]
            : directory ? TTHelpers() : TTGitHub(@"github.directory",nil,nil);
    }
    if (!root.isAbsolutePath || ![root.stringByResolvingSymlinksInPath isEqual:root] ||
        (isolated && (!profile.isAbsolutePath || [profile isEqual:@"/"]))) return @"changed";
    NSString *path=[root stringByAppendingPathComponent:name];
    if (![path isEqual:item[@"path"]]) return @"changed";
    int parent=open(root.fileSystemRepresentation,O_RDONLY|O_CLOEXEC|O_DIRECTORY|O_NOFOLLOW);
    if (parent<0) return @"changed";
    int target=-1;
    @try {
        if (flock(parent,LOCK_EX|LOCK_NB)) return @"busy";
        target=openat(parent,name.fileSystemRepresentation,O_RDONLY|O_NOFOLLOW|O_NONBLOCK|O_CLOEXEC|(directory ? O_DIRECTORY : 0));
        if (target<0) return @"changed";
        // A confirmed model removal retires its resident worker first.
        // Give that worker a bounded grace period on this file queue.
        for (int attempt=0;flock(target,LOCK_EX|LOCK_NB);attempt++) {
            if (!lens || errno!=EWOULDBLOCK || attempt>=50) return @"busy";
            usleep(20000);
        }
        if (lens && ![packageText([path stringByAppendingPathComponent:@"owner"],64) isEqual:@"tiptoptyp.editlens.v1"]) return @"changed";
        struct stat held,now;
        if (fstat(target,&held) || (directory ? !S_ISDIR(held.st_mode) : !S_ISREG(held.st_mode))) return @"changed";
        if (![resourceInfo(path)[@"stamp"] isEqual:item[@"stamp"]]) return @"changed";
        NSString *marker=[root stringByAppendingPathComponent:@TT_LTEX_MARKER];
        if (ltex && ![fileStamp(marker) isEqual:item[@"pointer"]]) return @"changed";
        if (fstatat(parent,name.fileSystemRepresentation,&now,AT_SYMLINK_NOFOLLOW) ||
            now.st_dev!=held.st_dev || now.st_ino!=held.st_ino) return @"changed";
        if (isolated) {
            NSString *save=[profile stringByAppendingPathComponent:[@"Removed-" stringByAppendingString:NSUUID.UUID.UUIDString]];
            if (![fm moveItemAtPath:path toPath:save error:nil]) return @"failed";
        } else if (![fm trashItemAtURL:[NSURL fileURLWithPath:path] resultingItemURL:nil error:nil]) return @"failed";
        if (ltex && [item[@"current"] boolValue] && [fileStamp(marker) isEqual:item[@"pointer"]] &&
            [packageText(marker,64) isEqual:[name stringByAppendingString:@"\n"]]) {
            if (unlinkat(parent,TT_LTEX_MARKER,0)) return @"pointer";
        }
        return @"ok";
    } @finally {
        if (target>=0) close(target);
        close(parent);
    }
}

void TTMoveResource(TTContext *host,TTDict spec) {
    BOOL isolated=TTIsolated();
    uint64_t token=[spec[@"token"] unsignedLongLongValue];
    __weak TTContext *owner=host;
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED,0), ^{
        @autoreleasepool {
            NSString *status=trashResource(spec,isolated);
            dispatch_async(dispatch_get_main_queue(), ^{
                TTEnqueue(owner,@"downloads.finished",status,nil,NSMakeRange(0,0),token);
            });
        }
    });
}

static NSString *buildTag(NSString *key) {
    NSString *tag = [NSBundle.mainBundle objectForInfoDictionaryKey:key];
    if (![tag isKindOfClass:NSString.class] || tag.length != 12) return @"";
    NSCharacterSet *hex = [NSCharacterSet characterSetWithCharactersInString:@"0123456789abcdef"];
    return [tag rangeOfCharacterFromSet:hex.invertedSet].location == NSNotFound ? tag : @"";
}

NSString *TTFile(NSString *op, TTDict spec, NSString *body) {
    if ([op isEqual:@"captureDefaults"]) {
        NSMutableDictionary *options = [NSMutableDictionary dictionary];
        NSDictionary *env = NSProcessInfo.processInfo.environment;
        for (NSString *key in @[@"SCREENSHOTS_ENABLED",@"SCREENSHOT_SUBDIR",@"SCREENSHOT_SETTLE_FRAMES",
              @"SCREENSHOT_SHORTCUT",@"SCREENSHOTS",@"SCREENSHOT_LATEST",@"SCREENSHOT_EXIT",
              @"SNAPSHOT_SCENE",@"THEME",@"THEME_INVERT",@"THEME_HUE_SHIFT"]) {
            options[key] = env[[@"TIPTOPTYP_UI_" stringByAppendingString:key]];
        }
        return TTJSON(options);
    }
    if ([op isEqual:@"finishCapture"]) return finishCapture(body,YES);
    if ([op isEqual:@"cancelCapture"]) return finishCapture(body,NO);
    if ([op isEqual:@"capturePath"]) return capturePath(spec,body);
    if ([op isEqual:@"importTheme"]) return importTheme(body);
    if ([op isEqual:@"findScan"]) return scan(body,spec);
    NSFileManager *fm = NSFileManager.defaultManager;
    if ([op isEqual:@"resourceInfo"]) return TTJSON(resourceInfo(body) ?: @{});
    if ([op isEqual:@"contextText"]) return contextText(spec[@"root"],body);
    if ([op isEqual:@"resourceText"]) return packageText(body,256) ?: @"";
    if ([op isEqual:@"packageHome"]) return TTIsolated() ? @"" : NSHomeDirectory().stringByResolvingSymlinksInPath;
    if ([op isEqual:@"packageManifest"]) return packageText([body stringByAppendingPathComponent:@"typst.toml"],1024*1024);
    if ([op isEqual:@"packageIndex"]) return packageText(body,32*1024*1024);
    if ([op isEqual:@"packageStamp"]) return packageStamp(body);
    if ([op isEqual:@"packageTrash"]) {
        NSString *stamp=spec[@"stamp"];
        if (!stamp.length || ![stamp isEqual:packageStamp(body)]) return @"changed";
        if (TTIsolated()) {
            NSString *base=spec[@"profile"];
            if (!base.isAbsolutePath || ![body hasPrefix:[base stringByAppendingString:@"/"]]) return @"failed";
            NSString *save=[base stringByAppendingPathComponent:[@"Removed-" stringByAppendingString:NSUUID.UUID.UUIDString]];
            return [fm moveItemAtPath:body toPath:save error:nil] ? @"ok" : @"failed";
        }
        return [fm trashItemAtURL:[NSURL fileURLWithPath:body] resultingItemURL:nil error:nil] ? @"ok" : @"failed";
    }
    if ([op isEqual:@"previewBuild"]) return buildTag(@"TTTPreviewBuild");
    if ([op isEqual:@"developmentBuild"]) return buildTag(@"TTTDevelopmentBuild");
    if ([op isEqual:@"profilePath"]) {
        // Locally signed preview bundles get a per-build sandbox project.
        // The installed app and ordinary CLI retain their original paths.
        NSString *tag = buildTag(@"TTTPreviewBuild");
        if (tag.length) {
            return [TTBase() stringByAppendingPathComponent:
                [NSString stringWithFormat:@".tiptoptyp/blood/preview-%@/profile/app.ron", tag]];
        }
        NSString *base = [fm URLsForDirectory:NSApplicationSupportDirectory inDomains:NSUserDomainMask].firstObject.path;
        return [base stringByAppendingPathComponent:@"tiptoptyp-Blood/app.ron"];
    }
    if ([op isEqual:@"preferences"]) return readPreferences(body);
    if ([op isEqual:@"gitIdentity"]) {
        struct stat st;
        if (lstat(body.fileSystemRepresentation,&st) || !S_ISDIR(st.st_mode)) return @"";
        return [NSString stringWithFormat:@"%d-%llu",st.st_dev,(unsigned long long)st.st_ino];
    }
    if ([op isEqual:@"fileStamp"]) return fileStamp(body);
    if ([op isEqual:@"gitStamps"]) {
        NSMutableDictionary *stamps = [NSMutableDictionary new];
        for (NSString *path in (NSArray *)spec) @autoreleasepool {
            stamps[path] = fileStamp([body stringByAppendingPathComponent:path]);
        }
        return TTJSON(stamps);
    }
    if ([op isEqual:@"gitLease"]) {
        // Held by the single-use Blood worker up to process exit. No lockfile
        // is left in the worktree even if the owning window cancels.
        int fd = open(body.fileSystemRepresentation,O_RDONLY|O_CLOEXEC|O_NOFOLLOW|O_DIRECTORY);
        if (fd < 0) return @"";
        if (flock(fd,LOCK_EX|LOCK_NB)) { close(fd); return @""; }
        return @"ok";
    }
    if ([op isEqual:@"gitRemove"]) {
        NSString *stamp = (NSString *)spec;
        if (!stamp.length || [stamp isEqual:@"missing"] || ![stamp isEqual:fileStamp(body)]) return @"";
        return !unlink(body.fileSystemRepresentation) ? @"ok" : @"";
    }
    if ([op isEqual:@"createProfile"]) {
        NSString *dir = body.stringByDeletingLastPathComponent;
        NSError *error;
        BOOL ok = [fm createDirectoryAtPath:dir withIntermediateDirectories:YES
            attributes:@{NSFilePosixPermissions:@0700} error:&error];
        return ok ? @"ok" : error.localizedDescription;
    }
    if ([op isEqual:@"path"]) {
        NSString *path = body.stringByExpandingTildeInPath;
        if (!path.isAbsolutePath) path = [fm.currentDirectoryPath stringByAppendingPathComponent:path];
        return path.stringByStandardizingPath.stringByResolvingSymlinksInPath;
    }
    if ([op isEqual:@"manual"]) {
        if (!body.isAbsolutePath) return @"";
        NSString *path = body.stringByResolvingSymlinksInPath;
        int fd = open(path.fileSystemRepresentation, O_RDONLY | O_CLOEXEC | O_NOFOLLOW | O_NONBLOCK);
        if (fd < 0) return @"";
        struct stat st;
        BOOL ok = !fstat(fd,&st) && S_ISREG(st.st_mode) && st.st_size > 0 && st.st_size <= 128*1024*1024;
        if (ok && [path.pathExtension.lowercaseString isEqual:@"pdf"]) {
            char prefix[5];
            ok = read(fd,prefix,sizeof(prefix)) == sizeof(prefix) && !memcmp(prefix,"%PDF-",5);
        }
        close(fd);
        return ok ? path : @"";
    }
    if ([op isEqual:@"machine"]) return @TT_CPU;
    if ([op isEqual:@"drop.directory"]) {
        struct stat st;
        if (lstat(body.fileSystemRepresentation,&st) || !S_ISDIR(st.st_mode)) return @"";
        return [NSString stringWithFormat:@"%d-%llu",st.st_dev,(unsigned long long)st.st_ino];
    }
    if ([op isEqual:@"regular"]) {
        struct stat st;
        return !lstat(body.fileSystemRepresentation,&st) && S_ISREG(st.st_mode) ? @"yes" : @"no";
    }
    if ([op isEqual:@"kind"]) {
        BOOL dir;
        if (![fm fileExistsAtPath:body isDirectory:&dir]) return @"missing";
        return dir ? @"directory" : @"file";
    }
    if ([op isEqual:@"digest"]) return TTDataDigest([body dataUsingEncoding:NSUTF8StringEncoding]);
    if ([op isEqual:@"latin"]) {
        NSString *value = [body stringByApplyingTransform:NSStringTransformToLatin reverse:NO] ?: body;
        return [value stringByApplyingTransform:NSStringTransformStripCombiningMarks reverse:NO] ?: body;
    }
    if ([op isEqual:@"citationFile"]) {
        int fd = open(body.fileSystemRepresentation, O_RDONLY | O_CLOEXEC | O_NOFOLLOW | O_NONBLOCK);
        if (fd < 0) return @"Could not open the citation file.";
        struct stat st;
        if (fstat(fd,&st) || !S_ISREG(st.st_mode) || st.st_size > 262144) {
            close(fd);
            return @"Choose a regular citation file of at most 256 KiB.";
        }
        NSMutableData *buf = [NSMutableData dataWithLength:262145];
        NSUInteger used=0;
        while (used<buf.length) {
            ssize_t n = read(fd,(uint8_t *)buf.mutableBytes+used,buf.length-used);
            if (n<0 && errno==EINTR) continue;
            if (n<=0) {
                if (n<0) used=buf.length;
                break;
            }
            used+=n;
        }
        close(fd);
        if (used>262144) return @"Could not read a citation file of at most 256 KiB.";
        buf.length=used;
        const uint8_t *p=buf.bytes;
        BOOL bom = used>=2 && ((p[0]==0xff && p[1]==0xfe) || (p[0]==0xfe && p[1]==0xff));
        NSString *txt = [[NSString alloc] initWithData:buf encoding:bom ? NSUTF16StringEncoding : NSUTF8StringEncoding];
        if (!txt || [txt rangeOfString:@"\0"].location != NSNotFound) return @"Use a UTF-8 or UTF-16 citation file.";
        return [@"+" stringByAppendingString:txt];
    }
    if ([op isEqual:@"texInputStamp"]) {
        struct stat st;
        if (lstat(body.fileSystemRepresentation,&st) || !S_ISREG(st.st_mode) || st.st_size>16*1024*1024) return @"";
        return fileStamp(body);
    }
    if ([op isEqual:@"texRoot"]) {
        NSDictionary *attrs = [fm attributesOfItemAtPath:body error:nil];
        if (attrs.fileSize > 16 * 1024 * 1024) return @"TeX root exceeds 16 MiB.";
        return readText(body, NSUTF8StringEncoding);
    }
    if ([op isEqual:@"read"]) return readText(body, NSUTF8StringEncoding);
    if ([op isEqual:@"verifyPdf"] || [op isEqual:@"publish"] || [op isEqual:@"pageCount"]) {
        NSData *data = [NSData dataWithContentsOfFile:body];
        if (data.length < 8 || memcmp(data.bytes, "%PDF-", 5)) return @"Invalid PDF";
        CGDataProviderRef source = CGDataProviderCreateWithCFData((__bridge CFDataRef)data);
        CGPDFDocumentRef pdf = CGPDFDocumentCreateWithProvider(source);
        size_t pages = pdf ? CGPDFDocumentGetNumberOfPages(pdf) : 0;
        if (pdf) CGPDFDocumentRelease(pdf);
        CGDataProviderRelease(source);
        if (!pages) return @"Invalid PDF";
        if ([op isEqual:@"pageCount"]) return @(pages).stringValue;
        if ([op isEqual:@"publish"]) return commit(spec[@"path"], data, spec);
        return @"ok";
    }
    if ([op isEqual:@"runtime"]) return TTPDFReady() ? @"ok" : @"unavailable";
    if ([op isEqual:@"write"]) return commit(spec[@"path"], [body dataUsingEncoding:NSUTF8StringEncoding], spec);
    if ([op isEqual:@"versions"]) {
        NSMutableArray *rows = [NSMutableArray array];
        NSArray *versions = [NSFileVersion otherVersionsOfItemAtURL:[NSURL fileURLWithPath:body]];
        NSSortDescriptor *newest = [NSSortDescriptor sortDescriptorWithKey:@"modificationDate" ascending:NO];
        for (NSFileVersion *v in [versions sortedArrayUsingDescriptors:@[newest]]) {
            if (!v.URL || !v.modificationDate) continue;
            NSString *date = [NSDateFormatter localizedStringFromDate:v.modificationDate dateStyle:NSDateFormatterMediumStyle timeStyle:NSDateFormatterMediumStyle];
            [rows addObject:@{@"label":date, @"value":v.URL.path, @"detail":v.localizedName ?: @"", @"group":@""}];
        }
        return TTJSON(rows);
    }
    if ([op isEqual:@"list"]) {
        NSError *error;
        NSArray<NSString *> *names = [fm contentsOfDirectoryAtPath:body error:&error];
        if (!names) return TTJSON(@[]);
        NSMutableArray *rows = [NSMutableArray array];
        for (NSString *name in [names sortedArrayUsingSelector:@selector(localizedStandardCompare:)]) {
            NSString *path = [body stringByAppendingPathComponent:name];
            struct stat st;
            if (lstat(path.fileSystemRepresentation, &st) || !(S_ISREG(st.st_mode) || S_ISDIR(st.st_mode))) continue;
            [rows addObject:@{@"name":name, @"directory":@((BOOL)S_ISDIR(st.st_mode)), @"bytes":@(st.st_size)}];
        }
        return TTJSON(rows);
    }
    if ([op isEqual:@"reveal"]) {
        if (body.isAbsolutePath) TTOpen(@[@"-R",body]);
        return @"";
    }
    if ([op isEqual:@"mkdir"] || [op isEqual:@"rename"] || [op isEqual:@"duplicateFile"] || [op isEqual:@"trash"]) {
        NSError *error;
        BOOL ok;
        if ([op isEqual:@"mkdir"]) ok = [fm createDirectoryAtPath:body withIntermediateDirectories:NO attributes:nil error:&error];
        else if ([op isEqual:@"rename"]) ok = [fm moveItemAtPath:spec[@"from"] toPath:body error:&error];
        else if ([op isEqual:@"duplicateFile"]) ok = [fm copyItemAtPath:spec[@"from"] toPath:body error:&error];
        else ok = [fm trashItemAtURL:[NSURL fileURLWithPath:body] resultingItemURL:nil error:&error];
        return ok ? @"ok" : error.localizedDescription;
    }
    return nil;
}
