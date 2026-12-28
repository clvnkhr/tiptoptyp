// Descriptor-only file operations for the private Overleaf worker.
// The second directory remains read-only until the user accepts a plan.
#include <dirent.h>
#import <CoreServices/CoreServices.h>

static int candidate = -1;
static NSString *candidatePath;

static BOOL sameDirectory(int fd, NSString *path) {
    struct stat opened, current;
    return fd >= 0 && !fstat(fd,&opened) && !lstat(path.fileSystemRepresentation,&current)
        && S_ISDIR(current.st_mode) && opened.st_dev == current.st_dev && opened.st_ino == current.st_ino;
}

// Only the worker owning this directory and this lease may observe or
// publish additions. The UI stores the association in its own preferences.
static NSString *linkedDirectoryIdentity(void) {
    struct stat folder, held, actual;
    int dir=parentAt(root,@".tiptoptyp/overleaf-sync.lock",NO);
    if (dir<0) return @"";
    BOOL valid=!fstat(root,&folder) && !fstat(lease,&held) &&
        !fstatat(dir,"overleaf-sync.lock",&actual,AT_SYMLINK_NOFOLLOW) &&
        held.st_dev==actual.st_dev && held.st_ino==actual.st_ino && held.st_nlink==1;
    close(dir);
    if (!valid) return @"";
    return [NSString stringWithFormat:@"%d/%llu/%llu",folder.st_dev,
        (unsigned long long)folder.st_ino,(unsigned long long)held.st_ino];
}

// One recursive stream independent of file count, dormant between changes.
// No path or content crosses the event queue. Blood checks the live folder.
static FSEventStreamRef additionsStream;
static __weak TTContext *additionsHost;
static uint64_t additionsToken;
static void stopLocalAdditions(void) {
    FSEventStreamRef stream=additionsStream;
    additionsStream=NULL; additionsHost=nil; additionsToken=0;
    if (!stream) return;
    FSEventStreamStop(stream);
    FSEventStreamInvalidate(stream);
    FSEventStreamRelease(stream);
}
static void additionsChanged(ConstFSEventStreamRef stream, void *info, size_t count, void *paths,
                             const FSEventStreamEventFlags flags[], const FSEventStreamEventId ids[]) {
    TTContext *host=additionsHost;
    if (stream!=additionsStream || !host || !additionsToken) return;
    NSArray *changed=(__bridge NSArray *)paths;
    for (size_t i=0; i<count; ++i) {
        NSString *path=changed[i];
        BOOL rescan=flags[i] & (kFSEventStreamEventFlagMustScanSubDirs|kFSEventStreamEventFlagRootChanged);
        if (!rescan && [path containsString:@"/.tiptoptyp"]) continue;
        if (rescan || (flags[i] & (kFSEventStreamEventFlagItemCreated|kFSEventStreamEventFlagItemRenamed|
            kFSEventStreamEventFlagItemModified|kFSEventStreamEventFlagItemRemoved))) {
            TTEnqueue(host,@"leaf.additions",nil,nil,NSMakeRange(0,0),additionsToken);
            break;
        }
    }
}
static NSString *observeLocalAdditions(TTContext *host, uint64_t token) {
    stopLocalAdditions();
    if (!host || !token || candidate>=0 || !linkedDirectoryIdentity().length) return @"";
    char resolved[PATH_MAX];
    if (!realpath(rootPath.fileSystemRepresentation,resolved)) return @"";
    NSString *path=[NSString stringWithUTF8String:resolved];
    if (!path.length || [path isEqual:@"/"]) return @"";
    FSEventStreamRef stream=FSEventStreamCreate(NULL,additionsChanged,NULL,(__bridge CFArrayRef)@[path],
        kFSEventStreamEventIdSinceNow,0.16,kFSEventStreamCreateFlagUseCFTypes|
        kFSEventStreamCreateFlagFileEvents|kFSEventStreamCreateFlagWatchRoot);
    if (!stream) return @"";
    FSEventStreamSetDispatchQueue(stream,dispatch_get_main_queue());
    if (!FSEventStreamStart(stream)) {
        FSEventStreamInvalidate(stream);
        FSEventStreamRelease(stream);
        return @"";
    }
    additionsStream=stream; additionsHost=host; additionsToken=token;
    return @"ok";
}

