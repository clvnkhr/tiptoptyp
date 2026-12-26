#import "host.h"

NSFont *TTMono(CGFloat size) { return [NSFont monospacedSystemFontOfSize:size weight:NSFontWeightRegular]; }

NSTextField *TTLabel(NSString *title, CGFloat size, NSFontWeight weight) {
    NSTextField *label = [NSTextField labelWithString:title];
    label.font = [NSFont systemFontOfSize:size weight:weight];
    label.lineBreakMode = NSLineBreakByTruncatingTail;
    label.maximumNumberOfLines = 1;
    return label;
}
NSButton *TTButton(NSString *title, NSString *symbol, id target, SEL selector) {
    NSButton *button = [NSButton buttonWithTitle:symbol ? @"" : title target:target action:selector];
    button.bezelStyle = NSBezelStyleTexturedRounded;
    button.toolTip = title;
    [button setAccessibilityLabel:title];
    if (symbol) {
        button.image = [NSImage imageWithSystemSymbolName:symbol accessibilityDescription:title];
        if (!button.image) button.title = title;
    }
    return button;
}
NSScrollView *TTScroll(NSView *view) {
    NSScrollView *scroll = [NSScrollView new];
    scroll.borderType = NSNoBorder;
    scroll.hasVerticalScroller = YES;
    scroll.autohidesScrollers = YES;
    scroll.drawsBackground = NO;
    scroll.documentView = view;
    return scroll;
}

@interface TTPickerPanel : NSPanel
@end
@implementation TTPickerPanel
- (void)cancelOperation:(id)sender { TTEndPanel(NO); }
- (void)performClose:(id)sender { TTEndPanel(NO); }
@end

@interface TTChoiceTable : NSTableView
@property (weak) TTList *list;
@end

@implementation TTChoiceTable
- (NSMenu *)menuForEvent:(NSEvent *)event {
    NSInteger row = [self rowAtPoint:[self convertPoint:event.locationInWindow fromView:nil]];
    if (self.list.modal || row < 0 || row >= self.list.filtered.count) return nil;
    [self selectRowIndexes:[NSIndexSet indexSetWithIndex:row] byExtendingSelection:NO];
    NSString *value = self.list.filtered[row][@"value"];
    BOOL dir = [value hasPrefix:@"dir:"], file = [value hasPrefix:@"open:"], root = [value hasPrefix:@"root:"];
    if (![self.list.action isEqual:@"explore"] || (!dir && !file && !root)) return nil;
    NSString *path = [value substringFromIndex:[value rangeOfString:@":"].location+1];
    NSMutableArray *items = [NSMutableArray array];
    if (file) [items addObjectsFromArray:@[@[@"Open", @"tree.open"], @[@"Use for Preview", @"tree.pin"]]];
    [items addObjectsFromArray:@[@[@"New File…", @"tree.new"], @[@"New Folder…", @"tree.folder"],
        @[@"Show in Finder", @"tree.reveal"], @[@"Copy Path", @"tree.copy_path"]]];
    if (!root) [items addObjectsFromArray:@[@[@"Rename…", @"tree.rename"], @[@"Duplicate", @"tree.duplicate"],
        @[@"Move…", @"tree.move"], @[@"Move to Trash…", @"tree.trash"]]];
    NSMenu *menu = [NSMenu new];
    for (NSArray *entry in items) {
        NSMenuItem *item = [menu addItemWithTitle:entry[0] action:@selector(clickTree:) keyEquivalent:@""];
        item.target = self;
        item.representedObject = @[entry[1],path];
    }
    return menu;
}
- (void)clickTree:(NSMenuItem *)item {
    NSArray *parts = item.representedObject;
    [self.list.host perform:parts[0] value:parts[1]];
}
- (void)keyDown:(NSEvent *)event {
    if (event.keyCode == 36 || event.keyCode == 76) { [self.list pick:nil]; return; }
    [super keyDown:event];
}
@end

