#import "host.h"
#import <signal.h>
#import <fcntl.h>
#import <sys/stat.h>
#import <unistd.h>

static const NSUInteger outputLimit = 8 * 1024 * 1024;
static const NSUInteger frameLimit = 32 * 1024 * 1024;

static NSString *decoded(NSData *data) {
    return [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding]
        ?: [[NSString alloc] initWithData:data encoding:NSISOLatin1StringEncoding] ?: @"";
}
static NSString *executable(NSString *tool) {
    NSFileManager *fm = NSFileManager.defaultManager;
    if (tool.isAbsolutePath) return [fm isExecutableFileAtPath:tool] ? tool : @"";
    if (!tool.length || [tool containsString:@"/"]) return @"";
    NSString *key = [@"TIPTOPTYP_" stringByAppendingString:[tool.uppercaseString stringByReplacingOccurrencesOfString:@"-" withString:@"_"]];
    NSString *override = NSProcessInfo.processInfo.environment[key];
    if (override.isAbsolutePath && [fm isExecutableFileAtPath:override]) return override;
#if defined(__arm64__)
    NSString *target = @"aarch64-apple-darwin";
#else
    NSString *target = @"x86_64-apple-darwin";
#endif
    NSString *packaged = [TTBase() stringByAppendingPathComponent:[NSString stringWithFormat:@"toolchain/bin/%@-%@", tool, target]];
    if ([fm isExecutableFileAtPath:packaged]) return packaged;
    NSMutableArray *paths = [NSMutableArray arrayWithArray:[NSProcessInfo.processInfo.environment[@"PATH"] componentsSeparatedByString:@":"]];
    [paths addObjectsFromArray:@[@"/Library/TeX/texbin", @"/opt/homebrew/bin", @"/usr/local/bin", @"/usr/bin", @"/bin"]];
    for (NSString *dir in paths) {
        if (!dir.isAbsolutePath) continue;
        NSString *file = [dir stringByAppendingPathComponent:tool];
        if ([fm isExecutableFileAtPath:file]) return file;
    }
    return @"";
}

@interface TTTask : NSObject
@property (weak) TTContext *host;
@property NSTask *task;
@property NSNumber *token;
@property TTDict spec;
@property NSString *input;
@property NSFileHandle *writer;
@property dispatch_queue_t writes;
@property (atomic) BOOL cancelled;
@property BOOL lsp;
@property dispatch_group_t group;
@property NSString *failure;
@property NSMutableData *output, *errors;
@property NSTimer *timeout;
- (void)start;
- (void)cancel;
- (void)write:(NSData *)bytes close:(BOOL)close;
@end

