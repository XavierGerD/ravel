//! The app's Rust: the MIDI file open (a FileHost) put under the editor, and what the app's menus and the
//! ribbon's transport do with it. The rest is appkit/ravel_app.m's (the window, the menu bar, the panels, the
//! timer), which calls these on the main thread.

mod gm;

extern crate score_mac;                                          // (its functions, for the Objective-C)

use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_int, CStr, CString};
use std::path::{Path, PathBuf};

use file_host::FileHost;
use score_ffi::app;
use score_host::{Host, Track};

/// what the menus and the window's title go by; the texts are kept until it's asked again
#[repr(C)]
pub struct Now { pub open: bool, pub unsaved: bool, pub playing: bool, pub path: *const c_char, pub undo: *const c_char, pub redo: *const c_char }

/// the frames after opening in which the editor writes what it keeps of a project new to it: not the user's changes
const SETTLING: u32 = 5;

#[derive(Default)]
struct Kept { path: CString, undo: CString, redo: CString, said: CString }
thread_local! {
    /// the file open (let go never: the core holds it for as long as it runs, and a song is small)
    static FILE: Cell<Option<&'static FileHost>> = const { Cell::new(None) };
    static FRAMES: Cell<u32> = const { Cell::new(0) };
    static SUPPORT: RefCell<PathBuf> = RefCell::default();
    /// where the window opens the first time, as the editor keeps it ("dock x y w h")
    static PLACE: RefCell<String> = RefCell::default();
    static KEPT: RefCell<Kept> = RefCell::default();
}

fn file() -> Option<&'static FileHost> { FILE.get() }
fn c(s: &str) -> CString { CString::new(s.replace('\0', "")).unwrap_or_default() }
unsafe fn text(p: *const c_char) -> String { if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() } }
/// what the user is to be told, for the Objective-C (null: nothing), kept until the next
fn say(what: Option<String>, to: *mut *const c_char) {
    let p = what.map_or(std::ptr::null(), |t| KEPT.with(|k| { let mut k = k.borrow_mut(); k.said = c(&t); k.said.as_ptr() }));
    if !to.is_null() { unsafe { *to = p } }
}
/// (nothing of Rust's unwinds into the Objective-C)
fn safely<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or(Err("Ravel ran into an error of its own".into()))
}

/// As the app starts: where the editor finds the window's side's functions, the folder of the user's settings and
/// MIDI profiles, where the window opens the first time
#[no_mangle]
pub unsafe extern "C" fn ravel_start(get: Option<app::GetFunc>, support: *const c_char, place: *const c_char) {
    app::shell(get);
    SUPPORT.set(text(support).into());
    PLACE.set(text(place));
}

fn open(path: &Path) -> Result<Option<String>, String> {
    let (h, said) = FileHost::open(path)?;
    show(h, said)
}
/// the editor on a project, in place of the one open
fn show(h: FileHost, said: Option<String>) -> Result<Option<String>, String> {
    // (the one open until now is closed first: its window's place goes to the settings read below)
    quit()?;
    let support = SUPPORT.with_borrow(|p| p.clone());
    let _ = std::fs::create_dir_all(&support);
    h.settings(&support.join("settings.json"));
    if h.setting_get("ScoreEditor", "window").is_none() { PLACE.with_borrow(|p| h.setting_set("ScoreEditor", "window", p)); }
    let h: &'static FileHost = Box::leak(Box::new(h));
    score_ffi::another_project();
    score_ffi::install_any(Some(h));
    FILE.set(Some(h));
    FRAMES.set(0);
    if !app::ScoreCore_Run(0, 0) {                               // (it said why)
        FILE.set(None);
        score_ffi::install_any(None);
        return Ok(None)
    }
    Ok(said)
}
/// A MIDI file opened in the editor, in place of the one open. False: it couldn't be, that one is still there;
/// said: what the user is to be told, either way
#[no_mangle]
pub unsafe extern "C" fn ravel_open(path: *const c_char, said: *mut *const c_char) -> bool {
    let path = PathBuf::from(text(path));
    let r = safely(|| open(&path));
    let ok = r.is_ok();
    say(r.unwrap_or_else(Some), said);
    ok
}
/// A new score: an instrument a line of `names`, `bars` empty bars. As ravel_open; it has no file until it's saved
#[no_mangle]
pub unsafe extern "C" fn ravel_new(names: *const c_char, bars: c_int, said: *mut *const c_char) -> bool {
    let names = text(names);
    let r = safely(|| {
        let names: Vec<&str> = names.lines().map(str::trim).filter(|n| !n.is_empty()).collect();
        if names.is_empty() { return Err("a score needs an instrument".into()) }
        show(FileHost::new(&names, bars.clamp(1, 999) as usize), None)
    });
    let ok = r.is_ok();
    say(r.unwrap_or_else(Some), said);
    ok
}
/// saved where it was opened, or at a path (its own from then on)
#[no_mangle]
pub unsafe extern "C" fn ravel_save(path: *const c_char, said: *mut *const c_char) -> bool {
    let to = (!path.is_null()).then(|| PathBuf::from(text(path)));
    let r = safely(|| { let h = file().ok_or("no file is open")?; match &to { Some(p) => h.save_as(p), None => h.save() } });
    let ok = r.is_ok();
    say(r.err(), said);
    ok
}

