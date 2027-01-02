#import "host.h"
#import <signal.h>
#import <libproc.h>
#import <sys/resource.h>
#import <fcntl.h>
#import <sys/stat.h>
#import <sys/sysctl.h>
#import <unistd.h>

static const NSUInteger outputLimit = 8 * 1024 * 1024;
static const NSUInteger frameLimit = 32 * 1024 * 1024;
static const int64_t terminationGrace = 600 * NSEC_PER_MSEC;

// Removing a token revokes delivery immediately. The launch worker still
// owns its child through waitUntilExit, even if the window has gone away.
static dispatch_group_t processLifetimes(void) {
    static dispatch_group_t group;
    static dispatch_once_t once;
    dispatch_once(&once, ^{ group = dispatch_group_create(); });
    return group;
}

static NSString *decoded(NSData *data) {
    return [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding]
        ?: [[NSString alloc] initWithData:data encoding:NSISOLatin1StringEncoding] ?: @"";
}
static NSString *resolveExecutable(NSString *tool, BOOL *bundled) {
    if (bundled) *bundled = NO;
    NSFileManager *fm = NSFileManager.defaultManager;
    if (tool.isAbsolutePath) return [fm isExecutableFileAtPath:tool] ? tool : @"";
    if (!tool.length || [tool containsString:@"/"]) return @"";
    NSString *key = [@"TIPTOPTYP_" stringByAppendingString:[tool.uppercaseString stringByReplacingOccurrencesOfString:@"-" withString:@"_"]];
    NSString *override = NSProcessInfo.processInfo.environment[key];
    if (override.isAbsolutePath && [fm isExecutableFileAtPath:override]) return override;
    NSString *packaged = TTBundledTool(tool);
    if (TTStandalone() && packaged) {
        if (bundled) *bundled = YES;
        return packaged;
    }
    if (packaged && [fm isExecutableFileAtPath:packaged]) {
        if (bundled) *bundled = YES;
        return packaged;
    }
    NSMutableArray *paths = [NSMutableArray arrayWithArray:[NSProcessInfo.processInfo.environment[@"PATH"] componentsSeparatedByString:@":"]];
    [paths addObjectsFromArray:@[@"/Library/TeX/texbin", @"/opt/homebrew/bin", @"/usr/local/bin", @"/usr/bin", @"/bin"]];
    for (NSString *dir in paths) {
        if (!dir.isAbsolutePath) continue;
        NSString *file = [dir stringByAppendingPathComponent:tool];
        if ([fm isExecutableFileAtPath:file]) return file;
    }
    return @"";
}
static NSString *executable(NSString *tool) {
    BOOL bundled;
    NSString *path=resolveExecutable(tool,&bundled);
    return bundled ? TTPrepareTool(path) : path;
}

// The universal /usr/bin/git shim loads libxcrun from the developer tools.
// Some ARM installations have no Intel slice of that library. Only change
// the launch architecture for that shim when the worker runs under Rosetta.
static BOOL appleGitUnderRosetta(void) {
#if defined(__x86_64__)
    int translated = 0;
    size_t length = sizeof(translated);
    if (sysctlbyname("sysctl.proc_translated", &translated, &length, NULL, 0) || translated != 1) return NO;
    NSString *path = NSProcessInfo.processInfo.environment[@"PATH"];
    for (NSString *dir in [path componentsSeparatedByString:@":"]) {
        if (!dir.isAbsolutePath) return NO;
        NSString *file = [dir stringByAppendingPathComponent:@"git"];
        if ([NSFileManager.defaultManager isExecutableFileAtPath:file]) return [file isEqual:@"/usr/bin/git"];
    }
#endif
    return NO;
}

// Some compilers can invoke helpers only by name. Install adapters in the
// build's own directory. The shell receives each configured word literally.
static NSString *shellWord(NSString *value) {
    return [NSString stringWithFormat:@"'%@'", [value stringByReplacingOccurrencesOfString:@"'" withString:@"'\\''"]];
}
static NSString *pairedPackage(NSString *binary) {
    NSString *bin = binary.stringByResolvingSymlinksInPath.stringByDeletingLastPathComponent.stringByDeletingLastPathComponent;
    if (![bin.lastPathComponent isEqual:@"bin"]) return nil;
    return [bin.stringByDeletingLastPathComponent stringByAppendingPathComponent:@"texmf-dist/tex/latex/biblatex"];
}

