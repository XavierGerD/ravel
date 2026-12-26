//! The app's Rust: the MIDI file open (a FileHost) put under the editor, and what the app's menus and the
//! ribbon's transport do with it. The window, the menu bar, the panels and the timer are each system's: macOS's in
//! appkit/ravel_app.m (which calls the ravel_* functions below on the main thread), Windows' in win/, Linux's in
//! linux/ (which call the Rust ones, `start`, `open`... on theirs).

mod gm;
#[cfg(not(target_os = "macos"))]
mod sound;
#[cfg(windows)]
mod win;
#[cfg(target_os = "linux")]
mod linux;

#[cfg(target_os = "macos")]
extern crate score_mac;                                          // (its functions, for the Objective-C)

use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_int, CStr, CString};
use std::path::{Path, PathBuf};

use file_host::FileHost;
use score_ffi::app;
use score_host::{Host, Track};

/// The app, on Windows and Linux: its window, its menus, until it's quit
#[cfg(windows)]
pub fn run() { win::run() }
#[cfg(target_os = "linux")]
pub fn run() { linux::run() }

/// what the menus and the window's title go by; the texts are kept until it's asked again
#[repr(C)]
pub struct Now { pub open: bool, pub unsaved: bool, pub playing: bool, pub path: *const c_char, pub undo: *const c_char, pub redo: *const c_char }

/// the same, for the Rust shells
#[derive(Clone, Default, PartialEq)]
pub struct State { pub open: bool, pub unsaved: bool, pub playing: bool, pub path: Option<PathBuf>, pub undo: Option<String>, pub redo: Option<String> }

/// the frames after opening in which the editor writes what it keeps of a project new to it: not the user's changes
const SETTLING: u32 = 5;

/// REAPER's commands the app's menus give (app.rs's numbers)
pub const SAVE: c_int = 40026;
pub const UNDO: c_int = 40029;
pub const REDO: c_int = 40030;
pub const PLAY: c_int = 40044;
pub const TO_START: c_int = 40042;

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
/// (nothing of Rust's unwinds into the system's code)
fn safely<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or(Err("Ravel ran into an error of its own".into()))
}

// ---- for the Rust shells (Windows, Linux) ----

