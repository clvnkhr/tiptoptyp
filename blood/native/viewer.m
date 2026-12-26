#import "host.h"

static void collectOutline(PDFOutline *outline, PDFDocument *doc, NSUInteger depth, NSMutableArray *items) {
    if (depth > 32) return;
    for (NSInteger i = 0; i < outline.numberOfChildren && items.count < 5000; i++) {
        PDFOutline *child = [outline childAtIndex:i];
        if (child.destination.page) {
            NSUInteger page = [doc indexForPage:child.destination.page] + 1;
            NSString *indent = [@"" stringByPaddingToLength:depth*2 withString:@" " startingAtIndex:0];
            [items addObject:@{@"label":[indent stringByAppendingString:child.label ?: @""], @"value":@(page).stringValue,
                               @"group":@"", @"detail":[NSString stringWithFormat:@"p. %lu", (unsigned long)page]}];
        }
        collectOutline(child, doc, depth+1, items);
    }
}

@interface TTPreviewHost : NSView
@property (weak) NSView *controls;
@end
@implementation TTPreviewHost
- (void)updateTrackingAreas {
    [super updateTrackingAreas];
    for (NSTrackingArea *a in self.trackingAreas) if (a.owner == self) [self removeTrackingArea:a];
    [self addTrackingArea:[[NSTrackingArea alloc] initWithRect:NSMakeRect(0, MAX(0,NSHeight(self.bounds)-45), NSWidth(self.bounds),45)
        options:NSTrackingMouseEnteredAndExited|NSTrackingActiveInKeyWindow owner:self userInfo:nil]];
}
- (void)mouseEntered:(NSEvent *)e { self.controls.hidden = NO; }
- (void)mouseExited:(NSEvent *)e { self.controls.hidden = YES; }
@end

@interface TTViewer () <WKNavigationDelegate, WKScriptMessageHandler, NSWindowDelegate>
@property TTPaper *paper;
@property NSImageView *image;
@property WKWebView *web;
@property NSScrollView *scroll;
@property NSWindow *child;
@property NSView *bar;
@property NSTextField *page;
@property NSString *url;
@property NSUInteger index, count;
@property NSSize viewport;
@property NSArray *palette;
@end

