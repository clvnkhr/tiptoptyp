// Standalone macOS QA tool, never linked into ttt. Use the same host as
// the editor, with activation prohibited and the window never ordered in.
// No display capture APIs. Only the supplied Metal PNG and our own buttons.
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wnullability-completeness"
#include "shell_mac.m"
#pragma clang diagnostic pop
#import <ImageIO/ImageIO.h>
#include <sys/stat.h>

static bool verify_backing(uint64_t host, bool dark, bool clear, float glass) {
    GlassKnobs k = {.glass_opacity = glass, .style = clear ? GlassStyle_Clear : GlassStyle_Regular,
                    .appearance = dark ? GlassAppearance_Dark : GlassAppearance_Light};
    if (!blood_ui_set_theme(host, !dark) || !blood_ui_set_glass(host, &k, 1)) return false;
    BORROW_SHELL(s, host);
    if (!s || !s->window || s->window.visible || s->window.keyWindow ||
        s->metal_view.layer.opaque || s->content_bg.hidden != clear ||
        s->window.opaque == clear || s->window.backgroundColor.alphaComponent != (clear ? 0 : 1) ||
        !(s->frost_view == nil || s->frost_view.hidden) ||
        ![s->window.appearance.name isEqualToString:(dark ? NSAppearanceNameDarkAqua : NSAppearanceNameAqua)])
        return false;
    return glass > 0.002f ? (s->glass_view && !s->glass_view.hidden && fabs(s->glass_view.alphaValue - glass)<0.001) :
                            (!s->glass_view || s->glass_view.hidden);
}

// This is a controlled contrast chart *behind* the PNG. It never samples
// the user's wallpaper and makes no attempt to synthesize system blur.
static void draw_chart(CGContextRef ctx, CGRect rect, bool dark) {
    const CGFloat day[] = {0.29,0.66,0.83,1, 0.88,0.89,0.97,1, 1.0,0.69,0.47,1};
    const CGFloat night[] = {0.04,0.29,0.36,1, 0.10,0.08,0.22,1, 0.54,0.25,0.36,1};
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGGradientRef gradient = CGGradientCreateWithColorComponents(space, dark ? night : day, NULL, 3);
    CGContextDrawLinearGradient(ctx,gradient,CGPointZero,CGPointMake(rect.size.width,rect.size.height),0);
    CGGradientRelease(gradient);
    CGColorSpaceRelease(space);
}

static NSDictionary *inspect(uint64_t host, NSDictionary *frame, NSURL *source, bool chart) {
    NSDictionary *b=frame[@"backdrop"];
    bool dark=[b[@"dark"] boolValue], clear=[frame[@"transparent"] boolValue];
    float glass=[b[@"glass"] floatValue];
    if (!verify_backing(host, false, true, 0) || !verify_backing(host, true, false, 0) ||
        !verify_backing(host, true, true, 0.6f) || !verify_backing(host, false, true, 0) ||
        !verify_backing(host, true, false, 0) || !verify_backing(host, dark, clear, glass)) {
        fprintf(stderr, "Blood UI backing transition failed\n");
        return nil;
    }
    BORROW_SHELL(s, host);
    NSWindow *window=s->window;
    NSView *root=window.contentView;
    [root.superview layoutSubtreeIfNeeded];
    CGFloat w=NSWidth(root.bounds), h=NSHeight(root.bounds);
    CGFloat height=h-NSHeight(window.contentLayoutRect);
    CGImageSourceRef stream=CGImageSourceCreateWithURL((__bridge CFURLRef)source,NULL);
    if (!stream) return nil;
    CGImageRef image=CGImageSourceCreateImageAtIndex(stream,0,NULL);
    CFRelease(stream);
    if (!image) return nil;
    CGFloat scale=[frame[@"scale"] doubleValue];
    if (CGImageGetWidth(image)!=w*scale || CGImageGetHeight(image)!=h*scale) {
        CGImageRelease(image);
        fprintf(stderr, "Window and framebuffer sizes disagree\n");
        return nil;
    }
    CGColorSpaceRef space=CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef ctx=CGBitmapContextCreate(NULL,w*scale,h*scale,8,0,space,(CGBitmapInfo)kCGImageAlphaPremultipliedLast);
    CGColorSpaceRelease(space);
    if (!ctx) { CGImageRelease(image);return nil; }
    CGContextScaleCTM(ctx,scale,scale);
    // Approximate the outer corner mask. Standard buttons are real native
    // views including the inactive appearance of an unordered window.
    CGPathRef mask=CGPathCreateWithRoundedRect(root.bounds,16,16,NULL);
    CGContextAddPath(ctx,mask);
    CGPathRelease(mask);
    CGContextClip(ctx);
    if (chart) draw_chart(ctx,root.bounds,dark);
    CGContextDrawImage(ctx,root.bounds,image);
    CGImageRelease(image);
    NSMutableArray *positions=[NSMutableArray array];
    NSGraphicsContext *dest=[NSGraphicsContext graphicsContextWithCGContext:ctx flipped:NO];
    [NSGraphicsContext saveGraphicsState];
    [NSGraphicsContext setCurrentContext:dest];
    bool fits=true;
    for (int i=0; i<3; i++) {
        NSButton *button=[window standardWindowButton:i];
        NSRect r=[button convertRect:button.bounds toView:root];
        [positions addObject:@[@(NSMidX(r)),@(h-NSMidY(r)),@(NSWidth(r)),@(NSHeight(r))]];
        fits &= button && !NSIsEmptyRect(r) && NSMaxX(r)<=78 && h-NSMinY(r)<=31;
        [NSGraphicsContext saveGraphicsState];
        CGContextTranslateCTM(ctx,r.origin.x,r.origin.y);
        if (button.flipped) {
            CGContextTranslateCTM(ctx,0,NSHeight(r));
            CGContextScaleCTM(ctx,1,-1);
        }
        [window.appearance performAsCurrentDrawingAppearance:^{
            [button displayRectIgnoringOpacity:button.bounds inContext:dest];
        }];
        [NSGraphicsContext restoreGraphicsState];
    }
    [NSGraphicsContext restoreGraphicsState];
    CGImageRef proof=CGBitmapContextCreateImage(ctx);
    CGContextRelease(ctx);
    if (!proof) return nil;
    NSMutableData *data=[NSMutableData data];
    CGImageDestinationRef dst=CGImageDestinationCreateWithData((__bridge CFMutableDataRef)data,CFSTR("public.png"),1,NULL);
    if (!dst) { CGImageRelease(proof);return nil; }
    CGImageDestinationAddImage(dst,proof,NULL);
    CGImageRelease(proof);
    bool ok=CGImageDestinationFinalize(dst);
    CFRelease(dst);
    if (!ok || window.visible || window.keyWindow) return nil;
    NSString *name=[NSString stringWithFormat:@"%@-%@.png",chart?@"chart":@"frame",NSUUID.UUID.UUIDString];
    NSURL *output=[source.URLByDeletingLastPathComponent URLByAppendingPathComponent:name];
    if (![data writeToURL:output options:NSDataWritingWithoutOverwriting error:NULL]) return nil;
    return @{@"raw":source.path, @"path":output.path, @"centersAndSizes":positions, @"titleHeight":@(height),
             @"alpha":@(window.backgroundColor.alphaComponent), @"glass":@(s->glass_view.alphaValue),
             @"nativeGlass":@(s->glass_native), @"visible":@(window.visible), @"fits":@(fits),
             @"conflicts":frame[@"conflicts"], @"fixture":chart?@"gradient":@"transparent"};
}

