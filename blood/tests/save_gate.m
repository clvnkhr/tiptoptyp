// Hold a real file coordinator read or write in a separate process. Only the test
// owns the file. Closing stdin releases the read even on assertion failure.
#import <Foundation/Foundation.h>
#import <unistd.h>

int main(int argc, const char *argv[]) {
    @autoreleasepool {
        if (argc != 2 && argc != 3) return 2;
        alarm(20);
        NSURL *path = [NSURL fileURLWithPath:[NSString stringWithUTF8String:argv[1]]];
        NSError *error = nil;
        NSFileCoordinator *lock = [[NSFileCoordinator alloc] initWithFilePresenter:nil];
        void (^gated)(NSURL *)=^(NSURL *file) {
            if (![file.path isEqual:path.path]) return;
            puts("ready");
            fflush(stdout);
            (void)getchar();
        };
        if (argc==3 && !strcmp(argv[2],"write"))
            [lock coordinateWritingItemAtURL:path options:0 error:&error byAccessor:gated];
        else [lock coordinateReadingItemAtURL:path options:NSFileCoordinatorReadingWithoutChanges
                    error:&error byAccessor:gated];
        return error ? 1 : 0;
    }
}
