#import "host.h"

static NSMutableDictionary<NSNumber *, TTWindow *> *windows;
static NSMutableArray<NSDictionary *> *queue;
static TTWindow *current;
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
    if (!base) {
        NSString *path = NSBundle.mainBundle.resourcePath;
        if (![[NSFileManager defaultManager] fileExistsAtPath:[path stringByAppendingPathComponent:@"assets/icons"]]) {
            path = NSBundle.mainBundle.executablePath.stringByResolvingSymlinksInPath.stringByDeletingLastPathComponent;
            for (int i = 0; i < 4; i++) {
                if ([[NSFileManager defaultManager] fileExistsAtPath:[path stringByAppendingPathComponent:@"assets/icons"]]) break;
                path = path.stringByDeletingLastPathComponent;
            }
        }
        base = path;
    }
    return base;
}
NSRange TTRange(TTDict dict, NSUInteger limit) {
    NSUInteger start = MIN(limit, [dict[@"start"] unsignedIntegerValue]);
    NSUInteger end = MIN(limit, [dict[@"end"] unsignedIntegerValue]);
    return NSMakeRange(start, MAX(end, start) - start);
}

void TTEnqueue(TTWindow *w, NSString *action, NSString *value, NSString *body, NSRange range, uint64_t token) {
    NSCAssert(NSThread.isMainThread, @"UI queue has one writer");
    if (!w || windows[@(w.identifier)] != w) return;
    BOOL wake = !queue.count;
    if (getenv("TIPTOPTYP_UI_TRACE") && w.traces < 128 && ([@[@"workspace.search",@"workspace.refresh",@"explore"] containsObject:action])) {
        fprintf(stderr,"ui.workspace.action %s window=%lu\n",action.UTF8String,(unsigned long)w.identifier);
        w.traces++;
    }
    TTDict previous = queue.lastObject[@"header"];
    if ([action isEqual:@"selection"] && [previous[@"action"] isEqual:action] &&
        [previous[@"window"] isEqual:@(w.identifier)] && [previous[@"owner"] isEqual:@(w.owner)])
        [queue removeLastObject];
    NSDictionary *header = @{@"window": @(w.identifier), @"owner": @(w.owner), @"action": action,
                             @"value": value ?: @"", @"start": @(range.location), @"length": @(range.length),
                             @"token": @(token)};
    [queue addObject:@{@"header":header, @"body":[body copy] ?: @""}];
    if (wake) {
        NSEvent *event = [NSEvent otherEventWithType:NSEventTypeApplicationDefined location:NSZeroPoint
            modifierFlags:0 timestamp:0 windowNumber:0 context:nil subtype:0 data1:0 data2:0];
        [NSApp postEvent:event atStart:YES];
    }
}

static NSString *nextEvent(void) {
    for (;;) {
        @autoreleasepool {
            if (queue.count) {
                TTDict message = queue.firstObject;
                [queue removeObjectAtIndex:0];
                current = windows[message[@"header"][@"window"]];
                if (!current) continue;
                payload = message[@"body"];
                return TTJSON(message[@"header"]);
            }
            NSEvent *event = [NSApp nextEventMatchingMask:NSEventMaskAny untilDate:NSDate.distantFuture
                                                   inMode:NSDefaultRunLoopMode dequeue:YES];
            if (event && !TTInputEvent(event, current)) [NSApp sendEvent:event];
            [NSApp updateWindows];
        }
    }
}

@interface TTDelegate : NSObject <NSApplicationDelegate>
@end
@implementation TTDelegate
- (NSApplicationTerminateReply)applicationShouldTerminate:(NSApplication *)sender {
    [current perform:@"quit" value:nil];
    return NSTerminateCancel;
}
- (void)application:(NSApplication *)application openURLs:(NSArray<NSURL *> *)urls {
    for (NSURL *url in urls) if (url.isFileURL) [current perform:@"open" value:url.path];
}
- (BOOL)applicationSupportsSecureRestorableState:(NSApplication *)app { return YES; }
@end

