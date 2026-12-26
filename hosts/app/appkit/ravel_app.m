/* Ravel on its own (macOS): one MIDI file open in the editor, in a window with a menu bar. The editor, its drawing
   and its window's mouse and keys are the ones REAPER's extension has (macos/score_mac, core/score_ffi): what they
   ask of REAPER by name, its few window functions (SWELL's) among it, is answered here (`find`, `swell`). The file
   itself is Rust's (src/lib.rs). */
#import "ravel_app.h"
#import "ravel_sound.h"
#import "../../../macos/score_mac/appkit/score_mac.h"

enum { WIN_CLOSE = 0x10, SAVE = 40026, UNDO = 40029, REDO = 40030, PLAY = 40044, TO_START = 40042 };

@interface RavelApp () <NSMenuDelegate>
- (void)saveDocumentAs:(id)sender;
@end

static __weak RavelApp *g_app;
static NSWindow *g_window;
static intptr_t (*g_proc)(void *, unsigned, intptr_t, intptr_t);                     /* what the window's messages go to */
static struct accel { int (*translate)(void *msg, struct accel *self); } *g_keys;    /* what its keys go to */
static void (*g_frame)(void);                                                        /* the editor's, while it's open */

NSWindow *ravel_window(void) { return g_window; }

/* a text put in a buffer of n bytes, whole characters only */
static bool put(char *buf, int n, NSString *s)
{
    if (!buf || n < 1) return false;
    if (![s ?: @"" getCString:buf maxLength:(NSUInteger)n encoding:NSUTF8StringEncoding]) { buf[0] = 0; return false; }
    return true;
}
static NSString *const kUntitled = @"Untitled";
static const int kBars = 32;           /* (a new score's, unless asked for more or fewer) */
static NSString *string(const char *s) { return s ? [NSString stringWithUTF8String:s] ?: @"" : @""; }

/* ---- what the window asks of SWELL (score_window.m) ---- */

static void *win_create(void *head, const char *res, void *parent, intptr_t (*proc)(void *, unsigned, intptr_t, intptr_t), intptr_t param)
{
    (void)head; (void)res; (void)parent; (void)param;
    NSWindow *w = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 1000, 700)
        styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable | NSWindowStyleMaskMiniaturizable | NSWindowStyleMaskResizable backing:NSBackingStoreBuffered defer:NO];
    w.releasedWhenClosed = NO;
    w.collectionBehavior = NSWindowCollectionBehaviorFullScreenPrimary;
    w.tabbingMode = NSWindowTabbingModeDisallowed;
    w.delegate = g_app;
    if (g_app.quiet) w.alphaValue = 0;
    g_window = w;
    g_proc = proc;
    return (__bridge void *)w.contentView;
}
static BOOL win_title(void *hwnd, int idx, const char *text) { (void)hwnd; (void)idx; g_window.title = string(text); return YES; }
static void win_show(void *hwnd, int cmd)
{
    (void)hwnd; (void)cmd;
    if (g_app.quiet) [g_window orderBack:nil]; else [g_window makeKeyAndOrderFront:nil];
}
static void win_destroy(void *hwnd)
{
    (void)hwnd;
    NSWindow *w = g_window;
    g_window = nil; g_proc = NULL;
    w.delegate = nil;
    [w close];
}
static void *swell(const char *name)
{
    if (!strcmp(name, "SWELL_CreateDialog")) return win_create;
    if (!strcmp(name, "SetDlgItemText")) return win_title;
    if (!strcmp(name, "ShowWindow")) return win_show;
    if (!strcmp(name, "DestroyWindow")) return win_destroy;
    return NULL;
}

/* ---- what the editor asks of REAPER (score_ffi's app.rs) ---- */

