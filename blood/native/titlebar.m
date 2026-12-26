#import "host.h"
#import <QuartzCore/QuartzCore.h>

// Blood UI publishes exact logical hit rectangles after layout. These
// transparent proxies supply macOS tooltips, accessibility actions and
// programmatic activation without duplicating painting or layout.
@interface TTControlProxy : NSButton
@property NSString *key;
@property NSUInteger owner;
@end
@implementation TTControlProxy
- (void)drawRect:(NSRect)dirty {}
- (void)performClick:(id)sender { [self sendAction:self.action to:self.target]; }
@end

@implementation TTControlView {
    NSTrackingArea *_tracking;
    TTControlProxy *_hovered, *_dragged;
    NSPoint _start;
    BOOL _moving;
    NSArray *_signature;
    NSSize _reported;
    NSUInteger _revision, _published;
}
- (instancetype)initWithHost:(TTWindow *)host surface:(NSUInteger)surface {
    if (!(self = [super init])) return nil;
    self.host = host;
    self.surface = surface;
    self.clipsToBounds = YES;
    return self;
}
- (void)refresh:(NSArray *)keys {
    if (self.hidden || NSWidth(self.frame) < 10 || NSHeight(self.frame) < 10) return;
    BOOL full = self.window.styleMask & NSWindowStyleMaskFullScreen;
    NSArray *signature = @[@(NSWidth(self.frame)),@(NSHeight(self.frame)),@(full),keys];
    if ([_signature isEqual:signature]) return;
    _signature = signature;
    _revision++;
    TTEnqueue(self.host,[NSString stringWithFormat:@"ui.draw.%lu",self.surface],full ? @"full" : nil,nil,
              NSMakeRange(NSWidth(self.bounds),NSHeight(self.bounds)),_revision);
}
- (void)publish:(TTDict)data {
    if (_revision != [data[@"revision"] unsignedIntegerValue]) return;
    _published = _revision;
    _dragged = _hovered = nil;
    _moving = NO;
    for (NSView *view in self.subviews.copy) [view removeFromSuperview];
    BOOL changed = !NSEqualSizes(_reported,self.bounds.size);
    _reported = self.bounds.size;
    for (TTDict region in data[@"boxes"]) {
        TTControlProxy *b = [TTControlProxy new];
        b.frame = NSMakeRect([region[@"x"] doubleValue],[region[@"y"] doubleValue],[region[@"width"] doubleValue],[region[@"height"] doubleValue]);
        b.identifier = region[@"key"];
        b.owner = [region[@"owner"] unsignedIntegerValue];
        b.key = [b.identifier hasPrefix:@"tabs."] && b.owner ?
            [b.identifier stringByAppendingFormat:@".%lu",b.owner] : b.identifier;
        b.title = b.toolTip = region[@"hint"];
        b.bordered = NO;
        b.target = self;
        b.action = @selector(activate:);
        [b setAccessibilityLabel:b.title];
        [self addSubview:b];
        if (changed && getenv("TIPTOPTYP_UI_TRACE") && self.host.traces < 128 &&
            ([b.identifier isEqual:@"application.command_palette"] || [b.identifier isEqual:@"view.layout"])) {
            fprintf(stderr,"ui.control.%s x=%.1f y=%.1f\n",b.identifier.UTF8String,NSMidX(b.frame),NSMidY(b.frame));
            self.host.traces++;
        }
    }
}
- (void)updateTrackingAreas {
    [super updateTrackingAreas];
    if (_tracking) [self removeTrackingArea:_tracking];
    _tracking = [[NSTrackingArea alloc] initWithRect:NSZeroRect
        options:NSTrackingMouseMoved|NSTrackingMouseEnteredAndExited|NSTrackingInVisibleRect|NSTrackingActiveInKeyWindow
        owner:self userInfo:nil];
    [self addTrackingArea:_tracking];
}
- (NSView *)hitTest:(NSPoint)p { return [super hitTest:p] ? self : nil; }
- (TTControlProxy *)buttonAt:(NSPoint)p {
    for (TTControlProxy *b in self.subviews) if (NSPointInRect(p,b.frame)) return b;
    return nil;
}
- (void)send:(NSString *)mode at:(NSPoint)p {
    if (_published != _revision || self.isHiddenOrHasHiddenAncestor) return;
    TTEnqueue(self.host,[NSString stringWithFormat:@"ui.pointer.%lu",self.surface],mode,nil,
        NSMakeRange(MAX(0,p.x*16),MAX(0,p.y*16)),_published);
}
- (void)activate:(TTControlProxy *)b { [self send:[@"activate:" stringByAppendingString:b.key] at:NSZeroPoint]; }
- (BOOL)pressAt:(NSPoint)p {
    if (![self buttonAt:p]) return NO;
    [self send:@"down" at:p];
    [self send:@"up" at:p];
    return YES;
}
- (void)mouseDown:(NSEvent *)e {
    _start = [self convertPoint:e.locationInWindow fromView:nil];
    _dragged = [self buttonAt:_start];
    _moving = NO;
    if (e.clickCount == 2 && [_dragged.identifier isEqual:@"tabs.select"]) {
        TTEnqueue(self.host,@"tabs.rename",[@(_dragged.owner) stringValue],nil,NSMakeRange(0,0),0);
        _dragged = nil;
        return;
    }
    if (_dragged) [self send:@"down" at:_start];
    else if (self.surface == 2 && !TTIsolated()) [self.window performWindowDragWithEvent:e];
}
- (void)otherMouseDown:(NSEvent *)e {
    TTControlProxy *b = [self buttonAt:[self convertPoint:e.locationInWindow fromView:nil]];
    if (e.buttonNumber == 2 && [b.identifier isEqual:@"tabs.select"])
        [self.host perform:@"tabs.close" value:[@(b.owner) stringValue]];
}
- (void)mouseUp:(NSEvent *)e {
    if (!_dragged) return;
    NSPoint p = [self convertPoint:e.locationInWindow fromView:nil];
    TTControlProxy *other = [self buttonAt:p];
    if (_moving && other.owner && other.owner != _dragged.owner) {
        TTEnqueue(self.host,@"ui.reorder",nil,nil,NSMakeRange(_dragged.owner,other.owner),_published);
    } else if (!_moving) [self send:other == _dragged ? @"up" : @"cancel" at:p];
    _dragged = nil;
    _moving = NO;
}
- (void)mouseMoved:(NSEvent *)e {
    NSPoint p = [self convertPoint:e.locationInWindow fromView:nil];
    TTControlProxy *b = [self buttonAt:p];
    if (_hovered == b) return;
    _hovered = b;
    [self send:b ? @"move" : @"exit" at:p];
}
- (void)mouseDragged:(NSEvent *)e {
    NSPoint p = [self convertPoint:e.locationInWindow fromView:nil];
    if (!_moving && [_dragged.identifier isEqual:@"tabs.select"] && fabs(p.x-_start.x)>5) {
        _moving = YES;
        [self send:@"cancel" at:p];
    }
    [self mouseMoved:e];
}
- (void)mouseExited:(NSEvent *)e { if (_hovered) [self send:@"exit" at:NSZeroPoint]; _hovered = nil; }
- (void)scrollWheel:(NSEvent *)e {
    if (self.surface != 2 || ![self.host.chrome[@"tabs"] count]) return;
    if (e.momentumPhase != NSEventPhaseNone || (e.hasPreciseScrollingDeltas && e.phase != NSEventPhaseBegan)) return;
    CGFloat d = fabs(e.scrollingDeltaX) > fabs(e.scrollingDeltaY) ? e.scrollingDeltaX : e.scrollingDeltaY;
    if (d) [self.host perform:d<0 ? @"tabs.next" : @"tabs.previous" value:nil];
}
- (void)drawRect:(NSRect)r {
    [super drawRect:r];
    if (self.surface == 2) {
        [(self.host.colors[@"border"] ?: NSColor.separatorColor) setFill];
        NSRectFill(NSMakeRect(0,NSHeight(self.bounds)-1,NSWidth(self.bounds),1));
    }
}
@end