@implementation TTTask
- (void)cancel {
    self.cancelled = YES;
    [self.timeout invalidate];
    NSTask *process = self.task;
    if (!process.running) return;
    pid_t pid = process.processIdentifier;
    if (pid <= 1) return;
    kill(getpgid(pid) == pid ? -pid : pid, SIGTERM);
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 600 * NSEC_PER_MSEC), dispatch_get_global_queue(QOS_CLASS_UTILITY, 0), ^{
        if (process.running && process.processIdentifier == pid)
            kill(getpgid(pid) == pid ? -pid : pid, SIGKILL);
    });
}
- (void)write:(NSData *)bytes close:(BOOL)close {
    dispatch_async(self.writes, ^{
        @autoreleasepool {
            NSError *error;
            if (!self.cancelled && bytes.length && ![self.writer writeData:bytes error:&error]) {
                if (self.lsp) dispatch_async(dispatch_get_main_queue(), ^{ [self cancel]; });
            }
            if (close) [self.writer closeAndReturnError:nil];
        }
    });
}
- (void)drain:(NSFileHandle *)handle into:(NSMutableData *)buffer frames:(BOOL)frames {
    const NSUInteger maxBytes = [self.spec[@"large_output"] boolValue] ||
        (buffer == self.output && [[self.spec[@"args"] firstObject] isEqual:@"--bibliography-worker"])
        ? 16 * 1024 * 1024 : outputLimit;
    dispatch_group_async(self.group, dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
        NSData *sep = [@"\r\n\r\n" dataUsingEncoding:NSASCIIStringEncoding];
        NSUInteger remaining = 0;
        BOOL deviceSent = NO;
        while (YES) @autoreleasepool {
            NSData *chunk = handle.availableData;
            if (!chunk.length) break;
            if (self.cancelled) continue;
            if (!frames) {
                NSUInteger n = MIN(chunk.length, maxBytes - buffer.length);
                [buffer appendBytes:chunk.bytes length:n];
                if (!deviceSent && buffer == self.errors && [self.spec[@"args"] containsObject:@"--git-worker"] && buffer.length<=65536) {
                    NSString *s = decoded(buffer);
                    NSRegularExpression *pattern = [NSRegularExpression regularExpressionWithPattern:
                        @"(?:^|\\n)device ([A-Z0-9]{4}-[A-Z0-9]{4})\\n" options:0 error:nil];
                    NSTextCheckingResult *match = [pattern firstMatchInString:s options:0 range:NSMakeRange(0,s.length)];
                    if (match) {
                        NSString *code = [s substringWithRange:[match rangeAtIndex:1]];
                        deviceSent = YES;
                        dispatch_async(dispatch_get_main_queue(), ^{
                            if (!self.cancelled && self.host.jobs[self.token] == self)
                                TTEnqueue(self.host,@"github.code",code,nil,NSMakeRange(0,0),self.token.unsignedLongLongValue);
                        });
                    }
                }
                if (chunk.length != n && buffer == self.output) {
                    self.failure = [NSString stringWithFormat:@"Tool output exceeded %lu MiB.", (unsigned long)(maxBytes / 1048576)];
                    [self cancel];
                }
                continue;
            }
            [buffer appendData:chunk];
            for (;;) {
                if (!remaining) {
                    NSRange header = [buffer rangeOfData:sep options:0 range:NSMakeRange(0, MIN(8192, buffer.length))];
                    if (header.location == NSNotFound && buffer.length < 8192) break;
                    if (header.location != NSNotFound) {
                        NSString *head = decoded([buffer subdataWithRange:NSMakeRange(0, header.location)]);
                        for (NSString *line in [head componentsSeparatedByString:@"\r\n"]) {
                            if ([line.lowercaseString hasPrefix:@"content-length:"])
                                remaining = [line substringFromIndex:15].integerValue;
                        }
                        [buffer replaceBytesInRange:NSMakeRange(0, NSMaxRange(header)) withBytes:NULL length:0];
                    }
                    if (!remaining || remaining > frameLimit) {
                        self.failure = @"Invalid language server frame.";
                        [self cancel];
                        break;
                    }
                }
                if (buffer.length < remaining) break;
                NSString *message = [[NSString alloc] initWithBytes:buffer.bytes length:remaining encoding:NSUTF8StringEncoding];
                [buffer replaceBytesInRange:NSMakeRange(0, remaining) withBytes:NULL length:0];
                remaining = 0;
                if (!message) { self.failure = @"Invalid language server encoding."; [self cancel]; break; }
                dispatch_async(dispatch_get_main_queue(), ^{
                    if (!self.cancelled && self.host.jobs[self.token] == self)
                        TTEnqueue(self.host, @"rpc", nil, message, NSMakeRange(0,0), self.token.unsignedLongLongValue);
                });
            }
        }
    });
}

