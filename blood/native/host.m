#import "host.h"
#ifdef TTT_APPLE_MODEL
#import "TTAppleModel.h"
#endif
#import <fcntl.h>
#import <unistd.h>

static NSMutableDictionary<NSNumber *, TTContext *> *windows;
static NSMutableArray<NSDictionary *> *queue;
static TTContext *current;
static NSData *response;
static NSString *payload;

NSString *TTJSON(id value) {
    NSData *data = [NSJSONSerialization dataWithJSONObject:value options:NSJSONWritingFragmentsAllowed error:nil];
    return data ? [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding] : @"";
}
id TTParse(NSString *text) {
    return text.length ? [NSJSONSerialization JSONObjectWithData:[text dataUsingEncoding:NSUTF8StringEncoding]
                                                        options:NSJSONReadingFragmentsAllowed error:nil] : nil;
}
NSString *TTBase(void) {
    static NSString *base;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        NSString *path = NSBundle.mainBundle.resourcePath;
        if (TTStandalone()) { base = path; return; }
        if (![[NSFileManager defaultManager] fileExistsAtPath:[path stringByAppendingPathComponent:@"assets/icons"]]) {
            path = NSBundle.mainBundle.executablePath.stringByResolvingSymlinksInPath.stringByDeletingLastPathComponent;
            for (int i = 0; i < 4; i++) {
                if ([[NSFileManager defaultManager] fileExistsAtPath:[path stringByAppendingPathComponent:@"assets/icons"]]) break;
                path = path.stringByDeletingLastPathComponent;
            }
        }
        base = path;
    });
    return base;
}

// Blood UI's public inbox wakes a blocked Window.poll on job completion.
// Offscreen sessions pump only Foundation's run loop and never open a window.
extern uint64_t blood_ui_post_event(uint64_t, uint64_t, uint64_t, int64_t, int64_t);
static uint64_t wakeTarget;
static BOOL isolated, drive, waiting, pumping;
static dispatch_semaphore_t admitted;

BOOL TTIsolated(void) { return isolated; }

static char appearanceObservation;
@implementation TTContext
// Foundation delivers defaults changes on the writer's thread. Route
// notifications through the ordinary window queue and re-read the current
// preference on delivery. A departed window cannot enqueue work.
- (void)observeValueForKeyPath:(NSString *)path ofObject:(id)object
                       change:(NSDictionary *)change context:(void *)token {
    if (token != &appearanceObservation) {
        [super observeValueForKeyPath:path ofObject:object change:change context:token];
        return;
    }
    __weak TTContext *owner = self;
    dispatch_async(dispatch_get_main_queue(), ^{
        TTEnqueue(owner, @"system.appearance", nil, nil, NSMakeRange(0,0), 0);
    });
}
- (void)watchAppearance:(NSUserDefaults *)defaults {
    if (_appearanceSource == defaults) return;
    [_appearanceSource removeObserver:self forKeyPath:@"AppleInterfaceStyle" context:&appearanceObservation];
    _appearanceSource = defaults;
    [defaults addObserver:self forKeyPath:@"AppleInterfaceStyle" options:0 context:&appearanceObservation];
}
- (void)dealloc {
    [_appearanceSource removeObserver:self forKeyPath:@"AppleInterfaceStyle" context:&appearanceObservation];
}
- (instancetype)init {
    if (!(self = [super init])) return nil;
    _jobs = [NSMutableDictionary dictionary];
    _scratch = [NSMutableSet set];
    _timers = [NSMutableDictionary dictionary];
    _frames = [NSMutableDictionary dictionary];
    return self;
}
- (NSString *)shellPlan:(NSString *)root {
    if (TTIsolated() && !self.shellHome) self.shellHome = TTProcess(self,@"scratch",nil,@"");
    NSString *home = TTIsolated() ? self.shellHome : NSHomeDirectory();
    if (!home.length) return @"";
    NSString *program = TTIsolated() ? @"/bin/sh" : NSProcessInfo.processInfo.environment[@"SHELL"];
    if (![program hasPrefix:@"/"] || ![NSFileManager.defaultManager isExecutableFileAtPath:program]) program = @"/bin/zsh";
    return TTJSON(@{@"program":program,@"cwd":root.length ? root : home,@"home":home,@"isolated":@(TTIsolated())});
}
@end

