#import "host.h"

// ICU supplies Unicode case folding, capture expansion and zero-width progress.
// A timeout or excessive result set invalidates the entire operation.
static NSString *scan(NSString *text, TTDict spec) {
    NSString *needle = spec[@"query"];
    if (!needle.length) return @"[]";
    NSString *replacement = spec[@"replacement"];
    BOOL regex = [spec[@"regex"] boolValue];
    NSRegularExpressionOptions options = [spec[@"sensitive"] boolValue] ? 0 : NSRegularExpressionCaseInsensitive;
    if (!regex) options |= NSRegularExpressionIgnoreMetacharacters;
    NSError *error;
    NSRegularExpression *pattern = [NSRegularExpression regularExpressionWithPattern:needle options:options error:&error];
    if (!pattern) return [@"!" stringByAppendingString:error.localizedDescription ?: @"Invalid regular expression"];
    NSMutableArray *matches = [NSMutableArray array];
    __block NSString *failure = nil;
    __block NSUInteger size = 0;
    NSTimeInterval end = NSProcessInfo.processInfo.systemUptime + 0.22;
    [pattern enumerateMatchesInString:text options:NSMatchingReportProgress range:NSMakeRange(0, text.length)
        usingBlock:^(NSTextCheckingResult *hit, NSMatchingFlags flags, BOOL *stop) {
            if (flags & NSMatchingInternalError || NSProcessInfo.processInfo.systemUptime > end) {
                failure = @"Search took too long. Narrow the pattern.";
                *stop = YES;
                return;
            }
            if (!hit) return;
            if (matches.count >= 50000) {
                failure = @"More than 50,000 matches. Narrow the pattern.";
                *stop = YES;
                return;
            }
            NSString *insert = replacement;
            if (regex && replacement.length)
                insert = [pattern replacementStringForResult:hit inString:text offset:0 template:replacement];
            size += insert.length;
            if (size > 8*1024*1024) {
                failure = @"Replacement is too large.";
                *stop = YES;
                return;
            }
            [matches addObject:@{@"start":@(hit.range.location), @"end":@(NSMaxRange(hit.range)), @"text":insert ?: @""}];
        }];
    return failure ? [@"!" stringByAppendingString:failure] : TTJSON(matches);
}

