#import <Foundation/Foundation.h>
#import <CoreGraphics/CoreGraphics.h>

typedef NSDictionary<NSString *, id> *TTDict;

@class TTArchive, TTFileObserver, TTTreeObserver, TTLocalWrite, TTImport, TTThumbnail;
// Per-workspace external resources. All interface state lives in Blood.
@interface TTContext : NSObject
@property NSMutableDictionary *jobs;
@property NSDictionary<NSNumber *, TTFileObserver *> *observers;
@property TTTreeObserver *tree;
@property NSMutableDictionary<NSNumber *,TTLocalWrite *> *writes;
@property NSMutableSet<NSString *> *scratch;
@property NSMutableDictionary<NSString *,NSTimer *> *timers;
@property NSUInteger identifier, owner;
@property uint64_t inputHost, dropGeneration;
@property NSArray<NSDictionary *> *dropZones;
@property NSUInteger dragTarget;
@property TTImport *fileImport;
@property NSString *shellHome;
@property (readonly) NSUserDefaults *appearanceSource;
@property TTArchive *archive, *assetArchive, *seedArchive;
@property (atomic) uint64_t seedTicket;
@property TTThumbnail *thumbnail;
@property NSURLSession *channel;
@property NSURLSessionWebSocketTask *navigation;
@property uint64_t navigationToken;
@property NSMutableDictionary<NSNumber *,NSData *> *frames;
@end

void TTCancelThumbnail(TTContext *w, uint64_t ticket);
NSData *TTTakeThumbnail(TTContext *w, uint64_t ticket);
BOOL TTIsolated(void);
NSArray<NSString *> *TTFilePaths(NSArray<NSURL *> *urls);
BOOL TTFileDrag(TTContext *host, NSString *phase, TTDict request);
BOOL TTStartImport(TTContext *host, TTDict request);
BOOL TTCancelImport(TTContext *host, uint64_t ticket);
NSString *TTDataDigest(NSData *data);
NSString *TTJSON(id value);
id TTParse(NSString *text);
NSString *TTBase(void);
NSString *TTBundledTool(NSString *name);
NSString *TTPrepareTool(NSString *archive);
#if defined(__arm64__)
#define TT_CPU "arm64"
#else
#define TT_CPU "x86_64"
#endif
#define TT_LTEX_MARKER "ltex-19-" TT_CPU ".ready"
BOOL TTStandalone(void);
NSString *TTVerifyRuntime(void);
NSString *TTHelpers(void);
NSString *TTToolCache(void);
void TTSetRuntimeProfile(NSString *profile);
NSString *TTFonts(NSString *op, TTDict data);
void TTOpen(NSArray<NSString *> *args);
NSString *TTWebKit(TTContext *context, NSString *op, TTDict data, NSString *body);
NSString *TTOverleaf(TTContext *context, NSString *op, TTDict data, NSString *body);
NSString *TTGitHub(NSString *op, TTDict data, NSString *workspace);
void TTEnqueue(TTContext *w, NSString *action, NSString *value, NSString *payload, NSRange range, uint64_t token);
NSString *TTNavigation(TTContext *w, NSString *op, NSNumber *identifier, NSString *body);
void TTDisconnect(TTContext *w);
void TTStopTasks(TTContext *w, BOOL lastWindow);
dispatch_block_t TTDecodePicture(TTContext *host, NSData *data, NSNumber *ticket, NSUInteger width,
                                NSUInteger height, void (^completion)(NSData *));
void TTSetObservers(TTContext *context, NSArray<TTDict> *specs);
BOOL TTObserveTree(TTContext *context, TTDict spec);
NSString *TTSubmitWrite(TTContext *host, TTDict request, NSString *body);
BOOL TTCancelWrite(TTContext *host, NSNumber *ticket);
NSString *TTMovedRoot(TTContext *context, uint64_t token);
void TTWriteRPC(TTContext *w, NSNumber *token, const uint8_t *bytes, size_t size);
NSString *TTFootprint(NSArray<TTContext *> *contexts);
NSString *TTProcess(TTContext *w, NSString *op, id data, NSString *body);
NSString *TTWeb(NSString *op, TTDict spec, NSString *body);
NSString *TTHistory(NSString *op, TTDict data, NSString *body);
NSData *TTLegacyBytes(NSString *path);
NSData *TTLegacyText(NSString *encoding, const uint8_t *raw, size_t size);
NSFileHandle *TTResourceLease(NSArray<NSString *> *args);
void TTMoveResource(TTContext *host, TTDict spec);
NSString *TTFile(NSString *op, TTDict data, NSString *body);
BOOL TTPDFReady(void);
NSString *TTPDF(TTContext *w, NSString *op, TTDict data, NSString *body);
