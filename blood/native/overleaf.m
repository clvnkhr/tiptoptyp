#import "host.h"
#import <sys/file.h>
#import <sys/stat.h>
#import <unistd.h>
#import <fcntl.h>

// Each Blood sync worker has its own process, one root descriptor and a
// bounded input stream. A browser never gets a filesystem handle.
static int root = -1, lease = -1;
static BOOL inspectingDrop;
static NSString *rootPath;
static const NSUInteger maxBytes = 64 * 1024 * 1024;
static NSString *digest(NSData *data) {
    if (!data) return @"missing";
    if (!data.length) return @"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    return TTDataDigest(data);
}
static BOOL exact(int fd, void *into, size_t n) {
    size_t pos = 0;
    while (pos < n) {
        ssize_t count = read(fd, (uint8_t *)into + pos, n-pos);
        if (count < 0 && errno == EINTR) continue;
        if (count <= 0) return NO;
        pos += count;
    }
    return YES;
}
static NSString *readFrame(void) {
    char header[96];
    for (size_t i = 0; i < sizeof header - 1; i++) {
        if (!exact(0,header+i,1)) return nil;
        if (i<3 || memcmp(header+i-3,"\r\n\r\n",4)) continue;
        header[i-3] = 0;
        if (strncmp(header,"Content-Length: ",16)) return nil;
        char *end = NULL;
        unsigned long n = strtoul(header+16,&end,10);
        if (*end || !n || n > 32*1024*1024) return nil;
        NSMutableData *bytes = [NSMutableData dataWithLength:n];
        if (!exact(0,bytes.mutableBytes,n)) return nil;
        return [[NSString alloc] initWithData:bytes encoding:NSUTF8StringEncoding];
    }
    return nil;
}
static dispatch_semaphore_t ready;
static void readRequests(TTContext *context) {
    if (!context || ready) return;
    ready = dispatch_semaphore_create(0);
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED,0), ^{
        for (;;) @autoreleasepool {
            NSString *line = readFrame();
            dispatch_async(dispatch_get_main_queue(), ^{
                TTEnqueue(context,line ? @"client" : @"eof",nil,line,NSMakeRange(0,0),0);
            });
            if (!line) break;
            dispatch_semaphore_wait(ready,DISPATCH_TIME_FOREVER);
        }
    });
}

