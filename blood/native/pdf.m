#import "host.h"
#import <dlfcn.h>

// PDFium is the only rasterizer. PDFKit supplies the system print protocol,
// text selections, annotations and outline destinations in page coordinates.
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
        pdf.init();
        renderer = dispatch_queue_create("tiptoptyp.pdfium", DISPATCH_QUEUE_SERIAL);
    });
    return renderer != nil;
}

@interface TTArchive : NSObject
@property NSData *data;
@property void *handle;
- (instancetype)initWithData:(NSData *)data count:(NSUInteger)count;
- (NSImage *)render:(NSUInteger)index width:(int)width height:(int)height palette:(NSArray *)palette;
@end
@implementation TTArchive
- (instancetype)initWithData:(NSData *)data count:(NSUInteger)count {
    if (!(self = [super init]) || !count || !data || !TTPDFReady()) return nil;
    _data = data;
    __block BOOL valid = NO;
    dispatch_sync(renderer, ^{
        self.handle = pdf.open(data.bytes, data.length, NULL);
        valid = self.handle && pdf.count(self.handle) == count;
    });
    return valid ? self : nil;
}
- (NSImage *)render:(NSUInteger)index width:(int)width height:(int)height palette:(NSArray *)palette {
    if (width < 1 || height < 1 || width > 8192 || height > 8192 || (int64_t)width * height > 18000000) return nil;
    void *page = pdf.page(self.handle, (int)index);
    if (!page) return nil;
    NSMutableData *pixels = [NSMutableData dataWithLength:(NSUInteger)width * height * 4];
    memset(pixels.mutableBytes, 255, pixels.length);
    void *bitmap = pdf.bitmap(width, height, 4, pixels.mutableBytes, width * 4);
    if (!bitmap) { pdf.releasePage(page); return nil; }
    pdf.paint(bitmap, page, 0, 0, width, height, 0, 1);
    pdf.releaseBitmap(bitmap);
    pdf.releasePage(page);
    if (palette.count == 2) {
        uint8_t lut[3][256];
        for (int i = 0; i < 3; i++) {
            int white = [palette[0][2-i] intValue], black = [palette[1][2-i] intValue];
            for (int j = 0; j < 256; j++) lut[i][j] = (uint8_t)(black + ((white - black) * j) / 255);
        }
        uint8_t *p = pixels.mutableBytes;
        for (NSUInteger i = 0; i < pixels.length; i += 4) {
            p[i] = lut[0][p[i]]; p[i+1] = lut[1][p[i+1]]; p[i+2] = lut[2][p[i+2]];
        }
    }
    CGColorSpaceRef rgb = CGColorSpaceCreateDeviceRGB();
    CGDataProviderRef provider = CGDataProviderCreateWithCFData((__bridge CFDataRef)pixels);
    CGImageRef cg = CGImageCreate(width, height, 8, 32, width * 4, rgb,
        kCGBitmapByteOrder32Little | kCGImageAlphaNoneSkipFirst, provider, NULL, false, kCGRenderingIntentDefault);
    NSImage *image = cg ? [[NSImage alloc] initWithCGImage:cg size:NSMakeSize(width, height)] : nil;
    if (cg) CGImageRelease(cg);
    CGDataProviderRelease(provider);
    CGColorSpaceRelease(rgb);
    return image;
}
- (void)dealloc {
    void *handle = _handle;
    NSData *bytes = _data;
    if (handle) dispatch_async(renderer, ^{ if (bytes.length) pdf.close(handle); });
}
@end

