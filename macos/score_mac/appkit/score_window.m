/* The editor's window on macOS: a window of SWELL's (what REAPER's dockers take), docked or floating, with a
   view of ours over all of it that takes the mouse and the keys. What they mean, and the window's ops and
   answer, are Rust's (macos/score_mac/src/window.rs). Also here: the popup menus, the clipboard's text. */
#import "score_mac.h"
#include <math.h>
#include <stdlib.h>
#include <string.h>

enum { WIN_DESTROY = 2, WIN_CLOSE = 0x10, WIN_COMMAND = 0x111, WIN_CANCEL = 2 };
enum { CAP_LEFT = 1, CAP_RIGHT = 2, CAP_COMMAND = 4, CAP_SHIFT = 8, CAP_OPTION = 16, CAP_CONTROL = 32, CAP_MIDDLE = 64 };
#define IDENT "ScoreEditor"   /* the docker's key for it, as on Windows */

static void *(*SWELL_CreateDialog)(void *head, const char *res, void *parent, intptr_t (*proc)(void *, unsigned, intptr_t, intptr_t), intptr_t param);
static BOOL (*SWELL_SetDlgItemText)(void *hwnd, int idx, const char *text);
static void (*SWELL_ShowWindow)(void *hwnd, int cmd);
static void (*SWELL_DestroyWindow)(void *hwnd);
static void (*DockWindowAddEx)(void *hwnd, const char *name, const char *ident, bool show);
static void (*DockWindowRemove)(void *hwnd);
static void (*DockWindowActivate)(void *hwnd);
static int (*DockIsChildOfDock)(void *hwnd, bool *floating);
static void (*Dock_UpdateDockID)(const char *ident, int docker);

static void *sw_main;       /* REAPER's main window */
static void *sw_hwnd;       /* the window (SWELL's view), NULL: none */
static BOOL sw_docked;
static NSView *sw_view;     /* ours in it */

static uint32_t sw_keys(NSEventModifierFlags f)
{
    return (f & NSEventModifierFlagCommand ? CAP_COMMAND : 0) | (f & NSEventModifierFlagShift ? CAP_SHIFT : 0) |
           (f & NSEventModifierFlagOption ? CAP_OPTION : 0) | (f & NSEventModifierFlagControl ? CAP_CONTROL : 0);
}

@interface ScoreMacWindow : NSView
@property(nonatomic) uint32_t ground;   /* 0xBBGGRR */
@property(nonatomic) BOOL asRight;      /* the left button held is a right press (Control+click) */
@end
@implementation ScoreMacWindow
- (BOOL)isFlipped { return YES; }
- (BOOL)isOpaque { return YES; }
- (BOOL)acceptsFirstResponder { return YES; }
- (BOOL)acceptsFirstMouse:(NSEvent *)e { (void)e; return YES; }
- (void)resetCursorRects { [self addCursorRect:self.bounds cursor:NSCursor.arrowCursor]; }
- (void)drawRect:(NSRect)r
{
    uint32_t g = self.ground;
    [[NSColor colorWithSRGBRed:(g & 255) / 255.0 green:(g >> 8 & 255) / 255.0 blue:(g >> 16 & 255) / 255.0 alpha:1] setFill];
    NSRectFill(r);
}
- (void)press:(uint32_t)button down:(BOOL)down event:(NSEvent *)e
{
    uint32_t keys = sw_keys(e.modifierFlags);
    if (down && self.window.firstResponder != self) [self.window makeFirstResponder:self];
    score_mac_press(button, down, keys);
}
- (void)mouseDown:(NSEvent *)e
{
    self.asRight = (e.modifierFlags & NSEventModifierFlagControl) != 0;
    [self press:self.asRight ? CAP_RIGHT : CAP_LEFT down:YES event:e];
}
- (void)mouseUp:(NSEvent *)e
{
    [self press:self.asRight ? CAP_RIGHT : CAP_LEFT down:NO event:e];
    self.asRight = NO;
}
- (void)rightMouseDown:(NSEvent *)e { [self press:CAP_RIGHT down:YES event:e]; }
- (void)rightMouseUp:(NSEvent *)e { [self press:CAP_RIGHT down:NO event:e]; }
- (void)otherMouseDown:(NSEvent *)e { if (e.buttonNumber == 2) [self press:CAP_MIDDLE down:YES event:e]; }
- (void)otherMouseUp:(NSEvent *)e { if (e.buttonNumber == 2) [self press:CAP_MIDDLE down:NO event:e]; }
/* (the place of a drag is read at each frame; not passed on: REAPER's views under it would take it) */
- (void)mouseDragged:(NSEvent *)e { (void)e; }
- (void)rightMouseDragged:(NSEvent *)e { (void)e; }
- (void)otherMouseDragged:(NSEvent *)e { (void)e; }
- (void)scrollWheel:(NSEvent *)e
{
    /* (a trackpad's points: about 40 of them to a wheel's notch of 120) */
    double k = e.hasPreciseScrollingDeltas ? 3 : 120;
    score_mac_turn(e.scrollingDeltaY * k, -e.scrollingDeltaX * k, sw_keys(e.modifierFlags));
}
- (void)keyDown:(NSEvent *)e { (void)e; }   /* (sw_translate took it: no beep) */
@end

