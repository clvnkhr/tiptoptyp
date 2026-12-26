#import "host.h"
#import <sys/stat.h>
#import <sys/file.h>
#import <sys/fcntl.h>
#import <unistd.h>

static NSString *gitStamp(NSString *path) {
    if (![path.stringByResolvingSymlinksInPath isEqual:path]) return @"";
    struct stat st;
    if (lstat(path.fileSystemRepresentation,&st)) return errno == ENOENT ? @"missing" : @"";
    if (!S_ISREG(st.st_mode)) return @"";
    return [NSString stringWithFormat:@"%d-%llu-%lld-%ld-%ld-%ld-%ld",st.st_dev,(unsigned long long)st.st_ino,
        st.st_size,st.st_mtimespec.tv_sec,st.st_mtimespec.tv_nsec,st.st_ctimespec.tv_sec,st.st_ctimespec.tv_nsec];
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

// Stage in the same directory. Compare the original bytes inside coordination,
// then atomically exchange with an existing file or exclusively install a new one.
static NSString *commit(NSString *path, NSData *data, TTDict spec) {
    if (!data || !path.isAbsolutePath) return @"Invalid save destination.";
    NSFileManager *fm = NSFileManager.defaultManager;
    NSString *dir = path.stringByDeletingLastPathComponent;
    NSString *tmp = [dir stringByAppendingPathComponent:[@".tiptoptyp-" stringByAppendingString:NSUUID.UUID.UUIDString]];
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
    __block NSString *reply;
    NSError *error;
    NSURL *target = [NSURL fileURLWithPath:path];
    NSFileCoordinator *coordinator = [[NSFileCoordinator alloc] initWithFilePresenter:nil];
    [coordinator coordinateWritingItemAtURL:target options:NSFileCoordinatorWritingForReplacing error:&error byAccessor:^(NSURL *url) {
        struct stat st;
        const char *dest = url.fileSystemRepresentation;
        BOOL exists = lstat(dest, &st) == 0;
        if ((exists && !S_ISREG(st.st_mode)) || (!exists && errno != ENOENT)) {
            reply = @"Cannot replace a symbolic link, directory, or inaccessible file.";
            return;
        }
        NSString *expected = [spec[@"expected"] isKindOfClass:NSString.class] ? spec[@"expected"] : nil;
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

NSString *TTFile(NSString *op, TTDict spec, NSString *body) {
    NSFileManager *fm = NSFileManager.defaultManager;
    if ([op isEqual:@"profilePath"]) {
        NSString *base = [fm URLsForDirectory:NSApplicationSupportDirectory inDomains:NSUserDomainMask].firstObject.path;
        return [base stringByAppendingPathComponent:@"tiptoptyp-Blood/app.ron"];
    }
    if ([op isEqual:@"preferences"]) return readPreferences(body);
    if ([op isEqual:@"gitIdentity"]) {
        struct stat st;
        if (lstat(body.fileSystemRepresentation,&st) || !S_ISDIR(st.st_mode)) return @"";
        return [NSString stringWithFormat:@"%d-%llu",st.st_dev,(unsigned long long)st.st_ino];
    }
    if ([op isEqual:@"gitStamps"]) {
        NSMutableDictionary *stamps = [NSMutableDictionary new];
        for (NSString *path in (NSArray *)spec) @autoreleasepool {
            stamps[path] = gitStamp([body stringByAppendingPathComponent:path]);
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
        if (!stamp.length || [stamp isEqual:@"missing"] || ![stamp isEqual:gitStamp(body)]) return @"";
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
    if ([op isEqual:@"kind"]) {
        BOOL dir;
        if (![fm fileExistsAtPath:body isDirectory:&dir]) return @"missing";
        return dir ? @"directory" : @"file";
    }
    if ([op isEqual:@"read"]) return readText(body, NSUTF8StringEncoding);
    if ([op isEqual:@"decode"]) {
        CFStringEncoding enc = CFStringConvertIANACharSetNameToEncoding((__bridge CFStringRef)spec[@"encoding"]);
        if (enc == kCFStringEncodingInvalidId) return @"Unknown encoding.";
        return readText(body, CFStringConvertEncodingToNSStringEncoding(enc));
    }
    if ([op isEqual:@"verifyPdf"] || [op isEqual:@"publish"]) {
        NSData *data = [NSData dataWithContentsOfFile:body];
        if (data.length < 8 || memcmp(data.bytes, "%PDF-", 5) || ![[[PDFDocument alloc] initWithData:data] pageCount]) return @"Invalid PDF";
        if ([op isEqual:@"publish"]) return commit(spec[@"path"], data, spec);
        return @"ok";
    }
    if ([op isEqual:@"runtime"]) return TTPDFReady() ? @"ok" : @"unavailable";
    if ([op isEqual:@"write"]) return commit(spec[@"path"], [body dataUsingEncoding:NSUTF8StringEncoding], spec);
    if ([op isEqual:@"versions"]) {
        NSMutableArray *rows = [NSMutableArray array];
        for (NSFileVersion *v in [NSFileVersion otherVersionsOfItemAtURL:[NSURL fileURLWithPath:body]]) {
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
        if (!TTIsolated()) [NSWorkspace.sharedWorkspace activateFileViewerSelectingURLs:@[[NSURL fileURLWithPath:body]]];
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
