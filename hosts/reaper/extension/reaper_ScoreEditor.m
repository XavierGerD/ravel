/*
 * Score Editor extension (macOS): trackpad pinch for the Score Editor, and its button in REAPER's
 * main toolbar.
 *
 * REAPER doesn't pass a trackpad pinch to a script's gfx window: the window gets a WM_GESTURE
 * message that gfx ignores, and REAPER then zooms the arrange view instead. This extension watches
 * the app's magnify events; when one lands on the window titled "Score Editor" it keeps it from
 * REAPER and multiplies it into a total. The script reads (and resets) the total each frame:
 *
 *   reaper.ScoreEditor_Pinch() -> zoom factor since the last call (1 = no pinch)
 *
 * The window under the pointer is the target (like REAPER's own wheel and gesture routing), so a
 * docked editor in a hidden tab or a window over the editor never takes the pinch.
 *
 * REAPER's toolbar API (the one Playtime uses: extensions only, no ReaScript) puts the button there, Ravel's icon:
 *
 *   reaper.ScoreEditor_ToolbarButton(command_id, add) -> 1: the button is on the main toolbar
 *     (added, or already there), 0: it isn't (removed), -1: this REAPER has no toolbar API
 *
 * The button isn't saved with the toolbar: the extension adds it again each time REAPER starts.
 *
 * Export (Score menu > Export): the editor records its page drawing as a list (the core's export.rs)
 * and score_export.m draws it with CoreGraphics / CoreText:
 *
 *   reaper.ScoreEditor_Export(list_path, out_path, format, dpi) -> pages written (0: failed)
 *     format "pdf": one file of all the pages; "png": a file a page at dpi (out_path itself for
 *     one page, else out-1.png, out-2.png...)
 *
 * Video (the Export panel's): its frames encoded with its sound, rendered by REAPER, one video at a time on threads
 * of score_export.m's own; for the editor alone (GetFunc), not ReaScript:
 *
 *   ScoreEditor_VideoStart(list_path, frames_path, wav_path, out_path) -> 1: started
 *   ScoreEditor_VideoProgress() -> 0..1 as it goes; 2 done, -1 failed, -2 cancelled
 *   ScoreEditor_VideoCancel(), ScoreEditor_VideoError() -> why it failed
 *
 * A dialog of REAPER's up (as a project loads: its warning about plug-ins it hasn't, its media missing), for the editor
 * alone: it neither opens nor runs a frame meanwhile, the project being only partly there:
 *
 *   ScoreEditor_Modal() -> true: a modal window is up
 *
 * Build: hosts/reaper/build_mac.sh -> hosts/reaper/dist/UserPlugins/reaper_ScoreEditor.dylib
 */
#import <Cocoa/Cocoa.h>
#import <objc/message.h>
#include <stdbool.h>
#include <stdint.h>
#include <string.h>
#import "score_mac.h"

/* REAPER's functions for the core's code that reaches the DAW (hosts/reaper/reaper_mac), from GetFunc. */
void reaper_mac_set_host(void *(*get_func)(const char *name));

#define TITLE "Score Editor"

/* the parts of reaper_plugin.h this uses */
#define REAPER_PLUGIN_VERSION 0x20E
typedef struct {
    int caller_version;
    void *hwnd_main;
    int (*Register)(const char *name, void *infostruct);
    void *(*GetFunc)(const char *name);
} reaper_plugin_info_t;

static bool (*GetCustomMenuOrToolbarItem)(const char *menu, int pos, int *command, int *flags,
                                          const char **str, const char **icon);
static bool (*AddCustomMenuOrToolbarItem)(const char *menu, int pos, int command, int flags,
                                          const char *str, const char *icon, int extra);   /* pos -1: the end */
static bool (*DeleteCustomMenuOrToolbarItem)(const char *menu, int pos, int extra);
static BOOL (*SWELL_GetDlgItemText)(void *hwnd, int idx, char *buf, int len);   /* idx 0: the window's own text */
static id g_monitor;
static double g_zoom = 1.0;   /* product of the pinch steps over the editor since the last read */

/* The view an event points at: in the topmost window at its screen location (a pinch goes to the
   window under the pointer). */