// Invalidate on tool replacement even when the configured path is a
// stable symlink. Only the digest goes to disk, never argv or environment.
static NSArray *toolStamp(NSString *path) {
    struct stat s;
    if (!path.length || stat(path.fileSystemRepresentation, &s) || !S_ISREG(s.st_mode)) return @[];
    return @[path.stringByResolvingSymlinksInPath,@(s.st_dev),@(s.st_ino),@(s.st_size),
        @(s.st_mtimespec.tv_sec),@(s.st_mtimespec.tv_nsec)];
}
static NSString *pairIdentity(TTDict spec) {
    NSString *biber = executable(spec[@"adapter"][@"program"]);
    NSArray *engine = toolStamp(resolveExecutable(spec[@"engine"],NULL)), *tool = toolStamp(biber);
    if (!engine.count || !tool.count) return @"";
    NSString *package = [pairedPackage(biber) stringByAppendingPathComponent:@"biblatex.sty"];
    NSString *local = [spec[@"entry"] stringByDeletingLastPathComponent];
    NSArray *identity = @[spec,engine,tool,toolStamp(package),
        toolStamp([local stringByAppendingPathComponent:@"biblatex.sty"])];
    return TTDataDigest([NSJSONSerialization dataWithJSONObject:identity options:NSJSONWritingSortedKeys error:nil]);
}

// Only copy the package paired with the configured Biber executable. It
// has to declare the exact control-file version requested in the failure.
static NSString *stageBiblatex(TTDict spec) {
    NSString *protocol = spec[@"bcf"];
    if (!protocol.length) return nil;
    NSString *failed = @"No compatible BibLaTeX found for this Biber. Choose a matching executable in Tools → Biber options.";
    NSString *binary = nil;
    for (TTDict tool in spec[@"tools"]) if ([tool[@"name"] isEqual:@"biber"]) binary = executable(tool[@"program"]);
    NSString *package = pairedPackage(binary);
    if (!package) return failed;
    NSString *shadow = [spec[@"stage"] stringByAppendingPathComponent:spec[@"entry"]].stringByDeletingLastPathComponent;
    NSString *main = [shadow stringByAppendingPathComponent:@"biblatex.sty"];
    NSFileManager *fm = NSFileManager.defaultManager;
    if ([fm fileExistsAtPath:main]) {
        return @"This project supplies biblatex.sty. Choose a compatible Biber under Tools → Biber options.";
    }
    NSString *version = [NSString stringWithFormat:@"\\def\\blx@bcfversion{%@}",protocol];
    NSString *style = [package stringByAppendingPathComponent:@"biblatex.sty"];
    NSFileHandle *file = [NSFileHandle fileHandleForReadingAtPath:style];
    NSData *header = [file readDataUpToLength:8192 error:nil];
    [file closeFile];
    if (!header || ![decoded(header) containsString:version]) return failed;
    unsigned long long bytes = 0, count = 0;
    NSArray *extensions = @[@"sty",@"def",@"bbx",@"cbx",@"lbx",@"dbx"];
    for (NSString *sub in @[@"",@"bbx",@"cbx",@"lbx"]) {
        NSString *path = [package stringByAppendingPathComponent:sub];
        struct stat directory;
        if (lstat(path.fileSystemRepresentation,&directory) || !S_ISDIR(directory.st_mode)) continue;
        for (NSString *name in [fm contentsOfDirectoryAtPath:path error:nil]) {
            if (![extensions containsObject:name.pathExtension]) continue;
            NSString *from = [path stringByAppendingPathComponent:name];
            NSString *to = [shadow stringByAppendingPathComponent:name];
            struct stat entry;
            if (lstat(from.fileSystemRepresentation,&entry) || !S_ISREG(entry.st_mode)) continue;
            bytes += entry.st_size;
            if (++count > 1024 || bytes > 16*1024*1024) return @"BibLaTeX exceeds the private package size limit.";
            if (![fm fileExistsAtPath:to] && ![fm copyItemAtPath:from toPath:to error:nil]) return failed;
        }
    }
    return [fm fileExistsAtPath:main] ? nil : failed;
}