void TTOpen(NSArray<NSString *> *args) {
    if (isolated) return;
    NSTask *task = [NSTask new];
    task.executableURL = [NSURL fileURLWithPath:@"/usr/bin/open"];
    task.arguments = args;
    task.standardInput = NSFileHandle.fileHandleWithNullDevice;
    [task launchAndReturnError:nil];
}

void TTEnqueue(TTContext *w, NSString *action, NSString *value, NSString *body, NSRange range, uint64_t token) {
    NSCAssert(NSThread.isMainThread, @"One producer on the main queue");
    if (!w || windows[@(w.identifier)] != w) return;
    BOOL wake = !queue.count;
    NSDictionary *header = @{@"window": @(w.identifier), @"owner": @(w.owner), @"action": action,
                             @"value": value ?: @"", @"start": @(range.location), @"length": @(range.length),
                             @"token": @(token)};
    [queue addObject:@{@"header":header, @"body":[body copy] ?: @""}];
    if (!wake) return;
    if (pumping) CFRunLoopStop(CFRunLoopGetMain());
    else if (wakeTarget) blood_ui_post_event(wakeTarget, 206, 0, 0, 0);
}

// Open With and Dock drops belong to the application. They can arrive
// inside the creation of its first window, before a context exists.
static NSMutableArray<NSString *> *opening;
static id openObserver, dragObserver;
static BOOL dropSuspended;
static BOOL receiveOpenURLs(NSArray<NSURL *> *urls) {
    NSArray<NSString *> *paths=TTFilePaths(urls);
    if (!paths.count) return NO;
    for (NSString *path in paths) {
        if (current) TTEnqueue(current,@"system.open",path,nil,NSMakeRange(0,0),0);
        else if (opening.count<256) [opening addObject:path];
    }
    return YES;
}
NSArray<NSString *> *TTFilePaths(NSArray<NSURL *> *urls) {
    if (![urls isKindOfClass:NSArray.class] || !urls.count || urls.count>256) return @[];
    NSMutableOrderedSet<NSString *> *paths=[NSMutableOrderedSet orderedSet];
    for (NSURL *url in urls) {
        if (![url isKindOfClass:NSURL.class] || !url.isFileURL ||
            (url.host.length && ![url.host.lowercaseString isEqual:@"localhost"])) continue;
        NSString *path=url.path;
        if (path.isAbsolutePath && path.length<PATH_MAX && ![path containsString:@"\0"])
            [paths addObject:path];
    }
    return paths.array;
}
static void observeOpen(void) {
    NSNotificationCenter *center=NSNotificationCenter.defaultCenter;
    if (openObserver) [center removeObserver:openObserver];
    if (dragObserver) [center removeObserver:dragObserver];
    opening=[NSMutableArray array];
    if (!isolated) dragObserver=[center addObserverForName:@"BloodUIFileDrag" object:nil
        queue:NSOperationQueue.mainQueue usingBlock:^(NSNotification *n) {
            if (dropSuspended || ![n.object isKindOfClass:NSMutableDictionary.class]) return;
            NSMutableDictionary *request=n.object;
            uint64_t handle=[request[@"host"] unsignedLongLongValue];
            if (!handle) return;
            for (TTContext *w in windows.objectEnumerator) if (w.inputHost==handle) {
                request[@"accepted"]=@(TTFileDrag(w,request[@"phase"],request));
                break;
            }
        }];
    if (!isolated) openObserver=[center addObserverForName:@"BloodUIOpenFileURLs" object:nil
            queue:NSOperationQueue.mainQueue usingBlock:^(NSNotification *n) { receiveOpenURLs(n.object); }];
}