static void tell(NSString *title, NSString *text)
{
    if (g_app.quiet) { g_app.said = text.length ? text : title; return; }
    NSAlert *a = [NSAlert new];
    a.messageText = title;
    a.informativeText = text ?: @"";
    [a runModal];
}
static NSString *path_now(void) { RavelNow now; ravel_now(&now); return string(now.path); }
static void save(void)
{
    const char *said = NULL;
    if (!path_now().length) { [g_app saveDocumentAs:nil]; return; }       /* (a new score) */
    if (!ravel_save(NULL, &said)) tell(@"The file couldn’t be saved", string(said));
}
static void re_command(int cmd, int flag) { (void)flag; if (cmd == SAVE) save(); else ravel_command(cmd); }
static void re_console(const char *text) { fputs(text ?: "", stderr); }
static const char *re_resources(void) { return g_app.support.fileSystemRepresentation; }
static int re_message(const char *text, const char *title, int type) { (void)type; tell(string(title), string(text)); return 1; }
static NSString *documents(void) { return [NSFileManager.defaultManager URLsForDirectory:NSDocumentDirectory inDomains:NSUserDomainMask].firstObject.path; }
static void re_folder(char *buf, int n) { NSString *p = path_now(); put(buf, n, p.length ? p.stringByDeletingLastPathComponent : documents()); }
static void *re_project(int i, char *buf, int n) { (void)i; put(buf, n, path_now()); return NULL; }
static bool re_ask_file(char *buf, const char *title, const char *ext)
{
    if (g_app.quiet) return false;
    NSOpenPanel *p = [NSOpenPanel openPanel];
    p.message = string(title);
    if (ext && *ext) p.allowedFileTypes = @[string(ext)];
    return [p runModal] == NSModalResponseOK && put(buf, 4096, p.URL.path);      /* (4096: GetUserFileNameForRead's) */
}
/* captions: "one,two,separator=|,extrawidth=320"; the answers in and out with that separator */
static bool re_ask(const char *title, int count, const char *captions, char *buf, int n)
{
    if (g_app.quiet) return false;
    NSString *sep = @",";
    double wide = 200;
    NSMutableArray<NSString *> *names = [NSMutableArray array];
    for (NSString *c in [string(captions) componentsSeparatedByString:@","]) {
        if ([c hasPrefix:@"separator="] && c.length > 10) sep = [c substringFromIndex:10];
        else if ([c hasPrefix:@"extrawidth="]) wide += [c substringFromIndex:11].doubleValue;
        else if ((int)names.count < count) [names addObject:c];
    }
    NSArray<NSString *> *was = [string(buf) componentsSeparatedByString:sep];
    NSMutableArray<NSTextField *> *fields = [NSMutableArray array];
    NSMutableArray<NSArray<NSView *> *> *rows = [NSMutableArray array];
    for (NSUInteger i = 0; i < names.count; i++) {
        NSTextField *f = [NSTextField textFieldWithString:i < was.count ? was[i] : @""];
        [f.widthAnchor constraintEqualToConstant:fmin(wide, 420)].active = YES;
        [fields addObject:f];
        [rows addObject:@[[NSTextField labelWithString:names[i]], f]];
    }
    NSGridView *grid = [NSGridView gridViewWithViews:rows];
    grid.rowAlignment = NSGridRowAlignmentFirstBaseline;
    [grid columnAtIndex:0].xPlacement = NSGridCellPlacementTrailing;
    grid.frame = (NSRect){ NSZeroPoint, grid.fittingSize };
    NSAlert *a = [NSAlert new];
    a.messageText = string(title);
    a.accessoryView = grid;
    [a addButtonWithTitle:@"OK"];
    [a addButtonWithTitle:@"Cancel"];
    [a layout];
    a.window.initialFirstResponder = fields.firstObject;
    if ([a runModal] != NSAlertFirstButtonReturn) return false;
    NSMutableArray<NSString *> *now = [NSMutableArray array];
    for (NSTextField *f in fields) [now addObject:f.stringValue];
    return put(buf, n, [now componentsJoinedByString:sep]);
}
/* the screen a rectangle is on, or the main one: where a window can be (points, y up) */
static void re_viewport(int *r, const int *at, bool work)
{
    NSRect want = at ? NSMakeRect(at[0], at[1], at[2] - at[0], at[3] - at[1]) : NSZeroRect;
    NSScreen *on = NSScreen.mainScreen;
    double most = 0;
    for (NSScreen *s in NSScreen.screens) {
        NSRect x = NSIntersectionRect(s.frame, want);
        if (x.size.width * x.size.height > most) { most = x.size.width * x.size.height; on = s; }
    }
    NSRect f = work ? on.visibleFrame : on.frame;
    r[0] = (int)NSMinX(f); r[1] = (int)NSMinY(f); r[2] = (int)NSMaxX(f); r[3] = (int)NSMaxY(f);
}
/* what the editor and its window register (the timer: a frame of the editor's), and the ScoreView_* functions, by name */
static NSMutableDictionary<NSString *, NSValue *> *g_given;
static int reg(const char *name, void *what)
{
    if (!strcmp(name, "timer")) g_frame = (void (*)(void))what;
    else if (!strcmp(name, "-timer")) g_frame = NULL;
    else if (!strcmp(name, "<accelerator")) g_keys = what;
    else if (!strcmp(name, "-accelerator")) g_keys = NULL;
    else if (!strncmp(name, "API_", 4)) g_given[@(name + 4)] = [NSValue valueWithPointer:what];
    return 1;
}
static void in_app(void) {}
static void *find(const char *name)
{
    static const struct { const char *name; void *f; } own[] = {
        { "Main_OnCommand", re_command }, { "ShowConsoleMsg", re_console }, { "GetResourcePath", re_resources }, { "ShowMessageBox", re_message },
        { "GetProjectPath", re_folder }, { "EnumProjects", re_project }, { "GetUserFileNameForRead", re_ask_file }, { "GetUserInputs", re_ask },
        { "my_getViewport", re_viewport }, { "plugin_register", reg }, { "ScoreEditor_Export", score_mac_export },
        { "Ravel_App", in_app },         /* (the editor's own window: no docker, no action of REAPER's) */
    };
    for (size_t i = 0; i < sizeof own / sizeof *own; i++) if (!strcmp(name, own[i].name)) return own[i].f;
    return g_given[@(name)].pointerValue;
}

