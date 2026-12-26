#import "host.h"
#import <unistd.h>

// Only "ttt drive" consumes its own standard input. Each request is a single
// application-defined event. The input thread waits for admission before
// reading another frame, including while a modal editor is open.
static BOOL isolated, drive, receiving, eof, waiting;
static NSMutableArray<NSWindow *> *stack;
static NSString *localPaste, *input;
static dispatch_semaphore_t admitted;
static const short code = 0x7474;
static const size_t frameLimit = 4 * 1024 * 1024;
static __weak TTWindow *mainHost;
static NSAlert *pendingAlert;
static NSInteger decision;
static BOOL panelOpen;

BOOL TTIsolated(void) { return isolated; }
void TTIsolate(NSString *kind) {
    isolated = YES;
    drive = [kind isEqual:@"drive"];
    stack = [NSMutableArray new];
}
void TTCopyText(NSString *text) {
    if (isolated) { localPaste = text.copy; return; }
    [NSPasteboard.generalPasteboard clearContents];
    [NSPasteboard.generalPasteboard setString:text forType:NSPasteboardTypeString];
}
NSString *TTReadText(void) {
    if (isolated) return localPaste ?: @"";
    return [NSPasteboard.generalPasteboard stringForType:NSPasteboardTypeString];
}
NSWindow *TTFocusedWindow(void) {
    if (!isolated) return NSApp.keyWindow;
    while (stack.count && !stack.lastObject.visible) [stack removeLastObject];
    return stack.lastObject;
}
void TTPresent(NSWindow *window) {
    if (!isolated) { [window makeKeyAndOrderFront:nil]; return; }
    // Keep a backing store so native text layout, PDF and WebKit paint. The
    // window is invisible and cannot intercept mouse or keyboard events.
    window.ignoresMouseEvents = YES;
    window.alphaValue = 0;
    window.collectionBehavior = NSWindowCollectionBehaviorTransient | NSWindowCollectionBehaviorIgnoresCycle;
    window.level = NSNormalWindowLevel - 1;
    window.animationBehavior = NSWindowAnimationBehaviorNone;
    [window orderWindow:NSWindowBelow relativeTo:0];
    [stack removeObject:window];
    [stack addObject:window];
    if ([window isKindOfClass:TTWorkspaceWindow.class]) {
        TTWindow *host = ((TTWorkspaceWindow *)window).host;
        if (!host.documents.hidden && ![window.firstResponder isKindOfClass:TTEditor.class])
            [window makeFirstResponder:host.editor];
    } else if (window.initialFirstResponder) [window makeFirstResponder:window.initialFirstResponder];
    [window displayIfNeeded];
    if (getenv("TIPTOPTYP_UI_TRACE") && [window isKindOfClass:TTWorkspaceWindow.class]) {
        fprintf(stderr, "ui.window.isolated active=%d ignoresMouse=%d alpha=%.0f\n",
                NSApp.active,window.ignoresMouseEvents,window.alphaValue);
    }
}
void TTStartInput(void) {
    if (!isolated) return;
    if (NSApp.activationPolicy != NSApplicationActivationPolicyProhibited || NSApp.active) {
        fprintf(stderr,"Unable to start without activation.\n");
        exit(2);
    }
    if (!drive || receiving) return;
    receiving = YES;
    admitted = dispatch_semaphore_create(0);
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED,0), ^{
        // Use read(2) so a client waiting for process exit with stdin still
        // open cannot hold the stdio stream lock across application shutdown.
        char *line = malloc(frameLimit+1);
        size_t used = 0;
        BOOL ended = NO;
        if (!line) exit(1);
        for (;;) @autoreleasepool {
            char *end = memchr(line,'\n',used);
            if (!end && !ended && used <= frameLimit) {
                ssize_t n = read(STDIN_FILENO,line+used,frameLimit+1-used);
                if (n < 0 && errno == EINTR) continue;
                if (n < 0) exit(2);
                if (n) { used += n; continue; }
                ended = YES;
            }
            size_t size = end ? (size_t)(end-line) : used;
            if (size > frameLimit || memchr(line,0,size)) {
                fprintf(stderr,"Invalid input frame. Send at most 4 MiB without literal NUL bytes.\n");
                exit(2);
            }
            BOOL done = ended && !used;
            @synchronized(stack) {
                eof = done;
                input = done ? nil : [[NSString alloc] initWithBytes:line length:size encoding:NSUTF8StringEncoding];
            }
            size_t consumed = size + (end ? 1 : 0);
            used -= consumed;
            memmove(line,line+consumed,used);
            [NSApp postEvent:[NSEvent otherEventWithType:NSEventTypeApplicationDefined location:NSZeroPoint
                modifierFlags:0 timestamp:0 windowNumber:0 context:nil subtype:code data1:0 data2:0] atStart:NO];
            if (done) break;
            dispatch_semaphore_wait(admitted, DISPATCH_TIME_FOREVER);
        }
        free(line);
    });
}