static int linkFolder(int base, NSString *path) {
    return parentAt(base,path.length ? [path stringByAppendingString:@"/_"] : @"_",NO);
}

static NSArray *localNames(int base, NSString *path) {
    int parent = linkFolder(base,path);
    if (parent<0) return nil;
    int opened = openat(parent,".",O_RDONLY|O_DIRECTORY|O_CLOEXEC);
    close(parent);
    if (opened<0) return nil;
    DIR *dir = fdopendir(opened);
    if (!dir) { close(opened); return nil; }
    @try {
        NSMutableArray *items = [NSMutableArray array];
        for (;;) {
            errno = 0;
            struct dirent *entry = readdir(dir);
            if (!entry) return errno ? nil : items;
            NSString *name = [NSString stringWithUTF8String:entry->d_name];
            if (!name.length || [name isEqual:@"."] || [name isEqual:@".."]) continue;
            struct stat st;
            if (fstatat(opened,entry->d_name,&st,AT_SYMLINK_NOFOLLOW)) return nil;
            BOOL folder = S_ISDIR(st.st_mode);
            if (!folder && (!S_ISREG(st.st_mode) || st.st_nlink!=1)) continue;
            if (![name hasPrefix:@"."] && folder) {
                int fd = openat(opened,entry->d_name,O_RDONLY|O_DIRECTORY|O_CLOEXEC|O_NOFOLLOW);
                if (fd<0) return nil;
                BOOL nested = fstatat(fd,".git",&st,AT_SYMLINK_NOFOLLOW)==0;
                int err = errno;
                close(fd);
                if (nested) continue;
                if (err!=ENOENT) return nil;
            }
            if (items.count>=20000) return nil;
            [items addObject:@{@"name":name,@"folder":@(folder)}];
        }
    } @finally { closedir(dir); }
}

static NSData *linkBytes(int base, NSString *path, NSUInteger limit, BOOL *ok) {
    *ok=NO;
    int dir=parentAt(base,path,NO);
    if (dir<0) { *ok=errno==ENOENT; return nil; }
    NSData *data=readBytes(dir,path.lastPathComponent.fileSystemRepresentation,limit,ok);
    close(dir);
    return data;
}

static BOOL linkMove(int base, NSString *from, NSString *to) {
    int src=parentAt(base,from,NO);
    if (src<0) return NO;
    int dest=parentAt(base,to,YES);
    BOOL moved=dest>=0 && !renameatx_np(src,from.lastPathComponent.fileSystemRepresentation,
        dest,to.lastPathComponent.fileSystemRepresentation,RENAME_EXCL);
    close(src);
    if (dest>=0) close(dest);
    return moved;
}

static BOOL linkMissing(int base, NSString *path) {
    int dir=parentAt(base,path,NO);
    if (dir<0) return errno==ENOENT;
    struct stat st;
    BOOL missing=fstatat(dir,path.lastPathComponent.fileSystemRepresentation,&st,AT_SYMLINK_NOFOLLOW) && errno==ENOENT;
    close(dir);
    return missing;
}

static BOOL linkCopy(NSString *path, NSString *hash, NSString *stage) {
    BOOL readable=NO;
    NSData *data=linkBytes(root,path,maxBytes,&readable);
    if (!readable || !data || ![hash isEqual:digest(data)]) return NO;
    int dir=parentAt(candidate,[stage stringByAppendingPathComponent:path],YES);
    if (dir<0) return NO;
    BOOL ok=writeBytes(dir,path.lastPathComponent.fileSystemRepresentation,data,@"missing");
    close(dir);
    return ok;
}

static BOOL linkDirectory(int fd, NSString *path, NSMutableArray *created) {
    int dir=parentAt(fd,path,NO);
    if (dir<0) return NO;
    const char *name=path.lastPathComponent.fileSystemRepresentation;
    BOOL ok=!mkdirat(dir,name,0700);
    if (ok) [created addObject:path];
    else if (errno==EEXIST) {
        struct stat st;
        ok=!fstatat(dir,name,&st,AT_SYMLINK_NOFOLLOW) && S_ISDIR(st.st_mode);
    }
    close(dir);
    return ok;
}

