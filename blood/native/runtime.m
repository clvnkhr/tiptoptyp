#import "host.h"
#import "tool_set.h"
#import <sys/stat.h>
#import <CommonCrypto/CommonDigest.h>
#import <fcntl.h>
#import <unistd.h>

BOOL TTStandalone(void) {
    return [[NSBundle.mainBundle objectForInfoDictionaryKey:@"TTTStandalone"] isEqual:@YES];
}

// Developer builds keep these pins separate from the frozen Rust tools.
// A relocated bundle always reads the sealed files under Resources.
NSString *TTBundledTool(NSString *name) {
    BOOL pdfium = [name isEqualToString:@"libpdfium.dylib"];
    if (!TTStandalone() && (pdfium || [name isEqualToString:@"badness"] ||
                            [name isEqualToString:@"tex-fmt"] || [name isEqualToString:@"node"])) {
        NSString *leaf = [name isEqualToString:@"node"] ? @"node/bin/node" : name;
        return [[TTBase() stringByAppendingPathComponent:@TT_TOOL_SET] stringByAppendingPathComponent:leaf];
    }
#if defined(__arm64__)
    NSString *target = @"aarch64-apple-darwin";
#else
    NSString *target = @"x86_64-apple-darwin";
#endif
    NSString *relative = pdfium ? [NSString stringWithFormat:@"toolchain/pdfium-targets/%@/%@",target,name]
                                : [NSString stringWithFormat:@"toolchain/bin/%@-%@",name,target];
    return [TTBase() stringByAppendingPathComponent:relative];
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
        if ([relative hasPrefix:@"toolchain/bin/"] && ![NSFileManager.defaultManager isExecutableFileAtPath:file])
            return [@"tool cannot run " stringByAppendingString:relative];
    }
    return @"ok";
}
