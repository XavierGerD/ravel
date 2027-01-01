//! What the editor's tests share: a project made from a list of tracks (`Project`), the editor open on it with no
//! DAW (`Session`: its frames, the mouse, the keys, its dialogs and menus answered), what its window is sent, read
//! back as the drawing it is (`ops`), and where the score's things are in the window.
//!
//! The host is the process's, and so is the core's score: one test at a time (`alone`), one session in front (another
//! one asked something is put in front first, its score read again).
// anti-slop: allow(module-wide-suppression) -- each test file is a crate of its own and uses only some of these
#![allow(dead_code)]

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::rc::Rc;

#[allow(unused_imports)]
pub use daw::{fx, Daw, Fx};
pub use file_host::FileHost;
use score_ffi::app::ScoreCore_App;
#[allow(unused_imports)]
pub use score_host::{Clip, Host, ItemId, Track};
pub use serde_json::{json, Value};

pub mod daw;
pub mod draw;
pub mod edit;
pub mod place;

static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
/// one test at a time; the editor's own profiles: the tests' Sample alone (tests/profiles)
pub fn alone() -> std::sync::MutexGuard<'static, ()> {
    let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    std::env::set_var("RAVEL_OWN_PROFILES", concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/profiles"));
    one
}

// ---- the keys, as the window has them ----

pub const ESC: i64 = 27;
pub const ENTER: i64 = 13;
pub const DELETE: i64 = 6_579_564;
pub const UP: i64 = 30064;
pub const DOWN: i64 = 1_685_026_670;
pub const LEFT: i64 = 1_818_584_692;
pub const RIGHT: i64 = 1_919_379_572;
/// the modifiers and buttons held (gfx.mouse_cap's bits)
pub const LMB: i64 = 1;
pub const RMB: i64 = 2;
pub const CTRL: i64 = 4;
pub const SHIFT: i64 = 8;
pub const ALT: i64 = 16;
/// ticks a quarter note
pub const Q: i64 = 960;

// ---- the core's answers: a Lua chunk ("return {...}"), as a JSON value ----

/// a table with keys 1 to n is a list; an empty one is an empty list; another's integer keys are strings
pub fn lua(text: &str) -> Value {
    let mut p = Lua(text.strip_prefix("return").unwrap_or(text).trim().as_bytes(), 0);
    p.value()
}
struct Lua<'a>(&'a [u8], usize);
impl Lua<'_> {
    fn space(&mut self) { while self.0.get(self.1).is_some_and(|c| c.is_ascii_whitespace()) { self.1 += 1 } }
    fn eat(&mut self, w: &str) -> bool {
        self.space();
        let is = self.0[self.1..].starts_with(w.as_bytes());
        if is { self.1 += w.len() }
        is
    }
    fn word(&mut self) -> String {
        let from = self.1;
        while self.0.get(self.1).is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'-' | b'+')) { self.1 += 1 }
        String::from_utf8_lossy(&self.0[from..self.1]).into_owned()
    }
    fn string(&mut self) -> String {
        let (mut out, quote) = (Vec::new(), self.0[self.1]);
        self.1 += 1;
        while self.0[self.1] != quote {
            let c = self.0[self.1];
            self.1 += 1;
            if c != b'\\' { out.push(c); continue }
            let e = self.0[self.1];
            self.1 += 1;
            match e {
                b'n' => out.push(b'\n'), b'r' => out.push(b'\r'), b't' => out.push(b'\t'), b'a' => out.push(7),
                b'x' => { out.push(u8::from_str_radix(std::str::from_utf8(&self.0[self.1..self.1 + 2]).unwrap(), 16).unwrap()); self.1 += 2 }
                b'0'..=b'9' => {
                    let mut n = (e - b'0') as u32;
                    for _ in 0..2 { if let Some(d @ b'0'..=b'9') = self.0.get(self.1) { n = n * 10 + (d - b'0') as u32; self.1 += 1 } }
                    out.push(n as u8);
                }
                other => out.push(other),
            }
        }
        self.1 += 1;
        String::from_utf8(out).unwrap_or_else(|e| e.into_bytes().iter().map(|&b| b as char).collect())
    }
    fn value(&mut self) -> Value {
        self.space();
        match self.0.get(self.1) {
            None => Value::Null,
            Some(b'"') => Value::String(self.string()),
            Some(b'(') => { while self.0[self.1] != b')' { self.1 += 1 } self.1 += 1; Value::Null }
            Some(b'{') => {
                self.1 += 1;
                let (mut list, mut map) = (Vec::new(), serde_json::Map::new());
                while !self.eat("}") {
                    let from = self.1;
                    let key = if self.eat("[") {
                        self.space();
                        let k = if self.0[self.1] == b'"' { self.string() } else { self.word() };
                        assert!(self.eat("]"), "a Lua key");
                        Some(k)
                    } else if self.0[self.1].is_ascii_alphabetic() || self.0[self.1] == b'_' { Some(self.word()) } else { None };
                    match key {
                        Some(k) if self.eat("=") => { let v = self.value(); if !v.is_null() { map.insert(k, v); } }
                        _ => { self.1 = from; list.push(self.value()) }
                    }
                    let _ = self.eat(",") || self.eat(";");
                }
                if map.is_empty() { return Value::Array(list) }
                for (i, v) in list.into_iter().enumerate() { map.insert((i + 1).to_string(), v); }
                if (1..=map.len()).all(|i| map.contains_key(&i.to_string())) {
                    return Value::Array((1..=map.len()).map(|i| map[&i.to_string()].clone()).collect())
                }
                Value::Object(map)
            }
            _ => match self.word().as_str() {
                "nil" => Value::Null, "true" => json!(true), "false" => json!(false),
                "math.huge" => json!(1e300), "-math.huge" => json!(-1e300),
                n => n.parse::<i64>().map(|i| json!(i)).or_else(|_| n.parse::<f64>().map(|f| json!(f))).unwrap_or_else(|_| panic!("not a Lua value: {n:?} in {}", String::from_utf8_lossy(&self.0[self.1.saturating_sub(60)..(self.1 + 20).min(self.0.len())]))),
            },
        }
    }
}

pub fn c(s: &str) -> CString { CString::new(s).unwrap() }
pub unsafe fn text(p: *const c_char) -> String { CStr::from_ptr(p).to_string_lossy().into_owned() }
/// a call of the core's that answers a Lua chunk
pub fn ask(p: *const c_char, what: &str) -> Value {
    assert!(!p.is_null(), "{what}: {}", unsafe { text(score_ffi::ScoreCore_Error()) });
    lua(&unsafe { text(p) })
}
/// `call!(ScoreCore_FindNotes, &json)`: a call given a text
#[macro_export]
macro_rules! call {
    ($f:ident, $a:expr) => {{ let a = std::ffi::CString::new($a.to_string()).unwrap(); $crate::common::ask(unsafe { score_ffi::$f(a.as_ptr()) }, stringify!($f)) }};
    ($f:ident) => { $crate::common::ask(score_ffi::$f(), stringify!($f)) };
}
pub use call;