static BOOL validRoot(void) {
    struct stat a,b;
    return root >= 0 && !lstat(rootPath.fileSystemRepresentation,&a) && !fstat(root,&b)
        && S_ISDIR(a.st_mode) && a.st_dev == b.st_dev && a.st_ino == b.st_ino;
}
static BOOL component(NSString *part) {
    return part.length && ![part isEqual:@"."] && ![part isEqual:@".."] &&
        [part rangeOfCharacterFromSet:NSCharacterSet.controlCharacterSet].location == NSNotFound &&
        ![part containsString:@"\\"] && ![part containsString:@":"];
}
static int parentAt(int base, NSString *path, BOOL create) {
    if (!validRoot() || !path.length || path.length > 4096 || path.isAbsolutePath) { errno = EINVAL; return -1; }
    NSArray *parts = [path componentsSeparatedByString:@"/"];
    for (NSString *item in parts) if (!component(item)) { errno = EINVAL; return -1; }
    int fd = dup(base);
    for (NSUInteger i=0; fd>=0 && i+1<parts.count; i++) {
        const char *name = [parts[i] fileSystemRepresentation];
        if (create && mkdirat(fd,name,0700) && errno != EEXIST) { close(fd); return -1; }
        int next = openat(fd,name,O_RDONLY|O_DIRECTORY|O_CLOEXEC|O_NOFOLLOW);
        int saved = errno;
        close(fd);
        errno = saved;
        fd = next;
    }
    return fd;
}
static int parent(NSString *path, BOOL create) { return parentAt(root,path,create); }
static NSData *readBytes(int dir, const char *name, NSUInteger limit, BOOL *ok) {
    *ok = NO;
    int fd = openat(dir,name,O_RDONLY|O_CLOEXEC|O_NOFOLLOW|O_NONBLOCK);
    if (fd < 0) { *ok = errno == ENOENT; return nil; }
    struct stat a,b;
    NSMutableData *data = nil;
    if (!fstat(fd,&a) && S_ISREG(a.st_mode) && a.st_nlink == 1 && a.st_size >= 0 && (NSUInteger)a.st_size <= limit) {
        data = [NSMutableData dataWithLength:(NSUInteger)a.st_size];
        *ok = exact(fd,data.mutableBytes,data.length) && !fstat(fd,&b) &&
            a.st_size == b.st_size && a.st_mtimespec.tv_sec == b.st_mtimespec.tv_sec &&
            a.st_mtimespec.tv_nsec == b.st_mtimespec.tv_nsec;
    }
    close(fd);
    return data;
}
static BOOL writeBytes(int dir, const char *name, NSData *data, NSString *expected) {
    if (!data || data.length > maxBytes || !expected.length) return NO;
    NSString *temp = [@".tiptoptyp-" stringByAppendingString:NSUUID.UUID.UUIDString];
    const char *tmp = temp.fileSystemRepresentation;
    int fd = openat(dir,tmp,O_WRONLY|O_CREAT|O_EXCL|O_CLOEXEC|O_NOFOLLOW,0600);
    if (fd < 0) return NO;
    NSUInteger at=0;
    while (at<data.length) {
        ssize_t n = write(fd,(const uint8_t *)data.bytes+at,data.length-at);
        if (n < 0 && errno == EINTR) continue;
        if (n<=0) break;
        at += n;
    }
    BOOL ok = at == data.length && fsync(fd)==0;
    if (close(fd)) ok = NO;
    BOOL readable = NO;
    NSData *prior = ok ? readBytes(dir,name,maxBytes,&readable) : nil;
    ok = readable && [expected isEqual:digest(prior)] && validRoot();
    if (ok) ok = !renameatx_np(dir,tmp,dir,name,prior ? RENAME_SWAP : RENAME_EXCL);
    if (!ok || prior) unlinkat(dir,tmp,0);
    return ok;
}
static int acquireWorkspace(int base) {
    int dir = parentAt(base,@".tiptoptyp/overleaf-sync.lock",YES);
    if (dir < 0) return -1;
    int fd = openat(dir,"overleaf-sync.lock",O_CREAT|O_RDWR|O_CLOEXEC|O_NOFOLLOW|O_NONBLOCK,0600);
    close(dir);
    struct stat st;
    if (fd < 0) return -1;
    if (fstat(fd,&st) || !S_ISREG(st.st_mode) || st.st_nlink != 1 || flock(fd,LOCK_EX|LOCK_NB)) {
        close(fd); return -1;
    }
    return fd;
}
static BOOL lockWorkspace(void) {
    return lease < 0 && (lease = acquireWorkspace(root)) >= 0;
}

#include "overleaf_link.h"