@implementation TTWindow (Search)
- (NSButton *)searchButton:(NSString *)title action:(NSString *)action symbol:(NSString *)symbol {
    NSButton *button = TTButton(title, symbol, self, @selector(clicked:));
    button.identifier = action;
    [self.findBar addSubview:button];
    return button;
}
- (void)buildSearch {
    self.findBar = [NSView new];
    [self.workspace addSubview:self.findBar];
    self.findField = [NSSearchField new];
    self.findField.placeholderString = @"Find";
    self.findField.delegate = self;
    self.findField.sendsSearchStringImmediately = YES;
    [self.findField setAccessibilityLabel:@"Find"];
    [self.findBar addSubview:self.findField];
    self.replaceField = [NSTextField new];
    self.replaceField.placeholderString = @"Replace";
    self.replaceField.delegate = self;
    [self.replaceField setAccessibilityLabel:@"Replacement"];
    [self.findBar addSubview:self.replaceField];
    self.findField.nextKeyView = self.replaceField;
    self.replaceField.nextKeyView = self.findField;
    self.counter = TTLabel(@"", 11, NSFontWeightMedium);
    self.counter.textColor = NSColor.secondaryLabelColor;
    self.counter.alignment = NSTextAlignmentCenter;
    [self.findBar addSubview:self.counter];
    self.matchCase = [self searchButton:@"Aa" action:@"edit.find_case" symbol:nil];
    self.matchCase.toolTip = @"Match case";
    self.regex = [self searchButton:@".*" action:@"edit.find_regex" symbol:nil];
    self.regex.toolTip = @"Regular expression";
    for (NSButton *button in @[self.matchCase,self.regex]) [button setButtonType:NSButtonTypePushOnPushOff];
    [self searchButton:@"Previous" action:@"edit.find_previous" symbol:@"chevron.up"];
    [self searchButton:@"Next" action:@"edit.find_next" symbol:@"chevron.down"];
    [self searchButton:@"Close" action:@"find.close" symbol:@"xmark"];
    [self searchButton:@"Replace" action:@"edit.replace_one" symbol:nil];
    [self searchButton:@"Replace All" action:@"edit.replace_all" symbol:nil];
}
- (void)layoutSearch {
    CGFloat w = NSWidth(self.findBar.bounds), h = NSHeight(self.findBar.bounds);
    CGFloat cell = MIN(38, floor(w / 10)), room = MIN(105, floor(w / 5));
    CGFloat field = MAX(45, w - 5*cell - room - 22);
    self.findField.frame = NSMakeRect(9, h-29, field, 24);
    self.counter.frame = NSMakeRect(10 + field, h-25, room, 18);
    self.replaceField.frame = NSMakeRect(10, 5, field, 24);
    NSInteger index = 0;
    for (NSView *button in self.findBar.subviews) {
        if (![button isKindOfClass:NSButton.class]) continue;
        if (index < 5) button.frame = NSMakeRect(10+field+room+cell*index, h-30, cell-2, 25);
        else {
            button.hidden = self.replaceField.hidden;
            button.frame = NSMakeRect(14+field+80*(index-5), 4, index == 5 ? 76 : 104, 26);
        }
        index++;
    }
}
- (void)controlTextDidChange:(NSNotification *)notification {
    if (notification.object == self.findField) [self perform:@"find.query" value:self.findField.stringValue];
    if (notification.object == self.replaceField) [self perform:@"find.replacement" value:self.replaceField.stringValue];
}
- (BOOL)control:(NSControl *)control textView:(NSTextView *)view doCommandBySelector:(SEL)selector {
    if (control != self.findField && control != self.replaceField) return NO;
    if (selector == @selector(cancelOperation:)) { [self perform:@"find.close" value:nil]; return YES; }
    if (selector == @selector(insertTab:) || selector == @selector(insertBacktab:)) {
        if (self.replaceField.hidden) [self perform:@"edit.find_replace" value:nil];
        else [self.window makeFirstResponder:control == self.replaceField ? self.findField : self.replaceField];
        return YES;
    }
    if (selector == @selector(insertNewline:) || selector == @selector(insertLineBreak:)) {
        BOOL back = NSApp.currentEvent.modifierFlags & NSEventModifierFlagShift;
        [self perform:control == self.replaceField ? @"edit.replace_one" : back ? @"edit.find_previous" : @"edit.find_next" value:nil];
        return YES;
    }
    return NO;
}
- (NSString *)search:(NSString *)op data:(id)data body:(NSString *)body {
    if ([op isEqual:@"findScan"]) return scan(body, data);
    if ([op isEqual:@"findMarks"]) {
        NSLayoutManager *layout = self.editor.layoutManager;
        NSUInteger limit = self.editor.string.length;
        [layout removeTemporaryAttribute:NSBackgroundColorAttributeName forCharacterRange:NSMakeRange(0, limit)];
        NSColor *fill = [NSColor.systemYellowColor colorWithAlphaComponent:0.32];
        for (TTDict row in data) {
            NSRange range = TTRange(row, limit);
            if (range.length) [layout addTemporaryAttribute:NSBackgroundColorAttributeName value:fill forCharacterRange:range];
        }
    } else if ([op isEqual:@"findState"]) {
        if (!self.findBar) [self buildSearch];
        self.findBar.hidden = ![data[@"visible"] boolValue];
        self.replaceField.hidden = ![data[@"replace"] boolValue];
        if (![self.findField.stringValue isEqual:data[@"query"]]) self.findField.stringValue = data[@"query"];
        if (![self.replaceField.stringValue isEqual:data[@"replacement"]]) self.replaceField.stringValue = data[@"replacement"];
        self.counter.stringValue = data[@"summary"];
        self.counter.toolTip = data[@"summary"];
        self.matchCase.state = [data[@"sensitive"] boolValue];
        self.regex.state = [data[@"regex"] boolValue];
        [self arrange];
        if ([data[@"focus"] boolValue]) {
            [self.window makeFirstResponder:self.findField];
            [self.findField selectText:nil];
        }
    }
    return @"";
}
@end
