// Use the patched Blood library in its own hidden windows. Exercise the
// real native control and the inbox without moving the system pointer.
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wnullability-completeness"
#include "shell_mac.m"
#pragma clang diagnostic pop

// Feed one event at the AppKit queue boundary. A hidden, never-key
// window cannot receive a click from the WindowServer.
static NSEvent *queued;
@interface ScrollProbe : NSApplication
@end
@implementation ScrollProbe
- (NSEvent *)nextEventMatchingMask:(NSEventMask)mask untilDate:(NSDate *)date
                            inMode:(NSRunLoopMode)mode dequeue:(BOOL)dequeue {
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
static void inspectKnob(UiRailScroller *bar) {
    const char *dir=getenv("TT_SCROLL_CAPTURE_DIR");
    if (!dir) return;
    NSBitmapImageRep *rep=[bar bitmapImageRepForCachingDisplayInRect:bar.bounds];
    [bar cacheDisplayInRect:bar.bounds toBitmapImageRep:rep];
    NSString *name=[NSString stringWithFormat:@"%s/scroll-%ld.png",dir,(long)bar.scrollerStyle];
    NSCAssert([[rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}] writeToFile:name atomically:YES],@"Capture failed");
}
static void live(uint64_t host, uint64_t peer) {
    BORROW_SHELL(s,host);
    NSCAssert(s && !s->window.visible && !s->window.keyWindow,@"A hidden window is required");
    UiMetalView *view=(UiMetalView *)s->metal_view;
    UiRailSpec rows[]={{7,160,100,16,240,.18f,0},{8,576,42,16,437,.53f,.5f}};
    NSCAssert(blood_ui_set_scrollers(host, rows, 2),@"Publish failed");
    UiRailScroller *bar=(UiRailScroller *)view.liveScrollers[@7];
    NSCAssert(view.liveScrollers.count==2 && bar.superview==s->window.contentView && !bar.acceptsFirstResponder,@"Native sibling");
    NSCAssert(bar.scrollerStyle==NSScroller.preferredScrollerStyle,@"Preference");
    NSRect r=[view convertRect:bar.bounds fromView:bar];
    NSCAssert(fabs(NSMaxX(r)-176)<.1 && fabs(r.origin.y-100)<.1 && fabs(r.size.height-240)<.1,@"Geometry");
    for (NSNumber *style in @[@(NSScrollerStyleLegacy),@(NSScrollerStyleOverlay)]) {
        bar.scrollerStyle=style.integerValue;
        [bar alignToRightEdge];
        inspectKnob(bar);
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
    puts("PASS native scrollers in two hidden Blood windows, overlay and legacy, placement, drag, reversal, inbox isolation, retirement");
    return 0;
} }
