#import "host.h"
#import <CommonCrypto/CommonDigest.h>
#import <sys/file.h>
#import <sys/stat.h>
#import <sys/wait.h>
#import <spawn.h>
#import <fcntl.h>
#import <unistd.h>

NSString *TTDataDigest(NSData *data) {
    if (!data.length || data.length > 64000000) return @"";
    uint8_t bytes[CC_SHA256_DIGEST_LENGTH];
    CC_SHA256(data.bytes,(CC_LONG)data.length,bytes);
    NSMutableString *value=[NSMutableString new];
    for (int i=0;i<CC_SHA256_DIGEST_LENGTH;i++) [value appendFormat:@"%02x",bytes[i]];
    return value;
}
// Helper verification runs only in a Git worker. No credential or helper
// output is returned to the editor.
static BOOL regular(NSString *file, NSUInteger length, NSString *expected) {
    struct stat st;
    if (lstat(file.fileSystemRepresentation,&st) || !S_ISREG(st.st_mode) || st.st_size!=length) return NO;
    return [TTDataDigest([NSData dataWithContentsOfFile:file options:NSDataReadingMappedIfSafe error:nil]) isEqual:expected];
}
static BOOL folder(NSString *path) {
    NSFileManager *fm=NSFileManager.defaultManager;
    if (![fm createDirectoryAtPath:path withIntermediateDirectories:YES attributes:@{NSFilePosixPermissions:@0700} error:nil]) return NO;
    struct stat st;
    return !lstat(path.fileSystemRepresentation,&st) && S_ISDIR(st.st_mode) && st.st_uid==getuid() && !(st.st_mode & 0077);
}
static NSString *directory(void) {
#ifdef TTT_GITHUB_FIXTURE
    NSString *root=NSProcessInfo.processInfo.environment[@"TTT_GITHUB_FIXTURE"];
    return root.isAbsolutePath ? root : nil;
#else
    NSString *base=[NSFileManager.defaultManager URLsForDirectory:NSApplicationSupportDirectory inDomains:NSUserDomainMask].firstObject.path;
    return [base stringByAppendingPathComponent:@"tiptoptyp-Blood/GitHub"];
#endif
}
static NSArray<NSString *> *environment(NSString *config) {
    return @[@"PATH=/usr/bin:/bin:/usr/sbin:/sbin", [@"HOME=" stringByAppendingString:NSHomeDirectory()],
        [@"GH_CONFIG_DIR=" stringByAppendingString:config], @"GH_HOST=github.com",
        @"GH_PROMPT_DISABLED=1",@"GH_NO_UPDATE_NOTIFIER=1",@"GH_NO_EXTENSION_UPDATE_NOTIFIER=1",
        @"GH_BROWSER=/usr/bin/false",@"BROWSER=/usr/bin/false",@"GIT_TERMINAL_PROMPT=0",
        @"NO_COLOR=1",@"CLICOLOR=0",@"LC_ALL=C"];
}
// Spawn in the worker's process group so cancellation reaches the helper.
// Only the validated public device code can reach the parent's private pipe.
static BOOL run(NSArray<NSString *> *args,NSString *profile,NSString *destination,BOOL login) {
    int pipefd[2]={-1,-1};
    if (login && pipe(pipefd)) return NO;
    posix_spawn_file_actions_t files;
    posix_spawn_file_actions_init(&files);
#if __MAC_OS_X_VERSION_MIN_REQUIRED >= 260000
    posix_spawn_file_actions_addchdir(&files,profile.fileSystemRepresentation);
#else
    posix_spawn_file_actions_addchdir_np(&files,profile.fileSystemRepresentation);
#endif
    posix_spawn_file_actions_addopen(&files,0,"/dev/null",O_RDONLY,0);
    if (destination) posix_spawn_file_actions_addopen(&files,1,destination.fileSystemRepresentation,O_CREAT|O_EXCL|O_WRONLY|O_NOFOLLOW,0600);
    else posix_spawn_file_actions_addopen(&files,1,"/dev/null",O_WRONLY,0);
    if (login) {
        posix_spawn_file_actions_adddup2(&files,pipefd[1],2);
        posix_spawn_file_actions_addclose(&files,pipefd[0]);
        posix_spawn_file_actions_addclose(&files,pipefd[1]);
    } else posix_spawn_file_actions_addopen(&files,2,"/dev/null",O_WRONLY,0);
    NSArray *env=environment(profile);
    char *argv[args.count+1], *envp[env.count+1];
    for (NSUInteger i=0;i<args.count;i++) argv[i]=(char *)args[i].UTF8String;
    for (NSUInteger i=0;i<env.count;i++) envp[i]=(char *)[env[i] UTF8String];
    argv[args.count]=NULL; envp[env.count]=NULL;
    pid_t pid;
    int error=posix_spawn(&pid,argv[0],&files,NULL,argv,envp);
    posix_spawn_file_actions_destroy(&files);
    if (login) {
        close(pipefd[1]);
        BOOL printed=NO;
        uint8_t bytes[2048];
        NSMutableData *pending=[NSMutableData new];
        while (!error) @autoreleasepool {
            ssize_t n=read(pipefd[0],bytes,sizeof(bytes));
            if (n<0 && errno==EINTR) continue;
            if (n<=0) break;
            if (printed || pending.length+n>65536) continue;
            [pending appendBytes:bytes length:n];
            NSString *s=[[NSString alloc] initWithData:pending encoding:NSUTF8StringEncoding];
            if (![s containsString:@"https://github.com/login/device"]) continue;
            NSRegularExpression *pattern=[NSRegularExpression regularExpressionWithPattern:
                @"First copy your one-time code:\\s*([A-Z0-9]{4}-[A-Z0-9]{4})(?:\\s|$)" options:0 error:nil];
            NSTextCheckingResult *match=[pattern firstMatchInString:s options:0 range:NSMakeRange(0,s.length)];
            if (!match) continue;
            NSString *code=[s substringWithRange:[match rangeAtIndex:1]];
            fprintf(stderr,"device %s\n",code.UTF8String);
            fflush(stderr);
            printed=YES;
        }
        close(pipefd[0]);
    }
    if (error) return NO;
    int status;
    while (waitpid(pid,&status,0)<0) if (errno!=EINTR) return NO;
    return WIFEXITED(status) && WEXITSTATUS(status)==0;
}
static NSString *install(NSString *root,NSString *profile) {
    NSFileManager *fm=NSFileManager.defaultManager;
#ifdef TTT_GITHUB_FIXTURE
    NSString *fixture=[root stringByAppendingPathComponent:@"gh"];
    return [fm isExecutableFileAtPath:fixture] ? fixture : nil;
#else
    NSString *assets=[TTBase() stringByAppendingPathComponent:@"resources/github-cli"];
    NSData *manifest=[NSData dataWithContentsOfFile:[assets stringByAppendingPathComponent:@"manifest.json"]];
    if (![TTDataDigest(manifest) isEqual:@"1ff9958be44af54b8674f6018404452a368af642e3a332386b728e3d17cc3083"]) return nil;
    TTDict spec=[NSJSONSerialization JSONObjectWithData:manifest options:0 error:nil];
    NSData *license=[NSData dataWithContentsOfFile:[assets stringByAppendingPathComponent:@"LICENSE"]];
    if (![TTDataDigest(license) isEqual:spec[@"license_sha256"]]) return nil;
#if defined(__arm64__)
    TTDict asset=spec[@"assets"][@"aarch64-apple-darwin"];
#else
    TTDict asset=spec[@"assets"][@"x86_64-apple-darwin"];
#endif
    if (!asset || ![asset[@"zip"] boolValue]) return nil;
    NSString *path=[root stringByAppendingPathComponent:[@"gh-" stringByAppendingString:spec[@"version"]]];
    NSUInteger bytes=[asset[@"binary_bytes"] unsignedIntegerValue];
    if (regular(path,bytes,asset[@"binary_sha256"]) && [fm isExecutableFileAtPath:path]) return path;
    NSString *scratch=[root stringByAppendingPathComponent:NSUUID.UUID.UUIDString];
    if (!folder(scratch)) return nil;
    NSString *zip=[scratch stringByAppendingPathComponent:@"release.zip"];
    NSString *binary=[scratch stringByAppendingPathComponent:@"gh"];
    BOOL ok=run(@[@"/usr/bin/curl",@"-q",@"--proto",@"=https",@"--proto-redir",@"=https",
                  @"--fail",@"--silent",@"--location",@"--max-time",@"120",@"--max-filesize",
                  [asset[@"bytes"] stringValue],@"--",asset[@"url"]],profile,zip,NO) &&
        regular(zip,[asset[@"bytes"] unsignedIntegerValue],asset[@"sha256"]) &&
        run(@[@"/usr/bin/unzip",@"-p",zip,asset[@"entry"]],profile,binary,NO) &&
        regular(binary,bytes,asset[@"binary_sha256"]) && !chmod(binary.fileSystemRepresentation,0700) &&
        [license writeToFile:[root stringByAppendingPathComponent:@"LICENSE"] atomically:YES] &&
        !rename(binary.fileSystemRepresentation,path.fileSystemRepresentation);
    [fm removeItemAtPath:scratch error:nil];
    return ok ? path : nil;
#endif
}
// gh can fall back to storing a token on disk. This application owns an
// isolated single-host profile. Drop that profile file on any fallback.
static BOOL secureProfile(NSString *profile) {
    NSString *path=[profile stringByAppendingPathComponent:@"hosts.yml"];
    int fd=open(path.fileSystemRepresentation,O_RDONLY|O_CLOEXEC|O_NOFOLLOW|O_NONBLOCK);
    if (fd<0) return errno==ENOENT;
    struct stat st;
    BOOL ok=!fstat(fd,&st) && S_ISREG(st.st_mode) && st.st_uid==getuid() && st.st_size<=262144;
    NSFileHandle *f=[[NSFileHandle alloc] initWithFileDescriptor:fd closeOnDealloc:YES];
    if (!ok) return NO;
    NSData *data=[f readDataUpToLength:262145 error:nil];
    NSString *body=data ? [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding] : nil;
    if (!body || data.length!=st.st_size) return NO;
    if (![body containsString:@"oauth_token"]) return YES;
    unlink(path.fileSystemRepresentation);
    return NO;
}