void TTEndPanel(BOOL accepted) {
    if (isolated) { panelOpen = NO; return; }
    if (accepted) [NSApp stopModal]; else [NSApp abortModal];
}
void TTRunPanel(NSWindow *window) {
    if (!isolated) { [NSApp runModalForWindow:window]; return; }
    if (!drive || eof) return;
    TTPresent(window);
    panelOpen = YES;
    while (panelOpen) @autoreleasepool {
        NSEvent *event = [NSApp nextEventMatchingMask:NSEventMaskAny untilDate:NSDate.distantFuture
                                               inMode:NSDefaultRunLoopMode dequeue:YES];
        if (event && !TTInputEvent(event, mainHost)) [NSApp sendEvent:event];
        [NSApp updateWindows];
    }
    [window orderOut:nil];
}
NSInteger TTRunAlert(NSAlert *alert) {
    if (!isolated) return [alert runModal];
    pendingAlert = alert;
    decision = NSModalResponseAbort;
    [alert layout];
    TTRunPanel(alert.window);
    pendingAlert = nil;
    return decision;
}

static TTDict failure(NSString *message) { return @{@"error":message}; }
static NSArray *readCommand(NSString *line) {
    if (!line) return nil;
    if ([line hasSuffix:@"\n"]) line = [line substringToIndex:line.length-1];
    if ([line hasSuffix:@"\r"]) line = [line substringToIndex:line.length-1];
    if ([line hasPrefix:@"["]) {
        id parsed = TTParse(line);
        if (![parsed isKindOfClass:NSArray.class] || [parsed count] > 16) return nil;
        NSMutableArray *args = [NSMutableArray new];
        for (id field in parsed) {
            if (![field isKindOfClass:NSString.class] && ![field isKindOfClass:NSNumber.class]) return nil;
            [args addObject:[field description]];
        }
        return args;
    }
    NSRange gap = [line rangeOfString:@" "];
    if (gap.location == NSNotFound) return @[line];
    NSString *op = [line substringToIndex:gap.location];
    if ([@[@"text",@"type",@"open",@"button",@"focus",@"paste",@"command",@"save-as"] containsObject:op])
        return @[op,[line substringFromIndex:NSMaxRange(gap)]];
    return [line componentsSeparatedByString:@" "];
}
static TTWindow *owner(NSWindow *window, TTWindow *fallback) {
    if ([window isKindOfClass:TTWorkspaceWindow.class]) return ((TTWorkspaceWindow *)window).host;
    for (NSWindow *w in stack.reverseObjectEnumerator)
        if ([w isKindOfClass:TTWorkspaceWindow.class] && w.visible) return ((TTWorkspaceWindow *)w).host;
    return fallback;
}
static TTDict details(NSWindow *window) {
    NSRect rect = window.frame;
    NSResponder *r = window.firstResponder;
    NSString *title = window == pendingAlert.window ? pendingAlert.messageText : window.title;
    return @{@"title":title ?: @"", @"focused":[NSNumber numberWithBool:TTFocusedWindow() == window],
             @"size":@[@(rect.size.width),@(rect.size.height)], @"responder":NSStringFromClass(r.class) ?: @"",
             @"hidden":[NSNumber numberWithBool:window.ignoresMouseEvents && window.alphaValue == 0]};
}
static NSView *lookup(NSView *v, NSString *name) {
    if (!v || v.hidden) return nil;
    if ([v.identifier isEqual:name] || ([v isKindOfClass:NSButton.class] && [((NSButton *)v).title isEqual:name])) return v;
    for (NSView *child in v.subviews) {
        NSView *found = lookup(child,name);
        if (found) return found;
    }
    return nil;
}
static TTDict press(NSControl *control) {
    if (![control isKindOfClass:NSControl.class] || control.isHiddenOrHasHiddenAncestor || !control.enabled) return failure(@"No matching enabled control");
    if (pendingAlert) {
        NSUInteger i = [pendingAlert.buttons indexOfObject:(NSButton *)control];
        if (i != NSNotFound) {
            decision = NSAlertFirstButtonReturn+i;
            TTEndPanel(YES);
            return @{};
        }
    }
    if (![control isKindOfClass:NSButton.class]) return failure(@"Choose a button");
    [control performClick:nil];
    return @{};
}
static TTDict privateEdit(NSWindow *window, NSString *action) {
    id responder = window.firstResponder;
    if ([responder isKindOfClass:TTTerminal.class] && [responder command:action]) return @{};
    if (![responder isKindOfClass:NSTextView.class]) {
        if ([responder isKindOfClass:TTPaper.class] && [action isEqual:@"edit.copy"]) { [responder copy:nil]; return @{}; }
        return failure(@"Focus a text control");
    }
    NSTextView *text = responder;
    if ([action isEqual:@"edit.paste"]) {
        [text insertText:TTReadText() replacementRange:NSMakeRange(NSNotFound,0)];
        return @{};
    }
    if ([text isKindOfClass:TTEditor.class] && ((TTEditor *)text).host.foldMarks.count) {
        if ([action isEqual:@"edit.cut"]) [text cut:nil]; else [text copy:nil];
        return @{};
    }
    if (text.selectedRange.length) {
        TTCopyText([text.string substringWithRange:text.selectedRange]);
        if ([action isEqual:@"edit.cut"] && text.editable) [text insertText:@"" replacementRange:text.selectedRange];
    }
    return @{};
}
static TTDict chooseItem(NSMenuItem *item, NSWindow *window) {
    if (!item || !item.enabled) return failure(@"Unknown or disabled command");
    NSString *action = item.representedObject;
    if ([@[@"edit.cut",@"edit.copy",@"edit.paste"] containsObject:action]) return privateEdit(window,action);
    if (panelOpen) {
        if ([action isEqual:@"file.close_tab"]) { TTEndPanel(NO); return @{}; }
        if (![action isEqual:@"edit.select_all"] && ![action isEqual:@"edit.undo"] && ![action isEqual:@"edit.redo"])
            return failure(@"Close the dialog first");
    }
    if (![NSApp sendAction:item.action to:item.target from:item]) return failure(@"Command has no responder");
    return @{};
}
static NSEventModifierFlags modifiers(NSString *name) {
    NSEventModifierFlags mods = 0;
    for (NSString *part in [name.lowercaseString componentsSeparatedByString:@"+"]) {
        if ([@[@"cmd",@"primary",@"command"] containsObject:part]) mods |= NSEventModifierFlagCommand;
        else if ([@[@"alt",@"option"] containsObject:part]) mods |= NSEventModifierFlagOption;
        else if ([@[@"ctrl",@"control"] containsObject:part]) mods |= NSEventModifierFlagControl;
        else if ([part isEqual:@"shift"]) mods |= NSEventModifierFlagShift;
        else if (part.length && ![part isEqual:@"none"]) return NSUIntegerMax;
    }
    return mods;
}
static NSDictionary *specialKeys(void) {
    return @{@36:@"\r",@48:@"\t",@49:@" ",@51:@"\x7f",@53:@"\e",@115:@"\uF729",@116:@"\uF72C",
             @117:@"\uF728",@119:@"\uF72B",@121:@"\uF72D",@123:@"\uF702",@124:@"\uF703",@125:@"\uF701",@126:@"\uF700"};
}
static NSString *characters(NSUInteger k) {
    NSString *normal = @"asdfhgzxcv bqwerty123465=97-80]ou[ip\nlj'k;\\,/nm.\t \x60";
    return specialKeys()[@(k)] ?: (k < normal.length ? [normal substringWithRange:NSMakeRange(k,1)] : nil);
}
static NSNumber *namedKey(NSString *name) {
    NSNumber *special = @{@"return":@36,@"enter":@36,@"space":@49,@"tab":@48,@"backspace":@51,@"escape":@53,@"esc":@53,
        @"home":@115,@"pageup":@116,@"delete":@117,@"end":@119,@"pagedown":@121,@"left":@123,@"right":@124,
        @"down":@125,@"up":@126,@"comma":@43,@"slash":@44,@"backtick":@50}[name];
    if (special) return special;
    for (NSUInteger i = 0; i <= 50; i++) if ([characters(i) isEqual:name]) return @(i);
    return nil;
}
static TTDict key(NSWindow *window, NSArray<NSString *> *args) {
    NSUInteger k = 0;
    NSString *flags = args.count > 2 ? args[2] : @"";
    if ([args[1] rangeOfCharacterFromSet:NSCharacterSet.decimalDigitCharacterSet.invertedSet].location == NSNotFound && args.count > 2) {
        k = args[1].integerValue;
    } else {
        NSArray *parts = [args[1].lowercaseString componentsSeparatedByString:@"+"];
        NSNumber *named = namedKey(parts.lastObject);
        if (!named) return failure(@"Unknown key name");
        k = named.unsignedIntegerValue;
        flags = [[parts subarrayWithRange:NSMakeRange(0,parts.count-1)] componentsJoinedByString:@"+"];
    }
    NSEventModifierFlags mods = modifiers(flags);
    NSString *chars = characters(k);
    if (!chars || mods == NSUIntegerMax) return failure(@"Unknown key or modifier");
    if (pendingAlert && (k == 53 || (k == 36 && (![pendingAlert.accessoryView isKindOfClass:NSScrollView.class] || mods == NSEventModifierFlagCommand)))) {
        return press(k == 53 ? pendingAlert.buttons.lastObject : pendingAlert.buttons.firstObject);
    }
    if (mods || k >= 115) {
        for (NSMenuItem *group in NSApp.mainMenu.itemArray) for (NSMenuItem *item in group.submenu.itemArray) {
            if (!item.keyEquivalent.length || ![item.keyEquivalent.lowercaseString isEqual:chars] || item.keyEquivalentModifierMask != mods) continue;
            if (item.action == @selector(terminate:)) { [mainHost perform:@"quit" value:nil]; return @{}; }
            if (item.representedObject) return chooseItem(item,window);
        }
    }
    NSString *text = mods & NSEventModifierFlagShift ? chars.uppercaseString : chars;
    if (k == 48 && (mods & NSEventModifierFlagShift)) text = @"\x19";
    if (mods & NSEventModifierFlagControl && k < 36 && chars.length) text = [NSString stringWithFormat:@"%C",(unichar)([chars characterAtIndex:0]&31)];
    NSEvent *event = [NSEvent keyEventWithType:NSEventTypeKeyDown location:NSZeroPoint modifierFlags:mods
        timestamp:NSProcessInfo.processInfo.systemUptime windowNumber:window.windowNumber context:nil
        characters:text charactersIgnoringModifiers:chars isARepeat:NO keyCode:k];
    if (panelOpen && !pendingAlert && (k == 36 || k == 53)) {
        id responder = window.firstResponder;
        BOOL multiline = [responder isKindOfClass:NSTextView.class] && ![responder isFieldEditor] &&
            [responder enclosingScrollView] && [[responder enclosingScrollView] documentView] == responder;
        if (k == 36 && window.defaultButtonCell.controlView && (!multiline || mods == NSEventModifierFlagCommand))
            return press((NSControl *)window.defaultButtonCell.controlView);
        if (!multiline || k == 53 || mods == NSEventModifierFlagCommand)
            for (NSButton *b in window.contentView.subviews)
                if ([b isKindOfClass:NSButton.class] && [b.keyEquivalent isEqual:chars]) return press(b);
    }
    if (panelOpen && !pendingAlert && [window performKeyEquivalent:event]) return @{};
    [window sendEvent:event];
    return @{};
}

