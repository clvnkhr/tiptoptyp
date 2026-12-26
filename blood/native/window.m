#import "host.h"
#import <sys/stat.h>
#import <unistd.h>

@interface TTGrip : NSView
@property (weak) TTWindow *host;
@property NSInteger axis;
@end
@implementation TTGrip
- (void)drawRect:(NSRect)rect {
    [(self.host.colors[@"border"] ?: NSColor.separatorColor) setFill];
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
    _sidebarWidth = 227;
    _splitFraction = 0.52;
    _diffFraction = 0.5;
    _panelHeight = 210;
    NSRect available = NSScreen.mainScreen.visibleFrame;
    _window = [[TTWorkspaceWindow alloc] initWithContentRect:NSMakeRect(0, 0, MIN(1512, NSWidth(available)), MIN(887, NSHeight(available)))
        styleMask:NSWindowStyleMaskFullSizeContentView | NSWindowStyleMaskTitled | NSWindowStyleMaskClosable | NSWindowStyleMaskResizable | NSWindowStyleMaskMiniaturizable
        backing:NSBackingStoreBuffered defer:NO];
    ((TTWorkspaceWindow *)_window).host = self;
    _window.title = @"tiptoptyp";
    _window.minSize = NSMakeSize(640, 420);
    _window.releasedWhenClosed = NO;
    [_window center];
    if (identifier > 1) [_window cascadeTopLeftFromPoint:NSMakePoint(NSMinX(NSApp.keyWindow.frame) + 20, NSMaxY(NSApp.keyWindow.frame) - 20)];
    _window.contentView = [[NSView alloc] initWithFrame:_window.contentView.bounds];
    NSView *root = _window.contentView;
    root.wantsLayer = YES;
    [self buildTitleBar];
    _workspace = [NSView new];
    [root addSubview:_workspace];
    [self buildSidebar];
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
    for (NSView *region in @[_toolbar, _workspace, _rail, _documents, _preview, _bottom]) region.clipsToBounds = YES;
    _window.delegate = self;
    return self;
}
- (void)installMenus:(NSArray *)commands {
    self.menuCommands = commands;
    if (NSApp.mainWindow && NSApp.mainWindow != self.window && NSApp.keyWindow != self.settingsWindow &&
            NSApp.keyWindow != self.window && self.window.visible) return;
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
    NSWindow *key = TTFocusedWindow();
    if (key && self.terminal && key.firstResponder == self.terminal && [self.terminal command:action]) return;
    if (key && key == self.settingsWindow && !selectors[action]) {
        if ([action isEqual:@"file.close_tab"]) { [key performClose:nil]; return; }
        if (![action isEqual:@"application.settings"] && ![action isEqual:@"application.shortcuts"] &&
            ![action hasPrefix:@"view.scale"] && ![action isEqual:@"developer.capture_ui"]) return;
    }
    BOOL history = [action isEqual:@"edit.undo"] || [action isEqual:@"edit.redo"];
    if (selectors[action] && (!history || key.firstResponder != self.editor)) {
        if (history && [key.firstResponder isKindOfClass:NSTextView.class]) {
            NSUndoManager *manager = [key.firstResponder undoManager];
            if ([action isEqual:@"edit.undo"]) [manager undo]; else [manager redo];
        } else {
            SEL selector = NSSelectorFromString(selectors[action]);
            if (TTIsolated()) [key.firstResponder tryToPerform:selector with:item];
            else [NSApp sendAction:selector to:nil from:item];
        }
        return;
    }
    [self perform:action value:nil];
}
- (void)perform:(NSString *)action value:(NSString *)value {
    if (action.length) TTEnqueue(self, action, value, nil, self.editor.selectedRange, 0);
}
- (void)clicked:(NSControl *)control {
    if ([control.identifier isEqual:@"view.layout"] || [control.identifier isEqual:@"build.options"]) { [self titleMenu:control.identifier]; return; }
    [self perform:control.identifier value:control.tag ? [@(control.tag) stringValue] : nil];
}
- (void)panelClicked:(NSSegmentedControl *)sender {
    [self perform:@[@"view.problems", @"view.terminal", @"view.activity"][sender.selectedSegment] value:nil];
}
- (BOOL)windowShouldClose:(NSWindow *)window { [self perform:@"window.close" value:nil]; return NO; }
- (void)windowDidBecomeKey:(NSNotification *)note {
    if (self.menuCommands) [self installMenus:self.menuCommands];
    if (getenv("TIPTOPTYP_UI_TRACE") && self.traces++ < 128)
        fprintf(stderr,"ui.window.key window=%lu\n",(unsigned long)self.identifier);
    [self perform:@"active" value:nil];
}
- (void)windowDidResignKey:(NSNotification *)note { [self perform:@"inactive" value:nil]; }
- (void)windowDidChangeBackingProperties:(NSNotification *)note { if (self.colors) [self applyBackground]; }
- (void)windowDidEnterFullScreen:(NSNotification *)n { [self applyBackground]; }
- (void)windowDidExitFullScreen:(NSNotification *)n { [self applyBackground]; }
- (void)windowDidResize:(NSNotification *)note { [self arrange]; if (self.owner) [self perform:@"viewport" value:nil]; }
- (void)close {
    [self removeBlur];
    [self.viewer close];
    [self closeSections];
    [self closeSettings];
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
    NSResponder *focus = self.window.firstResponder;
    BOOL restoreEditor = !panel && [focus isKindOfClass:NSView.class] && [(NSView *)focus isDescendantOf:self.bottom];
    BOOL full = panel && [self.chrome[@"maximized"] boolValue];
    if (full) sidebar = NO;
    BOOL asset = [@[@"Image", @"PDF"] containsObject:self.language ?: @""];
    BOOL code = !empty && !asset && !full && (self.comparing || ![self.chrome[@"layout"] isEqual:@"Preview"]);
    BOOL preview = !self.viewer.detached && !empty && !full && !self.comparing && (asset || ![self.chrome[@"layout"] isEqual:@"Code"]);
    CGFloat top = [self layoutTitleBar:CGSizeMake(width,height)];
    CGFloat h = MAX(1, height - top - 23);
    self.workspace.frame = rect(0, 23, width, h);
    CGFloat lead = self.mode.hidden || !self.mode ? 0 : self.mode.alignment == NSTextAlignmentLeft ? MAX(80,width-438) : 78;
    self.mode.frame = rect(6,2,lead-5,19);
    self.status.frame = rect(12+lead, 2, MAX(35, width - 360 - lead), 18);
    self.info.frame = rect(MAX(55,width - 348),2,338,18);
    CGFloat side = sidebar ? MIN(width - 330, self.sidebarWidth) : 0;
    visibility(self.rail, sidebar, rect(0, 0, side, h));
    if (sidebar) [self layoutSidebar];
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
    [self layoutTerminal:[self.chrome[@"panel"] isEqual:@"Terminal"]];
    visibility(self.horizontal, panel && !full, rect(left, ph, body, 5));
    CGFloat y = panel ? ph + 5 : 0;
    CGFloat content = h - y;
    CGFloat docWidth = code && preview ? round((body - 5) * self.splitFraction) - 3 : (code ? body : 0);
    BOOL find = self.findBar && !self.findBar.hidden;
    CGFloat findHeight = find ? (self.replaceField.hidden ? 35 : 66) : 0;
    if (find) { self.findBar.frame = rect(left, h - findHeight, body, findHeight); [self layoutSearch]; }
    content -= findHeight;
    visibility(self.documents, code, rect(left, y, docWidth, content));
    CGFloat old = self.comparing ? round(docWidth * self.diffFraction) : 0;
    visibility(self.oldSource, self.comparing, rect(0, 0, old - 1, content));
    CGFloat gutter = self.gutter.hidden ? 0 : MAX(36,round(self.editor.font.pointSize*2.35));
    self.gutter.frame = rect(old,0,gutter,content);
    self.source.frame = rect(old+gutter, 0, docWidth - old - gutter, content);
    self.context.frame = rect(old+gutter,content-20,docWidth-old-gutter,20);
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
    if (restoreEditor) [self.window makeFirstResponder:code ? self.editor : preview ? self.viewer.focusView : nil];
    [self.window invalidateCursorRectsForView:self.vertical];
    self.arranging = NO;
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
    [self showMode:data[@"vim"]];
    NSString *message = data[@"status"];
    BOOL ready = [message containsString:@"Connected"] || [message containsString:@"up to date"];
    BOOL bad = [message localizedCaseInsensitiveContainsString:@"fail"] || [message localizedCaseInsensitiveContainsString:@"error"];
    self.status.stringValue = [NSString stringWithFormat:@"%@   %@",bad ? @"!" : @"✓", ready ? @"Preview ready" : message];
    self.status.textColor = self.colors[bad ? @"error" : @"success"] ?: NSColor.labelColor;
    self.status.toolTip = data[@"status"];
    self.panels.selectedSegment = [data[@"panel"] length] ? (NSInteger)[@[@"Problems", @"Terminal", @"Activity"] indexOfObject:data[@"panel"]] : -1;
    self.folderName.title = root.length ? root : @"Open workspace…";
    self.folderName.toolTip = data[@"root"];
    self.playButton.image = [NSImage imageWithSystemSymbolName:[data[@"paused"] boolValue] ? @"play.fill" : @"pause.fill" accessibilityDescription:nil];
    [self arrange];
    if (refresh) [self refreshTabs];
}
- (NSString *)handle:(NSString *)op data:(id)data body:(NSString *)body {
    if ([@[@"image", @"pdf", @"web", @"print"] containsObject:op] || [op hasPrefix:@"preview"]) {
        if (!self.viewer) self.viewer = [[TTViewer alloc] initWithHost:self];
        return [self.viewer handle:op data:data body:body];
    }
    if ([op isEqual:@"terminalWord"]) {
        if (self.terminal && self.window.firstResponder == self.terminal)
            TTEnqueue(self,@"terminal.key",nil,nil,NSMakeRange('w',8),self.terminal.token);
        return @"";
    }
    if ([op isEqual:@"shellPlan"]) return [self shellPlan:body];
    if ([op isEqual:@"terminalHeader"]) { [self terminalHeader:data]; return @""; }
    if ([op isEqual:@"vimPane"]) return self.vimPane;
    if ([op isEqual:@"vimScroll"]) return [self vimScroll:body];
    if ([op isEqual:@"vimFocus"]) { [self vimFocus:body]; return @""; }
    if ([op isEqual:@"form"]) return [self form:data];
    if ([op hasPrefix:@"settings"]) return [self settingsCommand:op data:data];
    if ([op isEqual:@"openPath"]) { [self perform:@"open" value:body]; return @""; }
    if ([op isEqual:@"command"]) { [self perform:body value:nil]; return @""; }
    if ([op isEqual:@"section"]) { [self showSection:body]; return @""; }
    if ([op isEqual:@"shelves"]) { [self updateSections:data]; return @""; }
    if ([op isEqual:@"palette"]) { [self applyPalette:data]; return @""; }
    if ([op isEqual:@"appearance"]) return [[NSApp.effectiveAppearance bestMatchFromAppearancesWithNames:@[NSAppearanceNameDarkAqua,NSAppearanceNameAqua]] isEqual:NSAppearanceNameDarkAqua] ? @"Dark" : @"Light";
    if ([op isEqual:@"importTheme"]) return [self importTheme:body];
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
        BOOL settings = [body hasPrefix:@"settings"] || (!body.length && self.settingsWindow.keyWindow);
        NSView *v = [body isEqual:@"panel"] ? TTFocusedWindow().contentView : settings ? self.settingsWindow.contentView : self.window.contentView;
        if (!v || (!TTIsolated() && !v.window.visible)) return @"";
        [v layoutSubtreeIfNeeded];
        if (getenv("TIPTOPTYP_UI_TRACE")) {
            fprintf(stderr, "ui.capture.chrome bar=%s sidebar=%s hidden=%d/%d\n",
                NSStringFromRect(self.toolbar.frame).UTF8String, NSStringFromRect(self.rail.frame).UTF8String,
                self.toolbar.isHiddenOrHasHiddenAncestor,self.rail.isHiddenOrHasHiddenAncestor);
            fprintf(stderr, "ui.capture.visible bar=%s sidebar=%s rows=%ld\n", NSStringFromRect(self.toolbar.visibleRect).UTF8String,
                NSStringFromRect(self.rail.visibleRect).UTF8String,(long)self.list.table.numberOfRows);
        }
        self.toolbar.needsDisplay = self.rail.needsDisplay = YES;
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
        self.list.search.hidden = NO;
        [self showSection:@"Files"];
        if (self.window.visible && NSApp.active && !self.window.keyWindow) [self.window makeKeyWindow];
        [self.window makeFirstResponder:self.list.search];
        [self.list.search selectText:nil];
        if (getenv("TIPTOPTYP_UI_TRACE") && self.traces++ < 128)
            fprintf(stderr,"ui.explorer.search key=%d focused=%d\n",self.window.keyWindow,self.list.search.currentEditor != nil);
        [self.list filter];
    } else if (!TTIsolated() && [op isEqual:@"minimize"]) [self.window miniaturize:nil];
    else if (!TTIsolated() && [op isEqual:@"fullscreen"]) [self.window toggleFullScreen:nil];
    else if (!TTIsolated() && [op isEqual:@"menu"]) {
        NSMenu *menu = [NSApp.mainMenu itemWithTitle:body].submenu;
        [menu popUpMenuPositioningItem:nil atLocation:NSMakePoint(10, 0) inView:self.toolbar];
    } else return [self edit:op data:data body:body];
    return @"";
}
@end