fn quit() -> Result<(), String> {
    app::quit();
    if app::running() { return Err("the editor is in the middle of something: finish that first".into()) }
    if let Some(h) = FILE.take() { h.stop(); sound(h, 0.0); unsafe { ravel_sound_clear() } }          // (what sounds, ended)
    score_ffi::install_any(None);
    Ok(())
}
/// The editor closed and its file let go (what's unsaved is lost: asked about before)
#[no_mangle]
pub extern "C" fn ravel_close() { let _ = safely(quit); }

#[no_mangle]
pub unsafe extern "C" fn ravel_now(out: *mut Now) {
    let h = file();
    let now = KEPT.with_borrow_mut(|k| {
        k.path = c(&h.and_then(|h| h.path()).map_or(String::new(), |p| p.to_string_lossy().into_owned()));
        k.undo = c(&h.and_then(|h| h.undo_name()).unwrap_or_default());
        k.redo = c(&h.and_then(|h| h.redo_name()).unwrap_or_default());
        let at = |t: &CString| if t.is_empty() { std::ptr::null() } else { t.as_ptr() };
        Now { open: h.is_some(), unsaved: h.is_some_and(|h| h.unsaved()), playing: h.is_some_and(|h| h.play_state().unwrap_or(0) & 1 == 1),
              path: at(&k.path), undo: at(&k.undo), redo: at(&k.redo) }
    });
    *out = now;
}

/// where the last item ends (seconds)
fn end(h: &FileHost) -> f64 {
    let tracks = (0..h.track_count().unwrap_or(0)).filter_map(|i| h.track_at(i));
    tracks.flat_map(|t| h.items(t).unwrap_or_default()).map(|i| i.pos + i.len).fold(0.0, f64::max)
}
/// one of REAPER's commands, as app.rs asks for them by number (save is the Objective-C's: it may have to say
/// something)
#[no_mangle]
pub extern "C" fn ravel_command(cmd: c_int) {
    let _ = safely(|| {
        let Some(h) = file() else { return Ok(()) };
        let state = h.play_state().unwrap_or(0);
        match cmd {
            40029 => { h.undo(); }
            40030 => { h.redo(); }
            40044 => if state & 1 == 1 { h.stop() } else { h.play() },                     // (play/stop, play, pause, stop)
            1007 => if state & 1 == 0 { h.play() },
            1008 => if state & 1 == 1 { h.pause() } else if state & 2 == 2 { h.play() },
            1016 => h.stop(),
            40042 => h.set_edit_cursor(0.0, true, true),                                   // (to the start, to the end)
            40043 => h.set_edit_cursor(end(h), true, true),
            _ => {}
        }
        Ok(())
    });
}

extern "C" {
    /// (appkit/ravel_sound.m) a message for a track's instrument, `wait` seconds from now
    fn ravel_send(track: usize, msg: *const u8, n: usize, wait: f64);
    /// the instruments of the file's tracks let go
    fn ravel_sound_clear();
}
/// how far ahead what's played is handed over (seconds): longer than a frame of the editor's takes
const AHEAD: f64 = 0.15;

/// General MIDI's instrument for a track, by its name: a program (0-127), or 128, the drums
#[no_mangle]
pub extern "C" fn ravel_instrument(track: usize) -> c_int {
    safely(|| Ok(file().and_then(|h| h.track_name(Track(track as *mut _))).map_or(0, |n| gm::program(&n)))).unwrap_or(0)
}
/// A message from a MIDI keyboard, `ago` seconds ago
#[no_mangle]
pub unsafe extern "C" fn ravel_played(msg: *const u8, n: usize, ago: f64) {
    if msg.is_null() || n == 0 { return }
    let msg = std::slice::from_raw_parts(msg, n);
    let _ = safely(|| { if let Some(h) = file() { h.played_ago(msg, ago) } Ok(()) });
}
/// what's to be sent now, handed to the sound
fn sound(h: &FileHost, ahead: f64) {
    let now = h.now().unwrap_or(0.0);
    for o in h.pull(ahead) { unsafe { ravel_send(o.track, o.msg.as_ptr(), o.msg.len(), (o.at - now).max(0.0)) } }
}

/// After each of the editor's frames
#[no_mangle]
pub extern "C" fn ravel_tick() {
    let _ = safely(|| {
        let Some(h) = file() else { return Ok(()) };
        sound(h, AHEAD);
        let n = FRAMES.get();
        if n < SETTLING {
            FRAMES.set(n + 1);
            if n + 1 == SETTLING { h.as_saved() }
        }
        // (its window closed: the editor has gone, and the file with it)
        if !app::running() { quit()? }
        Ok(())
    });
}
