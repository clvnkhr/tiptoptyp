#import "host.h"
#import "tool_set.h"
#import <sys/stat.h>
#import <CommonCrypto/CommonDigest.h>
#import <fcntl.h>
#import <unistd.h>
#import <sys/file.h>
#import <zstd.h>

BOOL TTStandalone(void) {
    return [[NSBundle.mainBundle objectForInfoDictionaryKey:@"TTTStandalone"] isEqual:@YES];
}

// Resolution can run while displaying Settings. Only look up the sealed
// archive here. Tool launch and PDFium loading own cache population.
NSString *TTBundledTool(NSString *name) {
    BOOL pdfium = [name isEqualToString:@"libpdfium.dylib"];
    if (!TTStandalone() && (pdfium || [name isEqual:@"badness"] || [name isEqual:@"tex-fmt"]))
        return [[TTBase() stringByAppendingPathComponent:@TT_TOOL_SET] stringByAppendingPathComponent:name];
#if defined(__arm64__)
    NSString *target = @"aarch64-apple-darwin";
#else
    NSString *target = @"x86_64-apple-darwin";
#endif
    if (TTStandalone()) {
        if (!pdfium && ![@[@"typst",@"tinymist",@"tectonic",@"texlab",@"badness",@"tex-fmt"] containsObject:name]) return nil;
        NSString *path=[TTBase() stringByAppendingPathComponent:
            [NSString stringWithFormat:@"toolchain/%@/%@.zst",target,name]];
        struct stat entry;
        return !lstat(path.fileSystemRepresentation,&entry) && S_ISREG(entry.st_mode) && entry.st_size>0 &&
            entry.st_size<=256*1024*1024 ? path : @"";
    }
    return [TTBase() stringByAppendingPathComponent:[NSString stringWithFormat:@"toolchain/bin/%@-%@",name,target]];
}

// Resolve the service root once, before workers start. An isolated driver
// with its own profile can exercise installation without sharing a cache.
static NSString *helpers;
void TTSetRuntimeProfile(NSString *profile) {
    if (!TTStandalone() || helpers || !profile.isAbsolutePath || [profile isEqual:@"/"]) return;
    helpers = [profile stringByAppendingPathComponent:@"helpers"];
}

NSString *TTHelpers(void) {
    if (!TTStandalone()) return [TTBase() stringByAppendingPathComponent:@"blood/out"];
    if (helpers) return helpers;
    NSURL *root = [NSFileManager.defaultManager URLsForDirectory:NSApplicationSupportDirectory
                                                    inDomains:NSUserDomainMask].firstObject;
    return [root.path stringByAppendingPathComponent:@"tiptoptyp-Blood/helpers"];
}

NSString *TTToolCache(void) {
    NSURL *url=[NSFileManager.defaultManager URLForDirectory:NSCachesDirectory inDomain:NSUserDomainMask
                                           appropriateForURL:nil create:YES error:nil];
    if (!url.path.isAbsolutePath) return @"";
    return [url.path.stringByResolvingSymlinksInPath stringByAppendingPathComponent:@"tiptoptyp-Blood-tools"];
}

static NSString *checksum(NSString *file) {
    int fd=open(file.fileSystemRepresentation, O_RDONLY|O_NOFOLLOW|O_NONBLOCK|O_CLOEXEC);
    if (fd<0) return nil;
    CC_SHA256_CTX ctx;
    CC_SHA256_Init(&ctx);
    uint8_t buffer[65536];
    ssize_t n;
    do {
        n=read(fd,buffer,sizeof(buffer));
        if (n>0) CC_SHA256_Update(&ctx,buffer,(CC_LONG)n);
    } while(n>0 || (n<0 && errno==EINTR));
    close(fd);
    if (n<0) return nil;
    uint8_t digest[CC_SHA256_DIGEST_LENGTH];
    CC_SHA256_Final(digest,&ctx);
    NSMutableString *hex=[NSMutableString stringWithCapacity:64];
    for (size_t i=0;i<sizeof(digest);i++) [hex appendFormat:@"%02x",digest[i]];
    return hex;
}

