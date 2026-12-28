#import "host.h"
#import <sys/stat.h>
#import <fcntl.h>
#import <unistd.h>
#import <removefile.h>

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
static BOOL transfer(int in, int out, off_t total, TTImport *job, TTDict proof) {
    if (proof && (total>52428800 || total!=[proof[@"length"] longLongValue])) return NO;
    NSMutableData *bytes=proof ? [NSMutableData dataWithCapacity:total] : nil;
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
        if (bytes) [bytes appendBytes:buffer length:count];
        total-=count;
    }
    if (bytes) {
        NSString *hash=bytes.length ? TTDataDigest(bytes) : @"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        if (![hash isEqual:proof[@"hash"]]) return NO;
    }
    return !job.cancelled && !fsync(out);
}
static BOOL copyOne(TTImport *job, int dir, NSString *folder, NSString *path, TTDict proof) {
    NSString *name=path.lastPathComponent;
    if (!path.isAbsolutePath || !childName(name) || !sameDirectory(dir,folder)) return NO;
    struct stat original, current, staged;
    const char *dest=name.fileSystemRepresentation;
    if (fstatat(dir,dest,&current,AT_SYMLINK_NOFOLLOW)==0 || errno!=ENOENT) return NO;
    int in=open(path.fileSystemRepresentation,O_RDONLY|O_NONBLOCK|O_CLOEXEC|O_NOFOLLOW);
    if (in<0) return NO;
    if (fstat(in,&original) || !S_ISREG(original.st_mode) || (proof && original.st_nlink!=1)) { close(in);return NO; }
    NSString *temp=[@".tiptoptyp-" stringByAppendingString:NSUUID.UUID.UUIDString];
    const char *tmp=temp.fileSystemRepresentation;
    int out=openat(dir,tmp,O_WRONLY|O_CREAT|O_CLOEXEC|O_EXCL|O_NOFOLLOW,0600);
    if (out<0) { close(in);return NO; }
    BOOL held=!fstat(out,&staged);
    BOOL good=held && transfer(in,out,original.st_size,job,proof) && !fstat(in,&current) &&
        current.st_size==original.st_size && current.st_mtimespec.tv_sec==original.st_mtimespec.tv_sec &&
        current.st_mtimespec.tv_nsec==original.st_mtimespec.tv_nsec;
    close(in);
    if (close(out)) good=NO;
    if (!held || fstatat(dir,tmp,&current,AT_SYMLINK_NOFOLLOW) || !sameNode(&staged,&current)) return NO;
    if (good && sameDirectory(dir,folder) && !job.cancelled && !renameatx_np(dir,tmp,dir,dest,RENAME_EXCL)) return YES;
    unlinkat(dir,tmp,0);
    return NO;
}