/* whether the keys typed in its NSWindow are the editor's. SWELL's view under ours takes the focus as the window
   becomes active (and there Esc would close it): that's ours too, given to our view */
static BOOL sw_focused(void)
{
    NSWindow *window = sw_view.window;
    if (!window) return NO;
    NSResponder *r = window.firstResponder;
    if (r == sw_view) return YES;
    if (r != (__bridge NSView *)sw_hwnd && (sw_docked || r != window)) return NO;
    return [window makeFirstResponder:sw_view];
}
static BOOL sw_key(NSEvent *e)
{
    return score_mac_key(e.keyCode, e.characters.UTF8String, e.charactersIgnoringModifiers.UTF8String,
                         sw_keys(e.modifierFlags), e.isARepeat);
}
/* REAPER's accelerator hook, asked first about each key while the window is open (registered then: one there as
   REAPER starts kept it from running Scripts/__startup.lua): a key typed in the window is the window's, not a
   shortcut of REAPER's, nor SWELL's Esc, which closes a dialog */
typedef struct sw_accel { int (*translate)(void *msg, struct sw_accel *self); bool local; void *user; } sw_accel;
static int sw_translate(void *msg, sw_accel *self)
{
    (void)msg; (void)self;
    NSEvent *e = NSApp.currentEvent;
    if (!sw_view.window || e.window != sw_view.window || !sw_focused()) return 0;
    if (e.type == NSEventTypeKeyUp) return 1;
    return sw_key(e) ? 1 : 0;                    /* (1: taken) */
}
static sw_accel sw_hook = { sw_translate, true, NULL };
static int (*sw_register)(const char *, void *);
static void sw_hooked(BOOL on)
{
    static BOOL is;
    if (is == on || !sw_register) return;
    is = on;
    sw_register(on ? "<accelerator" : "-accelerator", &sw_hook);   /* (<: before the others) */
}
NSView *score_window_view(void) { return sw_hwnd ? sw_view : nil; }

static void sw_close(void)
{
    void *h = sw_hwnd;
    if (!h) return;
    sw_hooked(NO);
    sw_hwnd = NULL;                              /* (what closing it sends: nothing more to do) */
    if (sw_docked && DockWindowRemove) DockWindowRemove(h);
    sw_docked = NO;
    [sw_view removeFromSuperview];
    sw_view = nil;
    SWELL_DestroyWindow(h);
}
static intptr_t sw_proc(void *hwnd, unsigned msg, intptr_t wp, intptr_t lp)
{
    (void)lp;
    if (!sw_hwnd || hwnd != sw_hwnd) return 0;
    if (msg == WIN_CLOSE || (msg == WIN_COMMAND && (wp & 0xffff) == WIN_CANCEL)) { sw_close(); return 1; }
    if (msg == WIN_DESTROY) { sw_hooked(NO); sw_hwnd = NULL; sw_docked = NO; [sw_view removeFromSuperview]; sw_view = nil; }   /* (by REAPER) */
    return 0;
}

