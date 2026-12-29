#import "host.h"
#import <fcntl.h>
#import <sys/stat.h>
#import <time.h>
#import <unistd.h>
#import <zstd.h>

// Keep the on-disk v1 file fingerprint interoperable with the macOS
// editor's DefaultHasher over a byte slice (little-endian usize prefix).
// It is a cache tag. Writes independently check a fresh file identity.
static uint64_t rotate(uint64_t x, int n) { return (x << n) | (x >> (64-n)); }
typedef struct { uint64_t a, b, c, d; } HashState;
static void mix(HashState *v) {
    v->a += v->b;
    v->b = rotate(v->b,13) ^ v->a;
    v->a = rotate(v->a,32);
    v->c += v->d;
    v->d = rotate(v->d,16) ^ v->c;
    v->a += v->d;
    v->d = rotate(v->d,21) ^ v->a;
    v->c += v->b;
    v->b = rotate(v->b,17) ^ v->c;
    v->c = rotate(v->c,32);
}
static void word(HashState *v, uint64_t part) {
    v->d ^= part;
    mix(v);
    v->a ^= part;
}
static uint64_t fileFingerprint(NSData *data) {
    HashState v = { 0x736f6d6570736575ULL, 0x646f72616e646f6dULL,
                    0x6c7967656e657261ULL, 0x7465646279746573ULL };
    const uint8_t *bytes = data.bytes;
    const size_t n = data.length;
    word(&v, n);
    size_t i = 0;
    while (i+8 <= n) {
        uint64_t next;
        memcpy(&next, bytes+i, sizeof(next));
        word(&v, next);
        i += 8;
    }
    uint64_t tail = ((uint64_t)n+8) << 56;
    if (i < n) memcpy(&tail,bytes+i,n-i);
    word(&v, tail);
    v.c ^= 0xff;
    mix(&v); mix(&v); mix(&v);
    return v.a ^ v.b ^ v.c ^ v.d;
}

enum { archiveLimit = 32 * 1024 * 1024, windowLog = 20 };
static NSData *inflateHistory(NSData *data) {
    ZSTD_DCtx *decoder = ZSTD_createDCtx();
    if (!decoder) return nil;
    NSMutableData *result = [NSMutableData data];
    ZSTD_inBuffer input = { data.bytes, data.length, 0 };
    uint8_t buffer[65536];
    size_t left = ZSTD_DCtx_setParameter(decoder, ZSTD_d_windowLogMax, windowLog);
    while (!ZSTD_isError(left) && input.pos < input.size) {
        size_t before = input.pos;
        ZSTD_outBuffer output = { buffer, sizeof(buffer), 0 };
        left = ZSTD_decompressStream(decoder, &output, &input);
        if (ZSTD_isError(left) || (!output.pos && before == input.pos) ||
            result.length + output.pos > archiveLimit) { result = nil; break; }
        [result appendBytes:buffer length:output.pos];
        if (!left) break;
    }
    ZSTD_freeDCtx(decoder);
    if (left || input.pos != input.size || !result.length) return nil;
    return result;
}
static NSData *deflateHistory(NSData *data) {
    if (!data.length || data.length > archiveLimit) return nil;
    ZSTD_CCtx *encoder = ZSTD_createCCtx();
    if (!encoder) return nil;
    NSMutableData *result = [NSMutableData dataWithLength:MIN(archiveLimit,ZSTD_compressBound(data.length))];
    size_t n = ZSTD_CCtx_setParameter(encoder, ZSTD_c_compressionLevel, 1);
    if (!ZSTD_isError(n)) n = ZSTD_CCtx_setParameter(encoder, ZSTD_c_windowLog, windowLog);
    if (!ZSTD_isError(n)) n = ZSTD_compress2(encoder, result.mutableBytes, result.length, data.bytes, data.length);
    ZSTD_freeCCtx(encoder);
    if (ZSTD_isError(n) || !n || n > archiveLimit) return nil;
    result.length = n;
    return result;
}

