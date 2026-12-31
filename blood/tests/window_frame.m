// Standalone macOS QA tool, never linked into ttt. Use the same host as
// the editor, with activation prohibited and the window never ordered in.
// No display capture APIs. Only the supplied Metal PNG and our own buttons.
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wnullability-completeness"
#include "shell_mac.m"
#pragma clang diagnostic pop
#import <ImageIO/ImageIO.h>
#include <sys/stat.h>

static bool verify_gradient(MacShell *s, CGFloat from, CGFloat to, bool vertical) {
    CAGradientLayer *mask = s->glass_mask;
    NSView *gv = s->glass_view;
    if (s->frost_view && (!s->frost_view.hidden || s->frost_view.layer.mask)) return false;
    if (from == to) return !mask && (!gv || !gv.layer.mask);
    if (!gv || mask != gv.layer.mask || !mask || !CGRectEqualToRect(mask.frame, gv.bounds)) return false;
    // Draw just the alpha mask into a tiny bitmap and sample both axes.
    // This tests the applied layer without reading the compositor or display.
    uint8_t pixels[64*64*4] = {};
    CGColorSpaceRef space = CGColorSpaceCreateDeviceRGB();
    CGContextRef ctx = CGBitmapContextCreate(pixels, 64, 64, 8, 64*4, space,
                                              (CGBitmapInfo)kCGImageAlphaPremultipliedLast);
    CGColorSpaceRelease(space);
    if (!ctx) return false;
    CGContextScaleCTM(ctx, 64.0/NSWidth(gv.bounds), 64.0/NSHeight(gv.bounds));
    [mask renderInContext:ctx];
    CGContextRelease(ctx);
    for (int y=1; y<64; y+=20) for (int x=1; x<64; x+=20) {
        double t = ((vertical ? (gv.isFlipped ? 63-y : y) : x)+0.5)/64.0;
        double expected = from*(1-t) + to*t;
        double measured = pixels[4*(y*64+x)+3]*gv.alphaValue/255.0;
        if (fabs(measured-expected) > 0.02) {
            fprintf(stderr,"Glass mask (%.2f to %.2f vertical=%d) sample %d,%d got %.3f expected %.3f\n",
                    from,to,vertical,x,y,measured,expected);
            return false;
        }
    }
    return true;
}

static int blur_radius(MacShell *s) {
    if (!s->blur_fade) return s->blur_radius;
    id filter = s->blur_fade.filters.firstObject;
    return [[filter valueForKey:@"inputRadius"] intValue];
}

static bool verify_soft(MacShell *s, CGFloat from, CGFloat to, bool vertical) {
    CGFloat peak = fmax(from, to);
    if (s->glass_mask || (s->glass_view && (!s->glass_view.hidden || s->glass_view.layer.mask)) ||
        s->frost_view || !s->vibrancy.hidden || !s->content_bg.hidden ||
        s->blur_window != s->window.windowNumber || blur_radius(s) != lround(peak*50)) {
        fprintf(stderr, "Soft blur expected %.0f, got %d, window %ld/%ld, tinted %d\n",
                peak*50, blur_radius(s), (long)s->blur_window, (long)s->window.windowNumber, s->frost_view != nil);
        return false;
    }
    CALayer *fade = s->blur_fade;
    if (from == to) return !fade;
    CALayer *root = s->window.contentView.layer;
    if (!fade || s->blur_radius || fade.superlayer != root || root.sublayers.firstObject != fade ||
        !CGRectEqualToRect(fade.frame, root.bounds) || fade.filters.count != 1 ||
        fade.contentsScale != s->window.backingScaleFactor) return false;
    id filter = fade.filters.firstObject;
    CGImageRef image = (__bridge CGImageRef)[filter valueForKey:@"inputMaskImage"];
    if (!image || CGImageGetWidth(image) != (vertical ? 2 : 256) ||
        CGImageGetHeight(image) != (vertical ? 256 : 2)) return false;
    NSData *data = CFBridgingRelease(CGDataProviderCopyData(CGImageGetDataProvider(image)));
    if (data.length != 2*256*4) return false;
    const uint8_t *pixels = data.bytes;
    for (int i=0; i<256; i++) {
        int j = vertical ? i*2 : i;
        double expected = ((255-i)*from + i*to)/peak;
        if (fabs(pixels[j*4+3]-expected) > .51) return false;
    }
    return true;
}