// Build an isolated snapshot containing the exact open editor buffers.
// Mirroring is bounded, cancellable and never traverses a symbolic link.
- (NSString *)mirror {
    NSString *root = self.spec[@"mirror"];
    if (!root.length) return nil;
    NSFileManager *fm = NSFileManager.defaultManager;
    NSString *destination = self.spec[@"stage"];
    NSString *relative = self.spec[@"entry"];
    if (!root.isAbsolutePath || [root isEqual:@"/"] || relative.isAbsolutePath ||
        [relative.pathComponents containsObject:@".."] || !relative.length) return @"Invalid project root.";
    NSError *error;
    NSMutableDictionary *buffers = [@{relative:self.input} mutableCopy];
    NSUInteger total = 0;
    for (TTDict file in self.spec[@"overlays"]) {
        NSString *name = file[@"relative"];
        if (!name.length || name.isAbsolutePath || [name.pathComponents containsObject:@".."] ||
            [name.pathComponents containsObject:@"."] || buffers[name] || [name containsString:@"\0"])
            return @"Invalid input overlay.";
        total += [file[@"text"] lengthOfBytesUsingEncoding:NSUTF8StringEncoding];
        if (total > 64 * 1024 * 1024 || buffers.count >= 1024) return @"The edited buffers exceed the private build limit.";
        buffers[name] = file[@"text"];
    }
    for (NSString *name in buffers) {
        if (self.cancelled) return @"Cancelled";
        NSString *source = [destination stringByAppendingPathComponent:name];
        if (![fm createDirectoryAtPath:source.stringByDeletingLastPathComponent withIntermediateDirectories:YES attributes:nil error:&error]
            || ![buffers[name] writeToFile:source atomically:YES encoding:NSUTF8StringEncoding error:&error])
            return error.localizedDescription;
    }
    char physical[PATH_MAX];
    if (!realpath(root.fileSystemRepresentation, physical)) return @"Cannot resolve the project folder.";
    NSString *prefix = [[fm stringWithFileSystemRepresentation:physical length:strlen(physical)] stringByAppendingString:@"/"];
    NSURL *folder = [NSURL fileURLWithPath:root isDirectory:YES];
    NSDirectoryEnumerator *walker = [fm enumeratorAtURL:folder includingPropertiesForKeys:nil
        options:NSDirectoryEnumerationSkipsHiddenFiles | NSDirectoryEnumerationSkipsPackageDescendants errorHandler:nil];
    NSUInteger count = 0;
    uint64_t size = 0;
    for (NSURL *url in walker) @autoreleasepool {
        if (self.cancelled) return @"Cancelled";
        struct stat st;
        if (lstat(url.fileSystemRepresentation, &st)) continue;
        if (S_ISDIR(st.st_mode)) {
            if ([@[@"node_modules", @"target", @"vendor", @"toolchain", @"out", @"build", @"__pycache__"] containsObject:url.lastPathComponent]
                || [url.path isEqual:destination] || [destination hasPrefix:[url.path stringByAppendingString:@"/"]]) [walker skipDescendants];
            continue;
        }
        if (!S_ISREG(st.st_mode)) continue;
        if (!realpath(url.fileSystemRepresentation, physical)) return @"Project changed during build.";
        NSString *path = [fm stringWithFileSystemRepresentation:physical length:strlen(physical)];
        if (![path hasPrefix:prefix]) return @"Invalid project path.";
        NSString *rel = [path substringFromIndex:prefix.length];
        if (buffers[rel]) continue;
        if ([@[@"aux", @"synctex", @"fls", @"fdb_latexmk", @"log", @"toc", @"o", @"dylib", @"a", @"exe"] containsObject:url.pathExtension.lowercaseString]) continue;
        size += st.st_size;
        if (++count > 20000 || size > 1024ull * 1024 * 1024) return @"Project exceeds the private build limit. Select a narrower workspace.";
        NSString *to = [destination stringByAppendingPathComponent:rel];
        if (![fm createDirectoryAtPath:to.stringByDeletingLastPathComponent withIntermediateDirectories:YES attributes:nil error:&error]
            || ![fm copyItemAtPath:path toPath:to error:&error]) return error.localizedDescription;
    }
    return nil;
}
// A tool that resolves relative includes needs the draft beside its input.
// Keep the labels and cwd stable and replace only the final positional path.
- (NSString *)snapshotLast:(NSMutableArray<NSString *> *)args {
    NSString *source = args.lastObject;
    if (!source.isAbsolutePath) return nil;
    NSString *pattern = [source.stringByDeletingLastPathComponent stringByAppendingPathComponent:@".tiptoptyp-latexdiff-XXXXXXXX.tex"];
    char *name = strdup(pattern.fileSystemRepresentation);
    if (!name) return nil;
    int fd = mkstemps(name,4);
    NSString *path = fd < 0 ? nil : [NSString stringWithUTF8String:name];
    free(name);
    if (fd < 0) return nil;
    NSData *bytes = [self.input dataUsingEncoding:NSUTF8StringEncoding];
    NSUInteger offset=0;
    while (offset<bytes.length && !self.cancelled) {
        ssize_t n = write(fd,(const uint8_t *)bytes.bytes+offset,MIN(65536,bytes.length-offset));
        if (n==-1 && errno==EINTR) continue;
        if (n<=0) break;
        offset+=n;
    }
    if (close(fd) || !bytes || offset!=bytes.length || self.cancelled) {
        unlink(path.fileSystemRepresentation);
        return nil;
    }
    args[args.count-1]=path;
    self.input=@"";
    return path;
}
- (void)finish:(NSInteger)status {
    dispatch_async(dispatch_get_main_queue(), ^{
        [self.timeout invalidate];
        if (self.host.jobs[self.token] != self) return;
        [self.host.jobs removeObjectForKey:self.token];
        NSString *text = @"";
        if ([self.spec[@"source_output"] boolValue]) {
            text = [[NSString alloc] initWithData:self.output encoding:NSUTF8StringEncoding];
            if (!text) {
                if (!self.failure) self.failure = @"Tool returned invalid UTF-8.";
                text = @"";
            }
        } else if (!self.lsp) text = decoded(self.output);
        NSString *body = TTJSON(@{@"out":text, @"err":self.failure ?: ([self.spec[@"args"] containsObject:@"--git-worker"] ? @"" : decoded(self.errors))});
        TTEnqueue(self.host, @"done", [@(self.failure ? 1 : status) stringValue], body, NSMakeRange(0,0), self.token.unsignedLongLongValue);
    });
}
- (void)start {
    self.output = [NSMutableData data];
    self.errors = [NSMutableData data];
    self.group = dispatch_group_create();
    self.writes = dispatch_queue_create("tiptoptyp.input", DISPATCH_QUEUE_SERIAL);
    self.lsp = [self.spec[@"lsp"] boolValue];
    NSTimeInterval timeout = [self.spec[@"seconds"] doubleValue];
    if (timeout > 0) {
        __weak TTTask *weak = self;
        self.timeout = [NSTimer scheduledTimerWithTimeInterval:timeout repeats:NO block:^(NSTimer *timer) {
            weak.failure = @"Tool timed out.";
            [weak cancel];
        }];
    }
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
        @autoreleasepool {
            NSString *tool = self.spec[@"tool"];
            NSString *binary = executable(tool);
            if (!binary.length) { self.failure = [NSString stringWithFormat:@"%@ is not installed or executable.", tool]; [self finish:127]; return; }
            NSString *error = [self mirror];
            if (error || self.cancelled) { self.failure = error ?: @"Cancelled"; [self finish:1]; return; }
            NSInteger passes = MIN(4, MAX(1, [self.spec[@"passes"] integerValue]));
            NSInteger status = 1;
            NSMutableArray *args = [self.spec[@"args"] mutableCopy];
            NSString *snapshot = nil;
            if ([self.spec[@"snapshot_last"] boolValue]) {
                snapshot = [self snapshotLast:args];
                if (!snapshot) { self.failure = @"Could not snapshot the unsaved TeX document."; [self finish:1]; return; }
            }
            for (NSInteger pass = 0; pass < passes && !self.cancelled; pass++) {
                NSTask *task = [NSTask new];
                task.executableURL = [NSURL fileURLWithPath:binary];
                task.arguments = args;
                NSMutableDictionary *env = NSProcessInfo.processInfo.environment.mutableCopy;
                env[@"PATH"] = [NSString stringWithFormat:@"%@:/Library/TeX/texbin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin", env[@"PATH"] ?: @""];
                if ([task.arguments.firstObject isEqual:@"--git-worker"]) {
                    // Never inherit another repository or index from an editor launched by Git.
                    [env removeObjectsForKeys:@[@"GIT_DIR",@"GIT_COMMON_DIR",@"GIT_WORK_TREE",@"GIT_INDEX_FILE",
                        @"GIT_NAMESPACE",@"GIT_OBJECT_DIRECTORY",@"GIT_ALTERNATE_OBJECT_DIRECTORIES",@"GIT_PREFIX"]];
                }
                [env addEntriesFromDictionary:self.spec[@"env"]];
                task.environment = env;
                if ([self.spec[@"cwd"] length]) task.currentDirectoryURL = [NSURL fileURLWithPath:self.spec[@"cwd"] isDirectory:YES];
                NSPipe *input = [NSPipe pipe], *output = [NSPipe pipe], *errors = [NSPipe pipe];
                task.standardInput = input;
                task.standardOutput = output;
                task.standardError = errors;
                self.writer = input.fileHandleForWriting;
                fcntl(self.writer.fileDescriptor, F_SETNOSIGPIPE, 1);
                self.task = task;
                NSError *launchError;
                if (![task launchAndReturnError:&launchError]) { self.failure = launchError.localizedDescription; break; }
                if (self.cancelled) [self cancel];
                [self drain:output.fileHandleForReading into:self.output frames:self.lsp];
                [self drain:errors.fileHandleForReading into:self.errors frames:NO];
                if (![self.spec[@"mirror"] length]) [self write:[self.input dataUsingEncoding:NSUTF8StringEncoding] close:!self.lsp];
                else [self write:nil close:YES];
                self.input = @"";
                [task waitUntilExit];
                status = task.terminationStatus;
                dispatch_group_wait(self.group, DISPATCH_TIME_FOREVER);
                if (status) break;
            }
            if (snapshot) unlink(snapshot.fileSystemRepresentation);
            [self finish:status];
        }
    });
}
@end

