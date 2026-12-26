#import "host.h"

@interface TTFieldsPanel : NSPanel
@property NSMutableDictionary<NSString *, NSView *> *controls;
@property NSMutableDictionary<NSString *,NSString *> *result;
@end
@implementation TTFieldsPanel
- (void)performClose:(id)sender { TTEndPanel(NO); }
- (void)cancelOperation:(id)sender { TTEndPanel(NO); }
- (void)submit:(NSButton *)sender {
    [self makeFirstResponder:nil];
    self.result = [NSMutableDictionary dictionary];
    for (NSString *key in self.controls) {
        id control = self.controls[key];
        if ([control isKindOfClass:NSPopUpButton.class]) self.result[key] = [control titleOfSelectedItem] ?: @"";
        else if ([control isKindOfClass:NSButton.class]) self.result[key] = [(NSButton *)control state] ? @"On" : @"Off";
        else if ([control isKindOfClass:NSTextView.class]) self.result[key] = [control string] ?: @"";
        else self.result[key] = [control stringValue] ?: @"";
    }
    self.result[@"_action"] = sender.title;
    TTEndPanel(YES);
}
@end
@interface TTFieldsList : NSView
@end
@implementation TTFieldsList
- (BOOL)isFlipped { return YES; }
@end

@implementation TTWindow (Form)
- (NSString *)form:(TTDict)config {
    NSWindow *parent = NSApp.keyWindow ?: self.window;
    NSRect screen = parent.screen.visibleFrame;
    CGFloat width = MAX(420,MIN([config[@"width"] doubleValue],NSWidth(screen)-40));
    TTFieldsList *body = [TTFieldsList new];
    NSScrollView *wrapper = TTScroll(body);
    wrapper.scrollerStyle = NSScrollerStyleOverlay;
    NSMutableDictionary *controls = [NSMutableDictionary dictionary];
    NSView *first;
    CGFloat y = 6;
    for (TTDict field in config[@"inputs"]) {
        NSString *name = field[@"key"], *kind = field[@"kind"], *value = field[@"value"], *title = field[@"label"];
        id control;
        NSView *container;
        CGFloat row = 24, x = 164;
        if ([kind isEqual:@"choice"]) {
            NSPopUpButton *menu = [[NSPopUpButton alloc] initWithFrame:NSZeroRect pullsDown:NO];
            [menu addItemsWithTitles:field[@"choices"]];
            [menu selectItemWithTitle:value];
            control = menu;
        } else if ([kind isEqual:@"check"]) {
            NSButton *b = [NSButton checkboxWithTitle:title target:nil action:NULL];
            b.state = [value isEqual:@"On"];
            control = b;
            x = 14;
        } else if ([kind isEqual:@"area"] || [kind isEqual:@"read"]) {
            NSTextView *text = [[NSTextView alloc] initWithFrame:NSMakeRect(0,0,width-32,164)];
            text.font = TTMono(13);
            text.textContainerInset = NSMakeSize(5,4);
            text.richText = NO;
            text.string = value;
            text.editable = [kind isEqual:@"area"];
            text.allowsUndo = YES;
            text.automaticQuoteSubstitutionEnabled = NO;
            text.automaticDashSubstitutionEnabled = NO;
            text.automaticTextReplacementEnabled = NO;
            text.autoresizingMask = NSViewWidthSizable;
            text.textContainer.widthTracksTextView = YES;
            text.backgroundColor = self.colors[@"surface"] ?: NSColor.textBackgroundColor;
            text.textColor = self.colors[@"foreground"] ?: NSColor.textColor;
            container = TTScroll(text);
            ((NSScrollView *)container).borderType = NSLineBorder;
            control = text;
            row = 164;
            x = 14;
        } else {
            NSTextField *entry = [NSTextField textFieldWithString:value];
            entry.font = [NSFont systemFontOfSize:13];
            entry.focusRingType = NSFocusRingTypeNone;
            control = entry;
        }
        if (![kind isEqual:@"check"] && title.length) {
            NSTextField *label = TTLabel(title,12.5,NSFontWeightRegular);
            label.frame = NSMakeRect(14,y+3,x == 14 ? width-30 : x-19,20);
            label.textColor = self.colors[@"foreground"];
            label.toolTip = title;
            [body addSubview:label];
            if (x == 14) y += 24;
        }
        if (!container) container = control;
        container.frame = NSMakeRect(x,y,MAX(100,width-x-18),row);
        [(NSView *)control setIdentifier:name];
        controls[name] = control;
        [control setAccessibilityLabel:title];
        [body addSubview:container];
        if (!first && ![kind isEqual:@"read"]) first = control;
        y += row + 5;
    }
    body.frame = NSMakeRect(0,0,width,y);
    CGFloat hint = [config[@"hint"] length] ? 36 : 0;
    CGFloat height = MAX(130,MIN(MAX(250,NSHeight(screen)-80),y+hint+57));
    TTFieldsPanel *panel = [[TTFieldsPanel alloc] initWithContentRect:NSMakeRect(0,0,width,height)
        styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable backing:NSBackingStoreBuffered defer:NO];
    panel.controls = controls;
    panel.title = config[@"title"];
    panel.releasedWhenClosed = NO;
    panel.appearance = self.window.appearance;
    if (hint) {
        NSTextField *summary = [NSTextField wrappingLabelWithString:config[@"hint"]];
        summary.font = [NSFont systemFontOfSize:12];
        summary.textColor = self.colors[@"muted"];
        summary.frame = NSMakeRect(14,height-hint,width-28,hint-3);
        [panel.contentView addSubview:summary];
    }
    wrapper.frame = NSMakeRect(0,48,width,height-hint-48);
    [panel.contentView addSubview:wrapper];
    CGFloat right = width-12;
    NSArray *buttons = [config[@"buttons"] arrayByAddingObject:@"Cancel"];
    for (NSString *name in buttons) {
        BOOL cancel = [name isEqual:@"Cancel"];
        NSButton *b = TTButton(name,nil,panel,cancel ? @selector(cancelOperation:) : @selector(submit:));
        b.bezelStyle = NSBezelStyleRounded;
        [b sizeToFit];
        CGFloat w = MAX(78,NSWidth(b.frame)+4);
        b.frame = NSMakeRect(right-w,10,w,28);
        if ([name isEqual:buttons.firstObject]) { b.keyEquivalent = @"\r"; panel.defaultButtonCell = b.cell; }
        if (cancel) b.keyEquivalent = @"\e";
        if ([name isEqual:@"Remove"] || [name isEqual:@"Delete"] || [name isEqual:@"Revert"]) b.hasDestructiveAction = YES;
        right -= w+5;
        [panel.contentView addSubview:b];
    }
    panel.initialFirstResponder = first;
    [panel center];
    [self skinPanel:panel];
    TTRunPanel(panel);
    [panel orderOut:nil];
    if (parent.visible && NSApp.active) [parent makeKeyWindow];
    return panel.result ? TTJSON(panel.result) : @"";
}
@end
