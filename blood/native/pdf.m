#import "host.h"
#import <dlfcn.h>
#import <fcntl.h>
#import <sys/mman.h>
#import <sys/stat.h>
#import <unistd.h>

#import <ImageIO/ImageIO.h>
#import <Accelerate/Accelerate.h>

typedef struct { float left, top, right, bottom; } TTLinkRectangle;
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
    void (*endText)(void *);
    int (*characters)(void *);
    unsigned int (*unicode)(void *,int);
    int (*charBox)(void *,int,double *,double *,double *,double *);
    void *(*byName)(void *,const char *);
    void *(*search)(void *,const unsigned short *,unsigned long,int);
    int (*advance)(void *);
    int (*position)(void *);
    int (*length)(void *);
    int (*rectCount)(void *,int,int);
    int (*rect)(void *,int,double *,double *,double *,double *);
    void (*endSearch)(void *);
    unsigned long (*nameCount)(void *);
    void *(*named)(void *, int, void *, long *);
    int (*enumerate)(void *, int *, void **);
    int (*linkRect)(void *, TTLinkRectangle *);
    int (*deviceToPage)(void *, int, int, int, int, int, int, int, double *, double *);
    unsigned long (*view)(void *, unsigned long *, float *);
    unsigned long (*actionType)(void *);
    int (*location)(void *, int *, int *, int *, float *, float *, float *);
    void * (*link)(void *, double, double);
    void * (*linkDest)(void *, void *);
    void * (*action)(void *);
    void * (*actionDest)(void *, void *);
    unsigned long (*url)(void *, void *, void *, unsigned long);
} TTPDFium;
static TTPDFium pdf;
// Tinymist PNGs share the serial rendering queue with PDFs. Decoding
// images does not need the library or its on-disk executable cache.
static dispatch_queue_t renderQueue(void) {
    static dispatch_queue_t queue;
    static dispatch_once_t once;
    dispatch_once(&once, ^{ queue = dispatch_queue_create("tiptoptyp.raster", DISPATCH_QUEUE_SERIAL); });
    return queue;
}

BOOL TTPDFReady(void) {
    static BOOL ready;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        NSString *path = TTPrepareTool(TTBundledTool(@"libpdfium.dylib"));
        if (!path.length) return;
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
        if (!(pdf.endText = dlsym(lib,"FPDFText_ClosePage"))) return;
        if (!(pdf.characters = dlsym(lib,"FPDFText_CountChars"))) return;
        if (!(pdf.unicode = dlsym(lib,"FPDFText_GetUnicode"))) return;
        if (!(pdf.charBox = dlsym(lib,"FPDFText_GetCharBox"))) return;
        if (!(pdf.byName = dlsym(lib,"FPDF_GetNamedDestByName"))) return;
        if (!(pdf.search = dlsym(lib,"FPDFText_FindStart"))) return;
        if (!(pdf.advance = dlsym(lib,"FPDFText_FindNext"))) return;
        if (!(pdf.position = dlsym(lib,"FPDFText_GetSchResultIndex"))) return;
        if (!(pdf.length = dlsym(lib,"FPDFText_GetSchCount"))) return;
        if (!(pdf.rectCount = dlsym(lib,"FPDFText_CountRects"))) return;
        if (!(pdf.rect = dlsym(lib,"FPDFText_GetRect"))) return;
        if (!(pdf.endSearch = dlsym(lib,"FPDFText_FindClose"))) return;
        if (!(pdf.nameCount = dlsym(lib,"FPDF_CountNamedDests"))) return;
        if (!(pdf.named = dlsym(lib,"FPDF_GetNamedDest"))) return;
        if (!(pdf.enumerate = dlsym(lib,"FPDFLink_Enumerate"))) return;
        if (!(pdf.linkRect = dlsym(lib,"FPDFLink_GetAnnotRect"))) return;
        if (!(pdf.deviceToPage = dlsym(lib,"FPDF_DeviceToPage"))) return;
        if (!(pdf.view = dlsym(lib,"FPDFDest_GetView"))) return;
        if (!(pdf.actionType = dlsym(lib,"FPDFAction_GetType"))) return;
        if (!(pdf.location = dlsym(lib,"FPDFDest_GetLocationInPage"))) return;
        if (!(pdf.link = dlsym(lib,"FPDFLink_GetLinkAtPoint"))) return;
        if (!(pdf.linkDest = dlsym(lib,"FPDFLink_GetDest"))) return;
        if (!(pdf.action = dlsym(lib,"FPDFLink_GetAction"))) return;
        if (!(pdf.actionDest = dlsym(lib,"FPDFAction_GetDest"))) return;
        if (!(pdf.url = dlsym(lib,"FPDFAction_GetURIPath"))) return;
        pdf.init();
        ready = YES;
    });
    return ready;
}

// PDFium requires serialized access. The document and its backing storage
// stay together until the last queued raster request drops its reference.
@interface TTArchive : NSObject
@property NSData *bytes;
@property void *doc;
@property NSArray *pages;
@property NSDictionary<NSValue *,id> *destinations;
@property uint64_t tagTicket;
@property NSDictionary<NSNumber *,NSArray *> *tags;
@property BOOL image;
@property NSString *source;
@property NSMutableDictionary<NSNumber *,NSData *> *images;
@property NSDictionary<NSNumber *,TTDict> *densities;
@property (atomic) BOOL retired;
@property (atomic) uint64_t searchID, linkedID, tagRequest;
@property NSUInteger firstPage;
@property uint64_t server, generation;
@property NSUInteger total;
@property TTArchive *index;
@property BOOL rotated;
@property NSData *picture;
@property (copy) dispatch_block_t stopDecode;
@property NSNumber *latestImage;
@end

@implementation TTArchive
- (void)dealloc {
    void *handle = _doc;
    NSData *keep = _bytes;
    if (handle) dispatch_async(renderQueue(), ^{ if (keep.length) pdf.close(handle); });
}
@end

// Even raster tokens belong to the compiled source and odd tokens to a
// standalone asset. Replacing one archive must preserve the other's replies.
static void discardFrames(TTContext *ctx, BOOL asset) {
    for (NSNumber *key in ctx.frames.allKeys)
        if ((key.unsignedLongLongValue & 1) == asset) [ctx.frames removeObjectForKey:key];
}

