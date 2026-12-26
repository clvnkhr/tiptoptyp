#import "host.h"
#import <dlfcn.h>

#import <ImageIO/ImageIO.h>

typedef struct {
    void (*init)(void);
    void *(*open)(const void *, size_t, const char *);
    void (*close)(void *);
    int (*count)(void *);
    void *(*page)(void *, int);
    void (*releasePage)(void *);
    void *(*bitmap)(int, int, int, void *, int);
    void (*paint)(void *, void *, int, int, int, int, int, int);
    void (*releaseBitmap)(void *);
    int (*size)(void *, int, float *);
    void * (*first)(void *, void *);
    void * (*next)(void *, void *);
    unsigned long (*title)(void *, void *, unsigned long);
    void * (*dest)(void *, void *);
    int (*target)(void *, void *);
    void * (*text)(void *);
    int (*chars)(void *);
    unsigned (*unicode)(void *, int);
    int (*box)(void *, int, double *, double *, double *, double *);
    void (*endText)(void *);
    void * (*link)(void *, double, double);
    void * (*linkDest)(void *, void *);
    void * (*action)(void *);
    void * (*actionDest)(void *, void *);
    unsigned long (*url)(void *, void *, void *, unsigned long);
} TTPDFium;
static TTPDFium pdf;
static dispatch_queue_t renderer;

BOOL TTPDFReady(void) {
    static dispatch_once_t once;
    dispatch_once(&once, ^{
#if defined(__arm64__)
        NSString *suffix = @"toolchain/pdfium-targets/aarch64-apple-darwin/libpdfium.dylib";
#else
        NSString *suffix = @"toolchain/pdfium-targets/x86_64-apple-darwin/libpdfium.dylib";
#endif
        NSString *path = [TTBase() stringByAppendingPathComponent:suffix];
        void *lib = dlopen(path.fileSystemRepresentation, RTLD_NOW | RTLD_LOCAL);
        if (!lib) return;
        pdf.init = dlsym(lib, "FPDF_InitLibrary");
        pdf.open = dlsym(lib, "FPDF_LoadMemDocument64");
        pdf.close = dlsym(lib, "FPDF_CloseDocument");
        pdf.count = dlsym(lib, "FPDF_GetPageCount");
        pdf.page = dlsym(lib, "FPDF_LoadPage");
        pdf.releasePage = dlsym(lib, "FPDF_ClosePage");
        pdf.bitmap = dlsym(lib, "FPDFBitmap_CreateEx");
        pdf.paint = dlsym(lib, "FPDF_RenderPageBitmap");
        pdf.releaseBitmap = dlsym(lib, "FPDFBitmap_Destroy");
        if (!pdf.init || !pdf.open || !pdf.close || !pdf.page || !pdf.releasePage || !pdf.count ||
            !pdf.bitmap || !pdf.paint || !pdf.releaseBitmap) return;
        if (!(pdf.size = dlsym(lib,"FPDF_GetPageSizeByIndexF"))) return;
        if (!(pdf.first = dlsym(lib,"FPDFBookmark_GetFirstChild"))) return;
        if (!(pdf.next = dlsym(lib,"FPDFBookmark_GetNextSibling"))) return;
        if (!(pdf.title = dlsym(lib,"FPDFBookmark_GetTitle"))) return;
        if (!(pdf.dest = dlsym(lib,"FPDFBookmark_GetDest"))) return;
        if (!(pdf.target = dlsym(lib,"FPDFDest_GetDestPageIndex"))) return;
        if (!(pdf.text = dlsym(lib,"FPDFText_LoadPage"))) return;
        if (!(pdf.chars = dlsym(lib,"FPDFText_CountChars"))) return;
        if (!(pdf.unicode = dlsym(lib,"FPDFText_GetUnicode"))) return;
        if (!(pdf.box = dlsym(lib,"FPDFText_GetCharBox"))) return;
        if (!(pdf.endText = dlsym(lib,"FPDFText_ClosePage"))) return;
        if (!(pdf.link = dlsym(lib,"FPDFLink_GetLinkAtPoint"))) return;
        if (!(pdf.linkDest = dlsym(lib,"FPDFLink_GetDest"))) return;
        if (!(pdf.action = dlsym(lib,"FPDFLink_GetAction"))) return;
        if (!(pdf.actionDest = dlsym(lib,"FPDFAction_GetDest"))) return;
        if (!(pdf.url = dlsym(lib,"FPDFAction_GetURIPath"))) return;
        pdf.init();
        renderer = dispatch_queue_create("tiptoptyp.pdfium", DISPATCH_QUEUE_SERIAL);
    });
    return renderer != nil;
}