static NSString *nextEvent(BOOL block) {
    for (;;) @autoreleasepool {
        while (queue.count) {
            TTDict message = queue.firstObject;
            [queue removeObjectAtIndex:0];
            if (!windows[message[@"header"][@"window"]]) {
                if ([message[@"header"][@"action"] isEqual:@"system.open"] && windows.count)
                    TTEnqueue(windows.allValues.firstObject,@"system.open",message[@"header"][@"value"],nil,NSMakeRange(0,0),0);
                continue;
            }
            payload = message[@"body"];
            return TTJSON(message[@"header"]);
        }
        if (!block) return @"";
        pumping = YES;
        CFRunLoopRunInMode(kCFRunLoopDefaultMode,3600,true);
        pumping = NO;
    }
}

static const size_t frameLimit = 4 * 1024 * 1024;
static NSArray *readCommand(NSString *line) {
    if (!line) return nil;
    if ([line hasSuffix:@"\n"]) line = [line substringToIndex:line.length-1];
    if ([line hasSuffix:@"\r"]) line = [line substringToIndex:line.length-1];
    if ([line hasPrefix:@"["]) {
        id parsed = TTParse(line);
        if (![parsed isKindOfClass:NSArray.class] || [parsed count] > 16) return nil;
        NSMutableArray *args = [NSMutableArray new];
        for (id field in parsed) {
            if (![field isKindOfClass:NSString.class] && ![field isKindOfClass:NSNumber.class]) return nil;
            [args addObject:[field description]];
        }
        return args;
    }
    NSRange gap = [line rangeOfString:@" "];
    if (gap.location == NSNotFound) return @[line];
    NSString *op = [line substringToIndex:gap.location];
    if ([@[@"text",@"type",@"open",@"button",@"focus",@"paste",@"command",@"save-as"] containsObject:op])
        return @[op,[line substringFromIndex:NSMaxRange(gap)]];
    return [line componentsSeparatedByString:@" "];
}

static void startInput(void) {
    if (!drive) return;
    admitted = dispatch_semaphore_create(0);
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED,0), ^{
        // Use read(2) so a client waiting for process exit with stdin still
        // open cannot hold the stdio stream lock across application shutdown.
        char *line = malloc(frameLimit+1);
        size_t used = 0;
        BOOL ended = NO;
        if (!line) exit(1);
        for (;;) @autoreleasepool {
            char *end = memchr(line,'\n',used);
            if (!end && !ended && used <= frameLimit) {
                ssize_t n = read(STDIN_FILENO,line+used,frameLimit+1-used);
                if (n < 0 && errno == EINTR) continue;
                if (n < 0) exit(2);
                if (n) { used += n; continue; }
                ended = YES;
            }
            size_t size = end ? (size_t)(end-line) : used;
            if (size > frameLimit || memchr(line,0,size)) {
                fprintf(stderr,"Invalid input frame. Send at most 4 MiB without literal NUL bytes.\n");
                exit(2);
            }
            BOOL done = ended && !used;
            NSString *input = done ? nil : [[NSString alloc] initWithBytes:line length:size encoding:NSUTF8StringEncoding];
            NSArray *args = readCommand(input);
            size_t consumed = size + (end ? 1 : 0);
            used -= consumed;
            memmove(line,line+consumed,used);
            dispatch_async(dispatch_get_main_queue(), ^{
                waiting = !done;
                TTEnqueue(current,done ? @"control.end" : @"control",nil,TTJSON(args ?: @[]),NSMakeRange(0,0),0);
            });
            if (done) break;
            dispatch_semaphore_wait(admitted, DISPATCH_TIME_FOREVER);
        }
        free(line);
    });
}

