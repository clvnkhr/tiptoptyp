// Standalone checks of the exact Blood UI host used by the app.
// Events only enter this process's own event queue, for hidden windows.
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wnullability-completeness"
#include "shell_mac.m"
#pragma clang diagnostic pop

// Swallow the synthetic left gesture before the OS can track a window move.
// Any delivery here from a tab is a native routing failure. The empty part
// of the same title bar must still take this system route.
static int forwarded;
static NSEvent *gestureEvent;
@interface InputProbe : NSApplication
@end
@implementation InputProbe
- (NSEvent *)nextEventMatchingMask:(NSEventMask)mask untilDate:(NSDate *)date
                            inMode:(NSRunLoopMode)mode dequeue:(BOOL)dequeue {
    if (gestureEvent && (mask & NSEventMaskMagnify)) {
        NSEvent *event=gestureEvent;
        if (dequeue) gestureEvent=nil;
        return event;
    }
    return [super nextEventMatchingMask:mask untilDate:date inMode:mode dequeue:dequeue];
}
- (void)sendEvent:(NSEvent *)event {
    if ((event.type==NSEventTypeLeftMouseDown || event.type==NSEventTypeLeftMouseDragged ||
         event.type==NSEventTypeLeftMouseUp) && event.eventNumber==31) {
        forwarded++;
        return;
    }
    [super sendEvent:event];
}
@end

// Only the pasteboard passed by this drag may be read. No system clipboard.
@interface DropProbe : NSObject
@property NSPoint draggingLocation;
@property NSDragOperation draggingSourceOperationMask;
@property NSArray *files;
@property int reads;
@end
@implementation DropProbe
- (id)draggingPasteboard { return self; }
- (NSArray *)readObjectsForClasses:(NSArray *)classes options:(NSDictionary *)options {
    if (![classes isEqual:@[NSURL.class]] || ![options[NSPasteboardURLReadingFileURLsOnlyKey] boolValue]) return nil;
    self.reads++;
    return self.files;
}
@end

static bool file_drag(uint64_t host, BOOL tabbed) {
    BORROW_SHELL(s, host);
    UiMetalView *view=(UiMetalView *)s->metal_view;
    if (tabbed && view.mouseDownCanMoveWindow) return false;
    if ([view.registeredDraggedTypes containsObject:NSPasteboardTypeFileURL]!=tabbed) return false;
    if (!tabbed) return true;
    DropProbe *probe=[DropProbe new];
    probe.draggingLocation=[view convertPoint:NSMakePoint(41,134) toView:nil];
    probe.draggingSourceOperationMask=NSDragOperationCopy;
    probe.files=@[[NSURL fileURLWithPath:@"/tmp/Test Drop.typ"]];
    NSNotificationCenter *center=NSNotificationCenter.defaultCenter;
    NSMutableArray *phases=[NSMutableArray array];
    id observer=[center addObserverForName:@"BloodUIFileDrag" object:nil queue:nil usingBlock:^(NSNotification *n) {
        NSMutableDictionary *q=n.object;
        if ([q[@"host"] unsignedLongLongValue]!=host || [q[@"x"] doubleValue]!=41 || [q[@"y"] doubleValue]!=134) return;
        if ([q[@"phase"] isEqual:@"drop"] && ![q[@"urls"] isEqual:probe.files]) return;
        [phases addObject:q[@"phase"]];
        q[@"accepted"]=@YES;
    }];
    id<NSDraggingInfo> drag=(id)probe;
    BOOL ok=[view draggingEntered:drag]==NSDragOperationCopy && [view draggingUpdated:drag]==NSDragOperationCopy &&
        [view prepareForDragOperation:drag] && probe.reads==0 && [view performDragOperation:drag] && probe.reads==1;
    [view draggingEnded:drag];
    probe.draggingSourceOperationMask=NSDragOperationMove;
    ok=ok && [view draggingEntered:drag]==NSDragOperationNone;
    [view draggingExited:drag];
    [center removeObserver:observer];
    return ok && [phases isEqual:@[@"hover",@"hover",@"prepare",@"drop",@"exit",@"exit",@"exit"]];
}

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

