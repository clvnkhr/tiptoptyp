// Hold a real file coordinator read in a separate process. Only the test
// owns the file. Closing stdin releases the read even on assertion failure.
#import <Foundation/Foundation.h>
#import <unistd.h>

int main(int argc, const char *argv[]) {
    @autoreleasepool {
        if (argc != 2) return 2;
        alarm(20);
        NSURL *path = [NSURL fileURLWithPath:[NSString stringWithUTF8String:argv[1]]];
        NSError *error = nil;
        NSFileCoordinator *lock = [[NSFileCoordinator alloc] initWithFilePresenter:nil];
        [lock coordinateReadingItemAtURL:path options:NSFileCoordinatorReadingWithoutChanges
                error:&error byAccessor:^(NSURL *file) {
            if (![file.path isEqual:path.path]) return;
            puts("ready");
            fflush(stdout);
            (void)getchar();
        }];
        return error ? 1 : 0;
    }
}
