// Exercise concurrent CLI publication deterministically. A peer wins
// the same filename after our reservation and before the exclusive rename.
#import "../native/files.m"

int main(int argc, const char *argv[]) {
    @autoreleasepool {
        if (argc != 3) return 2;
        TTDict spec = @{@"enabled": @YES, @"directory": @"screenshots/blood"};
        NSString *staging = capturePath(spec, @"main");
        NSCAssert(staging.length, @"Cannot reserve a capture");
        NSString *original = [staging.stringByDeletingLastPathComponent stringByAppendingPathComponent:captureName];
        NSData *first = [NSData dataWithContentsOfFile:[NSString stringWithUTF8String:argv[1]]];
        NSData *second = [NSData dataWithContentsOfFile:[NSString stringWithUTF8String:argv[2]]];
        NSCAssert(first.length && second.length && ![first isEqual:second], @"Need two distinct captures");
        NSCAssert([second writeToFile:staging atomically:NO], @"Cannot write staged image");
        NSCAssert([first writeToFile:original options:NSDataWritingWithoutOverwriting error:nil], @"Cannot claim first name");
        NSString *published = finishCapture(staging, YES);
        NSCAssert([[NSData dataWithContentsOfFile:original] isEqual:first], @"First result overwritten");
        NSCAssert(![NSFileManager.defaultManager fileExistsAtPath:staging], @"Staging file leaked");
        NSCAssert([published hasSuffix:@"-0002-main.png"] &&
                  [[NSData dataWithContentsOfFile:published] isEqual:second], @"Second result lost");
        puts(published.fileSystemRepresentation);
        return 0;
    }
}