/// As the app starts: where the editor finds the window's side's functions, the folder of the user's settings and
/// MIDI profiles, where the window opens the first time
pub fn start(get: Option<app::GetFunc>, support: &Path, place: &str) {
    app::shell(get);
    score_ffi::update::version(env!("CARGO_PKG_VERSION"));   // (asked of GitHub as the editor opens: a newer one?)
    SUPPORT.set(support.to_path_buf());
    PLACE.set(place.to_string());
}
/// A MIDI file opened in the editor, in place of the one open: what the user is to be told (Err: it couldn't be,
/// that one is still there)
pub fn open(path: &Path) -> Result<Option<String>, String> {
    safely(|| { let (h, said) = FileHost::open(path)?; show(h, said) })
}
/// A new score: an instrument a line of `names`, `bars` empty bars; it has no file until it's saved
pub fn new(names: &str, bars: i32) -> Result<Option<String>, String> {
    safely(|| {
        let names: Vec<&str> = names.lines().map(str::trim).filter(|n| !n.is_empty()).collect();
        if names.is_empty() { return Err("a score needs an instrument".into()) }
        show(FileHost::new(&names, bars.clamp(1, 999) as usize), None)
    })
}
/// saved where it was opened, or at a path (its own from then on)
pub fn save(to: Option<&Path>) -> Result<(), String> {
    safely(|| { let h = file().ok_or("no file is open")?; match to { Some(p) => h.save_as(p), None => h.save() } })
}
/// The editor closed and its file let go (what's unsaved is lost: asked about before)
pub fn close() { let _ = safely(quit); }
pub fn now() -> State {
    let h = file();
    State { open: h.is_some(), unsaved: h.is_some_and(|h| h.unsaved()), playing: h.is_some_and(|h| h.play_state().unwrap_or(0) & 1 == 1),
            path: h.and_then(|h| h.path()), undo: h.and_then(|h| h.undo_name()), redo: h.and_then(|h| h.redo_name()) }
}
/// One of REAPER's commands, as app.rs asks for them by number (save is the shell's: it may have to ask where)
pub fn command(cmd: c_int) {
    let _ = safely(|| {
        let Some(h) = file() else { return Ok(()) };
        let state = h.play_state().unwrap_or(0);
        match cmd {
            UNDO => { h.undo(); }
            REDO => { h.redo(); }
            PLAY => if state & 1 == 1 { h.stop() } else { h.play() },                    // (play/stop, play, pause, stop)
            1007 => if state & 1 == 0 { h.play() },
            1008 => if state & 1 == 1 { h.pause() } else if state & 2 == 2 { h.play() },
            1016 => h.stop(),
            TO_START => h.set_edit_cursor(0.0, true, true),                                // (to the start, to the end)
            40043 => h.set_edit_cursor(end(h), true, true),
            _ => {}
        }
        Ok(())
    });
}
/// A message from a MIDI keyboard, `ago` seconds ago
pub fn played(msg: &[u8], ago: f64) {
    if msg.is_empty() { return }
    let _ = safely(|| { if let Some(h) = file() { h.played_ago(msg, ago) } Ok(()) });
}
/// After each of the editor's frames
pub fn tick() {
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
/// General MIDI's instrument for a track, by its name: a program (0-127), or 128, the drums
pub fn instrument(track: usize) -> c_int {
    safely(|| Ok(file().and_then(|h| h.track_name(Track(track as *mut _))).map_or(0, |n| gm::program(&n)))).unwrap_or(0)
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
fn quit() -> Result<(), String> {
    app::quit();
    if app::running() { return Err("the editor is in the middle of something: finish that first".into()) }
    if let Some(h) = FILE.take() { h.stop(); sound(h, 0.0); clear_sound() }          // (what sounds, ended)
    score_ffi::install_any(None);
    Ok(())
}
/// where the last item ends (seconds)
fn end(h: &FileHost) -> f64 {
    let tracks = (0..h.track_count().unwrap_or(0)).filter_map(|i| h.track_at(i));
    tracks.flat_map(|t| h.items(t).unwrap_or_default()).map(|i| i.pos + i.len).fold(0.0, f64::max)
}

// ---- the sound ----

#[cfg(target_os = "macos")]
extern "C" {
    /// (appkit/ravel_sound.m) a message for a track's instrument, `wait` seconds from now
    fn ravel_send(track: usize, msg: *const u8, n: usize, wait: f64);
    /// the instruments of the file's tracks let go
    fn ravel_sound_clear();
}
#[cfg(target_os = "macos")]
fn send(track: usize, msg: &[u8], wait: f64) { unsafe { ravel_send(track, msg.as_ptr(), msg.len(), wait) } }
#[cfg(target_os = "macos")]
fn clear_sound() { unsafe { ravel_sound_clear() } }
#[cfg(not(target_os = "macos"))]
fn send(track: usize, msg: &[u8], wait: f64) { sound::send(track, instrument(track), msg, wait) }
#[cfg(not(target_os = "macos"))]
fn clear_sound() { sound::clear() }
/// the system's synthesizer (None: no sound)
#[cfg(windows)]
fn platform_synth() -> Option<Box<dyn sound::Synth>> { win::synth() }
#[cfg(target_os = "linux")]
fn platform_synth() -> Option<Box<dyn sound::Synth>> { linux::synth() }

/// how far ahead what's played is handed over (seconds): longer than a frame of the editor's takes
const AHEAD: f64 = 0.15;
/// what's to be sent now, handed to the sound
fn sound(h: &FileHost, ahead: f64) {
    let now = h.now().unwrap_or(0.0);
    for o in h.pull(ahead) { send(o.track, &o.msg, (o.at - now).max(0.0)) }
}

// ---- for the Objective-C (macOS) ----

/// As the app starts (`start`)
#[no_mangle]
pub unsafe extern "C" fn ravel_start(get: Option<app::GetFunc>, support: *const c_char, place: *const c_char) {
    start(get, Path::new(&text(support)), &text(place));
}
/// A MIDI file opened in the editor, in place of the one open. False: it couldn't be, that one is still there;
/// said: what the user is to be told, either way
#[no_mangle]
pub unsafe extern "C" fn ravel_open(path: *const c_char, said: *mut *const c_char) -> bool {
    let r = open(&PathBuf::from(text(path)));
    let ok = r.is_ok();
    say(r.unwrap_or_else(Some), said);
    ok
}
/// A new score: an instrument a line of `names`, `bars` empty bars. As ravel_open; it has no file until it's saved
#[no_mangle]
pub unsafe extern "C" fn ravel_new(names: *const c_char, bars: c_int, said: *mut *const c_char) -> bool {
    let r = new(&text(names), bars);
    let ok = r.is_ok();
    say(r.unwrap_or_else(Some), said);
    ok
}
/// saved where it was opened, or at a path (its own from then on)
#[no_mangle]
pub unsafe extern "C" fn ravel_save(path: *const c_char, said: *mut *const c_char) -> bool {
    let to = (!path.is_null()).then(|| PathBuf::from(text(path)));
    let r = save(to.as_deref());
    let ok = r.is_ok();
    say(r.err(), said);
    ok
}
#[no_mangle]
pub extern "C" fn ravel_close() { close() }
#[no_mangle]
pub unsafe extern "C" fn ravel_now(out: *mut Now) {
    let s = now();
    let now = KEPT.with_borrow_mut(|k| {
        k.path = c(&s.path.as_ref().map_or(String::new(), |p| p.to_string_lossy().into_owned()));
        k.undo = c(&s.undo.clone().unwrap_or_default());
        k.redo = c(&s.redo.clone().unwrap_or_default());
        let at = |t: &CString| if t.is_empty() { std::ptr::null() } else { t.as_ptr() };
        Now { open: s.open, unsaved: s.unsaved, playing: s.playing, path: at(&k.path), undo: at(&k.undo), redo: at(&k.redo) }
    });
    *out = now;
}
#[no_mangle]
pub extern "C" fn ravel_command(cmd: c_int) { command(cmd) }
#[no_mangle]
pub extern "C" fn ravel_instrument(track: usize) -> c_int { instrument(track) }
#[no_mangle]
pub unsafe extern "C" fn ravel_played(msg: *const u8, n: usize, ago: f64) {
    if msg.is_null() || n == 0 { return }
    played(std::slice::from_raw_parts(msg, n), ago);
}
#[no_mangle]
pub extern "C" fn ravel_tick() { tick() }

/// The instruments of a new score's panel: a name, its instruments (one a line)
pub const ENSEMBLES: [(&str, &str); 7] = [
    ("Piano", "Piano"),
    ("Voice and piano", "Voice\nPiano"),
    ("String quartet", "Violin I\nViolin II\nViola\nVioloncello"),
    ("Choir", "Soprano\nAlto\nTenor\nBass"),
    ("Wind quintet", "Flute\nOboe\nClarinet in Bb\nHorn in F\nBassoon"),
    ("Band", "Voice\nElectric guitar\nPiano\nBass guitar\nDrum set"),
    ("Orchestra", "Flutes\nOboes\nClarinets in Bb\nBassoons\nHorns in F\nTrumpets in C\nTrombones\nTuba\nTimpani\nHarp\nViolins I\nViolins II\nViolas\nVioloncellos\nContrabasses"),
];

/// "a,b,separator=|,extrawidth=320" (GetUserInputs' captions): the fields' names, the separator, the extra width
pub fn captions(captions: &str, count: usize) -> (Vec<String>, String, f64) {
    let (mut names, mut sep, mut wide) = (vec![], ",".to_string(), 0.0);
    for c in captions.split(',') {
        if let Some(s) = c.strip_prefix("separator=").filter(|s| !s.is_empty()) { sep = s.to_string() }
        else if let Some(w) = c.strip_prefix("extrawidth=") { wide += w.trim().parse::<f64>().unwrap_or(0.0) }
        else if names.len() < count { names.push(c.to_string()) }
    }
    (names, sep, wide)
}

/// what an undo or redo menu item says: "Undo", or "Undo Delete notes"
pub fn undo_label(does: &str, what: Option<&str>) -> String {
    match what {
        None => does.to_string(),
        Some(name) => {
            let name = name.strip_prefix("Score Editor: ").unwrap_or(name);
            let mut cs = name.chars();
            let first: String = cs.next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
            format!("{does} {first}{}", cs.as_str())
        }
    }
}

/// a text put in a C buffer of `n` bytes (a REAPER function's answer), whole characters only: whether all fitted
///
/// # Safety
/// `buf` must hold `n` bytes.
pub unsafe fn put(buf: *mut c_char, n: c_int, s: &str) -> bool {
    if buf.is_null() || n < 1 { return false }
    let mut end = s.len().min(n as usize - 1);
    while !s.is_char_boundary(end) { end -= 1 }
    std::ptr::copy_nonoverlapping(s.as_ptr(), buf as *mut u8, end);
    *buf.add(end) = 0;
    end == s.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captions_read() {
        assert_eq!(captions("Bar,Beat,separator=|,extrawidth=320", 2), (vec!["Bar".into(), "Beat".into()], "|".into(), 320.0));
        assert_eq!(captions("one", 3), (vec!["one".into()], ",".into(), 0.0));
    }

    #[test]
    fn undo_labels() {
        assert_eq!(undo_label("Undo", None), "Undo");
        assert_eq!(undo_label("Redo", Some("Score Editor: delete notes")), "Redo Delete notes");
    }

    #[test]
    fn put_whole_characters() {
        let mut b = [0 as c_char; 4];
        assert!(!unsafe { put(b.as_mut_ptr(), 4, "aéb") });
        assert_eq!(unsafe { CStr::from_ptr(b.as_ptr()) }.to_str().unwrap(), "aé");
    }
}
