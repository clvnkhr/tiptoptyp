#import "host.h"
#import <arpa/inet.h>
#import <curl/curl.h>
#import <netinet/in.h>
#import <sys/socket.h>
#import <unistd.h>

// One request per handle. Blood owns provider selection, identity checks
// and each redirect. Limit the decompressed body and check the destination
// at socket creation, even if the DNS answer changes between requests.
static BOOL publicSocket(const struct sockaddr *sa) {
    if (sa->sa_family == AF_INET) {
        uint32_t n = ntohl(((const struct sockaddr_in *)sa)->sin_addr.s_addr);
        unsigned a=n>>24, b=(n>>16)&255, c=(n>>8)&255;
        return a && a!=10 && a!=127 && a<224 &&
            !(a==100 && (b>>6)==1) && !(a==169 && b==254) &&
            !(a==172 && b>=16 && b<=31) &&
            !(a==192 && ((b==0 && (c==0 || c==2)) || (b==88 && c==99) || b==168)) &&
            !(a==198 && (b==18 || b==19 || (b==51 && c==100))) &&
            !(a==203 && b==0 && c==113);
    }
    if (sa->sa_family == AF_INET6) {
        const uint8_t *p=((const struct sockaddr_in6 *)sa)->sin6_addr.s6_addr;
        return (p[0]&0xe0)==0x20 && !(p[0]==0x20 && p[1]==2) &&
            !(p[0]==0x20 && p[1]==1 && (p[2]<2 || (p[2]==13 && p[3]==184))) &&
            !(p[0]==0x3f && (p[1]&0xf0)==0xf0);
    }
    return NO;
}
static curl_socket_t openPublic(void *unused, curlsocktype purpose, struct curl_sockaddr *address) {
    if (purpose!=CURLSOCKTYPE_IPCXN || !publicSocket(&address->addr)) return CURL_SOCKET_BAD;
    return socket(address->family,address->socktype,address->protocol);
}
typedef struct { __unsafe_unretained NSMutableData *data; size_t limit; } HTTPBody;
static size_t collectBody(char *data, size_t size, size_t count, void *ctx) {
    HTTPBody *buf=ctx;
    if (!size || count>(buf->limit-buf->data.length)/size) return 0;
    [buf->data appendBytes:data length:size*count];
    return size*count;
}
static NSString *httpsGet(NSString *url, NSString *accept, BOOL registry) {
    NSURLComponents *parts = [NSURLComponents componentsWithString:url];
    if (![parts.scheme isEqual:@"https"] || !parts.host.length || parts.user || parts.password ||
        parts.port || parts.fragment || url.length>8192 || !accept.length || accept.length>256 ||
        [accept rangeOfCharacterFromSet:NSCharacterSet.controlCharacterSet].location!=NSNotFound)
        return @"";
#ifdef TTT_CITATION_FIXTURE
    NSString *fixture = NSProcessInfo.processInfo.environment[@"TTT_CITATION_FIXTURE"];
    if (!fixture.length) return @"";
    NSDictionary *routes = TTParse([NSString stringWithContentsOfFile:fixture encoding:NSUTF8StringEncoding error:nil]);
    NSDictionary *hit = routes[[NSString stringWithFormat:@"%@ %@",accept,url]] ?: routes[url];
    if (![hit isKindOfClass:NSDictionary.class]) return @"";
    if ([hit[@"delay"] boolValue]) usleep(2500000);
    if (registry) return [hit[@"status"] integerValue]==200 ? hit[@"body"] : @"";
    return TTJSON(hit);
#else
    static dispatch_once_t once;
    static CURLcode initialized;
    dispatch_once(&once, ^{ initialized=curl_global_init(CURL_GLOBAL_DEFAULT); });
    if (initialized!=CURLE_OK) return @"";
    CURL *h = curl_easy_init();
    if (!h) return @"";
    struct curl_slist *headers = curl_slist_append(NULL,[[@"Accept: " stringByAppendingString:accept] UTF8String]);
    NSMutableData *buf=[NSMutableData data];
    HTTPBody response={buf,(registry ? 32 : 2)*1024*1024};
    NSString *result=@"";
    if (headers && !curl_easy_setopt(h,CURLOPT_URL,url.UTF8String) &&
        // The fixed, HTTPS-only Typst index can use the system route.
        // Citation URLs can be user-provided and must be public at connect.
        (registry || (!curl_easy_setopt(h,CURLOPT_OPENSOCKETFUNCTION,openPublic) &&
                      !curl_easy_setopt(h,CURLOPT_PROXY,""))) &&
        !curl_easy_setopt(h,CURLOPT_FOLLOWLOCATION,0L) &&
        !curl_easy_setopt(h,CURLOPT_CONNECTTIMEOUT,6L) &&
        !curl_easy_setopt(h,CURLOPT_TIMEOUT,registry ? 6L : 14L) &&
        !curl_easy_setopt(h,CURLOPT_NOSIGNAL,1L) &&
        !curl_easy_setopt(h,CURLOPT_HTTPHEADER,headers) &&
        !curl_easy_setopt(h,CURLOPT_USERAGENT,registry ? "tiptoptyp/0.1 Typst packages" :
                         "tiptoptyp/0.1 citation import (https://github.com/clvnkhr/tiptoptyp)") &&
        !curl_easy_setopt(h,CURLOPT_ACCEPT_ENCODING,"") &&
        !curl_easy_setopt(h,CURLOPT_WRITEFUNCTION,collectBody) &&
        !curl_easy_setopt(h,CURLOPT_WRITEDATA,&response) &&
        curl_easy_perform(h)==CURLE_OK) {
        long status=0;
        char *redirect=NULL,*mime=NULL;
        curl_easy_getinfo(h,CURLINFO_RESPONSE_CODE,&status);
        curl_easy_getinfo(h,CURLINFO_REDIRECT_URL,&redirect);
        curl_easy_getinfo(h,CURLINFO_CONTENT_TYPE,&mime);
        NSString *body = [[NSString alloc] initWithData:buf encoding:NSUTF8StringEncoding];
        if (registry) result=status==200 ? body ?: @"" : @"";
        else result=TTJSON(@{@"status":@(status),@"body":body ?: @"",
            @"redirect":redirect ? [NSString stringWithUTF8String:redirect] ?: @"" : @"",
            @"mime":mime ? [NSString stringWithUTF8String:mime] ?: @"" : @""});
    }
    curl_slist_free_all(headers);
    curl_easy_cleanup(h);
    return result;
#endif
}