static NSString *address(NSString *raw, BOOL localOnly) {
    if (!raw.length || raw.length > 4096 || [raw containsString:@"\\"] || [raw containsString:@"%"]) return @"";
    NSURLComponents *u = [NSURLComponents componentsWithString:raw];
    NSString *host = u.host.lowercaseString;
    BOOL local = [@[@"localhost",@"127.0.0.1",@"::1",@"[::1]"] containsObject:host];
    if (u.user || u.password || u.fragment || u.query || !host.length || (localOnly && !local) ||
        !([u.scheme.lowercaseString isEqual:@"https"] || (local && [u.scheme.lowercaseString isEqual:@"http"])) ||
        (u.port && (!u.port.unsignedIntegerValue || u.port.unsignedIntegerValue>65535))) return @"";
    NSString *path = u.path;
    if ([path hasSuffix:@"/"]) path = [path substringToIndex:path.length-1];
    if (![path hasPrefix:@"/project/"] || path.length != 33) return @"";
    NSString *key = [path substringFromIndex:9].lowercaseString;
    if ([key rangeOfCharacterFromSet:[NSCharacterSet characterSetWithCharactersInString:@"0123456789abcdef"].invertedSet].location != NSNotFound) return @"";
    u.scheme = u.scheme.lowercaseString;
    u.host = host;
    if (([u.scheme isEqual:@"https"] && u.port.intValue==443) || ([u.scheme isEqual:@"http"] && u.port.intValue==80)) u.port=nil;
    u.path = [@"/project/" stringByAppendingString:key];
    return u.string ?: @"";
}
// A confirmed delete retires the local copy under the private sync
// directory. The destination is never overwritten, even if it appears
// while Overleaf is processing the request.
static NSString *relocate(TTDict spec, NSString *path) {
    NSString *target = spec[@"to"];
    BOOL retiring = !target.length;
    if (retiring) target = [NSString stringWithFormat:@".tiptoptyp/overleaf-sync/removed/%@/%@",
        NSUUID.UUID.UUIDString,path.lastPathComponent];
    int from = parent(path,NO);
    if (from < 0) return @"";
    int to = parent(target,retiring);
    if (to < 0) { close(from); return @""; }
    const char *name = path.lastPathComponent.fileSystemRepresentation;
    struct stat st;
    BOOL ok = !fstatat(from,name,&st,AT_SYMLINK_NOFOLLOW);
    if ([spec[@"expected"] isEqual:@"folder"]) ok = ok && S_ISDIR(st.st_mode);
    else {
        BOOL readable = NO;
        NSData *bytes = ok ? readBytes(from,name,50*1024*1024,&readable) : nil;
        ok = readable && bytes && [digest(bytes) isEqual:spec[@"expected"]];
    }
    if (ok) ok = !renameatx_np(from,name,to,target.lastPathComponent.fileSystemRepresentation,RENAME_EXCL);
    close(from);
    close(to);
    return ok ? @"ok" : @"";
}

static NSData *sending;
static NSString *beginUpload(NSString *source) {
    sending = nil;
    if (!source.isAbsolutePath || ![source isEqual:source.stringByResolvingSymlinksInPath]) return @"";
    int dir = open(source.stringByDeletingLastPathComponent.fileSystemRepresentation,O_DIRECTORY|O_RDONLY|O_NOFOLLOW|O_CLOEXEC);
    if (dir < 0) return @"";
    BOOL ok = NO;
    NSData *data = readBytes(dir,source.lastPathComponent.fileSystemRepresentation,50*1024*1024,&ok);
    close(dir);
    if (!data || !ok) return @"";
    sending = data;
    return @(data.length).stringValue;
}
static NSMutableDictionary<NSString *,NSMutableData *> *transfers;
static NSString *uploadChunk(TTDict spec, NSString *body) {
    NSString *key = spec[@"id"];
    NSUInteger offset = [spec[@"offset"] unsignedIntegerValue], length = [spec[@"length"] unsignedIntegerValue];
    if (!key.length || length > 50*1024*1024 || offset>length || body.length>9*1024*1024) return @"";
    NSData *part = [[NSData alloc] initWithBase64EncodedString:body options:0];
    if (!part || part.length>length-offset || (length && !part.length)) return @"";
    if (!transfers) transfers = [NSMutableDictionary dictionary];
    if (!offset && transfers.count < 8 && !transfers[key]) transfers[key] = [NSMutableData data];
    NSMutableData *data = transfers[key];
    if (!data || data.length != offset) return @"";
    NSUInteger total = part.length;
    for (NSData *item in transfers.allValues) total += item.length;
    if (total > 128*1024*1024) return @"";
    [data appendData:part];
    return data.length == length ? digest(data) : @(data.length).stringValue;
}

