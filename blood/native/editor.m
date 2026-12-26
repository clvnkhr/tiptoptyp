#import "host.h"

@interface TTGutter : NSRulerView
@property (weak) TTWindow *host;
@end

@implementation TTGutter
- (BOOL)isFlipped { return YES; }
- (void)drawHashMarksAndLabelsInRect:(NSRect)rect {
    TTEditor *editor = self.host.editor;
    NSLayoutManager *layout = editor.layoutManager;
    NSString *source = editor.string;
    if (!layout || !source) return;
    NSRect visible = editor.visibleRect;
    visible.origin.y -= editor.textContainerInset.height;
    NSRange glyphs = [layout glyphRangeForBoundingRect:visible inTextContainer:editor.textContainer];
    NSUInteger start = [layout characterIndexForGlyphAtIndex:glyphs.location];
    NSUInteger row = 1;
    for (NSUInteger i = 0; i < MIN(start, source.length); i++) if ([source characterAtIndex:i] == '\n') row++;
    NSDictionary *style = @{ NSFontAttributeName:TTMono(MAX(10, editor.font.pointSize - 2)),
                             NSForegroundColorAttributeName:NSColor.secondaryLabelColor };
    NSUInteger stop = NSMaxRange(glyphs);
    for (NSUInteger i = glyphs.location; i < stop;) {
        NSRange fragment;
        NSRect line = [layout lineFragmentRectForGlyphAtIndex:i effectiveRange:&fragment];
        NSUInteger at = [layout characterIndexForGlyphAtIndex:fragment.location];
        if (at == 0 || (at <= source.length && [source characterAtIndex:at - 1] == '\n')) {
            NSString *num = @(row++).stringValue;
            [num drawAtPoint:NSMakePoint(self.ruleThickness - 10 - [num sizeWithAttributes:style].width, NSMinY(line) - visible.origin.y + 1)
             withAttributes:style];
        }
        if (NSMaxRange(fragment) <= i) break;
        i = NSMaxRange(fragment);
    }
}
- (void)mouseDown:(NSEvent *)event {
    TTEditor *editor = self.host.editor;
    NSPoint p = [editor convertPoint:event.locationInWindow fromView:nil];
    NSUInteger pos = [editor characterIndexForInsertionAtPoint:NSMakePoint(editor.textContainerInset.width + 4, p.y)];
    if (pos <= editor.string.length) {
        [editor setSelectedRange:NSMakeRange(pos, 0)];
        [self.host perform:@"editor.toggle_fold" value:nil];
    }
}
@end

@implementation TTEditor
- (void)keyDown:(NSEvent *)event {
    NSEventModifierFlags mods = event.modifierFlags & (NSEventModifierFlagCommand | NSEventModifierFlagOption |
                                                       NSEventModifierFlagShift | NSEventModifierFlagControl);
    // AppKit does not offer all non-Command chords to the main menu.
    if (mods & (NSEventModifierFlagControl | NSEventModifierFlagOption) || event.modifierFlags & NSEventModifierFlagFunction) {
        NSString *key = event.charactersIgnoringModifiers.lowercaseString;
        for (NSMenuItem *group in NSApp.mainMenu.itemArray) {
            for (NSMenuItem *item in group.submenu.itemArray) {
                if (key.length && item.representedObject && item.keyEquivalentModifierMask == mods &&
                    [item.keyEquivalent.lowercaseString isEqual:key]) {
                    [NSApp sendAction:item.action to:item.target from:item];
                    return;
                }
            }
        }
    }
    [super keyDown:event];
}
- (void)insertText:(id)value replacementRange:(NSRange)range {
    NSString *text = [value isKindOfClass:NSAttributedString.class] ? [value string] : value;
    if (!self.hasMarkedText && range.location == NSNotFound && text.length == 1 &&
        ([@"()[]{}<>\"'$*" containsString:text] || [self.host.prefs[@"ascii_punctuation"] boolValue])) {
        [self.host perform:@"typed" value:text];
    } else [super insertText:value replacementRange:range];
}
- (void)insertTab:(id)sender { [self.host perform:@"indent" value:nil]; }
- (void)insertBacktab:(id)sender { [self.host perform:@"outdent" value:nil]; }
- (void)insertNewline:(id)sender { [self.host perform:@"newline" value:nil]; }
- (void)deleteBackward:(id)sender {
    NSRange r = self.selectedRange;
    if (!r.length && r.location > 0 && r.location < self.string.length &&
        [@"()[]{}<>\"'$*" containsString:[self.string substringWithRange:NSMakeRange(r.location - 1, 1)]]) {
        [self.host perform:@"backspace" value:nil];
    } else [super deleteBackward:sender];
}
- (void)cancelOperation:(id)sender { [self.host perform:@"escape" value:nil]; }
- (void)mouseDown:(NSEvent *)event {
    [super mouseDown:event];
    if (event.clickCount > 1 || (event.modifierFlags & NSEventModifierFlagCommand))
        [self.host perform:@"source.click" value:event.clickCount > 1 ? @"DoubleClick" : @"ModifierClick"];
    else [self.host perform:@"source.click" value:@"Click"];
}
- (void)paste:(id)sender { [self pasteAsPlainText:sender]; }
- (BOOL)performDragOperation:(id<NSDraggingInfo>)sender {
    NSArray *urls = [sender.draggingPasteboard readObjectsForClasses:@[NSURL.class]
                                  options:@{NSPasteboardURLReadingFileURLsOnlyKey:@YES}];
    if (!urls.count) return [super performDragOperation:sender];
    for (NSURL *url in urls) [self.host perform:@"drop" value:url.path];
    return YES;
}
- (NSMenu *)menuForEvent:(NSEvent *)event {
    NSMenu *menu = [NSMenu new];
    NSArray *ids = @[@"edit.cut",@"edit.copy",@"edit.paste",@"edit.toggle_comment",@"editor.complete",
        @"editor.definition",@"editor.references",@"edit.sync_preview",@"edit.new_table",@"edit.edit_table",
        @"editor.convert_math",@"edit.tex_quick_fix",@"editor.liquid",@"editor.handwriting"];
    for (NSString *action in ids) {
        for (NSMenuItem *group in NSApp.mainMenu.itemArray) {
            for (NSMenuItem *command in group.submenu.itemArray) {
                if ([command.representedObject isEqual:action]) [menu addItem:command.copy];
            }
        }
    }
    return menu;
}
@end