static NSString *prepareTools(TTDict spec, NSString **directory) {
    NSArray *tools = spec[@"tools"];
    if (!tools.count) return nil;
    NSString *stage = spec[@"stage"];
    if (!stage.isAbsolutePath || ![stage.lastPathComponent isEqual:@"project"]) return @"Missing tool staging directory.";
    NSString *bin = [stage.stringByDeletingLastPathComponent stringByAppendingPathComponent:@"tools"];
    if ([spec[@"retry"] length]) {
        *directory = bin;
        return [spec[@"retry"] isEqual:@"package"] ? stageBiblatex(spec) : nil;
    }
    if (mkdir(bin.fileSystemRepresentation,0700)) return @"Could not create the private tool directory.";
    for (TTDict tool in tools) {
        NSString *name = tool[@"name"];
        if (![@[@"pdflatex",@"xelatex",@"lualatex",@"bibtex",@"biber"] containsObject:name]) return @"Invalid TeX adapter.";
        NSString *program = executable(tool[@"program"]);
        NSMutableString *script = [NSMutableString stringWithString:@"#!/bin/sh\n"];
        if (!program.length) {
            // An optional bibliography program may be absent on machines
            // where the current project has no bibliography.
            [script appendFormat:@"echo '%@ is not installed or executable.' >&2\nexit 127\n",name];
        } else {
            if ([tool[@"program"] isEqual:@"biber"] || [program.lastPathComponent isEqual:@"biber"]) {
                NSString *helper = [TTBase() stringByAppendingPathComponent:@"blood/services/biber.sh"];
                [script appendFormat:@"exec /bin/sh %@ %@ %@",shellWord(helper),shellWord(bin),shellWord(program)];
            } else [script appendFormat:@"exec %@",shellWord(program)];
            for (NSString *arg in tool[@"args"]) [script appendFormat:@" %@",shellWord(arg)];
            [script appendString:@" \"$@\"\n"];
        }
        NSString *file = [bin stringByAppendingPathComponent:name];
        if (![script writeToFile:file atomically:YES encoding:NSUTF8StringEncoding error:nil] || chmod(file.fileSystemRepresentation,0700))
            return @"Could not prepare a TeX helper.";
    }
    *directory = bin;
    return stageBiblatex(spec);
}

// Accessed only on the main queue, including after cancellation. A
// cancelled compiler can still be terminating while its window is gone.
static NSUInteger texTasks;

static BOOL privateFolder(NSString *path) {
    struct stat entry;
    return !lstat(path.fileSystemRepresentation, &entry) && S_ISDIR(entry.st_mode)
        && entry.st_uid == getuid() && !(entry.st_mode & 0022);
}
static BOOL cacheName(NSString *value, NSString *prefix, NSUInteger length) {
    if (![value hasPrefix:prefix] || value.length <= prefix.length) return NO;
    NSString *suffix = [value substringFromIndex:prefix.length];
    NSCharacterSet *hex = [NSCharacterSet characterSetWithCharactersInString:@"0123456789abcdefABCDEF"];
    return (!length || suffix.length == length) && [suffix rangeOfCharacterFromSet:hex.invertedSet].location == NSNotFound;
}
static NSString *clearBiberCache(TTContext *w, NSString *scratch, NSString *reported) {
    NSString *invalid = @"Biber did not report a private runtime cache. No files were removed.";
    if (texTasks) return @"Wait for the TeX build to finish before clearing Biber’s cache.";
    if (![w.scratch containsObject:scratch] || !reported.isAbsolutePath) return invalid;
    NSString *root = (TTIsolated() ? scratch : NSTemporaryDirectory()).stringByResolvingSymlinksInPath;
    NSString *parent = reported.stringByDeletingLastPathComponent;
    if (!privateFolder(reported) || !privateFolder(parent) ||
        !cacheName(reported.lastPathComponent, @"cache-", 40) || !cacheName(parent.lastPathComponent, @"par-", 0)) return invalid;
    NSString *expected = [[root stringByAppendingPathComponent:parent.lastPathComponent] stringByAppendingPathComponent:reported.lastPathComponent];
    if (![expected isEqual:reported.stringByResolvingSymlinksInPath]) return invalid;
    for (NSString *name in @[@"biber",@"inc/lib/Biber.pm"]) {
        NSString *file = [expected stringByAppendingPathComponent:name];
        struct stat st;
        if (![file isEqual:file.stringByResolvingSymlinksInPath] || lstat(file.fileSystemRepresentation,&st)
            || !S_ISREG(st.st_mode) || st.st_uid != getuid()) return invalid;
    }
    NSString *retired = [scratch stringByAppendingPathComponent:@"retired-biber"];
    if (renamex_np(expected.fileSystemRepresentation,retired.fileSystemRepresentation,RENAME_EXCL))
        return @"Could not retire the Biber cache. Close other builds and retry.";
    // Scratch release removes this one leaf. Other PAR programs and the
    // user's TeX packages are outside it.
    return @"ok";
}

