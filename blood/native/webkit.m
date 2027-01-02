#import "host.h"
#import <WebKit/WebKit.h>
#import <CommonCrypto/CommonDigest.h>

// Blood UI owns the window, event loop and all editor surfaces. The only
// native sibling is WebKit in the dedicated Overleaf browser process.
extern void *blood_mac_nswindow(uint64_t host);

@interface TTWebSession : NSObject <WKNavigationDelegate, WKScriptMessageHandler>
@property TTContext *host;
@property WKWebView *view;
@property NSURL *target;
@property NSNumber *epoch;
@property NSString *binding, *document, *origin;
@property NSUInteger generation;
@property BOOL isolated, login, returned, stopped;
@end

static BOOL sameSite(NSURL *url, NSURL *target) {
    return url && !url.user && !url.password && [url.scheme.lowercaseString isEqual:target.scheme] &&
        [url.host.lowercaseString isEqual:target.host.lowercaseString] && url.port.intValue==target.port.intValue;
}
static BOOL project(NSURL *url, NSURL *target) {
    return sameSite(url,target) && [url.path isEqual:target.path];
}
static BOOL colorPeers(NSMutableDictionary *event) {
    NSArray *peers=event[@"peers"];
    if (![peers isKindOfClass:NSArray.class] || peers.count>128) return NO;
    for (NSMutableDictionary *peer in peers) {
        if (![peer isKindOfClass:NSMutableDictionary.class]) return NO;
        NSString *user=peer[@"user_id"];
        if (!user || [user isEqual:NSNull.null] || [user isEqual:@""]) peer[@"hue"]=@100;
        else if (![user isKindOfClass:NSString.class] || user.length>256) return NO;
        else if ([user isEqual:event[@"self_user_id"]]) peer[@"hue"]=@200;
        else {
            // Overleaf's display color convention, not an authentication digest.
            NSData *bytes=[user dataUsingEncoding:NSUTF8StringEncoding];
            uint8_t color[CC_MD5_DIGEST_LENGTH];
            CC_MD5(bytes.bytes,(CC_LONG)bytes.length,color);
            unsigned hue=OSReadBigInt32(color,0)%320;
            peer[@"hue"]=@(hue>180 && hue<220 ? hue+140 : hue);
        }
    }
    return YES;
}

