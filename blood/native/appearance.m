#import "host.h"
#import <dlfcn.h>
#import <QuartzCore/QuartzCore.h>
#import <CoreText/CoreText.h>

NSColor *TTColor(id value) {
    if ([value isKindOfClass:NSDictionary.class]) {
        for (NSString *key in @[@"r",@"g",@"b"]) if (![value[key] isKindOfClass:NSNumber.class]) return nil;
        return [NSColor colorWithSRGBRed:[value[@"r"] doubleValue]/255 green:[value[@"g"] doubleValue]/255
            blue:[value[@"b"] doubleValue]/255 alpha:value[@"a"] ? [value[@"a"] doubleValue]/255 : 1];
    }
    if (![value isKindOfClass:NSString.class] || ![value hasPrefix:@"#"] || ([value length] != 7 && [value length] != 9)) return nil;
    unsigned int rgb;
    NSScanner *scanner = [NSScanner scannerWithString:[value substringFromIndex:1]];
    if (![scanner scanHexInt:&rgb] || !scanner.isAtEnd) return nil;
    CGFloat alpha = 1;
    if ([value length] == 9) { alpha = (rgb & 255)/255.0; rgb >>= 8; }
    return [NSColor colorWithSRGBRed:(rgb >> 16)/255.0 green:((rgb >> 8)&255)/255.0 blue:(rgb&255)/255.0 alpha:alpha];
}

static NSColor *adjust(NSColor *source, TTDict prefs) {
    if (!source) return nil;
    CGFloat hue = [prefs[@"theme_hue_shift_degrees"] doubleValue] / 360.0;
    if ([prefs[@"theme_invert"] boolValue])
        source = [NSColor colorWithSRGBRed:1-source.redComponent green:1-source.greenComponent blue:1-source.blueComponent alpha:source.alphaComponent];
    return !hue ? source : [NSColor colorWithHue:fmod(source.hueComponent+fmod(hue,1)+1,1)
        saturation:source.saturationComponent brightness:source.brightnessComponent alpha:source.alphaComponent];
}
NSArray *TTRGB(NSColor *input) {
    NSColor *c = [input colorUsingColorSpace:NSColorSpace.sRGBColorSpace];
    return @[@(lround(c.redComponent*255)), @(lround(c.greenComponent*255)), @(lround(c.blueComponent*255))];
}
NSFont *TTFont(TTDict p, NSString *key, CGFloat size, BOOL mono) {
    NSString *name = p[[key stringByAppendingString:@"_font_family"]];
    NSString *file = p[[key stringByAppendingString:@"_font_path"]];
    if ([file isKindOfClass:NSString.class] && file.isAbsolutePath) {
        NSURL *url = [NSURL fileURLWithPath:file];
        NSArray *faces = CFBridgingRelease(CTFontManagerCreateFontDescriptorsFromURL((__bridge CFURLRef)url));
        NSUInteger i = [p[[key stringByAppendingString:@"_font_face_index"]] integerValue];
        if (i < faces.count) {
            NSFont *face = CFBridgingRelease(CTFontCreateWithFontDescriptor((__bridge CTFontDescriptorRef)faces[i], size, NULL));
            if (face) return face;
        }
    }
    CGFloat weight = [p[[key stringByAppendingString:@"_font_weight"]] doubleValue] ?: 400;
    if ([name isKindOfClass:NSString.class] && name.length) {
        NSFont *font = [NSFontManager.sharedFontManager fontWithFamily:name traits:0 weight:MAX(1, MIN(14, round(weight / 75))) size:size];
        if (font) return font;
        font = [NSFont fontWithName:name size:size];
        if (font) return font;
    }
    NSFontWeight w = MAX(-0.8, MIN(0.62, (weight-400)/720));
    if (mono) {
        static dispatch_once_t fonts;
        dispatch_once(&fonts, ^{
            for (NSString *name in @[@"Regular",@"Bold",@"Italic",@"BoldItalic"]) {
                NSString *path = [TTBase() stringByAppendingPathComponent:[NSString stringWithFormat:@"assets/fonts/hack/Hack-%@.ttf",name]];
                CTFontManagerRegisterFontsForURL((__bridge CFURLRef)[NSURL fileURLWithPath:path],kCTFontManagerScopeProcess,NULL);
            }
        });
        NSFont *hack = [NSFont fontWithName:weight > 550 ? @"Hack-Bold" : @"Hack-Regular" size:size];
        return hack ?: [NSFont monospacedSystemFontOfSize:size weight:w];
    }
    return [NSFont systemFontOfSize:size weight:w];
}