// PDFium requires serialized access. The document and its backing storage
// stay together until the last queued raster request drops its reference.
@interface TTArchive : NSObject
@property NSData *bytes;
@property void *doc;
@property NSArray *pages;
@property BOOL image;
@property NSString *source;
@property NSMutableDictionary<NSNumber *,NSData *> *images;
@property (atomic) BOOL retired;
@end

@implementation TTArchive
- (void)dealloc {
    void *handle = _doc;
    NSData *keep = _bytes;
    if (handle) dispatch_async(renderer, ^{ if (keep.length) pdf.close(handle); });
}
@end

// Even raster tokens belong to the compiled source and odd tokens to a
// standalone asset. Replacing one archive must preserve the other's replies.
static void discardFrames(TTContext *ctx, BOOL asset) {
    for (NSNumber *key in ctx.frames.allKeys)
        if ((key.unsignedLongLongValue & 1) == asset) [ctx.frames removeObjectForKey:key];
}

static TTArchive *openDocument(NSString *path, BOOL image) {
    if (![path isAbsolutePath] || !TTPDFReady()) return nil;
    NSDictionary *attrs = [NSFileManager.defaultManager attributesOfItemAtPath:path error:nil];
    if (![attrs[NSFileType] isEqual:NSFileTypeRegular] || attrs.fileSize > 512*1024*1024) return nil;
    TTArchive *a = [TTArchive new];
    a.bytes = [NSData dataWithContentsOfFile:path];
    if (!a.bytes.length) return nil;
    a.image = image;
    a.source = path;
    NSMutableArray *pages = [NSMutableArray array];
    if (image) {
        CGImageSourceRef source = CGImageSourceCreateWithData((__bridge CFDataRef)a.bytes,NULL);
        if (!source) return nil;
        NSDictionary *meta = CFBridgingRelease(CGImageSourceCopyPropertiesAtIndex(source,0,NULL));
        CFRelease(source);
        NSUInteger w = [meta[(__bridge NSString *)kCGImagePropertyPixelWidth] unsignedIntegerValue];
        NSUInteger h = [meta[(__bridge NSString *)kCGImagePropertyPixelHeight] unsignedIntegerValue];
        if (!w || !h || w>65536 || h>65536 || w*h>120000000) return nil;
        if ([meta[(__bridge NSString *)kCGImagePropertyOrientation] intValue] >= 5) {
            NSUInteger tmp = w; w = h; h = tmp;
        }
        [pages addObject:@{@"w":@(w),@"h":@(h)}];
    } else dispatch_sync(renderer,^{
        a.doc = pdf.open(a.bytes.bytes,a.bytes.length,NULL);
        int n = a.doc ? pdf.count(a.doc) : 0;
        if (n <= 0 || n > 100000) return;
        for (int i=0; i<n; i++) {
            float s[2] = {};
            if (!pdf.size(a.doc,i,s) || !isfinite(s[0]) || !isfinite(s[1]) ||
                s[0] <= 0 || s[1] <= 0 || s[0] > 1000000 || s[1] > 1000000) {
                [pages removeAllObjects]; break;
            }
            [pages addObject:@{@"w":@(s[0]),@"h":@(s[1])}];
        }
    });
    a.pages = pages;
    return pages.count ? a : nil;
}

