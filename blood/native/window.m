#import "host.h"
#import <sys/stat.h>
#import <unistd.h>

@interface TTBackground : NSView
@end
@implementation TTBackground
- (void)drawRect:(NSRect)dirty {
    [NSColor.windowBackgroundColor setFill];
    NSRectFill(dirty);
}
@end

@interface TTGrip : NSView
@property (weak) TTWindow *host;
@property NSInteger axis;
@end
@implementation TTGrip
- (void)drawRect:(NSRect)rect {
    [NSColor.separatorColor setFill];
    NSRectFill(self.axis == 1 ? NSMakeRect(0, 2, NSWidth(self.bounds), 1) : NSMakeRect(2, 0, 1, NSHeight(self.bounds)));
}
- (void)resetCursorRects {
    [self addCursorRect:self.bounds cursor:self.axis == 1 ? NSCursor.resizeUpDownCursor : NSCursor.resizeLeftRightCursor];
}
- (void)mouseDragged:(NSEvent *)event {
    TTWindow *w = self.host;
    NSPoint p = [w.workspace convertPoint:event.locationInWindow fromView:nil];
    if (self.axis == 0) w.sidebarWidth = MAX(155, MIN(NSWidth(w.workspace.bounds) - 330, p.x));
    if (self.axis == 1) w.panelHeight = MAX(106, MIN(NSHeight(w.workspace.bounds) - 140, p.y));
    if (self.axis == 2 || self.axis == 3) {
        CGFloat x = w.rail.hidden ? 0 : NSMaxX(w.rail.frame) + 5;
        CGFloat width = self.axis == 2 ? NSWidth(w.workspace.bounds) - x : NSWidth(w.documents.frame);
        CGFloat fraction = MAX(0.15, MIN(0.85, (p.x - x) / MAX(1, width)));
        if (self.axis == 2) w.splitFraction = fraction;
        else w.diffFraction = fraction;
    }
    [w arrange];
}
@end

static NSString *keyEquivalent(NSString *name) {
    if (!name.length) return @"";
    if (name.length == 1) return name.lowercaseString;
    if ([name hasPrefix:@"F"] && [name substringFromIndex:1].intValue > 0)
        return [NSString stringWithFormat:@"%C", (unichar)(NSF1FunctionKey + [name substringFromIndex:1].intValue - 1)];
    return @{@"Comma":@",", @"Plus":@"=", @"Minus":@"-", @"Slash":@"/", @"Period":@".",
             @"Backtick":@"\x60", @"Enter":@"\r", @"Tab":@"\t", @"Space":@" ",
             @"PageUp":@"\uF72C", @"PageDown":@"\uF72D", @"ArrowUp":@"\uF700", @"ArrowDown":@"\uF701",
             @"ArrowLeft":@"\uF702", @"ArrowRight":@"\uF703", @"Escape":@"\e", @"Backspace":@"\b"}[name] ?: @"";
}
static void setShortcut(NSMenuItem *item, NSString *binding) {
    NSArray *parts = [binding componentsSeparatedByString:@"+"];
    NSEventModifierFlags mods = 0;
    for (NSString *part in parts) {
        if ([@[@"cmd",@"command",@"primary"] containsObject:part.lowercaseString]) mods |= NSEventModifierFlagCommand;
        if ([@[@"alt",@"option"] containsObject:part.lowercaseString]) mods |= NSEventModifierFlagOption;
        if ([@[@"ctrl",@"control"] containsObject:part.lowercaseString]) mods |= NSEventModifierFlagControl;
        if ([part.lowercaseString isEqual:@"shift"]) mods |= NSEventModifierFlagShift;
    }
    item.keyEquivalent = keyEquivalent(parts.lastObject);
    item.keyEquivalentModifierMask = mods;
}
static NSRect rect(CGFloat x, CGFloat y, CGFloat width, CGFloat height) {
    return NSMakeRect(round(x), round(y), MAX(0, round(width)), MAX(0, round(height)));
}
static void visibility(NSView *v, BOOL shown, NSRect bounds) {
    v.hidden = !shown;
    if (shown && !NSEqualRects(v.frame, bounds)) v.frame = bounds;
}