static void gradient(CAGradientLayer *layer, NSString *direction, NSColor *start, NSColor *end) {
    NSDictionary *points = @{@"left":@[@1,@0.5,@0,@0.5], @"right":@[@0,@0.5,@1,@0.5],
                             @"up":@[@0.5,@0,@0.5,@1], @"down":@[@0.5,@1,@0.5,@0]};
    NSArray *p = points[direction ?: @"none"];
    if (!p) { end = start; p = points[@"up"]; }
    layer.startPoint = CGPointMake([p[0] doubleValue],[p[1] doubleValue]);
    layer.endPoint = CGPointMake([p[2] doubleValue],[p[3] doubleValue]);
    layer.colors = @[(id)start.CGColor, (id)end.CGColor];
}
// Blur belongs to the compositor behind the window. A visual-effect view
// would bake a second material into both the theme tint and saved PNGs.
static BOOL blurRadius(NSWindow *window, int radius) {
    static void *(*connection)(void);
    static int (*apply)(void *,uintptr_t,int);
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        connection = dlsym(RTLD_DEFAULT,"CGSDefaultConnectionForThread");
        apply = dlsym(RTLD_DEFAULT,"CGSSetWindowBackgroundBlurRadius");
    });
    return connection && apply && window.windowNumber > 0 && apply(connection(),window.windowNumber,radius) == 0;
}

static id blurFilter(NSInteger a, NSInteger b, NSString *direction) {
    Class factory = NSClassFromString(@"CAFilter");
    SEL filterSelector = NSSelectorFromString(@"filterWithType:");
    if (![factory respondsToSelector:filterSelector] || MAX(a,b) == 0) return nil;
    id (*make)(id,SEL,NSString *) = (void *)[factory methodForSelector:filterSelector];
    id filter = make(factory,filterSelector,@"variableBlur");
    if (!filter) return nil;
    // Stretch a normalized linear ramp. Only the two radii and direction
    // influence the mask, never the document or current window size.
    BOOL alongX = [direction isEqual:@"left"] || [direction isEqual:@"right"];
    BOOL flip = [direction isEqual:@"left"] || [direction isEqual:@"up"];
    size_t width = alongX ? 256 : 2, height = alongX ? 2 : 256;
    CGColorSpaceRef rgb = CGColorSpaceCreateDeviceRGB();
    CGContextRef ctx = CGBitmapContextCreate(NULL,width,height,8,width*4,rgb,kCGImageAlphaPremultipliedLast);
    CGColorSpaceRelease(rgb);
    if (!ctx) return nil;
    uint8_t *bytes = CGBitmapContextGetData(ctx);
    for (size_t y = 0; y < height; ++y) for (size_t x = 0; x < width; ++x) {
        CGFloat t = (alongX ? x : y)/255.0;
        if (flip) t = 1-t;
        bytes[4*(width*y+x)+3] = lround(255.0*((1-t)*a+t*b)/MAX(a,b));
    }
    id image = CFBridgingRelease(CGBitmapContextCreateImage(ctx));
    CGContextRelease(ctx);
    if (!image) return nil;
    [filter setValue:@(MAX(a,b)) forKey:@"inputRadius"];
    [filter setValue:image forKey:@"inputMaskImage"];
    [filter setValue:@YES forKey:@"inputNormalizeEdges"];
    return filter;
}