static NSView *view_at(NSEvent *e)
{
    NSPoint screen = e.window ? [e.window convertPointToScreen:e.locationInWindow] : e.locationInWindow;
    NSWindow *w = [NSApp windowWithWindowNumber:[NSWindow windowNumberAtPoint:screen belowWindowWithWindowNumber:0]];
    NSView *content = w.contentView;
    if (!content) return nil;
    NSView *frame = content.superview ? content.superview : content;   /* hitTest: takes superview coordinates */
    return [content hitTest:[frame convertPoint:[w convertPointFromScreen:screen] fromView:nil]];
}

/* Whether `v` is (inside) the Score Editor's window: a SWELL window titled TITLE. */
static BOOL in_editor(NSView *v)
{
    char buf[64];
    for (; v; v = v.superview) {
        if (![v respondsToSelector:@selector(onSwellMessage:p1:p2:)]) continue;
        buf[0] = 0;
        SWELL_GetDlgItemText((__bridge void *)v, 0, buf, sizeof buf);
        if (!strcmp(buf, TITLE)) return YES;
    }
    return NO;
}

static double ScoreEditor_Pinch(void)
{
    double z = g_zoom;
    g_zoom = 1.0;
    return z;
}

/* ReaScript calls through this: a double result goes to the last slot */
static void *ScoreEditor_Pinch_vararg(void **arglist, int numparms)
{
    double *p = numparms > 0 ? (double *)arglist[numparms - 1] : NULL;
    double d = ScoreEditor_Pinch();
    if (p) *p = d;
    return p;
}

#define TOOLBAR "Main toolbar"
/* the button: Ravel's icon (Data/toolbar_icons/ravel.png in REAPER's resource folder, which the editor writes before it
 * asks for the button), its name the tooltip. An older one was its name in text ("text_wide"). */
#define BUTTON "Ravel"
#define ICON "ravel.png"
#define OLD_ICON "text_wide"

/* the button's position on the main toolbar, or -1; its icon in *icon */
static int toolbar_find(int command, const char **icon)
{
    for (int i = 0; i < 1000; i++) {
        int c = 0;
        if (!GetCustomMenuOrToolbarItem(TOOLBAR, i, &c, NULL, NULL, icon)) return -1;
        if (c == command) return i;
    }
    return -1;
}

static int ScoreEditor_ToolbarButton(int command, bool add)
{
    if (!GetCustomMenuOrToolbarItem || !AddCustomMenuOrToolbarItem || !DeleteCustomMenuOrToolbarItem) return -1;
    if (command <= 0) return 0;
    const char *icon = NULL;
    int pos = toolbar_find(command, &icon);
    if (add && pos < 0) return AddCustomMenuOrToolbarItem(TOOLBAR, -1, command, 0, BUTTON, ICON, 0) ? 1 : 0;
    if (add && icon && !strcmp(icon, OLD_ICON)) {   /* (an older one: the icon in its place; one the user changed stays) */
        DeleteCustomMenuOrToolbarItem(TOOLBAR, pos, 0);
        AddCustomMenuOrToolbarItem(TOOLBAR, pos, command, 0, BUTTON, ICON, 0);
    }
    if (!add && pos >= 0) DeleteCustomMenuOrToolbarItem(TOOLBAR, pos, 0);
    return toolbar_find(command, NULL) >= 0 ? 1 : 0;
}

/* ReaScript: the parameters in order (an int, a bool, as pointer-sized values), an int result */
static void *ScoreEditor_ToolbarButton_vararg(void **arglist, int numparms)
{
    if (numparms < 2) return (void *)(intptr_t)-1;
    return (void *)(intptr_t)ScoreEditor_ToolbarButton((int)(intptr_t)arglist[0], (bool)(intptr_t)arglist[1]);
}

/* ReaScript: (string, string, string, double) -> int */
static void *ScoreEditor_Export_vararg(void **arglist, int numparms)
{
    if (numparms < 4) return (void *)(intptr_t)0;
    return (void *)(intptr_t)score_mac_export((const char *)arglist[0], (const char *)arglist[1],
                                                 (const char *)arglist[2], arglist[3] ? *(double *)arglist[3] : 300);
}

/* (REAPER's timers still run under its dialogs: SWELL's run them in the modal loop's mode too) */
static bool ScoreEditor_Modal(void) { return NSApp.modalWindow != nil; }

static void *swell_func(const char *name)
{
    id del = [NSApp delegate];
    if (![del respondsToSelector:@selector(swellGetAPPAPIFunc)]) return NULL;
    void *(*send)(id, SEL) = (void *(*)(id, SEL))objc_msgSend;
    void *(*get)(const char *) = (void *(*)(const char *))send(del, @selector(swellGetAPPAPIFunc));
    if (!get || get(NULL) != (void *)0x100) return NULL;
    return get(name);
}

