#import "host.h"
#import <sys/stat.h>
#import <fcntl.h>
#import <unistd.h>
#import <CoreServices/CoreServices.h>

static BOOL internalSibling(NSString *name) {
    if (![name hasPrefix:@".tiptoptyp-"]) return NO;
    if ([name hasPrefix:@".tiptoptyp-latexdiff-"] && [name hasSuffix:@".tex"]) return YES;
    if (name.length!=47) return NO;
    NSString *suffix=[name substringFromIndex:11];
    return [[[NSUUID alloc] initWithUUIDString:suffix].UUIDString isEqual:suffix];
}

// Match the original open file, including after a containing folder moves.
// A replacement at the old path always wins over an editor's backup rename.
static NSString *movedPath(int fd, NSString *old) {
    struct stat st, candidate;
    char resolved[PATH_MAX];
    if (fd < 0 || !lstat(old.fileSystemRepresentation, &candidate) || errno != ENOENT ||
        fstat(fd, &st) || !st.st_nlink || fcntl(fd, F_GETPATH, resolved) < 0 ||
        lstat(resolved, &candidate) || candidate.st_dev != st.st_dev || candidate.st_ino != st.st_ino)
        return nil;
    NSString *next = [NSFileManager.defaultManager stringWithFileSystemRepresentation:resolved length:strlen(resolved)];
    next=next.stringByStandardizingPath.stringByResolvingSymlinksInPath;
    if (!next.isAbsolutePath || [next isEqual:old] || lstat(next.fileSystemRepresentation, &candidate) ||
        candidate.st_dev!=st.st_dev || candidate.st_ino!=st.st_ino)
        return nil;
    for (NSString *part in next.pathComponents)
        if ([part isEqual:@".Trash"] || [part isEqual:@".Trashes"] || [part isEqual:@".git"] ||
            internalSibling(part)) return nil;
    return next;
}