@implementation TTWindow (Appearance)
- (void)removeBlur {
    [self.backdrop removeFromSuperlayer];
    self.backdrop = nil;
    self.blurKey = nil;
    if (self.uniformBlur) blurRadius(self.window,0);
    self.uniformBlur = NO;
}
- (void)applyBlur:(TTDict)p {
    BOOL enabled = !self.window.opaque && (!p[@"blur"] || [p[@"blur"] boolValue]);
    NSInteger a = enabled ? MIN(50,MAX(0,[p[@"blur_radius"] ?: @8 integerValue])) : 0;
    NSString *fade = p[@"blur_fade"] ?: @"none";
    NSInteger b = enabled && ![fade isEqual:@"none"] ? MIN(50,MAX(0,[p[@"blur_end_radius"] integerValue])) : a;
    CALayer *host = self.window.contentView.layer;
    if (!self.window.isVisible || !host) return;
    NSArray *key = @[@(a),@(b),fade,@(self.window.windowNumber),@(self.window.backingScaleFactor)];
    if ([self.blurKey isEqual:key] && (!self.backdrop || self.backdrop.superlayer == host)) return;
    [self removeBlur];
    if (a != b) {
        // Match the existing macOS optional directional effect. Falling back
        // to uniform blur must preserve the actual window alpha.
        @try {
            Class layerClass = NSClassFromString(@"CABackdropLayer");
            if ([layerClass instancesRespondToSelector:NSSelectorFromString(@"setWindowServerAware:")]) {
                id filter = blurFilter(a,b,fade);
                if (filter) {
                    CALayer *layer = [layerClass new];
                    [layer setValue:@YES forKey:@"windowServerAware"];
                    layer.frame = host.bounds;
                    layer.geometryFlipped = YES;
                    layer.contentsScale = self.window.backingScaleFactor;
                    layer.masksToBounds = YES;
                    layer.autoresizingMask = kCALayerWidthSizable | kCALayerHeightSizable;
                    layer.filters = @[filter];
                    [host insertSublayer:layer atIndex:0];
                    self.backdrop = layer;
                }
            }
        } @catch (NSException *error) { [self removeBlur]; }
    }
    if (!self.backdrop && MAX(a,b)) self.uniformBlur = blurRadius(self.window,(int)MAX(a,b));
    self.blurKey = key;
    if (getenv("TIPTOPTYP_UI_TRACE") && self.traces++ < 128) {
        fprintf(stderr,"ui.background window=%lu opaque=%d blur=%s\n",(unsigned long)self.identifier,self.window.opaque,
            self.backdrop ? "variable" : self.uniformBlur ? "uniform" : "none");
    }
}
- (void)applyBackground {
    TTDict p = self.prefs[@"window_background"];
    if (![p isKindOfClass:NSDictionary.class]) p = @{};
    BOOL enabled = (!p[@"enabled"] || [p[@"enabled"] boolValue]) && !(self.window.styleMask & NSWindowStyleMaskFullScreen);
    NSColor *surface = self.colors[@"background"] ?: NSColor.windowBackgroundColor;
    CGFloat a = enabled ? MIN(1, MAX(0, [p[@"opacity_percent"] ?: @80 doubleValue]/100)) : 1;
    CGFloat b = enabled ? MIN(1, MAX(0, [p[@"opacity_end_percent"] ?: @100 doubleValue]/100)) : 1;
    BOOL translucent = a < 1 || (b < 1 && p[@"transparency_fade"] && ![p[@"transparency_fade"] isEqual:@"none"]);
    NSView *root = self.window.contentView;
    if (!self.tint) {
        self.tint = [[NSView alloc] initWithFrame:root.bounds];
        self.tint.layer = [CAGradientLayer layer];
        self.tint.wantsLayer = YES;
        self.tint.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
        [root addSubview:self.tint positioned:NSWindowBelow relativeTo:nil];
    }
    self.window.opaque = !translucent;
    self.window.backgroundColor = translucent ? NSColor.clearColor : surface;
    [CATransaction begin];
    [CATransaction setDisableActions:YES];
    gradient((CAGradientLayer *)self.tint.layer,p[@"transparency_fade"],
             [surface colorWithAlphaComponent:a],[surface colorWithAlphaComponent:b]);
    for (NSView *view in @[self.documents,self.rail,self.bottom]) {
        view.wantsLayer = YES;
        NSColor *color = view == self.documents ? surface : self.colors[@"surface"] ?: surface;
        view.layer.backgroundColor = [color colorWithAlphaComponent:translucent ? 0.10 : 1].CGColor;
    }
    [self applyBlur:p];
    [CATransaction commit];
}
- (void)skinPanel:(NSWindow *)panel {
    TTDict p = self.prefs[@"window_background"];
    NSView *root = panel.contentView;
    NSView *tint = nil;
    for (NSView *v in root.subviews) if ([v.identifier isEqual:@"window-tint"]) { tint = v; break; }
    if (!tint) {
        tint = [[NSView alloc] initWithFrame:root.bounds];
        tint.identifier = @"window-tint";
        tint.layer = [CAGradientLayer layer];
        tint.wantsLayer = YES;
        tint.autoresizingMask = NSViewWidthSizable|NSViewHeightSizable;
        [root addSubview:tint positioned:NSWindowBelow relativeTo:nil];
    }
    BOOL enabled = !p[@"enabled"] || [p[@"enabled"] boolValue];
    CGFloat a = enabled ? [p[@"opacity_percent"] ?: @80 doubleValue]/100 : 1;
    CGFloat b = enabled ? [p[@"opacity_end_percent"] ?: @100 doubleValue]/100 : 1;
    panel.opaque = !(a < 1 || (b < 1 && p[@"transparency_fade"] && ![p[@"transparency_fade"] isEqual:@"none"]));
    NSColor *base = self.colors[@"background"] ?: NSColor.windowBackgroundColor;
    panel.backgroundColor = panel.opaque ? base : NSColor.clearColor;
    [CATransaction begin];
    [CATransaction setDisableActions:YES];
    gradient((CAGradientLayer *)tint.layer,p[@"transparency_fade"],[base colorWithAlphaComponent:a],[base colorWithAlphaComponent:b]);
    [CATransaction commit];
    if (panel.visible) blurRadius(panel,!panel.opaque && (!p[@"blur"] || [p[@"blur"] boolValue]) ? [p[@"blur_radius"] ?: @8 intValue] : 0);
}
- (void)applyPalette:(TTDict)theme {
    NSMutableDictionary *colors = [NSMutableDictionary dictionary];
    for (NSString *key in theme[@"colors"]) {
        NSColor *color = adjust(TTColor(theme[@"colors"][key]), self.prefs);
        if (color) colors[key] = color;
    }
    self.colors = colors;
    [self configureEditor];
    self.dark = [theme[@"dark"] boolValue] != [self.prefs[@"theme_invert"] boolValue];
    self.window.appearance = [NSAppearance appearanceNamed:self.dark ? NSAppearanceNameDarkAqua : NSAppearanceNameAqua];
    self.status.textColor = self.welcome.textColor = colors[@"foreground"];
    self.info.textColor = colors[@"muted"];
    CGFloat scale = ([self.prefs[@"ui_scale_percent"] doubleValue] ?: 100)/100;
    BOOL mono = [self.prefs[@"ui_font_monospace"] boolValue];
    self.status.font = TTFont(self.prefs, @"ui", 12*scale, mono);
    self.info.font = TTFont(self.prefs, @"ui", 11*scale, mono);
    for (NSControl *item in self.toolbar.subviews) if ([item isKindOfClass:NSControl.class]) item.font = TTFont(self.prefs, @"ui", 12*scale, mono);
    [self applyBackground];
    [self.viewer applyAppearance];
    [self refreshEditor];
    [self.list.table reloadData];
    [self.events.table reloadData];
    [self arrange];
    if (self.chrome) [self refreshTabs];
}
- (NSString *)importTheme:(NSString *)path {
    NSFileManager *fm = NSFileManager.defaultManager;
    NSDictionary *attrs = [fm attributesOfItemAtPath:path error:nil];
    if (![attrs[NSFileType] isEqual:NSFileTypeRegular] || attrs.fileSize > 4*1024*1024) return @"";
    NSData *bytes = [NSData dataWithContentsOfFile:path];
    if (!bytes) return @"";
    id value;
    if ([path.pathExtension.lowercaseString isEqual:@"tmtheme"])
        value = [NSPropertyListSerialization propertyListWithData:bytes options:0 format:nil error:nil];
    else value = [NSJSONSerialization JSONObjectWithData:bytes options:NSJSONReadingJSON5Allowed error:nil];
    return [value isKindOfClass:NSDictionary.class] && [NSJSONSerialization isValidJSONObject:value] ? TTJSON(value) : @"";
}
@end