/* ---- the app ---- */

/* Command with a key the menu bar keeps; the others are the editor's first (its dialogs' too), its own undo and save
   among them */
static BOOL menus_key(NSEvent *e)
{
    NSEventModifierFlags f = e.modifierFlags;
    if (!(f & NSEventModifierFlagCommand)) return NO;
    NSString *k = e.charactersIgnoringModifiers.lowercaseString;
    if ([k isEqualToString:@"s"]) return (f & NSEventModifierFlagShift) != 0;
    if ([k isEqualToString:@"f"]) return (f & NSEventModifierFlagControl) != 0;       /* (full screen) */
    return [@[@"n", @"o", @"w", @"m", @"h", @"q"] containsObject:k];
}

@implementation RavelApp {
    NSTimer *_timer;
    NSArray *_monitors;
    NSTextView *_names;                  /* (the new score's instruments, while they're asked for) */
    NSMenu *_recent, *_outputs;
    BOOL _asked;                         /* (a file came with the start: no panel) */
}

- (void)applicationWillFinishLaunching:(NSNotification *)n
{
    (void)n;
    g_app = self;
    g_given = [NSMutableDictionary dictionary];
    if (!self.support) self.support = [[NSFileManager.defaultManager URLsForDirectory:NSApplicationSupportDirectory inDomains:NSUserDomainMask].firstObject
        URLByAppendingPathComponent:@"Ravel" isDirectory:YES];
    /* (the first window: most of the screen) */
    NSRect f = NSInsetRect(NSScreen.mainScreen.visibleFrame, 60, 40);
    NSString *place = [NSString stringWithFormat:@"0 %d %d %d %d", (int)f.origin.x, (int)f.origin.y, (int)fmin(f.size.width, 1400), (int)fmin(f.size.height, 1000)];
    ravel_start(find, self.support.fileSystemRepresentation, place.UTF8String);
    score_window_register(reg, find, swell, NULL);
    score_mac_register(reg);
    NSEventMask mouse = NSEventMaskMagnify | NSEventMaskScrollWheel | NSEventMaskOtherMouseDown | NSEventMaskOtherMouseUp | NSEventMaskOtherMouseDragged |
        NSEventMaskLeftMouseDown | NSEventMaskLeftMouseUp | NSEventMaskLeftMouseDragged;
    _monitors = @[
        [NSEvent addLocalMonitorForEventsMatchingMask:mouse handler:^NSEvent *(NSEvent *e) { return score_mac_event(e) ? nil : e; }],
        [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskKeyDown | NSEventMaskKeyUp handler:^NSEvent *(NSEvent *e) {
            if (!g_keys || !g_window || e.window != g_window || menus_key(e)) return e;
            return g_keys->translate(NULL, g_keys) ? nil : e;
        }],
    ];
    ravel_sound_start(self.quiet);
    [self makeMenus];
    __weak RavelApp *app = self;
    _timer = [NSTimer timerWithTimeInterval:1.0 / 30 repeats:YES block:^(NSTimer *t) { (void)t; [app frame]; }];
    _timer.tolerance = 0.005;
    [NSRunLoop.mainRunLoop addTimer:_timer forMode:NSRunLoopCommonModes];
}
- (void)applicationDidFinishLaunching:(NSNotification *)n
{
    (void)n;
    if (self.quiet) return;
    [NSApp activateIgnoringOtherApps:YES];
    /* (a file opened from the Finder has come by then) */
    dispatch_async(dispatch_get_main_queue(), ^{ if (!self->_asked) [self emptyScore]; });
}
- (void)frame
{
    if (g_frame) g_frame();
    ravel_tick();
    if (!g_window) return;
    RavelNow now;
    ravel_now(&now);
    if (!now.open) return;
    NSString *path = string(now.path), *title = path.length ? path.lastPathComponent : kUntitled;
    if (![g_window.representedFilename isEqualToString:path]) g_window.representedFilename = path;
    if (![g_window.title isEqualToString:title]) g_window.title = title;
    if (g_window.documentEdited != now.unsaved) g_window.documentEdited = now.unsaved;
}