static void TTDriveReply(TTDict result) {
    if (!drive || !waiting) return;
    waiting = NO;
    if (![result isKindOfClass:NSDictionary.class]) result = @{@"error":@"Invalid reply"};
    NSMutableDictionary *reply = result.mutableCopy;
    reply[@"ok"] = [NSNumber numberWithBool:!reply[@"error"]];
    reply[@"active"] = @NO;
    reply[@"isolated"] = @(isolated);
    fprintf(stdout,"%s\n",TTJSON(reply).UTF8String);
    fflush(stdout);
    dispatch_semaphore_signal(admitted);
}

static NSString *dispatchMessage(NSString *op, id data, NSString *body) {
    if ([op isEqual:@"driveReply"]) { TTDriveReply(TTParse(body)); return @""; }
    if ([op isEqual:@"isolate"]) { isolated = YES; drive = [body isEqual:@"drive"]; return @""; }
    if ([op hasPrefix:@"fonts."]) return TTFonts(op,data);
    if ([op hasPrefix:@"history."]) return TTHistory(op,data,body);
    if ([op hasPrefix:@"apple."]) {
#ifdef TTT_APPLE_MODEL
        if ([op isEqual:@"apple.status"]) {
            if (windows && !isolated) [TTAppleModel watch:^{
                for (TTContext *w in windows.allValues)
                    TTEnqueue(w,@"apple.changed",nil,nil,NSMakeRange(0,0),0);
            }];
            return [TTAppleModel status];
        }
        if ([op isEqual:@"apple.reply"] && !isolated && !windows &&
            [NSProcessInfo.processInfo.arguments.lastObject isEqual:@"--assistant-worker"] &&
            [data isKindOfClass:NSString.class] && [data length] && body.length) {
            return TTJSON([TTAppleModel replyTo:data prompt:body]);
        }
#else
        if ([op isEqual:@"apple.status"]) return @"unsupported";
#endif
        return TTJSON(@{@"status":@"unsupported"});
    }
    if ([op hasPrefix:@"web."]) return TTWeb(op,data,body);
    if ([op hasPrefix:@"webkit."]) return TTWebKit(current,op,data,body);
    if ([op hasPrefix:@"overleaf."]) return TTOverleaf(current,op,data,body);
    if ([op isEqual:@"resourceMove"]) { TTMoveResource(current,data);return @""; }
    if ([op hasPrefix:@"github."]) return TTGitHub(op,data,body);
    if ([op isEqual:@"base"]) return TTBase();
    if ([op isEqual:@"helpers"]) return TTHelpers();
    if ([op isEqual:@"toolCache"]) return TTToolCache();
    if ([op isEqual:@"runtime.profile"]) { if (isolated) TTSetRuntimeProfile(body);return @""; }
    if ([op isEqual:@"runtime.probe"]) return [NSFileManager.defaultManager isReadableFileAtPath:TTBundledTool(@"libpdfium.dylib")] ? @"ok" : @"unavailable";
    if ([op isEqual:@"runtime.verify"]) return TTVerifyRuntime();
    if ([op isEqual:@"executable"]) return NSBundle.mainBundle.executablePath;
    if ([op isEqual:@"externalURL"]) {
        NSURL *url = [NSURL URLWithString:body];
        if ([@[@"http",@"https"] containsObject:url.scheme.lowercaseString] && url.host.length) {
            if (TTIsolated()) return url.absoluteString;
            TTOpen(@[url.absoluteString]);
        }
        return @"";
    }
    if ([op isEqual:@"trace"]) {
        static NSUInteger count;
        const char *flag = getenv("TIPTOPTYP_UI_TRACE");
        if (flag && !strcmp(flag, "1") && count < 1024 && body.length < 160) {
            fprintf(stderr, "ui.%s window=%lu\n", body.UTF8String, (unsigned long)current.identifier);
            count++;
        }
        return @"";
    }
    if ([op isEqual:@"start"]) {
        windows = [NSMutableDictionary dictionary];
        queue = [NSMutableArray array];
        observeOpen();
        startInput();
        return @"";
    }
    if ([op isEqual:@"window.host"]) { current.inputHost=[data unsignedLongLongValue];return @""; }
    if ([op isEqual:@"drag.suspend"]) { dropSuspended=[data boolValue];return @""; }
    if ([op isEqual:@"drag.zones"]) {
        current.dropGeneration=[data[@"serial"] unsignedLongLongValue];
        current.dropZones=data[@"zones"];
        current.dragTarget=0;
        return @"";
    }
    if ([op isEqual:@"drive.drag"] && drive && !dropSuspended) {
        NSMutableArray *urls=[NSMutableArray array];
        for (NSString *path in data[@"paths"]) {
            if (![path isKindOfClass:NSString.class] || !path.isAbsolutePath || [path containsString:@"\0"]) return @"invalid";
            [urls addObject:[NSURL fileURLWithPath:path isDirectory:NO]];
        }
        return TTFileDrag(current,body,@{@"urls":urls,@"x":data[@"x"],@"y":data[@"y"]}) ? @"ok" : @"outside";
    }
    if ([op isEqual:@"import.start"]) return TTStartImport(current,data) ? @"ok" : @"busy";
    if ([op isEqual:@"import.cancel"]) return TTCancelImport(current,[data unsignedLongLongValue]) ? @"ok" : @"idle";
    if ([op isEqual:@"drive.finder"] && drive && [data isKindOfClass:NSArray.class]) {
        NSMutableArray *urls=[NSMutableArray array];
        for (NSString *item in data) {
            if (![item isKindOfClass:NSString.class] || !item.isAbsolutePath || [item containsString:@"\0"]) return @"invalid";
            [urls addObject:[NSURL fileURLWithPath:item]];
        }
        return receiveOpenURLs(urls) ? @"ok" : @"invalid";
    }
    if ([op isEqual:@"window"]) {
        current = [TTContext new];
        current.identifier = [data unsignedIntegerValue];
        if (!isolated) [current watchAppearance:NSUserDefaults.standardUserDefaults];
        windows[data] = current;
        for (NSString *path in opening) TTEnqueue(current,@"system.open",path,nil,NSMakeRange(0,0),0);
        [opening removeAllObjects];
        return @"";
    }
    if ([op isEqual:@"target"]) { current = windows[data]; return @""; }
    if ([op isEqual:@"owner"]) {
        if (current.owner != [data unsignedIntegerValue]) TTCancelThumbnail(current,0);
        current.owner = [data unsignedIntegerValue];
        return @"";
    }
    if ([op isEqual:@"thumbnail.cancel"]) { TTCancelThumbnail(current,[data unsignedLongLongValue]);return @""; }
    if ([op isEqual:@"footprint"]) return TTFootprint(windows.allValues);
    if ([op isEqual:@"jobs"]) return @(current.jobs.count).stringValue;
    if ([op isEqual:@"wake"]) { wakeTarget = [data unsignedLongLongValue]; return @""; }
    if ([op isEqual:@"shellPlan"]) return [current shellPlan:body];
    if ([op isEqual:@"statusTime"]) {
        time_t stamp = time(NULL);
        struct tm local;
        localtime_r(&stamp,&local);
        return [NSString stringWithFormat:@"%02d:%02d:%02d",local.tm_hour,local.tm_min,local.tm_sec];
    }
    if ([op isEqual:@"appearance"]) return [[NSUserDefaults.standardUserDefaults stringForKey:@"AppleInterfaceStyle"] isEqual:@"Dark"] ? @"Dark" : @"Light";
    if ([op isEqual:@"close"]) {
        for (NSTimer *timer in current.timers.allValues) [timer invalidate];
        [current watchAppearance:nil];
        current.seedTicket = 0;
        current.seedArchive = nil;
        TTDisconnect(current);
        TTCancelImport(current,0);
        TTCancelThumbnail(current,0);
        for (NSNumber *key in current.writes.allKeys) TTCancelWrite(current,key);
        TTObserveTree(current, nil);
        TTSetObservers(current, @[]);
        TTStopTasks(current, windows.count == 1);
        [windows removeObjectForKey:@(current.identifier)];
        current = windows.allValues.firstObject;
        return @"";
    }
    if ([op isEqual:@"next"]) return nextEvent(isolated);
    if ([op isEqual:@"poll"]) return nextEvent(NO);
    if ([op isEqual:@"payload"]) {
        NSString *result = payload;
        payload = nil;
        return result;
    }
    if ([op isEqual:@"disk.write"]) return TTSubmitWrite(current,data,body);
    if ([op isEqual:@"disk.cancel"]) return TTCancelWrite(current,data) ? @"ok" : @"";
    if ([op isEqual:@"disk.tree"]) return TTObserveTree(current, data) ? @"ok" : @"";
    if ([op isEqual:@"disk.root"]) return TTMovedRoot(current, [data unsignedLongLongValue]);
    if ([op isEqual:@"disk.observe"]) { TTSetObservers(current, data); return @""; }
    if ([op isEqual:@"delay"]) {
        NSString *action = data[@"action"];
        [current.timers[action] invalidate];
        [current.timers removeObjectForKey:action];
        if ([data[@"ms"] integerValue] == 0) return @"";
        NSUInteger owner = current.owner;
        __weak TTContext *weak = current;
        current.timers[action] = [NSTimer scheduledTimerWithTimeInterval:[data[@"ms"] doubleValue] / 1000.0
            repeats:NO block:^(NSTimer *timer) {
                TTContext *w = weak;
                if (w.timers[action] == timer) {
                    [w.timers removeObjectForKey:action];
                    if ([action isEqual:@"follow"] && owner != w.owner) return;
                    TTEnqueue(w, action, nil, nil, NSMakeRange(0, 0), [data[@"token"] unsignedLongLongValue]);
                }
            }];
        return @"";
    }
    if ([op hasPrefix:@"navigation."]) return TTNavigation(current,op,data,body);
    NSString *answer = TTProcess(current, op, data, body);
    if (answer) return answer;
    answer = TTFile(op, data, body);
    if (answer) return answer;
    return TTPDF(current,op,data,body);
}