// ---- a project ----

/// a note: start, end (ticks of its item), pitch
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct N { pub s: i64, pub e: i64, pub p: i32, pub sel: bool, pub chan: i32, pub vel: i32 }
pub fn n(s: i64, e: i64, p: i32) -> N { N { s, e, p, sel: false, chan: 0, vel: 96 } }
impl N {
    pub fn chan(self, chan: i32) -> N { N { chan, ..self } }
    pub fn vel(self, vel: i32) -> N { N { vel, ..self } }
    pub fn sel(self) -> N { N { sel: true, ..self } }
}
/// quarters one after another from tick `at`
pub fn quarters(at: i64, pitches: &[i32]) -> Vec<N> { (0i64..).zip(pitches).map(|(i, &p)| n(at + i * Q, at + (i + 1) * Q, p)).collect() }
/// a controller event: tick, controller, value, shape (0 steps, 1 linear), channel
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct C { pub t: i64, pub cc: i32, pub v: i32, pub shape: i32, pub chan: i32 }
pub fn cc(t: i64, cc: i32, v: i32) -> C { C { t, cc, v, shape: 0, chan: 0 } }

#[derive(Clone, Default)]
pub struct Item { pub pos: f64, pub len: f64, pub offs: f64, pub mute: bool, pub loop_src: f64, pub notes: Vec<N>, pub ccs: Vec<C>, pub store: Vec<(String, String)> }
/// an item at a time, so long (seconds; at 120 a quarter is half of one)
pub fn item(pos: f64, len: f64, notes: &[N]) -> Item { Item { pos, len, notes: notes.to_vec(), ..Item::default() } }
impl Item {
    pub fn ccs(mut self, ccs: &[C]) -> Item { self.ccs = ccs.to_vec(); self }
    pub fn data(mut self, k: &str, v: &str) -> Item { self.store.push((k.into(), v.into())); self }
    fn midi(&self, end: i64) -> String {
        let mut evs: Vec<(i64, u8, u8, [u8; 3])> = vec![];
        for n in &self.notes {
            let (f, p, ch) = (n.sel as u8, n.p as u8, n.chan as u8);
            evs.push((n.s, 1, f, [0x90 | ch, p, n.vel as u8]));
            evs.push((n.e, 0, f, [0x80 | ch, p, 0]));
        }
        for c in &self.ccs { evs.push((c.t, 1, (c.shape as u8) << 4, [0xB0 | c.chan as u8, c.cc as u8, c.v as u8])) }
        evs.sort_by_key(|e| (e.0, e.1));
        evs.push((end.max(evs.last().map_or(0, |e| e.0)), 3, 0, [0xB0, 123, 0]));
        let (mut out, mut last) = (vec![], 0);
        for (t, _, flag, msg) in evs {
            out.extend(((t - last) as i32).to_le_bytes());
            out.push(flag);
            out.extend(3u32.to_le_bytes());
            out.extend(msg);
            last = t;
        }
        out.iter().map(|b| format!("{b:02x}")).collect()
    }
}
#[derive(Clone, Default)]
pub struct Tr { pub name: String, pub parent: Option<usize>, pub items: Vec<Item>, pub store: Vec<(String, String)>, pub values: Vec<(String, f64)>, pub fx: Vec<Fx>, pub instrument: Option<i32> }
pub fn track(name: &str, items: Vec<Item>) -> Tr { Tr { name: name.into(), items, ..Tr::default() } }
impl Tr {
    /// in the folder of an earlier track (its place, from 0)
    pub fn within(mut self, parent: usize) -> Tr { self.parent = Some(parent); self }
    /// what the editor keeps with it (`clef`: ScoreEditor.clef)
    pub fn data(mut self, k: &str, v: &str) -> Tr { self.store.push((k.into(), v.into())); self }
    pub fn value(mut self, k: &str, v: f64) -> Tr { self.values.push((k.into(), v)); self }
    /// its effects in REAPER (on a FileHost: `Daw`'s), the instrument among them
    pub fn fx(mut self, fx: &[Fx]) -> Tr { self.fx = fx.to_vec(); self }
    pub fn instrument(mut self, i: i32) -> Tr { self.instrument = Some(i); self }
}
/// a tempo or time signature marker: seconds, quarters a minute, the signature (0, 0: none), gradual to the next
#[derive(Clone, Copy, Debug)]
pub struct Mk { pub t: f64, pub bpm: f64, pub num: i32, pub den: i32, pub lin: bool }
pub fn mk(t: f64, bpm: f64, num: i32, den: i32) -> Mk { Mk { t, bpm, num, den, lin: false } }

#[derive(Clone, Default)]
pub struct Project { pub tracks: Vec<Tr>, pub markers: Vec<Mk>, pub data: Vec<(String, String)>, pub settings: Vec<(String, String)>, pub size: Option<(f64, f64)>, pub scale: Option<f64> }
pub fn project(tracks: Vec<Tr>) -> Project { Project { tracks, ..Project::default() } }
/// a project of one instrument, a Flute, with an item
pub fn flute(len: f64, notes: &[N]) -> Project { project(vec![track("Flute", vec![item(0.0, len, notes)])]) }
impl Project {
    pub fn markers(mut self, m: &[Mk]) -> Project { self.markers = m.to_vec(); self }
    /// what the project keeps of the editor's (ProjExtState ScoreEditor/k)
    pub fn data(mut self, k: &str, v: &str) -> Project { self.data.push((k.into(), v.into())); self }
    /// a setting of the user's (ExtState ScoreEditor/k)
    pub fn setting(mut self, k: &str, v: &str) -> Project { self.settings.push((k.into(), v.into())); self }
    pub fn size(mut self, w: f64, h: f64) -> Project { self.size = Some((w, h)); self }