// A short-lived worker owns one authenticated exchange. Never forward a
// bearer token through a redirect, proxy or a different authority. The
// provider and its response schema live in Blood.
static NSString *modelExchange(TTDict spec, NSString *body) {
    NSString *url=spec[@"url"], *key=spec[@"bearer"];
    NSURLComponents *parts=[NSURLComponents componentsWithString:url];
    if (!parts.host.length || parts.user || parts.password || parts.query || parts.fragment ||
        url.length>384 || key.length>4096 || body.length>1024*1024 ||
        [key rangeOfCharacterFromSet:NSCharacterSet.controlCharacterSet].location!=NSNotFound)
        return @"";
    BOOL local=[parts.scheme isEqual:@"http"] && [parts.host isEqual:@"127.0.0.1"] &&
        parts.port.intValue>0 && parts.port.intValue<=65535;
    if (!local && (![parts.scheme isEqual:@"https"] || parts.port)) return @"";
    // Some system DNS routes use synthetic addresses (e.g. 198.18.0.0/15).
    // Only the built-in OpenAI profile can use that route, and only for
    // these exact HTTPS endpoints. Keep certificate and host verification.
    BOOL fixedOpenAI=[spec[@"provider"] isEqual:@"OpenAI"] &&
        [url isEqual:(body.length ? @"https://api.openai.com/v1/responses" : @"https://api.openai.com/v1/models")];
#ifdef TTT_AI_FIXTURE
    // This binary sends only fixture data to the test's loopback server.
    // The production executable has no address override.
    int port=NSProcessInfo.processInfo.environment[@"TTT_AI_FIXTURE_PORT"].intValue;
    if (port<=0 || port>65535) return @"";
    url=[NSString stringWithFormat:@"http://127.0.0.1:%d/%@%@",port,parts.host,parts.path];
    // Exercise socket selection for this host even in the fixture. Only
    // the built-in profile should accept the fixture's non-public address.
    local=![parts.host isEqual:@"api.openai.com"];
#else
    if (TTIsolated()) return @"";
#endif
    static dispatch_once_t once;
    static CURLcode initialized;
    dispatch_once(&once, ^{ initialized=curl_global_init(CURL_GLOBAL_DEFAULT); });
    if (initialized!=CURLE_OK) return @"";
    CURL *h=curl_easy_init();
    if (!h) return @"";
    struct curl_slist *headers=curl_slist_append(NULL,"Content-Type: application/json");
    BOOL ok=headers!=NULL;
    if (ok && key.length) {
        struct curl_slist *auth=curl_slist_append(headers,[[@"Authorization: Bearer " stringByAppendingString:key] UTF8String]);
        if (auth) headers=auth;
        else ok=NO;
    }
    NSMutableData *buf=[NSMutableData data];
    HTTPBody response={buf,2*1024*1024};
    NSData *encoded=[body dataUsingEncoding:NSUTF8StringEncoding];
    long status=0;
    NSString *problem=nil;
    if (ok && !curl_easy_setopt(h,CURLOPT_URL,url.UTF8String) &&
        (local || fixedOpenAI || !curl_easy_setopt(h,CURLOPT_OPENSOCKETFUNCTION,openPublic)) &&
        !curl_easy_setopt(h,CURLOPT_PROXY,"") &&
        !curl_easy_setopt(h,CURLOPT_FOLLOWLOCATION,0L) &&
        !curl_easy_setopt(h,CURLOPT_CONNECTTIMEOUT,8L) &&
        !curl_easy_setopt(h,CURLOPT_TIMEOUT,body.length ? 120L : 15L) &&
        !curl_easy_setopt(h,CURLOPT_NOSIGNAL,1L) &&
        !curl_easy_setopt(h,CURLOPT_HTTPHEADER,headers) &&
        !curl_easy_setopt(h,CURLOPT_USERAGENT,"tiptoptyp/0.1") &&
        !curl_easy_setopt(h,CURLOPT_ACCEPT_ENCODING,"") &&
        !curl_easy_setopt(h,CURLOPT_WRITEFUNCTION,collectBody) &&
        !curl_easy_setopt(h,CURLOPT_WRITEDATA,&response) &&
        (!body.length || (encoded.length && !curl_easy_setopt(h,CURLOPT_POSTFIELDS,encoded.bytes) &&
                           !curl_easy_setopt(h,CURLOPT_POSTFIELDSIZE,(long)encoded.length)))) {
        CURLcode rc=curl_easy_perform(h);
        switch (rc) {
            case CURLE_OK: curl_easy_getinfo(h,CURLINFO_RESPONSE_CODE,&status); break;
            case CURLE_OPERATION_TIMEDOUT: status=408; break;
            case CURLE_COULDNT_RESOLVE_HOST: problem=@"Resolve"; break;
            case CURLE_COULDNT_CONNECT: problem=@"Connect"; break;
            case CURLE_SSL_CONNECT_ERROR:
            case CURLE_PEER_FAILED_VERIFICATION: problem=@"TLS"; break;
            case CURLE_WRITE_ERROR: problem=@"TooLarge"; break;
            default: problem=@"Transfer"; break;
        }
    }
    curl_slist_free_all(headers);
    curl_easy_cleanup(h);
    if (problem) return TTJSON(@{@"problem":problem});
    // Error bodies can echo request data, file excerpts or access tokens.
    NSString *json=status==200 ? [[NSString alloc] initWithData:buf encoding:NSUTF8StringEncoding] : nil;
    return TTJSON(@{@"status":@(status),@"body":json ?: @""});
}

