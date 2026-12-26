#import "host.h"

@class TTSection;
@interface TTSectionGrip : NSView
@property (weak) TTSection *section;
@property CGFloat start, original;
@end

@interface TTSection : NSObject <NSWindowDelegate>
@property (weak) TTWindow *host;
@property NSString *name;
@property TTList *list;
@property NSButton *label, *pop;
@property TTSectionGrip *grip;
@property NSPanel *child;
@property CGFloat weight;
@property BOOL expanded;
@end

@interface TTSectionButton : NSButton
@property (weak) TTSection *section;
@end
@implementation TTSectionButton
- (BOOL)acceptsFirstResponder { return YES; }
- (void)keyDown:(NSEvent *)e {
    if (e.keyCode == 36 || e.keyCode == 76) { [self performClick:nil]; return; }
    if (e.keyCode == 48 && self.section.expanded) { [self.window makeFirstResponder:self.section.list.table]; return; }
    [super keyDown:e];
}
@end

@implementation TTSectionGrip
- (void)drawRect:(NSRect)dirty {
    [(self.section.host.colors[@"border"] ?: NSColor.separatorColor) setFill];
    NSRectFill(NSMakeRect(0, 2, NSWidth(self.bounds), 1));
    if (self.section.expanded) {
        NSRectFill(NSMakeRect(NSMidX(self.bounds)-9, 0, 18, 1));
        NSRectFill(NSMakeRect(NSMidX(self.bounds)-9, 4, 18, 1));
    }
}
- (void)resetCursorRects { if (self.section.expanded) [self addCursorRect:self.bounds cursor:NSCursor.resizeUpDownCursor]; }
- (void)mouseDown:(NSEvent *)e {
    self.start = e.locationInWindow.y;
    self.original = NSHeight(self.section.list.view.frame);
}
- (void)mouseDragged:(NSEvent *)e {
    if (!self.section.expanded || self.section.child) return;
    CGFloat total = 0, weights = 0;
    for (TTSection *s in self.section.host.shelves) if (s.expanded && !s.child) {
        total += NSHeight(s.list.view.frame);
        if (s != self.section) weights += s.weight;
    }
    CGFloat height = MAX(22, MIN(total - 44, self.original + self.start - e.locationInWindow.y));
    if (weights && total > height) self.section.weight = MAX(0.05, MIN(40, weights * height / (total-height)));
    [self.section.host arrange];
}
@end

@implementation TTSection
- (void)toggle:(id)sender {
    if (self.child) { TTPresent(self.child); return; }
    self.expanded = !self.expanded;
    [self.host arrange];
    if (self.expanded) [self.host perform:@"section" value:self.name];
}
- (void)dock {
    if (!self.child) return;
    self.child.delegate = nil;
    [self.child close];
    self.child = nil;
    [self.host.rail addSubview:self.list.view];
    self.expanded = YES;
    [self.host arrange];
}
- (void)detach:(id)sender {
    if (self.child) { [self dock]; return; }
    self.child = [[NSPanel alloc] initWithContentRect:NSMakeRect(0,0,360,480)
        styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable|NSWindowStyleMaskResizable|NSWindowStyleMaskUtilityWindow
        backing:NSBackingStoreBuffered defer:NO];
    self.child.releasedWhenClosed = NO;
    self.child.delegate = self;
    self.child.title = self.name;
    self.child.appearance = self.host.window.appearance;
    self.child.minSize = NSMakeSize(200,150);
    [self.child.contentView addSubview:self.list.view];
    [self.list layout:self.child.contentView.bounds];
    self.list.view.hidden = NO;
    [self.child center];
    TTPresent(self.child);
    [self.host arrange];
}
- (void)windowDidResize:(NSNotification *)n { [self.list layout:self.child.contentView.bounds]; }
- (BOOL)windowShouldClose:(NSWindow *)window { [self dock]; return NO; }
@end