static int privateDirectory(NSString *file, BOOL create) {
    NSString *dir = file.stringByDeletingLastPathComponent;
    if (!file.isAbsolutePath || ![dir isEqual:dir.stringByResolvingSymlinksInPath]) return -1;
    int root = open(dir.fileSystemRepresentation, O_DIRECTORY | O_RDONLY | O_NOFOLLOW | O_CLOEXEC);
    if (root < 0) return -1;
    if (create && mkdirat(root, ".tiptoptyp", 0700) && errno != EEXIST) { close(root); return -1; }
    int fd = openat(root,".tiptoptyp",O_DIRECTORY | O_RDONLY | O_NOFOLLOW | O_CLOEXEC);
    close(root);
    return fd;
}
static NSString *readHistory(int parent, NSString *key, BOOL probe) {
    BOOL compressed = YES;
    int flags = O_RDONLY | O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK;
    int fd = openat(parent,[key stringByAppendingString:@".zst"].fileSystemRepresentation,flags);
    if (fd < 0 && errno == ENOENT) {
        compressed = NO;
        fd = openat(parent,key.fileSystemRepresentation,flags);
    }
    if (fd < 0) return @"";
    struct stat info;
    if (fstat(fd,&info) || !S_ISREG(info.st_mode) || info.st_size <= 0 || info.st_size > archiveLimit) {
        close(fd);
        return @"";
    }
    if (probe) { close(fd); return @"yes"; }
    NSMutableData *raw = [NSMutableData dataWithLength:(NSUInteger)info.st_size];
    NSUInteger count = 0;
    while (count < raw.length) {
        ssize_t n = read(fd,(uint8_t *)raw.mutableBytes+count,raw.length-count);
        if (n<0 && errno==EINTR) continue;
        if (n<=0) break;
        count += n;
    }
    uint8_t extra;
    BOOL complete = count == raw.length && read(fd,&extra,1)==0;
    close(fd);
    if (!complete) return @"";
    NSData *data = raw;
    if (compressed) data = inflateHistory(data);
    if (!data) return @"";
    return [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding] ?: @"";
}
static NSString *writeHistory(int parent, NSString *key, NSString *file, NSString *stamp, NSData *data) {
    if (!data || !stamp.length || [stamp isEqual:@"missing"] || ![TTFile(@"fileStamp",nil,file) isEqual:stamp]) return @"";
    NSString *target = [key stringByAppendingString:@".zst"];
    const char *name = target.fileSystemRepresentation;
    struct stat existing;
    if (!fstatat(parent,name,&existing,AT_SYMLINK_NOFOLLOW)) {
        if (!S_ISREG(existing.st_mode) || existing.st_nlink!=1 || existing.st_uid!=getuid()) return @"";
    } else if (errno!=ENOENT) return @"";
    NSString *path = [@".undo-" stringByAppendingString:NSUUID.UUID.UUIDString];
    const char *temp = path.fileSystemRepresentation;
    int fd = openat(parent,temp,O_CREAT | O_WRONLY | O_NOFOLLOW | O_CLOEXEC | O_EXCL,0600);
    if (fd < 0) return @"";
    const uint8_t *bytes = data.bytes;
    size_t used = 0;
    while (used < data.length) {
        ssize_t n = write(fd,bytes+used,data.length-used);
        if (n<0 && errno==EINTR) continue;
        if (n<=0) break;
        used += n;
    }
    BOOL ready = used == data.length && !fsync(fd);
    if (close(fd)) ready = NO;
    if (!ready || ![TTFile(@"fileStamp",nil,file) isEqual:stamp] || renameat(parent,temp,parent,name)) {
        unlinkat(parent,temp,0);
        return @"";
    }
    return fsync(parent) ? @"" : @"ok";
}

NSString *TTHistory(NSString *op, TTDict spec, NSString *body) {
    if ([op isEqual:@"history.now"]) return @(clock_gettime_nsec_np(CLOCK_REALTIME)).stringValue;
    if ([op isEqual:@"history.dates"]) {
        // Render only the requested page in the user's local time zone.
        NSArray *seconds = spec[@"seconds"];
        if (![seconds isKindOfClass:NSArray.class] || seconds.count > 256) return @"";
        NSMutableArray *dates = [NSMutableArray arrayWithCapacity:seconds.count];
        for (NSNumber *value in seconds) {
            time_t stamp = [value isKindOfClass:NSNumber.class] ? value.longLongValue : 0;
            struct tm local;
            char result[20];
            BOOL ok = stamp > 0 && localtime_r(&stamp, &local) &&
                strftime(result, sizeof(result), "%Y-%m-%d %H:%M:%S", &local) == 19;
            [dates addObject:ok ? [NSString stringWithUTF8String:result] : @""];
        }
        return TTJSON(dates);
    }
    if ([op isEqual:@"history.fingerprint"])
        return @(fileFingerprint([body dataUsingEncoding:NSUTF8StringEncoding])).stringValue;
    BOOL publish = [op isEqual:@"history.publish"];
    NSString *file = publish ? spec[@"path"] : body;
    int parent = privateDirectory(file,publish);
    if (parent < 0) return @"";
    // Foundation drops the /private prefix from temporary paths. Use
    // realpath bytes to match std::fs::canonicalize in the v1 store.
    char *resolved = realpath(file.fileSystemRepresentation,NULL);
    if (!resolved) { close(parent); return @""; }
    NSString *digest = TTDataDigest([NSData dataWithBytes:resolved length:strlen(resolved)]);
    free(resolved);
    NSString *key = [NSString stringWithFormat:@"undo-history-%@.json",digest];
    NSString *answer = publish ? writeHistory(parent,key,file,spec[@"stamp"],deflateHistory([body dataUsingEncoding:NSUTF8StringEncoding])) :
        readHistory(parent,key,[op isEqual:@"history.exists"]);
    close(parent);
    return answer;
}
