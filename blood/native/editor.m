#import "host.h"

@interface TTGutter : NSView
@property (weak) TTWindow *host;
@end

@implementation TTGutter
- (BOOL)isFlipped { return YES; }
- (void)drawRect:(NSRect)rect {
    [(self.host.colors[@"border"] ?: NSColor.separatorColor) setFill];
    NSRectFill(NSMakeRect(NSWidth(self.bounds)-0.5, 0, 0.5, NSHeight(self.bounds)));
    [self.host paintGitGutter];
    TTEditor *editor = self.host.editor;
    NSLayoutManager *layout = editor.layoutManager;
    NSString *source = editor.string;
    if (!layout) return;
    NSRect visible = editor.visibleRect;
    visible.origin.y -= editor.textContainerInset.height;
    NSRange glyphs = [layout glyphRangeForBoundingRect:visible inTextContainer:editor.textContainer];
    NSUInteger start = glyphs.length ? [layout characterIndexForGlyphAtIndex:glyphs.location] : source.length;
    NSUInteger row = 1;
    for (NSUInteger i = 0; i < MIN(start, source.length); i++) if ([source characterAtIndex:i] == '\n') row++;
    NSArray<TTDict> *folds = self.host.foldMarks;
    NSUInteger mark = 0;
    while (mark < folds.count && [folds[mark][@"at"] unsignedIntegerValue] < start) row += [folds[mark++][@"lines"] unsignedIntegerValue];
    NSDictionary *style = @{ NSFontAttributeName:editor.font,
                             NSForegroundColorAttributeName:self.host.colors[@"muted"] ?: NSColor.secondaryLabelColor };
    NSUInteger stop = NSMaxRange(glyphs);
    for (NSUInteger i = glyphs.location; i < stop;) {
        NSRange fragment;
        NSRect line = [layout lineFragmentRectForGlyphAtIndex:i effectiveRange:&fragment];
        NSUInteger at = [layout characterIndexForGlyphAtIndex:fragment.location];
        if (at == 0 || (at <= source.length && [source characterAtIndex:at - 1] == '\n')) {
            NSString *num = @(row++).stringValue;
            NSUInteger end = NSMaxRange([source lineRangeForRange:NSMakeRange(at,0)]);
            NSString *text = [source substringWithRange:NSMakeRange(at, MIN(end-at, 512))];
            NSString *trim = [text stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet];
            BOOL collapsed = mark < folds.count && [folds[mark][@"at"] unsignedIntegerValue] < end;
            if (collapsed) row += [folds[mark++][@"lines"] unsignedIntegerValue];
            if ([self.host.language isEqual:@"Typst"] && (collapsed || [trim hasPrefix:@"="] || [trim hasSuffix:@"["] ||
                [trim hasSuffix:@"("] || [trim hasSuffix:@"{"] || ([trim hasPrefix:@"\x60\x60\x60"] && trim.length > 3))) {
                NSString *arrow = collapsed ? @"▸" : @"▾";
                [arrow drawAtPoint:NSMakePoint(self.host.gitMarks ? 8 : 3, NSMinY(line)-visible.origin.y)
                    withAttributes:@{NSFontAttributeName:[NSFont systemFontOfSize:12],
                    NSForegroundColorAttributeName:self.host.colors[@"foreground"] ?: NSColor.labelColor}];
            }
            [num drawAtPoint:NSMakePoint(NSWidth(self.bounds) - 3 - [num sizeWithAttributes:style].width, NSMinY(line) - visible.origin.y + 1)
             withAttributes:style];
        }
        if (NSMaxRange(fragment) <= i) break;
        i = NSMaxRange(fragment);
    }
    if ((!source.length || [source hasSuffix:@"\n"]) && layout.extraLineFragmentTextContainer) {
        NSString *num = @(row).stringValue;
        [num drawAtPoint:NSMakePoint(NSWidth(self.bounds)-3-[num sizeWithAttributes:style].width,
            NSMinY(layout.extraLineFragmentRect)-visible.origin.y+1) withAttributes:style];
    }
}
- (void)mouseDown:(NSEvent *)event {
    if ([self.host openMarker:[self convertPoint:event.locationInWindow fromView:nil]]) return;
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
- (void)drawViewBackgroundInRect:(NSRect)dirty {
    [super drawViewBackgroundInRect:dirty];
    [self.host drawChanges:self dirty:dirty];
    NSLayoutManager *layout = self.layoutManager;
    if (!layout || !self.string.length) return;
    NSPoint origin = self.textContainerOrigin;
    NSUInteger caret = self.selectedRange.location;
    if (caret < self.string.length && !self.selectedRange.length) {
        NSUInteger glyph = [layout glyphIndexForCharacterAtIndex:caret];
        NSRect line = [layout lineFragmentRectForGlyphAtIndex:glyph effectiveRange:NULL];
        line.origin.y += origin.y;
        [[self.host.colors[@"current_line"] colorWithAlphaComponent:self.host.dark ? 0.10 : 0.08] setFill];
        NSRectFillUsingOperation(NSIntersectionRect(dirty, line), NSCompositingOperationSourceOver);
    }
    if (self.host.prefs[@"indentation_guides"] && ![self.host.prefs[@"indentation_guides"] boolValue]) return;
    NSRange visible = [layout glyphRangeForBoundingRect:NSOffsetRect(dirty,-origin.x,-origin.y) inTextContainer:self.textContainer];
    NSUInteger spaces = [self.host.prefs[@"indent_spaces"] ?: @2 unsignedIntegerValue];
    NSColor *color = [self.host.colors[@"muted"] ?: NSColor.secondaryLabelColor colorWithAlphaComponent:0.46];
    NSDictionary *attrs = @{NSFontAttributeName:self.font,NSForegroundColorAttributeName:color};
    NSString *guide = self.host.prefs[@"indentation_guide_character"] ?: @"│";
    for (NSUInteger g = visible.location; g < NSMaxRange(visible);) {
        NSRange range;
        NSRect line = [layout lineFragmentRectForGlyphAtIndex:g effectiveRange:&range];
        if (NSMaxRange(range) <= g) break;
        g = NSMaxRange(range);
        NSUInteger pos = [layout characterIndexForGlyphAtIndex:range.location];
        if (pos && [self.string characterAtIndex:pos-1] != 10) continue;
        for (NSUInteger j = pos; j < MIN(pos+256, self.string.length); j++) {
            unichar c = [self.string characterAtIndex:j];
            if (c != 9 && c != 32) break;
            if (c == 32 && (j-pos+1) % MAX(1,spaces)) continue;
            NSUInteger i = [layout glyphIndexForCharacterAtIndex:j];
            if (i >= g) break;
            CGFloat x = [layout locationForGlyphAtIndex:i].x;
            [guide drawAtPoint:NSMakePoint(origin.x+x,origin.y+NSMinY(line)) withAttributes:attrs];
        }
    }
}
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
    if ([self.host vimKey:event]) return;
    if (event.keyCode == 48 && mods == NSEventModifierFlagShift && !self.hasMarkedText) {
        [self insertBacktab:nil];
        return;
    }
    [super keyDown:event];
}
- (void)insertText:(id)value replacementRange:(NSRange)range {
    NSString *text = [value isKindOfClass:NSAttributedString.class] ? [value string] : value;
    if (!self.hasMarkedText && range.location == NSNotFound && [self.host.chrome[@"vim"] length]) {
        [self.host perform:@"vim.text" value:text];
        return;
    }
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
- (void)copy:(id)sender {
    if (self.host.foldMarks.count) [self.host perform:@"fold.copy" value:nil];
    else [super copy:sender];
}
- (void)cut:(id)sender {
    if (self.host.foldMarks.count) [self.host perform:@"fold.cut" value:nil];
    else [super cut:sender];
}
- (BOOL)shouldChangeTextInRange:(NSRange)range replacementString:(NSString *)string {
    if (range.length == 1 && !string.length && !self.selectedRange.length) {
        for (TTDict mark in self.host.foldMarks) if (range.location == [mark[@"at"] unsignedIntegerValue]) {
            TTEnqueue(self.host,@"fold.reveal",nil,nil,range,0);
            return NO;
        }
    }
    return [super shouldChangeTextInRange:range replacementString:string];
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
    text.textContainerInset = NSMakeSize(1, 2);
    text.textContainer.lineFragmentPadding = 0;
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
    TTGutter *gutter = [TTGutter new];
    gutter.host = self;
    gutter.clipsToBounds = YES;
    self.gutter = gutter;
    [self.documents addSubview:self.gutter];
    self.source.hasHorizontalRuler = NO;
    [self.documents addSubview:self.source];
    TTBaseline *baseline = [[TTBaseline alloc] initWithFrame:NSMakeRect(0, 0, 500, 600)];
    baseline.host = self;
    self.comparison = baseline;
    setup(self.comparison, NO);
    self.oldSource = TTScroll(self.comparison);
    [self.documents addSubview:self.oldSource];
    [self configureEditor];
    [self watchViewport];
    [self buildOverview];
}
- (void)configureEditor {
    NSString *mode = self.prefs[@"interface_theme"];
    self.window.appearance = [mode isEqual:@"Dark"] ? [NSAppearance appearanceNamed:NSAppearanceNameDarkAqua] :
        [mode isEqual:@"Light"] ? [NSAppearance appearanceNamed:NSAppearanceNameAqua] : nil;
    CGFloat scale = [self.prefs[@"ui_scale_percent"] doubleValue] ?: 100;
    CGFloat size = 15.0 * MAX(50, MIN(300, scale)) / 100.0;
    NSFont *font = TTFont(self.prefs, @"code", size, YES);
    BOOL wrap = !self.prefs[@"line_wrap"] || [self.prefs[@"line_wrap"] boolValue];
    self.gutter.hidden = self.prefs[@"line_numbers"] && ![self.prefs[@"line_numbers"] boolValue];
    for (NSTextView *view in @[self.editor, self.comparison]) {
        view.font = font ?: TTMono(size);
        view.backgroundColor = NSColor.clearColor;
        view.enclosingScrollView.drawsBackground = NO;
        view.textColor = self.colors[@"foreground"] ?: NSColor.textColor;
        view.insertionPointColor = self.colors[@"caret"] ?: NSColor.controlAccentColor;
        NSColor *selection = self.colors[@"selection"] ?: NSColor.selectedTextBackgroundColor;
        view.selectedTextAttributes = @{ NSBackgroundColorAttributeName:[selection colorWithAlphaComponent:0.36],
                                          NSForegroundColorAttributeName:view.textColor };
        view.enclosingScrollView.hasHorizontalScroller = !wrap;
        view.horizontallyResizable = !wrap;
        view.autoresizingMask = wrap ? NSViewWidthSizable : NSViewNotSizable;
        view.textContainer.widthTracksTextView = wrap;
        view.textContainer.containerSize = NSMakeSize(wrap ? MAX(1, view.enclosingScrollView.contentSize.width - 2) : CGFLOAT_MAX, CGFLOAT_MAX);
        if (wrap) [view setFrameSize:NSMakeSize(view.enclosingScrollView.contentSize.width, view.frame.size.height)];
        NSMutableParagraphStyle *para = [NSMutableParagraphStyle new];
        para.lineSpacing = 0;
        para.tabStops = @[];
        para.defaultTabInterval = [@"    " sizeWithAttributes:@{NSFontAttributeName:view.font}].width;
        view.defaultParagraphStyle = para;
        view.typingAttributes = @{NSFontAttributeName:view.font, NSForegroundColorAttributeName:view.textColor,
                                  NSParagraphStyleAttributeName:para};
    }
}
- (void)refreshEditor {
    [self.gutter setNeedsDisplay:YES];
}
- (void)textDidChange:(NSNotification *)notification {
    if (self.changing || !self.owner || notification.object != self.editor || self.editor.hasMarkedText) return;
    TTEnqueue(self, @"changed", nil, self.editor.string, self.editor.selectedRange, 0);
    [self refreshEditor];
}
- (void)textViewDidChangeSelection:(NSNotification *)notification {
    if (self.changing || !self.owner || notification.object != self.editor || self.editor.hasMarkedText) return;
    [self.editor setNeedsDisplayInRect:self.editor.visibleRect];
    TTEnqueue(self, @"selection", nil, nil, self.editor.selectedRange, 0);
}
- (NSString *)edit:(NSString *)op data:(id)data body:(NSString *)body {
    if ([op isEqual:@"git.viewport"]) return self.gitComparing ? [self visibleText:self.comparison] : @"";
    if ([op isEqual:@"git.styles"]) {
        if (self.gitComparing) [self applyDecorations:data editor:self.comparison];
        return @"";
    }
    if ([op isEqual:@"viewport"]) return [self visibleEditor];
    if ([op isEqual:@"styles"]) { [self applyDecorations:data]; return @""; }
    if ([op isEqual:@"git.clear"] || [op isEqual:@"git.marks"]) {
        if (data && [data[@"owner"] unsignedIntegerValue]!=self.owner) return @"";
        self.gitMarks = [op isEqual:@"git.clear"] ? nil : data;
        [self refreshGit];
        return @"";
    }
    if ([op isEqual:@"source"]) {
        self.changing = YES;
        BOOL switched = self.owner != [data[@"owner"] unsignedIntegerValue];
        if (switched) {
            self.comparing = NO;
            self.gitComparing = NO;
            self.gitMarks = nil;
            if (self.gitAligned || self.gitLocations.count) [self refreshGit];
        }
        self.owner = [data[@"owner"] unsignedIntegerValue];
        self.language = data[@"lang"];
        self.foldMarks = data[@"folds"];
        if (self.foldMarks.count && getenv("TIPTOPTYP_UI_TRACE") && self.traces++ < 128)
            fprintf(stderr,"ui.editor.folded count=%lu\n",(unsigned long)self.foldMarks.count);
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
        self.gitComparing = NO;
        self.gitMarks = nil;
        [self refreshGit];
        [self arrange];
    } else if ([op isEqual:@"select"]) {
        self.changing = YES;
        self.editor.selectedRange = TTRange(data, self.editor.string.length);
        [self.editor scrollRangeToVisible:self.editor.selectedRange];
        self.changing = NO;
    } else if ([op isEqual:@"compare"] || [op isEqual:@"git.compare"]) {
        self.gitComparing = [op isEqual:@"git.compare"];
        if (!self.gitComparing && self.gitAligned) [self refreshGit];
        self.comparing = YES;
        self.comparison.string = body;
        [self arrange];
    } else if ([op isEqual:@"compare.close"]) {
        self.comparing = NO;
        self.gitComparing = NO;
        if (self.gitAligned) [self refreshGit];
        [self arrange];
    } else if ([op isEqual:@"focus"]) [self.window makeFirstResponder:self.editor];
    else if ([op isEqual:@"scroll"]) return [@(MAX(0, (NSInteger)self.source.contentView.bounds.origin.y)) stringValue];
    else if ([op isEqual:@"copy"]) {
        TTCopyText(body);
    } else if ([op isEqual:@"clipboard"]) return TTReadText();
    return @"";
}
@end
