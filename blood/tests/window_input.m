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
@interface InputProbe : NSApplication
@end
@implementation InputProbe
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
        bool ok=right_click(host) && file_drag(host,i!=0) &&
                title_drag(host,&tab,1,420,501,false) && title_drag(host,&tab,1,301,501,true);
        blood_ui_close(host);
        if (!ok) return 3;
    }
    puts("PASS title drag stays in Blood through release over content and empty chrome keeps native routing");
    puts("PASS Open With and file drag callbacks on hidden Blood UI windows, coordinate conversion, copy mask, no clipboard");
    puts("PASS right button on hidden Blood UI windows, exact modifiers, coordinates and event count");
    return 0;
} }