static bool verify_range(MacShell *s, uint64_t white) {
    if (s->range_limited != (white != 0) || s->white_level != white) return false;
    CAMetalLayer *metal = (CAMetalLayer *)s->metal_view.layer;
    if (!metal || metal.wantsExtendedDynamicRangeContent) return false;
    if (@available(macOS 15.0, *)) {
        if (![metal.toneMapMode isEqual:(white ? CAToneMapModeIfSupported : CAToneMapModeAutomatic)]) return false;
    }
#if __MAC_OS_X_VERSION_MAX_ALLOWED >= 260000
    if (@available(macOS 26.0, *)) {
        if (![metal.preferredDynamicRange isEqual:CADynamicRangeStandard] ||
            metal.contentsHeadroom != (white ? 1.0 : 0.0)) return false;
    }
#endif
    NSView *shade = s->backdrop_shade;
    if (!white || white == 100) return !shade;
    NSView *root = s->window.contentView;
    NSArray *views = root.subviews;
    NSUInteger slot = [views indexOfObject:shade];
    if (!shade || shade.hidden || shade.superview != root || !CGRectEqualToRect(shade.frame, root.bounds) ||
        slot >= [views indexOfObject:s->metal_view] || (s->glass_view && slot <= [views indexOfObject:s->glass_view]) ||
        [shade hitTest:NSMakePoint(5,5)] || shade.isAccessibilityElement) return false;
    // Render the actual native attenuation layer on a known white target.
    // Neither the display nor other windows are read.
    uint8_t pixel[4] = {};
    CGColorSpaceRef rgb = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef ctx = CGBitmapContextCreate(pixel,1,1,8,4,rgb,(CGBitmapInfo)kCGImageAlphaPremultipliedLast);
    CGColorSpaceRelease(rgb);
    if (!ctx) return false;
    CGContextSetRGBFillColor(ctx,1,1,1,1);
    CGContextFillRect(ctx,CGRectMake(0,0,1,1));
    [shade.layer renderInContext:ctx];
    CGContextRelease(ctx);
    return pixel[0]==pixel[1] && pixel[1]==pixel[2] && pixel[3]==255 && fabs(pixel[0]-white*2.55) <= 1;
}

static bool verify_backing(uint64_t host, bool dark, bool clear, float from, float to, bool vertical, bool frost, uint64_t white) {
    float glass = fmaxf(from,to);
    GlassKnobs first = {.glass_opacity = frost ? 0 : from, .frost_opacity = frost ? from : 0,
                         .style = clear ? GlassStyle_Clear : GlassStyle_Regular,
                        .appearance = dark ? GlassAppearance_Dark : GlassAppearance_Light};
    GlassKnobs last = first;
    if (frost) last.frost_opacity = to;
    else last.glass_opacity = to;
    GlassKnobs samples[4] = {first, vertical ? first : last, vertical ? last : first, last};
    if (!blood_ui_set_theme(host, !dark) || !blood_ui_set_backdrop(host, samples, from == to ? 1 : 4, white)) return false;
    BORROW_SHELL(s, host);
    if (!s || !s->window || s->window.visible || s->window.keyWindow ||
        s->metal_view.layer.opaque || s->content_bg.hidden != clear ||
        s->window.opaque == clear || s->window.backgroundColor.alphaComponent != (clear ? 0 : 1) ||
        ![s->window.appearance.name isEqualToString:(dark ? NSAppearanceNameDarkAqua : NSAppearanceNameAqua)]) return false;
    if (!verify_range(s,white)) { fprintf(stderr,"Native white level failed at %llu\n",white); return false; }
    if (frost && glass > 0.002f) return verify_soft(s,from,to,vertical);
    if (s->blur_radius || s->blur_fade || !verify_gradient(s, from, to, vertical)) return false;
    NSView *selected = s->glass_view;
    return glass > 0.002f ? (selected && !selected.hidden && fabs(selected.alphaValue - glass)<0.001) :
                            (!selected || selected.hidden);
}