@implementation TTList
- (instancetype)initWithTitle:(NSString *)title {
    if (!(self = [super init])) return nil;
    _view = [NSView new];
    _search = [NSSearchField new];
    _search.placeholderString = title;
    _search.sendsSearchStringImmediately = YES;
    _search.delegate = self;
    [_search setAccessibilityLabel:title];
    [_view addSubview:_search];
    _table = [[TTChoiceTable alloc] initWithFrame:NSMakeRect(0, 0, 400, 300)];
    ((TTChoiceTable *)_table).list = self;
    NSTableColumn *column = [[NSTableColumn alloc] initWithIdentifier:@"title"];
    column.resizingMask = NSTableColumnAutoresizingMask;
    column.width = 400;
    [_table addTableColumn:column];
    _table.backgroundColor = NSColor.clearColor;
    _table.headerView = nil;
    _table.rowHeight = 26;
    _table.style = NSTableViewStylePlain;
    _table.dataSource = self;
    _table.delegate = self;
    _table.target = self;
    _table.action = @selector(disclose:);
    _table.doubleAction = @selector(pick:);
    _table.columnAutoresizingStyle = NSTableViewUniformColumnAutoresizingStyle;
    _scroll = TTScroll(_table);
    [_view addSubview:_scroll];
    return self;
}
- (void)layout:(NSRect)frame {
    self.view.frame = frame;
    self.search.frame = NSMakeRect(9, frame.size.height - 33, MAX(30, frame.size.width - 18), 24);
    self.scroll.frame = NSMakeRect(2, 0, MAX(30, frame.size.width - 4), MAX(0, frame.size.height - (self.search.hidden ? 0 : 38)));
    self.table.tableColumns.firstObject.width = MAX(20, self.scroll.contentSize.width - 6);
}
- (void)filter {
    NSArray *terms = [self.search.stringValue componentsSeparatedByCharactersInSet:NSCharacterSet.whitespaceCharacterSet];
    self.filtered = [self.rows filteredArrayUsingPredicate:[NSPredicate predicateWithBlock:^BOOL(NSDictionary *row, id _) {
        NSString *haystack = [@[row[@"label"] ?: @"", row[@"detail"] ?: @"", row[@"group"] ?: @""] componentsJoinedByString:@" "];
        for (NSString *term in terms) if (term.length && ![haystack localizedCaseInsensitiveContainsString:term]) return NO;
        return YES;
    }]];
    [self.table reloadData];
    if (self.compact && self.search.hidden) { [self.table deselectAll:nil]; return; }
    if (self.filtered.count) {
        [self.table selectRowIndexes:[NSIndexSet indexSetWithIndex:0] byExtendingSelection:NO];
        [self.table scrollRowToVisible:0];
    }
}
- (NSInteger)numberOfRowsInTableView:(NSTableView *)tableView { return self.filtered.count; }
- (NSView *)tableView:(NSTableView *)table viewForTableColumn:(NSTableColumn *)column row:(NSInteger)row {
    TTDict item = self.filtered[row];
    NSTableCellView *cell = [table makeViewWithIdentifier:@"choice" owner:self];
    if (!cell) {
        cell = [[NSTableCellView alloc] initWithFrame:NSMakeRect(0, 0, column.width, table.rowHeight)];
        cell.identifier = @"choice";
        NSTextField *label = TTLabel(@"", 12, NSFontWeightRegular);
        [cell addSubview:label];
        cell.textField = label;
        label.autoresizingMask = NSViewWidthSizable;
    }
    NSString *group = item[@"group"], *detail = item[@"detail"];
    NSString *leading = group.length ? [group stringByAppendingString:@"   "] : @"";
    NSString *trailing = detail.length ? [@"    " stringByAppendingString:detail] : @"";
    NSString *title = [NSString stringWithFormat:@"%@%@%@", leading, item[@"label"], trailing];
    NSMutableAttributedString *label = [[NSMutableAttributedString alloc] initWithString:title
        attributes:@{NSFontAttributeName: [NSFont systemFontOfSize:self.modal ? 13 : 12]}];
    NSDictionary *secondary = @{NSForegroundColorAttributeName:NSColor.secondaryLabelColor,
                                NSFontAttributeName:[NSFont systemFontOfSize:11]};
    [label addAttributes:secondary range:NSMakeRange(0, leading.length)];
    [label addAttributes:secondary range:NSMakeRange(title.length - trailing.length, trailing.length)];
    if (self.compact) {
        BOOL directory = [item[@"value"] hasPrefix:@"dir:"];
        NSColor *color = self.host.colors[directory ? @"accent" : @"foreground"] ?: NSColor.labelColor;
        [label addAttribute:NSForegroundColorAttributeName value:color range:NSMakeRange(0,title.length-trailing.length)];
    }
    cell.textField.frame = NSMakeRect(4, self.compact ? 0 : 1, MAX(1, column.width - 12), MAX(0, table.rowHeight - (self.compact ? 0 : 5)));
    cell.textField.attributedStringValue = label;
    cell.toolTip = title;
    return cell;
}
- (void)disclose:(id)sender {
    NSInteger i = self.table.clickedRow;
    if (self.modal || i < 0 || i >= self.filtered.count) return;
    NSString *value = self.filtered[i][@"value"];
    if ([value hasPrefix:@"git:file."]) return;
    if ([value hasPrefix:@"dir:"] || (self.compact && ![value hasPrefix:@"open:"])) [self.host perform:self.action value:value];
}
- (void)pick:(id)sender {
    NSInteger i = self.table.selectedRow;
    if (self.compact && getenv("TIPTOPTYP_UI_TRACE") && self.host.traces++ < 128)
        fprintf(stderr,"ui.shelf.pick selected=%ld total=%lu\n",(long)i,(unsigned long)self.filtered.count);
    if (i < 0 || i >= self.filtered.count) return;
    NSString *answer = self.filtered[i][@"value"];
    if (self.compact && [answer hasPrefix:@"git:file."]) {
        NSString *target = [answer stringByReplacingCharactersInRange:NSMakeRange(0,9) withString:@"git:compare."];
        [self.host perform:self.action value:target];
        return;
    }
    if (self.compact && ![answer hasPrefix:@"open:"] && sender && NSApp.currentEvent.clickCount > 1) return;
    if (self.compact && !self.search.hidden) { self.search.hidden = YES; self.search.stringValue = @""; [self filter]; [self.host arrange]; }
    if (self.modal) { self.answer = answer; TTEndPanel(YES); }
    else [self.host perform:self.action value:answer];
}
- (void)controlTextDidChange:(NSNotification *)notification {
    [self filter];
    if (self.compact && getenv("TIPTOPTYP_UI_TRACE") && self.host.traces++ < 128)
        fprintf(stderr,"ui.shelf.filter count=%lu\n",(unsigned long)self.filtered.count);
}
- (BOOL)control:(NSControl *)control textView:(NSTextView *)view doCommandBySelector:(SEL)sel {
    if (sel == @selector(insertNewline:)) { [self pick:nil]; return YES; }
    if (sel == @selector(cancelOperation:)) {
        if (self.modal) TTEndPanel(NO);
        else {
            if (self.compact) { self.search.hidden = YES; self.search.stringValue = @""; [self filter]; [self.host arrange]; }
            [self.host perform:@"view.focus_editor" value:nil];
        }
        return YES;
    }
    if (sel != @selector(moveDown:) && sel != @selector(moveUp:)) return NO;
    NSInteger next = self.table.selectedRow + (sel == @selector(moveUp:) ? -1 : 1);
    if (next >= 0 && next < self.filtered.count) {
        [self.table selectRowIndexes:[NSIndexSet indexSetWithIndex:next] byExtendingSelection:NO];
        [self.table scrollRowToVisible:next];
    }
    return YES;
}
@end