static bool sw_open(const char *title, bool docked, int docker, double x, double y, double w, double h, uint32_t bg)
{
    if (!NSThread.isMainThread || !SWELL_CreateDialog || !SWELL_DestroyWindow || !SWELL_ShowWindow) return false;
    sw_close();
    /* (no resource: an empty window; 0x400000: not a child of its parent, + 1: resizable) */
    void *hwnd = SWELL_CreateDialog(NULL, (const char *)(intptr_t)0x400001, sw_main, sw_proc, 0);
    if (!hwnd) return false;
    NSView *host = (__bridge NSView *)hwnd;
    if (SWELL_SetDlgItemText) SWELL_SetDlgItemText(hwnd, 0, title);
    NSWindow *window = host.window;
    window.contentMinSize = NSMakeSize(300, 150);
    [window setContentSize:NSMakeSize(w, h)];
    [window setFrameOrigin:NSMakePoint(x, y)];
    ScoreMacWindow *view = [[ScoreMacWindow alloc] initWithFrame:host.bounds];
    view.ground = bg;
    view.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
    [host addSubview:view];
    sw_view = view;
    sw_hwnd = hwnd;
    sw_hooked(YES);
    if (docked && DockWindowAddEx) {
        if (Dock_UpdateDockID) Dock_UpdateDockID(IDENT, docker);
        DockWindowAddEx(hwnd, title, IDENT, true);
        sw_docked = YES;
        if (DockWindowActivate) DockWindowActivate(hwnd);
    } else {
        SWELL_ShowWindow(hwnd, 5);               /* (SW_SHOW) */
        [view.window makeFirstResponder:view];
    }
    return true;
}

static bool sw_info(ScoreMacWindowInfo *i)
{
    NSView *v = sw_view;
    if (!sw_hwnd || !v) return false;
    NSWindow *window = v.window;
    NSSize size = [v convertSizeToBacking:v.bounds.size];
    i->w = size.width; i->h = size.height;
    i->scale = window ? window.backingScaleFactor : 1;
    bool floating = false;
    i->docker = sw_docked && DockIsChildOfDock ? DockIsChildOfDock(sw_hwnd, &floating) : -1;
    if (window && i->docker < 0 && !window.miniaturized) {
        i->x = window.frame.origin.x; i->y = window.frame.origin.y;
        NSSize in = [window contentRectForFrameRect:window.frame].size;
        i->fw = in.width; i->fh = in.height;
    }
    i->visible = window.visible && !v.hiddenOrHasHiddenAncestor;
    i->keys = sw_keys(NSEvent.modifierFlags);
    if (!window) return true;
    NSPoint p = [v convertPoint:window.mouseLocationOutsideOfEventStream fromView:nil];
    i->mx = p.x * i->scale; i->my = p.y * i->scale;
    i->over = i->visible && NSPointInRect(p, v.bounds) &&
        [NSWindow windowNumberAtPoint:NSEvent.mouseLocation belowWindowWithWindowNumber:0] == window.windowNumber;
    i->focus = NSApp.active && window.keyWindow && sw_focused();
    return true;
}

/* a place in the window given in its pixels */
static NSPoint sw_point(double x, double y)
{
    double k = sw_view.window ? sw_view.window.backingScaleFactor : 1;
    return NSMakePoint(x / k, y / k);
}

static int sw_pick = -1;    /* (the check's) the item to pick of the next menu shown, 0: none, closed */
/* (the real REAPER's check) an event as the user's, put in REAPER's queue */
static void sw_user(const char *what, bool down, double x, double y, int n, const char *chars, const char *plain, uint32_t keys)
{
    NSView *v = sw_view;
    if (!v.window) return;
    if (!strcmp(what, "close")) { if (sw_docked) sw_proc(sw_hwnd, WIN_COMMAND, WIN_CANCEL, 0); else [v.window performClose:nil]; return; }
    if (!strcmp(what, "menu")) { sw_pick = n; return; }
    if (!strcmp(what, "picture")) {              /* (the window as it shows, a PNG at the path in chars) */
        NSBitmapImageRep *rep = [v bitmapImageRepForCachingDisplayInRect:v.bounds];
        [v cacheDisplayInRect:v.bounds toBitmapImageRep:rep];
        [[rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}] writeToFile:@(chars) atomically:YES];
        return;
    }
    NSEventModifierFlags f = (keys & CAP_COMMAND ? NSEventModifierFlagCommand : 0) | (keys & CAP_SHIFT ? NSEventModifierFlagShift : 0) |
        (keys & CAP_OPTION ? NSEventModifierFlagOption : 0) | (keys & CAP_CONTROL ? NSEventModifierFlagControl : 0);
    NSTimeInterval now = NSProcessInfo.processInfo.systemUptime;
    NSPoint at = [v convertPoint:sw_point(x, y) toView:nil];
    if (!strcmp(what, "focus")) {
        [NSApp activateIgnoringOtherApps:YES];
        [v.window makeKeyAndOrderFront:nil];
        [v.window makeFirstResponder:v];
    } else if (!strcmp(what, "key")) {
        for (int up = 0; up < 2; up++)
            [NSApp postEvent:[NSEvent keyEventWithType:up ? NSEventTypeKeyUp : NSEventTypeKeyDown location:at modifierFlags:f timestamp:now
                                          windowNumber:v.window.windowNumber context:nil characters:@(chars)
                           charactersIgnoringModifiers:@(plain) isARepeat:NO keyCode:(unsigned short)n] atStart:NO];
    } else if (!strcmp(what, "wheel")) {
        score_mac_turn(n, 0, keys);
    } else {
        BOOL right = !strcmp(what, "right");
        NSEventType t = right ? (down ? NSEventTypeRightMouseDown : NSEventTypeRightMouseUp)
                              : (down ? NSEventTypeLeftMouseDown : NSEventTypeLeftMouseUp);
        [NSApp postEvent:[NSEvent mouseEventWithType:t location:at modifierFlags:f timestamp:now windowNumber:v.window.windowNumber
                                             context:nil eventNumber:0 clickCount:1 pressure:down ? 1 : 0] atStart:NO];
    }
}

