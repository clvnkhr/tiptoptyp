#import "host.h"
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
@implementation TTWindow (Appearance)
- (void)applyBackground {
    TTDict p = self.prefs[@"window_background"];
    BOOL enabled = (!p || [p[@"enabled"] boolValue]) && !(self.window.styleMask & NSWindowStyleMaskFullScreen);
    NSColor *surface = self.colors[@"background"] ?: NSColor.windowBackgroundColor;
    CGFloat a = enabled ? MIN(1, MAX(0, [p[@"opacity_percent"] ?: @80 doubleValue]/100)) : 1;
    CGFloat b = enabled ? MIN(1, MAX(0, [p[@"opacity_end_percent"] ?: @100 doubleValue]/100)) : 1;
    NSView *root = self.window.contentView;
    if (!self.blur) {
        self.blur = [[NSVisualEffectView alloc] initWithFrame:root.bounds];
        self.blur.material = NSVisualEffectMaterialUnderWindowBackground;
        self.blur.blendingMode = NSVisualEffectBlendingModeBehindWindow;
        self.blur.state = NSVisualEffectStateActive;
        self.blur.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
        self.blur.wantsLayer = YES;
        [root addSubview:self.blur positioned:NSWindowBelow relativeTo:nil];
        self.tint = [[NSView alloc] initWithFrame:root.bounds];
        self.tint.layer = [CAGradientLayer layer];
        self.tint.wantsLayer = YES;
        self.tint.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
        [root addSubview:self.tint positioned:NSWindowAbove relativeTo:self.blur];
    }
    self.window.opaque = !enabled;
    self.window.backgroundColor = enabled ? NSColor.clearColor : surface;
    self.blur.hidden = !enabled || (p && ![p[@"blur"] boolValue]);
    [CATransaction begin];
    [CATransaction setDisableActions:YES];
    gradient((CAGradientLayer *)self.tint.layer, p[@"transparency_fade"],
             [surface colorWithAlphaComponent:a], [surface colorWithAlphaComponent:b]);
    CAGradientLayer *mask = [CAGradientLayer layer];
    mask.frame = self.blur.bounds;
    mask.autoresizingMask = kCALayerWidthSizable | kCALayerHeightSizable;
    gradient(mask, p[@"blur_fade"], [NSColor.blackColor colorWithAlphaComponent:MIN(1, [p[@"blur_radius"] ?: @8 doubleValue]/16)],
             [NSColor.blackColor colorWithAlphaComponent:MIN(1, [p[@"blur_end_radius"] doubleValue]/16)]);
    self.blur.layer.mask = mask;
    [CATransaction commit];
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
