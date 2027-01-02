// Exercise the Foundation observer without changing any defaults. This also
// links the services without Blood UI, AppKit or PDFKit.
#import "../native/host.h"
#include <assert.h>

extern uint64_t ttt_invoke(const uint8_t *, size_t, const uint8_t *, size_t, const uint8_t *, size_t);
extern void ttt_read(uint8_t *, size_t);
uint64_t blood_ui_post_event(uint64_t a, uint64_t b, uint64_t c, int64_t d, int64_t e) { return 0; }

void *blood_mac_nswindow(uint64_t host) { abort(); }

typedef void (*PostPass)(void *,void *,void *,void *,uint32_t,uint32_t,float);
void blood_mac_set_post_pass(uint64_t host, PostPass render, void *ctx) { abort(); }
uint64_t blood_ui_image(uint64_t host,uint64_t id,const uint8_t *data,uint64_t len,uint64_t w,uint64_t h) { abort(); }

static NSString *run(const char *op, const char *data) {
    size_t n = ttt_invoke((const uint8_t *)op,strlen(op),(const uint8_t *)data,strlen(data),NULL,0);
    NSMutableData *reply = [NSMutableData dataWithLength:n];
    ttt_read(reply.mutableBytes,n);
    return [[NSString alloc] initWithData:reply encoding:NSUTF8StringEncoding];
}

static void signalAppearance(void) {
    NSUserDefaults *d=NSUserDefaults.standardUserDefaults;
    [d willChangeValueForKey:@"AppleInterfaceStyle"];
    [d didChangeValueForKey:@"AppleInterfaceStyle"];
}

static void drain(void) {
    __block bool done=false;
    dispatch_async(dispatch_get_main_queue(), ^{ done=true; });
    for (int i=0; !done && i<100; ++i) CFRunLoopRunInMode(kCFRunLoopDefaultMode,0.01,true);
    assert(done);
}

int main(void) { @autoreleasepool {
    run("start","");
    NSArray *urls=@[[NSURL URLWithString:@"https://example.invalid/skip"],
                    [NSURL URLWithString:@"file://elsewhere/path"],
                    [NSURL fileURLWithPath:@"/tmp/one item.typ"],
                    [NSURL fileURLWithPath:@"/tmp/one item.typ"]];
    NSNotificationCenter *center=NSNotificationCenter.defaultCenter;
    [center postNotificationName:@"BloodUIOpenFileURLs" object:urls];
    run("window","1");
    NSDictionary *opened=TTParse(run("poll",""));
    assert([opened[@"action"] isEqual:@"system.open"] && [opened[@"value"] isEqual:@"/tmp/one item.typ"]);
    assert(run("poll","").length==0);
    run("window","3");
    [center postNotificationName:@"BloodUIOpenFileURLs" object:urls];
    run("close","");
    opened=TTParse(run("poll",""));
    assert([opened[@"action"] isEqual:@"system.open"] && [opened[@"window"] integerValue]==1);
    assert(run("poll","").length==0);
    run("window.host","4099");
    run("drag.zones","{\"serial\":14,\"zones\":[{\"left\":10,\"right\":60,\"top\":10,\"bottom\":35},"
                      "{\"left\":20,\"right\":40,\"top\":17,\"bottom\":35}]}");
    run("window","2");
    NSMutableDictionary *drag=[@{@"phase":@"hover",@"host":@4099,@"x":@21.5,@"y":@29.5} mutableCopy];
    for (int i=0;i<50;++i) [center postNotificationName:@"BloodUIFileDrag" object:drag];
    NSDictionary *hover=TTParse(run("poll",""));
    assert([drag[@"accepted"] boolValue] && [hover[@"start"] intValue]==2 && [hover[@"window"] intValue]==1);
    assert([hover[@"token"] intValue]==14 && run("poll","").length==0);
    drag[@"phase"]=@"drop";
    drag[@"urls"]=urls;
    run("drag.suspend","true");
    [center postNotificationName:@"BloodUIFileDrag" object:drag];
    run("drag.suspend","false");
    assert(run("poll","").length==0);
    [center postNotificationName:@"BloodUIFileDrag" object:drag];
    NSDictionary *dropped=TTParse(run("poll",""));
    assert([dropped[@"value"] isEqual:@"drop"] && [dropped[@"window"] intValue]==1);
    assert([TTParse(run("payload","")) isEqual:@[@"/tmp/one item.typ"]]);
    assert(run("poll","").length==0);
    signalAppearance();
    run("close","");
    run("window","2");
    drain();
    NSDictionary *first = TTParse(run("poll",""));
    assert([first[@"window"] integerValue] == 1 && [first[@"action"] isEqual:@"system.appearance"]);
    assert(run("poll","").length == 0);
    signalAppearance();
    drain();
    NSMutableSet *owners=[NSMutableSet set];
    for (int i=0; i<2; ++i) {
        NSDictionary *event=TTParse(run("poll",""));
        assert([event[@"action"] isEqual:@"system.appearance"]);
        [owners addObject:event[@"window"]];
    }
    assert(owners.count==2 && run("poll","").length==0);
    run("close","");
    run("close","");
    signalAppearance();
    drain();
    assert(run("poll","").length==0);
    puts("PASS defaults notification, departed window and reused identity");
    return 0;
}}