static NSString *decode(const uint8_t *bytes, size_t n) {
    return n ? [[NSString alloc] initWithBytes:bytes length:n encoding:NSUTF8StringEncoding] : @"";
}

uint64_t ttt_invoke(const uint8_t *op, size_t opLen, const uint8_t *json, size_t jsonLen,
                    const uint8_t *body, size_t bodyLen) {
    @autoreleasepool {
        if (opLen == 3 && !memcmp(op, "rpc", 3)) {
            TTWriteRPC(current, TTParse(decode(json, jsonLen)), body, bodyLen);
            response = nil;
            return 0;
        }
        if (opLen == 13 && !memcmp(op, "encoding.read", 13)) {
            response = TTLegacyBytes(decode(body,bodyLen));
            return response.length;
        }
        if (opLen == 16 && !memcmp(op, "encoding.convert", 16)) {
            response = TTLegacyText(decode(json,jsonLen),body,bodyLen);
            return response.length;
        }
        if (opLen == 16 && !memcmp(op,"thumbnail.pixels",16)) {
            response = TTTakeThumbnail(current,[TTParse(decode(json,jsonLen)) unsignedLongLongValue]);
            return response.length;
        }
        NSString *result = dispatchMessage(decode(op, opLen), TTParse(decode(json, jsonLen)), decode(body, bodyLen));
        response = [result dataUsingEncoding:NSUTF8StringEncoding];
        return response.length;
    }
}
// The UI thread owns the completed frames. Never hand an unowned pointer
// to Blood or keep a rejected raster in the shared response buffer.
static NSData *takeFrame(uint64_t token, uint64_t w, uint64_t h) {
    NSNumber *key = @(token);
    NSData *pixels = current.frames[key];
    [current.frames removeObjectForKey:key];
    if (!w || !h || w>8192 || h>8192 || w*h>18000000 || pixels.length!=w*h*4) return nil;
    return pixels;
}
void ttt_discard_frame(uint64_t token) {
    [current.frames removeObjectForKey:@(token)];
}
uint64_t ttt_frame_bytes(uint64_t token, uint64_t w, uint64_t h) {
    @autoreleasepool {
        response = takeFrame(token,w,h);
        return response.length;
    }
}
// Blood UI copies these rows synchronously to a new Metal texture. The
// window must register the returned slot before encoding the next frame.
extern uint64_t blood_ui_image(uint64_t, uint64_t, const uint8_t *, uint64_t, uint64_t, uint64_t);
uint64_t ttt_upload_frame(uint64_t host, uint64_t token, uint64_t w, uint64_t h) {
    @autoreleasepool {
        NSData *pixels = takeFrame(token,w,h);
        if (!pixels || !host) return 0;
        return blood_ui_image(host,0,pixels.bytes,pixels.length,w,h);
    }
}
void ttt_read(uint8_t *out, size_t len) {
    if (len != response.length) abort();
    if (len) memcpy(out, response.bytes, len);
    response = nil;
}
uint64_t ttt_nanos(void) { return clock_gettime_nsec_np(CLOCK_MONOTONIC_RAW); }

