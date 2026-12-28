// Exercise the Foundation observer without changing any defaults. This also
// links every app-owned service with no windowing framework.
#import "../native/host.h"
#include <assert.h>

extern uint64_t ttt_invoke(const uint8_t *, size_t, const uint8_t *, size_t, const uint8_t *, size_t);
extern void ttt_read(uint8_t *, size_t);
uint64_t blood_ui_post_event(uint64_t a, uint64_t b, uint64_t c, int64_t d, int64_t e) { return 0; }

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
    run("window","2");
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
