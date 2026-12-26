#import "host.h"

static NSColor *ink(TTDict mark, BOOL dark) {
    if ([mark[@"kind"] isEqual:@"add"]) return TTColor(dark ? @"#91d7a2" : @"#238636");
    if ([mark[@"kind"] isEqual:@"delete"]) return TTColor(dark ? @"#f38ba8" : @"#d1242f");
    return TTColor(dark ? @"#89b4fa" : @"#0969da");
}
static NSRange glyphsFor(NSLayoutManager *manager, NSRange range) {
    return [manager glyphRangeForCharacterRange:range actualCharacterRange:NULL];
}
static NSRect lines(NSTextView *view, NSRange range) {
    NSLayoutManager *layout = view.layoutManager;
    if (range.location >= view.string.length) {
        NSRect rect = layout.extraLineFragmentRect;
        if (NSIsEmptyRect(rect)) rect = NSMakeRect(0, NSMaxY([layout usedRectForTextContainer:view.textContainer]), 1, 1);
        return NSOffsetRect(rect, view.textContainerOrigin.x, view.textContainerOrigin.y);
    }
    NSRange glyphs = glyphsFor(layout, NSMakeRange(range.location,MAX(range.length,1)));
    if (!glyphs.length) return NSZeroRect;
    NSRect a = [layout lineFragmentRectForGlyphAtIndex:glyphs.location effectiveRange:NULL];
    NSRect b = [layout lineFragmentRectForGlyphAtIndex:NSMaxRange(glyphs)-1 effectiveRange:NULL];
    return NSOffsetRect(NSUnionRect(a,b),view.textContainerOrigin.x,view.textContainerOrigin.y);
}

@implementation TTBaseline
- (void)drawViewBackgroundInRect:(NSRect)dirty {
    [super drawViewBackgroundInRect:dirty];
    [self.host drawChanges:self dirty:dirty];
}
- (void)copy:(id)sender {
    if (TTIsolated()) { TTCopyText([self.string substringWithRange:self.selectedRange]); return; }
    [super copy:sender];
}
@end

@interface TTOverview : NSView
@property (weak) TTWindow *host;
@end
@implementation TTOverview
- (BOOL)isFlipped { return YES; }
- (NSView *)hitTest:(NSPoint)p { return nil; }
- (void)drawRect:(NSRect)dirty {
    CGFloat height = NSHeight(self.bounds);
    for (TTDict row in self.host.gitLocations) {
        [[ink(row,self.host.dark) colorWithAlphaComponent:0.85] setFill];
        CGFloat y = MIN(MAX(0,height-3),[row[@"y"] doubleValue]*height);
        NSRectFillUsingOperation(NSMakeRect(0,y,NSWidth(self.bounds),MAX(3,[row[@"height"] doubleValue]*height)),NSCompositingOperationSourceOver);
    }
}
@end