static TTDict handleRequest(TTWindow *host, NSWindow *window, NSArray<NSString *> *args) {
    NSString *cmd = args.firstObject;
    NSString *value = args.count > 1 ? args[1] : nil;
    if (!cmd.length) return failure(@"Expected a command or a JSON array");
    if ([cmd isEqual:@"help"]) return @{@"commands":@[@"state",@"controls",@"windows",@"commands",@"command ID",
        @"open PATH",@"text TEXT",@"select START LENGTH",@"key cmd+s",@"button TITLE",@"focus ID",
        @"click X Y",@"resize WIDTH HEIGHT",@"source",@"display",@"problems",@"wait preview [milliseconds]",@"wait export [milliseconds]",@"wait git [milliseconds]",@"wait github [milliseconds]",@"terminal",@"await TEXT [milliseconds]",@"clipboard",@"paste TEXT",@"snapshot",@"save",@"save-as PATH",@"quit"]};
    if ([cmd isEqual:@"windows"]) {
        NSMutableArray *rows = [NSMutableArray new];
        for (NSWindow *w in stack.reverseObjectEnumerator) if (w.visible) [rows addObject:details(w)];
        return @{@"windows":rows};
    }
    if (!host || !window) return failure(@"No active editor");
    if ([cmd isEqual:@"state"]) {
        NSRange sel = host.editor.selectedRange;
        TTDict preview = TTParse([host.viewer handle:@"previewInfo" data:nil body:nil]);
        return @{@"window":details(window),@"id":@(host.identifier),@"owner":@(host.owner),
            @"chrome":host.chrome ?: @{},@"selection":@[@(sel.location),@(sel.length)],
            @"preview":preview ?: @{},@"compare":@(host.comparing),@"pane":host.vimPane ?: @"",
            @"modal":@(panelOpen),@"jobs":@(host.jobs.count)};
    }
    if ([cmd isEqual:@"controls"] && window == host.window) {
        NSMutableArray *items = [NSMutableArray new];
        for (TTControlView *view in @[host.toolbar,host.panelBar,host.landing,host.compareBar]) {
            if (view.isHiddenOrHasHiddenAncestor) continue;
            for (NSView *v in view.subviews) {
                NSRect f = [v convertRect:v.bounds toView:window.contentView];
                [items addObject:@{@"name":v.identifier,@"hint":v.toolTip ?: @"",@"x":@(NSMidX(f)),
                    @"y":@(NSHeight(window.contentView.bounds)-NSMidY(f)),@"width":@(NSWidth(f)),@"height":@(NSHeight(f))}];
            }
        }
        if (!host.gutter.isHiddenOrHasHiddenAncestor) for (TTDict row in [host gitHits]) {
            CGFloat y=MAX(0,[row[@"y"] doubleValue]),bottom=MIN(NSHeight(host.gutter.bounds),[row[@"y"] doubleValue]+[row[@"h"] doubleValue]);
            if (bottom<=y) continue;
            NSPoint pt=[host.gutter convertPoint:NSMakePoint(3,(y+bottom)/2) toView:window.contentView];
            [items addObject:@{@"name":[@"git.marker." stringByAppendingString:[row[@"index"] stringValue]],
                @"x":@(pt.x),@"y":@(NSHeight(window.contentView.bounds)-pt.y),@"width":@6,@"height":@(bottom-y)}];
        }
        return @{@"controls":items};
    }
    if ([cmd isEqual:@"commands"]) return @{@"commands":host.menuCommands ?: @[]};
    if ([cmd isEqual:@"display"]) return @{@"display":host.editor.string ?: @""};
    if ([cmd isEqual:@"clipboard"]) return @{@"clipboard":TTReadText()};
    if ([cmd isEqual:@"snapshot"]) {
        NSString *path = [host handle:@"capture" data:nil body:window == host.settingsWindow ? @"settings" : panelOpen ? @"panel" : @"main"];
        return path.length ? @{@"path":path} : failure(@"Viewport capture failed");
    }
    if ([cmd isEqual:@"select"] && args.count == 3) {
        NSTextView *view = (NSTextView *)window.firstResponder;
        if (![view isKindOfClass:NSTextView.class]) return failure(@"Focus a text control");
        NSInteger at = args[1].integerValue, count = args[2].integerValue;
        if (at < 0 || count < 0 || at > view.string.length || count > view.string.length-at)
            return failure(@"Selection is outside the buffer");
        NSRange r = NSMakeRange(at,count);
        if (![view.string dataUsingEncoding:NSUTF8StringEncoding] ||
            ![[view.string substringToIndex:at] dataUsingEncoding:NSUTF8StringEncoding] ||
            ![[view.string substringWithRange:r] dataUsingEncoding:NSUTF8StringEncoding]) return failure(@"Selection splits a character");
        [view setSelectedRange:r];
        [view scrollRangeToVisible:r];
        return @{};
    }
    if ([cmd isEqual:@"resize"] && args.count == 3) {
        CGFloat width = args[1].doubleValue, height = args[2].doubleValue;
        if (!(width >= window.minSize.width && width <= 4096 && height >= window.minSize.height && height <= 4096))
            return failure(@"Window dimensions out of range");
        [window setContentSize:NSMakeSize(width,height)];
        [host arrange];
        return @{};
    }
    if ([cmd isEqual:@"click"] && args.count == 3) {
        NSView *root = window.contentView;
        NSPoint point = NSMakePoint(args[1].doubleValue,NSHeight(root.bounds)-args[2].doubleValue);
        NSView *view = [root hitTest:point];
        if (view == host.gutter) return [host openMarker:[view convertPoint:point fromView:root]] ? @{} : failure(@"No marker at that point");
        if ([view isKindOfClass:TTControlView.class]) {
            NSPoint pt = [view convertPoint:point fromView:root];
            return [(TTControlView *)view pressAt:pt] ? @{} : failure(@"No control at that point");
        }
        while (view && ![view isKindOfClass:NSControl.class]) view = view.superview;
        return press((NSControl *)view);
    }
    if ([cmd isEqual:@"button"] && value.length) return press((NSControl *)lookup(window.contentView,value));
    if ([cmd isEqual:@"focus"] && value.length) {
        NSView *view = [value isEqual:@"source"] && window == host.window ? host.editor : lookup(window.contentView,value);
        return view && !view.isHiddenOrHasHiddenAncestor && [window makeFirstResponder:view] ? @{} : failure(@"No matching focusable control");
    }
    if ([cmd isEqual:@"key"] && value.length) return key(window,args);
    if ([cmd isEqual:@"paste"] && value) {
        TTCopyText(value);
        return privateEdit(window,@"edit.paste");
    }
    if (([cmd isEqual:@"text"] || [cmd isEqual:@"type"]) && value) {
        id responder = window.firstResponder;
        if ([responder isKindOfClass:NSTextView.class] && !((NSTextView *)responder).editable) return failure(@"Read-only control");
        if ([responder respondsToSelector:@selector(insertText:replacementRange:)])
            [responder insertText:value replacementRange:NSMakeRange(NSNotFound,0)];
        else if (value.length == 1) return key(window,@[@"key",value]);
        else return failure(@"Focus a text control");
        return @{};
    }
    if ([cmd isEqual:@"command"] || [cmd isEqual:@"save"]) {
        NSString *name = [cmd isEqual:@"save"] ? @"file.save" : value;
        for (NSMenuItem *group in NSApp.mainMenu.itemArray) for (NSMenuItem *item in group.submenu.itemArray)
            if ([item.representedObject isEqual:name] || [item.title isEqual:name]) return chooseItem(item,window);
        return failure(@"Unknown command");
    }
    if (panelOpen) return failure(@"Close the dialog first");
    if ([cmd isEqual:@"save-as"] && value.length) { [host perform:@"file.save_as" value:value]; return @{}; }
    if ([cmd isEqual:@"open"] && value.length) { [host perform:@"open" value:value]; return @{}; }
    if ([cmd isEqual:@"quit"]) { [host perform:@"quit" value:nil]; return @{}; }
    return failure(@"Unknown command or missing argument");
}
BOOL TTInputEvent(NSEvent *event, TTWindow *host) {
    if (!drive || event.type != NSEventTypeApplicationDefined || event.subtype != code) return NO;
    NSWindow *window = TTFocusedWindow();
    mainHost = owner(window,host);
    NSString *line;
    BOOL done;
    @synchronized(stack) { line = input; done = eof; }
    if (done) {
        for (NSWindow *w in stack) if ([w isKindOfClass:TTWorkspaceWindow.class]) {
            TTWindow *editor = ((TTWorkspaceWindow *)w).host;
            for (TTDict tab in editor.chrome[@"tabs"]) if ([tab[@"dirty"] boolValue]) {
                fprintf(stderr,"Input ended with unsaved changes. Use save or quit and answer any prompts.\n");
                TTStopTasks(editor);
                exit(3);
            }
        }
        if (panelOpen) { fprintf(stderr,"Input ended with an open dialog.\n"); TTStopTasks(mainHost); exit(3); }
        [mainHost perform:@"quit" value:nil];
        return YES;
    }
    NSArray *args = readCommand(line);
    NSString *cmd = args.firstObject;
    waiting = YES;
    if (!panelOpen && mainHost && [@[@"wait",@"source",@"problems",@"terminal",@"await"] containsObject:cmd]) {
        NSInteger timeout = args.count > 2 ? [args[2] integerValue] : 30000;
        TTEnqueue(mainHost,[@"drive." stringByAppendingString:cmd],args.count > 1 ? args[1] : nil,nil,NSMakeRange(0,0),MAX(timeout,1));
    } else TTDriveReply(handleRequest(mainHost,window,args));
    return YES;
}
void TTDriveReply(TTDict result) {
    if (!drive || !waiting) return;
    waiting = NO;
    if (!result) result = failure(@"Invalid reply");
    NSMutableDictionary *reply = result.mutableCopy;
    reply[@"ok"] = [NSNumber numberWithBool:!reply[@"error"]];
    reply[@"active"] = @(NSApp.active);
    reply[@"isolated"] = [NSNumber numberWithBool:NSApp.activationPolicy == NSApplicationActivationPolicyProhibited];
    fprintf(stdout,"%s\n",TTJSON(reply).UTF8String);
    fflush(stdout);
    dispatch_semaphore_signal(admitted);
}