// Consume newline-delimited drive replies. Never open a foreground window.
int main(int argc, const char **argv) { @autoreleasepool {
    bool chart=argc==2 && strcmp(argv[1],"--chart")==0;
    if (argc>1 && !chart) { fprintf(stderr,"usage: window-frame [--chart] < drive-replies.jsonl\n");return 2; }
    umask(0077);
    [NSApplication.sharedApplication setActivationPolicy:NSApplicationActivationPolicyProhibited];
    NSWindow.allowsAutomaticWindowTabbing=NO;
    // Skip installing a main menu and changing the process to a regular app.
    g_app_inited=true;
    char *line=NULL;
    size_t cap=0, count=0;
    ssize_t len;
    int result=0;
    while ((len=getline(&line,&cap,stdin))>0) @autoreleasepool {
        NSData *data=[NSData dataWithBytesNoCopy:line length:len freeWhenDone:NO];
        NSDictionary *event=[NSJSONSerialization JSONObjectWithData:data options:0 error:NULL];
        if (![event isKindOfClass:NSDictionary.class] || ![event[@"ok"] boolValue]) return 2;
        NSDictionary *frame=event[@"frame"];
        NSString *path=event[@"path"];
        if (!frame || !path.length) continue;
        NSURL *file=[NSURL fileURLWithPath:path];
        NSArray *size=frame[@"size"];
        if (![event[@"isolated"] boolValue] || [event[@"active"] boolValue] ||
            ![path.pathExtension isEqual:@"png"] || ![path.stringByDeletingLastPathComponent hasSuffix:@"/.tiptoptyp/screenshots/blood"] ||
            size.count!=2 || [frame[@"scale"] integerValue]!=2 || !frame[@"conflicts"]) return 2;
        NSUInteger w=[size[0] unsignedIntegerValue],h=[size[1] unsignedIntegerValue];
        if (!w || !h || w>4096 || h>4096) return 2;
        uint64_t flags=UI_WINDOW_STANDARD|UI_WINDOW_START_HIDDEN;
        if ([frame[@"unifiedToolbar"] boolValue]) flags|=UI_WINDOW_UNIFIED_TOOLBAR;
        uint64_t host=blood_ui_open(w,h,NULL,0,flags);
        if (!host) return 3;
        NSDictionary *row=inspect(host,frame,file,chart);
        blood_ui_close(host);
        if (!row) return 4;
        if (![row[@"fits"] boolValue] || [row[@"conflicts"] integerValue]) result=1;
        NSData *report=[NSJSONSerialization dataWithJSONObject:row options:NSJSONWritingWithoutEscapingSlashes error:NULL];
        fwrite(report.bytes,1,report.length,stdout);
        puts("");
        fflush(stdout);
        count++;
    }
    free(line);
    return count ? result : 2;
}}