// Remove only files we actually staged, with their original contents. A
// concurrently replaced file or any unknown entry keeps its parent alive.
static void retireLinkStage(int base, NSString *stage, NSArray *prepared) {
    NSMutableSet<NSString *> *folders=[NSMutableSet setWithObjects:stage,
        [stage stringByAppendingPathComponent:@".tiptoptyp"],
        [stage stringByAppendingPathComponent:@".tiptoptyp/overleaf-sync"],nil];
    for (TTDict row in prepared) @autoreleasepool {
        NSString *path=[stage stringByAppendingPathComponent:row[@"path"]];
        int dir=parentAt(base,path,NO);
        if (dir<0) continue;
        const char *name=path.lastPathComponent.fileSystemRepresentation;
        BOOL ok=NO;
        NSData *data=readBytes(dir,name,maxBytes,&ok);
        if (ok && data && [row[@"hash"] isEqual:digest(data)]) unlinkat(dir,name,0);
        close(dir);
        for (NSString *p=path.stringByDeletingLastPathComponent; p.length>stage.length; p=p.stringByDeletingLastPathComponent)
            [folders addObject:p];
    }
    NSArray *ordered=[folders.allObjects sortedArrayUsingComparator:^NSComparisonResult(NSString *a, NSString *b) {
        return [b compare:a options:NSLiteralSearch];
    }];
    for (NSString *path in ordered) {
        int dir=parentAt(base,path,NO);
        if (dir<0) continue;
        unlinkat(dir,path.lastPathComponent.fileSystemRepresentation,AT_REMOVEDIR);
        close(dir);
    }
}

// All publication renames are local to the chosen volume. The descriptor is
// the last rename. Do not discard any file replaced during an interrupted
// approval, including a newly installed file edited by another program.
static NSString *adoptFolder(TTDict plan) {
    NSString *stale=@"Files changed during review. Compare the folders again.";
    int guard=acquireWorkspace(candidate);
    if (guard<0) return @"Another sync session holds the folder or it is not writable.";
    NSString *uuid=NSUUID.UUID.UUIDString;
    NSString *stage=[@".tiptoptyp/link-" stringByAppendingString:uuid];
    NSString *backup=[@".tiptoptyp/before-link-" stringByAppendingString:uuid];
    NSArray *metadata=@[@".tiptoptyp/overleaf-sync",@".tiptoptyp/overleaf-session.json",@".tiptoptyp/overleaf-project.json"];
    NSMutableArray *moves=[NSMutableArray array], *created=[NSMutableArray array];
    NSMutableArray *prepared=[NSMutableArray array];
    BOOL committed=NO, recovered=YES;
    NSString *reason=stale;
    @try {
        for (NSString *item in [metadata arrayByAddingObjectsFromArray:@[@".tiptoptyp/overleaf-files.json",@".tiptoptyp/overleaf-workspace.json"]]) {
            if (!linkMissing(candidate,item)) return @"Existing sync records need review before linking.";
        }
        if (!linkMissing(candidate,stage) || !linkMissing(candidate,backup)) return stale;
        for (TTDict row in plan[@"copies"]) @autoreleasepool {
            if (!linkCopy(row[@"path"],row[@"hash"],stage)) return @"Could not prepare the reviewed files on this drive.";
            [prepared addObject:row];
        }
        NSString *sync=[stage stringByAppendingPathComponent:metadata[0]];
        if (!linkDirectory(candidate,sync,[NSMutableArray array])) return @"Could not prepare the sync journal.";
        for (TTDict row in plan[@"local"]) @autoreleasepool {
            NSString *path=row[@"path"];
            if ([row[@"folder"] boolValue]) {
                int dir=linkFolder(candidate,path);
                if (dir<0) return stale;
                close(dir);
            } else {
                BOOL ok=NO;
                NSData *data=linkBytes(candidate,path,52428800,&ok);
                if (!ok || !data || ![row[@"hash"] isEqual:digest(data)]) return stale;
            }
        }
        if (!sameDirectory(candidate,candidatePath) || !validRoot()) return stale;
        BOOL ok=YES;
        for (NSString *path in plan[@"folders"]) {
            if (!linkDirectory(candidate,path,created)) { ok=NO; break; }
        }
        if (ok) for (TTDict transfer in plan[@"publish"]) @autoreleasepool {
            NSString *path=transfer[@"path"];
            NSString *expected=transfer[@"hash"];
            if (expected.length) {
                NSString *keep=transfer[@"keep"];
                NSString *saved=keep.length ? keep : [backup stringByAppendingPathComponent:path];
                if (!linkMove(candidate,path,saved)) { ok=NO; break; }
                [moves addObject:@[saved,path]];
                BOOL readable=NO;
                NSData *data=linkBytes(candidate,saved,52428800,&readable);
                if (!readable || !data || ![expected isEqual:digest(data)]) { ok=NO; break; }
            }
            if (!linkMove(candidate,[stage stringByAppendingPathComponent:path],path)) { ok=NO; break; }
            [moves addObject:@[path,[backup stringByAppendingFormat:@"/incomplete/%@",path]]];
        }
        if (ok) for (NSString *path in metadata) {
            NSString *from=[stage stringByAppendingPathComponent:path];
            if (!sameDirectory(candidate,candidatePath) || !linkMove(candidate,from,path)) { ok=NO; break; }
            [moves addObject:@[path,from]];
        }
        if (ok) {
            close(root); close(lease);
            root=candidate; candidate=-1;
            rootPath=candidatePath; candidatePath=nil;
            lease=guard;
            committed=YES;
            reason=@"ok";
        } else {
            for (NSArray *move in moves.reverseObjectEnumerator) {
                if (!linkMove(candidate,move[0],move[1])) recovered=NO;
            }
            for (NSString *path in created.reverseObjectEnumerator) {
                int dir=parentAt(candidate,path,NO);
                if (dir>=0) { unlinkat(dir,path.lastPathComponent.fileSystemRepresentation,AT_REMOVEDIR); close(dir); }
            }
            if (!recovered) reason=[NSString stringWithFormat:@"Folder changed during import. Check %@ and %@ before retrying.",backup,stage];
        }
    } @finally {
        if (prepared.count && recovered) retireLinkStage(committed ? root : candidate,stage,prepared);
        if (!committed) close(guard);
    }
    return reason;
}

