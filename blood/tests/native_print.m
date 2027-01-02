// Exercise the patched Blood host in hidden windows. Cancel is the only
// print-panel action this process ever sends. No global input or screenshots.
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wnullability-completeness"
#include "shell_mac.m"
#pragma clang diagnostic pop

static NSWindow *parentFor(uint64_t handle) {
    BORROW_SHELL(s,handle);
    assert(s && s->window);
    return s->window;
}

static void waitFor(BOOL (^condition)(void)) {
    NSDate *limit = [NSDate dateWithTimeIntervalSinceNow:12];
    while (!condition() && limit.timeIntervalSinceNow > 0) {
        @autoreleasepool {
            NSEvent *event = [NSApp nextEventMatchingMask:NSEventMaskAny
                                                untilDate:[NSDate dateWithTimeIntervalSinceNow:0.02]
                                                   inMode:NSDefaultRunLoopMode dequeue:YES];
            if (event) [NSApp sendEvent:event];
        }
    }
    assert(condition());
}

static uint64_t present(uint64_t host, NSString *file) {
    const char *path = file.fileSystemRepresentation;
    const char *name = "Draft π.pdf";
    return blood_ui_print_pdf(host,(const uint8_t *)path,strlen(path),
                              (const uint8_t *)name,strlen(name));
}

static NSData *twoPages(void) {
    NSMutableData *data = [NSMutableData data];
    CGDataConsumerRef consumer = CGDataConsumerCreateWithCFData((__bridge CFMutableDataRef)data);
    CGRect paper = CGRectMake(0,0,612,792);
    CGContextRef pdf = CGPDFContextCreate(consumer,&paper,NULL);
    for (int i=0; i<2; ++i) {
        CGPDFContextBeginPage(pdf,NULL);
        CGContextFillRect(pdf,CGRectMake(20,20,50+i*10,60));
        CGPDFContextEndPage(pdf);
    }
    CGPDFContextClose(pdf);
    CGContextRelease(pdf);
    CGDataConsumerRelease(consumer);
    return data;
}

static void sheet(uint64_t host, uint64_t other, NSString *file) {
    NSWindow *parent = parentFor(host);
    NSWindow *peer = parentFor(other);
    assert([twoPages() writeToFile:file atomically:YES]);
    assert(present(host,file)==1);
    assert([NSFileManager.defaultManager removeItemAtPath:file error:nil]);
    waitFor(^BOOL{ return parent.attachedSheet!=nil; });
    NSWindow *panel = parent.attachedSheet;
    assert(panel.sheetParent==parent && !peer.attachedSheet);
    printf("Attached %s to owner %llu\n",NSStringFromClass(panel.contentView.class).UTF8String,(unsigned long long)host);
    assert(present(host,file)==2);
    [panel cancelOperation:nil];
    waitFor(^BOOL{ return parent.attachedSheet==nil && !NSPrintOperation.currentOperation; });
    assert(!peer.attachedSheet);
}

int main(void) { @autoreleasepool {
    [NSApplication.sharedApplication setActivationPolicy:NSApplicationActivationPolicyProhibited];
    NSWindow.allowsAutomaticWindowTabbing=NO;
    g_app_inited=true;
    uint64_t flags=UI_WINDOW_STANDARD|UI_WINDOW_START_HIDDEN;
    uint64_t a=blood_ui_open(900,700,NULL,0,flags);
    uint64_t b=blood_ui_open(850,680,NULL,0,flags);
    if (!a || !b) return 2;
    parentFor(a).alphaValue=0;
    parentFor(b).alphaValue=0;
    NSString *file=[NSTemporaryDirectory() stringByAppendingPathComponent:
        [NSUUID.UUID.UUIDString stringByAppendingString:@" print π.pdf"]];
    assert([[@"corrupt PDF" dataUsingEncoding:NSUTF8StringEncoding] writeToFile:file atomically:YES]);
    assert(present(a,file)==0 && !parentFor(a).attachedSheet);
    sheet(a,b,file);
    sheet(b,a,file);
    sheet(a,b,file);
    blood_ui_close(b);
    blood_ui_close(a);
    assert(present(a,file)==0);
    puts("PASS native print sheets, repeated Cancel, two window owners, busy guard and invalid input");
    return 0;
} }
