#import "host.h"
#import <QuartzCore/QuartzCore.h>

@interface TTTitleBar : NSView
@property (weak) TTWindow *host;
@end
@implementation TTTitleBar
- (BOOL)mouseDownCanMoveWindow { return YES; }
- (void)drawRect:(NSRect)dirty {
    [(self.host.colors[@"border"] ?: NSColor.separatorColor) setFill];
    NSRectFill(NSMakeRect(0,0,NSWidth(self.bounds),1));
    for (NSView *v in self.subviews) {
        if (v.hidden || ![@[@"application.command_palette",@"application.settings"] containsObject:v.identifier ?: @""]) continue;
        NSRectFill(NSMakeRect(NSMinX(v.frame)-4,3,1,NSHeight(self.bounds)-6));
    }
}
@end

@interface TTBarButton : NSButton
@property (weak) TTWindow *host;
@property BOOL hovered;
@end
@implementation TTBarButton
- (BOOL)mouseDownCanMoveWindow { return NO; }
- (void)updateTrackingAreas {
    [super updateTrackingAreas];
    for (NSTrackingArea *area in self.trackingAreas) if (area.owner == self) [self removeTrackingArea:area];
    [self addTrackingArea:[[NSTrackingArea alloc] initWithRect:NSZeroRect
        options:NSTrackingInVisibleRect|NSTrackingMouseEnteredAndExited|NSTrackingActiveInKeyWindow owner:self userInfo:nil]];
}
- (void)mouseEntered:(NSEvent *)event { self.hovered = YES; self.needsDisplay = YES; }
- (void)mouseExited:(NSEvent *)event { self.hovered = NO; self.needsDisplay = YES; }
- (void)drawRect:(NSRect)dirty {
    TTDict colors = self.host.colors;
    BOOL logo = [self.identifier isEqual:@"window.color"];
    BOOL transparent = [self.identifier hasPrefix:@"tabs."] || [self.identifier hasPrefix:@"menu."] || logo;
    if (!transparent || self.hovered || self.highlighted) {
        NSColor *fill = self.highlighted ? colors[@"selection"] : self.hovered ? colors[@"border"] : colors[@"surface"];
        [[fill colorWithAlphaComponent:(self.hovered || self.highlighted) ? 0.37 : 1] setFill];
        [[NSBezierPath bezierPathWithRoundedRect:self.bounds xRadius:2 yRadius:2] fill];
    }
    NSFont *font = self.font ?: [NSFont systemFontOfSize:12];
    NSColor *ink = self.contentTintColor ?: colors[@"foreground"] ?: NSColor.labelColor;
    NSMutableAttributedString *text = [[NSMutableAttributedString alloc] initWithString:self.title
        attributes:@{NSForegroundColorAttributeName:ink,NSFontAttributeName:font}];
    if (logo && text.length == 3) [text addAttribute:NSForegroundColorAttributeName value:colors[@"accent"] ?: NSColor.controlAccentColor range:NSMakeRange(2,1)];
    NSImage *icon = self.image;
    CGFloat size = MAX(10, MIN(16, font.pointSize + 1)), gap = text.length && icon ? 5 : 0;
    CGFloat start = self.alignment == NSTextAlignmentLeft ? 4 : MAX(1, round((NSWidth(self.bounds)-text.size.width-(icon ? size+gap : 0))/2));
    if (icon) {
        NSRect frame = NSMakeRect(start, round((NSHeight(self.bounds)-size)/2), size, size);
        NSImageSymbolConfiguration *config = [NSImageSymbolConfiguration configurationWithPaletteColors:@[ink]];
        NSImage *image = [icon imageWithSymbolConfiguration:config] ?: icon;
        CGFloat factor = MIN(size / MAX(1, image.size.width), size / MAX(1, image.size.height));
        NSSize fit = NSMakeSize(image.size.width * factor, image.size.height * factor);
        [image drawInRect:NSMakeRect(NSMidX(frame)-fit.width/2,NSMidY(frame)-fit.height/2,fit.width,fit.height)];
        start += size + gap;
    }
    if (text.length) {
        NSMutableParagraphStyle *paragraph = [NSMutableParagraphStyle new];
        paragraph.lineBreakMode = NSLineBreakByTruncatingTail;
        [text addAttribute:NSParagraphStyleAttributeName value:paragraph range:NSMakeRange(0, text.length)];
        [text drawInRect:NSMakeRect(start, floor((NSHeight(self.bounds)-text.size.height)/2), MAX(0,NSWidth(self.bounds)-start-1),text.size.height)];
    }
}
@end