    pub fn host(&self) -> FileHost {
        let empty = json!({ "guid": "", "name": "", "values": {}, "store": {}, "items": [] });
        let tempo: Vec<Value> = self.markers.iter().map(|m| json!([m.t, m.bpm, m.num, m.den, m.lin, null])).collect();
        // (the tempo map asked of a host: where an item ends in ticks)
        let state = |tracks: Vec<Value>| json!({ "ravel": 1, "midi": "", "project": {}, "extra": [], "tempo": tempo, "master": empty, "tracks": tracks }).to_string();
        let map = FileHost::from_state(&state(vec![])).unwrap();
        let store = |s: &[(String, String)]| Value::Object(s.iter().map(|(k, v)| (format!("{EXT}{k}"), json!(v))).collect());
        let parents = |mut i: usize| { let mut d = 0; while let Some(p) = self.tracks[i].parent { (i, d) = (p, d + 1) } d };
        let tracks: Vec<Value> = self.tracks.iter().enumerate().map(|(i, t)| {
            let next = if i + 1 < self.tracks.len() { parents(i + 1) } else { 0 };
            let mut values: serde_json::Map<String, Value> = t.values.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
            values.insert("I_FOLDERDEPTH".into(), json!((next - parents(i)) as f64));
            let items: Vec<Value> = t.items.iter().map(|it| {
                let q = |t: f64| map.time_qn(t).unwrap();
                let end = ((q(it.pos + it.len) - q(it.pos) + it.offs) * Q as f64).round() as i64;
                json!({ "guid": "", "pos": it.pos, "len": it.len, "offs": it.offs, "mute": it.mute, "loop": it.loop_src, "store": store(&it.store), "midi": it.midi(end), "tension": [] })
            }).collect();
            json!({ "guid": format!("{{guid-{i}}}"), "name": t.name, "values": values, "store": store(&t.store), "items": items })
        }).collect();
        let h = FileHost::from_state(&state(tracks)).unwrap();
        for (k, v) in &self.data { h.project_set_bytes("ScoreEditor", k, v.as_bytes()); }
        for (k, v) in &self.settings { h.setting_set("ScoreEditor", k, v); }
        h
    }
}
/// where the core keeps what it stores with a track or a clip
pub const EXT: &str = "ScoreEditor.";

// ---- the window's side ----

#[derive(Clone, Debug)]
pub enum Pick { None, At(usize), Named(String) }
impl From<&str> for Pick { fn from(s: &str) -> Pick { Pick::Named(s.into()) } }
impl From<usize> for Pick { fn from(n: usize) -> Pick { if n == 0 { Pick::None } else { Pick::At(n) } } }

