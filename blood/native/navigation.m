#import "host.h"

// The preview endpoint is chosen by the bundled Tinymist on loopback.
// Only locations cross this boundary. Page contents arrive over LSP.
static void receivePoint(TTContext *ctx, NSURLSessionWebSocketTask *task, uint64_t token) {
    __weak TTContext *weak = ctx;
    [task receiveMessageWithCompletionHandler:^(NSURLSessionWebSocketMessage *msg, NSError *error) {
        NSData *bytes = msg.data ?: [msg.string dataUsingEncoding:NSUTF8StringEncoding];
        NSString *point = nil;
        if (bytes.length >= 6 && bytes.length <= 65536 && !memcmp(bytes.bytes,"jump,",5)) {
            NSString *s = [[NSString alloc] initWithData:bytes encoding:NSUTF8StringEncoding];
            point = [s substringFromIndex:5];
        }
        dispatch_async(dispatch_get_main_queue(), ^{
            TTContext *w = weak;
            if (!w || w.navigation != task) return;
            if (error) {
                w.navigation = nil;
                TTEnqueue(w,@"tinymist.disconnected",nil,nil,NSMakeRange(0,0),token);
                return;
            }
            if (point.length) TTEnqueue(w,@"tinymist.jump",point,nil,NSMakeRange(0,0),token);
            receivePoint(w,task,token);
        });
    }];
}

void TTDisconnect(TTContext *w) {
    [w.navigation cancel];
    w.navigation = nil;
    [w.channel invalidateAndCancel];
    w.channel = nil;
}

NSString *TTNavigation(TTContext *w, NSString *op, NSNumber *identifier, NSString *body) {
    if ([op isEqual:@"navigation.open"]) {
        TTDisconnect(w);
        NSInteger port = body.integerValue;
        if (port < 1 || port > 65535) return @"";
        NSURL *url = [NSURL URLWithString:[NSString stringWithFormat:@"ws://127.0.0.1:%ld/",(long)port]];
        NSURLSessionConfiguration *config = NSURLSessionConfiguration.ephemeralSessionConfiguration;
        config.HTTPShouldSetCookies = NO;
        config.URLCache = nil;
        config.connectionProxyDictionary = @{};
        w.channel = [NSURLSession sessionWithConfiguration:config];
        w.navigation = [w.channel webSocketTaskWithURL:url];
        w.navigation.maximumMessageSize = 64*1024*1024;
        w.navigationToken = identifier.unsignedLongLongValue;
        [w.navigation resume];
        receivePoint(w,w.navigation,w.navigationToken);
        body = @"current";
    } else if (identifier.unsignedLongLongValue != w.navigationToken) return @"";
    else if ([op isEqual:@"navigation.close"]) { TTDisconnect(w); return @""; }
    else if ([op isEqual:@"navigation.point"] && body.length < 256)
        body = [@"src-point " stringByAppendingString:body];
    else return @"";
    if (!w.navigation) return @"";
    [w.navigation sendMessage:[[NSURLSessionWebSocketMessage alloc] initWithString:body]
           completionHandler:^(NSError *error) {}];
    return @"ok";
}