NSString *TTWeb(NSString *op, TTDict spec, NSString *body) {
    if ([op isEqual:@"web.ai"]) return modelExchange(spec,body);
    if ([op isEqual:@"web.ai.environment"]) {
#ifdef TTT_AI_FIXTURE
        return @"";
#else
        if (TTIsolated() || ![@[@"OPENAI_API_KEY",@"OPENCODE_API_KEY",@"LM_API_TOKEN"] containsObject:body]) return @"";
        return NSProcessInfo.processInfo.environment[body] ?: @"";
#endif
    }
    if ([op isEqual:@"web.packages"]) return httpsGet(@"https://packages.typst.org/preview/index.json",@"application/json",YES);
    if ([op isEqual:@"web.get"]) return httpsGet(body,spec[@"accept"],NO);
    if ([op isEqual:@"web.offline"]) {
#ifdef TTT_CITATION_FIXTURE
        return @"fixture";
#else
        return TTIsolated() ? @"yes" : @"no";
#endif
    }
    if ([op isEqual:@"web.absolute"]) {
        NSURL *base=[NSURL URLWithString:spec[@"base"]];
        return [NSURL URLWithString:body relativeToURL:base].absoluteString ?: @"";
    }
    if ([op isEqual:@"web.decode"]) return body.stringByRemovingPercentEncoding ?: @"";
    return @"";
}