/// the editor's window and its view, as the test has them and as the editor sent them
pub struct Window {
    pub w: f64, pub h: f64, pub scale: f64,
    pub mx: f64, pub my: f64, pub cap: i64, pub wheel: f64, pub hwheel: f64, pub focus: bool,
    pub chars: std::collections::VecDeque<i64>,
    pub open: bool, pub dock: i64, pub frames: usize,
    /// a menu's answer: these in turn, then `menu`
    pub menus: std::collections::VecDeque<Pick>, pub menu: Pick,
    pub last_menu: String, pub menu_log: Vec<(String, i32, i32)>,
    /// a dialog's: its fields' values, parted by "|" (none: Cancel); left open for the test when `by_hand`
    pub input: Option<String>, pub by_hand: bool, pub last_input: Option<Asked>,
    pub clipboard: String, pub commands: Vec<i32>, pub console: String, pub boxes: Vec<String>,
    // the view
    pub attached: bool, pub can_attach: bool, pub can_open: bool, pub rect: [i32; 4], pub view: [f64; 3], pub moved: bool, pub panning: bool, pan: Option<[f64; 4]>,
    pub scene: String, pub overlay: String, pub lines: HashMap<i32, String>, pub sent: Vec<i32>, pub calls: HashMap<&'static str, usize>,
    pub host: Option<&'static FileHost>,
    /// seconds since the start, a frame's more each frame (`still`: not)
    pub now: f64, pub still: bool,
    /// frames that drew something
    pub draws: usize,
    /// the window as it was asked for: { dock, x, y, w, h }
    pub opened: Value,
    /// REAPER's resource folder; a trackpad's pinch since the last frame (none: no extension for it) and how often it was
    /// read; its toolbar's button put in or taken out (the same); the pages handed over to export (the same)
    pub resources: String, pub pinch: Option<f64>, pub pinches: usize, pub toolbar: Option<String>, pub exports: Option<Vec<Export>>,
    /// what the extension's export answers: the pages it made (none set: one)
    pub pages_made: Option<i32>,
    /// the videos started (the extension's encoder: none, unless this is set), and what its progress says next, in
    /// turn (none left: done, the file written; Cancel: cancelled)
    pub videos: Option<Vec<Video>>, pub video_steps: std::collections::VecDeque<f64>, pub video_cancelled: bool,
    /// the native view locked or not, as last told (none: never)
    pub locked: Option<bool>,
    pub shortcut_for: Option<i32>,
    /// what the frames read, when it's counted (`count_reads`)
    pub reads: Option<Vec<String>>,
}
/// pages handed over for a PDF or PNG: the drawing list, where to, its format
#[derive(Clone, Debug)]
pub struct Export { pub list: String, pub out: String, pub fmt: String, pub dpi: f64 }
/// a video started: its drawing list's text and its film's, its sound's file, where it goes
#[derive(Clone, Debug, PartialEq)]
pub struct Video { pub list: String, pub film: String, pub wav: String, pub out: String }
/// a dialog as it was asked
#[derive(Clone, Debug, Default)]
pub struct Asked { pub title: String, pub captions: Vec<String>, pub defaults: Vec<String> }
impl Window {
    fn new() -> Window {
        Window { w: 1100.0, h: 560.0, scale: 1.0, mx: 0.0, my: 0.0, cap: 0, wheel: 0.0, hwheel: 0.0, focus: true, chars: Default::default(), open: false, dock: 0,
                 frames: 0, menus: Default::default(), menu: Pick::None, last_menu: String::new(), menu_log: vec![], input: None, by_hand: false, last_input: None,
                 clipboard: String::new(), commands: vec![], console: String::new(), boxes: vec![], attached: false, can_attach: true, can_open: true, rect: [0; 4],
                 view: [0.0, 0.0, 8.0], moved: false, panning: false, pan: None, scene: String::new(), overlay: String::new(), lines: HashMap::new(), sent: vec![],
                 calls: HashMap::new(), host: None,
                 now: 0.0, still: false, draws: 0, opened: Value::Null, resources: String::new(), pinch: None, pinches: 0, toolbar: None, exports: None, pages_made: None, videos: None, video_steps: Default::default(), video_cancelled: false, locked: None, shortcut_for: None, reads: None }
    }
    fn count(&mut self, what: &'static str) { *self.calls.entry(what).or_default() += 1 }
    pub fn called(&self, what: &str) -> usize { self.calls.get(what).copied().unwrap_or(0) }
}
thread_local! {
    static WINDOW: RefCell<Rc<RefCell<Window>>> = RefCell::new(Rc::new(RefCell::new(Window::new())));
    static ANSWER: RefCell<CString> = RefCell::default();
    static FRONT: Cell<i64> = const { Cell::new(0) };
}
fn window<T>(f: impl FnOnce(&mut Window) -> T) -> T { let w = WINDOW.with(|w| w.borrow().clone()); let r = f(&mut w.borrow_mut()); r }
fn give(s: String) -> *const c_char { ANSWER.with(|a| { *a.borrow_mut() = c(&s); a.borrow().as_ptr() }) }

/// a menu's item by its label ("Staccato": the first so named) or its path ("Articulation>Staccato"): its number,
/// submenus' headers and separators not counted
/// (neither one there: an item whose label or path starts so, "Export" for "Export (PDF, PNG)...")
pub fn menu_index(menu: &str, want: &str) -> Option<usize> {
    let items = menu_items(menu);
    let leaf = |path: &str| if want.contains('>') { path.to_string() } else { path.rsplit('>').next().unwrap().to_string() };
    items.iter().position(|(path, _)| path == want || leaf(path) == want).or_else(|| items.iter().position(|(path, _)| leaf(path).starts_with(want))).map(|i| i + 1)
}
/// a menu's items: each one's path, and its flags (# greyed, ! ticked)
pub fn menu_items(menu: &str) -> Vec<(String, String)> {
    let (mut within, mut out): (Vec<&str>, Vec<_>) = (vec![], vec![]);
    for part in menu.split('|') {
        if let Some(head) = part.strip_prefix('>') { within.push(head); continue }
        if part.is_empty() { continue }
        let name = part.trim_start_matches(['#', '!', '<']);
        let flags = &part[..part.len() - name.len()];
        let leaf = name.split('\t').next().unwrap();
        out.push((within.iter().copied().chain([leaf]).collect::<Vec<_>>().join(">"), flags.replace('<', "")));
        if flags.contains('<') { within.pop(); }
    }
    out
}

unsafe extern "C" fn win(op: *const c_char) -> *const c_char {
    let op: Value = serde_json::from_str(&text(op)).unwrap();
    give(window(|w| {
        w.count("Window");
        let what = op["op"].as_str().unwrap();
        match what {
            "open" => { w.open = w.can_open; w.dock = op["dock"].as_i64().unwrap_or(0); w.opened = op.clone() }
            "close" => w.open = false,
            "dock" => w.dock ^= 1,
            _ => w.frames += 1,
        }
        if !w.open { return json!({ "open": false }).to_string() }
        let key = if what == "frame" { w.chars.pop_front().unwrap_or(0) } else { 0 };
        let (wheel, hwheel) = if what == "frame" { (std::mem::take(&mut w.wheel), std::mem::take(&mut w.hwheel)) } else { (0.0, 0.0) };
        json!({ "open": true, "w": w.w, "h": w.h, "scale": w.scale, "dock": w.dock, "x": w.opened["x"], "y": w.opened["y"], "fw": w.opened["w"], "fh": w.opened["h"], "mx": w.mx, "my": w.my,
                "cap": w.cap, "wheel": wheel, "hwheel": hwheel, "focus": w.focus, "key": key }).to_string()
    }))
}
extern "C" fn attach() -> bool { window(|w| { w.count("Attach"); w.attached = w.can_attach; w.attached }) }
extern "C" fn detach() { window(|w| { w.count("Detach"); w.attached = false }) }
extern "C" fn set_rect(x: c_int, y: c_int, a: c_int, b: c_int) { window(|w| { w.count("SetRect"); w.rect = [x, y, a, b] }) }
extern "C" fn set_view(x: f64, y: f64, sp: f64) { window(|w| { w.count("SetView"); w.view = [x, y, sp]; w.moved = false }) }
/// (a middle or Alt + left drag pressed over the view pans it, as the real view does between the editor's frames)
unsafe extern "C" fn get_view(x: *mut f64, y: *mut f64, sp: *mut f64, moved: *mut c_int) {
    window(|w| {
        let r = w.rect.map(f64::from);
        if !(w.cap & 64 == 64 || w.cap & 17 == 17) {
            if w.pan.take().is_some() { w.panning = false }
        } else if let Some([px, py, sx, sy]) = w.pan {
            let to = [sx - (w.mx - px), sy - (w.my - py), w.view[2]];
            if to != w.view { (w.view, w.moved) = (to, true) }
        } else if w.attached && w.mx >= r[0] && w.mx < r[0] + r[2] && w.my >= r[1] && w.my < r[1] + r[3] {
            (w.pan, w.panning) = (Some([w.mx, w.my, w.view[0], w.view[1]]), true);
        }
        (*x, *y, *sp, *moved) = (w.view[0], w.view[1], w.view[2], std::mem::take(&mut w.moved) as c_int);
    })
}
extern "C" fn panning() -> bool { window(|w| w.panning) }
extern "C" fn set_locked(on: bool) { window(|w| w.locked = Some(on)) }
unsafe extern "C" fn set_scene(t: *const c_char) { let t = text(t); window(|w| { w.count("SetScene"); w.scene = t }) }
unsafe extern "C" fn set_overlay(t: *const c_char) { let t = text(t); window(|w| { w.count("SetOverlay"); w.overlay = t }) }
unsafe extern "C" fn set_line(id: c_int, t: *const c_char) { let t = text(t); window(|w| { w.count("SetLine"); w.lines.insert(id, t); w.sent.push(id) }) }
extern "C" fn has_line(id: c_int) -> bool { window(|w| w.lines.contains_key(&id)) }
unsafe extern "C" fn show_menu(x: c_int, y: c_int, t: *const c_char) -> c_int {
    let t = text(t);
    let pick = window(|w| {
        w.count("ShowMenu");
        w.last_menu = t.clone();
        w.menu_log.push((t.clone(), x, y));
        w.menus.pop_front().unwrap_or_else(|| w.menu.clone())
    });
    match pick {
        Pick::None => 0,
        Pick::At(n) => n as c_int,
        // (said, not a panic: this is called from the core, whose functions C calls)
        Pick::Named(want) => menu_index(&t, &want).unwrap_or_else(|| { window(|w| w.boxes.push(format!("no menu item {want:?} in {t}"))); 0 }) as c_int,
    }
}
unsafe extern "C" fn set_clipboard(t: *const c_char) -> bool { let t = text(t); window(|w| w.clipboard = t); true }
extern "C" fn get_clipboard() -> *const c_char { give(window(|w| w.clipboard.clone())) }
unsafe extern "C" fn console(t: *const c_char) { let t = text(t); window(|w| w.console += &t) }
unsafe extern "C" fn message(t: *const c_char, _: *const c_char, _: c_int) -> c_int { let t = text(t); window(|w| w.boxes.push(t)); 1 }
extern "C" fn command(cmd: c_int, _: c_int) {
    let h = window(|w| { w.commands.push(cmd); w.host }).unwrap();
    match cmd { 40029 => { h.undo(); } 40030 => { h.redo(); } 40044 => if h.play_state() == Some(1) { h.stop() } else { h.play() }, _ => {} }
}
extern "C" fn resource_path() -> *const c_char { give(window(|w| w.resources.clone())) }
extern "C" fn pinch() -> f64 { window(|w| { w.pinches += 1; w.pinch.replace(1.0).unwrap_or(1.0) }) }
extern "C" fn toolbar_button(cmd: c_int, add: bool) -> c_int { window(|w| if let Some(t) = &mut w.toolbar { *t += &format!("{cmd}{} ", if add { '+' } else { '-' }) }); add as c_int }
unsafe extern "C" fn export(list: *const c_char, out: *const c_char, fmt: *const c_char, dpi: f64) -> c_int {
    let e = Export { list: std::fs::read_to_string(text(list)).unwrap_or_default(), out: text(out), fmt: text(fmt), dpi };
    window(|w| { if let Some(l) = &mut w.exports { l.push(e) } w.pages_made.unwrap_or(1) })
}
unsafe extern "C" fn video_start(list: *const c_char, film: *const c_char, wav: *const c_char, out: *const c_char) -> c_int {
    let read = |p| std::fs::read_to_string(text(p)).unwrap_or_default();
    let v = Video { list: read(list), film: read(film), wav: text(wav), out: text(out) };
    window(|w| { w.video_cancelled = false; w.videos.as_mut().unwrap().push(v) });
    1
}
extern "C" fn video_progress() -> f64 {
    window(|w| {
        if w.video_cancelled { return -2.0 }
        let p = w.video_steps.pop_front().unwrap_or(2.0);
        if p == 2.0 { std::fs::write(&w.videos.as_ref().unwrap().last().unwrap().out, b"mp4").unwrap() }
        p
    })
}
extern "C" fn video_cancel() { window(|w| w.video_cancelled = true) }
extern "C" fn video_error() -> *const c_char { give("the disk is full".into()) }
/// REAPER's own dialog (export's): the next one's fields typed, as the editor's dialogs have them; nothing typed: cancelled
unsafe extern "C" fn user_inputs(title: *const c_char, _: c_int, captions: *const c_char, out: *mut c_char, n: c_int) -> bool {
    let asked = Asked { title: text(title), captions: text(captions).split(',').map(String::from).collect(), defaults: vec![text(out)] };
    let Some(typed) = window(|w| { w.last_input = Some(asked); w.input.clone() }) else { return false };
    assert!(typed.len() < n as usize);
    std::ptr::copy_nonoverlapping(typed.as_ptr(), out as *mut u8, typed.len());
    *out.add(typed.len()) = 0;
    true
}
extern "C" fn main_window() -> *mut c_void { 1 as *mut c_void }
extern "C" fn section_of(_: c_int) -> *mut c_void { 1 as *mut c_void }
extern "C" fn shortcuts(_: *mut c_void, _: c_int) -> c_int { 0 }
extern "C" fn shortcut_dialog(_: *mut c_void, _: *mut c_void, cmd: c_int, _: c_int) -> bool { window(|w| w.shortcut_for = Some(cmd)); true }
unsafe extern "C" fn screen(r: *mut c_int, _: *const c_int, _: bool) { for (i, v) in [0, 0, 1920, 1040].into_iter().enumerate() { *r.add(i) = v } }
unsafe extern "C" fn get(name: *const c_char) -> *mut c_void {
    match CStr::from_ptr(name).to_bytes() {
        b"ScoreView_Window" => win as *mut c_void,
        b"ScoreView_Attach" => attach as *mut c_void,
        b"ScoreView_Detach" => detach as *mut c_void,
        b"ScoreView_SetRect" => set_rect as *mut c_void,
        b"ScoreView_SetView" => set_view as *mut c_void,
        b"ScoreView_GetView" => get_view as *mut c_void,
        b"ScoreView_Panning" => panning as *mut c_void,
        b"ScoreView_SetLocked" => set_locked as *mut c_void,
        b"ScoreView_SetScene" => set_scene as *mut c_void,
        b"ScoreView_SetOverlay" => set_overlay as *mut c_void,
        b"ScoreView_SetLine" => set_line as *mut c_void,
        b"ScoreView_HasLine" => has_line as *mut c_void,
        b"ScoreView_ShowMenu" => show_menu as *mut c_void,
        b"ScoreView_SetClipboard" => set_clipboard as *mut c_void,
        b"ScoreView_GetClipboard" => get_clipboard as *mut c_void,
        b"ShowConsoleMsg" => console as *mut c_void,
        b"ShowMessageBox" => message as *mut c_void,
        b"Main_OnCommand" => command as *mut c_void,
        b"GetResourcePath" => resource_path as *mut c_void,
        b"ScoreEditor_Pinch" if window(|w| w.pinch.is_some()) => pinch as *mut c_void,
        b"ScoreEditor_ToolbarButton" if window(|w| w.toolbar.is_some()) => toolbar_button as *mut c_void,
        b"ScoreEditor_Export" if window(|w| w.exports.is_some()) => export as *mut c_void,
        b"ScoreEditor_VideoStart" if window(|w| w.videos.is_some()) => video_start as *mut c_void,
        b"ScoreEditor_VideoProgress" if window(|w| w.videos.is_some()) => video_progress as *mut c_void,
        b"ScoreEditor_VideoCancel" if window(|w| w.videos.is_some()) => video_cancel as *mut c_void,
        b"ScoreEditor_VideoError" if window(|w| w.videos.is_some()) => video_error as *mut c_void,
        b"GetUserInputs" => user_inputs as *mut c_void,
        b"GetMainHwnd" => main_window as *mut c_void,
        b"SectionFromUniqueID" => section_of as *mut c_void,
        b"CountActionShortcuts" => shortcuts as *mut c_void,
        b"DoActionShortcutDialog" => shortcut_dialog as *mut c_void,
        b"my_getViewport" => screen as *mut c_void,
        _ => std::ptr::null_mut(),
    }
}

// ---- the editor on a project ----

/// the editor's action in REAPER
pub const CMD: i32 = 55555;
pub struct Session { pub id: i64, pub h: &'static FileHost, pub daw: &'static Daw, pub w: Rc<RefCell<Window>> }
impl Session {
    pub fn new(p: Project) -> Session { Session::with(p, |_, _| ()) }
    /// ...its window and its host changed before it opens
    pub fn with(p: Project, before: impl FnOnce(&mut Window, &FileHost)) -> Session {
        let h: &'static FileHost = Box::leak(Box::new(p.host()));
        // (the note menu, not the radial one, unless it's asked for; no movement on its way)
        for (k, v) in [("radial_menu", "0"), ("no_smooth", "1")] { if !p.settings.iter().any(|s| s.0 == k) { h.setting_set("ScoreEditor", k, v); } }
        let mut w = Window::new();
        w.host = Some(h);
        if let Some(s) = p.size { (w.w, w.h) = s }
        if let Some(s) = p.scale { w.scale = s }
        before(&mut w, h);
        let daw: &'static Daw = Box::leak(Box::new(Daw::new(h)));
        for (i, t) in p.tracks.iter().enumerate() {
            if !t.fx.is_empty() { daw.fx.borrow_mut().insert(guid(i), t.fx.clone()); }
            if let Some(k) = t.instrument { daw.instrument.borrow_mut().insert(guid(i), k); }
        }
        let mut s = Session { id: 0, h, daw, w: Rc::new(RefCell::new(w)) };
        score_ffi::ScoreCore_Reset();
        score_ffi::ScoreCore_SetFonts(1);
        h.set_clock(Some(0.0));
        s.install();
        s.id = s.app(json!({ "op": "open", "cmd": CMD, "section": 0 }))["id"].as_i64().unwrap();
        FRONT.set(s.id);
        s.frame();
        s
    }
    fn install(&self) {
        score_ffi::app::shell(Some(get));
        score_ffi::install_any(Some(self.daw));
        WINDOW.with(|w| *w.borrow_mut() = self.w.clone());
    }
    /// in front of the other sessions: its score read and laid out again if another's was since
    pub fn front(&self) {
        if self.id == 0 || FRONT.get() == self.id { return }
        FRONT.set(self.id);
        self.install();
        call!(ScoreCore_EditorFrame, json!({ "id": self.id, "op": "edited" }));
        self.idle(2);
    }
    /// the window, to look at or change
    pub fn win<T>(&self, f: impl FnOnce(&mut Window) -> T) -> T { f(&mut self.w.borrow_mut()) }

