/* What Ravel's app plays, and the MIDI keyboards played into it (ravel_sound.m). Main thread only. */
#import <Foundation/Foundation.h>

/* where the sound goes: the names for the menu, the first the app's own sounds, then its own MIDI port for other
   apps to listen to, then the MIDI ports there are now */
NSArray<NSString *> *ravel_outputs(void);
NSString *ravel_output(void);
void ravel_output_set(NSString *name);       /* (one not there: the app's own sounds, until it's back) */
/* as the app starts (offline: the tests; nothing is heard, no MIDI port is made or listened to) */
void ravel_sound_start(BOOL offline);
void ravel_sound_stop(void);
/* offline: the loudest sample of the next secs seconds of the app's own sounds */
double ravel_sound_peak(double secs);