/* ---- files ---- */

- (BOOL)openPath:(NSString *)path
{
    _asked = YES;
    if (![self letGo]) return NO;
    const char *said = NULL;
    BOOL ok = ravel_open(path.fileSystemRepresentation, &said);
    if (said) tell(ok ? path.lastPathComponent : @"The file couldn’t be opened", string(said));
    if (ok && !self.quiet) [NSDocumentController.sharedDocumentController noteNewRecentDocumentURL:[NSURL fileURLWithPath:path]];
    [self frame];
    return ok;
}
- (BOOL)newScore:(NSString *)instruments bars:(int)bars
{
    _asked = YES;
    if (![self letGo]) return NO;
    const char *said = NULL;
    BOOL ok = ravel_new(instruments.UTF8String, bars, &said);
    if (said) tell(ok ? kUntitled : @"The score couldn’t be made", string(said));
    [self frame];
    return ok;
}
/* the scores the panel for a new one starts from: a name, its instruments */
static NSArray<NSArray<NSString *> *> *ensembles(void)
{
    return @[
        @[@"Piano", @"Piano"],
        @[@"Voice and piano", @"Voice\nPiano"],
        @[@"String quartet", @"Violin I\nViolin II\nViola\nVioloncello"],
        @[@"Choir", @"Soprano\nAlto\nTenor\nBass"],
        @[@"Wind quintet", @"Flute\nOboe\nClarinet in Bb\nHorn in F\nBassoon"],
        @[@"Band", @"Voice\nElectric guitar\nPiano\nBass guitar\nDrum set"],
        @[@"Orchestra", @"Flutes\nOboes\nClarinets in Bb\nBassoons\nHorns in F\nTrumpets in C\nTrombones\nTuba\nTimpani\nHarp\nViolins I\nViolins II\nViolas\nVioloncellos\nContrabasses"],
    ];
}
/* what the app opens to with no file: the new score panel's first, its bars empty */
- (void)emptyScore { [self newScore:ensembles().firstObject[1] bars:kBars]; }
- (void)pickEnsemble:(NSPopUpButton *)from { _names.string = ensembles()[(NSUInteger)from.indexOfSelectedItem][1]; }
- (void)newDocument:(id)sender
{
    (void)sender;
    NSPopUpButton *which = [[NSPopUpButton alloc] initWithFrame:NSZeroRect pullsDown:NO];
    for (NSArray<NSString *> *e in ensembles()) [which addItemWithTitle:e[0]];
    which.target = self;
    which.action = @selector(pickEnsemble:);
    NSScrollView *box = [[NSScrollView alloc] initWithFrame:NSMakeRect(0, 0, 260, 150)];
    box.borderType = NSBezelBorder;
    box.hasVerticalScroller = YES;
    _names = [[NSTextView alloc] initWithFrame:(NSRect){ NSZeroPoint, box.contentSize }];
    _names.autoresizingMask = NSViewWidthSizable;
    _names.richText = NO;
    _names.allowsUndo = YES;
    _names.font = [NSFont systemFontOfSize:NSFont.systemFontSize];
    box.documentView = _names;
    [self pickEnsemble:which];
    NSTextField *bars = [NSTextField textFieldWithString:@(kBars).stringValue];
    for (NSView *v in @[box, bars]) [v.widthAnchor constraintEqualToConstant:v == box ? 260 : 60].active = YES;
    [box.heightAnchor constraintEqualToConstant:150].active = YES;
    NSGridView *grid = [NSGridView gridViewWithViews:@[
        @[[NSTextField labelWithString:@"Start from"], which], @[[NSTextField labelWithString:@"Instruments"], box], @[[NSTextField labelWithString:@"Bars"], bars]]];
    [grid columnAtIndex:0].xPlacement = NSGridCellPlacementTrailing;
    grid.frame = (NSRect){ NSZeroPoint, grid.fittingSize };
    NSAlert *a = [NSAlert new];
    a.messageText = @"New score";
    a.informativeText = @"One instrument a line. Its name chooses its clef, its transposition and its sound.";
    a.accessoryView = grid;
    [a addButtonWithTitle:@"Create"];
    [a addButtonWithTitle:@"Cancel"];
    BOOL go = [a runModal] == NSAlertFirstButtonReturn;
    NSString *names = _names.string;
    _names = nil;
    if (go) [self newScore:names bars:bars.intValue];
}

