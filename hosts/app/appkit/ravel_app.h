/* Ravel on its own (macOS): the app around the editor. */
#import <Cocoa/Cocoa.h>

@interface RavelApp : NSObject <NSApplicationDelegate, NSWindowDelegate, NSMenuItemValidation>
@property(nonatomic) BOOL quiet;      /* (the tests: no panel or message shown, what's said kept in `said`; the window unseen) */
@property(nonatomic, copy) NSString *said;
@property(nonatomic, copy) NSURL *support;      /* the settings' and MIDI profiles' folder */
- (BOOL)openPath:(NSString *)path;
- (BOOL)newScore:(NSString *)instruments bars:(int)bars;      /* an instrument a line */
- (void)frame;                        /* what the timer runs, about 30 times a second */
@end
NSWindow *ravel_window(void);         /* the editor's, nil: no file is open */

/* hosts/app/src/lib.rs's */
typedef struct { bool open, unsaved, playing; const char *path, *undo, *redo; } RavelNow;
void ravel_start(void *(*get)(const char *name), const char *support, const char *place);
bool ravel_open(const char *path, const char **said);
bool ravel_new(const char *names, int bars, const char **said);
bool ravel_save(const char *path, const char **said);
void ravel_close(void);
void ravel_now(RavelNow *now);
void ravel_command(int command);
void ravel_tick(void);
