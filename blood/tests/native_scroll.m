// Use the patched Blood library in its own hidden windows. Exercise the
// real native control and the inbox without moving the system pointer.
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wnullability-completeness"
#include "shell_mac.m"
#pragma clang diagnostic pop

// Feed one event at the AppKit queue boundary. A hidden, never-key
// window cannot receive a click from the WindowServer.
static NSEvent *queued;
// Exercise the real queue at a higher sampling rate than one presentation.
// No system event or cursor operation is sent outside this test process.
@interface WheelSample : NSEvent
@property(nonatomic,weak) NSWindow *owner;
@property NSPoint point;
@property CGFloat dx, dy;
@property NSEventPhase part, momentum;
@property NSEventModifierFlags flags;
@property BOOL discrete;
@end
@implementation WheelSample
- (NSEventType)type { return NSEventTypeScrollWheel; }
- (NSWindow *)window { return self.owner; }
- (NSPoint)locationInWindow { return self.point; }
- (NSEventModifierFlags)modifierFlags { return self.flags; }
- (CGFloat)scrollingDeltaX { return self.dx; }
- (CGFloat)scrollingDeltaY { return self.dy; }
- (BOOL)hasPreciseScrollingDeltas { return !self.discrete; }
- (NSEventPhase)phase { return self.part; }
- (NSEventPhase)momentumPhase { return self.momentum; }
@end
static NSMutableArray<WheelSample *> *burst;
static WheelSample *wheel(NSView *surface, CGFloat x, CGFloat dx, CGFloat dy) {
    WheelSample *event=[WheelSample new];
    event.owner=surface.window;
    event.point=[surface convertPoint:NSMakePoint(x,150.5) toView:nil];
    event.dx=dx;
    event.dy=dy;
    event.part=NSEventPhaseChanged;
    [burst addObject:event];
    return event;
}
@interface ScrollProbe : NSApplication
@end
@implementation ScrollProbe
- (NSEvent *)nextEventMatchingMask:(NSEventMask)mask untilDate:(NSDate *)date
                            inMode:(NSRunLoopMode)mode dequeue:(BOOL)dequeue {
    if (burst.count && (mask & NSEventMaskScrollWheel)) {
        NSEvent *event=burst.firstObject;
        if (dequeue) [burst removeObjectAtIndex:0];
        return event;
    }
    if (queued && (mask & (1ULL << queued.type))) {
        NSEvent *e=queued;
        if (dequeue) queued=nil;
        return e;
    }
    return [super nextEventMatchingMask:mask untilDate:date inMode:mode dequeue:dequeue];
}
@end
static NSEvent *mouse(NSView *view, NSEventType type, CGFloat top) {
    NSRect bounds = view.bounds;
    NSPoint local = NSMakePoint(NSMidX(bounds), view.isFlipped ? top : NSMaxY(bounds)-top);
    NSPoint point = [view convertPoint:local toView:nil];
    return [NSEvent mouseEventWithType:type location:point modifierFlags:0 timestamp:NSProcessInfo.processInfo.systemUptime
                         windowNumber:view.window.windowNumber context:nil eventNumber:1 clickCount:1 pressure:1];
}
static int changes(uint64_t host, uint32_t ticket, double *value) {
    int count = 0;
    HostEvent buffer[32];
    for (int attempt=0;attempt<8;attempt++) {
        uint64_t n=blood_ui_poll(host,0,buffer,32);
        if (!n) break;
        for (uint64_t j=0;j<n;j++) {
            if (buffer[j].kind!=209) continue;
            NSCAssert(buffer[j].mods==ticket && buffer[j].a>=0 && buffer[j].a<=1000000000,@"wrong input owner or ratio");
            *value=buffer[j].a/1000000000.;
            count++;
        }
    }
    return count;
}
static void checkBurst(uint64_t host, UiMetalView *surface) {
    HostEvent buffer[128];
    for (int i=0;i<8 && blood_ui_poll(host,0,buffer,128);i++) {}
    burst=[NSMutableArray array];
    for (int i=0;i<24;i++) wheel(surface,164.625,0.25,-4.125);
    int total=0,dx=0,dy=0,moves=0,origins=0,wheels=0;
    for (int i=0;i<128;i++) {
        if (!blood_ui_poll(host,0,buffer,1)) break;
        HostEvent ev=buffer[0];
        if (ev.kind==3) moves++;
        if (ev.kind==UI_WHEEL_POINT) {
            NSCAssert(ev.a==(int)(164.625*16) && ev.b==(int)(150.5*16),@"Lost wheel anchor");
            origins++;
            NSCAssert(!blood_ui_take_wheel(host,ev.t_ns+1,buffer,1),@"Stale wheel receipt");
            NSCAssert(blood_ui_take_wheel(host,ev.t_ns,buffer,1),@"Missing wheel");
            ev=buffer[0];
            NSCAssert(!blood_ui_take_wheel(host,ev.t_ns,buffer,1),@"Repeated wheel");
        }
        if (ev.kind==6) {
            dx+=ev.a;dy+=ev.b;wheels++;
            NSCAssert(ev.mods==pack_wheel_mods(0,NSEventPhaseChanged,0,true),@"Lost precision or phase");
        }
        total++;
    }
    fprintf(stderr,"burst: %d polls, %d moves, %d anchors, %d wheels, delta %.2f %.2f\n",
            total,moves,origins,wheels,dx/16.,dy/16.);
    NSCAssert(dx==96 && dy==-1584 && !burst.count,@"Dropped distance");
    NSCAssert(moves==0 && origins==1 && wheels==1,@"Redundant events");
    wheel(surface,101,0,8);
    wheel(surface,101,0,-8);
    wheel(surface,102,0,-8);
    wheel(surface,102,0,-8).momentum=NSEventPhaseChanged;
    wheel(surface,102,0,-8).flags=NSEventModifierFlagCommand;
    wheel(surface,102,0,-8).flags=NSEventModifierFlagCommand;
    wheel(surface,102,0,-1).discrete=YES;
    wheel(surface,102,0,-1).discrete=YES;
    int points[8]={101,101,102,102,102,102,102,102};
    int units[8]={128,-128,-128,-128,-128,-128,-640,-640};
    int origin=0;
    wheels=0;
    while(blood_ui_poll(host,0,buffer,1)) {
        if (buffer[0].kind==UI_WHEEL_POINT) {
            origin=buffer[0].a;
            NSCAssert(blood_ui_take_wheel(host,buffer[0].t_ns,buffer,1),@"Expected paired wheel");
            NSCAssert(wheels<8 && origin==points[wheels]*16 && buffer[0].b==units[wheels],@"Crossed a gesture boundary");
            wheels++;
        } else {
            NSCAssert(buffer[0].kind!=UI_WHEEL_SAMPLE,@"Orphaned sample");
        }
    }
    NSCAssert(wheels==8 && !burst.count,@"Merged distinct controls or gestures");
    NSCAssert(!blood_ui_post_wheel(host,1,1,1,-16,3),@"Driver can only post to private offscreen hosts");
    burst=nil;
}
// Capture the settled native layer alone. cacheDisplayInRect: forces a
// fresh draw and incorrectly shows a knob after the overlay has faded.
static void inspectKnob(UiRailScroller *bar, NSString *phase) {
    [CATransaction flush];
    [NSRunLoop.mainRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:
        [phase isEqual:@"rest"] && bar.scrollerStyle==NSScrollerStyleOverlay ? 1.5 : 0.08]];
    NSCAssert(!bar.window.visible && !bar.window.keyWindow,@"The scroller probe must not take focus");
    NSInteger w=lround(NSWidth(bar.bounds)*2),h=lround(NSHeight(bar.bounds)*2);
    NSBitmapImageRep *image=[[NSBitmapImageRep alloc] initWithBitmapDataPlanes:NULL pixelsWide:w pixelsHigh:h
        bitsPerSample:8 samplesPerPixel:4 hasAlpha:YES isPlanar:NO colorSpaceName:NSDeviceRGBColorSpace
        bytesPerRow:w*4 bitsPerPixel:32];
    NSGraphicsContext *ctx=[NSGraphicsContext graphicsContextWithBitmapImageRep:image];
    // The scroller's local coordinates run downwards in both appearances.
    CGContextTranslateCTM(ctx.CGContext,0,h);
    CGContextScaleCTM(ctx.CGContext,2,-2);
    [bar.layer renderInContext:ctx.CGContext];
    const char *dir=getenv("TT_SCROLL_CAPTURE_DIR");
    NSString *mode=bar.window.appearance.name;
    if (dir) {
        NSString *name=[NSString stringWithFormat:@"%s/scroll-%ld-%@-%@.png",dir,(long)bar.scrollerStyle,mode,phase];
        NSCAssert([[image representationUsingType:NSBitmapImageFileTypePNG properties:@{}] writeToFile:name atomically:YES],@"Capture failed");
    }
    BOOL dark=[mode isEqual:NSAppearanceNameDarkAqua];
    NSUInteger ink=0,correct=0;
    NSInteger first=h,last=0;
    for (NSInteger y=0;y<h;y++) {
        NSInteger width=0;
        for (NSInteger x=0;x<w;x++) {
            unsigned char *p=image.bitmapData+y*image.bytesPerRow+4*x;
            if (p[3]<90) continue;
            ink++;
            if (dark ? p[0]*2>p[3] : p[0]*2<p[3]) { correct++; width++; }
        }
        if (width>=6) {first=MIN(first,y);last=MAX(last,y);}
    }
    NSRect knob=[bar rectForPart:NSScrollerKnob];
    CGFloat top=[bar topOfPart:knob];
    fprintf(stderr,"bar: style=%ld dark=%d %s top=%.1f height=%.1f pixels=%lu contrast=%lu y=%ld..%ld\n",
        bar.scrollerStyle,dark,phase.UTF8String,top,NSHeight(knob),ink,correct,first,last);
    // The one-point contrasting rim works on arbitrary document colors.
    // Require four points of actual knob ink for its entire straight span.
    NSCAssert(last>first && correct>=8*(NSHeight(knob)-9)*2,@"No visible, contrasting grip at rest or during scroll");
    NSCAssert(fabs((first+last+1)/4.-(top+NSHeight(knob)/2))<2,@"Visible thumb differs from its interactive knob");
}
static void live(uint64_t host, uint64_t peer) {
    BORROW_SHELL(s,host);
    NSCAssert(s && !s->window.visible && !s->window.keyWindow,@"A hidden window is required");
    s->window.appearance=[NSAppearance appearanceNamed:host<peer ? NSAppearanceNameDarkAqua : NSAppearanceNameAqua];
    UiMetalView *view=(UiMetalView *)s->metal_view;
    UiRailSpec rows[]={{7,160,100,16,240,.18f,0,0},{8,576,42,16,437,.53f,.5f,1}};
    NSCAssert(blood_ui_set_scrollers(host, rows, 2),@"Publish failed");
    UiRailScroller *bar=(UiRailScroller *)view.liveScrollers[@7];
    NSCAssert(view.liveScrollers.count==2 && bar.superview==s->window.contentView && !bar.acceptsFirstResponder,@"Native sibling");
    NSCAssert(bar.scrollerStyle==NSScroller.preferredScrollerStyle,@"Preference");
    NSRect r=[view convertRect:bar.bounds fromView:bar];
    NSCAssert(fabs(NSMaxX(r)-176)<.1 && fabs(r.origin.y-100)<.1 && fabs(r.size.height-240)<.1,@"Geometry");
    checkBurst(host,view);
    for (NSNumber *style in @[@(NSScrollerStyleOverlay),@(NSScrollerStyleLegacy)]) {
        bar.scrollerStyle=style.integerValue;
        [bar alignToRightEdge];
        for (NSNumber *size in @[@(.18f), @(.001f), @(.68f)]) {
            rows[0].fraction=size.floatValue;
            float metrics[3]={0};
            NSCAssert(scroller_metrics(1,bar.scrollerStyle,rows[0].h,rows[0].fraction,metrics,3),@"Read geometry");
            for (NSNumber *position in @[@0, @.45, @1]) {
                rows[0].position=position.floatValue;
                NSCAssert(blood_ui_set_scrollers(host,rows,2),@"Move measured thumb");
                NSRect grip=[bar rectForPart:NSScrollerKnob];
                double expected=metrics[0]+(metrics[1]-metrics[2])*rows[0].position;
                NSCAssert(fabs([bar topOfPart:grip]-expected)<=1.0 && fabs(NSHeight(grip)-metrics[2])<=.51,
                    @"Map alignment at %@ (%@), actual %@, expected %.1f %.1f",position,size,NSStringFromRect(grip),expected,metrics[2]);
            }
        }
        rows[0].fraction=.18f;
        rows[0].position=0;
        NSCAssert(blood_ui_set_scrollers(host,rows,2),@"Style switch");
        inspectKnob(bar,@"rest");
        rows[0].position=.55;
        NSCAssert(blood_ui_set_scrollers(host,rows,2),@"Wheel change");
        inspectKnob(bar,@"wheel");
        rows[0].autoHide=1;
        NSCAssert(blood_ui_set_scrollers(host,rows,2) && bar.hideTimer,@"Arm fade");
        [NSRunLoop.mainRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:1.22]];
        NSCAssert(!bar.hideTimer && bar.layer.opacity==0 && [bar hitTest:NSMakePoint(NSMidX(bar.frame),NSMidY(bar.frame))]==bar,@"Faded track still takes input");
        NSCAssert(blood_ui_set_scrollers(host,rows,2) && !bar.hideTimer,@"Identical frame keeps grip asleep");
        rows[0].position=0;
        NSCAssert(blood_ui_set_scrollers(host,rows,2),@"Return to top");
        NSCAssert(bar.hideTimer && bar.layer.opacity==1,@"Wake on scroll");
        rows[0].autoHide=0;
        NSCAssert(blood_ui_set_scrollers(host,rows,2) && !bar.hideTimer && bar.layer.opacity==1,@"Always visible");
        NSRect knob=[bar rectForPart:NSScrollerKnob];
        CGFloat grip=[bar topOfPart:knob]+NSHeight(knob)/2;
        NSEvent *start=mouse(bar,NSEventTypeLeftMouseDown,grip);
        NSCAssert(shell_has_sibling_above_metal(s,true) && !shell_has_sibling_above_metal(s,false),@"Only scrollers");
        NSCAssert(hosted_sibling_for_view(s,shell_hit_view(s,start.locationInWindow)),@"Host hit test for style %ld",(long)bar.scrollerStyle);
        // Run a complete gesture through the SDK event pump as well as
        // direct calls. No synthetic event is posted to the display server.
        double dispatched=0;
        NSCAssert(start.window==s->window,@"Routing to wrong window");
        queued=start;
        NSCAssert(!changes(host,7,&dispatched) && bar.tracking,@"Dispatch press, owner %d, value %.2f, pending %d, app %@",s->left_drag_owner,dispatched,queued!=nil,NSApp.class);
        queued=mouse(bar,NSEventTypeLeftMouseDragged,grip+118);
        NSCAssert(changes(host,7,&dispatched)==1 && dispatched>.43 && dispatched<.85,@"Dispatch move %f",dispatched);
        inspectKnob(bar,@"drag");
        queued=mouse(bar,NSEventTypeLeftMouseUp,grip+118);
        NSCAssert(!changes(host,7,&dispatched) && !bar.tracking,@"Dispatch release");
        NSCAssert(!s->window.visible && !s->window.keyWindow,@"Hidden probe stole focus");
        NSCAssert(blood_ui_set_scrollers(host,rows,2),@"Reset");
        start=mouse(bar,NSEventTypeLeftMouseDown,grip);
        [bar mouseDown:start];
        [bar mouseDragged:mouse(bar,NSEventTypeLeftMouseDragged,grip+118)];
        double value=0;
        NSCAssert(changes(host,7,&value)==1 && value>.43 && value<.85,@"Forward");
        NSCAssert(changes(peer,7,&value)==0,@"Cross-window call");
        NSCAssert(blood_ui_set_scrollers(host,rows,2) && fabs(value-bar.doubleValue)<.001,@"Repaint moved the thumb backwards");
        [bar mouseDragged:mouse(bar,NSEventTypeLeftMouseDragged,grip-25)];
        [bar mouseUp:mouse(bar,NSEventTypeLeftMouseUp,grip-25)];
        NSCAssert(changes(host,7,&value)==1 && value<.001,@"Reverse and release");
    }
    [bar mouseDown:mouse(bar,NSEventTypeLeftMouseDown,19)];
    NSCAssert(blood_ui_set_scrollers(host,rows+1,1),@"Reconcile");
    NSCAssert(!bar.superview && !bar.tracking && !bar.repeatTimer && !bar.ticket,@"Retired while dragging");
    double value=0;
    [bar mouseDragged:mouse(bar,NSEventTypeLeftMouseDragged,180)];
    NSCAssert(changes(host,7,&value)==0,@"Stale drag");
    rows[1].position=NAN;
    NSCAssert(!blood_ui_set_scrollers(host,rows,2) && view.liveScrollers.count==1,@"Invalid input changed layout");
    NSCAssert(blood_ui_set_scrollers(host,NULL,0) && !view.liveScrollers.count,@"Closing view");
}
int main(void) { @autoreleasepool {
    [ScrollProbe.sharedApplication setActivationPolicy:NSApplicationActivationPolicyProhibited];
    NSWindow.allowsAutomaticWindowTabbing=NO;
    g_app_inited=true;
    uint64_t flags=UI_WINDOW_STANDARD|UI_WINDOW_START_HIDDEN;
    uint64_t a=blood_ui_open(800,600,NULL,0,flags|UI_WINDOW_TABBED);
    uint64_t b=blood_ui_open(760,620,NULL,0,flags);
    if (!a || !b) return 2;
    live(a,b); live(b,a);
    blood_ui_close(b); blood_ui_close(a);
    puts("PASS native scrollers in two hidden Blood windows, both appearances, both styles, settled grip pixels, wheel batching, drag, reversal, isolation, retirement");
    return 0;
} }