/* whether the file open can be let go: saved, or not to be */
- (BOOL)letGo
{
    RavelNow now;
    ravel_now(&now);
    if (!now.open || !now.unsaved || self.quiet) return YES;
    NSAlert *a = [NSAlert new];
    a.messageText = [NSString stringWithFormat:@"Do you want to save the changes made to “%@”?", now.path ? string(now.path).lastPathComponent : kUntitled];
    a.informativeText = @"Your changes will be lost if you don’t save them.";
    [a addButtonWithTitle:@"Save"];
    [a addButtonWithTitle:@"Cancel"];
    [a addButtonWithTitle:@"Don’t Save"].keyEquivalent = @"d";
    a.buttons.lastObject.keyEquivalentModifierMask = NSEventModifierFlagCommand;
    NSModalResponse r = [a runModal];
    if (r == NSAlertSecondButtonReturn) return NO;
    if (r == NSAlertFirstButtonReturn) {
        save();
        ravel_now(&now);
        return !now.unsaved;
    }
    return YES;
}
- (BOOL)application:(NSApplication *)app openFile:(NSString *)path { (void)app; return [self openPath:path]; }
- (BOOL)applicationShouldHandleReopen:(NSApplication *)app hasVisibleWindows:(BOOL)visible
{
    (void)app;
    if (!visible && !g_window) [self emptyScore];
    return YES;
}
- (void)openDocument:(id)sender
{
    (void)sender;
    NSOpenPanel *p = [NSOpenPanel openPanel];
    p.message = @"Choose a MIDI file";
    p.allowedFileTypes = @[@"mid", @"midi"];
    if ([p runModal] == NSModalResponseOK) [self openPath:p.URL.path];
}
- (void)saveDocument:(id)sender { (void)sender; save(); }
- (void)saveDocumentAs:(id)sender
{
    (void)sender;
    NSString *was = path_now();
    NSSavePanel *p = [NSSavePanel savePanel];
    p.allowedFileTypes = @[@"mid", @"midi"];
    if (was.length) p.directoryURL = [NSURL fileURLWithPath:was.stringByDeletingLastPathComponent isDirectory:YES];
    p.nameFieldStringValue = was.length ? was.lastPathComponent : [kUntitled stringByAppendingPathExtension:@"mid"];
    if ([p runModal] != NSModalResponseOK) return;
    const char *said = NULL;
    if (!ravel_save(p.URL.fileSystemRepresentation, &said)) { tell(@"The file couldn’t be saved", string(said)); return; }
    [NSDocumentController.sharedDocumentController noteNewRecentDocumentURL:p.URL];
}
- (void)undoEdit:(id)sender { (void)sender; ravel_command(UNDO); }
- (void)redoEdit:(id)sender { (void)sender; ravel_command(REDO); }
- (void)playOrStop:(id)sender { (void)sender; ravel_command(PLAY); }
- (void)toStart:(id)sender { (void)sender; ravel_command(TO_START); }