    fn app(&self, op: Value) -> Value {
        let op = c(&op.to_string());
        ask(unsafe { ScoreCore_App(op.as_ptr()) }, "ScoreCore_App")
    }
    /// something asked of the editor between two frames, the window as it is now: its answer. A dialog it opens is answered
    pub fn ask(&self, mut op: Value, seen: bool) -> Value {
        self.front();
        op["id"] = json!(self.id);
        if seen { op["win"] = self.win(|w| json!({ "mx": w.mx, "my": w.my, "cap": w.cap, "wheel": std::mem::take(&mut w.wheel), "hwheel": std::mem::take(&mut w.hwheel) })) }
        let open = self.st()["dialog"].is_object();
        let r = self.app(op);
        if !open { self.answer_dialog() }
        if let Some(b) = self.win(|w| w.boxes.iter().position(|b| b.starts_with("no menu item")).map(|i| w.boxes.remove(i))) { panic!("{b}") }
        r
    }
    fn answer_dialog(&self) {
        if self.win(|w| w.by_hand) { return }
        let d = self.st()["dialog"].clone();
        if !d.is_object() { return }
        let of = |k: &str| d["fields"].as_array().unwrap().iter().map(|f| f[k].as_str().unwrap_or("").to_string()).collect::<Vec<_>>();
        let asked = Asked { title: str_of(&d["title"]), captions: of("label"), defaults: of("text") };
        let n = asked.captions.len();
        let Some(typed) = self.win(|w| { w.last_input = Some(asked); w.input.clone() }) else { self.dialog(json!({ "op": "close" })); return };
        let mut values: Vec<String> = typed.splitn(n, '|').map(hex).collect();
        values.resize(n, String::new());
        self.dialog(json!({ "op": "fill", "values": values }));
        self.key(ENTER);
    }
    /// the dialog open (view_dialog.rs's ops)
    pub fn dialog(&self, mut op: Value) -> Value { op["id"] = json!(self.id); call!(ScoreCore_EditorDialog, op) }
    /// the other selections (sel_other.rs's ops: marks, break, barline, dyn_span, anchor)
    pub fn sel(&self, mut op: Value) -> Value { self.front(); op["id"] = json!(self.id); call!(ScoreCore_EditorSel, op) }
    /// the mouse's press as the core keeps it (press_view.rs's ops)
    pub fn press_op(&self, mut op: Value) -> Value { self.front(); op["id"] = json!(self.id); call!(ScoreCore_EditorPress, op) }
    /// the next dialogs' fields typed, parted by "|"
    pub fn type_in(&self, values: &str) { self.win(|w| w.input = Some(values.into())) }