// Paragraph spacing reserves the missing rows in either column. Neither
// NSTextStorage string acquires phantom characters. Natural row heights
// include wrapping, font fallback, ligatures and the current text scale.
static NSArray<NSNumber *> *heights(NSTextView *v) {
    NSString *s = v.string;
    NSLayoutManager *layout = v.layoutManager;
    [layout ensureLayoutForTextContainer:v.textContainer];
    NSMutableArray *rows = [NSMutableArray new];
    for (NSUInteger start = 0; start < s.length;) {
        NSRange row = [s lineRangeForRange:NSMakeRange(start,0)];
        [rows addObject:@(NSHeight(lines(v,row)))];
        start = NSMaxRange(row);
        if (rows.count > 12000) return nil;
    }
    return rows;
}
static void spacing(NSTextView *v, NSDictionary<NSNumber *,NSNumber *> *gaps) {
    if (!v.string.length) return;
    NSParagraphStyle *style = v.defaultParagraphStyle ?: NSParagraphStyle.defaultParagraphStyle;
    NSTextStorage *storage = v.textStorage;
    [storage beginEditing];
    [storage addAttribute:NSParagraphStyleAttributeName value:style range:NSMakeRange(0,v.string.length)];
    if (gaps.count) {
        for (NSUInteger i=0,p=0; p < v.string.length; i++) {
            NSRange row = [v.string lineRangeForRange:NSMakeRange(p,0)];
            CGFloat height = gaps[@(i)].doubleValue;
            if (height > 0) {
                NSMutableParagraphStyle *extra = [style mutableCopy];
                extra.paragraphSpacingBefore = height;
                [storage addAttribute:NSParagraphStyleAttributeName value:extra range:row];
            }
            p = NSMaxRange(row);
        }
    }
    [storage endEditing];
    NSMutableDictionary *typing = [v.typingAttributes mutableCopy];
    typing[NSParagraphStyleAttributeName] = style;
    v.typingAttributes = typing;
}
static void alignColumns(TTWindow *w) {
    NSTextView *a = w.comparison, *b = w.editor;
    if (w.gitAligned) {
        spacing(a,nil);
        spacing(b,nil);
        w.gitAligned = NO;
    }
    if (!w.gitComparing || !w.gitMarks || a.string.length + b.string.length > 800000 || b.hasMarkedText) return;
    NSArray<NSNumber *> *left = heights(a), *right = heights(b);
    if (!left || !right) return;
    NSMutableDictionary *la = [NSMutableDictionary new], *lb = [NSMutableDictionary new];
    NSUInteger i=0,j=0;
    CGFloat gapA=0,gapB=0;
    NSArray *changes = w.gitMarks[@"markers"];
    for (NSUInteger m=0; m<=changes.count; m++) {
        TTDict h = m==changes.count ? nil : changes[m];
        NSUInteger l = h ? MIN(left.count,[h[@"oldStart"] unsignedIntegerValue]) : left.count;
        NSUInteger r = h ? MIN(right.count,[h[@"start"] unsignedIntegerValue]) : right.count;
        NSUInteger stopL = h ? MIN(left.count,[h[@"oldEnd"] unsignedIntegerValue]) : left.count;
        NSUInteger stopR = h ? MIN(right.count,[h[@"end"] unsignedIntegerValue]) : right.count;
        for (int block=0;block<2;block++) {
            NSUInteger il=block ? stopL : l, jr=block ? stopR : r;
            while (i<il || j<jr) {
                CGFloat x=0,y=0;
                if (i<il) {
                    if (gapA>0) la[@(i)] = @(gapA);
                    gapA=0;
                    x=left[i++].doubleValue;
                }
                if (j<jr) {
                    if (gapB>0) lb[@(j)] = @(gapB);
                    gapB=0;
                    y=right[j++].doubleValue;
                }
                if (x<y) gapA+=y-x;
                if (y<x) gapB+=x-y;
            }
        }
    }
    if (la.count) spacing(a,la);
    if (lb.count) spacing(b,lb);
    w.gitAligned = la.count || lb.count;
}