static NSString *dispatchMessage(NSString *op, id data, NSString *body) {
    if ([op isEqual:@"driveReply"]) { TTDriveReply(TTParse(body)); return @""; }
    if ([op isEqual:@"isolate"]) { TTIsolate(body); return @""; }
    if ([op isEqual:@"base"]) return TTBase();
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
        static TTDelegate *delegate;
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:TTIsolated() ? NSApplicationActivationPolicyProhibited : NSApplicationActivationPolicyRegular];
        windows = [NSMutableDictionary dictionary];
        queue = [NSMutableArray array];
        delegate = [TTDelegate new];
        NSApp.delegate = delegate;
        NSApp.applicationIconImage = [[NSImage alloc] initWithContentsOfFile:[TTBase() stringByAppendingPathComponent:@"assets/icons/tiptoptyp-512.png"]];
        [NSApp finishLaunching];
        TTStartInput();
        return @"";
    }
    if ([op isEqual:@"window"]) {
        current = [[TTWindow alloc] initWithID:[data unsignedIntegerValue]];
        windows[data] = current;
        return @"";
    }
    if ([op isEqual:@"target"]) {
        current = windows[data];
        return @"";
    }
    if ([op isEqual:@"present"]) {
        TTPresent(current.window);
        [current applyBackground];
        if (!TTIsolated()) [NSApp activateIgnoringOtherApps:YES];
        if (getenv("TIPTOPTYP_UI_TRACE") && current.identifier <= 32) {
            [current arrange];
            for (NSView *v in current.toolbar.subviews) {
                if (![v.identifier isEqual:@"application.command_palette"] && ![v.identifier isEqual:@"view.layout"]) continue;
                NSRect frame = [v convertRect:v.bounds toView:nil];
                fprintf(stderr, "ui.control.%s x=%.1f y=%.1f\n",v.identifier.UTF8String,NSMidX(frame),
                    NSHeight(current.window.contentView.bounds)-NSMidY(frame));
            }
        }
        return @"";
    }
    if ([op isEqual:@"close"]) {
        [windows removeObjectForKey:@(current.identifier)];
        [current close];
        current = windows.allValues.firstObject;
        return @"";
    }
    if ([op isEqual:@"next"]) return nextEvent();
    if ([op isEqual:@"payload"]) {
        NSString *result = payload;
        payload = nil;
        return result;
    }
    if ([op isEqual:@"delay"]) {
        NSString *action = data[@"action"];
        [current.timers[action] invalidate];
        [current.timers removeObjectForKey:action];
        if ([data[@"ms"] integerValue] == 0) return @"";
        NSUInteger owner = current.owner;
        __weak TTWindow *weak = current;
        current.timers[action] = [NSTimer scheduledTimerWithTimeInterval:[data[@"ms"] doubleValue] / 1000.0
            repeats:NO block:^(NSTimer *timer) {
                TTWindow *w = weak;
                if (w.timers[action] == timer) {
                    [w.timers removeObjectForKey:action];
                    if ([action isEqual:@"follow"] && owner != w.owner) return;
                    TTEnqueue(w, action, nil, nil, NSMakeRange(0, 0), [data[@"token"] unsignedLongLongValue]);
                }
            }];
        return @"";
    }
    NSString *answer = TTProcess(current, op, data, body);
    if (answer) return answer;
    answer = TTFile(op, data, body);
    if (answer) return answer;
    answer = TTDialog(op, data, body);
    if (answer) return answer;
    return [current handle:op data:data body:body];
}

static NSString *decode(const uint8_t *bytes, size_t n) {
    return n ? [[NSString alloc] initWithBytes:bytes length:n encoding:NSUTF8StringEncoding] : @"";
}

uint64_t ttt_invoke(const uint8_t *op, size_t opLen, const uint8_t *json, size_t jsonLen,
                    const uint8_t *body, size_t bodyLen) {
    @autoreleasepool {
        NSString *result = dispatchMessage(decode(op, opLen), TTParse(decode(json, jsonLen)), decode(body, bodyLen));
        response = [result dataUsingEncoding:NSUTF8StringEncoding];
        return response.length;
    }
}
void ttt_read(uint8_t *out, size_t len) {
    if (len != response.length) abort();
    if (len) memcpy(out, response.bytes, len);
    response = nil;
}