    /// a frame; false: its window is closed
    pub fn frame(&self) -> bool {
        self.front();
        self.h.set_clock(Some(self.win(|w| { if !w.still { w.now += 0.03 } w.now })));
        if self.part("begin")["open"] != true { return false }
        self.part("input");
        if self.part("end")["draw"] == true { self.win(|w| w.draws += 1) }
        true
    }
    /// a part of a frame (its reads counted, if they are)
    fn part(&self, part: &str) -> Value {
        let counting = self.win(|w| w.reads.is_some());
        if counting { *self.daw.read.borrow_mut() = Some(vec![]) }
        let r = self.ask(json!({ "op": "frame", "part": part }), false);
        if counting && list(&r["parts"]).iter().any(|p| p == "rebuild: MIDI read") {
            let read: Vec<String> = self.daw.read.borrow().iter().flatten().map(|&t| self.h.track_name(t).unwrap_or_default()).collect();
            self.win(|w| w.reads.as_mut().unwrap().extend(std::iter::once("(score)".to_string()).chain(read)));
        }
        r
    }
    /// what the frames read from now on: "(score)" each time the score is read again, then the tracks whose
    /// notes that read
    pub fn count_reads(&self) {
        self.front();
        self.app(json!({ "op": "log", "on": true, "id": self.id }));
        self.win(|w| w.reads = Some(vec![]));
    }
    pub fn reads(&self) -> Vec<String> { self.win(|w| w.reads.clone().unwrap_or_default()) }
    /// what's done, then a few frames: how many of them drew
    pub fn draws(&self, f: impl FnOnce(&Session)) -> usize { let was = self.win(|w| w.draws); f(self); self.idle(4); self.win(|w| w.draws) - was }
    pub fn setting(&self, k: &str) -> String { self.h.setting_get("ScoreEditor", k).unwrap_or_default() }
    /// closed, as its window's close box does: what it leaves is read off its host
    pub fn close(mut self) -> &'static FileHost {
        self.front();
        self.app(json!({ "op": "close", "id": self.id }));
        (self.id, _) = (0, FRONT.replace(0));
        self.h
    }
    /// ...and opened again on what it left, a fresh window, after what was done to it meanwhile
    pub fn reopen(self, meanwhile: impl FnOnce(&'static FileHost, &'static Daw)) -> Session {
        let (h, daw) = (self.h, self.daw);
        self.close();
        meanwhile(h, daw);
        let mut w = Window::new();
        w.host = Some(h);
        let mut s = Session { id: 0, h, daw, w: Rc::new(RefCell::new(w)) };
        s.install();
        s.id = s.app(json!({ "op": "open", "cmd": CMD, "section": 0 }))["id"].as_i64().unwrap();
        FRONT.set(s.id);
        s.frame();
        s
    }
    pub fn idle(&self, n: usize) { for _ in 0..n { self.frame(); } }
    /// an act by its name, with its facts: its answer
    pub fn act(&self, name: &str, facts: Value) -> Value { self.ask(json!({ "op": "act", "act": name, "facts": facts }), true) }
    pub fn run(&self, name: &str) { self.ask(json!({ "op": "run", "run": name }), true); }
    pub fn key(&self, c: i64) { self.ask(json!({ "op": "key", "c": c }), true); }
    /// the banner's question answered
    pub fn say_yes(&self, yes: bool) { self.ask(json!({ "op": "answer", "yes": yes }), true); }
    pub fn view(&self) -> Value { self.ask(json!({ "op": "view" }), false) }