@implementation TTWebSession
- (void)emit:(NSDictionary *)event {
    if (_stopped) return;
    NSMutableDictionary *payload=event.mutableCopy;
    payload[@"epoch"]=_epoch;
    payload[@"generation"]=@(_generation);
    TTEnqueue(_host,@"webkit.event",event[@"event"],TTJSON(payload),NSMakeRange(0,0),0);
}
- (void)fail:(NSString *)reason {
    [self emit:@{@"event":@"failure",@"message":reason}];
    _stopped=YES;
}
- (void)load {
    _document=nil;
    [_view loadRequest:[NSURLRequest requestWithURL:_target cachePolicy:NSURLRequestReloadIgnoringLocalCacheData timeoutInterval:30]];
}
- (void)webView:(WKWebView *)view decidePolicyForNavigationAction:(WKNavigationAction *)action
 decisionHandler:(void (^)(WKNavigationActionPolicy))decide {
    NSURL *url=action.request.URL;
    BOOL local=url.host.length && [@[@"127.0.0.1",@"localhost",@"::1",@"[::1]"] containsObject:url.host.lowercaseString];
    BOOL allowed=_isolated ? local && [url.scheme isEqual:_target.scheme] && url.port.intValue==_target.port.intValue
                          : sameSite(url,_target) || [url.scheme.lowercaseString isEqual:@"https"];
    if (!action.targetFrame || !allowed || action.shouldPerformDownload) {
        decide(WKNavigationActionPolicyCancel);
        return;
    }
    decide(WKNavigationActionPolicyAllow);
}
- (void)webView:(WKWebView *)view didCommitNavigation:(WKNavigation *)navigation {
    _document=nil;
    if (project(view.URL,_target)) return;
    BOOL site=sameSite(view.URL,_target);
    BOOL login=site && [view.URL.path isEqual:@"/login"];
    BOOL dashboard=site && [view.URL.path isEqual:@"/project"];
    if (login) _login=YES;
    _generation++;
    [self emit:@{@"event":@"navigation",@"state":login ? @"login" : dashboard ? @"dashboard" : @"away"}];
    if (dashboard && _login && !_returned) {
        _returned=YES;
        [self load];
    }
}
- (void)webView:(WKWebView *)view didFailProvisionalNavigation:(WKNavigation *)navigation withError:(NSError *)error {
    if (error.code!=NSURLErrorCancelled) [self fail:@"Could not load Overleaf. Check the project address and connection."];
}
- (void)webView:(WKWebView *)view didFailNavigation:(WKNavigation *)navigation withError:(NSError *)error {
    if (error.code!=NSURLErrorCancelled) [self fail:@"Overleaf stopped loading. Reconnect to resume."];
}
- (void)webViewWebContentProcessDidTerminate:(WKWebView *)view {
    [self fail:@"WebKit stopped. Reconnect to resume."];
}
- (void)userContentController:(WKUserContentController *)controller didReceiveScriptMessage:(WKScriptMessage *)message {
    if (_stopped || ![message.name isEqual:_binding] || message.webView!=_view || !message.frameInfo.mainFrame ||
        !project(_view.URL,_target) || !project(message.frameInfo.request.URL,_target)) return;
    NSArray *pair=message.body;
    if (![pair isKindOfClass:NSArray.class] || pair.count!=2 ||
        ![pair[0] isKindOfClass:NSString.class] || [pair[0] length]!=36) return;
    if (pair[1]==NSNull.null) {
        if ([pair[0] isEqual:_document]) return;
        _document=pair[0];
        _generation++;
        [self emit:@{@"event":@"navigation",@"state":@"project"}];
        return;
    }
    if (![pair[0] isEqual:_document] || ![pair[1] isKindOfClass:NSString.class]) return;
    NSData *bytes=[pair[1] dataUsingEncoding:NSUTF8StringEncoding];
    if (!bytes.length || bytes.length>16*1024*1024) { [self fail:@"Invalid Overleaf event size."]; return; }
    NSMutableDictionary *event=[NSJSONSerialization JSONObjectWithData:bytes options:NSJSONReadingMutableContainers error:nil];
    if (![event isKindOfClass:NSDictionary.class] || ![event[@"epoch"] isEqual:_epoch] ||
        ![@[@"project",@"document",@"ack",@"conflict",@"presence",@"file",@"filepart",@"status",
            @"fileaction",@"fileaccess",@"uploadnext",@"error"] containsObject:event[@"event"]]) {
        [self fail:@"Unexpected Overleaf event."]; return;
    }
    if ([event[@"event"] isEqual:@"presence"] && (bytes.length>1024*1024 || !colorPeers(event))) return;
    if ([event[@"event"] isEqual:@"status"] && [event[@"state"] isEqual:@"connected"]) _login=_returned=NO;
    [self emit:event];
}
- (BOOL)command:(TTDict)packet {
    if (_stopped || ![packet isKindOfClass:NSDictionary.class] || ![packet[@"epoch"] isEqual:_epoch]) return NO;
    NSString *name=packet[@"command"];
    if ([name isEqual:@"disconnect"]) return YES;
    if ([name isEqual:@"reconnect"]) { _login=_returned=NO; [self load]; return NO; }
    if (!_document || ![packet[@"generation"] isEqual:@(_generation)] || !project(_view.URL,_target) ||
        ![@[@"edit",@"cursor",@"open",@"download",@"refresh",@"fileaction",@"uploadpart",@"filenext"] containsObject:name]) return NO;
    // Arguments are structured data, never interpolated into the program.
    NSString *key=_document;
    [_view callAsyncJavaScript:@"if(window[binding]===key && location.origin===origin && "
          "location.pathname.replace(/\\/$/,'')===path) window.tiptoptypOverleaf?.command(packet)"
        arguments:@{@"key":key,@"binding":_binding,@"origin":_origin,@"path":_target.path,@"packet":packet}
        inFrame:nil inContentWorld:WKContentWorld.pageWorld completionHandler:^(id result, NSError *error) {
            if (error && [self.document isEqual:key]) [self fail:@"Overleaf did not accept the command. Reconnect to resume."];
        }];
    return NO;
}
- (BOOL)start:(TTDict)setup {
    TTDict session=setup[@"session"];
    _isolated=[setup[@"isolated"] boolValue];
    _target=[NSURL URLWithString:session[@"url"]];
    _epoch=session[@"epoch"];
    NSString *profile=session[@"profile"];
    if (profile.length!=32 || [profile isEqual:@"00000000000000000000000000000000"] ||
        [profile rangeOfCharacterFromSet:[NSCharacterSet characterSetWithCharactersInString:@"0123456789abcdef"].invertedSet].location!=NSNotFound) return NO;
    NSMutableString *uuid=profile.mutableCopy;
    for (NSNumber *i in @[@20,@16,@12,@8]) [uuid insertString:@"-" atIndex:i.unsignedIntegerValue];
    NSUUID *identity=[[NSUUID alloc] initWithUUIDString:uuid];
    NSString *path=[TTBase() stringByAppendingPathComponent:@"src/overleaf_bridge.js"];
    NSString *source=[NSString stringWithContentsOfFile:path encoding:NSUTF8StringEncoding error:nil];
    if (!identity || !_target || !source.length) return NO;
    NSURLComponents *components=[NSURLComponents componentsWithURL:_target resolvingAgainstBaseURL:NO];
    components.path=@"";
    _origin=components.string;
    _binding=[@"ttt_" stringByAppendingString:NSUUID.UUID.UUIDString];
    NSString *script=[NSString stringWithFormat:
        @"(()=>{if(window!==window.top||location.origin!==%@||location.pathname.replace(/\\/$/,'')!==%@)return;"
         "const key=crypto.randomUUID(),tag=%@;Object.defineProperty(window,tag,{value:key});"
         "const sink=window.webkit.messageHandlers[tag];sink.postMessage([key,null]);"
         "window.ipc=Object.freeze({postMessage(v){sink.postMessage([key,v])}});"
         "window.tiptoptypOverleafEpoch=%@;\n%@\n})();",TTJSON(_origin),TTJSON(_target.path),TTJSON(_binding),_epoch,source];
    WKWebViewConfiguration *config=[WKWebViewConfiguration new];
    config.websiteDataStore=(!_isolated && [session[@"persistent"] boolValue]) ?
        [WKWebsiteDataStore dataStoreForIdentifier:identity] : WKWebsiteDataStore.nonPersistentDataStore;
    config.preferences.inactiveSchedulingPolicy=WKInactiveSchedulingPolicyNone;
    [config.userContentController addUserScript:[[WKUserScript alloc] initWithSource:script
        injectionTime:WKUserScriptInjectionTimeAtDocumentStart forMainFrameOnly:YES]];
    [config.userContentController addScriptMessageHandler:self name:_binding];
    NSWindow *window=(__bridge NSWindow *)blood_mac_nswindow([setup[@"host"] unsignedLongLongValue]);
    if (!window) return NO;
    _view=[[WKWebView alloc] initWithFrame:window.contentView.bounds configuration:config];
    _view.autoresizingMask=NSViewWidthSizable|NSViewHeightSizable;
    _view.navigationDelegate=self;
    [window.contentView addSubview:_view];
    [window makeFirstResponder:_view];
    if (!_isolated) { [self load]; return YES; }
    // Test sessions may only request resources from their disposable fixture.
    NSMutableArray *rules=[NSMutableArray arrayWithObject:
        @{@"trigger":@{@"url-filter":@".*"},@"action":@{@"type":@"block"}}];
    // WebKit reads local Blob slices through blob: URLs for chunked transfers.
    [rules addObject:@{@"trigger":@{@"url-filter":@"^blob:"},@"action":@{@"type":@"ignore-previous-rules"}}];
    NSString *port=_target.port ? [@":" stringByAppendingString:_target.port.stringValue] : @"";
    for (NSString *host in @[@"localhost",@"127\\.0\\.0\\.1",@"\\[::1\\]"]) {
        NSString *pattern=[NSString stringWithFormat:@"^%@://%@%@/",_target.scheme,host,port];
        [rules addObject:@{@"trigger":@{@"url-filter":pattern},@"action":@{@"type":@"ignore-previous-rules"}}];
    }
    NSString *identifier=NSUUID.UUID.UUIDString;
    WKContentRuleListStore *store=WKContentRuleListStore.defaultStore;
    [store compileContentRuleListForIdentifier:identifier encodedContentRuleList:TTJSON(rules)
        completionHandler:^(WKContentRuleList *list, NSError *error) {
            if (!list) { [self fail:@"Could not isolate the WebKit session."]; return; }
            [store removeContentRuleListForIdentifier:identifier completionHandler:^(NSError *e) {}];
            if (self.stopped) return;
            [config.userContentController addContentRuleList:list];
            [self load];
        }];
    return YES;
}
- (void)stop {
    _stopped=YES;
    _view.navigationDelegate=nil;
    [_view.configuration.userContentController removeScriptMessageHandlerForName:_binding];
    [_view stopLoading];
    [_view removeFromSuperview];
    _view=nil;
}
@end

NSString *TTWebKit(TTContext *context, NSString *op, TTDict spec, NSString *body) {
    static TTWebSession *session;
    if ([op isEqual:@"webkit.open"] && !session) {
        session=[TTWebSession new];
        session.host=context;
        return [session start:spec] ? @"ok" : @"";
    }
    if ([op isEqual:@"webkit.command"]) return [session command:TTParse(body)] ? @"stop" : @"";
    if ([op isEqual:@"webkit.stop"]) { [session stop]; session=nil; }
    return @"";
}
