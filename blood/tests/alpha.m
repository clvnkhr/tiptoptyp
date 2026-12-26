// Compare uncomposited viewport alpha. Never read a desktop or a window-server snapshot.
// xcrun clang -fobjc-arc -framework AppKit blood/tests/alpha.m -o .tiptoptyp/blood/alpha
#import <AppKit/AppKit.h>

static int dominantAlpha(NSBitmapImageRep *png, NSRect region) {
    NSUInteger alpha[256] = {};
    int best = -1;
    for (int y = NSMinY(region); y < NSMaxY(region); y += 3) {
        for (int x = NSMinX(region); x < NSMaxX(region); x += 3) {
            NSColor *c = [png colorAtX:x * png.pixelsWide / 1512 y:y * png.pixelsHigh / 887];
            int a = (int)lround(c.alphaComponent * 255);
            alpha[a]++;
            if (best == -1 || alpha[best] < alpha[a]) best = a;
        }
    }
    return best;
}
int main(int argc, char **argv) {
    if (argc < 3) { fprintf(stderr,"usage: alpha REFERENCE.png CAPTURE.png ...\n"); return 2; }
    NSRect areas[] = {{ {0,0},{100,24} }, { {1,70},{219,410} }, { {300,40},{500,760} },
                      { {1,870},{1199,15} }, { {1000,300},{500,500} }};
    int reference[5] = {}, failures = 0;
    for (int i=1; i<argc; i++) @autoreleasepool {
        NSBitmapImageRep *png = (NSBitmapImageRep *)[NSBitmapImageRep imageRepWithContentsOfFile:@(argv[i])];
        if (!png || !png.hasAlpha || ![png isKindOfClass:NSBitmapImageRep.class]) return 2;
        printf("%s", @(argv[i]).lastPathComponent.UTF8String);
        for (int n=0; n<5; n++) {
            int value = dominantAlpha(png,areas[n]);
            printf(" %d",value);
            if (i==1) reference[n] = value;
            else if (abs(reference[n]-value) > 1) failures++;
        }
        puts("");
    }
    return failures ? 1 : 0;
}
