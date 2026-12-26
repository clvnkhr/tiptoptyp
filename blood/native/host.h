#import <AppKit/AppKit.h>
#import <PDFKit/PDFKit.h>
#import <WebKit/WebKit.h>

@class TTViewer, TTWindow, TTEditor, TTPicker, TTList, TTSettings;

typedef NSDictionary<NSString *, id> *TTDict;
// An explicit command-line session owns its event channel. Standard
// launches never read stdin or register an external control endpoint.
BOOL TTIsolated(void);
void TTIsolate(NSString *kind);
void TTStartInput(void);
void TTDriveReply(TTDict result);
void TTPresent(NSWindow *window);
NSWindow *TTFocusedWindow(void);
BOOL TTInputEvent(NSEvent *event, TTWindow *host);
void TTRunPanel(NSWindow *window);
void TTEndPanel(BOOL accepted);
NSInteger TTRunAlert(NSAlert *alert);
void TTCopyText(NSString *text);
NSString *TTReadText(void);
NSString *TTJSON(id value);
id TTParse(NSString *text);
NSString *TTBase(void);
NSString *TTGitHub(NSString *op, TTDict data, NSString *workspace);
NSFont *TTMono(CGFloat size);
NSColor *TTColor(id value);
NSFont *TTFont(TTDict p, NSString *key, CGFloat size, BOOL mono);
NSArray *TTRGB(NSColor *color);
NSTextField *TTLabel(NSString *title, CGFloat size, NSFontWeight weight);
NSButton *TTButton(NSString *title, NSString *symbol, id target, SEL selector);
NSScrollView *TTScroll(NSView *view);
NSRange TTRange(TTDict dict, NSUInteger limit);
void TTEnqueue(TTWindow *w, NSString *action, NSString *value, NSString *payload, NSRange range, uint64_t token);
NSString *TTDialog(NSString *op, id data, NSString *body);
void TTStopTasks(TTWindow *w);
NSString *TTProcess(TTWindow *w, NSString *op, id data, NSString *body);
NSString *TTFile(NSString *op, TTDict data, NSString *body);

@interface TTBloodView : NSView
@property (weak) TTWindow *host;
- (void)acceptPixels:(const uint8_t *)bytes width:(size_t)width height:(size_t)height;
@end
@interface TTControlView : TTBloodView
@property NSUInteger surface;
- (instancetype)initWithHost:(TTWindow *)host surface:(NSUInteger)surface;
- (void)refresh:(NSArray *)keys;
- (void)publish:(TTDict)data;
- (BOOL)pressAt:(NSPoint)p;
@end
@interface TTTerminal : TTBloodView <NSTextInputClient>
@property NSUInteger token;
- (BOOL)command:(NSString *)action;
@end

@interface TTWindow : NSObject <NSWindowDelegate, NSTextViewDelegate, NSSplitViewDelegate, NSMenuDelegate, NSSearchFieldDelegate>
@property NSMutableDictionary *jobs;
@property NSMutableSet<NSString *> *scratch;
@property NSUInteger identifier, owner;
@property TTViewer *viewer;
@property TTTerminal *terminal;
@property TTDict shellState;
@property NSUInteger paletteID;
@property NSButton *restart;
@property NSString *shellHome;
@property TTSettings *settings;
@property NSWindow *window;
@property TTEditor *editor;
@property NSTextView *comparison;
@property NSScrollView *source, *oldSource;
@property NSView *workspace, *preview, *rail, *bottom;
@property TTControlView *toolbar, *panelBar, *landing, *compareBar;
@property NSView *split, *horizontal, *vertical, *documents;
@property CGFloat sidebarWidth, panelHeight, splitFraction, diffFraction;
@property BOOL comparing, gitComparing, gitScrolling, gitAligned;
@property NSView *overview, *compareGrip;
@property TTDict gitMarks;
@property CGFloat gitWidth;
@property NSArray<TTDict> *gitLocations;
@property NSArray *shelves;
@property NSButton *folderName, *refreshButton;
@property NSButton *dismissDiff;
@property NSView *gutter;
@property NSArray<TTDict> *foldMarks;
@property NSTextField *context;
@property NSString *lastBounds;
@property NSUInteger traces;
@property NSTextField *mode;
@property NSTextField *status, *info, *placeholder;
@property TTList *list, *events;
@property TTDict chrome, prefs, colors;
@property BOOL dark;
@property CALayer *backdrop;
@property NSArray *blurKey;
@property BOOL uniformBlur;
@property NSView *tint;
@property NSString *language;
@property BOOL changing, arranging;
@property NSMutableDictionary<NSString *, NSTimer *> *timers;
@property NSView *findBar;
@property NSSearchField *findField;
@property NSTextField *replaceField, *counter;
@property NSButton *regex, *matchCase;
@property NSArray *menuCommands;
- (instancetype)initWithID:(NSUInteger)identifier;
- (void)perform:(NSString *)action value:(NSString *)value;
- (void)clicked:(NSControl *)control;
- (void)arrange;
- (void)close;
- (void)installMenus:(NSArray *)commands;
- (NSString *)handle:(NSString *)op data:(id)data body:(NSString *)body;
@end