@implementation TTWindow (Sidebar)
- (void)buildSidebar {
    self.rail = [NSView new];
    [self.workspace addSubview:self.rail];
    self.folderName = TTButton(@"Workspace",nil,self,@selector(clicked:));
    self.folderName.identifier = @"file.recent";
    self.folderName.bordered = NO;
    [self.rail addSubview:self.folderName];
    self.refreshButton = TTButton(@"Refresh workspace", @"arrow.clockwise",self,@selector(clicked:));
    self.refreshButton.identifier = @"workspace.refresh";
    self.refreshButton.bordered = NO;
    [self.rail addSubview:self.refreshButton];
    NSMutableArray *sections = [NSMutableArray array];
    for (NSString *name in @[@"Files", @"Git", @"Contents", @"Subfiles", @"Symbols", @"Packages", @"Labels", @"References", @"Draw symbol", @"Undo History"]) {
        TTSection *s = [TTSection new];
        s.host = self;
        s.name = name;
        s.weight = 1;
        s.expanded = sections.count < 3;
        TTSectionButton *label = [TTSectionButton new];
        label.section = s;
        label.title = name;
        label.target = s;
        label.action = @selector(toggle:);
        [label setAccessibilityLabel:name];
        s.label = label;
        s.label.bordered = NO;
        s.label.alignment = NSTextAlignmentLeft;
        [self.rail addSubview:s.label];
        s.pop = TTButton(@"Open section in a separate window", @"square.on.square",s,@selector(detach:));
        s.pop.bordered = NO;
        [self.rail addSubview:s.pop];
        s.list = [[TTList alloc] initWithTitle:[name isEqual:@"Files"] ? @"Search Explorer" : [@"Search " stringByAppendingString:name]];
        s.list.host = self;
        s.list.compact = YES;
        s.list.action = @"explore";
        s.list.search.hidden = YES;
        s.list.table.rowHeight = 18;
        s.list.table.intercellSpacing = NSMakeSize(1,1);
        s.list.table.selectionHighlightStyle = NSTableViewSelectionHighlightStyleRegular;
        [self.rail addSubview:s.list.view];
        if (!sections.count) self.list = s.list;
        s.grip = [TTSectionGrip new];
        s.grip.section = s;
        [self.rail addSubview:s.grip];
        [sections addObject:s];
    }
    self.shelves = sections;
}
- (NSView *)shelfHeader:(NSUInteger)index {
    if (index >= self.shelves.count) return nil;
    return ((TTSection *)self.shelves[index]).label;
}
- (NSString *)shelfName:(NSView *)view {
    NSUInteger i = 0;
    for (TTSection *s in self.shelves) {
        if (view == s.label || view == s.pop || [view isDescendantOf:s.list.view])
            return [NSString stringWithFormat:@"rail.%lu",(unsigned long)i];
        i++;
    }
    return @"rail.0";
}
- (void)showSection:(NSString *)name {
    for (TTSection *s in self.shelves) if ([s.name isEqual:name]) {
        s.expanded = YES;
        if (s.child) TTPresent(s.child);
        break;
    }
    [self arrange];
}
- (void)updateSections:(TTDict)values {
    for (TTSection *s in self.shelves) {
        NSArray *rows = values[s.name];
        if (!rows || [s.list.rows isEqual:rows]) continue;
        s.list.rows = rows;
        [s.list filter];
    }
}
- (void)closeSections {
    for (TTSection *s in self.shelves) {
        s.child.delegate = nil;
        [s.child close];
        s.child = nil;
    }
}
- (void)layoutSidebar {
    CGFloat y = NSHeight(self.rail.frame), width = NSWidth(self.rail.frame);
    CGFloat space = MIN(20,MAX(14,floor((y-32) / (self.shelves.count+3))));
    CGFloat total = 0;
    for (TTSection *s in self.shelves) if (s.expanded && !s.child) total += s.weight;
    CGFloat flexible = MAX(0,y - 28 - self.shelves.count * space);
    self.folderName.frame = NSMakeRect(5,y-26,width-36,24);
    self.folderName.font = [NSFont systemFontOfSize:12];
    self.folderName.contentTintColor = self.colors[@"muted"];
    self.refreshButton.frame = NSMakeRect(width-29,y-24,23,21);
    self.refreshButton.contentTintColor = self.colors[@"foreground"];
    y -= 28;
    for (TTSection *s in self.shelves) {
        BOOL active = s.expanded && !s.child;
        s.grip.frame = NSMakeRect(8,y-3,width-16,5);
        s.grip.needsDisplay = YES;
        y -= space;
        s.label.frame = NSMakeRect(10,y+1,width-34,space-2);
        s.pop.frame = NSMakeRect(width-24,y+2,16,space-4);
        s.pop.imageScaling = NSImageScaleProportionallyDown;
        s.pop.contentTintColor = [self.colors[@"muted"] colorWithAlphaComponent:0.7];
        NSString *title = [NSString stringWithFormat:@"%@  %@", active ? @"▾" : @"▸", s.name];
        s.label.attributedTitle = [[NSAttributedString alloc] initWithString:title attributes:@{
            NSFontAttributeName:[NSFont systemFontOfSize:12.5],NSForegroundColorAttributeName:self.colors[@"foreground"] ?: NSColor.labelColor}];
        if (s.child) continue;
        s.list.view.hidden = !active;
        if (!active) continue;
        CGFloat size = total > 0 ? round(flexible * s.weight / total) : 0;
        total -= s.weight;
        flexible -= size;
        y -= size;
        [s.list layout:NSMakeRect(7,y+2,width-14,MAX(0,size-2))];
    }
}
@end
