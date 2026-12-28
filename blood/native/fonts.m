#import "host.h"
#import <CoreText/CoreText.h>

// Core Text only supplies descriptors. Blood UI owns the face slots and the
// actual metrics, shaping and rendering in each window.
static NSArray *fileFaces(NSString *path) {
    if (![path isAbsolutePath]) return @[];
    NSURL *url = [NSURL fileURLWithPath:path];
    return CFBridgingRelease(CTFontManagerCreateFontDescriptorsFromURL((__bridge CFURLRef)url)) ?: @[];
}

static NSArray *installedFaces(NSString *family) {
    if (!family.length) return @[];
    NSString *key = (__bridge NSString *)kCTFontFamilyNameAttribute;
    CTFontDescriptorRef query = CTFontDescriptorCreateWithAttributes((__bridge CFDictionaryRef)@{key:family});
    if (!query) return @[];
    NSArray *rows = CFBridgingRelease(CTFontDescriptorCreateMatchingFontDescriptors(
        query, (__bridge CFSetRef)[NSSet setWithObject:key]));
    CFRelease(query);
    return rows ?: @[];
}

static NSUInteger faceWeight(CTFontRef face, BOOL bold) {
    NSData *os2 = CFBridgingRelease(CTFontCopyTable(face, kCTFontTableOS2, kCTFontTableOptionNoOptions));
    if (os2.length >= 6) {
        const uint8_t *p = os2.bytes;
        unsigned n = (unsigned)p[4] * 256 + p[5];
        if (n && n <= 1000) return n;
    }
    return bold ? 700 : 400;
}

static NSDictionary *describeFace(CTFontDescriptorRef desc, BOOL installed, NSUInteger index) {
    CTFontRef font = CTFontCreateWithFontDescriptor(desc, 100, NULL);
    if (!font) return nil;
    NSString *name = CFBridgingRelease(CTFontCopyPostScriptName(font));
    NSString *family = CFBridgingRelease(CTFontCopyFamilyName(font));
    NSURL *url = CFBridgingRelease(CTFontCopyAttribute(font, kCTFontURLAttribute));
    CTFontSymbolicTraits traits = CTFontGetSymbolicTraits(font);
    NSUInteger weight = faceWeight(font, traits & kCTFontBoldTrait);
    CFRelease(font);
    if (!family.length || !name.length || !url.fileURL) return nil;
    return @{@"family":family, @"path":url.path, @"index":@(index),
             @"weight":@(weight), @"italic":@((BOOL)((traits & kCTFontItalicTrait) != 0)),
             @"spec":installed ? name : url.path};
}

NSString *TTFonts(NSString *op, TTDict data) {
    if ([op isEqual:@"fonts.paths"]) return NSProcessInfo.processInfo.environment[@"TYPST_FONT_PATHS"] ?: @"";
    if ([op isEqual:@"fonts.list"]) {
        NSArray *names = CFBridgingRelease(CTFontManagerCopyAvailableFontFamilyNames());
        return TTJSON([names sortedArrayUsingSelector:@selector(localizedStandardCompare:)]);
    }
    if ([op isEqual:@"fonts.file"]) {
        NSString *path = data[@"path"];
        NSArray *descs = fileFaces(path);
        NSMutableArray *faces = [NSMutableArray array];
        for (NSUInteger i = 0; i < descs.count && i < 512; i++) {
            NSDictionary *entry = describeFace((__bridge CTFontDescriptorRef)descs[i], NO, i);
            if (entry && [entry[@"path"] isEqual:path]) [faces addObject:entry];
        }
        return TTJSON(faces);
    }
    if (![op isEqual:@"fonts.faces"]) return @"";
    NSString *path = data[@"path"], *family = data[@"family"];
    NSArray *installed = installedFaces(family);
    NSMutableArray *result = [NSMutableArray array];
    // Imported profiles can identify a face in a collection using both the
    // path and family. Prefer the exact system PostScript name in that case.
    if (path.length) {
        NSUInteger index = [data[@"index"] unsignedIntegerValue];
        NSArray *descs = fileFaces(path);
        if (index < descs.count) {
            NSDictionary *entry = describeFace((__bridge CTFontDescriptorRef)descs[index], NO, index);
            if (entry && !family.length) {
                family = entry[@"family"];
                installed = installedFaces(family);
            }
            if (entry && index == 0 && [family isEqualToString:entry[@"family"]]) [result addObject:entry];
        }
    }
    NSMutableDictionary *indices = [NSMutableDictionary dictionary];
    for (id item in installed) {
        NSDictionary *entry = describeFace((__bridge CTFontDescriptorRef)item, YES, 0);
        if (!entry || [entry[@"family"] caseInsensitiveCompare:family] != NSOrderedSame) continue;
        NSString *file = entry[@"path"];
        if (!indices[file]) {
            NSMutableDictionary *slots = [NSMutableDictionary dictionary];
            NSArray *faces = fileFaces(file);
            for (NSUInteger i = 0; i < faces.count; i++) {
                NSString *name = CFBridgingRelease(CTFontDescriptorCopyAttribute(
                    (__bridge CTFontDescriptorRef)faces[i], kCTFontNameAttribute));
                if (name.length) slots[name] = @(i);
            }
            indices[file] = slots;
        }
        NSMutableDictionary *match = [entry mutableCopy];
        match[@"index"] = indices[file][entry[@"spec"]] ?: @0;
        [result addObject:match];
    }
    return TTJSON(result);
}