// Exercise delegate delivery separately. The test never actually changes Spaces.
static bool verify_transitions(uint64_t host) {
    BORROW_SHELL(s, host);
    if (!s || !s->window || !s->delegate) return false;
    for (int i=0; i<4; ++i) {
        bool full = i%2 == 0;
        NSNotificationName name = full ? NSWindowDidEnterFullScreenNotification : NSWindowDidExitFullScreenNotification;
        NSNotification *note = [NSNotification notificationWithName:name object:s->window];
        if (full) [s->delegate windowDidEnterFullScreen:note];
        else [s->delegate windowDidExitFullScreen:note];
        HostEvent event;
        int count=0;
        pthread_mutex_lock(&s->mu);
        while (inbox_pop_paired_locked(s, 0, 1, INBOX_CAP, true, &event) > 0) {
            if (event.kind == 207) count += event.a == full ? 1 : 10;
        }
        pthread_mutex_unlock(&s->mu);
        if (count != 1 || s->window.visible || s->window.keyWindow) return false;
    }
    return true;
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
    if (!verify_transitions(host)) { fprintf(stderr, "Native full-screen notification failed\n"); return nil; }
    bool full=[frame[@"fullscreen"] boolValue];
    NSDictionary *b=frame[@"backdrop"];
    bool dark=[b[@"dark"] boolValue], clear=[frame[@"transparent"] boolValue];
    float from=[b[@"effect_from"] floatValue], to=[b[@"effect_to"] floatValue];
    bool vertical=[b[@"effect_vertical"] boolValue];
    uint64_t white=[b[@"white_level_percent"] isKindOfClass:NSNumber.class] ? [b[@"white_level_percent"] unsignedLongLongValue] : 0;
    if (!verify_backing(host, false, true, 0, 0, false, false, 0) || !verify_backing(host, true, false, 0, 0, false, false, 0) ||
        !verify_backing(host, true, true, 0.6f, 0.6f, false, false, 0) || !verify_backing(host, false, true, 0.7f, 0, true, false, 0) ||
        !verify_backing(host, false, true, 0, 0.5f, false, false, 0) || !verify_backing(host, true, true, 0.3f, 0.8f, true, false, 0) ||
        !verify_backing(host, true, true, 0, 0, false, false, 0) || !verify_backing(host, true, false, 0, 0, false, false, 0) ||
        !verify_backing(host, false, true, 0.5f, 0.5f, false, true, 0) ||
        !verify_backing(host, true, true, 0.5f, 0.5f, false, true, 0) ||
        !verify_backing(host, true, true, 0.6f, 0.6f, false, true, 0) ||
        !verify_backing(host, false, true, 1.0f, 1.0f, false, true, 0) ||
        !verify_backing(host, true, true, 1.0f, 1.0f, false, true, 0) ||
        !verify_backing(host, false, true, 0.7f, 0, true, true, 0) ||
        !verify_backing(host, true, true, 0, 0.5f, false, false, 0) ||
        !verify_backing(host, false, true, 0, 0.5f, false, true, 0) ||
        !verify_backing(host, true, true, 0.3f, 0.8f, true, true, 0) ||
        !verify_backing(host, false, true, 0.5f, 0.5f, false, true, 80) ||
        !verify_backing(host, false, true, 0.5f, 0.5f, false, true, 75) ||
        !verify_backing(host, true, true, 0.6f, 0, true, true, 50) ||
        !verify_backing(host, false, true, 0, 0.5f, false, false, 75) ||
        !verify_backing(host, true, true, 0.6f, 0.6f, false, false, 100) ||
        !verify_backing(host, dark, clear, from, to, vertical, [b[@"frost"] floatValue] > 0, white)) {
        fprintf(stderr, "Blood UI backing transition failed\n");
        return nil;
    }
    BORROW_SHELL(s, host);
    NSWindow *window=s->window;
    NSView *root=window.contentView;
    [root.superview layoutSubtreeIfNeeded];
    CGFloat w=NSWidth(root.bounds), h=NSHeight(root.bounds);
    CGFloat height=full ? 0 : h-NSHeight(window.contentLayoutRect);
    if (s->glass_mask || s->blur_fade || s->backdrop_shade) {
        NSRect initial = window.frame;
        [window setFrame:NSInsetRect(initial, 9, 7) display:NO];
        [root.superview layoutSubtreeIfNeeded];
        if (NSWidth(root.bounds) == w || !verify_range(s,white) ||
            !([b[@"frost"] floatValue] > 0 ? verify_soft(s,from,to,vertical) : verify_gradient(s,from,to,vertical))) return nil;
        [window setFrame:initial display:NO];
        [root.superview layoutSubtreeIfNeeded];
        if (NSWidth(root.bounds) != w || NSHeight(root.bounds) != h ||
            !verify_range(s,white) ||
            !([b[@"frost"] floatValue] > 0 ? verify_soft(s,from,to,vertical) : verify_gradient(s,from,to,vertical))) return nil;
    }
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
    CGPathRef mask=full ? CGPathCreateWithRect(root.bounds,NULL) : CGPathCreateWithRoundedRect(root.bounds,16,16,NULL);
    CGContextAddPath(ctx,mask);
    CGPathRelease(mask);
    CGContextClip(ctx);
    if (chart) {
        draw_chart(ctx,root.bounds,dark);
        [s->backdrop_shade.layer renderInContext:ctx];
    }
    CGContextDrawImage(ctx,root.bounds,image);
    CGImageRelease(image);
    NSMutableArray *positions=[NSMutableArray array];
    NSGraphicsContext *dest=[NSGraphicsContext graphicsContextWithCGContext:ctx flipped:NO];
    [NSGraphicsContext saveGraphicsState];
    [NSGraphicsContext setCurrentContext:dest];
    bool fits=true;
    for (int i=0; !full && i<3; i++) {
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
             @"whiteLevel":@(s->white_level), @"blurRadius":@(blur_radius(s)), @"tintedFrost":@(s->frost_view != nil),
             @"simulatedFullscreen":@(full), @"mask":@(s->glass_mask != nil || s->blur_fade != nil), @"nativeGlass":@(s->glass_native), @"visible":@(window.visible), @"fits":@(fits),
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
        if ([frame[@"tabbed"] boolValue]) flags|=UI_WINDOW_TABBED;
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
