// Standalone checks of the exact Blood UI host used by the app.
// Events only enter this process's own event queue, for hidden windows.
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wnullability-completeness"
#include "shell_mac.m"
#pragma clang diagnostic pop

static bool click(uint64_t host, NSEventType type, NSEventModifierFlags modifiers, CGFloat x, CGFloat y) {
    BORROW_SHELL(s, host);
    if (!s || s->window.visible || s->window.keyWindow || !s->metal_view) return false;
    NSPoint p = [s->metal_view convertPoint:NSMakePoint(x,y) toView:nil];
    NSEvent *event = [NSEvent mouseEventWithType:type location:p modifierFlags:modifiers
             timestamp:NSProcessInfo.processInfo.systemUptime windowNumber:s->window.windowNumber
             context:nil eventNumber:31 clickCount:1 pressure:1];
    if (!event || event.window!=s->window) { fprintf(stderr,"No hidden event target\n");return false; }
    [NSApp postEvent:event atStart:NO];
    return true;
}
static bool hidden(uint64_t host) {
    BORROW_SHELL(s, host);
    return s && s->window && !s->window.visible && !s->window.keyWindow;
}

static bool right_click(uint64_t host) {
    HostEvent events[64];
    for (int i=0;i<8 && blood_ui_poll(host,0,events,64);i++) {}
    if (!click(host,NSEventTypeRightMouseDown,NSEventModifierFlagShift,201,143) ||
        !click(host,NSEventTypeRightMouseUp,NSEventModifierFlagShift,202,144)) return false;
    int count=0;
    for (int i=0;i<8;i++) {
        uint64_t n=blood_ui_poll(host,0,events,64);
        for (uint64_t j=0;j<n;j++) {
            HostEvent e=events[j];
            if (e.kind!=4u && e.kind!=5u) continue;
            printf("pointer %u %u %.1f %.1f\n",e.kind,e.mods,e.a/16.,e.b/16.);
            if (count>=2 || e.kind!=4u+count || e.mods!=((1u<<16)|2u) ||
                e.a!=(201+count)*16 || e.b!=(143+count)*16) return false;
            count++;
        }
        if (!n) break;
    }
    if (count!=2) { fprintf(stderr,"Physical right-click delivered %d of 2 pointer events\n",count);return false; }
    return hidden(host);
}
int main(void) { @autoreleasepool {
    [NSApplication.sharedApplication setActivationPolicy:NSApplicationActivationPolicyProhibited];
    NSWindow.allowsAutomaticWindowTabbing=NO;
    g_app_inited=true;
    NSNotificationCenter *center=NSNotificationCenter.defaultCenter;
    __block NSArray *received=nil;
    id observer=[center addObserverForName:@"BloodUIOpenFileURLs" object:nil queue:nil
        usingBlock:^(NSNotification *note) { received=note.object; }];
    NSArray *urls=@[[NSURL fileURLWithPath:@"/tmp/test.typ"],[NSURL fileURLWithPath:@"/tmp/test 二.tex"]];
    [[UiAppDelegate new] application:NSApp openURLs:urls];
    [center removeObserver:observer];
    if (![received isEqual:urls]) return 4;
    for (int i=0;i<2;i++) {
        uint64_t flags=UI_WINDOW_STANDARD|UI_WINDOW_START_HIDDEN|(i ? UI_WINDOW_TABBED : 0);
        uint64_t host=blood_ui_open(800,590,NULL,0,flags);
        if (!host) return 2;
        bool ok=right_click(host);
        blood_ui_close(host);
        if (!ok) return 3;
    }
    puts("PASS right button on hidden Blood UI windows, exact modifiers, coordinates and event count");
    return 0;
} }
