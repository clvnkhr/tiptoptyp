#import "host.h"
#import <QuartzCore/QuartzCore.h>

@class TTSettings;
@interface TTSettingsPanel : NSPanel
@end
@implementation TTSettingsPanel
- (void)cancelOperation:(id)sender { [self performClose:nil]; }
@end

@interface TTFormView : NSView
@end
@implementation TTFormView
- (BOOL)isFlipped { return YES; }
@end

@interface TTPreferenceBox : NSButton
@property (weak) TTWindow *host;
@end
@implementation TTPreferenceBox
- (void)drawRect:(NSRect)dirty {
    NSColor *ink = self.host.colors[@"foreground"] ?: NSColor.labelColor;
    NSColor *surface = self.host.colors[@"border"] ?: NSColor.separatorColor;
    [[surface colorWithAlphaComponent:self.highlighted ? 0.7 : 0.22] setFill];
    [[NSBezierPath bezierPathWithRoundedRect:NSMakeRect(1,3,14,14) xRadius:2 yRadius:2] fill];
    if (self.state) {
        [ink setStroke];
        NSBezierPath *tick = NSBezierPath.bezierPath;
        [tick moveToPoint:NSMakePoint(4,10)];
        [tick lineToPoint:NSMakePoint(8,14)];
        [tick lineToPoint:NSMakePoint(13,5)];
        tick.lineWidth = 1.1;
        [tick stroke];
    }
    [self.attributedTitle drawAtPoint:NSMakePoint(19,2)];
}
@end

@interface TTPageSample : NSView
@property (weak) TTWindow *host;
@end
@implementation TTPageSample
- (void)drawRect:(NSRect)rect {
    TTDict p = self.host.prefs;
    NSString *mode = p[@"document_theme"];
    BOOL dark = [mode isEqual:@"Dark"] || (![mode isEqual:@"Light"] && self.host.dark);
    BOOL comfyBG = !p[@"comfy_background"] || [p[@"comfy_background"] boolValue];
    BOOL comfyText = [p[@"comfy_text"] boolValue];
    NSColor *fg = (comfyText && self.host.dark == dark) ? self.host.colors[@"foreground"] : (dark ? NSColor.whiteColor : NSColor.blackColor);
    NSColor *bg = (comfyBG && self.host.dark == dark) ? self.host.colors[@"background"] : (dark ? NSColor.blackColor : NSColor.whiteColor);
    [bg setFill]; NSRectFill(self.bounds);
    [self.host.colors[@"border"] setFill]; NSFrameRect(self.bounds);
    NSDictionary *attr = @{NSForegroundColorAttributeName:fg,NSFontAttributeName:[NSFont systemFontOfSize:10 weight:NSFontWeightLight]};
    [@"Energy estimate" drawAtPoint:NSMakePoint(9,115) withAttributes:attr];
    [@"Let A generate a" drawAtPoint:NSMakePoint(9,94) withAttributes:attr];
    [@"semigroup on H." drawAtPoint:NSMakePoint(9,82) withAttributes:attr];
    [@"∂ₜu + Au = f" drawAtPoint:NSMakePoint(9,64) withAttributes:attr];
    NSRect image = NSMakeRect(9,16,NSWidth(self.bounds)-18,42);
    [TTColor(dark ? @"#202e4c" : @"#e8f2f6") setFill]; NSRectFill(image);
    [TTColor(@"#f6ac41") setFill]; [[NSBezierPath bezierPathWithOvalInRect:NSMakeRect(68,37,10,10)] fill];
    for (int i=0;i<2;i++) {
        [TTColor(i ? @"#2f6178" : @"#6a9aaa") setFill];
        NSBezierPath *ridge = NSBezierPath.bezierPath;
        [ridge moveToPoint:NSMakePoint(i ? 38 : 9,16)];
        [ridge lineToPoint:NSMakePoint(i ? 70 : 36,i ? 34 : 43)];
        [ridge lineToPoint:NSMakePoint(i ? 93 : 79,16)];
        [ridge fill];
    }
    [@"1" drawAtPoint:NSMakePoint(49,2) withAttributes:attr];
}
@end

