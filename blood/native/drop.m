#import "host.h"
#import <sys/stat.h>
#import <fcntl.h>
#import <unistd.h>

// The published regions are in Blood's logical points. Later entries cover
// earlier ones, just like the painted rows above the Files pane.
static NSUInteger targetAt(TTContext *host, double x, double y) {
    for (NSUInteger i=host.dropZones.count;i>0;--i) {
        TTDict r=host.dropZones[i-1];
        if (x>=[r[@"left"] doubleValue] && x<[r[@"right"] doubleValue] &&
            y>=[r[@"top"] doubleValue] && y<[r[@"bottom"] doubleValue]) return i;
    }
    return 0;
}

BOOL TTFileDrag(TTContext *host, NSString *phase, TTDict request) {
    if (!host.dropGeneration || ![phase isKindOfClass:NSString.class]) return NO;
    NSUInteger area=[phase isEqual:@"exit"] ? 0 : targetAt(host,[request[@"x"] doubleValue],[request[@"y"] doubleValue]);
    BOOL submit=area && [phase isEqual:@"drop"];
    NSArray *paths=submit ? TTFilePaths(request[@"urls"]) : nil;
    if (submit && !paths.count) { submit=NO;area=0; }
    // A stationary pointer must not keep the application awake.
    if (submit || area!=host.dragTarget) {
        host.dragTarget=submit ? 0 : area;
        TTEnqueue(host,@"system.drag",submit ? @"drop" : @"hover",submit ? TTJSON(paths) : nil,
                  NSMakeRange(area,0),host.dropGeneration);
    }
    return area!=0;
}

@interface TTImport : NSObject
@property uint64_t ticket;
@property (atomic) BOOL cancelled;
@property NSFileCoordinator *coordinator;
@end
@implementation TTImport
@end

BOOL TTCancelImport(TTContext *host, uint64_t ticket) {
    TTImport *job=host.fileImport;
    if (!job || (ticket && job.ticket!=ticket)) return NO;
    job.cancelled=YES;
    [job.coordinator cancel];
    host.fileImport=nil;
    return YES;
}

static BOOL childName(NSString *name) {
    if (!name.length || [name isEqual:@"."] || [name isEqual:@".."] ||
        [name.lowercaseString isEqual:@".tiptoptyp"] || [name.lowercaseString isEqual:@".git"] ||
        [name containsString:@"/"] || [name containsString:@"\\"]) return NO;
    return [name rangeOfCharacterFromSet:NSCharacterSet.controlCharacterSet].location==NSNotFound;
}

// Walk from the selected workspace with directory handles. Reject aliases
// and check the identity again before each exclusive installation.
static int targetDirectory(NSString *root, NSString *folder) {
    if (!root.isAbsolutePath || !folder.isAbsolutePath || [root isEqual:@"/"] ||
        ![root.stringByResolvingSymlinksInPath isEqual:root] ||
        (![root isEqual:folder] && ![folder hasPrefix:[root stringByAppendingString:@"/"]])) return -1;
    int flags=O_RDONLY|O_DIRECTORY|O_NOFOLLOW|O_CLOEXEC;
    int dir=open(root.fileSystemRepresentation,flags);
    if (dir<0 || [root isEqual:folder]) return dir;
    for (NSString *name in [[folder substringFromIndex:root.length+1] componentsSeparatedByString:@"/"]) {
        int child=childName(name) ? openat(dir,name.fileSystemRepresentation,flags) : -1;
        close(dir);
        if (child<0) return -1;
        dir=child;
    }
    return dir;
}

