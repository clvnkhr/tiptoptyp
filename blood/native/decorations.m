#import "host.h"

static NSColor *bracketInk(NSString *role, TTWindow *w) {
    TTDict options = w.prefs[@"rainbow_brackets"];
    if (options && options[@"enabled"] && ![options[@"enabled"] boolValue]) return w.colors[@"foreground"];
    NSArray *palettes = options[@"palettes"];
    NSInteger family = [[role substringFromIndex:7] integerValue] - 1;
    NSUInteger depth = [role.pathExtension integerValue] % 4;
    if (![palettes isKindOfClass:NSArray.class] || palettes.count != 4) palettes = @[@"Spectrum",@"Forest",@"Sunset",@"Orchid"];
    static NSDictionary *schemes;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        schemes = @{
            @"Spectrum":@[@[@"#956000",@"#005fbb",@"#a62380",@"#00756a"],@[@"#f6c65b",@"#79bcff",@"#f29bd4",@"#67d6c3"]],
            @"Forest":@[@[@"#197348",@"#007881",@"#526c00",@"#286298"],@[@"#86d99f",@"#6dd3dd",@"#c4d772",@"#8cbfe9"]],
            @"Sunset":@[@[@"#b04b10",@"#ac3158",@"#8c6120",@"#974f85"],@[@"#ffac73",@"#f58da7",@"#eacd80",@"#e9a0cf"]],
            @"Orchid":@[@[@"#7950b6",@"#9e376b",@"#405bb2",@"#875186"],@[@"#c6a5f5",@"#f3a0c8",@"#abb5ff",@"#d7a2d5"]]
        };
    });
    return TTColor(schemes[palettes[family]][w.dark ? 1 : 0][depth]);
}

static void overrideStyle(NSMutableDictionary *attrs, TTDict rule) {
    if (![rule isKindOfClass:NSDictionary.class]) return;
    NSColor *ink = TTColor(rule[@"foreground"]), *paper = TTColor(rule[@"background"]);
    if (ink) attrs[NSForegroundColorAttributeName] = ink;
    if (paper) attrs[NSBackgroundColorAttributeName] = paper;
    if ([rule[@"weight"] isKindOfClass:NSNumber.class]) attrs[NSStrokeWidthAttributeName] = [rule[@"weight"] doubleValue] >= 600 ? @(-2.5) : @0;
    if ([rule[@"italic"] isKindOfClass:NSNumber.class]) attrs[NSObliquenessAttributeName] = [rule[@"italic"] boolValue] ? @0.22 : @0;
    if ([rule[@"underline"] isKindOfClass:NSNumber.class]) attrs[NSUnderlineStyleAttributeName] = rule[@"underline"];
    if ([rule[@"strikethrough"] isKindOfClass:NSNumber.class]) attrs[NSStrikethroughStyleAttributeName] = rule[@"strikethrough"];
}