@interface TTSettings : NSObject <NSWindowDelegate, NSSearchFieldDelegate, NSTextFieldDelegate>
@property (weak) TTWindow *host;
@property TTSettingsPanel *window;
@property TTFormView *page, *column, *root;
@property NSTextField *search;
@property NSScrollView *scroll, *navigation;
@property NSTextField *title;
@property NSButton *json, *help;
@property NSView *upperLine, *lowerLine, *midLine;
@property NSArray<TTDict> *rows;
@property NSArray<NSString *> *sections;
@property NSString *group;
@property NSMutableDictionary<NSString *,TTDict> *choices;
@property (weak) NSControl *first;
@property BOOL updating;
- (instancetype)initWithHost:(TTWindow *)host;
- (void)present:(TTDict)data;
@end

@implementation TTSettings
- (NSView *)line:(NSView *)parent {
    NSView *v = [NSView new];
    v.wantsLayer = YES;
    v.layer.backgroundColor = [self.host.colors[@"border"] CGColor];
    [parent addSubview:v];
    return v;
}
- (instancetype)initWithHost:(TTWindow *)host {
    if (!(self = [super init])) return nil;
    _host = host;
    _window = [[TTSettingsPanel alloc] initWithContentRect:NSMakeRect(0,0,730,560)
        styleMask:NSWindowStyleMaskFullSizeContentView|NSWindowStyleMaskClosable|NSWindowStyleMaskResizable|NSWindowStyleMaskTitled|NSWindowStyleMaskMiniaturizable
        backing:NSBackingStoreBuffered defer:NO];
    _window.minSize = NSMakeSize(610,370);
    _window.releasedWhenClosed = NO;
    _window.hidesOnDeactivate = NO;
    _window.title = @"Settings";
    _window.titleVisibility = NSWindowTitleHidden;
    _window.titlebarAppearsTransparent = YES;
    _window.titlebarSeparatorStyle = NSTitlebarSeparatorStyleNone;
    _window.movableByWindowBackground = YES;
    _root = [[TTFormView alloc] initWithFrame:_window.contentView.bounds];
    _window.contentView = _root;
    _root.wantsLayer = YES;
    _title = TTLabel(@"",13,NSFontWeightRegular);
    [_root addSubview:_title];
    _json = TTButton(@"Edit settings JSON",@"curlybraces",self,@selector(action:));
    _json.identifier = @"settings.json";
    _help = TTButton(@"Help",@"questionmark",self,@selector(action:));
    _help.identifier = @"settings.help";
    [_root addSubview:_json];
    [_root addSubview:_help];
    _search = [NSTextField new];
    _search.placeholderString = @"Search settings";
    _search.delegate = self;
    _search.focusRingType = NSFocusRingTypeNone;
    _search.bordered = NO;
    _search.bezeled = NO;
    _search.drawsBackground = NO;
    [_search setAccessibilityLabel:@"Search settings"];
    [_root addSubview:_search];
    _upperLine = [self line:_root];
    _lowerLine = [self line:_root];
    _midLine = [self line:_root];
    _page = [TTFormView new];
    _column = [TTFormView new];
    _scroll = TTScroll(_page);
    _navigation = TTScroll(_column);
    [_root addSubview:_scroll];
    [_root addSubview:_navigation];
    _window.initialFirstResponder = _search;
    _window.delegate = self;
    [_window center];
    return self;
}
- (BOOL)windowShouldClose:(NSWindow *)sender {
    [self.window makeFirstResponder:nil];
    [self.window orderOut:nil];
    if (self.host.window.visible && NSApp.active) [self.host.window makeKeyWindow];
    return NO;
}
- (void)windowDidResize:(NSNotification *)note {
    [self layout];
    [self refresh:NO];
}
- (void)layout {
    CGFloat w = NSWidth(self.root.bounds), h = NSHeight(self.root.bounds);
    self.title.frame = NSMakeRect(89,4,MAX(90,w-190),23);
    self.json.frame = NSMakeRect(w-63,3,34,23);
    self.help.frame = NSMakeRect(w-28,3,23,23);
    self.upperLine.frame = NSMakeRect(0,29,w,1);
    self.search.frame = NSMakeRect(6,35,w-12,24);
    self.lowerLine.frame = NSMakeRect(6,60,w-12,1);
    self.navigation.frame = NSMakeRect(5,65,125,h-70);
    self.midLine.frame = NSMakeRect(133,65,1,h-70);
    self.scroll.frame = NSMakeRect(140,65,w-146,h-70);
}
- (void)present:(TTDict)data {
    self.rows = data[@"rows"];
    self.sections = data[@"sections"];
    BOOL bring = [data[@"group"] length] > 0;
    if (bring) { self.group = data[@"group"]; self.search.stringValue = @""; }
    if (!self.group) self.group = self.sections.firstObject;
    self.window.appearance = self.host.window.appearance;
    self.search.textColor = self.host.colors[@"foreground"];
    NSMutableAttributedString *heading = [[NSMutableAttributedString alloc] initWithString:@"ttt   Settings"
        attributes:@{NSForegroundColorAttributeName:self.host.colors[@"foreground"], NSFontAttributeName:[NSFont systemFontOfSize:13]}];
    [heading addAttribute:NSForegroundColorAttributeName value:self.host.colors[@"accent"] range:NSMakeRange(2,1)];
    [heading addAttribute:NSFontAttributeName value:TTMono(14) range:NSMakeRange(0,3)];
    self.title.attributedStringValue = heading;
    for (NSView *v in @[self.upperLine,self.lowerLine,self.midLine]) v.layer.backgroundColor = [self.host.colors[@"border"] CGColor];
    [self layout];
    [self refresh:bring];
    if (bring) {
        [self.window makeKeyAndOrderFront:nil];
        [self.window makeFirstResponder:self.search];
        [self.search selectText:nil];
    }
    [self.host skinPanel:self.window];
}
- (void)selectSection:(NSButton *)sender {
    self.group = sender.identifier;
    self.search.stringValue = @"";
    [self refresh:YES];
}
- (void)action:(NSControl *)sender {
    NSString *name = sender.identifier;
    if ([name isEqual:@"settings.help"]) {
        NSAlert *help = [NSAlert new];
        help.messageText = @"Settings";
        help.informativeText = @"Search by name or JSON key. Press Return to edit the first match. Changes apply to open windows. Use the braces button for JSON.";
        [help beginSheetModalForWindow:self.window completionHandler:nil];
        return;
    }
    if ([name hasPrefix:@"settings."] || [name hasPrefix:@"shortcut."] || [name hasPrefix:@"library."])
        [self.host perform:name value:nil];
    else [self.host perform:[@"settings." stringByAppendingString:name] value:nil];
}
- (void)change:(NSControl *)sender {
    if (self.updating) return;
    TTDict row = self.choices[sender.identifier];
    if (!row) return;
    NSString *value;
    if ([row[@"kind"] isEqual:@"check"]) value = [(NSButton *)sender state] == NSControlStateValueOn ? @"On" : @"Off";
    else if ([row[@"kind"] isEqual:@"number"]) value = sender.stringValue;
    else {
        NSInteger i = [sender isKindOfClass:NSPopUpButton.class] ? [(NSPopUpButton *)sender indexOfSelectedItem] : [(NSSegmentedControl *)sender selectedSegment];
        if (i >= 0 && i < [row[@"choices"] count]) value = row[@"choices"][i];
    }
    if (value && ![value isEqual:row[@"value"]])
        TTEnqueue(self.host,@"settings.patch",sender.identifier,value,NSMakeRange(0,0),0);
}
- (NSTextField *)label:(NSString *)text frame:(NSRect)frame size:(CGFloat)size {
    NSTextField *label = TTLabel(text,size,NSFontWeightRegular);
    label.textColor = self.host.colors[@"foreground"];
    label.frame = frame;
    label.toolTip = text;
    [self.page addSubview:label];
    return label;
}
- (void)row:(TTDict)row y:(CGFloat)y width:(CGFloat)width {
    NSString *name = row[@"name"], *kind = row[@"kind"], *value = row[@"value"], *title = row[@"label"];
    NSControl *control;
    CGFloat x = MIN(234,MAX(135,ceil([title sizeWithAttributes:@{NSFontAttributeName:[NSFont systemFontOfSize:12.5]}].width)+16));
    BOOL toggle = [kind isEqual:@"check"];
    BOOL command = [name hasPrefix:@"shortcut."] || [name hasPrefix:@"library."];
    if (command) x = MAX(178,width-195);
    if (toggle) {
        TTPreferenceBox *b = [TTPreferenceBox new];
        b.host = self.host;
        [b setButtonType:NSButtonTypeSwitch];
        b.bordered = NO;
        b.action = @selector(change:);
        b.target = self;
        b.attributedTitle = [[NSAttributedString alloc] initWithString:title attributes:@{
            NSForegroundColorAttributeName:self.host.colors[@"foreground"], NSFontAttributeName:[NSFont systemFontOfSize:12.5]}];
        b.state = [value isEqual:@"On"];
        b.frame = NSMakeRect(2,y,width-8,20);
        control = b;
    } else {
        [self label:title frame:NSMakeRect(3,y+1,x-9,19) size:12.5];
        CGFloat available = MAX(60,width-x-8);
        if ([kind isEqual:@"number"]) {
            NSInteger lo = [row[@"low"] integerValue], hi = [row[@"high"] integerValue];
            CGFloat sw = MIN(130,MAX(56,available-77));
            NSSlider *slider = [NSSlider sliderWithValue:value.doubleValue minValue:lo maxValue:hi target:self action:@selector(slide:)];
            slider.continuous = NO;
            slider.controlSize = NSControlSizeSmall;
            slider.identifier = name;
            slider.frame = NSMakeRect(x,y+1,sw,18);
            [slider setAccessibilityLabel:title];
            [self.page addSubview:slider];
            NSTextField *number = [NSTextField textFieldWithString:value];
            number.controlSize = NSControlSizeSmall;
            number.alignment = NSTextAlignmentCenter;
            number.frame = NSMakeRect(x+sw+7,y,MIN(70,available-sw-7),20);
            number.delegate = self;
            control = number;
        } else if ([kind isEqual:@"segment"]) {
            NSSegmentedControl *buttons = [NSSegmentedControl segmentedControlWithLabels:row[@"labels"]
                trackingMode:NSSegmentSwitchTrackingSelectOne target:self action:@selector(change:)];
            buttons.selectedSegment = [row[@"choices"] indexOfObject:value];
            buttons.controlSize = NSControlSizeSmall;
            buttons.frame = NSMakeRect(x,y,MIN(available,296),21);
            control = buttons;
        } else if ([kind isEqual:@"choice"]) {
            NSPopUpButton *menu = [[NSPopUpButton alloc] initWithFrame:NSMakeRect(x,y,MIN(available,222),21) pullsDown:NO];
            [menu addItemsWithTitles:row[@"labels"]];
            [menu selectItemAtIndex:[row[@"choices"] indexOfObject:value]];
            menu.target = self;
            menu.action = @selector(change:);
            menu.controlSize = NSControlSizeSmall;
            control = menu;
        } else {
            NSButton *b = TTButton(value.length ? value : @"Edit…",nil,self,@selector(action:));
            b.controlSize = NSControlSizeSmall;
            b.frame = NSMakeRect(x,y,MIN(available,command ? 186 : 170),21);
            control = b;
        }
    }
    control.identifier = name;
    control.toolTip = [NSString stringWithFormat:@"%@\n%@",title,name];
    [control setAccessibilityLabel:title];
    [self.page addSubview:control];
    if (!self.first) self.first = control;
    self.choices[name] = row;
}
- (void)slide:(NSSlider *)slider {
    TTEnqueue(self.host,@"settings.patch",slider.identifier,@(lround(slider.doubleValue)).stringValue,NSMakeRange(0,0),0);
}
- (void)refresh:(BOOL)reset {
    if (!self.rows || self.updating) return;
    self.updating = YES;
    NSPoint scrollPoint = reset ? NSZeroPoint : self.scroll.contentView.bounds.origin;
    self.choices = [NSMutableDictionary dictionary];
    self.first = nil;
    for (NSView *v in self.column.subviews.copy) [v removeFromSuperview];
    for (NSView *v in self.page.subviews.copy) [v removeFromSuperview];
    CGFloat cw = self.navigation.contentSize.width;
    self.column.frame = NSMakeRect(0,0,cw,self.sections.count*22);
    CGFloat top = 0;
    NSString *query = [self.search.stringValue stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet];
    for (NSString *name in self.sections) {
        NSButton *b = TTButton(name,nil,self,@selector(selectSection:));
        b.bordered = NO;
        b.identifier = name;
        b.alignment = NSTextAlignmentLeft;
        b.frame = NSMakeRect(1,top,MAX(32,cw-5),21);
        b.attributedTitle = [[NSAttributedString alloc] initWithString:[@"  " stringByAppendingString:name] attributes:@{
            NSForegroundColorAttributeName:self.host.colors[@"foreground"],NSFontAttributeName:[NSFont systemFontOfSize:12.5]}];
        [self.column addSubview:b];
        if (!query.length && [name isEqual:self.group]) {
            b.wantsLayer = YES;
            b.layer.backgroundColor = [self.host.colors[@"border"] colorWithAlphaComponent:0.42].CGColor;
            b.layer.cornerRadius = 3;
        }
        top += 22;
    }
    CGFloat width = MAX(320,self.scroll.contentSize.width);
    CGFloat y = 2;
    for (NSString *group in self.sections) {
        if (!query.length && ![group isEqual:self.group]) continue;
        BOOL heading = YES;
        for (TTDict row in self.rows) {
            if (![row[@"group"] isEqual:group]) continue;
            NSString *key = row[@"name"];
            if (!query.length && [key isEqual:@"window_background.opacity_end_percent"] &&
                [self.choices[@"window_background.transparency_fade"][@"value"] isEqual:@"none"]) continue;
            if (!query.length && [key isEqual:@"window_background.blur_end_radius"] &&
                [self.choices[@"window_background.blur_fade"][@"value"] isEqual:@"none"]) continue;
            if (query.length) {
                NSString *search = [@[group,key,row[@"label"]] componentsJoinedByString:@" "];
                BOOL matches = YES;
                for (NSString *term in [query componentsSeparatedByString:@" "])
                    if (term.length && ![search localizedCaseInsensitiveContainsString:term]) { matches = NO; break; }
                if (!matches) continue;
            }
            if (heading) {
                [self label:group frame:NSMakeRect(3,y,width-8,24) size:17];
                heading = NO;
                y += 24;
            }
            if (!query.length && [key isEqual:@"document_theme"]) {
                [self line:self.page].frame = NSMakeRect(3,y+3,width-8,1);
                y += 10;
            }
            [self row:row y:y width:width];
            y += 23;
            if (!query.length && [key isEqual:@"dark_images"]) {
                TTPageSample *sample = [[TTPageSample alloc] initWithFrame:NSMakeRect(MIN(310,width-116),y-64,102,136)];
                sample.host = self.host;
                [self.page addSubview:sample];
                y += 81;
                [self line:self.page].frame = NSMakeRect(3,y-4,width-8,1);
            }
        }
    }
    if (!self.first) [self label:@"No settings match your search" frame:NSMakeRect(5,y,width-10,22) size:13];
    self.page.frame = NSMakeRect(0,0,width,MAX(y+25,self.scroll.contentSize.height));
    scrollPoint.y = MAX(0,MIN(scrollPoint.y,NSHeight(self.page.frame)-self.scroll.contentSize.height));
    [self.page scrollPoint:scrollPoint];
    self.updating = NO;
}
- (void)controlTextDidChange:(NSNotification *)note {
    if (note.object == self.search) [self refresh:YES];
}
- (void)controlTextDidEndEditing:(NSNotification *)note {
    if (note.object != self.search && !self.updating && self.window.visible) [self change:note.object];
}
- (BOOL)control:(NSControl *)control textView:(NSTextView *)text doCommandBySelector:(SEL)selector {
    if (selector == @selector(cancelOperation:)) { [self.window performClose:nil]; return YES; }
    if (selector == @selector(insertNewline:)) {
        if (control == self.search && self.first) {
            if ([self.first isKindOfClass:NSTextField.class]) {
                [self.window makeFirstResponder:self.first];
                [(NSTextField *)self.first selectText:nil];
            } else if ([self.first isKindOfClass:NSButton.class]) [self.first performClick:nil];
            else [self.window makeFirstResponder:self.first];
        } else [self.window makeFirstResponder:self.search];
        return YES;
    }
    return NO;
}
@end

@implementation TTWindow (Settings)
- (NSString *)settingsCommand:(NSString *)op data:(TTDict)data {
    if ([op isEqual:@"settingsVisible"]) return self.settings.window.visible ? @"yes" : @"";
    if ([op isEqual:@"settingsForm"]) {
        if (!self.settings) self.settings = [[TTSettings alloc] initWithHost:self];
        [self.settings present:data];
    }
    return @"";
}
- (void)closeSettings {
    self.settings.window.delegate = nil;
    [self.settings.window close];
    self.settings = nil;
}
- (NSWindow *)settingsWindow { return self.settings.window; }
@end