@interface TTTask : NSObject
@property (weak) TTContext *host;
@property NSTask *task;
@property NSNumber *token;
@property TTDict spec;
@property NSString *input;
@property NSData *imageBytes;
@property NSUInteger imageLimit;
@property (copy) void (^decodedImage)(NSData *);
@property NSFileHandle *writer;
@property dispatch_queue_t writes;
@property (atomic) BOOL cancelled, retiring;
@property dispatch_semaphore_t stopped;
@property BOOL lsp, usesTeX;
@property dispatch_group_t group;
@property NSString *failure;
@property NSMutableData *output, *errors;
@property NSTimer *timeout;
- (void)start;
- (void)cancel;
- (void)retire;
- (void)write:(NSData *)bytes close:(BOOL)close;
@end

@implementation TTTask
- (void)retire {
    if (!self.stopped) { [self cancel]; return; }
    // The project worker reads EOF, closes its private browser and waits
    // for the profile lock to be released before its own task can exit.
    // Completion is signalled off the main queue by the launch task.
    [self.timeout invalidate];
    if (self.lsp) {
        self.retiring = YES;
        [self write:nil close:YES];
    }
    int64_t grace = MIN(4000, [self.spec[@"close_stream_ms"] unsignedIntegerValue]);
    if (dispatch_semaphore_wait(self.stopped, dispatch_time(DISPATCH_TIME_NOW, grace*NSEC_PER_MSEC)))
        [self cancel];
}
- (void)cancel {
    self.cancelled = YES;
    [self.timeout invalidate];
    NSTask *process = self.task;
    if (!process.running) return;
    pid_t pid = process.processIdentifier;
    if (pid <= 1) return;
    kill(getpgid(pid) == pid ? -pid : pid, SIGTERM);
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, terminationGrace), dispatch_get_global_queue(QOS_CLASS_UTILITY, 0), ^{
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
    const NSUInteger maxBytes = self.imageLimit && buffer == self.output ? self.imageLimit :
        buffer == self.output && [[self.spec[@"args"] firstObject] isEqual:@"--history-read"] ? 32 * 1024 * 1024 :
        [self.spec[@"large_output"] boolValue] ||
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
    if (self.stopped) dispatch_semaphore_signal(self.stopped);
    dispatch_async(dispatch_get_main_queue(), ^{
        [self.timeout invalidate];
        if (self.usesTeX) { self.usesTeX = NO; texTasks--; }
        if (self.host.jobs[self.token] != self) return;
        [self.host.jobs removeObjectForKey:self.token];
        if (self.decodedImage) {
            BOOL ok = !self.cancelled && !status && !self.failure && self.output.length == self.imageLimit;
            self.decodedImage(ok ? self.output : nil);
            self.decodedImage = nil;
            return;
        }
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
    self.usesTeX = [self.spec[@"tex_project"] boolValue];
    if (self.usesTeX) texTasks++;
    self.output = [NSMutableData data];
    self.errors = [NSMutableData data];
    self.group = dispatch_group_create();
    self.writes = dispatch_queue_create("tiptoptyp.input", DISPATCH_QUEUE_SERIAL);
    self.lsp = [self.spec[@"lsp"] boolValue];
    // Allow a pending local checkpoint to flush after its document closes.
    if ((self.lsp || [[self.spec[@"args"] firstObject] isEqual:@"--history-write"]) && [self.spec[@"close_stream_ms"] unsignedIntegerValue])
        self.stopped = dispatch_semaphore_create(0);
    NSTimeInterval timeout = [self.spec[@"seconds"] doubleValue];
    if (timeout > 0) {
        __weak TTTask *weak = self;
        self.timeout = [NSTimer scheduledTimerWithTimeInterval:timeout repeats:NO block:^(NSTimer *timer) {
            weak.failure = @"Tool timed out.";
            [weak cancel];
        }];
    }
    dispatch_group_async(processLifetimes(), dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
        @autoreleasepool {
            NSString *tool = self.spec[@"tool"];
            NSString *binary = executable(tool);
            if (!binary.length) { self.failure = [NSString stringWithFormat:@"%@ is not installed or executable.", tool]; [self finish:127]; return; }
            NSString *error = [self.spec[@"retry"] length] ? nil : [self mirror];
            NSString *privateTools = nil;
            if (!error && !self.cancelled) error = prepareTools(self.spec, &privateTools);
            if (error || self.cancelled || self.retiring) { self.failure = error ?: @"Cancelled"; [self finish:1]; return; }
            NSInteger passes = MIN(4, MAX(1, [self.spec[@"passes"] integerValue]));
            NSInteger status = 1;
            NSMutableArray *args = [self.spec[@"args"] mutableCopy];
            NSFileHandle *lease=nil;
            if ([tool isEqual:@"/bin/sh"] && args.count>=2 &&
                [args[0] isEqual:[TTBase() stringByAppendingPathComponent:@"blood/services/ltex.sh"]]) {
                lease=TTResourceLease(args);
                if (!lease) { self.failure=@"LTeX+ resources are unavailable or busy."; [self finish:1];return; }
            }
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
                if (lease) {
                    env[@"TIPTOPTYP_LTEX_HOME"]=TTHelpers();
                    env[@"TIPTOPTYP_LTEX_ARCH"]=@TT_CPU;
                }
                if ([self.spec[@"private_par"] boolValue]) {
                    NSString *folder = [self.spec[@"stage"] stringByDeletingLastPathComponent];
                    NSString *privateCache = [folder stringByAppendingPathComponent:@"biber-cache"];
                    if (![NSFileManager.defaultManager createDirectoryAtPath:privateCache withIntermediateDirectories:YES attributes:nil error:nil]) {
                        self.failure = @"Cannot create a private Biber cache.";
                        break;
                    }
                    [env removeObjectForKey:@"PAR_TMPDIR"];
                    env[@"PAR_GLOBAL_TMPDIR"] = privateCache;
                }
                if (privateTools) env[@"PATH"] = [NSString stringWithFormat:@"%@:%@", privateTools, env[@"PATH"]];
                task.environment = env;
                if ([self.spec[@"cwd"] length]) task.currentDirectoryURL = [NSURL fileURLWithPath:self.spec[@"cwd"] isDirectory:YES];
                NSPipe *input = [NSPipe pipe], *output = [NSPipe pipe], *errors = [NSPipe pipe];
                task.standardInput = input;
                task.standardOutput = output;
                task.standardError = errors;
                self.writer = input.fileHandleForWriting;
                fcntl(self.writer.fileDescriptor, F_SETNOSIGPIPE, 1);
                self.task = task;
                if (self.cancelled || self.retiring) break;
                NSError *launchError;
                if (![task launchAndReturnError:&launchError]) { self.failure = launchError.localizedDescription; break; }
                if (self.cancelled) [self cancel];
                [self drain:output.fileHandleForReading into:self.output frames:self.lsp];
                [self drain:errors.fileHandleForReading into:self.errors frames:NO];
                if (![self.spec[@"mirror"] length]) [self write:self.imageBytes ?: [self.input dataUsingEncoding:NSUTF8StringEncoding] close:!self.lsp];
                else [self write:nil close:YES];
                self.input = @"";
                if (self.retiring) [self write:nil close:YES];
                [task waitUntilExit];
                status = task.terminationStatus;
                dispatch_group_wait(self.group, DISPATCH_TIME_FOREVER);
                if (status) break;
            }
            [lease closeFile];
            if (snapshot) unlink(snapshot.fileSystemRepresentation);
            [self finish:status];
        }
    });
}
@end