NSString *TTOverleaf(TTContext *w, NSString *op, TTDict spec, NSString *body) {
    if ([op isEqual:@"overleaf.url"]) return address(body,[spec[@"local"] boolValue]);
    if ([op isEqual:@"overleaf.input"]) { readRequests(w); return @""; }
    if ([op isEqual:@"overleaf.next"]) { if (ready) dispatch_semaphore_signal(ready); return @""; }
    if ([op isEqual:@"overleaf.reply"]) {
        NSData *data = [body dataUsingEncoding:NSUTF8StringEncoding];
        if (!data.length || data.length > 32*1024*1024 ||
            fprintf(stdout,"Content-Length: %lu\r\n\r\n",(unsigned long)data.length)<0 ||
            fwrite(data.bytes,1,data.length,stdout)!=data.length || fflush(stdout)) return @"";
        return @"ok";
    }
    if ([op isEqual:@"overleaf.random"]) {
        uuid_t value;
        [NSUUID.UUID getUUIDBytes:value];
        NSMutableArray *bytes = [NSMutableArray array];
        for (NSUInteger i=0;i<16;i++) [bytes addObject:@(value[i])];
        return TTJSON(bytes);
    }
    if ([op isEqual:@"overleaf.metadata"]) {
        if (!body.isAbsolutePath) return @"";
        NSString *path = [body stringByAppendingPathComponent:@".tiptoptyp/overleaf-project.json"];
        struct stat st;
        return !lstat(path.fileSystemRepresentation,&st) && S_ISREG(st.st_mode) ? @"yes" : @"";
    }
    if ([op isEqual:@"overleaf.key"]) return body.precomposedStringWithCanonicalMapping.lowercaseString;
    if ([op isEqual:@"overleaf.fingerprint"]) {
        // Same FNV-1a over UTF-8 as the hosted editor. Only a cursor hint.
        NSData *data = [body dataUsingEncoding:NSUTF8StringEncoding];
        const uint8_t *bytes = data.bytes;
        uint64_t value = UINT64_C(14695981039346656037);
        for (NSUInteger i = 0; i < data.length; ++i)
            value = (value ^ bytes[i]) * UINT64_C(1099511628211);
        return [NSString stringWithFormat:@"%016llx", (unsigned long long)value];
    }
    if ([op isEqual:@"overleaf.hash"]) return digest([body dataUsingEncoding:NSUTF8StringEncoding]);
    if ([op isEqual:@"overleaf.profile"]) {
        if (!body.isAbsolutePath || [body isEqual:@"/"]) return @"";
        NSFileManager *fm = NSFileManager.defaultManager;
        if (![fm fileExistsAtPath:body] && ![fm createDirectoryAtPath:body withIntermediateDirectories:YES
            attributes:@{NSFilePosixPermissions:@0700} error:nil]) return @"";
        struct stat st;
        if (lstat(body.fileSystemRepresentation,&st) || !S_ISDIR(st.st_mode) || st.st_uid!=getuid()) return @"";
        return body.stringByResolvingSymlinksInPath;
    }
    // The separate import inspector can list and fingerprint one source
    // directory at a time. It never has a writable project or a lease.
    if (TTIsolated() && (root<0 || inspectingDrop) && [op isEqual:@"overleaf.drop.open"]) {
        inspectingDrop=YES;
        if (root>=0) close(root);
        root=-1;
        if (!body.isAbsolutePath || [body isEqual:@"/"]) return @"";
        root=open(body.fileSystemRepresentation,O_RDONLY|O_DIRECTORY|O_CLOEXEC|O_NOFOLLOW);
        rootPath=body.copy;
        return validRoot() ? @"ok" : @"";
    }
    if (inspectingDrop) {
        if (validRoot() && ([op isEqual:@"overleaf.link.list"] || [op isEqual:@"overleaf.link.probe"]))
            return linkOperation(op,spec,body);
        return @"";
    }
    if ([op isEqual:@"overleaf.bind"]) {
        if (root >= 0 || !body.isAbsolutePath || [body isEqual:@"/"]) return @"";
        char resolved[PATH_MAX];
        if (!realpath(body.fileSystemRepresentation,resolved)) return @"";
        // Foundation shortens the /private/var and /private/tmp aliases.
        if (strcmp(resolved,body.fileSystemRepresentation) && ![body.stringByResolvingSymlinksInPath isEqual:body]) return @"";
        root = open(body.fileSystemRepresentation,O_RDONLY|O_DIRECTORY|O_CLOEXEC|O_NOFOLLOW);
        rootPath = [body copy];
        return validRoot() && lockWorkspace() ? @"ok" : @"";
    }
    if ([op isEqual:@"overleaf.link.stop"]) { stopLocalAdditions(); return @""; }
    if (lease < 0 || !validRoot()) return @"";
    if ([op isEqual:@"overleaf.link.watch"]) return observeLocalAdditions(w,[spec[@"token"] unsignedLongLongValue]);
    if ([op isEqual:@"overleaf.link.identity"]) return linkedDirectoryIdentity();
    if ([op isEqual:@"overleaf.link.upload"]) {
        BOOL ok=NO;
        NSData *data=linkBytes(root,body,52428800,&ok);
        if (!ok || !data || ![spec[@"hash"] isEqual:digest(data)]) return @"";
        sending=data;
        return @(data.length).stringValue;
    }
    if ([op hasPrefix:@"overleaf.link."]) return linkOperation(op,spec,body);
    if ([op isEqual:@"overleaf.move"]) return relocate(spec,body);
    if ([op isEqual:@"overleaf.upload"]) return beginUpload(body);
    if ([op isEqual:@"overleaf.chunk"]) {
        NSUInteger offset = [spec[@"offset"] unsignedIntegerValue];
        if (!sending || offset > sending.length) return @"";
        NSRange range = NSMakeRange(offset, MIN(768*1024,sending.length-offset));
        NSString *part = [[sending subdataWithRange:range] base64EncodedStringWithOptions:0];
        if (NSMaxRange(range)==sending.length) sending = nil;
        return part;
    }
    if ([op isEqual:@"overleaf.reset"]) { sending = nil; transfers = nil; return @""; }
    if ([op isEqual:@"overleaf.drop"]) { [transfers removeObjectForKey:body]; return @""; }
    if ([op isEqual:@"overleaf.part"]) return uploadChunk(spec,body);
    BOOL writing = [op isEqual:@"overleaf.write"] || [op isEqual:@"overleaf.install"];
    BOOL mkdir = [op isEqual:@"overleaf.mkdir"];
    NSString *path = writing ? spec[@"path"] : body;
    int dir = parent(path,writing || mkdir);
    if (dir<0) return !writing && !mkdir && errno==ENOENT ? @"-" : @"";
    const char *name = path.lastPathComponent.fileSystemRepresentation;
    @try {
        if ([op isEqual:@"overleaf.prune"]) {
            // Empty directories only. A folder with any local content stays.
            return unlinkat(dir, name, AT_REMOVEDIR) == 0 ? @"ok" : @"";
        }
        if (mkdir) {
            if (mkdirat(dir,name,0700) && errno != EEXIST) return @"";
            struct stat st;
            return !fstatat(dir,name,&st,AT_SYMLINK_NOFOLLOW) && S_ISDIR(st.st_mode) ? @"ok" : @"";
        }
        if (writing) {
            NSData *data = [op isEqual:@"overleaf.install"] ? transfers[body] : [body dataUsingEncoding:NSUTF8StringEncoding];
            return writeBytes(dir,name,data,spec[@"expected"]) ? @"ok" : @"";
        }
        BOOL ok = NO;
        BOOL hash = [op isEqual:@"overleaf.digest"];
        NSUInteger limit = hash ? 50 * 1024 * 1024 : [spec[@"limit"] unsignedIntegerValue];
        NSData *bytes = readBytes(dir,name,MIN(maxBytes,limit),&ok);
        if (!ok) return @"";
        if (!bytes) return @"-";
        if (hash) return [@"+" stringByAppendingString:digest(bytes)];
        if ([op isEqual:@"overleaf.read"]) {
            NSString *value = [[NSString alloc] initWithData:bytes encoding:NSUTF8StringEncoding];
            if (!value || [value containsString:@"\0"]) return @"";
            return [@"+" stringByAppendingString:value];
        }
    } @finally { close(dir); }
    return @"";
}