/* ---- a popup menu ---- */

@interface ScoreMacMenu : NSObject
@property(nonatomic) int picked;
@property(nonatomic, strong) NSMutableArray<NSMenu *> *open;   /* the menus being filled */
@end
@implementation ScoreMacMenu
- (void)pick:(NSMenuItem *)item { self.picked = (int)item.tag; }
@end
static void sw_menu_item(void *ctx, int what, int number, bool grayed, bool checked, const char *label)
{
    ScoreMacMenu *m = (__bridge ScoreMacMenu *)ctx;
    NSMenu *into = m.open.lastObject;
    NSString *text = [NSString stringWithUTF8String:label] ?: @"";
    if (what == 0) [into addItem:NSMenuItem.separatorItem];
    else if (what == 3) [m.open removeLastObject];
    else {
        NSMenuItem *item = [[NSMenuItem alloc] initWithTitle:text action:what == 1 ? @selector(pick:) : nil keyEquivalent:@""];
        item.target = m; item.tag = number; item.enabled = !grayed;
        item.state = checked ? NSControlStateValueOn : NSControlStateValueOff;
        [into addItem:item];
        if (what == 2) {
            NSMenu *sub = [[NSMenu alloc] initWithTitle:text];
            sub.autoenablesItems = NO;
            item.submenu = sub;
            [m.open addObject:sub];
        }
    }
}
/* the shortcuts (after a tab in a label) in a column of their own, on the right */
static void sw_menu_columns(NSMenu *menu)
{
    NSDictionary *font = @{ NSFontAttributeName: [NSFont menuFontOfSize:0] };
    double left = 0, right = 0;
    for (NSMenuItem *i in menu.itemArray) {
        if (i.submenu) sw_menu_columns(i.submenu);
        NSArray<NSString *> *t = [i.title componentsSeparatedByString:@"\t"];
        left = fmax(left, [t[0] sizeWithAttributes:font].width);
        if (t.count > 1) right = fmax(right, [t[1] sizeWithAttributes:font].width);
    }
    if (right <= 0) return;
    NSMutableParagraphStyle *style = [NSMutableParagraphStyle new];
    style.tabStops = @[[[NSTextTab alloc] initWithTextAlignment:NSTextAlignmentRight location:ceil(left + 24 + right) options:@{}]];
    for (NSMenuItem *i in menu.itemArray)
        if ([i.title containsString:@"\t"])
            i.attributedTitle = [[NSAttributedString alloc] initWithString:i.title
                attributes:@{ NSFontAttributeName: [NSFont menuFontOfSize:0], NSParagraphStyleAttributeName: style }];
}
static NSMenu *sw_menu(ScoreMacMenu *m, const char *text)
{
    NSMenu *menu = [[NSMenu alloc] initWithTitle:@""];
    menu.autoenablesItems = NO;
    m.open = [NSMutableArray arrayWithObject:menu];
    score_mac_menu(text, (__bridge void *)m, sw_menu_item);
    sw_menu_columns(menu);
    return menu;
}
static void sw_menu_pick(ScoreMacMenu *m, NSMenu *menu, int number)
{
    for (NSMenuItem *i in menu.itemArray) {
        if (i.submenu) sw_menu_pick(m, i.submenu, number);
        else if (i.tag == number && !i.separatorItem) [m pick:i];
    }
}
/* at x, y (pixels in the window), until an item is picked (its number) or the menu is closed (0) */
static int sw_show_menu(int x, int y, const char *text)
{
    if (!sw_view.window || !text) return 0;
    ScoreMacMenu *m = [ScoreMacMenu new];
    NSMenu *menu = sw_menu(m, text);
    if (menu.numberOfItems == 0) return 0;
    if (sw_pick >= 0) {
        int n = sw_pick; sw_pick = -1;
        NSTimer *t = [NSTimer timerWithTimeInterval:0.4 repeats:NO block:^(NSTimer *timer) {
            (void)timer;
            if (n > 0) sw_menu_pick(m, menu, n);
            [menu cancelTracking];
        }];
        [NSRunLoop.currentRunLoop addTimer:t forMode:NSEventTrackingRunLoopMode];
    }
    [menu popUpMenuPositioningItem:nil atLocation:sw_point(x, y) inView:sw_view];
    score_mac_lost();                            /* (the button's release went to the menu) */
    return m.picked;
}