// One explicit sample of the editor and its descendants. Children of a
// launcher inherit its feature, even if the launcher is a custom script.
// The Blood UI receives neither process identifiers nor command lines.
NSString *TTFootprint(NSArray<TTContext *> *contexts) {
    enum { limit = 128 };
    NSMutableDictionary<NSNumber *, NSString *> *features = [NSMutableDictionary dictionary];
    for (TTContext *context in contexts) {
        for (TTTask *job in context.jobs.allValues) {
            NSTask *task = job.task;
            if (task.running) features[@(task.processIdentifier)] = job.spec[@"feature"] ?: @"Other";
        }
    }
    pid_t pids[limit] = { getpid() };
    NSMutableArray<NSString *> *owners = [NSMutableArray arrayWithObject:@"Editor"];
    NSMutableArray *rows = [NSMutableArray array];
    BOOL partial = NO;
    for (NSUInteger i = 0; i < owners.count; i++) {
        struct rusage_info_v0 usage;
        if (proc_pid_rusage(pids[i], RUSAGE_INFO_V0, (rusage_info_t *)&usage) == 0) {
            [rows addObject:@{@"feature":owners[i], @"bytes":@(usage.ri_phys_footprint)}];
        } else {
            partial = YES;
        }
        pid_t children[limit];
        int n = proc_listchildpids(pids[i], children, sizeof(children));
        if (n < 0) { partial = YES; continue; }
        for (int j = 0; j < n; j++) {
            if (owners.count == limit) { partial = YES; break; }
            pid_t pid = children[j];
            struct proc_bsdshortinfo info;
            if (pid <= 1 || proc_pidinfo(pid, PROC_PIDT_SHORTBSDINFO, 0, &info, sizeof(info)) != sizeof(info)
                || info.pbsi_ppid != (uint32_t)pids[i]) {
                partial = YES;
                continue;
            }
            BOOL seen = NO;
            for (NSUInteger k = 0; k < owners.count; k++) if (pids[k] == pid) { seen = YES; break; }
            if (seen) { partial = YES; continue; }
            pids[owners.count] = pid;
            [owners addObject:i == 0 ? (features[@(pid)] ?: @"Other") : owners[i]];
        }
    }
    return TTJSON(@{@"rows":rows, @"partial":@(partial)});
}