static TTArchive *archiveFromData(NSString *path, BOOL image, NSData *bytes, NSInteger onlyPage) {
    if (!bytes.length || (!image && !TTPDFReady())) return nil;
    TTArchive *a = [TTArchive new];
    a.bytes = bytes;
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
        if (onlyPage>=0 && (w>8192 || h>8192 || w*h>16777216)) return nil;
        a.rotated = [meta[(__bridge NSString *)kCGImagePropertyOrientation] intValue] > 1;
        if ([meta[(__bridge NSString *)kCGImagePropertyOrientation] intValue] >= 5) {
            NSUInteger tmp = w; w = h; h = tmp;
        }
        [pages addObject:@{@"w":@(w),@"h":@(h)}];
    } else dispatch_sync(renderQueue(),^{
        a.doc = pdf.open(a.bytes.bytes,a.bytes.length,NULL);
        int n = a.doc ? pdf.count(a.doc) : 0;
        if (n <= 0 || n > 100000) return;
        if (onlyPage >= n) return;
        if (onlyPage >= 0) { a.firstPage = (NSUInteger)onlyPage; n = (int)onlyPage+1; }
        for (int i=(int)a.firstPage; i<n; i++) {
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

static TTArchive *openDocument(NSString *path, BOOL image) {
    if (![path isAbsolutePath]) return nil;
    NSDictionary *attrs = [NSFileManager.defaultManager attributesOfItemAtPath:path error:nil];
    if (![attrs[NSFileType] isEqual:NSFileTypeRegular] || attrs.fileSize > 512*1024*1024) return nil;
    return archiveFromData(path,image,[NSData dataWithContentsOfFile:path],-1);
}

// Only read a bounded batch from a private directory owned by this window.
// Take a copy before the next export can reuse any of the same file names.
static NSString *takePages(TTContext *w, TTDict spec, NSString *dir) {
    if (![w.scratch containsObject:dir]) return @"";
    NSArray *items = spec[@"items"];
    NSUInteger count = [spec[@"total"] unsignedIntegerValue];
    if (!count || count > 100000 || !items.count || items.count > 8) return @"";
    NSUInteger ppi = [spec[@"ppi"] unsignedIntegerValue];
    BOOL replace = [spec[@"replace"] boolValue];
    if (ppi < 144 || ppi > 360 || ppi%36 || (ppi > 144 && (replace || items.count != 1))) return @"";
    TTArchive *a = w.archive;
    if (!replace && (![a.source isEqual:dir] || a.total != count ||
        a.server != [spec[@"token"] unsignedLongLongValue] ||
        a.generation != [spec[@"generation"] unsignedLongLongValue])) return @"";
    NSMutableDictionary *densities = [NSMutableDictionary dictionary];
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
        // Keep coordinates from the first export. Fractional page sizes
        // round to slightly different pixel counts at each resolution.
        double wpt = width*72.0/ppi, hpt = height*72.0/ppi;
        TTDict old = replace ? nil : a.densities[index];
        if (ppi > 144 && (!old || width*height > 12000000 || width > 8192 || height > 8192)) return @"";
        if (old) {
            if (fabs([old[@"w"] doubleValue]-wpt) > 1 || fabs([old[@"h"] doubleValue]-hpt) > 1) return @"";
            wpt = [old[@"w"] doubleValue];
            hpt = [old[@"h"] doubleValue];
        }
        [sizes addObject:@{@"page":index, @"w":@(wpt), @"h":@(hpt)}];
        if (old && [old[@"ppi"] unsignedIntegerValue] > ppi && total-bytes.length+a.images[index].length<=64*1024*1024) {
            total = total-bytes.length+a.images[index].length;
            images[index] = a.images[index];
            densities[index] = old;
        } else {
            images[index] = bytes;
            densities[index] = @{@"page":index,@"ppi":@(ppi),@"w":@(wpt),@"h":@(hpt)};
        }
    }
    if (replace) {
        a.retired = YES;
        a = [TTArchive new];
        a.source = dir;
        a.server = [spec[@"token"] unsignedLongLongValue];
        a.generation = [spec[@"generation"] unsignedLongLongValue];
        a.total = count;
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
            densities[key] = a.densities[key];
            total += page.length;
        }
        a.images = images;
    }
    a.densities = densities;
    return TTJSON(@{@"sizes":sizes,@"available":densities.allValues});
}

static void pageColors(uint8_t *p, int w, int h, TTDict spec) {
    NSArray *bg=spec[@"bg"], *fg=spec[@"fg"];
    if ([bg count] != 3 || [fg count] != 3) return;
    uint8_t lut[4][256];
    BOOL identity = YES;
    for (int i=0; i<3; i++) {
        int white = [bg[i] intValue], black = [fg[i] intValue];
        if (white != 255 || black != 0) identity = NO;
        for (int j=0; j<256; j++) lut[i][j] = (uint8_t)(black + ((white-black)*j)/255);
    }
    if (identity) return;
    // vImage applies tables in byte order. The fourth RGBA channel is
    // alpha and must survive even when the page colors are inverted.
    for (int j=0; j<256; j++) lut[3][j] = (uint8_t)j;
    vImage_Buffer rows = {p, (size_t)h, (size_t)w, (size_t)w*4};
    if (vImageTableLookUp_ARGB8888(&rows,&rows,lut[0],lut[1],lut[2],lut[3],kvImageNoFlags) == kvImageNoError) return;
    for (NSUInteger i=0; i<(NSUInteger)w*h*4; i+=4) {
        p[i] = lut[0][p[i]]; p[i+1] = lut[1][p[i+1]]; p[i+2] = lut[2][p[i+2]];
    }
}

// Use PDFium's own page transform in both directions. Sample the unit
// viewport, so pointer motion and annotation edges retain sub-point precision
// even on pages with a non-zero crop origin or an inherited /Rotate.
static CGAffineTransform viewToPage(void *page, double width, double height) {
    double x, y, rightX, rightY, bottomX, bottomY;
    if (!pdf.deviceToPage(page,0,0,1,1,0,0,0,&x,&y) ||
        !pdf.deviceToPage(page,0,0,1,1,0,1,0,&rightX,&rightY) ||
        !pdf.deviceToPage(page,0,0,1,1,0,0,1,&bottomX,&bottomY))
        return CGAffineTransformMake(1,0,0,-1,0,height);
    return CGAffineTransformMake((rightX-x)/width,(rightY-y)/width,
                                 (bottomX-x)/height,(bottomY-y)/height,x,y);
}

// A zoomed page can occupy 72 MB. Give each PDF scratch surface its own
// mapping so the last owner releases it even after a cancelled upload.
static NSData *pdfPixels(TTArchive *a, TTDict spec, NSUInteger index, int w, int h, NSString **projection) {
    void *page = pdf.page(a.doc,(int)(a.firstPage+index));
    if (!page) return nil;
    // Carry the destination's own crop and rotation with the card pixels.
    // A contents page can name hundreds of pages. Never load those pages
    // just to enumerate its links.
    if (projection) {
        TTDict size = a.pages[index];
        CGAffineTransform m = CGAffineTransformInvert(viewToPage(page,[size[@"w"] doubleValue],[size[@"h"] doubleValue]));
        *projection = TTJSON(@{@"a":@(m.a),@"b":@(m.b),@"c":@(m.c),@"d":@(m.d),@"tx":@(m.tx),@"ty":@(m.ty)});
    }
    NSUInteger length = (NSUInteger)w*h*4;
    void *rgba = mmap(NULL,length,PROT_READ|PROT_WRITE,MAP_PRIVATE|MAP_ANON,-1,0);
    if (rgba == MAP_FAILED) {
        pdf.releasePage(page);
        return nil;
    }
    // mmap supplies a transparent canvas. Explicit PDF fills, graphics
    // and the alpha coverage of the glyphs survive the page-color map.
    if (![spec[@"shared_paper"] boolValue]) memset(rgba,255,length);
    void *bitmap = pdf.bitmap(w,h,4,rgba,w*4);
    if (bitmap) {
        // FPDF_ANNOT | FPDF_REVERSE_BYTE_ORDER gives Blood UI RGBA pixels.
        pdf.paint(bitmap,page,0,0,w,h,0,0x11);
        pdf.releaseBitmap(bitmap);
    }
    pdf.releasePage(page);
    if (!bitmap) {
        munmap(rgba,length);
        return nil;
    }
    pageColors(rgba,w,h,spec);
    return [[NSData alloc] initWithBytesNoCopy:rgba length:length deallocator:^(void *bytes, NSUInteger size) {
        munmap(bytes,size);
    }];
}

// Tinymist's per-page PNG renderer flattens the automatic page fill
// onto white (the "fill" export option applies only to merged pages).
// Peel the white matte from the paper and antialiasing at its edge.
// Keep colored page fills, already transparent pixels and the interior
// of colored artwork intact. A PDF has native coverage and skips this.
static inline BOOL paperWhite(const uint8_t *p) {
    return (p[0] & p[1] & p[2]) == 255;
}
static void clearPageMatte(uint8_t *p, int w, int h) {
    const size_t stride = (size_t)w*4, size = stride*h;
    // Leave a custom full-bleed background alone.
    if (!paperWhite(p) && !paperWhite(p+stride-4) &&
        !paperWhite(p+size-stride) && !paperWhite(p+size-4)) return;
    for (size_t i=0; i<size; i+=4) {
        uint8_t *pixel = p+i;
        if (pixel[3] != 255) continue;
        int white = MIN(pixel[0],MIN(pixel[1],pixel[2]));
        if (!white) continue;
        if (white == 255) { pixel[3] = 0; continue; }
        if (!(i >= stride && paperWhite(pixel-stride)) &&
            !(i+stride < size && paperWhite(pixel+stride)) &&
            !(i%stride && paperWhite(pixel-4)) &&
            !((i+4)%stride && paperWhite(pixel+4))) continue;
        int ink = 255-white;
        for (int k=0; k<3; ++k) pixel[k] = ((pixel[k]-white)*255+ink/2)/ink;
        pixel[3] = ink;
    }
}

static NSData *raster(TTArchive *a, TTDict spec, NSData *png, NSString **projection) {
    int w = [spec[@"width"] intValue], h = [spec[@"height"] intValue];
    NSUInteger index = [spec[@"index"] unsignedIntegerValue];
    if (!a || a.retired || (!png && index >= a.pages.count) || w < 1 || h < 1 ||
        w > 8192 || h > 8192 || (int64_t)w*h > 18000000) return nil;
    if (!a.image && !png) return a.doc ? pdfPixels(a,spec,index,w,h,projection) : nil;
    NSMutableData *pixels = [NSMutableData dataWithLength:(NSUInteger)w*h*4];
    BOOL shared=png && [spec[@"shared_paper"] boolValue];
    if (png && !shared) memset(pixels.mutableBytes,255,pixels.length);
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
    if (!ctx) return nil;
    if (!png || shared) {
        // Oriented images and oversized thumbnails use ImageIO. Blood
        // uploads straight-alpha textures, unlike this bitmap context.
        uint8_t *rgba = pixels.mutableBytes;
        for (NSUInteger i=0; i<pixels.length; i+=4) {
            unsigned alpha = rgba[i+3];
            if (alpha && alpha < 255)
                for (int k=0; k<3; k++) rgba[i+k] = MIN(255, (rgba[i+k]*255+alpha/2)/alpha);
        }
        if (!png) return pixels;
        clearPageMatte(rgba,w,h);
    }
    pageColors(pixels.mutableBytes,w,h,spec);
    return pixels;
}

// One outstanding image per window. The thumbnail never replaces a live
// archive, shares its frame tokens or enumerates an entire PDF.
@interface TTThumbnail : NSObject
@property (atomic) BOOL cancelled;
@property uint64_t ticket, owner;
@property NSData *pixels;
@end
@implementation TTThumbnail
@end

void TTCancelThumbnail(TTContext *w, uint64_t ticket) {
    TTThumbnail *job = w.thumbnail;
    if (!job || (ticket && ticket != job.ticket)) return;
    job.cancelled = YES;
    w.thumbnail = nil;
}

NSData *TTTakeThumbnail(TTContext *w, uint64_t ticket) {
    TTThumbnail *job = w.thumbnail;
    if (!job || job.ticket != ticket || job.owner != w.owner) return nil;
    w.thumbnail = nil;
    return job.pixels;
}

// Resolve aliases before deciding whether a TeX extensionless path has
// a unique match. Validate the opened descriptor again before reading.
// F_GETPATH reports /private/var, even when Foundation uses /var.
static NSString *canonicalThumbnailPath(NSString *path) {
    char resolved[PATH_MAX];
    return path.isAbsolutePath && realpath(path.fileSystemRepresentation,resolved) ? @(resolved) : nil;
}
static BOOL thumbnailPath(NSString *path, NSString *prefix) {
    if (![path hasPrefix:prefix] || path.length <= prefix.length) return NO;
    for (NSString *part in [path substringFromIndex:prefix.length].pathComponents) {
        if ([part.lowercaseString isEqual:@".git"] || [part.lowercaseString isEqual:@".tiptoptyp"]) return NO;
    }
    return YES;
}
static NSString *thumbnailTarget(TTDict spec, NSString *prefix) {
    if (!prefix.isAbsolutePath || prefix.length < 2) return nil;
    // Match project_source. A playground can have a .tiptoptyp ancestor,
    // but the root itself and each resolved path below it must be public.
    if ([prefix.lastPathComponent.lowercaseString isEqual:@".tiptoptyp"]) return nil;
    for (NSString *part in prefix.pathComponents) {
        if ([part.lowercaseString isEqual:@".git"]) return nil;
    }
    NSString *match = nil;
    for (NSString *candidate in spec[@"paths"]) {
        if (!candidate.isAbsolutePath || candidate.length > 8192) continue;
        NSString *path = canonicalThumbnailPath(candidate);
        if (!thumbnailPath(path,prefix)) continue;
        struct stat st;
        if (lstat(path.fileSystemRepresentation,&st) || !S_ISREG(st.st_mode)) continue;
        if (match && ![path isEqual:match]) return nil;
        match = path;
    }
    return match;
}
// The workspace and fileStamp use Foundation's path spelling. F_GETPATH
// can report /private/var instead of /var. Canonicalize the root only,
// then refuse any symlink in the remaining path at open time.
static NSString *linkedTarget(TTDict spec, NSString *prefix) {
    NSString *root = [spec[@"root"] stringByAppendingString:@"/"], *path = spec[@"path"];
    if (!prefix.isAbsolutePath || prefix.length<2 || !root.isAbsolutePath || root.length<2 ||
        ![path hasPrefix:root] || path.length>8192) return nil;
    NSString *relative = [path substringFromIndex:root.length];
    for (NSString *part in [relative componentsSeparatedByString:@"/"]) {
        if (!part.length || [part hasPrefix:@"."]) return nil;
    }
    return [prefix stringByAppendingString:relative];
}

static NSData *thumbnailBytes(NSString *path, NSString *prefix, BOOL linked) {
    int flags = linked ? O_NOFOLLOW_ANY : O_NOFOLLOW;
    int fd = open(path.fileSystemRepresentation,O_RDONLY|O_NONBLOCK|flags|O_CLOEXEC);
    if (fd < 0) return nil;
    char actual[PATH_MAX] = {};
    struct stat st;
    NSData *result = nil;
    if (!fstat(fd,&st) && S_ISREG(st.st_mode) && st.st_size > 0 && st.st_size <= (linked ? 8 : 32)*1024*1024 &&
        !fcntl(fd,F_GETPATH,actual) &&
        (linked ? (st.st_nlink == 1 && [path isEqual:@(actual)]) : thumbnailPath(@(actual),prefix))) {
        NSMutableData *bytes = [NSMutableData dataWithLength:(NSUInteger)st.st_size];
        if (pread(fd,bytes.mutableBytes,bytes.length,0) == st.st_size) result = bytes;
    }
    close(fd);
    return result;
}

static NSArray *linkedExcerpt(NSData *data, NSUInteger line) {
    if (!data || !line || memchr(data.bytes,0,data.length)) return nil;
    // Skip unneeded rows in the byte buffer. Bound the excerpt before
    // admitting it to the UI queue, including one very long line.
    const uint8_t *p = data.bytes, *end = p + data.length;
    while (line>1) {
        const uint8_t *next = memchr(p,'\n',end-p);
        if (!next) return nil;
        p = next + 1;
        line--;
    }
    NSMutableArray *out = [NSMutableArray array];
    for (int i=0; i<8 && p<end; i++) {
        const uint8_t *next = memchr(p,'\n',end-p) ?: end;
        const uint8_t *stop = next;
        if (stop>p && stop[-1]=='\r') stop--;
        if (stop-p>1024) {
            stop = p+1024;
            while (stop>p && (*stop & 0xc0)==0x80) stop--;
        }
        NSString *row = [[NSString alloc] initWithBytes:p length:stop-p encoding:NSUTF8StringEncoding];
        if (!row) return nil;
        [out addObject:row];
        if (next==end) break;
        p = next + 1;
    }
    return out;
}

static NSString *requestThumbnail(TTContext *w, TTDict spec, TTArchive *linked) {
    TTThumbnail *job = [TTThumbnail new];
    job.ticket = [spec[@"token"] unsignedLongLongValue];
    job.owner = [spec[@"owner"] unsignedLongLongValue];
    if (!job.ticket) return @"";
    if (linked) {
        if ((job.ticket & 1) != [spec[@"asset"] boolValue]) return @"";
        linked.linkedID = job.ticket;
    } else {
        if (job.owner != w.owner || [spec[@"paths"] count] > 16) return @"";
        TTCancelThumbnail(w,0);
        w.thumbnail = job;
    }
    BOOL (^active)(void) = ^BOOL{
        return !job.cancelled && (!linked || (!linked.retired && linked.linkedID==job.ticket));
    };
    static dispatch_queue_t worker;
    static dispatch_once_t once;
    dispatch_once(&once, ^{ worker = dispatch_queue_create("tiptoptyp.thumbnail",DISPATCH_QUEUE_SERIAL); });
    __weak TTContext *target = w;
    dispatch_async(worker, ^{ @autoreleasepool {
        if (!active()) return;
        NSString *prefix = [canonicalThumbnailPath(spec[@"root"]) stringByAppendingString:@"/"];
        NSString *path = linked ? linkedTarget(spec,prefix) : thumbnailTarget(spec,prefix);
        BOOL text = linked && [spec[@"mode"] isEqual:@"text"];
        NSString *stamp = path && linked ? TTFile(@"fileStamp",nil,spec[@"path"]) : nil;
        if (linked && (!stamp.length || [stamp isEqual:@"missing"])) path = nil;
        if (!active()) return;
        BOOL image = ![path.pathExtension.lowercaseString isEqual:@"pdf"];
        NSData *data = path ? thumbnailBytes(path,prefix,linked != nil) : nil;
        if (!active()) return;
        if (data && linked && ![TTFile(@"fileStamp",nil,spec[@"path"]) isEqual:stamp]) data = nil;
        NSArray *lines = text ? linkedExcerpt(data,[spec[@"line"] unsignedIntegerValue]) : nil;
        NSInteger index = linked && !image ? MAX(0,[spec[@"page"] integerValue]-1) : (image && !linked ? -1 : 0);
        TTArchive *a = data && !text ? archiveFromData(path,image,data,index) : nil;
        NSUInteger width = 0, height = 0;
        __block NSData *pixels = nil;
        if (a && active()) {
            TTDict size = a.pages.firstObject;
            double x = [size[@"w"] doubleValue], y = [size[@"h"] doubleValue];
            double scale = MIN(image ? 1.0 : 2.0,MIN(840.0/x,600.0/y));
            width = MAX(1,lround(x*scale));
            height = MAX(1,lround(y*scale));
            TTDict params = @{@"width":@(width),@"height":@(height)};
            if (image) pixels = raster(a,params,nil,NULL);
            else dispatch_sync(renderQueue(), ^{ if (active()) pixels = raster(a,params,nil,NULL); });
        }
        dispatch_async(dispatch_get_main_queue(), ^{
            TTContext *host = target;
            if (!host || !active()) return;
            if (linked) {
                if (linked != (job.ticket & 1 ? host.assetArchive : host.archive)) return;
                linked.linkedID = 0;
                NSString *kind = lines ? @"text" : @"";
                if (pixels && host.frames.count<16) {
                    host.frames[@(job.ticket)] = pixels;
                    kind = @"image";
                }
                NSString *receipt = kind.length ? TTJSON(@{@"stamp":stamp,@"lines":lines ?: @[]}) : nil;
                TTEnqueue(host,@"pdf.linked",kind,receipt,NSMakeRange(width,height),job.ticket);
                return;
            }
            if (host.thumbnail != job || host.owner != job.owner) return;
            job.pixels = pixels;
            TTEnqueue(host,@"thumbnail",path.lastPathComponent,nil,NSMakeRange(width,height),job.ticket);
        });
    } });
    return @"ok";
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

// Named destinations carry citation identity. A printed number, or even
// the physical location on a page, can be shared by several references.
// Only the serial PDFium queue sees native destination handles.
static NSString *destinationName(TTArchive *a, void *destination) {
    if (!a.destinations) {
        NSMutableDictionary *names = [NSMutableDictionary dictionary];
        unsigned long count = pdf.nameCount(a.doc);
        for (int i = 0; count <= 8192 && i < (int)count && !a.retired; ++i) {
            unichar label[512];
            long n = sizeof(label);
            void *dest = pdf.named(a.doc,i,label,&n);
            if (!dest || n <= 0 || n > (long)sizeof(label) || n % 2) continue;
            NSUInteger length = n/2;
            if (label[length-1] == 0) --length;
            NSString *name = [[NSString alloc] initWithBytes:label length:length*2 encoding:NSUTF16LittleEndianStringEncoding];
            if (!name.length || [name rangeOfCharacterFromSet:NSCharacterSet.controlCharacterSet].location != NSNotFound) continue;
            NSValue *key = [NSValue valueWithPointer:dest];
            names[key] = names[key] ? NSNull.null : (id)name;
        }
        a.destinations = names;
    }
    id result = a.destinations[[NSValue valueWithPointer:destination]];
    return [result isKindOfClass:NSString.class] ? result : @"";
}

static NSString *linkURL(TTArchive *a, void *action, BOOL allowLocal) {
    char path[8192] = {};
    unsigned long n = action ? pdf.url(a.doc,action,path,sizeof(path)) : 0;
    if (!n || n > sizeof(path) || path[n-1] || memchr(path,0,n-1)) return @"";
    NSString *url = [NSString stringWithUTF8String:path];
    if (!url.length || url.length>2048 || [url rangeOfCharacterFromSet:NSCharacterSet.controlCharacterSet].location != NSNotFound) return @"";
    if ([url hasPrefix:@"https://"] || [url hasPrefix:@"http://"]) return url;
    if ([url hasPrefix:@"#"]) return url;
    if (!allowLocal || [url hasPrefix:@"//"] || [url hasPrefix:@"?"] || [url containsString:@"\\"]) return @"";
    NSString *scheme = [NSURLComponents componentsWithString:url].scheme;
    return !scheme.length || [url hasPrefix:@"file:///"] ? url : @"";
}

// Runs only on the serial PDF queue. Resolve a directory once against
// this PDF. A named destination is authoritative even when printed page
// numbers restart after a preface. The tag itself need not be a link.
static void indexEquationTags(TTArchive *a, uint64_t ticket, uint64_t token, NSString *query) {
    a.tagTicket = ticket;
    a.tags = nil;
    if (query.length > 4*1024*1024) return;
    NSArray *probes = TTParse(query);
    if (![probes isKindOfClass:NSArray.class] || probes.count > 4096) return;
    NSMutableDictionary *pages = [NSMutableDictionary dictionary];
    for (TTDict probe in probes) {
        if (a.retired || a.tagRequest!=token) return;
        NSString *anchor = probe[@"anchor"];
        NSInteger page = [probe[@"page"] integerValue] - 1;
        double y = [probe[@"y"] doubleValue];
        void *dest = anchor.length ? pdf.byName(a.doc,anchor.UTF8String) : NULL;
        if (dest) {
            page = pdf.target(a.doc,dest);
            if (page < 0 || page >= (NSInteger)a.pages.count) continue;
            int hx=0,hy=0,hz=0;
            float x=0,base=0,z=0;
            if (pdf.location(dest,&hx,&hy,&hz,&x,&base,&z) && hy && isfinite(base)) {
                y = [a.pages[page][@"h"] doubleValue]-base;
            }
        }
        if (page < 0 || page >= (NSInteger)a.pages.count) continue;
        NSMutableArray *entries = pages[@(page)];
        if (!entries) pages[@(page)] = entries = [NSMutableArray array];
        if (entries.count < 128) {
            [entries addObject:@{@"id":probe[@"id"],@"printed":probe[@"printed"],@"y":@(y)}];
        }
    }
    a.tags = pages;
}

// Reject ordinary prose such as "by (3)." and linked references even if
// the search text matches a number on the same page. A display tag has
// clear space on both sides along its baseline.
static BOOL separatedTag(void *text, int count, int from, int step,
                         double x, double top, double right, double bottom) {
    for (int i=from; i>=0 && i<count && abs(i-from)<12; i+=step) {
        unsigned int c = pdf.unicode(text,i);
        if (c==10 || c==13) break;
        if (c<=32 || c==160) continue;
        double l=0,r=0,b=0,t=0;
        if (!pdf.charBox(text,i,&l,&r,&b,&t) || !isfinite(l+r+b+t)) continue;
        double mid = (t+b)/2;
        double gap = MAX(3.0,(top-bottom)*0.52);
        return mid<bottom || mid>top || r+gap<=x || l>=right+gap;
    }
    return YES;
}

static NSArray *pageEquationTags(TTArchive *a, NSUInteger index, uint64_t ticket, uint64_t token, NSString *query) {
    if (!ticket || !a.doc || a.retired || a.tagRequest!=token || index>=a.pages.count) return @[];
    if (query.length) indexEquationTags(a,ticket,token,query);
    NSArray *probes = a.tags[@(index)];
    if (ticket!=a.tagTicket || !probes.count) return @[];
    void *page = pdf.page(a.doc,(int)index);
    if (!page) return @[];
    void *text = pdf.text(page);
    int count = text ? pdf.characters(text) : 0;
    double h = [a.pages[index][@"h"] doubleValue], w = [a.pages[index][@"w"] doubleValue];
    NSMutableDictionary *results = [NSMutableDictionary dictionary];
    for (TTDict probe in probes) {
        if (a.retired || a.tagRequest!=token || count<1 || count>65536) break;
        NSString *needle = probe[@"printed"];
        if (!needle.length || needle.length>128) continue;
        unichar queryText[129] = {};
        [needle getCharacters:queryText range:NSMakeRange(0,needle.length)];
        void *search = pdf.search(text,queryText,1,0);
        if (!search) continue;
        double at = [probe[@"y"] doubleValue];
        TTDict match = nil;
        int position = -1, remaining = 64;
        while (!a.retired && a.tagRequest==token && pdf.advance(search)) {
            int pos = pdf.position(search), n = pdf.length(search);
            if (pos<0 || n<=0 || pos>count-n || remaining--<=0) { match=nil; break; }
            if (pdf.rectCount(text,pos,n)!=1) continue;
            double x=0,top=0,right=0,bottom=0;
            if (!pdf.rect(text,0,&x,&top,&right,&bottom) || !isfinite(x+top+right+bottom) ||
                x<0 || right>w || right<=x || bottom<0 || top>h || top<=bottom) continue;
            double mid = (top+bottom)*0.5, height = top-bottom;
            if (at>=0 && (h-mid<at-height*0.6 || h-mid>at+MAX(24.0,3.0*height))) continue;
            if (at<0 && x>w*0.37 && right<w*0.63) continue;
            if (pdf.link(page,(x+right)/2,mid) ||
                !separatedTag(text,count,pos-1,-1,x,top,right,bottom) ||
                !separatedTag(text,count,pos+n,1,x,top,right,bottom)) continue;
            if (match) { match=nil; break; }
            position=pos;
            match=@{@"page":@(index+1),@"tag":probe[@"id"],@"y":@(h-top),@"anchor":@"",@"url":@"",
                    @"left":@(x),@"top":@(h-top),@"width":@(right-x),@"height":@(height)};
        }
        pdf.endSearch(search);
        if (match) results[@(position)] = results[@(position)] ? (id)NSNull.null : match;
    }
    if (text) pdf.endText(text);
    pdf.releasePage(page);
    NSMutableArray *tags = [NSMutableArray array];
    for (id item in results.allValues) if (item!=NSNull.null) [tags addObject:item];
    return tags;
}

// PDFium action and destination modes from fpdf_doc.h.
enum { TTGoTo = 1, TTURI = 3, TTFitH = 3, TTFitR = 5, TTFitBH = 7 };

// Resolve only actions within this archive. In particular a remote GoTo
// can carry an apparently valid page number belonging to a different PDF.
static int linkTarget(TTArchive *a, void *link, BOOL allowLocal, void **destination, NSString **url) {
    void *action = pdf.action(link);
    unsigned long type = action ? pdf.actionType(action) : 0;
    if (action && type!=TTGoTo && type!=TTURI) return -1;
    void *dest = pdf.linkDest(a.doc,link);
    if (!dest && type == TTGoTo) dest = pdf.actionDest(a.doc,action);
    if (!dest && type == TTURI) {
        NSString *path = linkURL(a,action,allowLocal);
        if (![path hasPrefix:@"#"]) { *url = path; return -1; }
        NSString *fragment = [[path substringFromIndex:1] componentsSeparatedByString:@"&"].firstObject;
        if ([fragment hasPrefix:@"page="]) {
            NSString *number = [fragment substringFromIndex:5];
            if (!number.length || number.length>6 || strspn(number.UTF8String,"0123456789")!=number.length) return -1;
            NSInteger n = number.integerValue;
            return n>0 && n<=(NSInteger)a.pages.count ? (int)n-1 : -1;
        }
        if ([fragment hasPrefix:@"nameddest="]) fragment = [fragment substringFromIndex:10];
        NSString *name = fragment.stringByRemovingPercentEncoding;
        if (!name.length || [name rangeOfCharacterFromSet:NSCharacterSet.controlCharacterSet].location!=NSNotFound) return -1;
        dest = pdf.byName(a.doc,name.UTF8String);
    }
    int target = dest ? pdf.target(a.doc,dest) : -1;
    if (target<0 || (NSUInteger)target>=a.pages.count) return -1;
    *destination = dest;
    return target;
}

static NSArray *pageLinks(TTArchive *a, NSUInteger index) {
    if (!a.doc || a.retired || index >= a.pages.count) return @[];
    void *page = pdf.page(a.doc,(int)index);
    if (!page) return @[];
    double width = [a.pages[index][@"w"] doubleValue], height = [a.pages[index][@"h"] doubleValue];
    CGAffineTransform toView = CGAffineTransformInvert(viewToPage(page,width,height));
    NSMutableArray *rows = [NSMutableArray array];
    int cursor = 0;
    for (int i = 0; i < 512 && !a.retired; ++i) {
        void *link = NULL;
        if (!pdf.enumerate(page,&cursor,&link) || !link) break;
        TTLinkRectangle r = {};
        if (!pdf.linkRect(link,&r) || !isfinite(r.left) || !isfinite(r.right) || !isfinite(r.top) || !isfinite(r.bottom)) continue;
        CGPoint start = CGPointApplyAffineTransform(CGPointMake(r.left,r.top),toView);
        CGPoint end = CGPointApplyAffineTransform(CGPointMake(r.right,r.bottom),toView);
        double left = MAX(0, MIN(start.x,end.x)), right = MIN(width, MAX(start.x,end.x));
        double top = MAX(0, MIN(start.y,end.y)), bottom = MIN(height, MAX(start.y,end.y));
        if (left >= right || top >= bottom) continue;
        void *dest = NULL;
        NSString *anchor = @"", *url = @"";
        int target = linkTarget(a,link,YES,&dest,&url);
        if (target<0 && !url.length) continue;
        double y = 0, pointX = 0;
        TTDict location = nil;
        BOOL positioned = NO;
        if (dest) {
            anchor = destinationName(a,dest);
            int hx = 0, hy = 0, hz = 0;
            float x = 0, base = 0, z = 0;
            double h = [a.pages[target][@"h"] doubleValue];
            if (pdf.location(dest,&hx,&hy,&hz,&x,&base,&z) && hy && isfinite(base)) {
                positioned = hx && isfinite(x) && x >= 0 && x <= [a.pages[target][@"w"] doubleValue] && base >= 0 && base <= h;
                if (positioned) pointX = x;
                location = @{@"x":@(hx && isfinite(x) ? x : 0), @"y":@(base)};
            } else {
                unsigned long n = 0;
                float params[4] = {};
                unsigned long mode = pdf.view(dest,&n,params);
                if ((mode==TTFitH || mode==TTFitBH) && n==1 && isfinite(params[0])) {
                    base = params[0];
                    location = @{@"x":@0, @"y":@(base)};
                } else if (mode==TTFitR && n==4 && isfinite(params[0]) && isfinite(params[3])) {
                    base = params[3];
                    location = @{@"x":@(params[0]), @"y":@(base)};
                } else base = h;
            }
            if (isfinite(base)) y = MAX(0, MIN(h,h-base));
        }
        TTDict size = target >= 0 ? a.pages[target] : nil;
        [rows addObject:@{@"page":@(target+1),@"y":@(y),@"anchor":anchor,@"url":url,
            @"location":location ?: NSNull.null,@"target_x":@(pointX),@"positioned":@(positioned),@"target_w":size[@"w"] ?: @0,@"target_h":size[@"h"] ?: @0,
            @"left":@(left),@"top":@(top),@"width":@(right-left),@"height":@(bottom-top)}];
    }
    pdf.releasePage(page);
    return rows;
}

static NSString *readLink(TTArchive *a, TTDict spec) {
    int index = [spec[@"index"] intValue];
    if (index < 0 || (NSUInteger)index >= a.pages.count) return @"";
    void *page = pdf.page(a.doc,index);
    if (!page) return @"";
    NSString *value = @"";
    TTDict size = a.pages[index];
    CGPoint point = CGPointMake([spec[@"x"] doubleValue],[spec[@"y"] doubleValue]);
    point = CGPointApplyAffineTransform(point,viewToPage(page,[size[@"w"] doubleValue],[size[@"h"] doubleValue]));
    void *at = pdf.link(page,point.x,point.y);
    if (at) {
        void *dest = NULL;
        int target = linkTarget(a,at,NO,&dest,&value);
        if (target>=0) value = @(target+1).stringValue;
    }
    pdf.releasePage(page);
    return value;
}

// Share the same serial PDFium queue as raster work. Small batches let
// visible pages through between searches. Cancellation is scoped to this
// archive, so a stale callback cannot replace a newer query's results.
static void findPages(TTContext *context, TTArchive *owner, TTArchive *doc, uint64_t token,
                      NSData *query, BOOL sensitive, NSUInteger start, NSMutableArray *found, NSUInteger left) {
    __weak TTContext *weak = context;
    dispatch_async(renderQueue(), ^{ @autoreleasepool {
        NSUInteger next = start;
        NSUInteger remaining = left;
        BOOL capped = NO;
        while (next < doc.pages.count && next < start + 4 && !capped) {
            if (owner.retired || owner.searchID != token) return;
            NSUInteger index = next++;
            void *page = pdf.page(doc.doc, (int)index);
            if (!page) continue;
            void *text = pdf.text(page);
            void *search = text ? pdf.search(text,query.bytes,sensitive ? 1 : 0,0) : NULL;
            double height = [doc.pages[index][@"h"] doubleValue];
            int previous = -1;
            while (search && !owner.retired && owner.searchID == token && pdf.advance(search)) {
                int pos = pdf.position(search), n = pdf.length(search);
                if (pos <= previous || n <= 0) break;
                previous = pos;
                int count = pdf.rectCount(text,pos,n);
                if (count < 1) continue;
                if (found.count >= 5000 || (NSUInteger)count > remaining) { capped = YES; break; }
                NSMutableArray *boxes = [NSMutableArray arrayWithCapacity:count];
                for (int i=0; i<count; i++) {
                    double x=0,top=0,right=0,bottom=0;
                    if (!pdf.rect(text,i,&x,&top,&right,&bottom) || !isfinite(x+top+right+bottom) ||
                        right<=x || top<=bottom || fabs(x)+fabs(top)+fabs(right)+fabs(bottom)>1e7) continue;
                    [boxes addObject:@{@"x":@(x),@"y":@(height-top),@"w":@(right-x),@"h":@(top-bottom)}];
                }
                if (boxes.count) {
                    remaining -= boxes.count;
                    [found addObject:@{@"page":@(index+1),@"boxes":boxes}];
                }
            }
            if (search) pdf.endSearch(search);
            if (text) pdf.endText(text);
            pdf.releasePage(page);
        }
        if (owner.retired || owner.searchID != token) return;
        NSString *result = capped || next >= doc.pages.count ? TTJSON(@{@"hits":found,@"limited":@(capped)}) : nil;
        dispatch_async(dispatch_get_main_queue(), ^{
            TTContext *w = weak;
            if (!w || owner.retired || owner.searchID != token ||
                owner != (token & 1 ? w.assetArchive : w.archive)) return;
            if (!result) {
                findPages(w,owner,doc,token,query,sensitive,next,found,remaining);
                return;
            }
            owner.searchID = 0;
            TTEnqueue(w,@"pdf.matches",nil,result,NSMakeRange(0,0),token);
        });
    }});
}

static void acceptPicture(TTContext *ctx, TTArchive *a, NSData *rgba) {
    if (!ctx || ctx.assetArchive != a || a.retired) return;
    NSNumber *ticket = a.latestImage;
    a.latestImage = nil;
    if (rgba && ctx.frames.count < 16) ctx.frames[ticket] = rgba;
    TTEnqueue(ctx,@"raster",nil,nil,NSMakeRange(0,0),ticket.unsignedLongLongValue);
}

static void requestPicture(TTContext *w, TTArchive *a, TTDict data) {
    a.latestImage = data[@"token"];
    if (a.picture) { acceptPicture(w,a,a.picture); return; }
    if (a.stopDecode) return;
    __weak TTContext *owner = w;
    NSUInteger width = [data[@"width"] unsignedIntegerValue], height = [data[@"height"] unsignedIntegerValue];
    void (^finish)(NSData *) = ^(NSData *rgba) {
        if (a.retired) return;
        if (rgba) {
            a.stopDecode = nil;
            a.picture = rgba;
            acceptPicture(owner,a,rgba);
            return;
        }
        dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED,0),^{
            NSData *pixels = a.retired ? nil : raster(a,data,nil,NULL);
            dispatch_async(dispatch_get_main_queue(),^{
                a.stopDecode = nil;
                a.picture = pixels;
                acceptPicture(owner,a,pixels);
            });
        });
    };
    if (!a.rotated && width && height && width<=8192 && height<=8192 && width*height<=18000000 &&
        width==[a.pages[0][@"w"] unsignedIntegerValue] && height==[a.pages[0][@"h"] unsignedIntegerValue] &&
        a.bytes.length<=64*1024*1024) {
        a.stopDecode = TTDecodePicture(w,a.bytes,a.latestImage,width,height,finish);
    } else {
        a.stopDecode = ^{};
        finish(nil);
    }
}