/* ---- the clipboard ---- */

static const char *sw_get_clipboard(void)
{
    static char *kept;                           /* (until the next call) */
    NSString *t = [NSPasteboard.generalPasteboard stringForType:NSPasteboardTypeString];
    free(kept);
    kept = strdup(t.UTF8String ?: "");
    return kept;
}
static bool sw_set_clipboard(const char *text)
{
    NSString *t = text ? [NSString stringWithUTF8String:text] : nil;
    if (!t) return false;
    [NSPasteboard.generalPasteboard clearContents];
    return [NSPasteboard.generalPasteboard setString:t forType:NSPasteboardTypeString];
}

/* ---- given to REAPER ---- */

static void *sw_window_v(void **a, int n) { return n >= 1 ? (void *)score_mac_window(a[0]) : NULL; }
static void *sw_menu_v(void **a, int n) { return (void *)(intptr_t)(n >= 3 ? sw_show_menu((int)(intptr_t)a[0], (int)(intptr_t)a[1], a[2]) : 0); }
static void *sw_get_v(void **a, int n) { (void)a; (void)n; return (void *)sw_get_clipboard(); }
static void *sw_set_v(void **a, int n) { return (void *)(intptr_t)(n >= 1 && sw_set_clipboard(a[0])); }

ScoreMacWindowHooks score_window_hooks(void) { return (ScoreMacWindowHooks){ sw_open, sw_close, sw_info, sw_user }; }
void score_window_register(int (*reg)(const char *, void *), void *(*get)(const char *), void *(*swell)(const char *), void *hwnd_main)
{
    sw_main = hwnd_main;
    sw_register = reg;
    if (swell) {
        *(void **)&SWELL_CreateDialog = swell("SWELL_CreateDialog");
        *(void **)&SWELL_SetDlgItemText = swell("SetDlgItemText");
        *(void **)&SWELL_ShowWindow = swell("ShowWindow");
        *(void **)&SWELL_DestroyWindow = swell("DestroyWindow");
    }
    if (get) {
        *(void **)&DockWindowAddEx = get("DockWindowAddEx");
        *(void **)&DockWindowRemove = get("DockWindowRemove");
        *(void **)&DockWindowActivate = get("DockWindowActivate");
        *(void **)&DockIsChildOfDock = get("DockIsChildOfDock");
        *(void **)&Dock_UpdateDockID = get("Dock_UpdateDockID");
    }
#define API(name, fn, wrapper, def) reg("API_" name, (void *)fn); reg("APIvararg_" name, (void *)wrapper); reg("APIdef_" name, (void *)def)
    API("ScoreView_Window", score_mac_window, sw_window_v, "const char*\0const char*\0json\0The Score Editor's window (docked or floating): op open (title, dock as gfx.dock gives it, x, y, w, h, bg), frame, dock (docked, or floated), close. Its state as JSON.\0");
    API("ScoreView_ShowMenu", sw_show_menu, sw_menu_v, "int\0int,int,const char*\0x,y,menu\0A popup menu at x, y (pixels) in the Score Editor's window, menu as gfx.showmenu takes it. The item picked, 0 none.\0");
    API("ScoreView_GetClipboard", sw_get_clipboard, sw_get_v, "const char*\0\0\0The system clipboard's text (empty when it has none).\0");
    API("ScoreView_SetClipboard", sw_set_clipboard, sw_set_v, "bool\0const char*\0text\0The system clipboard's text set: whether it was.\0");
#undef API
}
