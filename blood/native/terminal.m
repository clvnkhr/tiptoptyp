#import "host.h"

@implementation TTBloodView {
    CGImageRef _frameImage;
}
- (void)dealloc { if (_frameImage) CGImageRelease(_frameImage); }
- (BOOL)isFlipped { return YES; }
- (void)acceptPixels:(const uint8_t *)bytes width:(size_t)width height:(size_t)height {
    NSData *data = [NSData dataWithBytes:bytes length:width*height*4];
    CGDataProviderRef source = CGDataProviderCreateWithCFData((__bridge CFDataRef)data);
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    if (_frameImage) CGImageRelease(_frameImage);
    _frameImage = CGImageCreate(width,height,8,32,width*4,space,kCGBitmapByteOrder32Little|kCGImageAlphaPremultipliedFirst,
        source,NULL,false,kCGRenderingIntentDefault);
    CGColorSpaceRelease(space);
    CGDataProviderRelease(source);
    self.needsDisplay = YES;
}
- (void)drawRect:(NSRect)dirty {
    if (!_frameImage) return;
    CGContextRef ctx = NSGraphicsContext.currentContext.CGContext;
    CGContextSaveGState(ctx);
    CGContextTranslateCTM(ctx,0,NSHeight(self.bounds));
    CGContextScaleCTM(ctx,1,-1);
    CGContextDrawImage(ctx,self.bounds,_frameImage);
    CGContextRestoreGState(ctx);
}
@end

@implementation TTWindow (Terminal)
- (NSString *)shellPlan:(NSString *)root {
    if (TTIsolated() && !self.shellHome) self.shellHome = TTProcess(self,@"scratch",nil,@"");
    NSString *home = TTIsolated() ? self.shellHome : NSHomeDirectory();
    if (!home.length) return @"";
    NSString *program = TTIsolated() ? @"/bin/sh" : NSProcessInfo.processInfo.environment[@"SHELL"];
    if (![program hasPrefix:@"/"] || ![NSFileManager.defaultManager isExecutableFileAtPath:program]) program = @"/bin/zsh";
    return TTJSON(@{@"program":program,@"cwd":root.length ? root : home,@"home":home,@"isolated":@(TTIsolated())});
}
- (void)terminalButton:(NSButton *)b {
    NSString *action = b.tag > 0 ? @"terminal.select" : b.identifier;
    TTEnqueue(self,action,b.tag > 0 ? [@(b.tag-1) stringValue] : nil,nil,NSMakeRange(0,0),self.terminal.token);
}
- (void)layoutTerminal:(BOOL)visible {
    self.events.view.hidden = visible;
    if (!visible) {
        if (self.terminal && !self.terminal.hidden) {
            if (self.window.firstResponder == self.terminal) [self.window makeFirstResponder:self.editor];
            self.terminal.hidden = self.shellButtons.hidden = self.restart.hidden = YES;
            TTEnqueue(self,@"terminal.hidden",nil,nil,NSMakeRange(0,0),self.terminal.token);
        }
        return;
    }
    if (!self.terminal) {
        self.terminal = [TTTerminal new];
        self.terminal.identifier = @"terminal";
        self.terminal.host = self;
        self.shellButtons = [NSView new];
        self.restart = TTButton(@"Restart terminal",@"arrow.clockwise",self,@selector(terminalButton:));
        self.restart.identifier = @"terminal.restart";
        [self.bottom addSubview:self.terminal];
        [self.bottom addSubview:self.shellButtons];
        [self.bottom addSubview:self.restart];
        self.terminal.hidden = YES;
    }
    CGFloat w = NSWidth(self.bottom.bounds), h = NSHeight(self.bottom.bounds);
    CGFloat left = NSMaxX(self.panels.frame)+6;
    self.shellButtons.frame = NSMakeRect(left,h-30,MAX(0,w-left-74),26);
    self.restart.frame = NSMakeRect(w-30,h-61,28,26);
    NSRect rect = NSMakeRect(0,0,MAX(40,w-31),MAX(30,h-33));
    BOOL resize = !NSEqualRects(rect,self.terminal.frame) || self.terminal.hidden;
    self.terminal.hidden = self.shellButtons.hidden = self.restart.hidden = NO;
    self.terminal.frame = rect;
    if (resize) TTEnqueue(self,@"terminal.resize",nil,nil,NSMakeRange(NSWidth(rect),NSHeight(rect)),0);
}
- (void)terminalHeader:(TTDict)d {
    self.terminal.token = [d[@"id"] unsignedIntegerValue];
    NSUInteger count = [d[@"count"] unsignedIntegerValue];
    self.restart.toolTip = count ? [NSString stringWithFormat:@"(start: %@)",d[@"cwd"]] : @"Start terminal";
    self.terminal.needsDisplay = YES;
    for (NSView *v in self.shellButtons.subviews.copy) [v removeFromSuperview];
    CGFloat width = MIN(29,floor(NSWidth(self.shellButtons.bounds)/(count+2)));
    for (NSUInteger i=0;i<count+2;i++) {
        BOOL add = i==count, stop = i==count+1;
        NSString *title = add ? @"New terminal" : stop ? @"Close terminal" : [@(i+1) stringValue];
        NSButton *b = TTButton(title,add ? @"plus" : stop ? @"power" : nil,self,@selector(terminalButton:));
        b.identifier = add ? @"terminal.new" : stop ? @"terminal.close" : [@"terminal." stringByAppendingString:title];
        b.tag = add || stop ? 0 : i+1;
        b.enabled = add ? count < 8 : !stop || count;
        if (!stop && !add) {
            b.title = title;
            b.imagePosition = NSNoImage;
            b.bordered = NO;
            if (i == [d[@"active"] unsignedIntegerValue]) {
                b.font = [NSFont boldSystemFontOfSize:13];
                b.contentTintColor = self.colors[[d[@"exited"] boolValue] ? @"muted" : @"accent"];
                if ([d[@"exited"] boolValue]) b.toolTip = @"Shell exited";
            }
        }
        b.frame = NSMakeRect(i*width,0,width,26);
        [self.shellButtons addSubview:b];
    }
    if ([d[@"focus"] boolValue] && !self.terminal.isHiddenOrHasHiddenAncestor) [self.window makeFirstResponder:self.terminal];
}
@end