static NSString *linkOperation(NSString *op, TTDict spec, NSString *body) {
    if ([op isEqual:@"overleaf.link.open"]) {
        char real[PATH_MAX], staged[PATH_MAX];
        if (candidate>=0 || !body.isAbsolutePath || [body isEqual:@"/"] ||
            !realpath(body.fileSystemRepresentation,real) || !realpath(rootPath.fileSystemRepresentation,staged) ||
            (strcmp(real,body.fileSystemRepresentation) && ![body.stringByResolvingSymlinksInPath isEqual:body])) return @"";
        NSString *local=[NSString stringWithUTF8String:real], *scratch=[NSString stringWithUTF8String:staged];
        if (!local.length || !scratch.length || [local isEqual:scratch] || [local isEqual:@"/"] ||
            [local hasPrefix:[scratch stringByAppendingString:@"/"]] || [scratch hasPrefix:[local stringByAppendingString:@"/"]]) return @"";
        candidate=open(body.fileSystemRepresentation,O_RDONLY|O_DIRECTORY|O_CLOEXEC|O_NOFOLLOW);
        if (candidate<0) return @"";
        candidatePath=body.copy;
        return @"ok";
    }
    if (candidate>=0 && !sameDirectory(candidate,candidatePath)) return @"";
    int base=candidate>=0 ? candidate : root;
    if ([op isEqual:@"overleaf.link.list"]) {
        NSArray *items=localNames(base,body);
        return items ? TTJSON(items) : @"";
    }
    if ([op isEqual:@"overleaf.link.read"] || [op isEqual:@"overleaf.link.probe"] || [op isEqual:@"overleaf.link.cloud"]) {
        BOOL ok=NO;
        NSData *data=linkBytes([op isEqual:@"overleaf.link.cloud"] ? root : base,body,52428800,&ok);
        if (!ok) return @"";
        if (!data) return @"-";
        NSString *text=data.length<=4194304 ? [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding] : nil;
        if ([text containsString:@"\0"]) text=nil;
        if ([op isEqual:@"overleaf.link.read"]) return text && [spec[@"hash"] isEqual:digest(data)] ? [@"+" stringByAppendingString:text] : @"";
        return TTJSON(@{@"hash":digest(data),@"length":@(data.length),@"text":text ? @YES : @NO});
    }
    if (candidate>=0 && [op isEqual:@"overleaf.link.adopt"]) return adoptFolder(spec);
    return @"";
}
