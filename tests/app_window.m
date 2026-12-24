/* The app's window (hosts/app), driven as a user would: AppKit's own events, one after the other. Compiled and run by
   test_app.py with a folder that has a.mid, b.mid and bad.mid. The window is unseen: transparent, never in front. */
#import "../hosts/app/appkit/ravel_app.h"
#import "../hosts/app/appkit/ravel_sound.h"
#import "../macos/score_mac/appkit/score_mac.h"

static int g_fails;
static RavelApp *g;
static NSString *g_dir;
static void check(const char *what, BOOL ok) { printf("%s %s\n", ok ? "PASS" : "FAIL", what); if (!ok) g_fails++; }
/* the app run for a while: its events, its timer */
static void run(double secs)
{
    NSDate *until = [NSDate dateWithTimeIntervalSinceNow:secs];
    while (until.timeIntervalSinceNow > 0) @autoreleasepool {
        NSEvent *e = [NSApp nextEventMatchingMask:NSEventMaskAny untilDate:until inMode:NSDefaultRunLoopMode dequeue:YES];
        if (e) [NSApp sendEvent:e];
    }
}
static void user(NSString *op) { score_mac_window(op.UTF8String); }
/* a key (macOS's code), its characters, without modifiers; Command is 4, Shift 8 */
static void key(int code, NSString *chars, NSString *plain, int keys)
{
    NSData *d = [NSJSONSerialization dataWithJSONObject:@{ @"op": @"user_key", @"code": @(code), @"chars": chars, @"plain": plain, @"keys": @(keys) } options:0 error:nil];
    user([[NSString alloc] initWithData:d encoding:NSUTF8StringEncoding]);
    run(0.25);
}
static void click(double x, double y)
{
    double k = ravel_window().backingScaleFactor;
    for (int down = 1; down >= 0; down--) {
        user([NSString stringWithFormat:@"{\"op\":\"user_mouse\",\"button\":\"left\",\"down\":%s,\"x\":%g,\"y\":%g}", down ? "true" : "false", x * k, y * k]);
        run(0.12);
    }
    user(@"{\"op\":\"user_mouse\",\"free\":true}");
    run(0.15);
}
static void picture(NSString *name) { user([NSString stringWithFormat:@"{\"op\":\"user_picture\",\"chars\":\"%@/%@.png\"}", g_dir, name]); }
static NSString *in_dir(NSString *name) { return [g_dir stringByAppendingPathComponent:name]; }
static RavelNow now(void) { RavelNow n; ravel_now(&n); return n; }
static NSMenuItem *item(NSString *menu, NSUInteger i) { NSMenuItem *x = [NSApp.mainMenu itemWithTitle:menu].submenu.itemArray[i]; [g validateMenuItem:x]; return x; }