@implementation TTWindow
- (NSButton *)button:(NSString *)action title:(NSString *)title icon:(NSString *)symbol parent:(NSView *)parent {
    NSButton *button = TTButton(title, symbol, self, @selector(clicked:));
    button.identifier = action;
    [parent addSubview:button];
    return button;
}
- (NSView *)grip:(NSInteger)axis {
    TTGrip *grip = [TTGrip new];
    grip.host = self;
    grip.axis = axis;
    [self.workspace addSubview:grip];
    return grip;
}
- (instancetype)initWithID:(NSUInteger)identifier {
    if (!(self = [super init])) return nil;
    _identifier = identifier;
    _jobs = [NSMutableDictionary dictionary];
    _scratch = [NSMutableSet set];
    _timers = [NSMutableDictionary dictionary];
    _sidebarWidth = 222;
    _splitFraction = _diffFraction = 0.5;
    _panelHeight = 210;
    _window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 1260, 796)
        styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable | NSWindowStyleMaskResizable | NSWindowStyleMaskMiniaturizable
        backing:NSBackingStoreBuffered defer:NO];
    _window.title = @"tiptoptyp";
    _window.minSize = NSMakeSize(640, 420);
    _window.releasedWhenClosed = NO;
    [_window center];
    if (identifier > 1) [_window cascadeTopLeftFromPoint:NSMakePoint(NSMinX(NSApp.keyWindow.frame) + 20, NSMaxY(NSApp.keyWindow.frame) - 20)];
    _window.contentView = [[TTBackground alloc] initWithFrame:_window.contentView.bounds];
    NSView *root = _window.contentView;
    _toolbar = [NSView new];
    [root addSubview:_toolbar];
    _sidebarButton = [self button:@"view.explorer" title:@"Explorer" icon:@"sidebar.left" parent:_toolbar];
    [self button:@"file.open" title:@"Open" icon:@"folder" parent:_toolbar];
    [self button:@"file.new" title:@"New document" icon:@"plus" parent:_toolbar];
    [self button:@"file.save" title:@"Save" icon:@"square.and.arrow.down" parent:_toolbar];
    [self button:@"view.git" title:@"Git" icon:@"point.3.connected.trianglepath.dotted" parent:_toolbar];
    _layouts = [NSSegmentedControl segmentedControlWithLabels:@[@"Code", @"Split", @"Preview"]
        trackingMode:NSSegmentSwitchTrackingSelectOne target:self action:@selector(layoutClicked:)];
    _layouts.identifier = @"layout";
    [_toolbar addSubview:_layouts];
    _panelButton = [self button:@"view.panel" title:@"Panel" icon:@"rectangle.bottomthird.inset.filled" parent:_toolbar];
    [self button:@"edit.find" title:@"Find" icon:@"magnifyingglass" parent:_toolbar];
    _playButton = [self button:@"build.toggle_automatic_compilation" title:@"Pause or resume preview" icon:@"pause" parent:_toolbar];
    [self button:@"build.compile" title:@"Compile PDF" icon:@"doc.badge.gearshape" parent:_toolbar];
    [self button:@"application.command_palette" title:@"Commands" icon:nil parent:_toolbar];
    [self button:@"application.settings" title:@"Settings" icon:@"gearshape" parent:_toolbar];

    _tabStrip = [NSView new];
    _tabs = TTScroll(_tabStrip);
    _tabs.hasVerticalScroller = NO;
    _tabs.hasHorizontalScroller = YES;
    _tabs.scrollerStyle = NSScrollerStyleOverlay;
    [root addSubview:_tabs];
    _workspace = [NSView new];
    [root addSubview:_workspace];
    _rail = [NSView new];
    [_workspace addSubview:_rail];
    _sections = [[NSPopUpButton alloc] initWithFrame:NSZeroRect pullsDown:NO];
    [_sections addItemsWithTitles:@[@"Files", @"Contents", @"Subfiles", @"Symbols", @"Packages", @"Labels", @"References", @"Git"]];
    _sections.target = self;
    _sections.action = @selector(sectionClicked:);
    [_rail addSubview:_sections];
    _list = [[TTList alloc] initWithTitle:@"Search Explorer"];
    _list.host = self;
    _list.action = @"explore";
    [_rail addSubview:_list.view];
    _bottom = [NSView new];
    [_workspace addSubview:_bottom];
    _panels = [NSSegmentedControl segmentedControlWithLabels:@[@"Problems", @"Terminal", @"Activity"]
        trackingMode:NSSegmentSwitchTrackingSelectOne target:self action:@selector(panelClicked:)];
    [_bottom addSubview:_panels];
    [self button:@"view.maximize_panel" title:@"Maximize or restore" icon:@"arrow.up.left.and.arrow.down.right" parent:_bottom];
    [self button:@"view.panel" title:@"Close panel" icon:@"xmark" parent:_bottom];
    _events = [[TTList alloc] initWithTitle:@"Filter"];
    _events.host = self;
    _events.action = @"event";
    [_bottom addSubview:_events.view];

    _documents = [NSView new];
    [_workspace addSubview:_documents];
    [self buildEditor];
    _preview = [NSView new];
    [_workspace addSubview:_preview];
    _placeholder = TTLabel(@"Preview", 16, NSFontWeightMedium);
    _placeholder.textColor = NSColor.secondaryLabelColor;
    _placeholder.alignment = NSTextAlignmentCenter;
    [_preview addSubview:_placeholder];
    _landing = [NSView new];
    [_workspace addSubview:_landing];
    _welcome = TTLabel(@"tiptoptyp", 28, NSFontWeightSemibold);
    _welcome.alignment = NSTextAlignmentCenter;
    [_landing addSubview:_welcome];
    [self button:@"file.new" title:@"New Typst document" icon:nil parent:_landing];
    [self button:@"file.new_tex" title:@"New LaTeX document" icon:nil parent:_landing];
    [self button:@"file.open" title:@"Open file or folder…" icon:nil parent:_landing];
    [self button:@"file.new_from_template" title:@"Start from template…" icon:nil parent:_landing];
    _vertical = [self grip:0];
    _horizontal = [self grip:1];
    _split = [self grip:2];
    _dismissDiff = [self button:@"compare.close" title:@"Close comparison" icon:@"xmark" parent:_documents];
    _status = TTLabel(@"", 12, NSFontWeightRegular);
    _info = TTLabel(@"", 11, NSFontWeightMedium);
    _info.alignment = NSTextAlignmentRight;
    _info.textColor = NSColor.secondaryLabelColor;
    [root addSubview:_status];
    [root addSubview:_info];
    _window.delegate = self;
    return self;
}
- (void)installMenus:(NSArray *)commands {
    self.menuCommands = commands;
    NSMenu *menu = [[NSMenu alloc] initWithTitle:@"tiptoptyp"];
    NSMenu *group;
    for (NSDictionary *c in commands) {
        if (![group.title isEqual:c[@"group"]]) {
            group = [[NSMenu alloc] initWithTitle:c[@"group"]];
            NSMenuItem *heading = [menu addItemWithTitle:group.title action:nil keyEquivalent:@""];
            heading.submenu = group;
        }
        NSMenuItem *item = [group addItemWithTitle:c[@"label"] action:@selector(menuClicked:) keyEquivalent:@""];
        item.target = self;
        item.representedObject = c[@"id"];
        setShortcut(item, c[@"key"]);
    }
    NSMenu *app = [menu itemAtIndex:0].submenu;
    [app addItem:NSMenuItem.separatorItem];
    [app addItemWithTitle:@"Hide tiptoptyp" action:@selector(hide:) keyEquivalent:@"h"];
    [app addItemWithTitle:@"Quit tiptoptyp" action:@selector(terminate:) keyEquivalent:@"q"];
    NSApp.mainMenu = menu;
}
- (void)menuClicked:(NSMenuItem *)item {
    NSString *action = item.representedObject;
    NSDictionary *selectors = @{@"edit.cut":@"cut:", @"edit.copy":@"copy:", @"edit.paste":@"paste:", @"edit.select_all":@"selectAll:",
                                @"edit.undo":@"undo:", @"edit.redo":@"redo:"};
    BOOL history = [action isEqual:@"edit.undo"] || [action isEqual:@"edit.redo"];
    if (selectors[action] && (!history || self.window.firstResponder != self.editor)) {
        if (history && [self.window.firstResponder isKindOfClass:NSTextView.class]) {
            NSUndoManager *manager = [self.window.firstResponder undoManager];
            if ([action isEqual:@"edit.undo"]) [manager undo]; else [manager redo];
        } else {
            [NSApp sendAction:NSSelectorFromString(selectors[action]) to:nil from:item];
        }
        return;
    }
    [self perform:action value:nil];
}
- (void)perform:(NSString *)action value:(NSString *)value {
    if (action.length) TTEnqueue(self, action, value, nil, self.editor.selectedRange, 0);
}
- (void)clicked:(NSControl *)control {
    [self perform:control.identifier value:control.tag ? [@(control.tag) stringValue] : nil];
}
- (void)sectionClicked:(NSPopUpButton *)sender { [self perform:@"section" value:sender.titleOfSelectedItem]; }
- (void)layoutClicked:(NSSegmentedControl *)sender {
    [self perform:@[@"view.code", @"view.split", @"view.preview"][sender.selectedSegment] value:nil];
}
- (void)panelClicked:(NSSegmentedControl *)sender {
    [self perform:@[@"view.problems", @"view.terminal", @"view.activity"][sender.selectedSegment] value:nil];
}
- (BOOL)windowShouldClose:(NSWindow *)window { [self perform:@"window.close" value:nil]; return NO; }
- (void)windowDidBecomeKey:(NSNotification *)note {
    if (self.menuCommands) [self installMenus:self.menuCommands];
    [self perform:@"active" value:nil];
}
- (void)windowDidResignKey:(NSNotification *)note { [self perform:@"inactive" value:nil]; }
- (void)windowDidResize:(NSNotification *)note { [self arrange]; }
- (void)close {
    [self.viewer close];
    TTStopTasks(self);
    self.window.delegate = nil;
    for (NSTimer *timer in self.timers.allValues) [timer invalidate];
    [self.timers removeAllObjects];
    [self.window close];
}
- (void)arrange {
    if (self.arranging || !self.chrome) return;
    self.arranging = YES;
    CGFloat width = NSWidth(self.window.contentView.bounds), height = NSHeight(self.window.contentView.bounds);
    BOOL empty = ![self.chrome[@"tabs"] count];
    BOOL sidebar = [self.chrome[@"sidebar"] boolValue];
    BOOL panel = [self.chrome[@"panel"] length] > 0;
    BOOL full = panel && [self.chrome[@"maximized"] boolValue];
    BOOL asset = [@[@"Image", @"PDF"] containsObject:self.language ?: @""];
    BOOL code = !empty && !asset && !full && (self.comparing || ![self.chrome[@"layout"] isEqual:@"Preview"]);
    BOOL preview = !self.viewer.detached && !empty && !full && !self.comparing && (asset || ![self.chrome[@"layout"] isEqual:@"Code"]);
    self.toolbar.frame = rect(0, height - 42, width, 42);
    CGFloat x = 10;
    NSArray *buttons = self.toolbar.subviews;
    for (NSUInteger i = 0; i < buttons.count; i++) {
        NSControl *b = buttons[i];
        CGFloat size = b == self.layouts ? 188 : [b.identifier isEqual:@"application.command_palette"] ? 94 : 32;
        if (b == self.layouts) x = MAX(x + 10, round((width - 188) / 2) - 30);
        if (b == self.panelButton) x = MAX(x + 10, width - 288);
        BOOL show = !([b.identifier isEqual:@"view.git"] && width < 740);
        visibility(b, show, rect(x, 7, size, 28));
        if (show) x += size + 4;
    }
    visibility(self.tabs, !empty, rect(0, height - 75, width, 32));
    CGFloat h = MAX(1, height - (empty ? 70 : 103));
    self.workspace.frame = rect(0, 26, width, h);
    self.status.frame = rect(12, 4, width - 295, 18);
    self.info.frame = rect(width - 288, 4, 276, 18);
    CGFloat side = sidebar ? MIN(width - 330, self.sidebarWidth) : 0;
    visibility(self.rail, sidebar, rect(0, 0, side, h));
    if (sidebar) {
        self.sections.frame = rect(7, h - 30, side - 14, 26);
        [self.list layout:rect(0, 0, side, h - 31)];
    }
    visibility(self.vertical, sidebar, rect(side, 0, 5, h));
    CGFloat left = sidebar ? side + 5 : 0;
    CGFloat body = width - left;
    CGFloat ph = full ? h : MIN(h - 95, self.panelHeight);
    visibility(self.bottom, panel, rect(left, 0, body, ph));
    if (panel) {
        self.panels.frame = rect(7, ph - 30, MIN(246, body - 80), 26);
        for (NSView *b in self.bottom.subviews) if ([b isKindOfClass:NSButton.class])
            b.frame = rect(body - ([b.identifier isEqual:@"view.panel"] ? 36 : 70), ph - 30, 31, 26);
        [self.events layout:rect(0, 0, body, ph - 32)];
    }
    visibility(self.horizontal, panel && !full, rect(left, ph, body, 5));
    CGFloat y = panel ? ph + 5 : 0;
    CGFloat content = h - y;
    CGFloat docWidth = code && preview ? round((body - 5) * self.splitFraction) : (code ? body : 0);
    BOOL find = self.findBar && !self.findBar.hidden;
    CGFloat findHeight = find ? (self.replaceField.hidden ? 35 : 66) : 0;
    if (find) { self.findBar.frame = rect(left, h - findHeight, body, findHeight); [self layoutSearch]; }
    content -= findHeight;
    visibility(self.documents, code, rect(left, y, docWidth, content));
    CGFloat old = self.comparing ? round(docWidth * self.diffFraction) : 0;
    visibility(self.oldSource, self.comparing, rect(0, 0, old - 1, content));
    self.source.frame = rect(old, 0, docWidth - old, content);
    visibility(self.dismissDiff, self.comparing, rect(old - 38, content - 35, 30, 26));
    visibility(self.split, code && preview, rect(left + docWidth, y, 5, content));
    CGFloat px = left + (code ? docWidth + 5 : 0);
    visibility(self.preview, preview, rect(px, y, width - px, content));
    if (preview) [self.viewer layout];
    self.placeholder.frame = rect(0, content / 2 - 10, width - px, 22);
    visibility(self.landing, empty && !full, rect(left, y, body, content));
    self.welcome.frame = rect(0, content / 2 + 70, body, 42);
    NSInteger index = 0;
    for (NSView *v in self.landing.subviews) if (v != self.welcome)
        v.frame = rect((body - 224) / 2, content / 2 + 18 - 37 * index++, 224, 32);
    if (preview && self.traces < 128 && getenv("TIPTOPTYP_UI_TRACE")) {
        NSString *bounds = NSStringFromRect([self.preview convertRect:self.preview.bounds toView:nil]);
        if (![bounds isEqual:self.lastBounds]) {
            fprintf(stderr, "ui.preview.bounds window=%lu native=%s scale=%.2f\n", (unsigned long)self.identifier,
                    bounds.UTF8String, self.window.backingScaleFactor);
            self.lastBounds = bounds;
            self.traces++;
        }
    }
    [self.window invalidateCursorRectsForView:self.vertical];
    self.arranging = NO;
}
- (void)refreshTabs {
    for (NSView *v in self.tabStrip.subviews.copy) [v removeFromSuperview];
    CGFloat x = 7;
    NSUInteger index = 0;
    NSRect reveal = NSZeroRect;
    for (NSDictionary *tab in self.chrome[@"tabs"]) {
        NSString *name = [NSString stringWithFormat:@"%@%@%@", [tab[@"pinned"] boolValue] ? @"◆ " : @"",
                          tab[@"name"], [tab[@"dirty"] boolValue] ? @" •" : @""];
        BOOL selected = [self.chrome[@"active"] unsignedIntegerValue] == index++;
        NSButton *b = [self button:@"tabs.select" title:name icon:nil parent:self.tabStrip];
        b.tag = [tab[@"owner"] integerValue];
        b.toolTip = tab[@"path"];
        b.bordered = selected;
        b.font = [NSFont systemFontOfSize:12 weight:selected ? NSFontWeightSemibold : NSFontWeightRegular];
        CGFloat width = MIN(206, MAX(62, b.fittingSize.width + 12));
        b.frame = rect(x, 2, width, 28);
        NSButton *close = [self button:@"tabs.close" title:@"Close" icon:@"xmark" parent:self.tabStrip];
        close.tag = b.tag;
        close.bordered = NO;
        close.frame = rect(x + width, 4, 23, 24);
        if (selected) reveal = NSUnionRect(b.frame, close.frame);
        x += width + 30;
    }
    self.tabStrip.frame = rect(0, 0, x, 32);
    if (!NSIsEmptyRect(reveal)) [self.tabStrip scrollRectToVisible:reveal];
}
- (void)applyChrome:(TTDict)data {
    BOOL refresh = ![self.chrome[@"tabs"] isEqual:data[@"tabs"]] || ![self.chrome[@"active"] isEqual:data[@"active"]];
    self.chrome = data;
    NSArray *tabs = data[@"tabs"];
    TTDict d = tabs.count ? tabs[[data[@"active"] unsignedIntegerValue]] : nil;
    NSString *root = [data[@"root"] lastPathComponent];
    self.window.title = [NSString stringWithFormat:@"%@%@tiptoptyp", d ? [d[@"name"] stringByAppendingString:@"   —   "] : @"",
                         root.length ? [root stringByAppendingString:@"   ·   "] : @""];
    self.window.documentEdited = [d[@"dirty"] boolValue];
    self.info.stringValue = data[@"info"];
    self.status.stringValue = data[@"status"];
    self.status.toolTip = data[@"status"];
    self.layouts.selectedSegment = [@[@"Code", @"Split", @"Preview"] indexOfObject:data[@"layout"]];
    self.panels.selectedSegment = [data[@"panel"] length] ? (NSInteger)[@[@"Problems", @"Terminal", @"Activity"] indexOfObject:data[@"panel"]] : -1;
    [self.sections selectItemWithTitle:data[@"explorer"]];
    self.playButton.image = [NSImage imageWithSystemSymbolName:[data[@"paused"] boolValue] ? @"play" : @"pause" accessibilityDescription:nil];
    self.sidebarButton.contentTintColor = [data[@"sidebar"] boolValue] ? NSColor.controlAccentColor : nil;
    self.panelButton.contentTintColor = [data[@"panel"] length] ? NSColor.controlAccentColor : nil;
    [self arrange];
    if (refresh) [self refreshTabs];
}
- (NSString *)handle:(NSString *)op data:(id)data body:(NSString *)body {
    if ([@[@"image", @"pdf", @"web", @"print"] containsObject:op] || [op hasPrefix:@"preview"]) {
        if (!self.viewer) self.viewer = [[TTViewer alloc] initWithHost:self];
        return [self.viewer handle:op data:data body:body];
    }
    if ([op hasPrefix:@"find"]) return [self search:op data:data body:body];
    if ([op isEqual:@"capture"]) {
        NSString *dir = [NSFileManager.defaultManager currentDirectoryPath];
        for (NSString *part in @[@".tiptoptyp", @"screenshots", @"blood"]) {
            dir = [dir stringByAppendingPathComponent:part];
            struct stat st;
            if (mkdir(dir.fileSystemRepresentation, 0700) && errno != EEXIST) return @"";
            if (lstat(dir.fileSystemRepresentation, &st) || !S_ISDIR(st.st_mode) || st.st_uid != getuid()) return @"";
        }
        NSString *name = [NSString stringWithFormat:@"%@.png", NSUUID.UUID.UUIDString];
        NSString *file = [dir stringByAppendingPathComponent:name];
        NSView *v = self.window.contentView;
        [v layoutSubtreeIfNeeded];
        [v displayIfNeeded];
        NSBitmapImageRep *rep = [v bitmapImageRepForCachingDisplayInRect:v.bounds];
        [v.effectiveAppearance performAsCurrentDrawingAppearance:^{ [v cacheDisplayInRect:v.bounds toBitmapImageRep:rep]; }];
        NSData *png = [rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
        if (!png || ![png writeToFile:file options:NSDataWritingWithoutOverwriting error:nil]) return @"";
        chmod(file.fileSystemRepresentation, 0600);
        return file;
    }
    if ([op isEqual:@"chrome"]) [self applyChrome:data];
    else if ([op isEqual:@"info"]) self.info.stringValue = body;
    else if ([op isEqual:@"menus"]) [self installMenus:data];
    else if ([op isEqual:@"prefs"]) { self.prefs = data; [self.viewer applyAppearance]; [self configureEditor]; [self refreshEditor]; }
    else if ([op isEqual:@"explorer"] || [op isEqual:@"events"]) {
        TTList *list = [op isEqual:@"events"] ? self.events : self.list;
        list.rows = data;
        [list filter];
    } else if ([op isEqual:@"resetSearch"]) {
        self.list.search.stringValue = @"";
        self.events.search.stringValue = @"";
    } else if ([op isEqual:@"searchExplorer"]) {
        [self.window makeFirstResponder:self.list.search];
        [self.list.search selectText:nil];
    } else if ([op isEqual:@"minimize"]) [self.window miniaturize:nil];
    else if ([op isEqual:@"fullscreen"]) [self.window toggleFullScreen:nil];
    else if ([op isEqual:@"menu"]) {
        NSMenu *menu = [NSApp.mainMenu itemWithTitle:body].submenu;
        [menu popUpMenuPositioningItem:nil atLocation:NSMakePoint(10, 0) inView:self.toolbar];
    } else return [self edit:op data:data body:body];
    return @"";
}
@end