NSString *TTGitHub(NSString *op,TTDict data,NSString *workspace) {
    static NSString *tool,*profile,*record;
    if ([op isEqual:@"github.directory"]) return directory() ?: @"";
    if ([op isEqual:@"github.prepare"]) {
        NSString *root=directory();
        if (!root.length || !folder(root)) return @"Private GitHub storage is unavailable";
        int fd=open(root.fileSystemRepresentation,O_DIRECTORY|O_RDONLY|O_NOFOLLOW|O_CLOEXEC);
        if (fd<0 || flock(fd,LOCK_EX|LOCK_NB)) { if (fd>=0) close(fd); return @"GitHub setup is busy"; }
        profile=[root stringByAppendingPathComponent:@"profile"];
        NSString *records=[root stringByAppendingPathComponent:@"receipts"];
        if (!folder(profile) || !folder(records)) return @"Cannot prepare the GitHub profile";
        if (!secureProfile(profile)) return @"GitHub requires the system credential store. Sign in again.";
        NSString *key=TTDataDigest([workspace dataUsingEncoding:NSUTF8StringEncoding]);
        record=[records stringByAppendingPathComponent:[key stringByAppendingString:@".json"]];
        tool=install(root,profile);
        if (!tool.length) return @"Could not download or verify the pinned GitHub CLI";
        return TTJSON(@{@"tool":tool,@"profile":profile,@"record":record,@"env":environment(profile)});
    }
    if (!tool || !profile) return @"";
    if ([op isEqual:@"github.secure"]) return secureProfile(profile) ? @"ok" : @"";
    if ([op isEqual:@"github.login"]) {
        BOOL signedIn=run(@[tool,@"auth",@"login",@"--web",@"--hostname",@"github.com",@"--git-protocol",
            @"https",@"--skip-ssh-key",@"--clipboard=false"],profile,nil,YES);
        return secureProfile(profile) && signedIn ? @"ok" : @"";
    }
    if ([op isEqual:@"github.clear"] && record && [record isEqual:workspace]) {
        return unlink(record.fileSystemRepresentation)==0 ? @"ok" : @"";
    }
    return @"";
}
