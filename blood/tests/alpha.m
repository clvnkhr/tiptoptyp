// Compare uncomposited viewport alpha. Never read a desktop or a window-server snapshot.
// xcrun clang -fobjc-arc -framework Foundation -framework ImageIO -framework CoreGraphics blood/tests/alpha.m -o .tiptoptyp/blood/alpha
#import <Foundation/Foundation.h>
#import <ImageIO/ImageIO.h>

static int dominantAlpha(uint8_t *png, size_t w, size_t h, CGRect region) {
    NSUInteger alpha[256] = {};
    int best = -1;
    for (int y = CGRectGetMinY(region); y < CGRectGetMaxY(region); y += 3) {
        for (int x = CGRectGetMinX(region); x < CGRectGetMaxX(region); x += 3) {
            int a = png[4*((y*h/887)*w+x*w/1512)+3];
            alpha[a]++;
            if (best == -1 || alpha[best] < alpha[a]) best = a;
        }
    }
    return best;
}
int main(int argc, char **argv) {
    if (argc < 3) { fprintf(stderr,"usage: alpha REFERENCE.png CAPTURE.png ...\n"); return 2; }
    CGRect areas[] = {{ {0,0},{100,24} }, { {1,70},{219,410} }, { {300,40},{500,760} },
                      { {1,870},{1199,15} }, { {1000,300},{500,500} }};
    int reference[5] = {}, failures = 0;
    for (int i=1; i<argc; i++) @autoreleasepool {
        NSURL *url = [NSURL fileURLWithPath:@(argv[i])];
        CGImageSourceRef source = CGImageSourceCreateWithURL((__bridge CFURLRef)url,NULL);
        if (!source) return 2;
        CGImageRef image = CGImageSourceCreateImageAtIndex(source,0,NULL);
        CFRelease(source);
        if (!image) return 2;
        size_t w = CGImageGetWidth(image), h = CGImageGetHeight(image);
        CGColorSpaceRef rgb = CGColorSpaceCreateDeviceRGB();
        CGContextRef ctx = CGBitmapContextCreate(NULL,w,h,8,w*4,rgb,(CGBitmapInfo)kCGImageAlphaPremultipliedLast);
        CGColorSpaceRelease(rgb);
        if (!ctx) return 2;
        CGContextDrawImage(ctx,CGRectMake(0,0,w,h),image);
        CGImageRelease(image);
        uint8_t *png = CGBitmapContextGetData(ctx);
        printf("%s", @(argv[i]).lastPathComponent.UTF8String);
        for (int n=0; n<5; n++) {
            int value = dominantAlpha(png,w,h,areas[n]);
            printf(" %d",value);
            if (i==1) reference[n] = value;
            // Keep the title, rail and status tied to the original reference.
            // Blood's editor and Comfy paper take the exact window tint
            // (the title sample), with no second background wash.
            else if (abs(reference[n==2 || n==4 ? 0 : n]-value) > 1) failures++;
        }
        CGContextRelease(ctx);
        puts("");
    }
    return failures ? 1 : 0;
}