    // ---- the mouse and the keys, frame by frame ----

    pub fn mouse(&self, (x, y): P, cap: i64) { self.win(|w| (w.mx, w.my, w.cap) = (round2(x), round2(y), cap)); self.frame(); }
    pub fn up(&self) { self.win(|w| w.cap = 0); self.frame(); }
    pub fn click(&self, at: P) { self.click_with(at, LMB) }
    pub fn click_with(&self, at: P, cap: i64) { self.mouse(at, cap); self.up(); self.idle(2) }
    /// the right button's menu at a place, an item picked
    pub fn menu(&self, at: P, pick: impl Into<Pick>) { self.win(|w| w.menu = pick.into()); self.click_with(at, RMB); self.win(|w| w.menu = Pick::None) }
    /// ...its text, nothing picked
    pub fn menu_text(&self, at: P) -> String { self.menu(at, 0); self.win(|w| w.last_menu.clone()) }
    pub fn drag(&self, a: P, b: P) { self.drag_with(a, b, LMB, |_| ()) }
    /// pressed at a, taken to b in four steps, what's `seen` just before it's let go
    pub fn drag_with<T>(&self, a: P, b: P, cap: i64, seen: impl FnOnce(&Session) -> T) -> T {
        self.mouse(a, cap);
        for k in 1..5 { let t = k as f64 / 4.0; self.mouse((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t), cap) }
        let r = seen(self);
        self.up();
        self.idle(2);
        r
    }
    pub fn keys(&self, codes: &[i64]) { self.keys_with(codes, 0) }
    pub fn keys_with(&self, codes: &[i64], cap: i64) {
        self.win(|w| { w.cap = cap; w.chars = codes.iter().copied().collect() });
        self.idle(codes.len() + 2);
        self.win(|w| w.cap = 0);
    }
    /// letters and signs typed, a frame each
    pub fn typed(&self, s: &str) { self.keys(&s.chars().map(|c| c as i64).collect::<Vec<_>>()) }
    pub fn typed_with(&self, s: &str, cap: i64) { self.keys_with(&s.chars().map(|c| c as i64).collect::<Vec<_>>(), cap) }

    // ---- what it has ----

    /// the editor's state
    pub fn st(&self) -> Value { score_ffi::ScoreCore_EditorVersion(self.id as c_int); call!(ScoreCore_EditorState) }
    /// ...a field of it set, as the tests do between two frames
    pub fn set(&self, k: &str, v: Value) {
        self.front();
        let (v, kind) = match v { Value::Null => (0.0, 0), Value::Bool(b) => (b as i32 as f64, 2), n => (n.as_f64().unwrap(), 1) };
        assert_ne!(unsafe { score_ffi::ScoreCore_EditorSet(c(k).as_ptr(), v, kind, self.id as c_int) }, 0, "{k}");
    }
    /// what was said that needs no answer (messages.rs): a long one's card (its OK alone), else the newest toast
    pub fn notice(&self) -> Option<String> {
        let st = self.st();
        if st["said"].is_object() && st["said"]["yes"].is_null() { return st["said"]["text"].as_str().map(String::from) }
        st["toasts"].as_array().and_then(|t| t.last()).and_then(Value::as_str).map(String::from)
    }
    pub fn message(&self) -> Option<String> { self.st()["message"].as_str().map(String::from) }
    pub fn said(&self) -> Option<String> { self.st()["said"]["text"].as_str().map(String::from) }
    pub fn layout(&self) -> Value { self.front(); call!(ScoreCore_Layout) }
    pub fn pages(&self) -> Value { self.front(); call!(ScoreCore_Pages) }
    /// the notes that fit (reads.rs's filter), a notehead each
    pub fn find(&self, f: Value) -> Vec<Value> { self.front(); let l = call!(ScoreCore_FindNotes, f); self.hits(&l) }
    pub fn hits(&self, l: &Value) -> Vec<Value> { if list(l).is_empty() { return vec![] } list(&call!(ScoreCore_Hits, places(l))) }
    /// the markings that fit
    pub fn marks(&self, f: Value) -> Vec<Value> { self.front(); let l = call!(ScoreCore_FindMarks, f); if list(&l).is_empty() { return vec![] } list(&call!(ScoreCore_Marks, places(&l))) }
    pub fn marks_of(&self, kind: &str) -> Vec<Value> { self.marks(json!({ "kinds": [kind] })) }
    pub fn select_mark(&self, m: &Value) { self.front(); call!(ScoreCore_EditorMark, json!({ "id": self.id, "op": "set", "i": m["i"] })); }
    /// the bars selected (from a staff's bar to another's; the staves from 1, the bars from 0)
    pub fn select_bars(&self, a: (usize, usize), b: (usize, usize)) {
        self.front();
        call!(ScoreCore_EditorBars, json!({ "id": self.id, "op": "set", "a": { "staff": a.0, "bar": a.1 }, "b": { "staff": b.0, "bar": b.1 } }));
    }
    pub fn no_bars(&self) { self.front(); call!(ScoreCore_EditorBars, json!({ "id": self.id, "op": "clear" })); }

