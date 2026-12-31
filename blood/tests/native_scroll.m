// Exercise the AppKit bridge and its real NSScroller without posting input
// to the user's desktop. The visible-window journey is native_scroll.py.
#import "host.h"
#import <Cocoa/Cocoa.h>

static NSView *parent;
static NSMutableArray<NSDictionary *> *events;
void *blood_ui_scroll_parent(uint64_t host) {
    return host == 1 ? (__bridge void *)parent : NULL;
}
void TTEnqueue(TTContext *w, NSString *action, NSString *value, NSString *body, NSRange range, uint64_t token) {
    (void)w; (void)body; (void)range;
    [events addObject:@{@"action":action, @"value":value, @"token":@(token)}];
}
@implementation TTContext
@end

static NSEvent *mouse(NSView *view, NSEventType type, CGFloat top) {
    NSRect bounds = view.bounds;
    NSPoint local = NSMakePoint(NSMidX(bounds), view.isFlipped ? top : NSMaxY(bounds)-top);
    NSPoint point = [view convertPoint:local toView:nil];
    return [NSEvent mouseEventWithType:type location:point modifierFlags:0 timestamp:1
                         windowNumber:view.window.windowNumber context:nil eventNumber:1 clickCount:1 pressure:1];
}
int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        NSWindow *window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0,0,800,600)
            styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
        parent = window.contentView;
        events = [NSMutableArray array];
        TTContext *owner = [TTContext new];
        NSDictionary *track = @{@"id":@7,@"x":@400,@"y":@30,@"w":@16,@"h":@200,
                                @"maximum":@800,@"visible":@200,@"value":@0};
        NSCAssert(TTScrollSync(owner,@{@"host":@1,@"scale":@2,@"tracks":@[track]}), @"sync failed");
        NSScroller *control = (NSScroller *)owner.scrollControls[@7];
        NSCAssert([control isKindOfClass:NSScroller.class] && control.superview == parent, @"missing native control");
        NSCAssert(NSEqualRects(control.frame,NSMakeRect(832-control.frame.size.width,140,control.frame.size.width,400)), @"incorrect placement");
        NSRect knob = [control rectForPart:NSScrollerKnob];
        CGFloat top = control.isFlipped ? NSMinY(knob) : NSMaxY(control.bounds)-NSMaxY(knob);
        [control mouseDown:mouse(control,NSEventTypeLeftMouseDown,top+NSHeight(knob)/2)];
        [control mouseDragged:mouse(control,NSEventTypeLeftMouseDragged,260)];
        CGFloat forward = control.doubleValue;
        [control mouseDragged:mouse(control,NSEventTypeLeftMouseDragged,20)];
        [control mouseUp:mouse(control,NSEventTypeLeftMouseUp,20)];
        NSCAssert(forward > 0.3 && control.doubleValue < forward, @"drag and reversal failed");
        NSCAssert(events.count >= 2 && [events.lastObject[@"action"] isEqual:@"scroll.native"] &&
                  [events.lastObject[@"token"] isEqual:@7], @"missing owned events");
        NSCAssert(TTScrollSync(owner,@{@"host":@1,@"scale":@2,@"tracks":@[]}), @"clear failed");
        NSCAssert(!control.superview && !owner.scrollControls.count, @"control survived retirement");
        TTScrollClear(owner);
        puts("PASS AppKit scroller placement, drag, reversal, ownership and retirement");
    }
    return 0;
}