void TTStopTasks(TTContext *w) {
    for (TTTask *job in w.jobs.allValues) [job cancel];
    [w.jobs removeAllObjects];
    for (NSString *path in w.scratch) [NSFileManager.defaultManager removeItemAtPath:path error:nil];
    [w.scratch removeAllObjects];
}
NSString *TTProcess(TTContext *w, NSString *op, id data, NSString *body) {
    if ([op isEqual:@"tool"]) return executable(body);
    if ([op isEqual:@"uri"]) return [NSURL fileURLWithPath:body].absoluteString;
    if ([op isEqual:@"unuri"]) {
        NSURL *url = [NSURL URLWithString:body];
        return url.isFileURL && !url.host.length ? url.path : @"";
    }
    if ([op isEqual:@"scratch"]) {
        char *temp = strdup([NSTemporaryDirectory() stringByAppendingPathComponent:@"tiptoptyp.XXXXXXXX"].fileSystemRepresentation);
        NSString *path = mkdtemp(temp) ? [NSString stringWithUTF8String:temp] : @"";
        free(temp);
        if (path.length) [w.scratch addObject:path];
        return path;
    }
    if ([op isEqual:@"release"]) {
        if ([w.scratch containsObject:body]) {
            [NSFileManager.defaultManager removeItemAtPath:body error:nil];
            [w.scratch removeObject:body];
        }
        return @"";
    }
    if ([op isEqual:@"run"]) {
        if (TTIsolated() && [@[@"/usr/bin/lp", @"/usr/bin/lpstat"] containsObject:data[@"tool"]])
            return @"Printing is disabled during isolated sessions.";
        NSNumber *token = data[@"token"];
        if (!token || w.jobs[token]) return @"Duplicate request.";
        TTTask *job = [TTTask new];
        job.host = w;
        job.token = token;
        job.spec = data;
        job.input = body;
        w.jobs[token] = job;
        [job start];
        return @"";
    }
    if ([op isEqual:@"cancel"]) {
        TTTask *job = w.jobs[data];
        [w.jobs removeObjectForKey:data];
        [job cancel];
        return @"";
    }
    if ([op isEqual:@"rpc"]) {
        TTTask *job = w.jobs[data];
        NSData *bytes = [body dataUsingEncoding:NSUTF8StringEncoding];
        NSString *header = [NSString stringWithFormat:@"Content-Length: %lu\r\n\r\n", (unsigned long)bytes.length];
        NSMutableData *packet = [[header dataUsingEncoding:NSASCIIStringEncoding] mutableCopy];
        [packet appendData:bytes];
        [job write:packet close:NO];
        return @"";
    }
    return nil;
}