static BOOL sameNode(const struct stat *a, const struct stat *b) {
    return a->st_dev==b->st_dev && a->st_ino==b->st_ino;
}
static BOOL sameDirectory(int dir, NSString *folder) {
    struct stat held, live;
    return !fstat(dir,&held) && !lstat(folder.fileSystemRepresentation,&live) && S_ISDIR(live.st_mode) &&
        sameNode(&held,&live) && [folder.stringByResolvingSymlinksInPath isEqual:folder];
}
static BOOL transfer(int in, int out, off_t total, TTImport *job) {
    char buffer[64*1024];
    while (total>0 && !job.cancelled) {
        ssize_t count=read(in,buffer,MIN(total,(off_t)sizeof(buffer)));
        if (count<0 && errno==EINTR) continue;
        if (count<=0) return NO;
        for (ssize_t pos=0;pos<count;) {
            ssize_t n=write(out,buffer+pos,count-pos);
            if (n<0 && errno==EINTR) continue;
            if (n<=0) return NO;
            pos+=n;
        }
        total-=count;
    }
    return !job.cancelled && !fsync(out);
}
static BOOL copyOne(TTImport *job, int dir, NSString *folder, NSString *path) {
    NSString *name=path.lastPathComponent;
    if (!path.isAbsolutePath || !childName(name) || !sameDirectory(dir,folder)) return NO;
    struct stat original, current, staged;
    const char *dest=name.fileSystemRepresentation;
    if (fstatat(dir,dest,&current,AT_SYMLINK_NOFOLLOW)==0 || errno!=ENOENT) return NO;
    int in=open(path.fileSystemRepresentation,O_RDONLY|O_NONBLOCK|O_CLOEXEC|O_NOFOLLOW);
    if (in<0) return NO;
    if (fstat(in,&original) || !S_ISREG(original.st_mode)) { close(in);return NO; }
    NSString *temp=[@".tiptoptyp-" stringByAppendingString:NSUUID.UUID.UUIDString];
    const char *tmp=temp.fileSystemRepresentation;
    int out=openat(dir,tmp,O_WRONLY|O_CREAT|O_CLOEXEC|O_EXCL|O_NOFOLLOW,0600);
    if (out<0) { close(in);return NO; }
    BOOL held=!fstat(out,&staged);
    BOOL good=held && transfer(in,out,original.st_size,job) && !fstat(in,&current) &&
        current.st_size==original.st_size && current.st_mtimespec.tv_sec==original.st_mtimespec.tv_sec &&
        current.st_mtimespec.tv_nsec==original.st_mtimespec.tv_nsec;
    close(in);
    if (close(out)) good=NO;
    if (!held || fstatat(dir,tmp,&current,AT_SYMLINK_NOFOLLOW) || !sameNode(&staged,&current)) return NO;
    if (good && sameDirectory(dir,folder) && !job.cancelled && !renameatx_np(dir,tmp,dir,dest,RENAME_EXCL)) return YES;
    unlinkat(dir,tmp,0);
    return NO;
}

static BOOL coordinatedCopy(TTImport *job, int dir, NSString *folder, NSString *path) {
    struct stat st;
    if (lstat(path.fileSystemRepresentation,&st) || !S_ISREG(st.st_mode) || !childName(path.lastPathComponent)) return NO;
    NSURL *source=[NSURL fileURLWithPath:path isDirectory:NO];
    NSURL *target=[NSURL fileURLWithPath:[folder stringByAppendingPathComponent:path.lastPathComponent] isDirectory:NO];
    if ([source isEqual:target]) return NO;
    __block BOOL copied=NO;
    [job.coordinator coordinateReadingItemAtURL:source options:NSFileCoordinatorReadingWithoutChanges
        writingItemAtURL:target options:0 error:NULL byAccessor:^(NSURL *from, NSURL *to) {
            if (job.cancelled || ![from.path isEqual:source.path] || ![to.path isEqual:target.path]) return;
            copied=copyOne(job,dir,folder,path);
        }];
    return copied;
}

BOOL TTStartImport(TTContext *host, TTDict request) {
    uint64_t ticket=[request[@"ticket"] unsignedLongLongValue];
    NSArray *paths=request[@"paths"];
    NSString *root=request[@"root"], *folder=request[@"folder"];
    if (!host || !ticket || host.fileImport || ![paths isKindOfClass:NSArray.class] ||
        !paths.count || paths.count>256 || !root.isAbsolutePath || !folder.isAbsolutePath) return NO;
    struct stat selected;
    if (lstat(folder.fileSystemRepresentation,&selected) || !S_ISDIR(selected.st_mode)) return NO;
    TTImport *job=[TTImport new];
    job.coordinator=[[NSFileCoordinator alloc] initWithFilePresenter:nil];
    job.ticket=ticket;
    host.fileImport=job;
    __weak TTContext *context=host;
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED,0), ^{
        @autoreleasepool {
            int dir=targetDirectory(root,folder);
            NSUInteger copied=0;
            if (dir>=0) {
                struct stat actual;
                if (!fstat(dir,&actual) && sameNode(&selected,&actual)) {
                    for (NSString *path in paths) @autoreleasepool {
                        if (job.cancelled) break;
                        if (coordinatedCopy(job,dir,folder,path)) ++copied;
                    }
                    if (copied) fsync(dir);
                }
                close(dir);
            }
            dispatch_async(dispatch_get_main_queue(), ^{
                TTContext *target=context;
                if (target.fileImport!=job) return;
                target.fileImport=nil;
                TTEnqueue(target,@"files.imported",nil,nil,NSMakeRange(copied,paths.count-copied),ticket);
            });
        }
    });
    return YES;
}