@implementation TTViewer
- (instancetype)initWithHost:(TTWindow *)host {
    if (!(self = [super init])) return nil;
    _host = host;
    _view = [TTPreviewHost new];
    _bar = [NSView new];
    _bar.wantsLayer = YES;
    _bar.layer.cornerRadius = 5;
    _bar.hidden = YES;
    ((TTPreviewHost *)_view).controls = _bar;
    [_view addSubview:_bar];
    NSArray *controls = @[
        @[@"preview.back", @"chevron.backward", @"Back"], @[@"preview.forward", @"chevron.forward", @"Forward"],
        @[@"preview.previous_page", @"chevron.up", @"Previous page"], @[@"preview.next_page", @"chevron.down", @"Next page"],
        @[@"preview.goto", @"", @"Page"], @[@"preview.zoom_out", @"minus", @"Zoom out"],
        @[@"preview.zoom_in", @"plus", @"Zoom in"], @[@"preview.fit_width", @"arrow.left.and.right", @"Fit width"],
        @[@"preview.find", @"magnifyingglass", @"Find"], @[@"preview.outline", @"list.bullet", @"Outline"],
        @[@"preview.popout", @"rectangle.on.rectangle", @"Pop out or dock"]
    ];
    for (NSArray *c in controls) {
        NSButton *b = TTButton(c[2], [c[1] length] ? c[1] : nil, host, @selector(clicked:));
        b.identifier = c[0];
        b.bordered = NO;
        [_bar addSubview:b];
    }
    _scroll = TTScroll([NSView new]);
    _scroll.hasHorizontalScroller = YES;
    _scroll.backgroundColor = NSColor.controlBackgroundColor;
    _scroll.drawsBackground = YES;
    _scroll.contentView.postsBoundsChangedNotifications = YES;
    [NSNotificationCenter.defaultCenter addObserver:self selector:@selector(scrolled:) name:NSViewBoundsDidChangeNotification object:_scroll.contentView];
    [_view addSubview:_scroll positioned:NSWindowBelow relativeTo:_bar];
    return self;
}
- (void)scrolled:(NSNotification *)n {
    if (self.paper) {
        self.index = self.paper.currentPage;
        [self updatePage];
    }
}
- (void)updatePage {
    if (!self.count) return;
    ((NSButton *)self.bar.subviews[4]).title = [NSString stringWithFormat:@"%lu / %lu", (unsigned long)self.index, (unsigned long)self.count];
}
- (void)layout {
    if (!self.web && !self.paper && !self.image) return;
    NSView *root = self.child ? self.child.contentView : self.host.preview;
    if (self.view.superview != root) [root addSubview:self.view];
    self.view.frame = root.bounds;
    CGFloat w = NSWidth(root.bounds), h = NSHeight(root.bounds);
    CGFloat cell = MIN(33, MAX(18, floor((w - 58) / 10)));
    CGFloat start = MAX(0, floor((w - 10*cell - 58) / 2));
    self.bar.frame = NSMakeRect(start, h - 40, w - 2*start, 34);
    start = 0;
    for (NSButton *b in self.bar.subviews) {
        CGFloat size = [b.identifier isEqual:@"preview.goto"] ? 58 : cell;
        b.frame = NSMakeRect(start, 3, size, 28);
        start += size;
    }
    NSRect frame = NSMakeRect(0, 0, w, MAX(0,h));
    self.scroll.frame = self.web.frame = frame;
    self.scroll.hidden = self.web != nil;
    if (!NSEqualSizes(self.viewport, frame.size)) {
        self.viewport = frame.size;
        [self.paper reflow];
        [self fitImage];
    }
}
- (void)fitImage {
    if (!self.image || !self.image.image.size.width || !self.image.image.size.height) return;
    NSSize size = self.image.image.size, viewport = self.scroll.contentSize;
    CGFloat ratio = MIN(viewport.width / size.width, viewport.height / size.height);
    if (ratio > 0) self.image.frame = NSMakeRect(0, 0, size.width*ratio, size.height*ratio);
}
- (void)dock {
    if (!self.child) return;
    self.child.delegate = nil;
    [self.child close];
    self.child = nil;
    [self layout];
    [self.host arrange];
    TTPresent(self.host.window);
}
- (void)pop {
    if (self.child) { [self dock]; return; }
    self.child = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 800, 740)
        styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable | NSWindowStyleMaskResizable | NSWindowStyleMaskMiniaturizable
        backing:NSBackingStoreBuffered defer:NO];
    self.child.delegate = self;
    self.child.title = @"Preview · tiptoptyp";
    self.child.releasedWhenClosed = NO;
    [self.child center];
    [self layout];
    TTPresent(self.child);
    [self.host arrange];
}
- (BOOL)detached { return self.child != nil; }
- (void)windowDidResize:(NSNotification *)note { [self layout]; }
- (BOOL)windowShouldClose:(NSWindow *)w { [self dock]; return NO; }
- (void)clear {
    [self.web.configuration.userContentController removeScriptMessageHandlerForName:@"viewer"];
    self.web.navigationDelegate = nil;
    [self.web stopLoading];
    [self.web removeFromSuperview];
    self.web = nil;
    self.url = nil;
    self.paper = nil;
    self.image = nil;
    self.scroll.documentView = nil;
    self.path = nil;
    self.viewport = NSZeroSize;
    self.count = self.index = 0;
}
- (void)close {
    [self clear];
    self.child.delegate = nil;
    [self.child close];
    self.child = nil;
    [self.view removeFromSuperview];
}
- (NSView *)focusView { return self.web ?: self.paper ?: self.scroll; }
- (void)applyAppearance {
    TTDict prefs = self.host.prefs;
    BOOL dark = [[self.host.window.effectiveAppearance bestMatchFromAppearancesWithNames:@[NSAppearanceNameAqua, NSAppearanceNameDarkAqua]]
                 isEqual:NSAppearanceNameDarkAqua];
    if ([prefs[@"document_theme"] isEqual:@"Dark"]) dark = YES;
    if ([prefs[@"document_theme"] isEqual:@"Light"]) dark = NO;
    NSArray *bg = dark ? @[@0,@0,@0] : @[@255,@255,@255];
    NSArray *fg = dark ? @[@255,@255,@255] : @[@0,@0,@0];
    BOOL same = dark == self.host.dark;
    self.bar.layer.backgroundColor = [self.host.colors[@"surface"] colorWithAlphaComponent:0.96].CGColor;
    if (self.host.colors.count && (!prefs[@"comfy_background"] || [prefs[@"comfy_background"] boolValue]))
        bg = TTRGB(self.host.colors[same ? @"background" : @"foreground"]);
    if (self.host.colors.count && [prefs[@"comfy_text"] boolValue])
        fg = TTRGB(self.host.colors[same ? @"foreground" : @"background"]);
    self.palette = @[bg,fg];
    self.paper.palette = self.palette;
    NSString *script = [NSString stringWithFormat:@"window.tiptoptypSetPalette?.(%@,%@,'1px solid transparent','1px solid transparent',[62,123,225]);window.tiptoptypSetNavigation?.(%@,%.0f);",
        TTJSON(bg), TTJSON(fg), TTJSON(prefs[@"preview_source_trigger"] ?: @"Click"), [prefs[@"hover_delay_ms"] doubleValue] ?: 300];
    [self.web evaluateJavaScript:script completionHandler:nil];
}
- (BOOL)openFile:(NSString *)path image:(BOOL)image {
    if ([path isEqual:self.path]) return YES;
    NSImage *bitmap;
    TTPaper *paper;
    if (image) {
        bitmap = [[NSImage alloc] initWithContentsOfFile:path];
        if (!bitmap) return NO;
    } else {
        paper = [[TTPaper alloc] initWithPDF:[NSData dataWithContentsOfFile:path]];
        if (!paper) return NO;
    }
    NSPoint previous = self.scroll.contentView.bounds.origin;
    NSWindow *owner = self.view.window;
    BOOL focused = owner && self.paper && owner.firstResponder == self.paper;
    TTWorkspaceWindow *main = [owner isKindOfClass:TTWorkspaceWindow.class] ? (TTWorkspaceWindow *)owner : nil;
    BOOL prefix = focused && main.prefixOwner == self.paper;
    BOOL reload = self.paper && paper && [self.path.lastPathComponent isEqual:path.lastPathComponent];
    if (reload) { paper.zoom = self.paper.zoom; paper.fit = self.paper.fit; }
    [self clear];
    self.path = path;
    if (image) {
        self.image = [[NSImageView alloc] initWithFrame:NSMakeRect(0, 0, bitmap.size.width, bitmap.size.height)];
        self.image.image = bitmap;
        self.image.imageScaling = NSImageScaleProportionallyUpOrDown;
        self.scroll.documentView = self.image;
        self.count = 1;
    } else {
        self.paper = paper;
        paper.host = self.host;
        self.scroll.documentView = paper;
        self.count = paper.document.pageCount;
    }
    self.index = 1;
    [self applyAppearance];
    [self layout];
    [self updatePage];
    if (reload) {
        [self.paper scrollPoint:previous];
        if (focused && [owner makeFirstResponder:self.paper] && prefix) main.prefixOwner = self.paper;
    }
    return YES;
}
- (void)showWeb:(NSString *)url {
    if ([self.url isEqual:url]) return;
    [self clear];
    self.url = url;
    WKWebViewConfiguration *config = [WKWebViewConfiguration new];
    config.websiteDataStore = WKWebsiteDataStore.nonPersistentDataStore;
    [config.userContentController addScriptMessageHandler:self name:@"viewer"];
    NSString *nav = [NSString stringWithContentsOfFile:[TTBase() stringByAppendingPathComponent:@"src/preview_navigation.js"] encoding:NSUTF8StringEncoding error:nil];
    NSString *code = [@"window.ipc={postMessage:body=>window.webkit.messageHandlers.viewer.postMessage(body)};\n" stringByAppendingString:nav ?: @""];
    [config.userContentController addUserScript:[[WKUserScript alloc] initWithSource:code injectionTime:WKUserScriptInjectionTimeAtDocumentStart forMainFrameOnly:YES]];
    self.web = [[WKWebView alloc] initWithFrame:self.view.bounds configuration:config];
    self.web.navigationDelegate = self;
    [self.view addSubview:self.web positioned:NSWindowBelow relativeTo:self.bar];
    [self layout];
    [self.web loadRequest:[NSURLRequest requestWithURL:[NSURL URLWithString:url]]];
}
- (void)webView:(WKWebView *)web decidePolicyForNavigationAction:(WKNavigationAction *)action decisionHandler:(void (^)(WKNavigationActionPolicy))reply {
    NSURL *url = action.request.URL;
    BOOL local = [url.scheme isEqual:@"http"] && [url.host isEqual:@"127.0.0.1"] && [url.port isEqual:[NSURL URLWithString:self.url].port];
    if (!TTIsolated() && !local && action.navigationType == WKNavigationTypeLinkActivated && [@[@"http",@"https",@"mailto"] containsObject:url.scheme])
        [NSWorkspace.sharedWorkspace openURL:url];
    reply(local ? WKNavigationActionPolicyAllow : WKNavigationActionPolicyCancel);
}
- (void)webView:(WKWebView *)view didFinishNavigation:(WKNavigation *)nav {
    if (view == self.web) { [self applyAppearance]; [self.host perform:@"web.loaded" value:nil]; }
}
- (void)webView:(WKWebView *)web didFailProvisionalNavigation:(WKNavigation *)n withError:(NSError *)error {
    if (web == self.web) [self.host perform:@"preview.error" value:error.localizedDescription];
}
- (void)webViewWebContentProcessDidTerminate:(WKWebView *)view {
    if (view == self.web) { self.url = nil; [self.host perform:@"preview.error" value:@"WebKit stopped. Restart preview to reconnect."]; }
}
- (void)userContentController:(WKUserContentController *)controller didReceiveScriptMessage:(WKScriptMessage *)msg {
    if (msg.webView != self.web || !msg.frameInfo.isMainFrame || ![msg.body isKindOfClass:NSString.class] || [msg.body length] > 64000) return;
    id obj = TTParse(msg.body);
    if (![obj isKindOfClass:NSDictionary.class]) return;
    if ([obj[@"type"] isEqual:@"preview-state"] && [obj[@"page"] isKindOfClass:NSNumber.class] && [obj[@"count"] isKindOfClass:NSNumber.class]) {
        self.index = [obj[@"page"] unsignedIntegerValue] + 1;
        NSUInteger previous = self.count;
        self.count = [obj[@"count"] unsignedIntegerValue];
        if (!previous && self.count) [self.host perform:@"web.painted" value:nil];
        [self updatePage];
    } else if ([obj[@"type"] isEqual:@"focus-editor"]) [self.host perform:@"view.focus_editor" value:nil];
    else if ([obj[@"type"] isEqual:@"invert-preview"]) [self.host perform:@"view.comfy_preview" value:nil];
}
- (void)control:(TTDict)data {
    NSString *action = data[@"action"];
    NSInteger value = [data[@"value"] integerValue];
    if ([action isEqual:@"previous"] || [action isEqual:@"next"]) {
        value = (NSInteger)self.index + ([action isEqual:@"next"] ? 1 : -1);
        value = MAX(1, MIN((NSInteger)self.count, value));
        action = @"page";
    }
    if ([action isEqual:@"find"]) {
        if (self.web) {
            WKFindConfiguration *config = [WKFindConfiguration new];
            config.wraps = YES;
            config.backwards = value != 0;
            [self.web findString:data[@"text"] withConfiguration:config completionHandler:^(WKFindResult *r) { if (!r.matchFound) NSBeep(); }];
        } else [self.paper search:data[@"text"] backwards:value != 0];
        return;
    }
    if (self.web) {
        if ([action isEqual:@"page"]) value = MAX(0, MIN((NSInteger)self.count, value) - 1);
        NSString *json = TTJSON(@{@"action":action, @"value":@(value)});
        [self.web evaluateJavaScript:[NSString stringWithFormat:@"window.tiptoptypPreviewAction?.(%@)",json] completionHandler:nil];
    } else if ([action isEqual:@"page"]) [self.paper visit:value];
    else if ([action isEqual:@"back"] || [action isEqual:@"forward"]) [self.paper history:[action isEqual:@"forward"]];
    else if ([action isEqual:@"fit"]) { self.paper.fit = YES; [self.paper reflow]; [self fitImage]; }
    else if ([action isEqual:@"zoom-in"] || [action isEqual:@"zoom-out"]) {
        CGFloat factor = [action isEqual:@"zoom-in"] ? 1.18 : 1 / 1.18;
        self.paper.fit = NO;
        self.paper.zoom = MAX(0.1, MIN(8, self.paper.zoom * factor));
        [self.paper reflow];
        NSSize s = self.image.frame.size;
        if (s.width * factor < 65536 && s.width * factor > 12) [self.image setFrameSize:NSMakeSize(s.width * factor, s.height * factor)];
    }
}
- (NSString *)handle:(NSString *)op data:(TTDict)data body:(NSString *)body {
    if ([op isEqual:@"pdf"] || [op isEqual:@"image"]) return [self openFile:body image:[op isEqual:@"image"]] ? @"ok" : @"error";
    if ([op isEqual:@"web"]) [self showWeb:body];
    if ([op isEqual:@"previewControl"]) [self control:data];
    if ([op isEqual:@"previewReveal"]) [self.web evaluateJavaScript:@"window.tiptoptypPreviewRevealIntent?.(true)" completionHandler:nil];
    if ([op isEqual:@"previewPop"]) [self pop];
    if ([op isEqual:@"previewDock"]) [self dock];
    if ([op isEqual:@"previewJump"]) [self.paper jump:[data[@"page"] integerValue] x:[data[@"x"] doubleValue] y:[data[@"y"] doubleValue]];
    if ([op isEqual:@"previewClear"]) { [self clear]; [self.view removeFromSuperview]; }
    if ([op isEqual:@"previewInfo"]) return TTJSON(@{@"page":@(self.index), @"count":@(self.count),
        @"renderer":self.web ? @"Tinymist" : self.paper ? @"PDFium" : self.image ? @"Image" : @"",
        @"painted":@((BOOL)(self.paper.painted || self.image || (self.web && self.count)))});
    if ([op isEqual:@"previewOutline"]) {
        NSMutableArray *rows = [NSMutableArray array];
        collectOutline(self.paper.document.outlineRoot, self.paper.document, 0, rows);
        return TTJSON(rows);
    }
    if ([op isEqual:@"print"]) {
        if (TTIsolated()) return @"unavailable";
        PDFDocument *doc = body.length ? [[PDFDocument alloc] initWithURL:[NSURL fileURLWithPath:body]] : self.paper.document;
        if (!doc || !doc.allowsPrinting) return @"unavailable";
        NSPrintOperation *print = [doc printOperationForPrintInfo:NSPrintInfo.sharedPrintInfo scalingMode:kPDFPrintPageScaleDownToFit autoRotate:YES];
        return [print runOperation] ? @"ok" : @"cancelled";
    }
    return @"";
}
@end
