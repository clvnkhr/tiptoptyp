#import "host.h"
#import <Cocoa/Cocoa.h>
#import <math.h>

extern void *blood_ui_scroll_parent(uint64_t host);

// AppKit draws and exposes the scroller to Accessibility. Pointer tracking
// stays in the normal event loop so the Blood document can repaint mid-drag.
@interface TTScrollControl : NSScroller
@property (weak) TTContext *owner;
@property uint64_t ticket;
@property BOOL tracking;
@property CGFloat grip, pagePoint;
@property NSInteger pageDirection;
@property CGFloat maximum, visible;
@property NSTimer *repeatTimer;
@property NSRect lastTraceFrame;
@property CGFloat lastTraceValue;
@property BOOL hasTrace;
@end

@implementation TTScrollControl
- (BOOL)acceptsFirstResponder { return NO; }
- (instancetype)initWithFrame:(NSRect)frame {
    if (!(self = [super initWithFrame:frame])) return nil;
    [NSNotificationCenter.defaultCenter addObserver:self selector:@selector(styleChanged:)
                                               name:NSPreferredScrollerStyleDidChangeNotification object:nil];
    return self;
}
- (void)styleChanged:(NSNotification *)note {
    (void)note;
    self.scrollerStyle = NSScroller.preferredScrollerStyle;
}
- (void)dealloc { [NSNotificationCenter.defaultCenter removeObserver:self]; }
- (void)viewWillMoveToWindow:(NSWindow *)window {
    if (self.window) [NSNotificationCenter.defaultCenter removeObserver:self name:NSWindowDidResignKeyNotification object:self.window];
    [super viewWillMoveToWindow:window];
    if (window) [NSNotificationCenter.defaultCenter addObserver:self selector:@selector(windowResigned:)
                                                          name:NSWindowDidResignKeyNotification object:window];
}
- (void)windowResigned:(NSNotification *)note { (void)note; [self stopTracking]; }
- (CGFloat)verticalPoint:(NSEvent *)event {
    NSPoint p = [self convertPoint:event.locationInWindow fromView:nil];
    return self.isFlipped ? p.y : NSMaxY(self.bounds) - p.y;
}
- (CGFloat)topOfPart:(NSRect)r {
    return self.isFlipped ? NSMinY(r) : NSMaxY(self.bounds) - NSMaxY(r);
}
- (void)changed:(id)sender {
    (void)sender;
    if (self.owner && self.ticket) {
        const char *trace = getenv("TIPTOPTYP_UI_TRACE");
        if (trace && !strcmp(trace, "1")) {
            static NSUInteger count;
            if (count++ < 1024) fprintf(stderr, "ui.scroll.input window=%lu id=%llu value=%.6f\n",
                                        (unsigned long)self.owner.identifier, self.ticket, self.doubleValue);
        }
        NSString *value = [NSString stringWithFormat:@"%.9g", self.doubleValue];
        TTEnqueue(self.owner, @"scroll.native", value, nil, NSMakeRange(0,0), self.ticket);
    }
}
- (void)moveTo:(CGFloat)value {
    CGFloat next = fmax(0, fmin(1, value));
    if (fabs(next - self.doubleValue) < 0.0000001) return;
    self.doubleValue = next;
    [self changed:self];
}
- (void)page:(NSTimer *)timer {
    (void)timer;
    if (!self.tracking || !self.pageDirection) return;
    NSRect knob = [self rectForPart:NSScrollerKnob];
    CGFloat top = [self topOfPart:knob];
    if ((self.pageDirection < 0 && self.pagePoint >= top) ||
        (self.pageDirection > 0 && self.pagePoint <= top + NSHeight(knob))) return;
    CGFloat proportion = self.knobProportion;
    CGFloat step = proportion < 1 ? proportion / (1 - proportion) : 1;
    [self moveTo:self.doubleValue + self.pageDirection * step];
}
- (void)mouseDown:(NSEvent *)event {
    NSRect slot = [self rectForPart:NSScrollerKnobSlot];
    NSRect knob = [self rectForPart:NSScrollerKnob];
    CGFloat point = [self verticalPoint:event];
    CGFloat top = [self topOfPart:knob];
    self.tracking = YES;
    self.pageDirection = 0;
    self.grip = point - top;
    if (point >= top && point <= top + NSHeight(knob)) return;
    BOOL jump = [NSUserDefaults.standardUserDefaults boolForKey:@"AppleScrollerPagingBehavior"];
    if (event.modifierFlags & NSEventModifierFlagOption) jump = !jump;
    if (jump) {
        self.grip = NSHeight(knob) / 2;
        CGFloat travel = NSHeight(slot) - NSHeight(knob);
        if (travel > 0) [self moveTo:(point - [self topOfPart:slot] - self.grip) / travel];
    } else {
        self.pagePoint = point;
        self.pageDirection = point < top ? -1 : 1;
        [self page:nil];
        self.repeatTimer = [NSTimer timerWithTimeInterval:0.08 target:self selector:@selector(page:) userInfo:nil repeats:YES];
        self.repeatTimer.fireDate = [NSDate dateWithTimeIntervalSinceNow:0.45];
        [NSRunLoop.mainRunLoop addTimer:self.repeatTimer forMode:NSRunLoopCommonModes];
    }
}
- (void)scrollWheel:(NSEvent *)event {
    if (self.maximum <= 0 || NSHeight(self.bounds) <= 0) return;
    CGFloat delta = event.hasPreciseScrollingDeltas
        ? event.scrollingDeltaY * self.visible / NSHeight(self.bounds)
        : event.scrollingDeltaY * fmax(1, self.visible/20);
    [self moveTo:self.doubleValue - delta/self.maximum];
}
- (void)mouseDragged:(NSEvent *)event {
    if (!self.tracking) return;
    CGFloat point = [self verticalPoint:event];
    if (self.pageDirection) { self.pagePoint = point; return; }
    NSRect slot = [self rectForPart:NSScrollerKnobSlot];
    NSRect knob = [self rectForPart:NSScrollerKnob];
    CGFloat travel = NSHeight(slot) - NSHeight(knob);
    if (travel > 0) [self moveTo:(point - [self topOfPart:slot] - self.grip) / travel];
}
- (void)stopTracking {
    self.tracking = NO;
    self.pageDirection = 0;
    [self.repeatTimer invalidate];
    self.repeatTimer = nil;
}
- (void)mouseUp:(NSEvent *)event { (void)event; [self stopTracking]; }
- (void)viewWillMoveToSuperview:(NSView *)view {
    if (!view) [self stopTracking];
    [super viewWillMoveToSuperview:view];
}
@end