// Private, provisional PDF. Read on a serial worker so switching tabs
// cannot fan out into many simultaneous large reads. The active archive
// remains untouched until Blood admits this exact ticket.
static NSString *requestSeed(TTContext *w, TTDict spec) {
    NSString *path = spec[@"path"];
    uint64_t ticket = [spec[@"ticket"] unsignedLongLongValue];
    if (!ticket || !path.isAbsolutePath || ![path.pathExtension isEqual:@"pdf"]) return @"";
    static dispatch_queue_t worker;
    static dispatch_once_t once;
    dispatch_once(&once, ^{ worker = dispatch_queue_create("tiptoptyp.preview.seed",DISPATCH_QUEUE_SERIAL); });
    w.seedTicket = ticket;
    __weak TTContext *weak = w;
    dispatch_async(worker, ^{ @autoreleasepool {
        if (weak.seedTicket != ticket) return;
        int fd = open(path.fileSystemRepresentation,O_RDONLY|O_NONBLOCK|O_NOFOLLOW|O_CLOEXEC);
        struct stat st;
        NSMutableData *bytes = nil;
        if (fd >= 0 && !fstat(fd,&st) && S_ISREG(st.st_mode) && st.st_size > 0 && st.st_size <= 512*1024*1024) {
            bytes = [NSMutableData dataWithCapacity:MIN(st.st_size,1024*1024)];
            uint8_t buffer[65536];
            while (bytes.length < (NSUInteger)st.st_size && weak.seedTicket == ticket) {
                ssize_t size = read(fd,buffer,MIN(sizeof(buffer),(NSUInteger)st.st_size-bytes.length));
                if (size <= 0) { bytes = nil; break; }
                [bytes appendBytes:buffer length:(NSUInteger)size];
            }
        }
        if (fd >= 0) close(fd);
        if (weak.seedTicket != ticket) return;
        TTArchive *a = archiveFromData(path,NO,bytes,-1);
        dispatch_async(dispatch_get_main_queue(), ^{
            TTContext *ctx = weak;
            if (ctx.seedTicket != ticket) return;
            ctx.seedArchive = a;
            TTEnqueue(ctx,@"pdf.seed",nil,nil,NSMakeRange(0,0),ticket);
        });
    }});
    return @"ok";
}