// Worker tokens use the negative of the raster ticket. Workspace process
// tickets are positive. The decoder never receives a filesystem path.
dispatch_block_t TTDecodePicture(TTContext *host, NSData *data, NSNumber *ticket, NSUInteger width,
                                NSUInteger height, void (^completion)(NSData *)) {
    TTTask *job = [TTTask new];
    job.host = host;
    job.token = @(-ticket.longLongValue);
    job.spec = @{@"feature": @"Images", @"tool": NSBundle.mainBundle.executablePath, @"seconds": @15, @"env": @{},
                 @"args": @[@"--image-worker", @(width).stringValue, @(height).stringValue]};
    job.input = @"";
    job.imageBytes = data;
    job.imageLimit = width*height*4;
    job.decodedImage = completion;
    host.jobs[job.token] = job;
    [job start];
    __weak TTTask *weak = job;
    return ^{ [weak cancel]; };
}

void TTStopTasks(TTContext *w, BOOL lastWindow) {
    for (TTTask *job in w.jobs.allValues) [job retire];
    [w.jobs removeAllObjects];
    // Quitting used to tear down the queue before the SIGKILL fallback
    // could fire. Give all outstanding launches (including previously
    // cancelled ones) one shared deadline. No main-queue reply is needed.
    if (lastWindow)
        dispatch_group_wait(processLifetimes(), dispatch_time(DISPATCH_TIME_NOW, 2 * terminationGrace));
    for (NSString *path in w.scratch) [NSFileManager.defaultManager removeItemAtPath:path error:nil];
    [w.scratch removeAllObjects];
}
NSString *TTProcess(TTContext *w, NSString *op, id data, NSString *body) {
    if ([op isEqual:@"biber.identity"]) return pairIdentity(data);
    if ([op isEqual:@"tool"]) return resolveExecutable(body,NULL);
    if ([op isEqual:@"tool.prepare"]) return executable(body);
    if ([op isEqual:@"tool.resolve"]) {
        BOOL bundled;
        NSString *path = resolveExecutable(body, &bundled);
        return TTJSON(@{@"path": path, @"bundled": @(bundled)});
    }
    if ([op isEqual:@"appleGitUnderRosetta"]) return appleGitUnderRosetta() ? @"yes" : @"";
    if ([op isEqual:@"gitCeilings"]) return NSProcessInfo.processInfo.environment[@"GIT_CEILING_DIRECTORIES"] ?: @"";
    if ([op isEqual:@"biber.busy"]) return texTasks ? @"yes" : @"";
    if ([op isEqual:@"biber.clear"]) return clearBiberCache(w,data,body);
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
        [job retire];
        return @"";
    }
    return nil;
}

// Blood supplies UTF-8. Frame the exact bytes and own the packet before the
// serialized writer leaves the UI thread. A full sync can contain an entire
// document and need never be converted to UTF-16 and back.
void TTWriteRPC(TTContext *w, NSNumber *token, const uint8_t *bytes, size_t size) {
    TTTask *job = w.jobs[token];
    if (!job) return;
    NSData *header = [[NSString stringWithFormat:@"Content-Length: %zu\r\n\r\n", size]
                      dataUsingEncoding:NSASCIIStringEncoding];
    NSMutableData *packet = [NSMutableData dataWithCapacity:header.length + size];
    [packet appendData:header];
    [packet appendBytes:bytes length:size];
    [job write:packet close:NO];
}