// The explicit runtime preflight is the only path that scans the bundle.
// Merely opening a window or inspecting service health must never do so.
NSString *TTVerifyRuntime(void) {
    if (!TTStandalone()) return @"ok";
    NSString *root = TTBase();
    NSData *bytes = [NSData dataWithContentsOfFile:[root stringByAppendingPathComponent:@"runtime.json"]];
    id manifest = bytes && bytes.length <= 4*1024*1024 ?
        [NSJSONSerialization JSONObjectWithData:bytes options:0 error:nil] : nil;
    if (![manifest isKindOfClass:NSDictionary.class] || !manifest[@"blood/resources/themes.json"] ||
        !manifest[@"src/overleaf_bridge.js"] || !manifest[@"toolchain/ltex/manifest.json"]) return @"invalid runtime manifest";
    for (NSString *relative in manifest) @autoreleasepool {
        NSArray *item = manifest[relative];
        if (!relative.length || relative.isAbsolutePath || [relative.pathComponents containsObject:@".."] ||
            ![item isKindOfClass:NSArray.class] || item.count!=2 ||
            ![item[0] isKindOfClass:NSNumber.class] || ![item[1] isKindOfClass:NSString.class])
            return @"invalid runtime manifest";
        NSString *file = [root stringByAppendingPathComponent:relative];
        struct stat st;
        if (lstat(file.fileSystemRepresentation,&st) || !S_ISREG(st.st_mode) ||
            st.st_size!=[item[0] longLongValue] || st.st_size>512*1024*1024)
            return [@"missing or damaged resource " stringByAppendingString:relative];
        if (![checksum(file) isEqualToString:item[1]])
            return [@"resource checksum mismatch " stringByAppendingString:relative];
    }
    return @"ok";
}

// The byte limits and checksums come from the signed app. Never load a
// cached program on the strength of its name or executable bit alone.
static BOOL expandTool(NSString *archive, int fd, size_t size) {
    int input=open(archive.fileSystemRepresentation,O_RDONLY|O_NOFOLLOW|O_CLOEXEC|O_NONBLOCK);
    if (input<0) return NO;
    ZSTD_DCtx *ctx=ZSTD_createDCtx();
    BOOL ok=ctx && !ZSTD_isError(ZSTD_DCtx_setParameter(ctx,ZSTD_d_windowLogMax,27));
    uint8_t source[32768],output[32768];
    size_t remaining=1;
    while (ok && remaining) {
        ssize_t n=read(input,source,sizeof(source));
        if (n<0 && errno==EINTR) continue;
        if (n<=0) { ok=NO; break; }
        ZSTD_inBuffer in={source,(size_t)n,0};
        do {
            ZSTD_outBuffer out={output,sizeof(output),0};
            remaining=ZSTD_decompressStream(ctx,&out,&in);
            if (ZSTD_isError(remaining) || out.pos>size || (!remaining && in.pos!=in.size)) { ok=NO; break; }
            size-=out.pos;
            for (size_t pos=0;pos<out.pos;) {
                ssize_t written=write(fd,output+pos,out.pos-pos);
                if (written<0 && errno==EINTR) continue;
                if (written<=0) { ok=NO; break; }
                pos+=written;
            }
            if (in.pos==in.size && out.pos<out.size) break;
        } while (ok && remaining);
    }
    ok=ok && !size && read(input,source,1)==0;
    close(input);
    ZSTD_freeDCtx(ctx);
    return ok;
}

static BOOL privateFolder(NSString *path) {
    const char *name=path.fileSystemRepresentation;
    if (mkdir(name,0700) && errno!=EEXIST) return NO;
    struct stat st;
    return !lstat(name,&st) && S_ISDIR(st.st_mode) && st.st_uid==getuid() && !(st.st_mode&0077);
}