static NSString *picker(TTDict options) {
    NSRect rect = NSMakeRect(0, 0, 580, 402);
    TTPickerPanel *panel = [[TTPickerPanel alloc] initWithContentRect:rect styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable
        backing:NSBackingStoreBuffered defer:NO];
    panel.title = options[@"title"];
    panel.releasedWhenClosed = NO;
    TTList *list = [[TTList alloc] initWithTitle:options[@"title"]];
    list.modal = YES;
    list.rows = options[@"items"];
    list.search.stringValue = options[@"query"] ?: @"";
    [panel.contentView addSubview:list.view];
    [list layout:rect];
    [list filter];
    panel.initialFirstResponder = list.search;
    [panel center];
    NSWindow *parent = NSApp.keyWindow ?: NSApp.mainWindow;
    TTRunPanel(panel);
    [panel orderOut:nil];
    if (parent.visible && NSApp.active) [parent makeKeyWindow];
    return list.answer ?: @"";
}

// A modal alert can suppress the application's ordinary Edit menu.
@interface TTMultiline : NSTextView
@end
@implementation TTMultiline
- (BOOL)performKeyEquivalent:(NSEvent *)event {
    NSEventModifierFlags mods = event.modifierFlags & NSEventModifierFlagDeviceIndependentFlagsMask;
    if (mods == NSEventModifierFlagCommand) {
        NSString *key = event.charactersIgnoringModifiers.lowercaseString;
        if ([key isEqual:@"a"]) { [self selectAll:nil]; return YES; }
        if ([key isEqual:@"z"]) { [self.undoManager undo]; return YES; }
        if (!TTIsolated() && [key isEqual:@"v"]) { [self pasteAsPlainText:nil]; return YES; }
        if (!TTIsolated() && [key isEqual:@"c"]) { [self copy:nil]; return YES; }
        if (!TTIsolated() && [key isEqual:@"x"]) { [self cut:nil]; return YES; }
    }
    return [super performKeyEquivalent:event];
}
@end