// The native event queue runs in a private NSApplication. Supply a gesture
// directly during its poll without posting anything to the display server.
@interface TestMagnify : NSEvent
@property(nonatomic,weak) NSWindow *target;
@property NSPoint point;
@end
@implementation TestMagnify
- (NSEventType)type { return NSEventTypeMagnify; }
- (NSWindow *)window { return self.target; }
- (NSPoint)locationInWindow { return self.point; }
- (CGFloat)magnification { return .125; }
- (NSEventModifierFlags)modifierFlags { return 0; }
@end

static bool gesture(uint64_t host, bool expect) {
    BORROW_SHELL(s,host);
    if (!s || !hidden(host)) return false;
    HostEvent events[32];
    for (int i=0;i<8 && blood_ui_poll(host,0,events,32);i++) {}
    TestMagnify *pinch=[TestMagnify new];
    pinch.target=s->window;
    pinch.point=[s->metal_view convertPoint:NSMakePoint(170.5,222.25) toView:nil];
    gestureEvent=pinch;
    int count=0;
    for (int i=0;i<8;i++) {
        uint64_t n=blood_ui_poll(host,0,events,32);
        if (!n) break;
        for (unsigned j=0;j<n;j++) if (events[j].kind==208) {
            if (events[j].mods!=1125000 || events[j].a!=2728 || events[j].b!=3556) return false;
            count++;
        }
    }
    return count==(expect ? 1 : 0);
}
static bool modal(uint64_t host) {
    uint64_t child=blood_ui_open(430,290,NULL,0,UI_WINDOW_STANDARD|UI_WINDOW_START_HIDDEN);
    if (!child) return false;
    bool ok=blood_ui_set_modal(child,1) && !blood_ui_set_modal(host,1) &&
        gesture(host,false) && gesture(child,true) && blood_ui_set_modal(child,0) && gesture(host,true);
    blood_ui_close(child);
    return ok;
}

// Exercise the native NSEvent -> Blood key path independently from CLI
// chord parsing. Real arrow events also carry NumericPad and Function.
static bool editing_keys(uint64_t host) {
    BORROW_SHELL(s,host);
    if (!s || !hidden(host)) return false;
    UiImeCursor cursor={.w=1,.h=15,.active=1};
    if (!blood_ui_set_ime_cursor(host,&cursor,1)) return false;
    HostEvent buffer[32];
    for (int i=0;i<8 && blood_ui_poll(host,0,buffer,32);i++) {}
    const NSEventModifierFlags nav=NSEventModifierFlagNumericPad|NSEventModifierFlagFunction;
    const struct { unsigned short key; NSEventModifierFlags flags; unichar c; uint32_t mods; } steps[]={
        {50,NSEventModifierFlagCommand,'`',1},
        {50,NSEventModifierFlagCommand|NSEventModifierFlagShift,'~',3},
        {123,nav|NSEventModifierFlagCommand,NSLeftArrowFunctionKey,1},
        {124,nav|NSEventModifierFlagCommand|NSEventModifierFlagShift,NSRightArrowFunctionKey,3},
        {126,nav|NSEventModifierFlagCommand,NSUpArrowFunctionKey,1},
        {125,nav|NSEventModifierFlagCommand,NSDownArrowFunctionKey,1},
        {123,nav|NSEventModifierFlagOption,NSLeftArrowFunctionKey,4},
        {51,NSEventModifierFlagCommand,127,1},
        {117,NSEventModifierFlagOption|NSEventModifierFlagFunction,NSDeleteFunctionKey,4},
        {0,NSEventModifierFlagControl,'a',8},
        {14,NSEventModifierFlagControl|NSEventModifierFlagShift,'e',10},
    };
    for (size_t step=0;step<sizeof(steps)/sizeof(steps[0]);step++) {
        unichar c=steps[step].c;
        NSString *base=[NSString stringWithCharacters:&c length:1];
        unichar code=steps[step].mods&8 ? (c & 31) : c;
        NSEvent *key=[NSEvent keyEventWithType:NSEventTypeKeyDown location:NSZeroPoint
            modifierFlags:steps[step].flags timestamp:NSProcessInfo.processInfo.systemUptime
            windowNumber:s->window.windowNumber context:nil characters:[NSString stringWithCharacters:&code length:1]
            charactersIgnoringModifiers:base isARepeat:NO keyCode:steps[step].key];
        if (!key || key.window!=s->window) return false;
        [NSApp postEvent:key atStart:NO];
        int got=0;
        for (int attempt=0;attempt<8;attempt++) {
            uint64_t n=blood_ui_poll(host,0,buffer,32);
            for (uint64_t i=0;i<n;i++) {
                HostEvent e=buffer[i];
                if (e.kind==8u || e.kind==UI_EV_COMMIT) return false;
                if (e.kind==7u) {
                    if (e.mods!=steps[step].mods || e.a!=(c=='~' ? '`' : c) || e.b!=steps[step].key) {
                        fprintf(stderr,"mac key %zu translated as %d + %u (%d)\n",step,e.a,e.mods,e.b);
                        return false;
                    }
                    got++;
                }
            }
            if (got && !n) break;
        }
        if (got!=1) { fprintf(stderr,"mac key %zu received %d times\n",step,got);return false; }
    }
    cursor.active=0;
    return blood_ui_set_ime_cursor(host,&cursor,1) && hidden(host);
}