// Readiness notifications are one-shot. The main thread rearms a channel
// after consuming the event or drops it when the matching PTY departs.
@interface TTReadiness : NSObject
@property dispatch_source_t source;
@property BOOL parked;
@end
@implementation TTReadiness
- (void)cancel {
    dispatch_source_cancel(_source);
    if (_parked) dispatch_resume(_source);
}
@end

uint64_t ttt_watch(uint64_t window, uint64_t owner, int32_t fd, uint64_t mask) {
    @autoreleasepool {
        static NSMutableDictionary<NSString *,TTReadiness *> *channels;
        if (!channels) channels = [NSMutableDictionary dictionary];
        __weak TTContext *host = windows[@(window)];
        for (int i=0; i<2; i++) {
            NSString *key = [NSString stringWithFormat:@"%llu/%llu/%d",window,owner,i];
            TTReadiness *channel = channels[key];
            if (!(mask & (1ULL << i))) {
                [channel cancel];
                [channels removeObjectForKey:key];
                continue;
            }
            if (!host || fd < 0) return 0;
            if (channel) {
                if (channel.parked) { channel.parked = NO; dispatch_resume(channel.source); }
                continue;
            }
            int copy = fcntl(fd, F_DUPFD_CLOEXEC, 3);
            if (copy < 0) return 0;
            channel = [TTReadiness new];
            channel.source = dispatch_source_create(i ? DISPATCH_SOURCE_TYPE_WRITE : DISPATCH_SOURCE_TYPE_READ,
                copy,0,dispatch_get_main_queue());
            if (!channel.source) { close(copy); return 0; }
            channels[key] = channel;
            __weak TTReadiness *weak = channel;
            dispatch_source_set_cancel_handler(channel.source,^{ close(copy); });
            dispatch_source_set_event_handler(channel.source,^{
                TTReadiness *ch = weak;
                if (!ch || ch != channels[key] || ch.parked) return;
                ch.parked = YES;
                dispatch_suspend(ch.source);
                TTEnqueue(host,i ? @"terminal.write" : @"terminal.read",nil,nil,NSMakeRange(0,0),owner);
            });
            dispatch_resume(channel.source);
        }
        return 1;
    }
}