// File descriptors are owned by their dispatch sources. Reopen the path
// after atomic replacement. Observe a missing file's parent until it returns.
@interface TTFileObserver : NSObject
@property (weak) TTContext *context;
@property NSString *path, *stamp;
@property uint64_t token, serial;
@property dispatch_source_t source;
@property BOOL directory, scheduled, reading, ended, asset, rearm;
- (void)changed;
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
    while (fd < 0 && path.length > 1) {
        self.directory = YES;
        path = path.stringByDeletingLastPathComponent;
        fd = open(path.fileSystemRepresentation, O_EVTONLY | O_CLOEXEC | O_DIRECTORY | O_NOFOLLOW);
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
            observer.rearm = YES;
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
    NSString *moved = nil;
    if ([stamp isEqual:@"missing"] && self.source && !self.directory)
        moved = movedPath((int)dispatch_source_get_handle(self.source), path);
    if (self.rearm || self.directory || moved) {
        self.rearm = NO;
        [self arm];
    }
    if (moved) {
        self.stamp = stamp;
        TTEnqueue(self.context, @"disk.moved", moved, TTFile(@"fileStamp", nil, moved), NSMakeRange(0,0), self.token);
        return;
    }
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
// One event stream per subscribed workspace, independent of the individual
// open file descriptors. Only batches with eligible paths cross the bridge.
@interface TTTreeObserver : NSObject
@property (weak) TTContext *host;
@property NSString *root, *physical, *profile;
@property FSEventStreamRef stream;
@property uint64_t token;
@property int descriptor;
- (void)stop;
@end

@implementation TTTreeObserver
- (void)stop {
    if (_stream) {
        FSEventStreamStop(_stream);
        FSEventStreamInvalidate(_stream);
        FSEventStreamRelease(_stream);
        _stream = NULL;
    }
    if (_descriptor >= 0) { close(_descriptor); _descriptor = -1; }
}
@end

static BOOL observedChild(TTTreeObserver *tree, NSString *path) {
    if (![path hasPrefix:[tree.root stringByAppendingString:@"/"]]) return NO;
    if (tree.profile.length && ([path isEqual:tree.profile] ||
        [path hasPrefix:[tree.profile stringByAppendingString:@"/"]])) return NO;
    for (NSString *part in [path substringFromIndex:tree.root.length+1].pathComponents) {
        if ([part isEqual:@".git"] || [part isEqual:@"target"] || [part isEqual:@".tiptoptyp"] ||
            internalSibling(part) || [part isEqual:@".DS_Store"] || [part hasPrefix:@"._"]) return NO;
    }
    return YES;
}
static void treeChanged(ConstFSEventStreamRef stream, void *info, size_t count, void *paths,
                        const FSEventStreamEventFlags flags[], const FSEventStreamEventId ids[]) {
    (void)ids;
    TTTreeObserver *tree = (__bridge TTTreeObserver *)info;
    TTContext *host = tree.host;
    if (!host || host.tree != tree || tree.stream != stream) return;
    NSArray<NSString *> *list = (__bridge NSArray *)paths;
    NSMutableOrderedSet<NSString *> *changed = [NSMutableOrderedSet orderedSet];
    BOOL broad = NO, structure = NO, directory = NO;
    for (size_t i=0; i<count; i++) {
        FSEventStreamEventFlags flag = flags[i];
        if (flag & (kFSEventStreamEventFlagMustScanSubDirs | kFSEventStreamEventFlagRootChanged)) {
            broad = YES;
            break;
        }
        if (!(flag & (kFSEventStreamEventFlagItemCreated | kFSEventStreamEventFlagItemRemoved |
                      kFSEventStreamEventFlagItemRenamed | kFSEventStreamEventFlagItemModified))) continue;
        NSString *path = list[i];
        if (![tree.root isEqual:tree.physical] && [path hasPrefix:[tree.physical stringByAppendingString:@"/"]])
            path=[tree.root stringByAppendingString:[path substringFromIndex:tree.physical.length]];
        if (!observedChild(tree, path)) continue;
        if (flag & (kFSEventStreamEventFlagItemCreated | kFSEventStreamEventFlagItemRemoved |
                    kFSEventStreamEventFlagItemRenamed)) structure = YES;
        if (flag & kFSEventStreamEventFlagItemIsDir) {
            if (flag & (kFSEventStreamEventFlagItemRemoved | kFSEventStreamEventFlagItemRenamed)) directory = YES;
        } else [changed addObject:path];
        if (changed.count > 256) { broad = YES; break; }
    }
    if (!broad && !structure && !changed.count) return;
    if (directory || broad) {
        // A rename of a parent directory need not change a child's vnode.
        for (TTFileObserver *file in host.observers.allValues) [file changed];
    }
    TTEnqueue(host, @"disk.project", nil,
        TTJSON(@{@"broad":@(broad), @"folders":@(directory), @"structure":@(structure),
                 @"paths":broad ? @[] : changed.array}), NSMakeRange(0,0), tree.token);
}
static const void *keepTree(const void *info) { return CFRetain(info); }
static void releaseTree(const void *info) { CFRelease(info); }

BOOL TTObserveTree(TTContext *host, TTDict spec) {
    [host.tree stop];
    host.tree = nil;
    NSString *root=spec[@"root"];
    if (root.length <= 1 || !root.isAbsolutePath || ![root.stringByResolvingSymlinksInPath isEqual:root]) return NO;
    int fd=open(root.fileSystemRepresentation, O_EVTONLY | O_CLOEXEC | O_DIRECTORY | O_NOFOLLOW);
    if (fd < 0) return NO;
    TTTreeObserver *tree=[TTTreeObserver new];
    tree.host=host;
    tree.token=[spec[@"token"] unsignedLongLongValue];
    tree.root=root;
    char physical[PATH_MAX];
    tree.physical=realpath(root.fileSystemRepresentation,physical) ? [NSString stringWithUTF8String:physical] : root;
    tree.profile=[spec[@"profile"] stringByResolvingSymlinksInPath];
    tree.descriptor=fd;
    FSEventStreamContext context = {0, (__bridge void *)tree, keepTree, releaseTree, NULL};
    FSEventStreamRef stream=FSEventStreamCreate(NULL, treeChanged, &context, (__bridge CFArrayRef)@[tree.physical],
        kFSEventStreamEventIdSinceNow, 0.14, kFSEventStreamCreateFlagUseCFTypes |
        kFSEventStreamCreateFlagFileEvents | kFSEventStreamCreateFlagWatchRoot | kFSEventStreamCreateFlagIgnoreSelf);
    if (!stream) { [tree stop]; return NO; }
    FSEventStreamSetDispatchQueue(stream,dispatch_get_main_queue());
    if (!FSEventStreamStart(stream)) {
        FSEventStreamInvalidate(stream);
        FSEventStreamRelease(stream);
        [tree stop];
        return NO;
    }
    tree.stream=stream;
    host.tree=tree;
    return YES;
}
NSString *TTMovedRoot(TTContext *host, uint64_t token) {
    TTTreeObserver *tree=host.tree;
    if (!tree || tree.token!=token) return @"";
    return movedPath(tree.descriptor,tree.root) ?: @"";
}