// Copy exactly the files that the Blood inspector accepted. Walk each
// relative parent without following links. Neither a late file nor a
// replacement of the inspected bytes may join the project.
static int openParent(int base, NSArray<NSString *> *parts) {
    int dir=dup(base);
    for (NSUInteger i=1;dir>=0 && i+1<parts.count;++i) {
        NSString *name=parts[i];
        int next=childName(name) ? openat(dir,name.fileSystemRepresentation,O_RDONLY|O_DIRECTORY|O_NOFOLLOW|O_CLOEXEC) : -1;
        close(dir);
        dir=next;
    }
    return dir;
}
static BOOL stageChild(TTImport *job, int source, int output, NSString *prefix, TTDict item) {
    NSArray *parts=[item[@"path"] componentsSeparatedByString:@"/"];
    NSString *name=parts.lastObject;
    if (parts.count<2 || ![parts[0] isEqual:prefix] || !childName(name)) return NO;
    int parent=openParent(output,parts);
    if (parent<0) return NO;
    const char *leaf=name.fileSystemRepresentation;
    if ([item[@"folder"] boolValue]) {
        BOOL ok=!mkdirat(parent,leaf,0700);
        close(parent);
        return ok;
    }
    int from=openParent(source,parts);
    int in=from<0 ? -1 : openat(from,leaf,O_RDONLY|O_NONBLOCK|O_NOFOLLOW|O_CLOEXEC);
    if (from>=0) close(from);
    struct stat st;
    BOOL ok=in>=0 && !fstat(in,&st) && S_ISREG(st.st_mode) && st.st_nlink==1;
    int out=ok ? openat(parent,leaf,O_WRONLY|O_CREAT|O_EXCL|O_NOFOLLOW|O_CLOEXEC,0600) : -1;
    close(parent);
    if (out<0 || !transfer(in,out,st.st_size,job,item)) ok=NO;
    if (out>=0 && close(out)) ok=NO;
    if (in>=0) close(in);
    return ok;
}
static BOOL copyTree(TTImport *job, int dir, NSString *folder, NSString *path, NSArray *items) {
    NSString *name=path.lastPathComponent;
    if (!sameDirectory(dir,folder) || ![items[0][@"path"] isEqual:name]) return NO;
    const char *dest=name.fileSystemRepresentation;
    struct stat staged, check;
    if (!fstatat(dir,dest,&check,AT_SYMLINK_NOFOLLOW) || errno!=ENOENT) return NO;
    int flags=O_RDONLY|O_DIRECTORY|O_NOFOLLOW|O_CLOEXEC;
    int in=open(path.fileSystemRepresentation,flags);
    if (in<0) return NO;
    NSString *temporary=[@".tiptoptyp-" stringByAppendingString:NSUUID.UUID.UUIDString];
    const char *temp=temporary.fileSystemRepresentation;
    if (mkdirat(dir,temp,0700)) { close(in);return NO; }
    int out=openat(dir,temp,flags);
    BOOL held=out>=0 && !fstat(out,&staged);
    BOOL ok=held;
    for (NSUInteger i=1;i<items.count && ok;++i) @autoreleasepool {
        ok=!job.cancelled && stageChild(job,in,out,name,items[i]);
    }
    if (out>=0) { if (ok) fsync(out);close(out); }
    close(in);
    if (!held || fstatat(dir,temp,&check,AT_SYMLINK_NOFOLLOW) || !sameNode(&check,&staged)) return NO;
    if (ok && !job.cancelled && sameDirectory(dir,folder) && !renameatx_np(dir,temp,dir,dest,RENAME_EXCL)) return YES;
    removefileat(dir,temp,NULL,REMOVEFILE_RECURSIVE);
    return NO;
}
static BOOL coordinatedCopy(TTImport *job, int dir, NSString *folder, NSString *path, NSArray *items) {
    struct stat st;
    BOOL tree=[items.firstObject[@"folder"] boolValue];
    if (items && (!items.count || ![items.firstObject[@"path"] isEqual:path.lastPathComponent])) return NO;
    if (lstat(path.fileSystemRepresentation,&st) || !(tree ? S_ISDIR(st.st_mode) : S_ISREG(st.st_mode)) ||
        !childName(path.lastPathComponent)) return NO;
    NSURL *source=[NSURL fileURLWithPath:path isDirectory:tree];
    NSURL *target=[NSURL fileURLWithPath:[folder stringByAppendingPathComponent:path.lastPathComponent] isDirectory:tree];
    if ([source isEqual:target]) return NO;
    __block BOOL copied=NO;
    [job.coordinator coordinateReadingItemAtURL:source options:NSFileCoordinatorReadingWithoutChanges
        writingItemAtURL:target options:0 error:NULL byAccessor:^(NSURL *from, NSURL *to) {
            if (job.cancelled || ![from.path isEqual:source.path] || ![to.path isEqual:target.path]) return;
            copied=tree ? copyTree(job,dir,folder,path,items) : copyOne(job,dir,folder,path,items.firstObject);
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
    NSString *identity=[NSString stringWithFormat:@"%d-%llu",selected.st_dev,(unsigned long long)selected.st_ino];
    NSArray *plan=request[@"plan"];
    if (![identity isEqual:request[@"directory"]] ||
        ([request[@"scope"] length] ? plan.count!=paths.count : plan.count!=0)) return NO;
    TTImport *job=[TTImport new];
    job.coordinator=[[NSFileCoordinator alloc] initWithFilePresenter:nil];
    job.ticket=ticket;
    host.fileImport=job;
    __weak TTContext *context=host;
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED,0), ^{
        @autoreleasepool {
            int dir=targetDirectory(root,folder);
            NSMutableArray *selectedIndices=[NSMutableArray array];
            if (dir>=0) {
                struct stat actual;
                if (!fstat(dir,&actual) && sameNode(&selected,&actual)) {
                    for (NSUInteger i=0;i<paths.count;++i) @autoreleasepool {
                        if (job.cancelled) break;
                        NSArray *items=plan.count ? plan[i][@"items"] : nil;
                        if (coordinatedCopy(job,dir,folder,paths[i],items)) [selectedIndices addObject:@(i)];
                    }
                    if (selectedIndices.count) fsync(dir);
                }
                close(dir);
            }
            dispatch_async(dispatch_get_main_queue(), ^{
                TTContext *target=context;
                if (target.fileImport!=job) return;
                target.fileImport=nil;
                NSUInteger copied=selectedIndices.count;
                TTEnqueue(target,@"files.imported",TTJSON(selectedIndices),nil,NSMakeRange(copied,paths.count-copied),ticket);
            });
        }
    });
    return YES;
}