@implementation TTWindow (TitleBar)
- (TTControlView *)surface:(NSUInteger)target {
    if (target == 2) return self.toolbar;
    if (target == 3) return self.panelBar;
    if (target == 4) return self.landing;
    if (target == 5) return self.compareBar;
    return nil;
}
- (void)buildTitleBar {
    self.window.titleVisibility = NSWindowTitleHidden;
    self.window.titlebarAppearsTransparent = YES;
    self.window.titlebarSeparatorStyle = NSTitlebarSeparatorStyleNone;
    self.toolbar = [[TTControlView alloc] initWithHost:self surface:2];
    [self.window.contentView addSubview:self.toolbar];
}
- (CGFloat)layoutTitleBar:(CGSize)size {
    CGFloat scale = MAX(0.75,MIN(1.5, ([self.prefs[@"ui_scale_percent"] doubleValue] ?: 100)/100));
    CGFloat height = MAX(30,round(30*scale));
    self.toolbar.frame = NSMakeRect(0,size.height-height,size.width,height);
    [self.toolbar refresh:@[self.chrome[@"tabs"] ?: @[],self.chrome[@"active"] ?: @0,self.chrome[@"paused"] ?: @0,
        self.language ?: @"",@(self.paletteID)]];
    return height;
}
- (void)controlCommand:(TTDict)data {
    NSString *action = data[@"action"];
    if ([action isEqual:@"view.layout"] || [action isEqual:@"build.options"]) {
        [self titleMenu:action];
    } else if ([action hasPrefix:@"terminal."]) {
        TTEnqueue(self,action,data[@"value"],nil,NSMakeRange(0,0),self.terminal.token);
    } else [self perform:action value:data[@"value"]];
}
- (void)titleMenu:(NSString *)name {
    NSMenu *menu = [NSMenu new];
    NSArray *ids = [name isEqual:@"view.layout"] ? @[@"view.explorer",@"view.panel",@"view.code",@"view.split",@"view.preview",@"preview.popout"] :
        @[@"build.compile",@"file.export_pdf",@"file.print_pdf",@"build.toggle_automatic_compilation",@"build.cancel",@"tabs.use_for_preview",@"preview.unpin",@"application.settings"];
    for (NSString *action in ids) {
        for (NSMenuItem *group in NSApp.mainMenu.itemArray) for (NSMenuItem *item in group.submenu.itemArray) {
            if (![item.representedObject isEqual:action]) continue;
            NSMenuItem *copy = item.copy;
            BOOL on = [action isEqual:@"view.explorer"] ? [self.chrome[@"sidebar"] boolValue] :
                [action isEqual:@"view.panel"] ? [self.chrome[@"panel"] length] != 0 :
                [action isEqual:[@"view." stringByAppendingString:[self.chrome[@"layout"] lowercaseString]]];
            copy.state = on;
            [menu addItem:copy];
        }
    }
    if (TTIsolated()) {
        NSMutableArray *items = [NSMutableArray new];
        for (NSMenuItem *item in menu.itemArray)
            [items addObject:@{@"label":item.title,@"value":item.representedObject}];
        NSString *value = TTDialog(@"picker",@{@"title":[name isEqual:@"view.layout"] ? @"Layout" : @"Build",@"items":items},@"");
        if (value.length) [self perform:value value:nil];
        return;
    }
    for (NSView *v in self.toolbar.subviews) if ([v.identifier isEqual:name]) {
        [menu popUpMenuPositioningItem:nil atLocation:NSMakePoint(0,-4) inView:v];
        break;
    }
}
@end