static NSArray *cacheStamp(NSString *file, size_t size) {
    struct stat s;
    if (lstat(file.fileSystemRepresentation,&s) || !S_ISREG(s.st_mode) || s.st_nlink!=1 ||
        s.st_uid!=getuid() || s.st_size!=size || (s.st_mode&07777)!=0500) return nil;
    return @[@(s.st_dev),@(s.st_ino),@(s.st_ctimespec.tv_sec),@(s.st_ctimespec.tv_nsec),
             @(s.st_mtimespec.tv_sec),@(s.st_mtimespec.tv_nsec)];
}

static BOOL verifiedTool(NSString *file,size_t size,NSString *digest) {
    static NSMutableDictionary *verified;
    static dispatch_once_t once;
    dispatch_once(&once,^{ verified=[NSMutableDictionary dictionary]; });
    NSArray *stamp=cacheStamp(file,size);
    if (!stamp) return NO;
    @synchronized (verified) {
        if ([verified[file] isEqual:stamp]) return YES;
    }
    if (![checksum(file) isEqual:digest] || ![cacheStamp(file,size) isEqual:stamp]) return NO;
    @synchronized (verified) { verified[file]=stamp; }
    return YES;
}

NSString *TTPrepareTool(NSString *archive) {
    if (!TTStandalone() || !archive.length) return archive;
    NSString *directory=archive.stringByDeletingLastPathComponent;
    NSString *name=archive.lastPathComponent.stringByDeletingPathExtension;
    static NSDictionary *catalog;
    static dispatch_once_t once;
    dispatch_once(&once,^{
        NSData *bytes=[NSData dataWithContentsOfFile:[directory stringByAppendingPathComponent:@"tools.json"]];
        id table=bytes && bytes.length<65536 ? [NSJSONSerialization JSONObjectWithData:bytes options:0 error:nil] : nil;
        if ([table isKindOfClass:NSDictionary.class]) catalog=table;
    });
    TTDict entry=catalog[name];
    if (![entry isKindOfClass:NSDictionary.class] || ![entry[@"size"] isKindOfClass:NSNumber.class]) return @"";
    NSString *digest=entry[@"sha256"];
    size_t size=[entry[@"size"] unsignedLongLongValue];
    if (!size || size>256*1024*1024 || ![digest isKindOfClass:NSString.class] || digest.length!=64 ||
        [digest rangeOfCharacterFromSet:[NSCharacterSet characterSetWithCharactersInString:@"0123456789abcdef"].invertedSet].location!=NSNotFound) return @"";
    NSString *root=TTToolCache();
    if (!root.isAbsolutePath) return @"";
    NSString *folder=[root stringByAppendingPathComponent:digest];
    if (!privateFolder(root) || !privateFolder(folder)) return @"";
    NSString *file=[folder stringByAppendingPathComponent:name];
    if (verifiedTool(file,size,digest)) return file;

    // Share one expansion across windows and processes. A cache miss never
    // falls through to PATH. Only publish a complete, verified temporary file.
    int lock=open(folder.fileSystemRepresentation,O_RDONLY|O_DIRECTORY|O_CLOEXEC|O_NOFOLLOW);
    if (lock<0) return @"";
    if (flock(lock,LOCK_EX)) { close(lock); return @""; }
    BOOL ready=verifiedTool(file,size,digest);
    if (!ready && [checksum(archive) isEqual:entry[@"archive"]]) {
        NSString *temp=[folder stringByAppendingPathComponent:NSUUID.UUID.UUIDString];
        int fd=open(temp.fileSystemRepresentation,O_WRONLY|O_CREAT|O_EXCL|O_NOFOLLOW|O_CLOEXEC,0600);
        if (fd>=0) {
            BOOL ok=expandTool(archive,fd,size) && fchmod(fd,0500)==0;
            if (close(fd)) ok=NO;
            if (ok && [checksum(temp) isEqual:digest] && !rename(temp.fileSystemRepresentation,file.fileSystemRepresentation))
                ready=verifiedTool(file,size,digest);
            else unlink(temp.fileSystemRepresentation);
        }
    }
    close(lock);
    return ready ? file : @"";
}