@implementation TTWindow (Git)
- (void)buildOverview {
    TTOverview *overview = [TTOverview new];
    overview.host = self;
    self.overview = overview;
    [self.documents addSubview:overview];
    self.oldSource.contentView.postsBoundsChangedNotifications = YES;
    [NSNotificationCenter.defaultCenter addObserver:self selector:@selector(scrollComparison:)
        name:NSViewBoundsDidChangeNotification object:self.oldSource.contentView];
}
- (void)scrollComparison:(NSNotification *)change {
    if (!self.gitComparing || self.changing || self.arranging || self.gitScrolling) return;
    NSClipView *from = change.object;
    NSScrollView *target = from==self.source.contentView ? self.oldSource : self.source;
    NSRect bounds = target.contentView.bounds;
    bounds.origin.y = from.bounds.origin.y;
    self.gitScrolling = YES;
    [target.contentView scrollToPoint:[target.contentView constrainBoundsRect:bounds].origin];
    [target reflectScrolledClipView:target.contentView];
    self.gitScrolling = NO;
    [self.gutter setNeedsDisplay:YES];
}
- (void)refreshGit {
    BOOL changing=self.changing;
    self.changing=YES;
    alignColumns(self);
    NSMutableArray *map=[NSMutableArray new];
    NSTextView *v=self.editor;
    NSUInteger count = MAX(1,[self.gitMarks[@"count"] unsignedIntegerValue]);
    BOOL physical = !self.foldMarks.count && v.string.length < 800000 && count<12000;
    if (physical && [self.gitMarks[@"markers"] count]) [v.layoutManager ensureLayoutForTextContainer:v.textContainer];
    CGFloat total = MAX(1,NSHeight(v.frame));
    CGFloat viewport = self.source.contentSize.height;
    CGFloat scrollable = MAX(1,total - viewport);
    CGFloat knob = MIN(1,MAX(24/MAX(1,viewport),viewport/total));
    for (TTDict h in self.gitMarks[@"markers"]) {
        CGFloat a=[h[@"start"] doubleValue]/count;
        CGFloat b=[h[@"end"] doubleValue]/count;
        if (physical) {
            NSRange r=TTRange(h[@"right"],v.string.length);
            NSRect box=lines(v,r);
            CGFloat top=NSMinY(box);
            CGFloat bottom=NSMaxY(box);
            if (!r.length && self.gitComparing && r.location) top=NSMaxY(lines(v,NSMakeRange(r.location-1,1)));
            a=MIN(1,MAX(0,(top-24)/scrollable))*(1-knob);
            if (total<=viewport) a=top/total;
            b=a+MAX(0,bottom-top)/total;
        }
        [map addObject:@{@"kind":h[@"kind"],@"y":@(a),@"height":@(MAX(0,b-a))}];
    }
    self.gitLocations=map;
    if (self.gitComparing) [self.compareBar refresh:@[@(self.paletteID),@(map.count),@(self.owner)]];
    self.gitWidth=NSWidth(v.frame);
    [self.overview setNeedsDisplay:YES];
    [self.editor setNeedsDisplay:YES];
    [self.comparison setNeedsDisplay:YES];
    [self.gutter setNeedsDisplay:YES];
    self.changing=changing;
    if (self.gitComparing) [self scrollComparison:[NSNotification notificationWithName:@"sync" object:self.source.contentView]];
}
- (void)drawChanges:(NSTextView *)v dirty:(NSRect)dirty {
    if (!self.gitComparing || !v.string.length || self.foldMarks.count) return;
    BOOL left=v==self.comparison;
    NSColor *tint=ink(@{@"kind":left ? @"delete" : @"add"},self.dark);
    NSLayoutManager *layout=v.layoutManager;
    NSRange visible=[layout characterRangeForGlyphRange:[layout glyphRangeForBoundingRect:
        NSOffsetRect(dirty,-v.textContainerOrigin.x,-v.textContainerOrigin.y) inTextContainer:v.textContainer] actualGlyphRange:NULL];
    for (TTDict h in self.gitMarks[@"markers"]) {
        NSRange r=TTRange(h[left ? @"left" : @"right"],v.string.length);
        if (!r.length || !NSIntersectionRange(r,visible).length) continue;
        NSRect box=lines(v,r);
        box.origin.x=0;
        box.size.width=NSWidth(v.bounds);
        [[tint colorWithAlphaComponent:self.dark ? 0.16 : 0.12] setFill];
        NSRectFillUsingOperation(NSIntersectionRect(box,dirty),NSCompositingOperationSourceOver);
        NSRange word=TTRange(h[left ? @"left_word" : @"right_word"],v.string.length);
        if (!word.length) continue;
        [[tint colorWithAlphaComponent:0.24] setFill];
        [layout enumerateEnclosingRectsForGlyphRange:glyphsFor(layout,word) withinSelectedGlyphRange:NSMakeRange(NSNotFound,0)
            inTextContainer:v.textContainer usingBlock:^(NSRect rect, BOOL *stop) {
            NSRectFillUsingOperation(NSOffsetRect(rect,v.textContainerOrigin.x,v.textContainerOrigin.y),NSCompositingOperationSourceOver);
        }];
    }
}
- (NSArray<TTDict> *)gitHits {
    NSMutableArray *hits=[NSMutableArray new];
    NSTextView *v=self.editor;
    if (!self.gitMarks || self.foldMarks.count || self.gutter.hidden) return hits;
    NSRange visible=TTRange(TTParse([self visibleEditor]),v.string.length);
    for (TTDict h in self.gitMarks[@"markers"]) {
        NSRange range=TTRange(h[@"right"],v.string.length);
        if (NSMaxRange(range)<visible.location || range.location>NSMaxRange(visible)) continue;
        NSRect r=lines(v,range);
        CGFloat y=NSMinY(r)-v.visibleRect.origin.y;
        CGFloat height=NSHeight(r);
        if (!range.length) {
            CGFloat before = range.location ? NSMaxY(lines(v,NSMakeRange(range.location-1,1))) : 0;
            if (self.gitComparing && before<NSMinY(r)-2) {
                height=NSMinY(r)-before;
                y=before-v.visibleRect.origin.y;
            } else { y-=3; height=6; }
        }
        if (y+height<0 || y>NSHeight(self.gutter.bounds)) continue;
        [hits addObject:@{@"y":@(y),@"h":@(MAX(3,height)),@"index":h[@"index"],@"hint":h[@"hint"],@"kind":h[@"kind"]}];
    }
    return hits;
}
- (void)paintGitGutter {
    [self.gutter removeAllToolTips];
    for (TTDict hit in [self gitHits]) {
        CGFloat y=[hit[@"y"] doubleValue], h=[hit[@"h"] doubleValue];
        [ink(hit,self.dark) setFill];
        [[NSBezierPath bezierPathWithRoundedRect:NSMakeRect(1,y,4,h) xRadius:1 yRadius:1] fill];
        if ([hit[@"hint"] length]) [self.gutter addToolTipRect:NSMakeRect(0,y,7,h) owner:hit[@"hint"] userData:NULL];
    }
}
- (BOOL)openMarker:(NSPoint)point {
    if (point.x > 7) return NO;
    for (TTDict hit in [self gitHits]) {
        CGFloat y=[hit[@"y"] doubleValue], h=[hit[@"h"] doubleValue];
        if (point.y>=y-1 && point.y<y+h+1) {
            TTEnqueue(self,@"git.marker",[hit[@"index"] stringValue],nil,NSMakeRange(0,0),[self.gitMarks[@"generation"] unsignedLongLongValue]);
            return YES;
        }
    }
    return NO;
}
@end