// Only read a bounded batch from a private directory owned by this window.
// Take a copy before the next export can reuse any of the same file names.
static NSString *takePages(TTContext *w, TTDict spec, NSString *dir) {
    if (![w.scratch containsObject:dir] || !TTPDFReady()) return @"";
    NSArray *items = spec[@"items"];
    NSUInteger count = [spec[@"total"] unsignedIntegerValue];
    if (!count || count > 100000 || !items.count || items.count > 8) return @"";
    NSMutableDictionary *images = [NSMutableDictionary dictionary];
    NSMutableArray *sizes = [NSMutableArray array];
    NSUInteger total = 0;
    for (TTDict item in items) {
        NSNumber *index = item[@"page"];
        if (![index isKindOfClass:NSNumber.class] || index.unsignedIntegerValue>=count || images[index]) return @"";
        NSString *file = [NSString stringWithFormat:@"render-%lu.png",index.unsignedLongValue+1];
        NSString *path = [dir stringByAppendingPathComponent:file];
        if (![item[@"path"] isEqual:path] && ![item[@"path"] isEqual:path.stringByResolvingSymlinksInPath]) return @"";
        NSDictionary *attrs = [NSFileManager.defaultManager attributesOfItemAtPath:path error:nil];
        if (![attrs[NSFileType] isEqual:NSFileTypeRegular] || attrs.fileSize > 32*1024*1024) return @"";
        NSData *bytes = [NSData dataWithContentsOfFile:path];
        if (!bytes.length || (total += bytes.length)>64*1024*1024) return @"";
        CGImageSourceRef src = CGImageSourceCreateWithData((__bridge CFDataRef)bytes,NULL);
        if (!src) return @"";
        NSDictionary *meta = CFBridgingRelease(CGImageSourceCopyPropertiesAtIndex(src,0,NULL));
        CFRelease(src);
        NSUInteger width = [meta[(__bridge NSString *)kCGImagePropertyPixelWidth] unsignedIntegerValue];
        NSUInteger height = [meta[(__bridge NSString *)kCGImagePropertyPixelHeight] unsignedIntegerValue];
        if (!width || !height || width>65536 || height>65536 || width*height>120000000) return @"";
        [sizes addObject:@{@"page":index, @"w":@(width*0.5), @"h":@(height*0.5)}];
        images[index] = bytes;
    }
    TTArchive *a = w.archive;
    if (![a.source isEqual:dir] || [spec[@"replace"] boolValue]) {
        a.retired = YES;
        a = [TTArchive new];
        a.source = dir;
        a.images = images;
        w.archive = a;
        discardFrames(w, NO);
    } else {
        // Keep only two neighboring batches. Queued jobs retain their own bytes.
        for (NSNumber *key in a.images) {
            if (images.count >= 16) break;
            if (images[key] || labs(key.longValue-[items[0][@"page"] longValue])>8) continue;
            NSData *page = a.images[key];
            if (total+page.length>64*1024*1024) continue;
            images[key] = page;
            total += page.length;
        }
        a.images = images;
    }
    return TTJSON(@{@"sizes":sizes,@"available":images.allKeys});
}