static NSUInteger termMods(NSEvent *e) {
    NSEventModifierFlags m = e.modifierFlags;
    return (m & NSEventModifierFlagCommand ? 1:0) | (m & NSEventModifierFlagShift ? 2:0) |
           (m & NSEventModifierFlagOption ? 4:0) | (m & NSEventModifierFlagControl ? 8:0);
}
@implementation TTTerminal {
    NSString *_marked;
    NSRange _selection;
    CGFloat _scrollRemainder;
    NSTrackingArea *_area;
}
- (void)drawRect:(NSRect)dirty {
    if (self.token) [super drawRect:dirty];
}
- (BOOL)acceptsFirstResponder { return YES; }
- (BOOL)becomeFirstResponder {
    TTEnqueue(self.host,@"terminal.focus",nil,nil,NSMakeRange(1,0),self.token);
    return YES;
}
- (BOOL)resignFirstResponder {
    TTEnqueue(self.host,@"terminal.focus",nil,nil,NSMakeRange(0,0),self.token);
    return YES;
}
- (BOOL)command:(NSString *)action {
    NSDictionary *map = @{@"edit.copy":@"copy",@"edit.select_all":@"all",@"edit.paste":@"paste",@"edit.find":@"find",
        @"edit.find_next":@"next",@"edit.find_previous":@"previous"};
    NSString *name = map[action];
    if (!name) return [action hasPrefix:@"edit."] || [action hasPrefix:@"editor."];
    TTEnqueue(self.host,[@"terminal." stringByAppendingString:name],[name isEqual:@"paste"] ? TTReadText() : nil,nil,NSMakeRange(0,0),self.token);
    return YES;
}
- (void)keyDown:(NSEvent *)e {
    NSUInteger mods = termMods(e);
    if (mods & 1) return;
    NSString *s = e.charactersIgnoringModifiers;
    unichar ch = s.length ? [s characterAtIndex:0] : 0;
    if (!self.hasMarkedText && (mods & 8 || (ch && (ch<32 || ch==127 || (ch >= 0xf700 && ch <= 0xf8ff))))) {
        TTEnqueue(self.host,e.isARepeat ? @"terminal.repeat":@"terminal.key",nil,nil,NSMakeRange(ch,mods),self.token);
    } else [self interpretKeyEvents:@[e]];
}
- (void)insertText:(id)text replacementRange:(NSRange)range {
    if ([text isKindOfClass:NSAttributedString.class]) text = [text string];
    _marked = nil;
    TTEnqueue(self.host,@"terminal.text",text,nil,NSMakeRange(0,0),self.token);
}
- (void)setMarkedText:(id)text selectedRange:(NSRange)selection replacementRange:(NSRange)range {
    _marked = [text isKindOfClass:NSAttributedString.class] ? [text string] : text;
    _selection = selection;
    TTEnqueue(self.host,@"terminal.ime",_marked,nil,NSMakeRange(MIN(selection.location,_marked.length),0),self.token);
}
- (void)unmarkText { [self setMarkedText:@"" selectedRange:NSMakeRange(0,0) replacementRange:NSMakeRange(NSNotFound,0)]; }
- (BOOL)hasMarkedText { return _marked.length > 0; }
- (NSRange)markedRange { return NSMakeRange(_marked.length ? 0 : NSNotFound,_marked.length); }
- (NSRange)selectedRange { return _selection; }
- (NSArray *)validAttributesForMarkedText { return @[]; }
- (NSAttributedString *)attributedSubstringForProposedRange:(NSRange)r actualRange:(NSRangePointer)actual { return nil; }
- (NSRect)firstRectForCharacterRange:(NSRange)r actualRange:(NSRangePointer)actual {
    return [self.window convertRectToScreen:[self convertRect:NSMakeRect(7,NSHeight(self.bounds)-18,8,16) toView:nil]];
}
- (NSUInteger)characterIndexForPoint:(NSPoint)p { return NSNotFound; }
- (void)updateTrackingAreas {
    [super updateTrackingAreas];
    if (_area) [self removeTrackingArea:_area];
    _area = [[NSTrackingArea alloc] initWithRect:NSZeroRect options:NSTrackingMouseMoved|NSTrackingInVisibleRect|NSTrackingActiveInKeyWindow owner:self userInfo:nil];
    [self addTrackingArea:_area];
}
- (void)pointer:(NSEvent *)e action:(NSString *)name delta:(NSInteger)delta {
    NSPoint p = [self convertPoint:e.locationInWindow fromView:nil];
    TTDict info = @{@"mods":@(termMods(e)),@"clicks":@(e.type == NSEventTypeLeftMouseDown ? e.clickCount : 0),@"delta":@(delta)};
    TTEnqueue(self.host,name,TTJSON(info),nil,NSMakeRange(MAX(0,p.x*16),MAX(0,p.y*16)),self.token);
}
- (void)mouseDown:(NSEvent *)e { [self.window makeFirstResponder:self]; [self pointer:e action:@"terminal.down" delta:0]; }
- (void)mouseUp:(NSEvent *)e { [self pointer:e action:@"terminal.up" delta:0]; }
- (void)mouseDragged:(NSEvent *)e { [self pointer:e action:@"terminal.move" delta:0]; }
- (void)mouseMoved:(NSEvent *)e { [self pointer:e action:@"terminal.move" delta:0]; }
- (void)scrollWheel:(NSEvent *)e {
    _scrollRemainder += e.scrollingDeltaY/(e.hasPreciseScrollingDeltas?16.0:1.0);
    NSInteger n = trunc(_scrollRemainder);
    _scrollRemainder -= n;
    if (n) [self pointer:e action:@"terminal.wheel" delta:n];
}
@end