void TTScrollClear(TTContext *w) {
    for (TTScrollControl *control in w.scrollControls.allValues) {
        [control stopTracking];
        [control removeFromSuperview];
    }
    [w.scrollControls removeAllObjects];
}

BOOL TTScrollSync(TTContext *w, TTDict spec) {
    if (!w || !NSThread.isMainThread || ![spec isKindOfClass:NSDictionary.class]) return NO;
    NSView *parent = (__bridge NSView *)blood_ui_scroll_parent([spec[@"host"] unsignedLongLongValue]);
    NSArray *tracks = spec[@"tracks"];
    if (!parent || ![tracks isKindOfClass:NSArray.class] || tracks.count > 128) return NO;
    CGFloat scale = [spec[@"scale"] doubleValue];
    if (!isfinite(scale) || scale <= 0 || scale > 4) return NO;
    if (!w.scrollControls) w.scrollControls = [NSMutableDictionary dictionary];
    NSMutableSet *keep = [NSMutableSet set];
    for (NSDictionary *track in tracks) {
        if (![track isKindOfClass:NSDictionary.class]) continue;
        NSNumber *ticket = track[@"id"];
        CGFloat x = [track[@"x"] doubleValue] * scale, y = [track[@"y"] doubleValue] * scale;
        CGFloat width = [track[@"w"] doubleValue] * scale, height = [track[@"h"] doubleValue] * scale;
        CGFloat maximum = [track[@"maximum"] doubleValue], visible = [track[@"visible"] doubleValue];
        CGFloat value = [track[@"value"] doubleValue];
        if (![ticket isKindOfClass:NSNumber.class] || !ticket.unsignedLongLongValue ||
            !isfinite(x) || !isfinite(y) || !isfinite(width) || !isfinite(height) ||
            !isfinite(maximum) || !isfinite(visible) || !isfinite(value) ||
            width <= 0 || height <= 0 || maximum <= 0 || visible <= 0) continue;
        [keep addObject:ticket];
        TTScrollControl *control = (TTScrollControl *)w.scrollControls[ticket];
        if (!control) {
            control = [[TTScrollControl alloc] initWithFrame:NSMakeRect(0, 0, width, height)];
            control.owner = w;
            control.ticket = ticket.unsignedLongLongValue;
            control.controlSize = NSControlSizeRegular;
            control.scrollerStyle = NSScroller.preferredScrollerStyle;
            control.target = control;
            control.action = @selector(changed:);
            w.scrollControls[ticket] = control;
            [parent addSubview:control];
        }
        CGFloat nativeWidth = [NSScroller scrollerWidthForControlSize:control.controlSize scrollerStyle:control.scrollerStyle];
        width = fmin(width, nativeWidth);
        CGFloat bottom = parent.isFlipped ? NSMinY(parent.bounds) + y : NSMaxY(parent.bounds) - y - height;
        NSRect frame = NSMakeRect(NSMinX(parent.bounds) + x + [track[@"w"] doubleValue] * scale - width, bottom, width, height);
        if (!NSEqualRects(control.frame, frame)) control.frame = frame;
        // Do not overwrite a drag with an older application frame.
        if (!control.tracking) {
            control.doubleValue = fmax(0, fmin(1, value / maximum));
            control.knobProportion = visible / (maximum + visible);
        }
        control.maximum = maximum;
        control.visible = visible;
    }
    for (NSNumber *ticket in w.scrollControls.allKeys) {
        if ([keep containsObject:ticket]) continue;
        TTScrollControl *control = (TTScrollControl *)w.scrollControls[ticket];
        [control stopTracking];
        [control removeFromSuperview];
        [w.scrollControls removeObjectForKey:ticket];
    }
    const char *trace = getenv("TIPTOPTYP_UI_TRACE");
    if (trace && !strcmp(trace, "1")) {
        static NSUInteger count;
        if (count < 1024) for (NSNumber *ticket in keep) {
            TTScrollControl *control = (TTScrollControl *)w.scrollControls[ticket];
            NSRect r = control.frame;
            if (control.hasTrace && NSEqualRects(control.lastTraceFrame, r) &&
                fabs(control.lastTraceValue - control.doubleValue) < 0.0001) continue;
            control.hasTrace = YES;
            control.lastTraceFrame = r;
            control.lastTraceValue = control.doubleValue;
            if (count++ >= 1024) break;
            NSRect knob = [control rectForPart:NSScrollerKnob];
            CGFloat top = NSMaxY(parent.bounds)-NSMaxY(r);
            fprintf(stderr, "ui.scroll.bounds window=%lu id=%llu x=%.1f y=%.1f top=%.1f w=%.1f h=%.1f style=%ld knob=%.1f kh=%.1f value=%.6f\n",
                    (unsigned long)w.identifier, ticket.unsignedLongLongValue,
                    r.origin.x, r.origin.y, top, r.size.width, r.size.height, (long)control.scrollerStyle,
                    top + [control topOfPart:knob], NSHeight(knob), control.doubleValue);
        }
    }
    return YES;
}
