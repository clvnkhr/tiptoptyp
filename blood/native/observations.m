#import "host.h"
#import <sys/stat.h>
#import <fcntl.h>
#import <unistd.h>

// File descriptors are owned by their dispatch sources. Reopen the path
// after atomic replacement. Observe a missing file's parent until it returns.
@interface TTFileObserver : NSObject
@property (weak) TTContext *context;
@property NSString *path, *stamp;
@property uint64_t token, serial;
@property dispatch_source_t source;
@property BOOL directory, scheduled, reading, ended, asset;
- (void)start;
- (void)stop;
@end

@implementation TTFileObserver
- (void)stop {
    self.ended = YES;
    if (self.source) dispatch_source_cancel(self.source);
    self.source = nil;
}
- (void)arm {
    if (self.source) dispatch_source_cancel(self.source);
    self.source = nil;
    self.directory = NO;
    NSString *path = self.path;
    int fd = open(path.fileSystemRepresentation, O_EVTONLY | O_CLOEXEC | O_NOFOLLOW);
    if (fd < 0) {
        self.directory = YES;
        path = path.stringByDeletingLastPathComponent;
        fd = open(path.fileSystemRepresentation, O_EVTONLY | O_CLOEXEC | O_DIRECTORY);
    }
    if (fd < 0) return;
    unsigned long mask = DISPATCH_VNODE_WRITE | DISPATCH_VNODE_EXTEND | DISPATCH_VNODE_DELETE |
        DISPATCH_VNODE_RENAME | DISPATCH_VNODE_REVOKE | DISPATCH_VNODE_ATTRIB | DISPATCH_VNODE_LINK;
    dispatch_source_t source = dispatch_source_create(DISPATCH_SOURCE_TYPE_VNODE, fd, mask, dispatch_get_main_queue());
    if (!source) { close(fd); return; }
    self.source = source;
    __weak TTFileObserver *weak = self;
    __weak dispatch_source_t current = source;
    dispatch_source_set_event_handler(source, ^{
        TTFileObserver *observer = weak;
        dispatch_source_t active = current;
        if (!active || observer.source != active || observer.ended) return;
        unsigned long bits = dispatch_source_get_data(active);
        if (bits & (DISPATCH_VNODE_RENAME | DISPATCH_VNODE_DELETE | DISPATCH_VNODE_REVOKE))
            [observer arm];
        [observer changed];
    });
    dispatch_source_set_cancel_handler(source, ^{ close(fd); });
    dispatch_resume(source);
}
- (void)changed {
    self.serial++;
    if (self.scheduled || self.reading || self.ended) return;
    self.scheduled = YES;
    __weak TTFileObserver *weak = self;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 140 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
        TTFileObserver *observer = weak;
        observer.scheduled = NO;
        if (!observer || observer.ended) return;
        [observer sample];
    });
}
- (void)sample {
    NSString *path = self.path;
    NSString *stamp = TTFile(@"fileStamp", nil, path);
    if (self.directory && stamp.length && ![stamp isEqual:@"missing"]) [self arm];
    if ([stamp isEqual:self.stamp]) return;
    if (!stamp.length || [stamp isEqual:@"missing"] || self.asset) {
        self.stamp = stamp;
        TTEnqueue(self.context, @"disk.changed", stamp, nil, NSMakeRange(0,0), self.token);
        return;
    }
    self.reading = YES;
    uint64_t serial = self.serial;
    __weak TTFileObserver *weak = self;
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_UTILITY, 0), ^{
        NSString *source = TTFile(@"read", nil, path);
        dispatch_async(dispatch_get_main_queue(), ^{
            TTFileObserver *observer = weak;
            if (!observer || observer.ended) return;
            observer.reading = NO;
            if (serial != observer.serial || ![stamp isEqual:TTFile(@"fileStamp", nil, path)]) {
                [observer changed];
                return;
            }
            observer.stamp = stamp;
            TTEnqueue(observer.context, @"disk.changed", stamp, source, NSMakeRange(0,0), observer.token);
        });
    });
}
- (void)start {
    self.stamp = TTFile(@"fileStamp", nil, self.path);
    [self arm];
    if (![self.stamp isEqual:TTFile(@"fileStamp", nil, self.path)]) [self changed];
}
@end

void TTSetObservers(TTContext *context, NSArray<TTDict> *specs) {
    NSMutableDictionary *next = [NSMutableDictionary dictionary];
    for (TTDict spec in specs) {
        NSNumber *token = spec[@"token"];
        NSString *path = spec[@"path"];
        if (!token.unsignedLongLongValue || !path.isAbsolutePath) continue;
        TTFileObserver *observer = context.observers[token];
        if (!observer || ![observer.path isEqual:path]) {
            observer = [TTFileObserver new];
            observer.path = path;
            observer.context = context;
            observer.token = token.unsignedLongLongValue;
            observer.asset = [spec[@"asset"] boolValue];
            [observer start];
        }
        next[token] = observer;
    }
    for (NSNumber *key in context.observers)
        if (next[key] != context.observers[key]) [context.observers[key] stop];
    context.observers = next;
}