static NSData *raster(TTArchive *a, TTDict spec, NSData *png) {
    int w = [spec[@"width"] intValue], h = [spec[@"height"] intValue];
    NSUInteger index = [spec[@"index"] unsignedIntegerValue];
    if (!a || a.retired || (!png && index >= a.pages.count) || w < 1 || h < 1 ||
        w > 8192 || h > 8192 || (int64_t)w*h > 18000000) return nil;
    NSMutableData *pixels = [NSMutableData dataWithLength:(NSUInteger)w*h*4];
    if (a.image || png) {
        if (png) memset(pixels.mutableBytes,255,pixels.length);
        CGImageSourceRef source = CGImageSourceCreateWithData((__bridge CFDataRef)(png ?: a.bytes),NULL);
        if (!source) return nil;
        NSDictionary *options = @{(__bridge NSString *)kCGImageSourceCreateThumbnailFromImageAlways:@YES,
                                  (__bridge NSString *)kCGImageSourceCreateThumbnailWithTransform:@YES,
                                  (__bridge NSString *)kCGImageSourceThumbnailMaxPixelSize:@(MAX(w,h))};
        CGImageRef thumb = CGImageSourceCreateThumbnailAtIndex(source,0,(__bridge CFDictionaryRef)options);
        CFRelease(source);
        if (!thumb) return nil;
        CGColorSpaceRef rgb = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        CGContextRef ctx = CGBitmapContextCreate(pixels.mutableBytes,w,h,8,w*4,rgb,(CGBitmapInfo)kCGImageAlphaPremultipliedLast);
        CGColorSpaceRelease(rgb);
        if (ctx) {
            CGContextDrawImage(ctx,CGRectMake(0,0,w,h),thumb);
            CGContextRelease(ctx);
        }
        CGImageRelease(thumb);
        if (!ctx || !png) return ctx ? pixels : nil;
    } else {
    void *page = pdf.page(a.doc,(int)index);
    if (!page) return nil;
    memset(pixels.mutableBytes,255,pixels.length);
    void *bitmap = pdf.bitmap(w,h,4,pixels.mutableBytes,w*4);
    if (bitmap) {
        // FPDF_ANNOT | FPDF_REVERSE_BYTE_ORDER gives Blood UI RGBA pixels.
        pdf.paint(bitmap,page,0,0,w,h,0,0x11);
        pdf.releaseBitmap(bitmap);
    }
    pdf.releasePage(page);
    if (!bitmap) return nil;
    }
    NSArray *bg=spec[@"bg"], *fg=spec[@"fg"];
    if ([bg count] == 3 && [fg count] == 3) {
        uint8_t lut[3][256];
        for (int i=0; i<3; i++) {
            int white = [bg[i] intValue], black = [fg[i] intValue];
            for (int j=0; j<256; j++) lut[i][j] = (uint8_t)(black + ((white-black)*j)/255);
        }
        uint8_t *p = pixels.mutableBytes;
        for (NSUInteger i=0; i<pixels.length; i+=4) {
            p[i] = lut[0][p[i]]; p[i+1] = lut[1][p[i+1]]; p[i+2] = lut[2][p[i+2]];
        }
    }
    return pixels;
}

static void readOutline(void *doc, void *parent, int depth, NSMutableArray *items, int *remaining) {
    if (depth > 32) return;
    for (void *node = pdf.first(doc,parent); node && --*remaining >= 0; node = pdf.next(doc,node)) {
        void *dest = pdf.dest(doc,node);
        int target = dest ? pdf.target(doc,dest) : -1;
        unsigned long n = pdf.title(node,NULL,0);
        if (target >= 0 && n > 2 && n < 8192) {
            NSMutableData *data = [NSMutableData dataWithLength:n];
            if (pdf.title(node,data.mutableBytes,n) == n) {
                NSString *label = [[NSString alloc] initWithBytes:data.bytes length:n-2 encoding:NSUTF16LittleEndianStringEncoding];
                NSString *indent = [@"" stringByPaddingToLength:depth*2 withString:@" " startingAtIndex:0];
                if (label) [items addObject:@{@"label":[indent stringByAppendingString:label], @"detail":[NSString stringWithFormat:@"p. %d",target+1],
                    @"value":@(target+1).stringValue,@"group":@""}];
            }
        }
        readOutline(doc,node,depth+1,items,remaining);
    }
}