/* ---- closing ---- */

- (BOOL)windowShouldClose:(NSWindow *)w
{
    if (w != g_window || !g_proc) return YES;
    if ([self letGo]) {
        g_proc((__bridge void *)w.contentView, WIN_CLOSE, 0, 0);     /* (closes it, by win_destroy) */
        [self frame];                                                /* (the editor sees it's gone, and lets the file go) */
    }
    return NO;
}
- (NSApplicationTerminateReply)applicationShouldTerminate:(NSApplication *)app
{
    (void)app;
    return [self letGo] ? NSTerminateNow : NSTerminateCancel;
}
- (void)applicationWillTerminate:(NSNotification *)n
{
    (void)n;
    [_timer invalidate];
    ravel_close();                       /* (its window's place kept) */
    ravel_sound_stop();
    for (id m in _monitors) [NSEvent removeMonitor:m];
    _monitors = nil;
}

/* ---- the menu bar ---- */

- (BOOL)validateMenuItem:(NSMenuItem *)i
{
    RavelNow now;
    ravel_now(&now);
    SEL a = i.action;
    if (a == @selector(undoEdit:) || a == @selector(redoEdit:)) {
        const char *what = a == @selector(undoEdit:) ? now.undo : now.redo;
        NSString *does = a == @selector(undoEdit:) ? @"Undo" : @"Redo", *name = string(what);
        if ([name hasPrefix:@"Score Editor: "]) name = [name substringFromIndex:14];
        i.title = what ? [NSString stringWithFormat:@"%@ %@", does, name.localizedCapitalizedString] : does;
        if (!what) return NO;
    }
    if (a == @selector(playOrStop:)) i.title = now.playing ? @"Stop" : @"Play";
    if (NSApp.modalWindow) return NO;
    if (a == @selector(newDocument:) || a == @selector(openDocument:) || a == @selector(openRecent:) || a == @selector(pickOutput:)) return YES;
    return now.open;
}
/* (filled as they open) */
- (void)menuNeedsUpdate:(NSMenu *)m
{
    [m removeAllItems];
    if (m == _recent) {
        for (NSURL *u in NSDocumentController.sharedDocumentController.recentDocumentURLs) {
            NSMenuItem *i = [m addItemWithTitle:u.lastPathComponent action:@selector(openRecent:) keyEquivalent:@""];
            i.target = self;
            i.representedObject = u;
            i.toolTip = u.path;
        }
        if (m.numberOfItems) [m addItem:NSMenuItem.separatorItem];
        [m addItemWithTitle:@"Clear Menu" action:@selector(clearRecentDocuments:) keyEquivalent:@""].target = NSDocumentController.sharedDocumentController;
    } else if (m == _outputs) {
        for (NSString *name in ravel_outputs()) {
            NSMenuItem *i = [m addItemWithTitle:name action:@selector(pickOutput:) keyEquivalent:@""];
            i.target = self;
            i.state = [name isEqualToString:ravel_output()] ? NSControlStateValueOn : NSControlStateValueOff;
        }
    }
}
- (void)openRecent:(NSMenuItem *)i { [self openPath:((NSURL *)i.representedObject).path]; }
- (void)pickOutput:(NSMenuItem *)i { ravel_output_set(i.title); }
- (void)makeMenus
{
    NSMenu *bar = [NSMenu new];
    NSMenu *(^menu)(NSString *) = ^(NSString *title) {
        NSMenuItem *i = [bar addItemWithTitle:title action:nil keyEquivalent:@""];
        i.submenu = [[NSMenu alloc] initWithTitle:title];
        return i.submenu;
    };
    NSMenuItem *(^own)(NSMenu *, NSString *, SEL, NSString *) = ^(NSMenu *m, NSString *title, SEL a, NSString *key) {
        NSMenuItem *i = [m addItemWithTitle:title action:a keyEquivalent:key];
        i.target = self;
        return i;
    };
    NSMenu *m = menu(@"Ravel");
    [m addItemWithTitle:@"About Ravel" action:@selector(orderFrontStandardAboutPanel:) keyEquivalent:@""];
    [m addItem:NSMenuItem.separatorItem];
    NSMenu *services = [NSMenu new];
    [m addItemWithTitle:@"Services" action:nil keyEquivalent:@""].submenu = services;
    NSApp.servicesMenu = services;
    [m addItem:NSMenuItem.separatorItem];
    [m addItemWithTitle:@"Hide Ravel" action:@selector(hide:) keyEquivalent:@"h"];
    [m addItemWithTitle:@"Hide Others" action:@selector(hideOtherApplications:) keyEquivalent:@"h"].keyEquivalentModifierMask =
        NSEventModifierFlagCommand | NSEventModifierFlagOption;
    [m addItemWithTitle:@"Show All" action:@selector(unhideAllApplications:) keyEquivalent:@""];
    [m addItem:NSMenuItem.separatorItem];
    [m addItemWithTitle:@"Quit Ravel" action:@selector(terminate:) keyEquivalent:@"q"];

    m = menu(@"File");
    own(m, @"New…", @selector(newDocument:), @"n");
    own(m, @"Open…", @selector(openDocument:), @"o");
    _recent = [NSMenu new];
    _recent.delegate = self;
    [m addItemWithTitle:@"Open Recent" action:nil keyEquivalent:@""].submenu = _recent;
    [m addItem:NSMenuItem.separatorItem];
    [m addItemWithTitle:@"Close" action:@selector(performClose:) keyEquivalent:@"w"];
    own(m, @"Save", @selector(saveDocument:), @"s");
    own(m, @"Save As…", @selector(saveDocumentAs:), @"S");

    m = menu(@"Edit");
    own(m, @"Undo", @selector(undoEdit:), @"z");
    own(m, @"Redo", @selector(redoEdit:), @"y");

    m = menu(@"Transport");
    own(m, @"Play", @selector(playOrStop:), @" ").keyEquivalentModifierMask = 0;
    own(m, @"Go to Start", @selector(toStart:), @"");
    [m addItem:NSMenuItem.separatorItem];
    _outputs = [NSMenu new];
    _outputs.delegate = self;
    [m addItemWithTitle:@"Play Through" action:nil keyEquivalent:@""].submenu = _outputs;

    m = menu(@"Window");
    [m addItemWithTitle:@"Minimize" action:@selector(performMiniaturize:) keyEquivalent:@"m"];
    [m addItemWithTitle:@"Zoom" action:@selector(performZoom:) keyEquivalent:@""];
    NSApp.windowsMenu = m;
    NSApp.mainMenu = bar;
}
@end