@implementation TTWindow (Decorations)
- (void)watchViewport {
    self.source.contentView.postsBoundsChangedNotifications = YES;
    [NSNotificationCenter.defaultCenter addObserver:self selector:@selector(editorScrolled:) name:NSViewBoundsDidChangeNotification object:self.source.contentView];
    self.context = TTLabel(@"",12,NSFontWeightMedium);
    self.context.drawsBackground = YES;
    self.context.hidden = YES;
    [self.documents addSubview:self.context];
}
- (void)editorScrolled:(NSNotification *)change {
    if (self.changing || self.arranging || !self.owner) return;
    if (self.gitComparing) [self scrollComparison:change];
    [self.gutter setNeedsDisplay:YES];
    [self perform:@"viewport" value:nil];
}
- (NSString *)visibleEditor { return [self visibleText:self.editor]; }
- (NSString *)visibleText:(NSTextView *)editor {
    NSRect bounds = editor.visibleRect;
    bounds.origin.y -= editor.textContainerInset.height;
    NSLayoutManager *layout = editor.layoutManager;
    NSRange glyphs = [layout glyphRangeForBoundingRect:bounds inTextContainer:editor.textContainer];
    NSRange chars = [layout characterRangeForGlyphRange:glyphs actualGlyphRange:NULL];
    return TTJSON(@{@"start":@(chars.location), @"end":@(NSMaxRange(chars))});
}
- (void)applyDecorations:(TTDict)data { [self applyDecorations:data editor:self.editor]; }
- (void)applyDecorations:(TTDict)data editor:(NSTextView *)editor {
    if (editor.hasMarkedText) return;
    NSString *s = editor.string;
    NSRange zone = TTRange(data[@"range"], s.length);
    NSLayoutManager *layout = editor.layoutManager;
    for (NSAttributedStringKey attr in @[NSForegroundColorAttributeName,NSUnderlineStyleAttributeName,
            NSUnderlineColorAttributeName,NSObliquenessAttributeName,NSStrokeWidthAttributeName,NSStrikethroughStyleAttributeName])
        [layout removeTemporaryAttribute:attr forCharacterRange:zone];
    if (!self.findBar || self.findBar.hidden) [layout removeTemporaryAttribute:NSBackgroundColorAttributeName forCharacterRange:zone];
    NSMutableDictionary *styles = [NSMutableDictionary dictionary];
    for (TTDict mark in data[@"marks"]) {
        NSRange r = TTRange(mark, s.length);
        if (!r.length || r.location < zone.location || NSMaxRange(r) > NSMaxRange(zone)) continue;
        NSString *role = mark[@"role"];
        NSMutableDictionary *attrs = styles[role];
        if (!attrs) {
            NSColor *color = [role hasPrefix:@"bracket"] ? bracketInk(role,self) : self.colors[role];
            attrs = [NSMutableDictionary dictionary];
            if ([role isEqual:@"usage"]) {
                attrs[NSUnderlineStyleAttributeName] = @(NSUnderlineStyleDouble);
                attrs[NSUnderlineColorAttributeName] = self.colors[@"accent"] ?: NSColor.controlAccentColor;
            } else if ([@[@"error",@"warning",@"info"] containsObject:role]) {
                attrs[NSUnderlineStyleAttributeName] = @(NSUnderlinePatternDot | NSUnderlineStyleThick);
                attrs[NSUnderlineColorAttributeName] = color ?: NSColor.systemOrangeColor;
            } else {
                if (color) attrs[NSForegroundColorAttributeName] = color;
                if ([role isEqual:@"heading"]) attrs[NSStrokeWidthAttributeName] = @(-2.5);
                if ([role isEqual:@"comment"] || [role isEqual:@"emphasis"]) attrs[NSObliquenessAttributeName] = @0.2;
                TTDict themes = self.prefs[@"typst_overrides"];
                if ([themes isKindOfClass:NSDictionary.class]) {
                    TTDict override = themes[self.dark ? @"dark" : @"light"];
                    if ([override isKindOfClass:NSDictionary.class]) overrideStyle(attrs,override[role]);
                }
            }
            styles[role] = attrs;
        }
        [layout addTemporaryAttributes:attrs forCharacterRange:r];
        if ([role isEqual:@"string"] && (r.length == 9 || r.length == 11) && [s characterAtIndex:r.location+1] == '#') {
            NSColor *color = TTColor([s substringWithRange:NSMakeRange(r.location+1,r.length-2)]);
            if (color) {
                NSColor *ink = color.brightnessComponent > 0.62 ? NSColor.blackColor : NSColor.whiteColor;
                [layout addTemporaryAttributes:@{NSBackgroundColorAttributeName:color,NSForegroundColorAttributeName:ink} forCharacterRange:r];
            }
        }
    }
    NSArray *rules = self.prefs[@"highlight_rules"] ?: @[
        @{@"text":@"TODO:",@"enabled":@YES,@"style":@{@"weight":@700,@"underline":@YES}},
        @{@"text":@"FIXME:",@"enabled":@YES,@"style":@{@"weight":@700,@"underline":@YES}}];
    for (TTDict rule in rules) {
        if (![rule isKindOfClass:NSDictionary.class]) continue;
        NSString *needle = rule[@"text"];
        if (![needle isKindOfClass:NSString.class] || !needle.length || ![rule[@"enabled"] boolValue]) continue;
        NSMutableDictionary *attrs = [NSMutableDictionary dictionary];
        overrideStyle(attrs,rule[@"style"]);
        NSRange search = zone;
        for (NSUInteger n = 0; n < 1000 && search.length; n++) {
            NSRange match = [s rangeOfString:needle options:NSLiteralSearch range:search];
            if (match.location == NSNotFound) break;
            [layout addTemporaryAttributes:attrs forCharacterRange:match];
            search = NSMakeRange(NSMaxRange(match),NSMaxRange(zone)-NSMaxRange(match));
        }
    }
    if (editor != self.editor) { [editor setNeedsDisplay:YES]; return; }
    self.context.hidden = ![data[@"context"] length];
    self.context.stringValue = [@"  " stringByAppendingString:data[@"context"] ?: @""];
    self.context.backgroundColor = self.colors[@"surface"] ?: NSColor.windowBackgroundColor;
    self.context.textColor = self.colors[@"heading"] ?: NSColor.labelColor;
    [self.editor setNeedsDisplay:YES];
}
@end
