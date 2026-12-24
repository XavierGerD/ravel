//! The editor whole, frame by frame, on a MIDI file and no DAW (docs/HOSTS.md, phase 8): opened,
//! edited by its own keys and acts, undone, played, saved and opened again. The window is a table of
//! functions that keep what they're given.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr, CString};

use file_host::{smf, FileHost};
use score_ffi::app::ScoreCore_App;
use score_host::Host;
use serde_json::{json, Value};

#[derive(Default)]
struct Window { lines: HashMap<i32, String>, scene: String, calls: usize, answer: CString, console: String, host: Option<&'static FileHost> }
thread_local! { static WINDOW: RefCell<Window> = RefCell::default(); }
fn window<T>(f: impl FnOnce(&mut Window) -> T) -> T { WINDOW.with(|w| f(&mut w.borrow_mut())) }
unsafe fn text(p: *const c_char) -> String { CStr::from_ptr(p).to_string_lossy().into_owned() }

unsafe extern "C" fn win(op: *const c_char) -> *const c_char {
    let open = !text(op).contains("\"close\"");
    let v = json!({ "open": open, "w": 1200, "h": 900, "scale": 1, "dock": 0, "x": 0, "y": 0, "fw": 1200, "fh": 900, "mx": -1, "my": -1, "cap": 0, "focus": true, "key": 0 });
    window(|w| { w.answer = CString::new(v.to_string()).unwrap(); w.answer.as_ptr() })
}
extern "C" fn attach() -> bool { true }
extern "C" fn nothing() {}
extern "C" fn rect(_: c_int, _: c_int, _: c_int, _: c_int) {}
extern "C" fn view(_: f64, _: f64, _: f64) {}
unsafe extern "C" fn get_view(_: *mut f64, _: *mut f64, _: *mut f64, moved: *mut c_int) { *moved = 0 }
unsafe extern "C" fn scene(t: *const c_char) { let t = text(t); window(|w| { w.scene = t; w.calls += 1 }) }
unsafe extern "C" fn overlay(_: *const c_char) { window(|w| w.calls += 1) }
unsafe extern "C" fn line(id: c_int, t: *const c_char) { let t = text(t); window(|w| { w.lines.insert(id, t); }) }
extern "C" fn has_line(id: c_int) -> bool { window(|w| w.lines.contains_key(&id)) }
unsafe extern "C" fn console(t: *const c_char) { let t = text(t); window(|w| w.console += &t) }
extern "C" fn command(cmd: c_int, _: c_int) {
    let h = window(|w| w.host).unwrap();
    match cmd { 40029 => { h.undo(); } 40030 => { h.redo(); } 40044 => if h.play_state() == Some(1) { h.stop() } else { h.play() }, _ => {} }
}
unsafe extern "C" fn get(name: *const c_char) -> *mut c_void {
    match CStr::from_ptr(name).to_bytes() {
        b"ScoreView_Window" => win as *mut c_void,
        b"ScoreView_Attach" => attach as *mut c_void,
        b"ScoreView_Detach" => nothing as *mut c_void,
        b"ScoreView_SetRect" => rect as *mut c_void,
        b"ScoreView_SetView" => view as *mut c_void,
        b"ScoreView_GetView" => get_view as *mut c_void,
        b"ScoreView_SetScene" => scene as *mut c_void,
        b"ScoreView_SetOverlay" => overlay as *mut c_void,
        b"ScoreView_SetLine" => line as *mut c_void,
        b"ScoreView_HasLine" => has_line as *mut c_void,
        b"ShowConsoleMsg" => console as *mut c_void,
        b"Main_OnCommand" => command as *mut c_void,
        _ => std::ptr::null_mut(),
    }
}

/// an editor open on a project
struct Editor { id: String, h: &'static FileHost }
fn app(op: Value) -> String {
    let c = CString::new(op.to_string()).unwrap();
    let r = unsafe { ScoreCore_App(c.as_ptr()) };
    assert!(!r.is_null(), "{op}: {}", unsafe { text(score_ffi::ScoreCore_Error()) });
    unsafe { text(r) }
}
impl Editor {
    fn open(h: FileHost) -> Editor {
        let h: &'static FileHost = Box::leak(Box::new(h));
        score_ffi::app::shell(Some(get));
        score_ffi::install_any(Some(h));
        window(|w| *w = Window { host: Some(h), ..Window::default() });
        let id = app(json!({ "op": "open", "cmd": 0, "section": 0 }));
        let e = Editor { id: id.chars().filter(|c| c.is_ascii_digit()).collect(), h };
        e.frames(3);
        e
    }
    fn ask(&self, mut op: Value) -> String { op["id"] = json!(self.id.parse::<i64>().unwrap()); app(op) }
    fn frames(&self, n: usize) { for _ in 0..n { self.ask(json!({ "op": "frame" })); } }
    fn key(&self, c: i64, cap: i64) { self.ask(json!({ "op": "key", "c": c, "win": { "cap": cap } })); self.ask(json!({ "op": "view", "win": { "cap": 0 } })); self.frames(2) }
    fn run(&self, name: &str) { self.ask(json!({ "op": "run", "run": name })); self.frames(2) }
    fn act(&self, name: &str, facts: Value) { self.ask(json!({ "op": "act", "act": name, "facts": facts })); self.frames(2) }
    fn pitches(&self, track: i32) -> Vec<i32> {
        self.h.track_clips(self.h.track_at(track).unwrap()).into_iter().flat_map(|c| self.h.notes(c)).map(|n| n.pitch).collect()
    }
    /// how many noteheads the pages show
    fn heads(&self) -> usize { let c = CString::new("{}").unwrap(); unsafe { text(score_ffi::ScoreCore_FindNotes(c.as_ptr())) }.split(|c: char| !c.is_ascii_digit()).filter(|n| !n.is_empty()).count() }
}

fn file(bars: i64) -> Vec<u8> {
    let ev = |tick, msg: &[u8]| smf::Event { tick, msg: msg.to_vec() };
    let part = |name: &str, base: u8| {
        let mut t = vec![ev(0, &[b"\xFF\x03", name.as_bytes()].concat())];
        for i in 0..bars * 4 { let p = base + [0, 2, 4, 5][i as usize % 4]; t.push(ev(i * 480, &[0x90, p, 80])); t.push(ev(i * 480 + 480, &[0x80, p, 0])) }
        t
    };
    smf::write(&smf::Smf { format: 1, div: 480, tracks: vec![vec![ev(0, &[0xFF, 0x51, 7, 0xA1, 0x20]), ev(0, &[0xFF, 0x58, 4, 2, 24, 8])], part("Flute", 72), part("Cello", 48)] })
}

/// (the host is the process's: one test at a time)
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn alone() -> std::sync::MutexGuard<'static, ()> { ONE.lock().unwrap_or_else(|e| e.into_inner()) }

const ALL: i64 = 1;                                              // (Ctrl+A)
const UP: i64 = 30064;

#[test]
fn the_editor_on_a_file() {
    let _one = alone();
    let dir = std::env::temp_dir().join(format!("ravel-editor-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("piece.mid");
    std::fs::write(&path, file(8)).unwrap();
    let (h, said) = FileHost::open(&path).unwrap();
    assert_eq!(said, None);
    let e = Editor::open(h);
    assert_eq!(e.heads(), 64, "both instruments, eight bars");
    assert!(window(|w| w.scene.contains("\nI 1 ") && !w.lines.is_empty()), "the lines on their page");
    e.h.as_saved();

    // at rest: nothing read, laid out or sent again
    let (calls, rev) = (window(|w| w.calls), e.h.change_count());
    e.frames(10);
    assert_eq!((window(|w| w.calls), e.h.change_count(), e.h.unsaved()), (calls, rev, false));

    // an edit by the keys, undone, done again
    let was = e.pitches(0);
    e.key(ALL, 4);
    e.key(UP, 8);
    let up: Vec<i32> = was.iter().map(|p| p + 1).collect();
    assert_eq!(e.pitches(0), up);
    assert!(e.h.undo_name().is_some() && e.h.unsaved());
    e.run("undo");
    assert_eq!((e.pitches(0), e.heads()), (was.clone(), 64));
    e.run("redo");
    assert_eq!(e.pitches(0), up);
    e.run("undo");

    // the layout's own undo (mirrored on the master track)
    let kept = || e.h.project_get("ScoreEditor", "bar_numbers");
    e.act("bar_numbers", json!({ "mode": "system" }));
    assert_eq!(kept().as_deref(), Some("system"));
    e.run("undo");
    assert_eq!(kept(), None);
    e.run("redo");
    assert_eq!(kept().as_deref(), Some("system"));

    // a bar put in after the edit cursor's: what's later a bar on, the instruments' items parted
    let places = || -> Vec<f64> {
        let clips = e.h.track_clips(e.h.track_at(0).unwrap()).into_iter();
        clips.flat_map(|c| e.h.notes(c).into_iter().map(move |n| (e.h.clip_qn(c, n.start).unwrap() * 960.0).round() / 960.0)).collect()
    };
    let before = places();
    e.key(2, 4 | 8);
    let later: Vec<f64> = before.iter().map(|q| if *q < 4.0 { *q } else { q + 4.0 }).collect();
    assert_eq!((places(), e.heads()), (later, 64));
    e.run("undo");
    assert_eq!((places(), e.heads()), (before, 64));
    e.run("redo");

    // played, and stopped
    e.h.set_clock(Some(100.0));
    e.run("play");
    assert!(e.h.pull(0.1).iter().any(|m| m.msg[0] == 0x90));
    e.run("play");
    assert_eq!(e.h.play_state(), Some(0));

    // saved, and opened again as it was
    e.h.save().unwrap();
    let (state, heads) = (e.h.state(), e.heads());
    e.ask(json!({ "op": "close" }));
    let (h, said) = FileHost::open(&path).unwrap();
    assert_eq!((said, h.state() == state), (None, true));
    let e = Editor::open(h);
    assert_eq!(e.heads(), heads);
    assert_eq!(window(|w| w.console.clone()), "");
    let _ = std::fs::remove_dir_all(&dir);
}

/// a bar put in in the middle, where it parts the instruments' items: their markings and spellings stay
#[test]
fn a_bar_put_in_in_the_middle() {
    let _one = alone();
    let (h, _) = {
        let p = std::env::temp_dir().join(format!("ravel-bar-{}.mid", std::process::id()));
        std::fs::write(&p, file(4)).unwrap();
        let r = FileHost::open(&p).unwrap();
        std::fs::remove_file(&p).unwrap();
        r
    };
    let e = Editor::open(h);
    let qn = e.h.qn_time(8.0).unwrap();
    let dur = qn - e.h.qn_time(4.0).unwrap();
    e.h.undo_begin();
    assert!(e.h.insert_time(qn, dur));
    e.h.undo_end("insert", -1);
    e.ask(json!({ "op": "frame" }));
    e.frames(3);
    assert_eq!((e.heads(), e.h.track_clips(e.h.track_at(0).unwrap()).len()), (32, 2));
    e.key(ALL, 4);
    e.key(UP, 8);
    assert_eq!(e.pitches(0)[..4], [73, 75, 77, 78]);
    assert_eq!(e.pitches(0).len(), 16, "both items' notes, once each");
    e.run("undo");
    assert_eq!((e.pitches(0)[0], e.heads()), (72, 32));
}
