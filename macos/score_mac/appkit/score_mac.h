#import <Cocoa/Cocoa.h>
#import <CoreText/CoreText.h>
#include <stdbool.h>
#include <stdint.h>

typedef struct ScoreMacState ScoreMacState;
typedef struct {
    uint32_t tag;
    double v[8];
    const double *points;
    size_t count;
    const char *face, *text;
} ScoreMacCommand;
ScoreMacState *score_mac_new(void);
void score_mac_free(ScoreMacState *s);
void score_mac_scene(ScoreMacState *s, const char *text);
void score_mac_line(ScoreMacState *s, int id, const char *text);
bool score_mac_has_line(const ScoreMacState *s, int id);
void score_mac_overlay(ScoreMacState *s, const char *text);
void score_mac_size(ScoreMacState *s, double w, double h);                        /* the window, which the view covers */
void score_mac_place(ScoreMacState *s, double x, double y, double w, double h);   /* the score in it */
void score_mac_set_view(ScoreMacState *s, double x, double y, double sp);
bool score_mac_get_view(ScoreMacState *s, double out[3]);
void score_mac_navigate(ScoreMacState *s, int kind, double a, double b, double x, double y, bool ctrl, bool shift);
void score_mac_draw(const ScoreMacState *s, void *ctx, void (*draw)(void *, const ScoreMacCommand *));

/* The editor's window (macos/score_mac/src/window.rs; its AppKit side: score_window.m). */
typedef struct {
    double w, h, scale;            /* its inside (pixels), the screen's pixels a point */
    double x, y, fw, fh;           /* floating: its bottom left, its inside (points) */
    double mx, my;                 /* the mouse in it (pixels) */
    int docker;                    /* -1: floating */
    uint32_t keys;                 /* the modifiers held, as gfx.mouse_cap has them */
    bool visible, focus, over;
} ScoreMacWindowInfo;
typedef struct {
    bool (*open)(const char *title, bool docked, int docker, double x, double y, double w, double h, uint32_t bg);
    void (*close)(void);
    bool (*info)(ScoreMacWindowInfo *info);
    void (*user)(const char *what, bool down, double x, double y, int n, const char *chars, const char *plain, uint32_t keys);
} ScoreMacWindowHooks;
const char *score_mac_window(const char *json);
void score_mac_press(uint32_t button, bool down, uint32_t keys);
void score_mac_turn(double up, double across, uint32_t keys);
void score_mac_lost(void);
bool score_mac_key(uint16_t code, const char *chars, const char *plain, uint32_t keys, bool repeat);
void score_mac_menu(const char *menu, void *ctx, void (*add)(void *ctx, int what, int number, bool grayed, bool checked, const char *label));
/* score_window.m's */
void score_window_register(int (*reg)(const char *, void *), void *(*get)(const char *), void *(*swell)(const char *), void *hwnd_main);
ScoreMacWindowHooks score_window_hooks(void);
NSView *score_window_view(void);              /* what takes its mouse and keys, nil: no window */

void score_mac_register(int (*reg)(const char *, void *));
/* The core's ScoreCore_* API (core/score_ffi), registered with REAPER (score_mac_register does). */
typedef struct {
    bool (*measure)(const char *face, double px, bool bold, bool italic, const char *text, double *width);
    bool (*view_ready)(void);
    bool (*has_line)(int id);
    void (*set_line)(int id, const char *text);
    ScoreMacWindowHooks window;
} ScoreMacCoreHooks;
int score_mac_register_core(int (*reg)(const char *, void *), const ScoreMacCoreHooks *hooks);
/* A text's width as the core measures it (CoreText; false: no such font). For the tests too. */
bool score_mac_measure(const char *face, double px, bool bold, bool italic, const char *text, double *width);
void score_mac_detach(void);
/* The editor's action registered by the extension (core/score_ffi/src/action.rs); NULL: removed. */
void score_mac_action(int (*reg)(const char *, void *));
/* The fonts inside the extension: file i and its length, NULL after the last; and a family's descriptor. */
const uint8_t *score_mac_font(size_t i, size_t *len);
CTFontDescriptorRef score_mac_descriptor(NSString *family) CF_RETURNS_RETAINED;
CTFontDescriptorRef score_mac_face(NSString *family, BOOL bold, BOOL italic) CF_RETURNS_RETAINED;
void score_mac_cell(CTFontRef f, double *cell, double *ascent);
BOOL score_mac_event(NSEvent *event);
/* Also used by the offscreen renderer harness. */
void score_mac_render(ScoreMacState *s, CGContextRef context);
/* The exported pages drawn (score_export.m): how many were written. */
int score_mac_export(const char *list_path, const char *out_path, const char *format, double dpi);
/* A video's encoding (score_export.m), one at a time, on threads of its own: the pages' drawing list (as for
   score_mac_export), the frames (core/score_core/src/video.rs's Film text), the sound (a WAV; NULL or "": none)
   and the .mp4 to write. Started: 1 (0: one is running, or what it's given can't be read). Its progress: 0 to 1
   while it runs, 2 once written, -1 failed, -2 cancelled (the file then deleted), -3 none started. */
int score_mac_video_start(const char *list_path, const char *frames_path, const char *wav_path, const char *out_path);
double score_mac_video_progress(void);
void score_mac_video_cancel(void);
/* why the last one failed ("": it didn't) */
const char *score_mac_video_error(void);