@interface TTPaper ()
@property TTArchive *archive;
@property NSArray<NSValue *> *rects;
@property NSCache<NSNumber *, NSImage *> *images;
@property NSSet<NSNumber *> *demand;
@property BOOL running;
@property NSUInteger generation;
@property CGFloat factor;
@property PDFSelection *selection;
@property NSPoint dragOrigin;
@property NSInteger dragPage;
@property NSMutableArray<NSValue *> *back, *forward;
@end
@implementation TTPaper
- (instancetype)initWithPDF:(NSData *)data {
    if (!(self = [super initWithFrame:NSZeroRect])) return nil;
    _document = [[PDFDocument alloc] initWithData:data];
    if (!_document || _document.isLocked || !_document.pageCount || _document.pageCount > 100000) return nil;
    _archive = [[TTArchive alloc] initWithData:data count:_document.pageCount];
    if (!_archive) return nil;
    _zoom = 1;
    _fit = YES;
    _images = [NSCache new];
    _images.totalCostLimit = 96 * 1024 * 1024;
    _back = [NSMutableArray array];
    _forward = [NSMutableArray array];
    _dragPage = -1;
    return self;
}
- (BOOL)isFlipped { return YES; }
- (BOOL)acceptsFirstResponder { return YES; }
- (NSUInteger)pageAt:(CGFloat)y {
    NSUInteger lo = 0, hi = self.rects.count;
    while (lo < hi) {
        NSUInteger mid = (lo + hi) / 2;
        if (NSMaxY(self.rects[mid].rectValue) < y) lo = mid + 1;
        else hi = mid;
    }
    return MIN(lo, MAX(1, self.rects.count) - 1);
}
- (NSUInteger)currentPage { return [self pageAt:NSMinY(self.visibleRect) + 28] + 1; }
- (void)reflow {
    NSSize size = self.enclosingScrollView.contentSize;
    if (size.width < 2 || size.height < 2) return;
    CGFloat maxWidth = 1;
    NSUInteger n = self.document.pageCount;
    for (NSUInteger i = 0; i < n; i++) {
        NSRect box = [[self.document pageAtIndex:i] boundsForBox:kPDFDisplayBoxCropBox];
        maxWidth = MAX(maxWidth, box.size.width);
    }
    CGFloat scale = self.fit ? MAX(0.01, (size.width - 32) / maxWidth) : self.zoom;
    NSPoint origin = self.visibleRect.origin;
    CGFloat anchor = self.factor > 0 ? origin.y / self.factor : 0;
    if (self.factor != scale) {
        self.generation++;
        [self.images removeAllObjects];
    }
    self.zoom = self.factor = scale;
    CGFloat width = MAX(size.width, maxWidth * scale + 32);
    CGFloat y = 14;
    NSMutableArray *rects = [NSMutableArray arrayWithCapacity:n];
    for (NSUInteger i = 0; i < n; i++) {
        NSRect box = [[self.document pageAtIndex:i] boundsForBox:kPDFDisplayBoxCropBox];
        CGFloat w = MAX(1, box.size.width * scale), h = MAX(1, box.size.height * scale);
        [rects addObject:[NSValue valueWithRect:NSMakeRect((width - w) / 2, y, w, h)]];
        y += h + 14;
    }
    self.rects = rects;
    [self setFrameSize:NSMakeSize(width, MAX(y, size.height))];
    [self scrollPoint:NSMakePoint(origin.x, anchor * scale)];
    [self setNeedsDisplay:YES];
}
- (void)setPalette:(NSArray *)palette {
    if ([_palette isEqual:palette]) return;
    _palette = palette.copy;
    self.generation++;
    [self.images removeAllObjects];
    [self setNeedsDisplay:YES];
}
- (void)requestPage {
    if (self.running || !self.rects.count) return;
    NSNumber *index;
    for (NSNumber *candidate in self.demand) {
        if (![self.images objectForKey:candidate]) { index = candidate; break; }
    }
    if (!index || index.unsignedIntegerValue >= self.rects.count) return;
    NSRect page = self.rects[index.unsignedIntegerValue].rectValue;
    CGFloat ratio = MIN(self.window.backingScaleFactor ?: 2, MIN(4096.0 / MAX(1, NSWidth(page)), 4096.0 / MAX(1, NSHeight(page))));
    int w = MAX(1, (int)floor(NSWidth(page) * ratio)), h = MAX(1, (int)floor(NSHeight(page) * ratio));
    NSUInteger generation = self.generation;
    NSArray *palette = self.palette;
    TTArchive *archive = self.archive;
    self.running = YES;
    __weak TTPaper *weak = self;
    dispatch_async(renderer, ^{
        @autoreleasepool {
            NSImage *image = [archive render:index.unsignedIntegerValue width:w height:h palette:palette];
            dispatch_async(dispatch_get_main_queue(), ^{
                TTPaper *paper = weak;
                paper.running = NO;
                if (!paper) return;
                if (paper.generation == generation) {
                    if (!image) { [paper.host perform:@"preview.error" value:@"PDFium could not render the page"]; return; }
                    [paper.images setObject:image forKey:index cost:(NSUInteger)w * h * 4];
                    [paper setNeedsDisplayInRect:page];
                    if (!paper.painted) {
                        paper.painted = YES;
                        [paper.host perform:@"pdf.painted" value:nil];
                    }
                }
                [paper requestPage];
            });
        }
    });
}
- (NSRect)viewRect:(NSRect)box page:(NSUInteger)index {
    NSRect rect = self.rects[index].rectValue;
    NSRect media = [[self.document pageAtIndex:index] boundsForBox:kPDFDisplayBoxCropBox];
    return NSMakeRect(NSMinX(rect) + (NSMinX(box) - NSMinX(media)) * self.factor,
                      NSMinY(rect) + (NSMaxY(media) - NSMaxY(box)) * self.factor,
                      NSWidth(box) * self.factor, NSHeight(box) * self.factor);
}
- (NSPoint)pdfPoint:(NSPoint)p page:(NSUInteger)i {
    NSRect rect = self.rects[i].rectValue;
    NSRect media = [[self.document pageAtIndex:i] boundsForBox:kPDFDisplayBoxCropBox];
    return NSMakePoint(NSMinX(media) + (p.x - rect.origin.x) / self.factor, NSMaxY(media) - (p.y - rect.origin.y) / self.factor);
}
- (void)drawRect:(NSRect)dirty {
    [NSColor.controlBackgroundColor setFill];
    NSRectFill(dirty);
    if (!self.rects.count) return;
    NSRect visible = self.visibleRect;
    NSMutableSet *demand = [NSMutableSet set];
    for (NSUInteger i = [self pageAt:NSMinY(visible)]; i < self.rects.count && demand.count < 32; i++) {
        NSRect r = self.rects[i].rectValue;
        if (NSMinY(r) > NSMaxY(visible)) break;
        [demand addObject:@(i)];
        if (!NSIntersectsRect(r, dirty)) continue;
        NSImage *img = [self.images objectForKey:@(i)];
        if (img) [img drawInRect:r fromRect:NSZeroRect operation:NSCompositingOperationCopy fraction:1 respectFlipped:YES hints:nil];
        else { [NSColor.windowBackgroundColor setFill]; NSRectFill(r); }
        PDFPage *page = [self.document pageAtIndex:i];
        for (PDFSelection *line in self.selection.selectionsByLine) {
            if (![line.pages containsObject:page]) continue;
            [[NSColor.controlAccentColor colorWithAlphaComponent:0.32] setFill];
            NSRectFillUsingOperation([self viewRect:[line boundsForPage:page] page:i], NSCompositingOperationSourceOver);
        }
    }
    self.demand = demand;
    [self requestPage];
}
- (void)navigate:(NSPoint)p {
    if (self.back.count >= 128) [self.back removeObjectAtIndex:0];
    [self.back addObject:[NSValue valueWithPoint:self.visibleRect.origin]];
    [self.forward removeAllObjects];
    [self scrollPoint:p];
}
- (void)visit:(NSUInteger)oneBased {
    if (oneBased > 0 && oneBased <= self.rects.count)
        [self navigate:NSMakePoint(0, MAX(0, NSMinY(self.rects[oneBased - 1].rectValue) - 10))];
}
- (void)jump:(NSUInteger)page x:(CGFloat)x y:(CGFloat)y {
    if (!page || page > self.rects.count) return;
    NSRect r = self.rects[page - 1].rectValue;
    [self navigate:NSMakePoint(MAX(0, NSMinX(r) + x * self.factor - NSWidth(self.visibleRect)/2),
                               MAX(0, NSMinY(r) + y * self.factor - NSHeight(self.visibleRect)/3))];
}
- (void)history:(BOOL)forward {
    NSMutableArray *from = forward ? self.forward : self.back, *to = forward ? self.back : self.forward;
    if (!from.count) return;
    [to addObject:[NSValue valueWithPoint:self.visibleRect.origin]];
    [self scrollPoint:[from.lastObject pointValue]];
    [from removeLastObject];
}
- (void)magnifyWithEvent:(NSEvent *)event {
    self.fit = NO;
    self.zoom = MAX(0.1, MIN(8, self.zoom * (1 + event.magnification)));
    [self reflow];
}
- (void)scrollWheel:(NSEvent *)event {
    if (event.modifierFlags & NSEventModifierFlagCommand) {
        self.fit = NO;
        self.zoom = MAX(0.1, MIN(8, self.zoom * exp(event.scrollingDeltaY * 0.01)));
        [self reflow];
    } else [super scrollWheel:event];
}
- (void)mouseDown:(NSEvent *)event {
    [self.window makeFirstResponder:self];
    if (!self.rects.count) return;
    self.dragOrigin = [self convertPoint:event.locationInWindow fromView:nil];
    NSUInteger i = [self pageAt:self.dragOrigin.y];
    self.dragPage = NSPointInRect(self.dragOrigin, self.rects[i].rectValue) ? (NSInteger)i : -1;
    self.selection = nil;
    [self setNeedsDisplay:YES];
}
- (void)mouseDragged:(NSEvent *)event {
    if (self.dragPage < 0) return;
    NSPoint p = [self convertPoint:event.locationInWindow fromView:nil];
    PDFPage *page = [self.document pageAtIndex:self.dragPage];
    self.selection = [page selectionFromPoint:[self pdfPoint:self.dragOrigin page:self.dragPage] toPoint:[self pdfPoint:p page:self.dragPage]];
    [self setNeedsDisplay:YES];
}
- (void)mouseUp:(NSEvent *)event {
    if (self.dragPage < 0 || self.selection.string.length) return;
    NSUInteger i = self.dragPage;
    self.dragPage = -1;
    PDFPage *page = [self.document pageAtIndex:i];
    NSPoint pt = [self pdfPoint:self.dragOrigin page:i];
    PDFAnnotation *link = [page annotationAtPoint:pt];
    PDFDestination *destination = link.destination;
    if (!destination && [link.action isKindOfClass:PDFActionGoTo.class]) destination = [(PDFActionGoTo *)link.action destination];
    if (destination.page) {
        [self visit:[self.document indexForPage:destination.page] + 1];
        return;
    }
    if (link.URL && [@[@"https", @"http", @"mailto"] containsObject:link.URL.scheme.lowercaseString]) {
        [NSWorkspace.sharedWorkspace openURL:link.URL];
        return;
    }
    NSString *gesture = event.modifierFlags & NSEventModifierFlagCommand ? @"ModifierClick" : event.clickCount > 1 ? @"DoubleClick" : @"Click";
    CGFloat top = NSMaxY([page boundsForBox:kPDFDisplayBoxCropBox]) - pt.y;
    [self.host perform:@"pdf.click" value:TTJSON(@{@"page":@(i+1), @"x":@(MAX(0, (int)pt.x)), @"y":@(MAX(0, (int)top)), @"gesture":gesture})];
}
- (void)copy:(id)sender {
    NSString *text = self.selection.string;
    if (!text.length) return;
    [NSPasteboard.generalPasteboard clearContents];
    [NSPasteboard.generalPasteboard setString:text forType:NSPasteboardTypeString];
}
- (void)selectAll:(id)sender {
    PDFPage *page = [self.document pageAtIndex:self.currentPage - 1];
    self.selection = [page selectionForRange:NSMakeRange(0, page.numberOfCharacters)];
    [self setNeedsDisplay:YES];
}
- (void)search:(NSString *)text backwards:(BOOL)backwards {
    if (!text.length) { self.selection = nil; [self setNeedsDisplay:YES]; return; }
    NSStringCompareOptions options = NSCaseInsensitiveSearch | (backwards ? NSBackwardsSearch : 0);
    PDFSelection *result = [self.document findString:text fromSelection:self.selection withOptions:options];
    if (!result) result = [self.document findString:text fromSelection:nil withOptions:options];
    self.selection = result;
    PDFPage *page = result.pages.firstObject;
    if (page) {
        NSRect r = [self viewRect:[result boundsForPage:page] page:[self.document indexForPage:page]];
        [self navigate:NSMakePoint(0, MAX(0, NSMinY(r) - 60))];
    } else NSBeep();
    [self setNeedsDisplay:YES];
}
@end