    pub fn track(&self, t: usize) -> Track { self.h.track_at(t as i32).unwrap() }
    pub fn clips(&self, t: usize) -> Vec<Clip> { self.daw.track_clips(self.track(t)) }
    /// a track's notes (from 0), item after item
    pub fn notes_of(&self, t: usize) -> Vec<N> {
        self.clips(t).into_iter().flat_map(|c| notes_of(self.h, c)).collect()
    }
    pub fn notes(&self) -> Vec<N> { self.notes_of(0) }
    /// the first track's notes starting at a tick: (length, pitch), by pitch
    pub fn at(&self, s: i64) -> Vec<(i64, i32)> { let mut v: Vec<_> = self.notes().iter().filter(|n| n.s == s).map(|n| (n.e - n.s, n.p)).collect(); v.sort_by_key(|n| n.1); v }
    pub fn ccs_of(&self, t: usize, num: i32) -> Vec<C> {
        self.clips(t).into_iter().flat_map(|c| self.h.ccs(c)).filter(|c| c.chanmsg == 0xB0 && c.msg2 == num)
            .map(|c| C { t: c.ppq as i64, cc: c.msg2, v: c.msg3, shape: c.shape, chan: c.chan }).collect()
    }
    /// what a clip's MIDI is made, as the user does in the MIDI editor
    pub fn set_notes(&self, t: usize, i: usize, notes: &[N]) { set_notes(self.h, self.clips(t)[i], notes) }
    /// what's kept with a track, a clip, the project ("" for none)
    pub fn track_data(&self, t: usize, k: &str) -> String { self.h.track_get(self.track(t), &format!("{EXT}{k}")).unwrap_or_default() }
    pub fn clip_data(&self, t: usize, i: usize, k: &str) -> String { self.h.clip_get(self.clips(t)[i], &format!("{EXT}{k}")).unwrap_or_default() }
    pub fn data(&self, k: &str) -> String { self.h.project_get("ScoreEditor", k).unwrap_or_default() }
    pub fn undo(&self) -> Vec<String> { self.h.undo_names().iter().map(|n| n.strip_prefix("Score Editor: ").unwrap_or(n).to_string()).collect() }
    /// quarters a minute at a place
    pub fn qpm(&self, q: f64) -> f64 { 60.0 / 4096.0 / (self.h.qn_time(q + 1.0 / 4096.0).unwrap() - self.h.qn_time(q).unwrap()) }
    /// the score's tempo markings
    pub fn tempo_marks(&self) -> Vec<Value> { self.front(); list(&call!(ScoreCore_SourceTempo, format!("tempo_marks:{}", 64 * Q))) }
}
impl Drop for Session {
    fn drop(&mut self) {
        if std::thread::panicking() || self.id == 0 { return }
        self.install();
        self.app(json!({ "op": "close", "id": self.id }));
        FRONT.set(0);
    }
}

/// a clip's notes made these, its controllers kept
pub fn set_notes(h: &FileHost, clip: Clip, notes: &[N]) {
    let ccs: Vec<C> = h.ccs(clip).iter().map(|c| C { t: c.ppq as i64, cc: c.msg2, v: c.msg3, shape: c.shape, chan: c.chan }).collect();
    let hex = Item { notes: notes.to_vec(), ccs, ..Item::default() }.midi(0);
    let raw: Vec<u8> = (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect();
    assert!(h.set_midi_raw(clip, &raw));
}
pub fn notes_of(h: &FileHost, clip: Clip) -> Vec<N> {
    h.notes(clip).into_iter().map(|n| N { s: n.start as i64, e: n.end as i64, p: n.pitch, sel: n.selected, chan: n.chan, vel: n.vel }).collect()
}
/// what a track keeps for the score written (writes.rs: a lyric, a clef change, an octave line...; its strings in hex)
pub fn track_write(h: &FileHost, t: Track, op: Value) {
    let op = c(&op.to_string());
    let plan = ask(unsafe { score_ffi::ScoreCore_TrackWrite(t.0, op.as_ptr()) }, "ScoreCore_TrackWrite");
    for w in list(&plan["writes"]) {
        let (k, v) = (format!("{EXT}{}", str_of(&w["key"])), str_of(&w["value"]));
        match w["item"].as_i64() { Some(i) => h.clip_set(h.track_items(t).iter().find(|x| x.0 as i64 == i).unwrap().1, &k, &v), None => h.track_set(t, &k, &v) };
    }
}
pub fn hex(s: &str) -> String { s.bytes().map(|b| format!("{b:02x}")).collect() }

/// a place in the window
pub type P = (f64, f64);
fn round2(v: f64) -> f64 { (v * 100.0).round() / 100.0 }
pub fn list(v: &Value) -> Vec<Value> { v.as_array().cloned().unwrap_or_default() }
fn places(l: &Value) -> String { list(l).iter().map(|i| i.to_string()).collect::<Vec<_>>().join(" ") }
pub fn str_of(v: &Value) -> String { v.as_str().unwrap_or("").into() }
pub fn num(v: &Value) -> f64 { v.as_f64().unwrap_or_else(|| panic!("not a number: {v}")) }
pub fn near(a: f64, b: f64) -> bool { near_by(a, b, 1e-6) }
pub fn near_by(a: f64, b: f64, by: f64) -> bool { (a - b).abs() <= by * b.abs().max(1.0) }

/// numbers by chance, the same for the same seed
pub struct Rng(u64);
impl Rng {
    pub fn new(seed: u64) -> Rng { Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03) }
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn unit(&mut self) -> f64 { (self.next() >> 11) as f64 / (1u64 << 53) as f64 }
    /// from a to b, both of them too
    pub fn int(&mut self, a: i64, b: i64) -> i64 { a + (self.next() % (b - a + 1) as u64) as i64 }
    pub fn pick<T: Copy>(&mut self, of: &[T]) -> T { of[self.int(0, of.len() as i64 - 1) as usize] }
    pub fn once_in(&mut self, p: f64) -> bool { self.unit() < p }
}

/// notes one after another from the start, each so long
pub fn line(pitches: &[i32], dur: i64) -> Vec<N> { (0i64..).zip(pitches).map(|(i, &p)| n(i * dur, (i + 1) * dur, p)).collect() }
/// strings in a folder (its tracks 1 to 3) and a piano: the folder is track 0
pub fn orchestra() -> Project {
    let mut violins = line(&[67, 69, 71, 72, 74, 72, 71, 69, 67, 66, 67], Q / 2);
    for n in &mut violins { n.sel = n.p == 67 }
    project(vec![track("Strings", vec![]),
                 track("Violins I", vec![item(0.0, 8.0, &violins)]).within(0),
                 track("Violas", vec![item(0.0, 8.0, &line(&[60, 62, 64, 62], Q * 2))]).within(0),
                 track("Cellos", vec![item(2.0, 6.0, &line(&[48, 43, 45, 50], Q))]).within(0),
                 track("Piano", vec![item(0.0, 8.0, &[n(0, Q * 4, 60), n(0, Q * 4, 64), n(0, Q * 4, 67), n(0, Q * 4, 36)])])])
}
/// a project on its host, put in for the core's own calls with no editor open
pub fn bare(p: &Project) -> &'static FileHost {
    score_ffi::ScoreCore_Reset();
    let h: &'static FileHost = Box::leak(Box::new(p.host()));
    score_ffi::install_any(Some(h));
    h
}
/// a folder of its own for a test's files, emptied
pub fn folder(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("ravel-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
/// a track's name in the project's own data: its GUID, as `Project` gives it
pub fn guid(t: usize) -> String { format!("{{guid-{t}}}") }
/// quarters from one to another, each its pitch: base + of(i)
pub fn run_of(from: i64, to: i64, of: impl Fn(i64) -> i64) -> Vec<N> { (from..to).map(|i| n(i * Q, (i + 1) * Q, of(i) as i32)).collect() }