// Exercise the actual text client on a never-ordered Blood window. No input
// source, application activation, keyboard event or system pasteboard needed.
static bool input_check(bool ok, const char *step) {
    if (!ok) fprintf(stderr,"Hidden text input failed at %s\n",step);
    return ok;
}
static bool marked_input(uint64_t host) {
    BORROW_SHELL(s,host);
    if (!s || !hidden(host) || ![s->metal_view conformsToProtocol:@protocol(NSTextInputClient)]) return false;
    NSView<NSTextInputClient> *view=(NSView<NSTextInputClient> *)s->metal_view;
    HostEvent events[32];
    uint8_t bytes[64];
    for (int i=0;i<8 && blood_ui_poll(host,0,events,32);i++) {}
    UiImeCursor at={ .x=143.5f, .y=48.0f, .w=1.5f, .h=21.0f, .sel_start=5, .sel_end=8, .active=1 };
    if (!input_check(blood_ui_set_ime_cursor(host,&at,1) && NSEqualRanges(view.selectedRange,NSMakeRange(5,3)),
                     "activate selection")) return false;
    // The second preedit supersedes the first before the host polls.
    NSRange missing=NSMakeRange(NSNotFound,0);
    [view setMarkedText:@"x" selectedRange:NSMakeRange(1,0) replacementRange:missing];
    [view setMarkedText:[[NSAttributedString alloc] initWithString:@"🌊源"]
          selectedRange:NSMakeRange(2,1) replacementRange:missing];
    if (!input_check(view.hasMarkedText && NSEqualRanges(view.markedRange,NSMakeRange(5,3)) &&
                     NSEqualRanges(view.selectedRange,NSMakeRange(7,1)), "UTF-16 selection")) return false;
    int marks=0;
    for (int i=0;i<8;i++) {
        uint64_t n=blood_ui_poll(host,0,events,32);
        for (uint64_t j=0;j<n;j++) {
            HostEvent e=events[j];
            if (e.kind!=UI_EV_PREEDIT) continue;
            if (!input_check(e.mods==7 && e.a==4 && e.b==7 && blood_ui_ime_preedit(host,bytes,sizeof bytes)==7 &&
                             !memcmp(bytes,"🌊源",7), "UTF-8 preedit")) return false;
            marks++;
        }
        if (!n) break;
    }
    if (!input_check(marks==1,"replacement count")) return false;
    for (int i=0;i<3;i++) {
        // Reposition while marked, including a move back to the original rect.
        at.x=i==1 ? 331.0f : 143.5f;
        at.y=i==1 ? 117.5f : 48.0f;
        if (!blood_ui_set_ime_cursor(host,&at,1)) return false;
        NSRange actual=missing;
        NSRect screen=[view firstRectForCharacterRange:view.selectedRange actualRange:&actual];
        NSRect back=[view convertRect:[view.window convertRectFromScreen:screen] fromView:nil];
        CGFloat scale=s->ui_scale>0 ? s->ui_scale : 1.0;
        if (!input_check(NSEqualRanges(actual,NSMakeRange(7,1)) &&
                        fabs(back.origin.x-at.x*scale)<0.01 && fabs(back.origin.y-at.y*scale)<0.01 &&
                        fabs(back.size.height-at.h*scale)<0.01 && fabs(back.size.width-at.w*scale)<0.01,
                        "candidate anchor")) return false;
    }
    [view insertText:@"海洋" replacementRange:missing];
    int clear=0, committed=0;
    // The application consumes one host event at a time.
    for (int i=0;i<16;i++) {
        if (!blood_ui_poll(host,0,events,1)) break;
        HostEvent e=events[0];
        if (e.kind==UI_EV_PREEDIT) {
            if (e.mods || committed) return false;
            clear++;
        } else if (e.kind==UI_EV_COMMIT) {
            if (!input_check(e.mods==UI_COMMIT_COMPOSED && e.a==6 &&
                             blood_ui_ime_commit(host,bytes,sizeof bytes)==6 && !memcmp(bytes,"海洋",6),
                             "composed commit")) return false;
            committed++;
        }
    }
    if (!input_check(clear<=1 && committed==1 && !view.hasMarkedText && view.markedRange.location==NSNotFound &&
                     blood_ui_ime_commit(host,bytes,sizeof bytes)==0,"exactly one commit")) return false;
    [view setMarkedText:@"保留" selectedRange:NSMakeRange(2,0) replacementRange:missing];
    UiImeCursor off={0};
    if (!input_check(blood_ui_set_ime_cursor(host,&off,1) && !view.hasMarkedText &&
                     view.selectedRange.location==NSNotFound && blood_ui_ime_preedit(host,bytes,sizeof bytes)==0,
                     "owner departure")) return false;
    at.sel_start=2;
    at.sel_end=2;
    if (!input_check(blood_ui_set_ime_cursor(host,&at,1) && NSEqualRanges(view.selectedRange,NSMakeRange(2,0)),
                     "next owner")) return false;
    [view setMarkedText:@"新" selectedRange:NSMakeRange(1,0) replacementRange:missing];
    [view unmarkText];
    [view unmarkText];
    int cancellations=0;
    for (int i=0;i<16;i++) {
        if (!blood_ui_poll(host,0,events,1)) break;
        HostEvent e=events[0];
        if (e.kind==UI_EV_COMMIT || (e.kind==UI_EV_PREEDIT && e.mods)) return false;
        if (e.kind==UI_EV_PREEDIT) cancellations++;
    }
    return input_check(cancellations==1 && !view.hasMarkedText && hidden(host),"idempotent cancellation");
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
static bool title_drag(uint64_t host, const ClipRect *rects, NSUInteger count, int x, int end, bool direct) {
    HostEvent events[64];
    for (int i=0;i<8 && blood_ui_poll(host,0,events,64);i++) {}
    if (!blood_ui_set_overlay_hits(host,rects,count,0)) return false;
    forwarded=0;
    NSRect before;
    {
        BORROW_SHELL(s,host);
        before=s->window.frame;
        NSPoint pt=[s->metal_view convertPoint:NSMakePoint(x,16) toView:nil];
        printf("title %d hit %s at %.1f %.1f\n",x,NSStringFromClass(shell_hit_view(s,pt).class).UTF8String,pt.x,pt.y);
    }
    int got=0;
    const NSEventType types[]={NSEventTypeLeftMouseDown,NSEventTypeLeftMouseDragged,NSEventTypeLeftMouseUp};
    const int xs[]={x,end,end}, ys[]={16,18,36};
    const uint32_t kinds[]={4,3,5};
    for (int step=0; step<3; step++) {
        if (!click(host,types[step],0,xs[step],ys[step])) return false;
        for (int i=0;i<8;i++) {
            uint64_t n=blood_ui_poll(host,0,events,64);
            for (uint64_t j=0;j<n;j++) {
                HostEvent e=events[j];
                if (e.kind<3 || e.kind>5) continue;
                if (direct && (e.kind!=kinds[step] || e.a!=16*xs[step] || e.b!=16*ys[step])) return false;
                got++;
            }
            if (!n) break;
        }
        // A reorder can replace the entire group during mouse tracking.
        if (!blood_ui_set_overlay_hits(host,NULL,0,0) || !hidden(host)) return false;
    }
    printf("title %d forwarded %d, Blood events %d\n",x,forwarded,got);
    BORROW_SHELL(s,host);
    return NSEqualRects(before,s->window.frame) && (direct ? forwarded==0 && got==3 : forwarded==3);
}
// Use the actual rectangles staged by ui.Window in the application.
static bool measured_drag(void) {
    NSData *data=NSFileHandle.fileHandleWithStandardInput.readDataToEndOfFile;
    NSDictionary *v=[NSJSONSerialization JSONObjectWithData:data options:0 error:nil];
    NSArray *hits=v[@"titleHits"];
    NSUInteger w=[v[@"size"][0] unsignedIntegerValue], h=[v[@"size"][1] unsignedIntegerValue];
    ClipRect rects[128];
    if (!hits.count || hits.count>128 || w>4096 || h>4096 || w<640 || h<400) return false;
    for (NSUInteger i=0;i<hits.count;i++) {
        NSArray *r=hits[i];
        if (r.count!=4) return false;
        rects[i].rect=(blood_f32x4){[r[0] floatValue],[r[1] floatValue],[r[2] floatValue],[r[3] floatValue]};
    }
    uint64_t flags=UI_WINDOW_STANDARD|UI_WINDOW_START_HIDDEN|UI_WINDOW_TABBED;
    uint64_t host=blood_ui_open(w,h,NULL,0,flags);
    if (!host) return false;
    int src=[v[@"source"] intValue], dst=[v[@"target"] intValue], gap=[v[@"gap"] intValue];
    bool ok=title_drag(host,rects,hits.count,gap,dst,false) &&
            title_drag(host,rects,hits.count,src,dst,true) &&
            title_drag(host,rects,hits.count,dst,src,true);
    blood_ui_close(host);
    return ok;
}
int main(int argc, const char **argv) { @autoreleasepool {
    [InputProbe.sharedApplication setActivationPolicy:NSApplicationActivationPolicyProhibited];
    if (![NSApp isKindOfClass:InputProbe.class]) return 5;
    NSWindow.allowsAutomaticWindowTabbing=NO;
    g_app_inited=true;
    if (argc==2 && strcmp(argv[1],"--title")==0) return measured_drag() ? 0 : 6;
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
        ClipRect tab={ .rect=(blood_f32x4){240,3,125,26} };
        bool ok=modal(host) && marked_input(host) && editing_keys(host) && right_click(host) && file_drag(host,i!=0) &&
                title_drag(host,&tab,1,420,501,false) && title_drag(host,&tab,1,301,501,true);
        blood_ui_close(host);
        if (!ok) return 3;
    }
    puts("PASS macOS pinch scale and focal point, modal input isolation and recovery");
    puts("PASS macOS text shortcuts at the native Blood UI inbox, modifiers and physical keys");
    puts("PASS native marked text, UTF-16 and UTF-8, candidate anchor, replacement, commit, cancellation and focus handoff");
    puts("PASS title drag stays in Blood through release over content and empty chrome keeps native routing");
    puts("PASS Open With and file drag callbacks on hidden Blood UI windows, coordinate conversion, copy mask, no clipboard");
    puts("PASS right button on hidden Blood UI windows, exact modifiers, coordinates and event count");
    return 0;
} }