static void setup(NSTextView *text, BOOL editable) {
    text.richText = NO;
    text.importsGraphics = NO;
    text.editable = editable;
    text.selectable = YES;
    text.allowsUndo = NO;
    text.automaticQuoteSubstitutionEnabled = NO;
    text.automaticDashSubstitutionEnabled = NO;
    text.automaticTextReplacementEnabled = NO;
    text.automaticSpellingCorrectionEnabled = NO;
    text.automaticLinkDetectionEnabled = NO;
    text.continuousSpellCheckingEnabled = NO;
    text.smartInsertDeleteEnabled = NO;
    text.usesFindBar = NO;
    text.textContainerInset = NSMakeSize(9, 13);
    text.minSize = NSZeroSize;
    text.maxSize = NSMakeSize(CGFLOAT_MAX, CGFLOAT_MAX);
    text.verticallyResizable = YES;
    text.autoresizingMask = NSViewWidthSizable;
    text.textContainer.widthTracksTextView = YES;
}

@implementation TTWindow (Editor)
- (void)buildEditor {
    self.editor = [[TTEditor alloc] initWithFrame:NSMakeRect(0, 0, 500, 600)];
    setup(self.editor, YES);
    self.editor.host = self;
    self.editor.delegate = self;
    [self.editor registerForDraggedTypes:@[NSPasteboardTypeFileURL, NSPasteboardTypeString]];
    self.source = TTScroll(self.editor);
    self.source.frame = self.editor.frame;
    TTGutter *gutter = [[TTGutter alloc] initWithScrollView:self.source orientation:NSVerticalRuler];
    gutter.host = self;
    gutter.clientView = self.editor;
    gutter.ruleThickness = 46;
    self.source.verticalRulerView = gutter;
    self.source.hasVerticalRuler = YES;
    self.source.hasHorizontalRuler = NO;
    [self.documents addSubview:self.source];
    self.comparison = [[NSTextView alloc] initWithFrame:NSMakeRect(0, 0, 500, 600)];
    setup(self.comparison, NO);
    self.oldSource = TTScroll(self.comparison);
    [self.documents addSubview:self.oldSource];
    [self configureEditor];
}
- (void)configureEditor {
    NSString *mode = self.prefs[@"interface_theme"];
    self.window.appearance = [mode isEqual:@"Dark"] ? [NSAppearance appearanceNamed:NSAppearanceNameDarkAqua] :
        [mode isEqual:@"Light"] ? [NSAppearance appearanceNamed:NSAppearanceNameAqua] : nil;
    CGFloat scale = [self.prefs[@"ui_scale_percent"] doubleValue] ?: 100;
    CGFloat size = 14.0 * MAX(50, MIN(300, scale)) / 100.0;
    NSString *face = self.prefs[@"code_font_family"];
    NSFont *font = [face isKindOfClass:NSString.class] ? [NSFont fontWithName:face size:size] : nil;
    BOOL wrap = !self.prefs[@"line_wrap"] || [self.prefs[@"line_wrap"] boolValue];
    self.source.rulersVisible = !self.prefs[@"line_numbers"] || [self.prefs[@"line_numbers"] boolValue];
    for (NSTextView *view in @[self.editor, self.comparison]) {
        view.font = font ?: TTMono(size);
        view.backgroundColor = NSColor.textBackgroundColor;
        view.textColor = NSColor.textColor;
        view.enclosingScrollView.hasHorizontalScroller = !wrap;
        view.horizontallyResizable = !wrap;
        view.autoresizingMask = wrap ? NSViewWidthSizable : NSViewNotSizable;
        view.textContainer.widthTracksTextView = wrap;
        view.textContainer.containerSize = NSMakeSize(wrap ? MAX(1, view.enclosingScrollView.contentSize.width - 18) : CGFLOAT_MAX, CGFLOAT_MAX);
        if (wrap) [view setFrameSize:NSMakeSize(view.enclosingScrollView.contentSize.width, view.frame.size.height)];
        NSMutableParagraphStyle *para = [NSMutableParagraphStyle new];
        para.lineSpacing = 2.5;
        para.tabStops = @[];
        para.defaultTabInterval = [@"    " sizeWithAttributes:@{NSFontAttributeName:view.font}].width;
        view.defaultParagraphStyle = para;
        view.typingAttributes = @{NSFontAttributeName:view.font, NSForegroundColorAttributeName:NSColor.textColor,
                                  NSParagraphStyleAttributeName:para};
    }
}
- (void)refreshEditor {
    [self.source.verticalRulerView setNeedsDisplay:YES];
}
- (void)textDidChange:(NSNotification *)notification {
    if (self.changing || !self.owner || notification.object != self.editor || self.editor.hasMarkedText) return;
    TTEnqueue(self, @"changed", nil, self.editor.string, self.editor.selectedRange, 0);
    [self refreshEditor];
}
- (void)textViewDidChangeSelection:(NSNotification *)notification {
    if (self.changing || !self.owner || notification.object != self.editor || self.editor.hasMarkedText) return;
    TTEnqueue(self, @"selection", nil, nil, self.editor.selectedRange, 0);
}
- (NSString *)edit:(NSString *)op data:(id)data body:(NSString *)body {
    if ([op isEqual:@"source"]) {
        self.changing = YES;
        BOOL switched = self.owner != [data[@"owner"] unsignedIntegerValue];
        if (switched) self.comparing = NO;
        self.owner = [data[@"owner"] unsignedIntegerValue];
        self.language = data[@"lang"];
        [self arrange];
        if (![self.editor.string isEqual:body]) self.editor.string = body;
        self.editor.selectedRange = TTRange(data[@"selection"], self.editor.string.length);
        if (switched) [self.source.contentView scrollToPoint:NSMakePoint(0, [data[@"scroll"] doubleValue])];
        if ([data[@"reveal"] boolValue]) [self.editor scrollRangeToVisible:self.editor.selectedRange];
        if (switched && !self.documents.hidden) [self.window makeFirstResponder:self.editor];
        [self refreshEditor];
        self.changing = NO;
    } else if ([op isEqual:@"empty"]) {
        self.owner = 0;
        self.editor.string = @"";
        self.comparing = NO;
        [self arrange];
    } else if ([op isEqual:@"select"]) {
        self.changing = YES;
        self.editor.selectedRange = TTRange(data, self.editor.string.length);
        [self.editor scrollRangeToVisible:self.editor.selectedRange];
        self.changing = NO;
    } else if ([op isEqual:@"compare"]) {
        self.comparing = YES;
        self.comparison.string = body;
        [self arrange];
    } else if ([op isEqual:@"compare.close"]) {
        self.comparing = NO;
        [self arrange];
    } else if ([op isEqual:@"focus"]) [self.window makeFirstResponder:self.editor];
    else if ([op isEqual:@"scroll"]) return [@(MAX(0, (NSInteger)self.source.contentView.bounds.origin.y)) stringValue];
    else if ([op isEqual:@"copy"]) {
        [NSPasteboard.generalPasteboard clearContents];
        [NSPasteboard.generalPasteboard setString:body forType:NSPasteboardTypeString];
    } else if ([op isEqual:@"clipboard"]) return [NSPasteboard.generalPasteboard stringForType:NSPasteboardTypeString];
    return @"";
}
@end