int main(void)
{
    const char *dir = getenv("RAVEL_TEST_DIR");      /* (not an argument: AppKit opens those as files) */
    if (!dir) return 2;
    @autoreleasepool {
        g_dir = @(dir);
        [NSApplication sharedApplication].activationPolicy = NSApplicationActivationPolicyProhibited;
        g = [RavelApp new];
        g.quiet = YES;
        g.support = [NSURL fileURLWithPath:in_dir(@"support") isDirectory:YES];
        NSApp.delegate = g;
        [NSApp finishLaunching];
        run(0.1);
        check("started: no window, Save greyed out, Open not", !ravel_window() && !now().open && ![g validateMenuItem:item(@"File", 5)] && [g validateMenuItem:item(@"File", 0)] && [g validateMenuItem:item(@"File", 1)]);

        check("a MIDI file opened", [g openPath:in_dir(@"a.mid")] && !g.said);
        if (g.said) printf("NOTE said: %s\n", g.said.UTF8String);
        run(0.6);
        NSWindow *w = ravel_window();
        check("its window: its name, its file, nothing to save", w.visible && [w.title isEqualToString:@"a.mid"] && [w.representedFilename hasSuffix:@"/a.mid"] && !w.documentEdited && !now().unsaved);
        check("nothing to undo", !now().undo && ![g validateMenuItem:item(@"Edit", 0)]);
        picture(@"a");

        key(0, @"a", @"a", 4);
        key(126, @"\uF700", @"\uF700", 8);
        check("Command+A, Shift+Up: a change to save, and to undo by its name", now().unsaved && w.documentEdited && now().undo && [item(@"Edit", 0).title hasPrefix:@"Undo "]);
        printf("NOTE the Edit menu: %s\n", item(@"Edit", 0).title.UTF8String);
        picture(@"a_up");
        key(6, @"z", @"z", 4);
        check("Command+Z: undone, to be done again", now().redo && [g validateMenuItem:item(@"Edit", 1)]);
        { NSMenuItem *i = item(@"Edit", 1); [NSApp sendAction:i.action to:i.target from:i]; }
        run(0.2);
        key(1, @"s", @"s", 4);
        check("redone from the menu; Command+S: saved, with its sidecar", !now().unsaved && !w.documentEdited && !g.said && [NSFileManager.defaultManager fileExistsAtPath:in_dir(@"a.mid.rv")]);

        ravel_command(40044);
        run(0.4);
        check("played; the menu says Stop", now().playing && (item(@"Transport", 0), [item(@"Transport", 0).title isEqualToString:@"Stop"]));
        picture(@"playing");
        double peak = ravel_sound_peak(0.5);
        printf("NOTE the loudest sample: %g\n", peak);
        check("heard: the app's own sounds, not too loud", peak > 0.01 && peak < 1);
        key(49, @" ", @" ", 0);
        check("Space: stopped", !now().playing);
        run(0.2);
        ravel_sound_peak(4);
        check("...and nothing sounds on", ravel_sound_peak(0.5) < 0.001);
        check("playing changed nothing", !now().unsaved);

        check("a file that isn't MIDI: said, the one open still there", ![g openPath:in_dir(@"bad.mid")] && g.said.length && now().open && [ravel_window().title isEqualToString:@"a.mid"]);
        printf("NOTE said: %s\n", g.said.UTF8String);
        g.said = nil;

        check("another file, in its place", [g openPath:in_dir(@"b.mid")] && !g.said);
        run(0.6);
        check("...its name, nothing to undo or save", [ravel_window().title isEqualToString:@"b.mid"] && ravel_window() != w && !now().undo && !now().unsaved);
        picture(@"b");
        w = nil;

        /* the ribbon's tabs clicked (their place in points) */
        const struct { double x; NSString *name; } tabs[] = { { 29, @"view" }, { 81, @"score" }, { 193, @"filter" }, { 138, @"layout" } };
        for (int i = 0; i < 4; i++) { click(tabs[i].x, 14); picture(tabs[i].name); }

        NSRect f = ravel_window().frame;
        f.origin.x += 30; f.size.width -= 200;
        [ravel_window() setFrame:f display:YES];
        run(0.3);
        picture(@"narrow");
        [ravel_window() performClose:nil];
        run(0.2);
        check("closed: no window, no file, the app still there", !ravel_window() && !now().open && !g.said);
        check("opened again", [g openPath:in_dir(@"a.mid")]);
        run(0.5);
        check("...where the window was", fabs(ravel_window().frame.origin.x - f.origin.x) <= 1 && fabs(ravel_window().frame.size.width - f.size.width) <= 1);
        check("...what was saved: nothing to save", !now().unsaved && !g.said);
        picture(@"a_again");

        check("a new score", [g newScore:@"Flute\n\n Drum set \n" bars:12] && !g.said);
        run(0.6);
        check("...untitled, nothing to save", [ravel_window().title isEqualToString:@"Untitled"] && !now().path && !now().unsaved && !now().undo);
        picture(@"new");
        const char *said = NULL;
        check("...saved to a file: its name", ravel_save(in_dir(@"new.mid").fileSystemRepresentation, &said) && !said);
        run(0.2);
        check("...in the title", [ravel_window().title isEqualToString:@"new.mid"]);
        check("one with no instruments isn't made, the one open still there", ![g newScore:@" \n" bars:4] && g.said.length && now().open);
        g.said = nil;
        [g applicationWillTerminate:[NSNotification notificationWithName:@"quit" object:nil]];
        check("quit: all let go", !ravel_window() && !now().open);
    }
    printf("FAILS: %d\n", g_fails);
    return g_fails != 0;
}