NSString *TTPDF(TTContext *w, NSString *op, TTDict data, NSString *body) {
    if ([op isEqual:@"pdf.seed"]) return requestSeed(w,data);
    if ([op isEqual:@"pdf.cancelSeed"]) { w.seedTicket = 0; w.seedArchive = nil; return @""; }
    if ([op isEqual:@"thumbnail"]) return requestThumbnail(w,data,nil);
    if ([op isEqual:@"previewPages"]) return takePages(w,data,body);
    BOOL asset = [data isKindOfClass:NSDictionary.class] && [data[@"asset"] boolValue];
    BOOL seed = [op isEqual:@"pdf.takeSeed"];
    if (seed || [op isEqual:@"pdf"] || [op isEqual:@"image"] || [op isEqual:@"previewClear"]) {
        TTArchive *next = nil;
        if (seed) {
            if (asset || !w.seedTicket || w.seedTicket != [data[@"ticket"] unsignedLongLongValue]) return @"";
            next = w.seedArchive;
            w.seedTicket = 0;
            w.seedArchive = nil;
            if (![next.source isEqual:body]) return @"";
        } else if (![op isEqual:@"previewClear"]) {
            next = openDocument(body,[op isEqual:@"image"]);
            if (!next) return @"";
        }
        if (asset) {
            w.assetArchive.retired = YES;
            if (w.assetArchive.stopDecode) w.assetArchive.stopDecode();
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
    if ([op isEqual:@"linkedRead"]) return requestThumbnail(w,data,a);
    if ([op isEqual:@"linkedStop"]) {
        if (a.linkedID == [data[@"token"] unsignedLongLongValue]) a.linkedID = 0;
        return @"";
    }
    if ([op isEqual:@"searchIndex"]) {
        if (!a.images || a.server != [data[@"server"] unsignedLongLongValue] ||
            a.generation != [data[@"generation"] unsignedLongLongValue] ||
            ![w.scratch containsObject:body.stringByDeletingLastPathComponent]) return @"";
        if (a.index) return @"ok";
        TTArchive *doc = openDocument(body,NO);
        if (!doc || doc.pages.count != a.total) return @"";
        for (NSNumber *page in a.images) {
            TTDict logical = a.densities[page], size = doc.pages[page.unsignedIntegerValue];
            if (!logical || fabs([logical[@"w"] doubleValue] - [size[@"w"] doubleValue])>1 ||
                fabs([logical[@"h"] doubleValue] - [size[@"h"] doubleValue])>1) return @"";
        }
        a.index = doc;
        return @"ok";
    }
    if ([op isEqual:@"searchStop"]) {
        a.searchID = 0;
        return @"";
    }
    if ([op isEqual:@"searchPages"]) {
        TTArchive *doc = a.doc ? a : a.index;
        if (!doc.doc) return a.images ? @"index" : @"";
        uint64_t token = [data[@"request"] unsignedLongLongValue];
        if (!token || (token & 1) != asset || !body.length || body.length > 4096) return @"";
        NSMutableData *utf16 = [NSMutableData dataWithLength:2*(body.length + 1)];
        [body getCharacters:utf16.mutableBytes range:NSMakeRange(0,body.length)];
        a.searchID = token;
        findPages(w,a,doc,token,utf16,[data[@"sensitive"] boolValue],0,[NSMutableArray array],8192);
        return @"ok";
    }
    if ([op isEqual:@"pdfEquationsStop"]) {
        TTArchive *doc = a.doc ? a : a.index;
        if (doc.tagRequest==[data[@"token"] unsignedLongLongValue]) doc.tagRequest=0;
        return @"";
    }
    BOOL equations = [op isEqual:@"pdfEquations"];
    if (equations || [op isEqual:@"pdfLinks"]) {
        NSUInteger index = [data[@"index"] unsignedIntegerValue];
        uint64_t token = [data[@"token"] unsignedLongLongValue];
        TTArchive *doc = a.doc ? a : a.index;
        if (!doc.doc || index >= doc.pages.count || !token || (token&1)!=asset) return @"";
        if (equations) doc.tagRequest=token;
        __weak TTContext *weak = w;
        dispatch_async(renderQueue(), ^{ @autoreleasepool {
            NSString *payload = TTJSON(equations
                ? pageEquationTags(doc,index,[data[@"directory"] unsignedLongLongValue],token,body)
                : pageLinks(doc,index));
            dispatch_async(dispatch_get_main_queue(),^{
                TTContext *ctx = weak;
                if (!ctx || a != (asset ? ctx.assetArchive : ctx.archive) || a.retired) return;
                if (equations && doc.tagRequest!=token) return;
                TTEnqueue(ctx,@"pdf.links",nil,payload,NSMakeRange(index,0),token);
            });
        }});
        return @"ok";
    }
    if ([op isEqual:@"raster"]) {
        if (a.image) { requestPicture(w,a,data); return @"ok"; }
        __weak TTContext *owner = w;
        NSNumber *token = data[@"token"];
        // A card can point outside the currently streamed page range.
        // Render it from the exact edition that supplied its annotation.
        TTArchive *doc = [data[@"card"] unsignedLongLongValue] != 0 && a.index ? a.index : a;
        NSData *png = doc.images[data[@"index"]];
        dispatch_async(renderQueue(),^{ @autoreleasepool {
            NSString *projection = nil;
            BOOL readerCard = asset && [data[@"card"] unsignedLongLongValue]!=0;
            NSData *texture = readerCard ? raster(doc,data,png,&projection) : raster(doc,data,png,NULL);
            dispatch_async(dispatch_get_main_queue(),^{
                TTContext *ctx = owner;
                if (!ctx || a != (asset ? ctx.assetArchive : ctx.archive) || a.retired) return;
                if (texture && ctx.frames.count < 16) ctx.frames[token] = texture;
                TTEnqueue(ctx,@"raster",nil,projection,NSMakeRange(0,0),token.unsignedLongLongValue);
            });
        }});
        return @"ok";
    }
    if (!a.doc && a.index && ([op isEqual:@"previewOutline"] || [op isEqual:@"pageLink"])) a = a.index;
    if (!a.doc) return [op isEqual:@"previewOutline"] && a.images ? @"index" : @"";
    if ([op isEqual:@"assetSnapshot"]) {
        if (!asset || ![a.source isEqual:data[@"source"]] || ![w.scratch containsObject:body]) return @"";
        NSString *name = [body stringByAppendingPathComponent:@"print.pdf"];
        return [a.bytes writeToFile:name options:NSDataWritingWithoutOverwriting error:nil] ? @"ok" : @"";
    }
    if ([op isEqual:@"previewOutline"]) {
        NSMutableArray *items = [NSMutableArray array];
        dispatch_sync(renderQueue(),^{ int limit=5000; readOutline(a.doc,NULL,0,items,&limit); });
        return TTJSON(items);
    }
    if ([op isEqual:@"pageLink"]) {
        __block NSString *result;
        dispatch_sync(renderQueue(),^{ result = readLink(a,data); });
        return result;
    }
    return @"";
}
