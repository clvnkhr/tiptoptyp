#import "host.h"
#import <QuartzCore/QuartzCore.h>

static NSString *stroke(NSEvent *event) {
    if (event.modifierFlags & NSEventModifierFlagControl) {
        NSString *key = event.charactersIgnoringModifiers.lowercaseString;
        return key.length == 1 ? [NSString stringWithFormat:@"<c-%@>",key] : nil;
    }
    switch (event.keyCode) {
        case 53: return @"<esc>";
        case 36: case 76: return @"<cr>";
        case 51: return @"<bs>";
        case 117: return @"<delete>";
        case 48: return event.modifierFlags & NSEventModifierFlagShift ? @"<s-tab>" : @"<tab>";
        case 123: return @"<left>";
        case 124: return @"<right>";
        case 125: return @"<down>";
        case 126: return @"<up>";
        case 115: return @"<home>";
        case 119: return @"<end>";
        default: return nil;
    }
}

@implementation TTWorkspaceWindow
- (void)sendEvent:(NSEvent *)event {
    TTWindow *host = self.host;
    if (event.type == NSEventTypeLeftMouseDown || event.type == NSEventTypeRightMouseDown) self.prefixOwner = nil;
    if (event.type == NSEventTypeKeyDown && [host.prefs[@"vim_mode"] boolValue] && self.firstResponder != host.editor &&
        !(event.modifierFlags & NSEventModifierFlagCommand) && ![host.vimPane isEqual:@"source"]) {
        NSString *key = stroke(event) ?: event.characters;
        if ([key isEqual:@"<c-w>"]) {
            self.prefixOwner = self.firstResponder;
            self.prefixTime = event.timestamp;
            return;
        }
        if (self.prefixOwner && self.prefixOwner == self.firstResponder && event.timestamp - self.prefixTime < 3) {
            self.prefixOwner = nil;
            [host perform:@"vim.panel" value:key];
            return;
        }
    }
    if (event.type == NSEventTypeKeyDown) self.prefixOwner = nil;
    [super sendEvent:event];
}
@end

@implementation TTWindow (Vim)
- (BOOL)vimKey:(NSEvent *)event {
    if (![self.chrome[@"vim"] length] || self.editor.hasMarkedText || (event.modifierFlags & NSEventModifierFlagCommand)) return NO;
    NSString *key = stroke(event);
    if (key) { [self perform:@"vim.key" value:key]; return YES; }
    if (event.modifierFlags & (NSEventModifierFlagControl | NSEventModifierFlagFunction)) return NO;
    // Let the input manager handle dead keys and marked text. Committed
    // characters enter the same Blood queue from insertText:.
    if (!event.characters.length || [self.chrome[@"vim"] isEqual:@"INSERT"] || [self.chrome[@"vim"] isEqual:@"REPLACE"]) return NO;
    [self perform:@"vim.text" value:event.characters];
    return YES;
}
- (NSString *)vimScroll:(NSString *)direction {
    TTEditor *view = self.editor;
    NSRange selection = view.selectedRange;
    NSRect bounds = view.visibleRect;
    NSPoint origin = view.textContainerOrigin;
    NSLayoutManager *lm = view.layoutManager;
    NSRect line = selection.location < view.string.length ?
        [lm lineFragmentRectForGlyphAtIndex:[lm glyphIndexForCharacterAtIndex:selection.location] effectiveRange:NULL] :
        lm.extraLineFragmentRect;
    CGFloat top = NSMinY(line) + origin.y;
    if ([direction hasPrefix:@"vim.z"]) {
        CGFloat margin = NSHeight(bounds) - NSHeight(line);
        CGFloat align = [direction hasSuffix:@"t"] ? 0 : [direction hasSuffix:@"b"] ? 1 : 0.5;
        [view scrollPoint:NSMakePoint(NSMinX(bounds),MAX(0,top-margin*align))];
        return @"";
    }
    BOOL reverse = [direction isEqual:@"vim.<c-b>"] || [direction isEqual:@"vim.<c-u>"];
    BOOL half = [direction isEqual:@"vim.<c-d>"] || [direction isEqual:@"vim.<c-u>"];
    CGFloat delta = MAX(NSHeight(line),NSHeight(bounds)*(half?0.5:1)-2*NSHeight(line))*(reverse?-1:1);
    NSPoint p = NSMakePoint(origin.x+1,MAX(0,top+delta));
    NSUInteger at = [view characterIndexForInsertionAtPoint:p];
    [view scrollPoint:NSMakePoint(NSMinX(bounds),MAX(0,NSMinY(bounds)+delta))];
    return [@(MIN(at,view.string.length)) stringValue];
}
- (NSString *)vimPane {
    NSView *view = [self.window.firstResponder isKindOfClass:NSView.class] ? (NSView *)self.window.firstResponder : nil;
    if ([view isDescendantOf:self.rail]) return [self shelfName:view];
    if ([view isDescendantOf:self.bottom]) return self.chrome[@"panel"];
    if ([view isDescendantOf:self.preview]) return @"preview";
    return @"source";
}
- (void)vimFocus:(NSString *)target {
    NSView *view = self.editor;
    if ([target hasPrefix:@"rail."]) view = [self shelfHeader:[target.pathExtension integerValue]];
    if ([target isEqual:@"preview"]) view = self.viewer.focusView;
    if ([@[@"Problems",@"Activity"] containsObject:target]) view = self.events.table;
    if ([target isEqual:@"Terminal"]) view = self.terminal;
    if (view && !view.isHiddenOrHasHiddenAncestor && [self.window makeFirstResponder:view]) {
        if (getenv("TIPTOPTYP_UI_TRACE") && self.traces++ < 128)
            fprintf(stderr,"ui.vim.focus target=%s\n",self.vimPane.UTF8String);
    }
}
- (void)showMode:(NSString *)mode {
    if (!self.mode) {
        self.mode = TTLabel(@"",11,NSFontWeightSemibold);
        self.mode.wantsLayer = YES;
        self.mode.alignment = NSTextAlignmentCenter;
        self.mode.layer.cornerRadius = 3;
        [self.window.contentView addSubview:self.mode];
    }
    self.mode.hidden = !mode.length;
    self.mode.stringValue = mode;
    BOOL prompt = [mode hasPrefix:@":"] || [mode hasPrefix:@"/"] || [mode hasPrefix:@"?"];
    self.mode.textColor = self.colors[@"foreground"];
    NSColor *fill = self.colors[[mode isEqual:@"INSERT"] ? @"success" : [mode isEqual:@"REPLACE"] ? @"error" : @"accent"];
    self.mode.layer.backgroundColor = [fill colorWithAlphaComponent:0.26].CGColor;
    self.mode.font = TTMono(12);
    self.mode.alignment = prompt ? NSTextAlignmentLeft : NSTextAlignmentCenter;
    self.mode.lineBreakMode = NSLineBreakByTruncatingHead;
}
@end