__attribute__((visibility("default"))) int ReaperPluginEntry(void *instance, reaper_plugin_info_t *rec)
{
    (void)instance;
    if (!rec) {   /* unloading */
        score_mac_action(NULL);
        score_mac_detach();
        if (g_monitor) [NSEvent removeMonitor:g_monitor];
        g_monitor = nil;
        return 0;
    }
    if (rec->caller_version != REAPER_PLUGIN_VERSION || !rec->Register) return 0;
    *(void **)&SWELL_GetDlgItemText = swell_func("GetDlgItemText");   /* (SWELL's GetWindowText is a macro for it) */
    if (!SWELL_GetDlgItemText) return 0;

    rec->Register("API_ScoreEditor_Pinch", (void *)ScoreEditor_Pinch);
    rec->Register("APIdef_ScoreEditor_Pinch", (void *)"double\0\0\0"
                  "Trackpad pinch over the Score Editor's window since the last call, as a zoom factor (1 = none).");
    rec->Register("APIvararg_ScoreEditor_Pinch", (void *)ScoreEditor_Pinch_vararg);

    if (rec->GetFunc) {   /* (REAPER 7.11 and later) */
        *(void **)&GetCustomMenuOrToolbarItem = rec->GetFunc("GetCustomMenuOrToolbarItem");
        *(void **)&AddCustomMenuOrToolbarItem = rec->GetFunc("AddCustomMenuOrToolbarItem");
        *(void **)&DeleteCustomMenuOrToolbarItem = rec->GetFunc("DeleteCustomMenuOrToolbarItem");
    }
    rec->Register("API_ScoreEditor_ToolbarButton", (void *)ScoreEditor_ToolbarButton);
    rec->Register("APIdef_ScoreEditor_ToolbarButton", (void *)"int\0int,bool\0command_id,add\0"
                  "Adds (add=true) or removes the Score Editor's button on REAPER's main toolbar, for that action. "
                  "Returns 1 when the button is there, 0 when it isn't, -1 when REAPER has no toolbar API.");
    rec->Register("APIvararg_ScoreEditor_ToolbarButton", (void *)ScoreEditor_ToolbarButton_vararg);

    rec->Register("API_ScoreEditor_Export", (void *)score_mac_export);
    rec->Register("APIdef_ScoreEditor_Export", (void *)"int\0const char*,const char*,const char*,double\0list_path,out_path,format,dpi\0"
                  "Draws a drawing list written by the Score Editor as a PDF (format \"pdf\") or PNG pages "
                  "(\"png\", at dpi). Returns the number of pages written.");
    rec->Register("APIvararg_ScoreEditor_Export", (void *)ScoreEditor_Export_vararg);
    rec->Register("API_ScoreEditor_VideoStart", (void *)score_mac_video_start);
    rec->Register("API_ScoreEditor_VideoProgress", (void *)score_mac_video_progress);
    rec->Register("API_ScoreEditor_VideoCancel", (void *)score_mac_video_cancel);
    rec->Register("API_ScoreEditor_VideoError", (void *)score_mac_video_error);
    rec->Register("API_ScoreEditor_Modal", (void *)ScoreEditor_Modal);

    if (rec->GetFunc) reaper_mac_set_host(rec->GetFunc);   /* (before the core's API is registered) */
    score_window_register(rec->Register, rec->GetFunc, swell_func, rec->hwnd_main);
    score_mac_register(rec->Register);
    score_mac_action(rec->Register);   /* its action, and the editor opened as REAPER starts: no script needed */
    NSEventMask navigation = NSEventMaskMagnify | NSEventMaskScrollWheel | NSEventMaskOtherMouseDown |
        NSEventMaskOtherMouseUp | NSEventMaskOtherMouseDragged | NSEventMaskLeftMouseDown |
        NSEventMaskLeftMouseUp | NSEventMaskLeftMouseDragged;
    g_monitor = [NSEvent addLocalMonitorForEventsMatchingMask:navigation handler:^NSEvent *(NSEvent *e) {
        if (score_mac_event(e)) return nil;
        if (e.type != NSEventTypeMagnify) return e;
        if (!in_editor(view_at(e))) return e;
        g_zoom *= 1.0 + e.magnification;
        return nil;   /* REAPER would zoom the arrange view */
    }];
    return 1;
}