@interface TTWindow (Terminal)
- (void)layoutTerminal:(BOOL)visible;
- (void)terminalHeader:(TTDict)header;
- (NSString *)shellPlan:(NSString *)root;
@end

@interface TTWindow (Sidebar)
- (void)buildSidebar;
- (NSView *)shelfHeader:(NSUInteger)index;
- (NSString *)shelfName:(NSView *)view;
- (void)showSection:(NSString *)name;
- (void)updateSections:(TTDict)values;
- (void)closeSections;
- (void)layoutSidebar;
@end

@interface TTWindow (TitleBar)
- (void)buildTitleBar;
- (CGFloat)layoutTitleBar:(CGSize)size;
- (TTControlView *)surface:(NSUInteger)target;
- (void)controlCommand:(TTDict)data;
- (void)titleMenu:(NSString *)name;
@end

@interface TTWindow (Form)
- (NSString *)form:(TTDict)data;
@end

@interface TTWindow (Settings)
- (NSString *)settingsCommand:(NSString *)op data:(TTDict)data;
- (void)closeSettings;
- (NSWindow *)settingsWindow;
@end

@interface TTWindow (Appearance)
- (void)skinPanel:(NSWindow *)panel;
- (void)applyBackground;
- (void)removeBlur;
- (void)applyPalette:(TTDict)theme;
- (NSString *)importTheme:(NSString *)path;
@end

@interface TTWindow (Search)
- (void)layoutSearch;
- (NSString *)search:(NSString *)op data:(id)data body:(NSString *)body;
@end

@interface TTWindow (Decorations)
- (void)watchViewport;
- (NSString *)visibleEditor;
- (NSString *)visibleText:(NSTextView *)editor;
- (void)applyDecorations:(TTDict)data editor:(NSTextView *)editor;
- (void)applyDecorations:(TTDict)data;
@end

@interface TTWorkspaceWindow : NSWindow
@property (weak) TTWindow *host;
@property (weak) NSResponder *prefixOwner;
@property NSTimeInterval prefixTime;
@end

@interface TTWindow (Vim)
- (NSString *)vimPane;
- (BOOL)vimKey:(NSEvent *)event;
- (void)showMode:(NSString *)mode;
- (NSString *)vimScroll:(NSString *)direction;
- (void)vimFocus:(NSString *)direction;
@end

@interface TTBaseline : NSTextView
@property (weak) TTWindow *host;
@end
@interface TTWindow (Git)
- (void)buildOverview;
- (void)scrollComparison:(NSNotification *)note;
- (void)refreshGit;
- (void)drawChanges:(NSTextView *)v dirty:(NSRect)dirty;
- (NSArray<TTDict> *)gitHits;
- (void)paintGitGutter;
- (BOOL)openMarker:(NSPoint)point;
@end
@interface TTWindow (Editor)
- (void)configureEditor;
- (void)buildEditor;
- (void)refreshEditor;
- (NSString *)edit:(NSString *)op data:(id)data body:(NSString *)body;
@end

@interface TTEditor : NSTextView
@property (weak) TTWindow *host;
@end

@interface TTList : NSObject <NSTableViewDataSource, NSTableViewDelegate, NSSearchFieldDelegate>
@property (weak) TTWindow *host;
@property NSView *view;
@property NSTableView *table;
@property NSSearchField *search;
@property NSScrollView *scroll;
@property NSArray<NSDictionary *> *rows, *filtered;
@property NSString *action;
@property BOOL modal, compact;
@property NSString *answer;
- (instancetype)initWithTitle:(NSString *)title;
- (void)layout:(NSRect)frame;
- (void)filter;
- (void)pick:(id)sender;
@end

BOOL TTPDFReady(void);
@interface TTPaper : NSView
@property (weak) TTWindow *host;
@property PDFDocument *document;
@property CGFloat zoom;
@property BOOL fit, painted;
@property (nonatomic) NSArray *palette;
@property (readonly) NSUInteger currentPage;
- (instancetype)initWithPDF:(NSData *)data;
- (void)reflow;
- (void)visit:(NSUInteger)oneBased;
- (void)jump:(NSUInteger)page x:(CGFloat)x y:(CGFloat)y;
- (void)history:(BOOL)forward;
- (void)search:(NSString *)text backwards:(BOOL)backwards;
@end

@interface TTViewer : NSObject
@property (weak) TTWindow *host;
@property NSView *view;
@property NSString *path;
@property (readonly) BOOL detached;
@property (readonly) NSView *focusView;
- (instancetype)initWithHost:(TTWindow *)host;
- (void)layout;
- (void)close;
- (void)applyAppearance;
- (NSString *)handle:(NSString *)op data:(TTDict)data body:(NSString *)body;
@end