static NSString *readPage(TTArchive *a, TTDict spec, BOOL link) {
    int index = [spec[@"index"] intValue];
    if (index < 0 || (NSUInteger)index >= a.pages.count) return @"";
    void *page = pdf.page(a.doc,index);
    if (!page) return @"";
    NSString *value = @"";
    if (link) {
        void *at = pdf.link(page,[spec[@"x"] doubleValue],[a.pages[index][@"h"] doubleValue]-[spec[@"y"] doubleValue]);
        if (at) {
            void *dest = pdf.linkDest(a.doc,at);
            void *action = pdf.action(at);
            if (!dest && action) dest = pdf.actionDest(a.doc,action);
            if (dest) value = @(pdf.target(a.doc,dest)+1).stringValue;
            else if (action) {
                char path[8192] = {};
                unsigned long n = pdf.url(a.doc,action,path,sizeof(path));
                if (n && n <= sizeof(path) && !path[n-1]) value = [NSString stringWithUTF8String:path] ?: @"";
            }
        }
    } else {
        void *text = pdf.text(page);
        int n = text ? pdf.chars(text) : 0;
        NSMutableString *content = [NSMutableString string];
        NSMutableArray *rects = [NSMutableArray array];
        double height = [a.pages[index][@"h"] doubleValue];
        for (int i=0; i<n && i<100000; i++) {
            UTF32Char ch = pdf.unicode(text,i);
            NSString *s = [[NSString alloc] initWithBytes:&ch length:4 encoding:NSUTF32LittleEndianStringEncoding];
            if (!s.length) continue;
            double l=0,r=0,b=0,t=0;
            pdf.box(text,i,&l,&r,&b,&t);
            if (!isfinite(l+r+b+t)) continue;
            [content appendString:s];
            for (NSUInteger k=0; k<s.length; k++) [rects addObject:@[@(l),@(height-t),@(r-l),@(t-b)]];
        }
        if (text) pdf.endText(text);
        value = TTJSON(@{@"text":content,@"rects":rects});
    }
    pdf.releasePage(page);
    return value;
}

NSString *TTPDF(TTContext *w, NSString *op, TTDict data, NSString *body) {
    if ([op isEqual:@"previewPages"]) return takePages(w,data,body);
    BOOL asset = [data isKindOfClass:NSDictionary.class] && [data[@"asset"] boolValue];
    if ([op isEqual:@"pdf"] || [op isEqual:@"image"] || [op isEqual:@"previewClear"]) {
        TTArchive *next = nil;
        if (![op isEqual:@"previewClear"]) {
            next = openDocument(body,[op isEqual:@"image"]);
            if (!next) return @"";
        }
        if (asset) {
            w.assetArchive.retired = YES;
            w.assetArchive = next;
        } else {
            w.archive.retired = YES;
            w.archive = next;
        }
        discardFrames(w, asset);
        return next ? TTJSON(next.pages) : @"";
    }
    TTArchive *a = asset ? w.assetArchive : w.archive;
    if (!a) return @"";
    if ([op isEqual:@"raster"]) {
        __weak TTContext *owner = w;
        NSNumber *token = data[@"token"];
        NSData *png = a.images[data[@"index"]];
        dispatch_async(renderer,^{ @autoreleasepool {
            NSData *texture = raster(a,data,png);
            dispatch_async(dispatch_get_main_queue(),^{
                TTContext *ctx = owner;
                if (!ctx || a != (asset ? ctx.assetArchive : ctx.archive) || a.retired) return;
                if (texture && ctx.frames.count < 16) ctx.frames[token] = texture;
                TTEnqueue(ctx,@"raster",nil,nil,NSMakeRange(0,0),token.unsignedLongLongValue);
            });
        }});
        return @"ok";
    }
    if (!a.doc) return @"";
    if ([op isEqual:@"assetSnapshot"]) {
        if (!asset || ![a.source isEqual:data[@"source"]] || ![w.scratch containsObject:body]) return @"";
        NSString *name = [body stringByAppendingPathComponent:@"print.pdf"];
        return [a.bytes writeToFile:name options:NSDataWritingWithoutOverwriting error:nil] ? @"ok" : @"";
    }
    if ([op isEqual:@"previewOutline"]) {
        NSMutableArray *items = [NSMutableArray array];
        dispatch_sync(renderer,^{ int limit=5000; readOutline(a.doc,NULL,0,items,&limit); });
        return TTJSON(items);
    }
    if ([op isEqual:@"pageText"] || [op isEqual:@"pageLink"]) {
        __block NSString *result;
        dispatch_sync(renderer,^{ result = readPage(a,data,[op isEqual:@"pageLink"]); });
        return result;
    }
    return @"";
}