@implementation TTWindow (TitleBar)
- (NSButton *)barButton:(NSString *)action title:(NSString *)title icon:(NSString *)symbol hint:(NSString *)hint parent:(NSView *)parent {
    TTBarButton *b = [TTBarButton new];
    b.bordered = NO;
    b.host = self;
    b.title = title;
    b.identifier = action;
    b.toolTip = hint;
    [b setAccessibilityLabel:hint];
    b.target = self;
    b.action = @selector(clicked:);
    b.alignment = NSTextAlignmentCenter;
    if (symbol) b.image = [NSImage imageWithSystemSymbolName:symbol accessibilityDescription:hint];
    [parent addSubview:b];
    return b;
}
- (void)buildTitleBar {
    self.window.titleVisibility = NSWindowTitleHidden;
    self.window.titlebarAppearsTransparent = YES;
    self.window.titlebarSeparatorStyle = NSTitlebarSeparatorStyleNone;
    self.window.movableByWindowBackground = YES;
    TTTitleBar *top = [TTTitleBar new];
    top.host = self;
    self.toolbar = top;
    [self.window.contentView addSubview:top];
    [self barButton:@"window.color" title:@"ttt" icon:nil hint:@"Window color" parent:top];
    for (NSString *name in @[@"File",@"Edit",@"View",@"Help"])
        [self barButton:[@"menu." stringByAppendingString:name.lowercaseString] title:name icon:nil hint:name parent:top];
    [self barButton:@"application.command_palette" title:@"Commands" icon:@"magnifyingglass" hint:@"Commands" parent:top];
    [self barButton:@"editor.toggle_tex_mode" title:@"miTeX" icon:nil hint:@"TeX dollar notation" parent:top];
    [self barButton:@"editor.line_wrap" title:@"" icon:@"text.alignleft" hint:@"Line wrapping" parent:top];
    [self barButton:@"edit.find" title:@"" icon:@"magnifyingglass" hint:@"Find" parent:top];
    self.playButton = [self barButton:@"build.toggle_automatic_compilation" title:@"" icon:@"pause.fill" hint:@"Pause or resume preview" parent:top];
    [self barButton:@"build.options" title:@"Typst" icon:@"gearshape" hint:@"Compiler and preview" parent:top];
    [self barButton:@"application.settings" title:@"" icon:@"wrench" hint:@"Settings" parent:top];
    [self barButton:@"view.layout" title:@"Layout" icon:@"rectangle.split.2x1" hint:@"Layout" parent:top];
    self.tabStrip = [NSView new];
    self.tabs = TTScroll(self.tabStrip);
    self.tabs.hasVerticalScroller = NO;
    self.tabs.hasHorizontalScroller = NO;
    self.tabs.automaticallyAdjustsContentInsets = NO;
    self.tabs.contentInsets = NSEdgeInsetsZero;
    self.tabs.drawsBackground = NO;
    [top addSubview:self.tabs];
}
- (CGFloat)layoutTitleBar:(CGSize)size {
    CGFloat scale = MAX(0.75,MIN(1.5, ([self.prefs[@"ui_scale_percent"] doubleValue] ?: 100)/100));
    CGFloat height = MAX(30,round(30*scale)), h = round(20*scale);
    CGFloat x = (self.window.styleMask & NSWindowStyleMaskFullScreen) ? 7 : 86;
    CGFloat right = size.width - 7;
    self.toolbar.frame = NSMakeRect(0,size.height-height,size.width,height);
    BOOL menus = !self.prefs[@"titlebar_menus"] || [self.prefs[@"titlebar_menus"] boolValue];
    BOOL compact = size.width < 960 * scale;
    NSArray *buttons = self.toolbar.subviews;
    for (NSInteger i = 0; i < 6; i++) {
        NSButton *b = buttons[i];
        BOOL label = !compact || i != 5;
        if (i == 5) b.title = label ? @"Commands" : @"";
        b.hidden = i > 0 && i < 5 && (!menus || compact);
        if (b.hidden) continue;
        if (i == 5) x += 8;
        CGFloat w = round((i == 5 ? (label ? 98 : 26) : i == 0 ? 30 : i == 3 ? 39 : 35) * scale);
        b.frame = NSMakeRect(x,round((height-h)/2),w,h);
        if (i == 0) b.font = TTMono(14*scale);
        x += w + 1;
    }
    for (NSInteger i = 12; i >= 6; i--) {
        NSButton *b = buttons[i];
        BOOL tex = [self.language isEqual:@"LaTeX"];
        BOOL noDoc = ![self.chrome[@"tabs"] count];
        b.hidden = i == 6 ? ![self.language isEqual:@"Typst"] || compact || ![self.chrome[@"mitexAvailable"] boolValue] : i < 11 && noDoc;
        if (b.hidden) continue;
        CGFloat w = 26;
        if (i == 12) { b.title = compact ? @"" : @"Layout"; w = compact ? 26 : 72; }
        if (i == 10) {
            b.title = compact ? @"" : tex ? @"TeX" : [self.language isEqual:@"Markdown"] ? @"Markdown" : @"Typst";
            w = compact ? 26 : [b.title isEqual:@"Markdown"] ? 97 : 65;
        }
        if (i == 6) { w = 52; b.contentTintColor = [self.chrome[@"mitex"] boolValue] ? self.colors[@"accent"] : nil; }
        w = round(w*scale);
        right -= w;
        b.frame = NSMakeRect(right,round((height-h)/2),w,h);
        right -= i == 11 ? 10 : 4;
    }
    self.tabs.frame = NSMakeRect(x+4,round((height-h)/2),MAX(0,right-x-8),h);
    self.tabs.hidden = ![self.chrome[@"tabs"] count];
    self.toolbar.needsDisplay = YES;
    return height;
}
- (void)refreshTabs {
    for (NSView *v in self.tabStrip.subviews.copy) [v removeFromSuperview];
    CGFloat x = 0, h = NSHeight(self.tabs.frame) ?: 20;
    NSUInteger index = 0;
    NSRect reveal = NSZeroRect;
    NSArray *tabs = self.chrome[@"tabs"];
    BOOL anyPin = [tabs indexOfObjectPassingTest:^BOOL(TTDict tab, NSUInteger idx, BOOL *stop) { return [tab[@"pinned"] boolValue]; }] != NSNotFound;
    for (TTDict tab in tabs) {
        BOOL selected = [self.chrome[@"active"] unsignedIntegerValue] == index++;
        BOOL pin = [tab[@"pinned"] boolValue];
        NSString *name = [NSString stringWithFormat:@"%@%@", tab[@"name"], [tab[@"dirty"] boolValue] ? @" •" : @""];
        NSFont *font = TTFont(self.prefs, @"ui", h*0.61, NO);
        CGFloat textWidth = [name sizeWithAttributes:@{NSFontAttributeName:font}].width;
        CGFloat width = [self.prefs[@"fixed_tab_width"] boolValue] ? 185 : MIN(236, MAX(124, ceil(textWidth + 89)));
        NSView *cell = [[NSView alloc] initWithFrame:NSMakeRect(x,0,width,h)];
        cell.wantsLayer = YES;
        cell.layer.cornerRadius = 2;
        if (selected) cell.layer.backgroundColor = [self.colors[@"border"] colorWithAlphaComponent:0.36].CGColor;
        [self.tabStrip addSubview:cell];
        NSInteger tag = [tab[@"owner"] integerValue];
        NSString *ext = [tab[@"name"] pathExtension].lowercaseString;
        NSString *icon = [ext isEqual:@"typ"] ? @"𝐭" : [ext isEqual:@"tex"] ? @"T" : [ext isEqual:@"bib"] ? @"B" :
            [ext isEqual:@"md"] ? @"M" : @"·";
        NSButton *mark = [self barButton:@"tabs.select" title:icon icon:nil hint:tab[@"name"] parent:cell];
        mark.frame = NSMakeRect(0,0,20,h);
        mark.font = [NSFont systemFontOfSize:16 weight:NSFontWeightBold];
        mark.tag = tag;
        NSButton *b = [self barButton:@"tabs.select" title:name icon:nil hint:tab[@"name"] parent:cell];
        b.tag = tag;
        b.toolTip = tab[@"path"];
        b.font = font;
        b.alignment = NSTextAlignmentLeft;
        b.frame = NSMakeRect(18,0,width-60,h);
        NSButton *eye = [self barButton:@"tabs.pin" title:@"" icon:pin || (!anyPin && selected) ? @"eye" : @"eye.slash" hint:@"Use for preview" parent:cell];
        eye.tag = tag;
        eye.font = font;
        eye.contentTintColor = pin ? self.colors[@"accent"] : nil;
        eye.frame = NSMakeRect(width-41,0,22,h);
        NSButton *close = [self barButton:@"tabs.close" title:@"" icon:@"xmark" hint:@"Close" parent:cell];
        close.tag = tag;
        close.font = [NSFont systemFontOfSize:9];
        close.frame = NSMakeRect(width-19,0,18,h);
        if (selected) reveal = cell.frame;
        x += width + 6;
    }
    self.tabStrip.frame = NSMakeRect(0,0,x,h);
    if (!NSIsEmptyRect(reveal)) [self.tabStrip scrollRectToVisible:reveal];
}
- (void)titleMenu:(NSString *)name {
    NSMenu *menu = [NSMenu new];
    NSArray *ids = [name isEqual:@"view.layout"] ? @[@"view.explorer",@"view.panel",@"view.code",@"view.split",@"view.preview",@"preview.popout"] :
        @[@"build.compile",@"file.export_pdf",@"file.print_pdf",@"build.toggle_automatic_compilation",@"build.cancel",@"tabs.use_for_preview",@"preview.unpin",@"application.settings"];
    for (NSString *action in ids) {
        for (NSMenuItem *group in NSApp.mainMenu.itemArray) for (NSMenuItem *item in group.submenu.itemArray) {
            if (![item.representedObject isEqual:action]) continue;
            NSMenuItem *copy = item.copy;
            BOOL on = [action isEqual:@"view.explorer"] ? [self.chrome[@"sidebar"] boolValue] :
                [action isEqual:@"view.panel"] ? [self.chrome[@"panel"] length] != 0 :
                [action isEqual:[@"view." stringByAppendingString:[self.chrome[@"layout"] lowercaseString]]];
            copy.state = on;
            [menu addItem:copy];
        }
    }
    for (NSView *v in self.toolbar.subviews) if ([v.identifier isEqual:name]) {
        [menu popUpMenuPositioningItem:nil atLocation:NSMakePoint(0,-4) inView:v];
        break;
    }
}
@end