NSString *TTDialog(NSString *op, id data, NSString *body) {
    if ([op isEqual:@"picker"]) return picker(data);
    if ([op isEqual:@"confirm"]) {
        NSAlert *alert = [NSAlert new];
        alert.messageText = data[@"title"];
        alert.informativeText = data[@"message"];
        NSArray *buttons = data[@"buttons"];
        for (NSString *title in buttons) {
            NSButton *b = [alert addButtonWithTitle:title];
            if ([title isEqual:@"Cancel"]) b.keyEquivalent = @"\e";
            if ([@[@"Overwrite", @"Discard", @"Delete", @"Move to Trash"] containsObject:title]) b.hasDestructiveAction = YES;
        }
        NSInteger i = TTRunAlert(alert) - NSAlertFirstButtonReturn;
        return i >= 0 && i < buttons.count ? buttons[i] : @"";
    }
    if ([op isEqual:@"prompt"]) {
        NSAlert *alert = [NSAlert new];
        alert.messageText = data[@"title"];
        alert.informativeText = data[@"hint"];
        [alert addButtonWithTitle:data[@"apply"]];
        [alert addButtonWithTitle:@"Cancel"];
        BOOL many = [data[@"multiline"] boolValue];
        if (many) {
            NSTextView *text = [[TTMultiline alloc] initWithFrame:NSMakeRect(0, 0, 610, 320)];
            text.richText = NO;
            text.font = TTMono(13);
            text.allowsUndo = YES;
            text.automaticQuoteSubstitutionEnabled = NO;
            text.automaticDashSubstitutionEnabled = NO;
            text.textContainerInset = NSMakeSize(6, 6);
            text.string = data[@"text"];
            text.selectedRange = NSMakeRange(0, text.string.length);
            NSScrollView *scroll = TTScroll(text);
            scroll.frame = NSMakeRect(0, 0, 610, 320);
            scroll.borderType = NSBezelBorder;
            text.verticallyResizable = YES;
            text.autoresizingMask = NSViewWidthSizable;
            text.textContainer.widthTracksTextView = YES;
            alert.accessoryView = scroll;
            alert.window.initialFirstResponder = text;
            alert.buttons.firstObject.keyEquivalent = @"\r";
            alert.buttons.firstObject.keyEquivalentModifierMask = NSEventModifierFlagCommand;
            return TTRunAlert(alert) == NSAlertFirstButtonReturn ? [@"+" stringByAppendingString:text.string] : @"";
        }
        NSTextField *text = [[NSTextField alloc] initWithFrame:NSMakeRect(0, 0, 400, 24)];
        text.stringValue = data[@"text"];
        alert.accessoryView = text;
        alert.window.initialFirstResponder = text;
        return TTRunAlert(alert) == NSAlertFirstButtonReturn ? text.stringValue : @"";
    }
    if (TTIsolated() && ([@[@"open",@"folder",@"saveAs"] containsObject:op])) return @"";
    if ([op isEqual:@"open"] || [op isEqual:@"folder"]) {
        NSOpenPanel *panel = [NSOpenPanel openPanel];
        panel.canChooseDirectories = ![body isEqual:@"file"];
        panel.canChooseFiles = [op isEqual:@"open"];
        if (body.isAbsolutePath) panel.directoryURL = [NSURL fileURLWithPath:body];
        return [panel runModal] == NSModalResponseOK ? panel.URL.path : @"";
    }
    if ([op isEqual:@"saveAs"]) {
        NSSavePanel *panel = [NSSavePanel savePanel];
        panel.nameFieldStringValue = body.lastPathComponent;
        if (body.isAbsolutePath) panel.directoryURL = [NSURL fileURLWithPath:body.stringByDeletingLastPathComponent];
        return [panel runModal] == NSModalResponseOK ? panel.URL.path : @"";
    }
    return nil;
}
