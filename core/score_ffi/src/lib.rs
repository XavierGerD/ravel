//! The score's core (core/score_core: the model, the layout, the pages, the lines' drawing)
//! behind its ScoreCore_* API on any platform:
//! the editor hands it what changed (an instrument's input, the project's own, the slurs
//! reshaped by hand) as JSON, asks it to rebuild, and takes small tables back as Lua chunks
//! (wire.rs). The page lines it draws go to the view directly (send_lines), each under an
//! id of its own (from CORE_IDS on, apart from the ids Lua gives its lines), a line drawn as before
//! keeping its id. The same functions are exported as C symbols, for a test harness outside REAPER
//! (ctypes: this crate's own library, or the view's DLL).
//!
//! What depends on the platform (how text is measured, the view the lines go to) comes from
//! `install`: the Windows view (score_view) installs DirectWrite and its window. Without it, text
//! is measured as the tests' fake REAPER does and there is no view (the lines sent are taken as
//! kept).

pub mod action;
pub mod app;
pub mod manual;
pub mod update;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::panic::catch_unwind;
use std::sync::Mutex;

use score_core::core::Core;
use score_core::render::{self, Fonts as Measure, MockFonts};
use score_host::{Clip, Host};
use score_core::{edits, lanes, layer, notes, profiles, query, wire};

const CORE_IDS: i32 = 1_000_000;

/// what a platform gives the core
#[derive(Clone, Copy)]
pub struct Platform {
    /// text measured as the view draws it (None: as the fake REAPER does). Made once, on the
    /// thread the API is called on, when first needed.
    pub fonts: fn() -> Option<Box<dyn Measure>>,
    /// whether the view is there (then the lines it has are asked of it)
    pub view_ready: fn() -> bool,
    /// whether the view still has a line, by id
    pub has_line: fn(i32) -> bool,
    /// a line's drawing given to the view, by id
    pub set_line: fn(i32, &str),
}
fn no_fonts() -> Option<Box<dyn Measure>> { None }
fn no_view() -> bool { false }
fn no_line(_: i32) -> bool { false }
fn drop_line(_: i32, _: &str) {}
impl Platform {
    /// no platform: the fake REAPER's text, no view
    pub const NONE: Platform = Platform { fonts: no_fonts, view_ready: no_view, has_line: no_line, set_line: drop_line };
}
static PLATFORM: Mutex<Platform> = Mutex::new(Platform::NONE);
/// the platform's text and view, from now on (before the first call of the API)
pub fn install(p: Platform) {
    *PLATFORM.lock().unwrap_or_else(|e| e.into_inner()) = p;
}
fn platform() -> Platform { *PLATFORM.lock().unwrap_or_else(|e| e.into_inner()) }

/// text measured as the platform's view draws it (its fonts made when first measured), else as the
/// fake REAPER does
struct HostFonts(RefCell<Option<Option<Box<dyn Measure>>>>);
impl HostFonts {
    fn new() -> Self { HostFonts(RefCell::new(None)) }
}
impl Measure for HostFonts {
    fn measure(&self, face: &str, px: f64, bold: bool, italic: bool, s: &str) -> (f64, f64) {
        let mut f = self.0.borrow_mut();
        match f.get_or_insert_with(|| (platform().fonts)()) {
            Some(m) => m.measure(face, px, bold, italic, s),
            None => MockFonts.measure(face, px, bold, italic, s),
        }
    }
    fn has(&self, face: &str) -> bool {
        self.0.borrow_mut().get_or_insert_with(|| (platform().fonts)()).as_ref().is_none_or(|m| m.has(face))
    }
}

/// a track's reading: the track, its input's Lua text, the lanes' events found differing from the
/// MIDI, whether its markings have no MIDI profile to play them
struct Reading { track: usize, lua: String, diffs: Vec<score_core::core::LaneDiff>, no_profile: bool }
/// a track's last reading as the score took it: what it was read from (collect.rs's key), the track's
/// GUID, its token, the tick its music ends at
struct Taken { key: String, guid: Option<String>, token: u32, last: i64 }

struct State {
    core: Core,
    mock: bool,
    fonts: HostFonts,
    lines: Vec<Option<String>>, // (this rebuild's lines, drawn when asked for)
    diff: bool,
    ids: HashMap<u64, i32>,
    sent: HashSet<i32>,
    keys: Option<(bool, Vec<u64>)>, // (the lines' keys, kept until something they show changes: by diff)
    next_id: i32,
    out: CString,
    error: String,
    views: lanes::Views,
    /// the profiles' folders (the editor's, the user's: ScoreCore_LanesProfiles) and the profiles
    /// read from them (again when they change)
    profile_dirs: Option<(std::path::PathBuf, std::path::PathBuf)>,
    profiles: Option<score_core::link::Profiles>,
    /// how many times the profiles were given (ScoreCore_LanesProfiles: again when one changes), in
    /// the tracks' reading keys (ScoreCore_Collect)
    profiles_given: u32,
    /// the clef each track's staff has with none set, as last read (Instrument Setup's)
    default_clefs: HashMap<usize, String>,
    stages: notes::Stages,
    sync: score_core::sync::Sync,
    /// each track's last reading, by its token
    readings: HashMap<u32, Reading>,
    next_token: u32,
    /// ...and those the score took, by their track: kept while what they're read from is the same
    taken: HashMap<usize, Taken>,
    /// where the takes the score's notes name are: their names (name_of), each its track's and its item's
    /// place on it
    take_names: HashMap<String, (usize, i32)>,
    /// the editor's undo: its steps, what they keep, the layout's mirror (ScoreCore_Undo)
    undo: score_core::undo::Undo,
    /// each editor's state (score_core/src/editor.rs), by the id it was
    /// given when it started (one in REAPER; the tests run several side by side), and the one the
    /// last call that named one named (the keys go to it)
    editors: HashMap<c_int, score_core::editor::Editor>,
    editor_id: c_int,
    /// a note heard and recorded rubato (live.rs), stepped each frame
    live: score_core::live::Live,
    /// the tick the music ends at as last read (a drag's steps: laid out from the last reading)
    read_to: Option<f64>,
    /// whether empty bars are laid out as multi-bar rests (the tests')
    multirest: bool,
}

thread_local! { static STATE: RefCell<State> = RefCell::new(State::new()); }
/// the project under the editor is another from now on (the app: another file opened, the editor closed): nothing
/// kept of the last one, whose tracks and items may have had the same numbers
pub fn another_project() { with((), |s| *s = State::new()) }

fn with<T>(default: T, f: impl FnOnce(&mut State) -> T) -> T {
    catch_unwind(std::panic::AssertUnwindSafe(|| STATE.with(|s| f(&mut s.borrow_mut())))).unwrap_or(default)
}
impl State {
    fn new() -> State {
        State {
            core: Core::new(), mock: false, fonts: HostFonts::new(), lines: Vec::new(), diff: false,
            ids: HashMap::new(), sent: HashSet::new(), keys: None, next_id: CORE_IDS, out: CString::default(), error: String::new(), views: lanes::Views::default(),
            profile_dirs: None, profiles: None, profiles_given: 0, default_clefs: HashMap::new(), stages: notes::Stages::default(), sync: Default::default(),
            readings: HashMap::new(), next_token: 0, taken: HashMap::new(), take_names: HashMap::new(), undo: Default::default(), editors: HashMap::new(), editor_id: 0, live: Default::default(),
            read_to: None, multirest: false,
        }
    }
    /// the editor's state the last call named (ScoreCore_EditorSet, ScoreCore_EditorVersion)
    fn editor(&mut self) -> &mut score_core::editor::Editor { self.editors.entry(self.editor_id).or_default() }
}

/// a string handed out (valid until the next one)
fn give(s: &mut State, text: String) -> *const c_char {
    s.out = CString::new(text.replace('\0', "")).unwrap_or_default();
    s.out.as_ptr()
}
fn ok(s: &mut State, r: Result<(), String>) -> c_int {
    match r {
        Ok(()) => 1,
        Err(e) => { s.error = e; 0 }
    }
}
unsafe fn text<'a>(p: *const c_char) -> &'a str {
    if p.is_null() { "" } else { CStr::from_ptr(p).to_str().unwrap_or("") }
}
impl State {
    fn line(&mut self, k: usize, diff: bool) -> Option<&str> {
        let pg = self.core.pages.as_ref()?;
        let sy = pg.systems.get(k)?;
        if diff != self.diff { self.lines.iter_mut().for_each(|l| *l = None); self.diff = diff }
        if self.lines[k].is_none() {
            let t = if self.mock { render::line(&self.core.layout, pg, sy, diff, &MockFonts) } else { render::line(&self.core.layout, pg, sy, diff, &self.fonts) };
            self.lines[k] = Some(t);
        }
        self.lines[k].as_deref()
    }
    /// the least room by hand over page line k (1-based) that keeps it clear of the one before, by what's
    /// drawn of them (score_core's spacing.rs)
    fn line_room(&mut self, h: &dyn Host, k: usize) -> Result<f64, String> {
        use score_core::spacing;
        let gaps: spacing::Gaps = score_core::project::line_gaps(h).into_iter().map(|(k, n)| (k, n.f())).collect();
        let near = spacing::needs_inks(self.core.pages.as_ref().ok_or("spacing: no pages")?, k);
        let inks = if near { Some((spacing::ink(self.line(k - 2, false).unwrap_or(""))?, spacing::ink(self.line(k - 1, false).unwrap_or(""))?)) } else { None };
        Ok(spacing::room_min(&self.core.layout, self.core.pages.as_ref().ok_or("spacing: no pages")?, k, &gaps, inks))
    }
}

/// a call about an editor (JSON: id the editor's, op and its facts): `f`'s answer as a Lua chunk, null when
/// it can't be (ScoreCore_Error says)
unsafe fn call(json: *const c_char, what: &str, f: impl FnOnce(&mut State, &serde_json::Value) -> Result<serde_json::Value, String>) -> *const c_char {
    let json = String::from_utf8_lossy(bytes(json)).into_owned();       // (a marking's text: whatever it was typed as)
    with(std::ptr::null(), |s| {
        let r = serde_json::from_str::<serde_json::Value>(&json).map_err(|e| format!("{what}: {e}")).and_then(|op| {
            s.editor_id = op["id"].as_f64().ok_or_else(|| format!("{what}: no editor"))? as c_int;
            f(s, &op)
        });
        match r {
            Ok(v) => give(s, wire::lua(&v)),
            Err(e) => { s.error = e; std::ptr::null() }
        }
    })
}
/// what the editor last named works on: the host, the score it shows
fn desk(s: &mut State) -> Result<StateDesk<'_>, String> {
    let h = host().ok_or("no host")?;
    let shown = s.editor().frame.laid;
    Ok(StateDesk { s, h, shown })
}

// ---- the API ----

/// an instrument's input (new or changed), by key: built again at the next rebuild
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_SetInput(key: *const c_char, json: *const c_char) -> c_int {
    let (key, json) = (text(key), text(json));
    with(0, |s| { let r = wire::input(json).map(|i| s.core.set_input(key, i)); ok(s, r) })
}
/// a track's or a take's name in the score (its input's, its notes'): its pointer
fn name_of(p: *mut c_void) -> String { format!("{:x}", p as usize) }
/// a reading (its token) taken as a track's input (key: its name there), its notes' takes named (by
/// their items' places on the track)
fn take_reading(s: &mut State, h: &dyn Host, key: &str, t: score_host::Track, token: u32) -> Result<(), String> {
    let takes = h.track_items(t).into_iter().map(|(item, c)| (item as i64, name_of(c.0))).collect();
    let names = score_core::handoff::Names { track: name_of(t.0), guid: h.track_guid(t), takes };
    let r = s.readings.get(&token).ok_or("handoff: no such reading")?;
    let i = wire::input(&score_core::handoff::input_json(&r.lua, &names)?.to_string())?;
    let (track, diffs, no_profile) = (r.track, r.diffs.clone(), r.no_profile);
    s.take_names.retain(|_, v| v.0 != track);
    for (item, name) in names.takes { s.take_names.insert(name, (track, item as i32)); }
    s.core.set_input_read(key, i, diffs, no_profile);
    Ok(())
}
/// the score's instruments in order, their keys one per line (inputs not named let go)
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_SetOrder(keys: *const c_char) {
    let keys: Vec<String> = text(keys).lines().filter(|k| !k.is_empty()).map(String::from).collect();
    with((), |s| s.core.set_order(&keys))
}
/// text measured as the fake REAPER does (1: the tests) or as the view draws it (0)
#[no_mangle]
pub extern "C" fn ScoreCore_SetFonts(mock: c_int) {
    with((), |s| { s.mock = mock != 0; s.core.name_w = None; redraw(s) })
}
/// the model and the layout made again (what changed), with the bars, the tempo markings and the settings
/// read from the project and the editor (rebuild_opts.rs): what's dragged there laid out where it goes
/// (press_view.rs), the markings selected found again (sel_mark.rs, sel_other.rs), the score's key
/// kept for the first edit (desk.rs)
fn rebuild(s: &mut State, h: &dyn Host) -> Result<score_core::core::Rebuilt, String> {
    let g = s.editors.get(&s.editor_id).and_then(|e| e.drag.clone());
    if s.core.name_w.is_none() {                   // (the names' widths at 100 pixels, as the lines measure text)
        s.core.name_w = Some(if s.mock {
            Box::new(|t: &str| MockFonts.measure("Arial", 100.0, false, false, t).0)
        } else {
            let f = HostFonts::new();
            Box::new(move |t: &str| f.measure("Arial", 100.0, false, false, t).0)
        });
    }
    s.core.steps = s.editors.get(&s.editor_id)       // (the notes dragged up or down: the editor's, press_view.rs)
        .and_then(|e| e.drag_steps.map(|n| (n as i64, e.drag_fifths.unwrap_or(0.0) as i64)));
    let last = s.read_to.ok_or("rebuild: nothing read")?;
    let ed = s.editors.entry(s.editor_id).or_default();
    let rd = score_core::rebuild_opts::Readings::read(h, &mut s.undo.reads, last, s.multirest)?;
    let set = score_core::rebuild_opts::settings(h, ed, s.core.inputs(), &rd)?;
    ed.score_key = Some(set.score_key.clone());
    s.core.set_settings(&rd.measures, set);
    let r = s.core.rebuild(g.as_ref());
    s.lines = vec![None; s.core.pages.as_ref().map_or(0, |p| p.systems.len())];
    s.keys = None;
    let ed = s.editors.entry(s.editor_id).or_default();
    let kept = score_core::rebuild_opts::keep_extents(h, ed, &s.core.layout, s.core.staff_ids());
    for (k, v) in &kept { s.undo.set_project(h, score_core::editor::SECTION, k, v); }
    let ed = s.editors.entry(s.editor_id).or_default();
    let dragged = g.as_ref().and_then(|g| Some((g.mark.as_ref()?.kind.as_str(), g.tick.map(|t| t as f64))));
    ed.mark_rebuilt(&s.core.layout, dragged);
    ed.marks_rebuilt(&s.core.layout);
    Ok(r)
}
/// the pages (their lines, names, credits...): "return { systems = ..., count = ... }", or "return nil"
#[no_mangle]
pub extern "C" fn ScoreCore_Pages() -> *const c_char {
    with(std::ptr::null(), |s| { let t = wire::lua(&wire::pages(&s.core)); give(s, t) })
}
/// the video's timeline for the score on its pages, by the project's tempo (score_core/src/video.rs's value):
/// "return { start, end, paper, segments = ... }", or "return nil" (no pages, no bars)
#[no_mangle]
pub extern "C" fn ScoreCore_VideoTimeline() -> *const c_char {
    with(std::ptr::null(), |s| {
        let v = host().zip(s.core.pages.as_ref()).and_then(|(h, pg)| score_core::video::of_host(h, &s.core.layout, pg)).map(|t| t.value());
        let t = wire::lua(&v.unwrap_or(serde_json::Value::Null));
        give(s, t)
    })
}
/// page line k's drawing (1-based), as the view takes it ("": no such line)
#[no_mangle]
pub extern "C" fn ScoreCore_Line(k: c_int, diff: c_int) -> *const c_char {
    with(std::ptr::null(), |s| {
        let t = if k >= 1 { s.line(k as usize - 1, diff != 0).unwrap_or("").to_string() } else { String::new() };
        give(s, t)
    })
}
fn page_drawing(s: &State, i: usize) -> String {
    let fonts: &dyn render::Fonts = if s.mock { &MockFonts } else { &s.fonts };
    s.core.pages.as_ref().filter(|pg| i >= 1 && i <= pg.count).map_or(String::new(), |pg| render::decor(pg, i, fonts))
}
/// every page line sent to the view when what it shows is new (render::line_key: only those
/// drawn): their ids, in order, one per line. (Outside REAPER, no view: the lines sent before
/// taken as kept.)
fn send_lines(s: &mut State, d: bool) -> Vec<i32> {
    let Some(pg) = s.core.pages.as_ref() else { return vec![] };
    let n = pg.systems.len();
    // (the keys, and the lines new to the view, worked out on the machine's cores)
    let lay = &s.core.layout;
    let keys = match s.keys.take() {
        Some((kd, k)) if kd == d && k.len() == n => k,
        _ => { let m = s.mock as u64; render::par_map(n, &|k| render::line_key(lay, pg, &pg.systems[k], d) ^ m) }
    };
    s.keys = Some((d, keys.clone()));
    let p = platform();
    let view = (p.view_ready)();
    let has = |id: i32| if view { (p.has_line)(id) } else { s.sent.contains(&id) };
    let new: Vec<usize> = (0..n).filter(|&k| !s.ids.get(&keys[k]).map_or(false, |&id| has(id))).collect();
    if new.iter().any(|&k| s.lines.get(k).map_or(true, |l| l.is_none())) {
        if s.diff != d { s.lines.iter_mut().for_each(|l| *l = None); s.diff = d }
        let todo: Vec<usize> = new.iter().copied().filter(|&k| s.lines.get(k).map_or(false, |l| l.is_none())).collect();
        let measured = if s.mock { None } else { Some(render::names_measured(pg, &s.fonts)) };
        let fonts: &(dyn render::Fonts + Sync) = match &measured { Some(m) => m, None => &MockFonts };
        let texts = render::par_map(todo.len(), &|j| render::line(lay, pg, &pg.systems[todo[j]], d, fonts));
        for (k, t) in todo.into_iter().zip(texts) { s.lines[k] = Some(t) }
    }
    let mut ids = Vec::with_capacity(n);
    for (k, key) in keys.into_iter().enumerate() {
        let id = match s.ids.get(&key) {
            Some(&id) if if view { (p.has_line)(id) } else { s.sent.contains(&id) } => id,
            found => {
                let id = found.copied().unwrap_or_else(|| { s.next_id += 1; s.next_id });
                let t = s.line(k, d).unwrap_or("").to_string();
                (p.set_line)(id, &t);
                s.sent.insert(id);
                s.ids.insert(key, id);
                id
            }
        };
        ids.push(id);
    }
    if s.ids.len() > 4 * n + 200 {             // (the ids of lines long gone let go)
        let used: HashSet<i32> = ids.iter().copied().collect();
        s.ids.retain(|_, id| used.contains(id));
        s.sent.retain(|id| used.contains(id));
    }
    ids
}
/// everything let go: no inputs, no project (a new session of the tests' fake REAPER)
#[no_mangle]
pub extern "C" fn ScoreCore_Reset() {
    with((), |s| {
        s.core = Core::new();
        s.multirest = false;
        s.readings.clear();
        s.taken.clear();
        s.views = lanes::Views::default();
        s.stages = notes::Stages::default();
        s.sync = Default::default();
        s.profiles = None;
        s.undo = Default::default();
        s.lines.clear();
        s.ids.clear();
        s.sent.clear();
        // (next_id not set back: the sessions still open keep their views, and a line id they
        // hold given again would leave them the line they had)
        s.keys = None;
        s.live = Default::default();
        s.error.clear();
    })
}
/// what the last call that failed said
#[no_mangle]
pub extern "C" fn ScoreCore_Error() -> *const c_char {
    with(std::ptr::null(), |s| { let e = s.error.clone(); give(s, e) })
}

// ---- what the editor asks of the layout (score/query.lua's questions) ----

/// what the lines show changed in place (the selection, hidden markings, a marking left out): drawn and keyed again
fn redraw(s: &mut State) { s.lines.iter_mut().for_each(|l| *l = None); s.keys = None }

/// the layout's small tables: "return { height, width, left, staves, measures, mticks, timemap,
/// hits = n, marks = n }"
#[no_mangle]
pub extern "C" fn ScoreCore_Layout() -> *const c_char {
    with(std::ptr::null(), |s| { let t = wire::lua(&wire::layout_tables(&s.core)); give(s, t) })
}
/// hits by index ("1 5 9", 1-based): "return { hit, ... }" (query.lua's, with i, ev_key)
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_Hits(list: *const c_char) -> *const c_char {
    let list = text(list);
    with(std::ptr::null(), |s| {
        let (lay, st) = (&s.core.layout, &s.core.staves);
        let v = serde_json::Value::Array(wire::indices(list, lay.hits.len()).into_iter().map(|i| query::hit_value(lay, st, i)).collect());
        give(s, wire::lua(&v))
    })
}
/// markings by index: "return { mark, ... }"
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_Marks(list: *const c_char) -> *const c_char {
    let list = text(list);
    with(std::ptr::null(), |s| {
        let (lay, st) = (&s.core.layout, &s.core.staves);
        let v = serde_json::Value::Array(wire::indices(list, lay.marks.len()).into_iter().map(|i| query::mark_value(lay, st, i)).collect());
        give(s, wire::lua(&v))
    })
}
fn filter(json: &str) -> serde_json::Value { serde_json::from_str(json).unwrap_or(serde_json::Value::Null) }
/// the hits fitting a filter (Q.notes's, JSON): "return { i, ... }"
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_FindNotes(json: *const c_char) -> *const c_char {
    let f = filter(text(json));
    with(std::ptr::null(), |s| { let l = query::notes(&s.core.layout, &s.core.staves, &f); give(s, wire::lua(&wire::index_list(&l))) })
}
/// the markings fitting a filter (Q.marks's): "return { i, ... }"
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_FindMarks(json: *const c_char) -> *const c_char {
    let f = filter(text(json));
    with(std::ptr::null(), |s| { let l = query::marks(&s.core.layout, &f); give(s, wire::lua(&wire::index_list(&l))) })
}
/// x for a tick, and the tick at an x (the layout's time map)
#[no_mangle]
pub extern "C" fn ScoreCore_XAt(tick: f64) -> f64 {
    with(0.0, |s| score_core::layout::x_at(&s.core.layout.timemap, tick))
}
#[no_mangle]
pub extern "C" fn ScoreCore_TickAt(x: f64) -> f64 {
    with(0.0, |s| score_core::layout::tick_at(&s.core.layout.timemap, x))
}
/// the note under (x, y), layout units: its hit's index, 0 none
#[no_mangle]
pub extern "C" fn ScoreCore_NoteAt(x: f64, y: f64) -> c_int {
    with(0, |s| query::note_at(&s.core.layout, &s.core.staves, x, y).map_or(0, |i| i as c_int + 1))
}
/// the marking under (x, y): its index, 0 none
#[no_mangle]
pub extern "C" fn ScoreCore_MarkAt(x: f64, y: f64) -> c_int {
    with(0, |s| query::mark_at(&s.core.layout, x, y).map_or(0, |i| i as c_int + 1))
}
/// a note's hits (take by name, index), in time order: "return { i, ... }"
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_Pieces(take: *const c_char, index: c_int) -> *const c_char {
    let take = text(take);
    with(std::ptr::null(), |s| { let l = query::pieces(&s.core.layout, &s.core.staves, take, index as i64); give(s, wire::lua(&wire::index_list(&l))) })
}
/// the host, when a take's stored values can be read and written through it
fn layer_host(take: *mut c_void) -> Option<Dyn> { host().filter(|h| !take.is_null() && h.clip_store()) }

/// the records ([[s, p, len, vel or null, [cuts]], ...] as JSON) written as a take's layer, only
/// when its text changes: 1 (written or the same), 0 when they can't be written (ScoreCore_Error
/// says why), -1 without a host
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_LayerWrite(take: *mut c_void, json: *const c_char) -> c_int {
    let before = host().and_then(|h| h.change_count());
    let r = layer_write_body(take, json);
    wrote_take(take, before);
    r
}
unsafe fn layer_write_body(take: *mut c_void, json: *const c_char) -> c_int {
    let json = bytes(json);
    with(0, |s| {
        let Some(h) = layer_host(take) else { s.error = "layer: no host".into(); return -1 };
        let text = match layer::entries_json(json).and_then(|e| layer::encode(&e)) {
            Ok(t) => t,
            Err(e) => { s.error = e; return 0 }
        };
        let clip = Clip(take);
        if h.clip_get(clip, notes::LAYER_KEY).unwrap_or_default() == text { return 1 }
        if h.clip_set(clip, notes::LAYER_KEY, &text) { 1 } else { s.error = "layer: the take's P_EXT wasn't written".into(); 0 }
    })
}

// ---- the DAW (score_host) ----

/// the DAW: whatever `Host` was put in. One is put in for good (REAPER's when the extension loads, a
/// file's as it's opened), so it's lent for good too
type Dyn = &'static dyn Host;
struct Kept(Dyn);
// (used on the thread the API is called on)
unsafe impl Send for Kept {}
static HOST: Mutex<Option<Kept>> = Mutex::new(None);
/// any host (a file's), from now on; the thread it's used on is the caller's
pub fn install_any(h: Option<Dyn>) { *HOST.lock().unwrap_or_else(|e| e.into_inner()) = h.map(Kept) }
/// the host, or none (code reaching the DAW then answers nothing, and Lua does as before)
fn host() -> Option<Dyn> { HOST.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|k| k.0) }

// ---- the notation lanes (score_core/src/lanes.rs) ----

/// "sel muted ppq chanmsg chan msg2 msg3" as MIDI_SetCC / MIDI_InsertCC take them ("-": as it is)
fn fields(text: &[u8]) -> [Option<f64>; 7] {
    let mut out = [None; 7];
    for (k, t) in String::from_utf8_lossy(text).split_whitespace().take(7).enumerate() { out[k] = t.parse::<f64>().ok(); }
    out
}
/// what a take's lanes render with: the project's Link mode, its instrument's profile (its
/// track's ScoreEditor.midi_profile, among the profiles read; before the editor gives the folders,
/// the lanes as they are, as before profiles)
fn ctx_of(s: &mut State, h: &dyn Host, take: *mut c_void) -> lanes::Ctx {
    let mode = score_core::link::mode_of(h);
    let rendering = match h.clip_track(Clip(take)) {
        Some(t) => track_rendering(s, h, t),
        None => track_rendering(s, h, score_host::Track(std::ptr::null_mut())),
    };
    lanes::Ctx { mode, rendering }
}
/// how a track's markings render: its profile (ScoreEditor.midi_profile) among those read, as the track's
/// plugins have it played (by_plugin.rs); before the editor gives the folders, the lanes as they are, as before
/// profiles
fn track_rendering(s: &mut State, h: &dyn Host, track: score_host::Track) -> score_core::link::Rendering {
    use score_core::link::{Profiles, Rendering};
    let Some((factory, user)) = s.profile_dirs.clone() else { return Rendering::Identity };
    let profiles = s.profiles.get_or_insert_with(|| Profiles::read(&factory, &user));
    if track.0.is_null() { return profiles.rendering(None) }
    let name = h.track_get(track, "ScoreEditor.midi_profile");
    profiles.rendering_on(name.as_deref(), h, track)
}
/// what the profiles read ask of a reading's plan (collect.rs): none before the editor gives their folders
fn plan_asks(s: &mut State) -> score_core::collect::Asks {
    let Some((factory, user)) = s.profile_dirs.clone() else { return Default::default() };
    score_core::collect::Asks::of(s.profiles.get_or_insert_with(|| score_core::link::Profiles::read(&factory, &user)))
}
/// a take's view, by its lanes ("15,16,...,11"), through the host: None without a host or a take
fn viewed<T>(s: &mut State, take: *mut c_void, list: &[u8], check: bool, f: impl FnOnce(&mut lanes::Stage) -> T) -> Option<T> {
    let h = host().filter(|_| !take.is_null())?;
    let lanes = lanes::lane_set(list);
    let ctx = ctx_of(s, h, take);
    Some(f(s.views.get(h, Clip(take), &lanes, &ctx, check)))
}
/// a change to a take's view: kept until the edit ends; outside an edit, written at once
fn changed(s: &mut State, take: *mut c_void) {
    if s.views.editing { return; }
    if let Some(h) = host() { s.views.commit(h, Clip(take)); }
}
fn index(v: &lanes::Stage, i: c_int) -> Option<usize> { (i >= 0 && (i as usize) < v.events.len()).then_some(i as usize) }

/// the profiles' folders: the editor's own and the user's ("factory\nuser"), read again now (a
/// profile saved, renamed or deleted)
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_LanesProfiles(dirs: *const c_char) {
    let dirs = String::from_utf8_lossy(bytes(dirs)).into_owned();
    with((), |s| {
        let mut it = dirs.splitn(2, '\n');
        let (f, u) = (it.next().unwrap_or(""), it.next().unwrap_or(""));
        s.profile_dirs = Some((f.into(), u.into()));
        s.profiles = None;
        s.profiles_given = s.profiles_given.wrapping_add(1);
    })
}
/// an edit starts (edit.lua's undo step): the views of the takes it touches are stages until it ends
#[no_mangle]
pub extern "C" fn ScoreCore_LanesBegin() { with((), |s| { s.views.begin(); s.undo.reads.lanes_begin() }) }
/// the edit ends: each take's view mirrored to its MIDI and its notation lanes kept (ok 1), or
/// dropped (0: it failed); how many takes were written
#[no_mangle]
pub extern "C" fn ScoreCore_LanesEnd(ok: c_int) -> c_int {
    let before = host().and_then(|h| h.change_count());
    let r = lanes_end_body(ok);
    with((), |s| if let Some(h) = host() { s.undo.reads.lanes_end(h, before) });
    r
}
fn lanes_end_body(ok: c_int) -> c_int {
    with(0, |s| match host() {
        Some(h) => s.views.commit_all(h, ok != 0) as c_int,
        None => { s.views.commit_all(&score_host::NoHost, false); 0 }
    })
}
/// how many CC-type events a take's view has (MIDI_CountEvts's ccevtcnt); -1 without a host
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_LanesCount(take: *mut c_void, list: *const c_char) -> c_int {
    let list = bytes(list);
    with(-1, |s| viewed(s, take, list, true, |v| v.events.len() as c_int).unwrap_or(-1))
}
/// an event added at the view's end (MIDI_InsertCC: "sel muted ppq chanmsg chan msg2 msg3"); 1 when it was
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_LanesInsert(take: *mut c_void, list: *const c_char, f: *const c_char) -> c_int {
    let before = host().and_then(|h| h.change_count());
    let r = lanes_insert_body(take, list, f);
    wrote_take(take, before);
    r
}
unsafe fn lanes_insert_body(take: *mut c_void, list: *const c_char, f: *const c_char) -> c_int {
    let (list, f) = (bytes(list), fields(bytes(f)));
    with(0, |s| {
        let ok = viewed(s, take, list, false, |v| {
            let g = |k: usize| f[k].unwrap_or(0.0);
            v.events.push(lanes::Ev { sel: g(0) != 0.0, muted: g(1) != 0.0, ppq: g(2), chanmsg: g(3) as i32, chan: g(4) as i32,
                                      msg2: g(5) as i32, msg3: g(6) as i32, shape: 0, tension: Some(0.0), notation: false });
            let e = v.events.last_mut().expect("pushed");
            e.notation = e.in_lanes(&v.lanes);
            v.changed = true;
        }).is_some();
        if ok { changed(s, take) }
        ok as c_int
    })
}
/// a view's event taken out (MIDI_DeleteCC); 1 when it was
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_LanesDelete(take: *mut c_void, list: *const c_char, i: c_int) -> c_int {
    let before = host().and_then(|h| h.change_count());
    let r = lanes_delete_body(take, list, i);
    wrote_take(take, before);
    r
}
unsafe fn lanes_delete_body(take: *mut c_void, list: *const c_char, i: c_int) -> c_int {
    let list = bytes(list);
    with(0, |s| {
        let ok = viewed(s, take, list, false, |v| {
            let Some(k) = index(v, i) else { return false };
            v.events.remove(k);
            v.changed = true;
            true
        }).unwrap_or(false);
        if ok { changed(s, take) }
        ok as c_int
    })
}
/// a view's event's shape (MIDI_SetCCShape: "shape tension"); 1 when it was set
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_LanesSetShape(take: *mut c_void, list: *const c_char, i: c_int, f: *const c_char) -> c_int {
    let before = host().and_then(|h| h.change_count());
    let r = lanes_set_shape_body(take, list, i, f);
    wrote_take(take, before);
    r
}
unsafe fn lanes_set_shape_body(take: *mut c_void, list: *const c_char, i: c_int, f: *const c_char) -> c_int {
    let (list, f) = (bytes(list), fields(bytes(f)));
    with(0, |s| {
        let ok = viewed(s, take, list, false, |v| {
            let Some(k) = index(v, i) else { return false };
            let e = &mut v.events[k];
            if let Some(x) = f[0] { e.shape = x as i32 }
            e.tension = Some(f[1].unwrap_or(0.0));
            v.changed = true;
            true
        }).unwrap_or(false);
        if ok { changed(s, take) }
        ok as c_int
    })
}
/// a view's events put in time order (MIDI_Sort's, for the CCs: an event keeps its place among
/// those at its time)
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_LanesSort(take: *mut c_void, list: *const c_char) {
    let before = host().and_then(|h| h.change_count());
    let r = lanes_sort_body(take, list);
    wrote_take(take, before);
    r
}
unsafe fn lanes_sort_body(take: *mut c_void, list: *const c_char) {
    let list = bytes(list);
    with((), |s| lanes_sort(s, take, list))
}
fn lanes_sort(s: &mut State, take: *mut c_void, list: &[u8]) {
    viewed(s, take, list, false, |v| {
        let before: Vec<u64> = v.events.iter().map(|e| e.ppq.to_bits()).collect();
        v.events.sort_by(|a, b| a.ppq.partial_cmp(&b.ppq).unwrap_or(std::cmp::Ordering::Equal));
        if v.events.iter().map(|e| e.ppq.to_bits()).ne(before.iter().copied()) { v.changed = true }
    });
}
/// a view's events of one controller (cc) on one side (chan2: voice 2's channel, else the others),
/// in time order: "return { { index =, ppq =, value = }, ... }" (edit.lua's lane()); "return nil"
/// without a host
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_LanesLane(take: *mut c_void, list: *const c_char, cc: c_int, chan2: c_int) -> *const c_char {
    let list = bytes(list);
    with(std::ptr::null(), |s| {
        let t = viewed(s, take, list, true, |v| {
            let mut out = String::from("return {");
            for (i, ppq, val) in lanes::lane(v, cc, chan2 != 0) { out.push_str(&format!("{{index={i},ppq={ppq:?},value={val}}},")); }
            out.push('}');
            out
        }).unwrap_or_else(|| "return nil".into());
        give(s, t)
    })
}
/// a view's notation events (S.ccs's: the store's when it is the one read, else the MIDI's lanes):
/// "return { { index, ppq, chan, cc, v, shape, differs }... }" (differs 1: its MIDI isn't as the
/// score renders it, lanes::differing);
/// "return nil" without a host
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_LanesView(take: *mut c_void, list: *const c_char) -> *const c_char {
    let list = bytes(list);
    with(std::ptr::null(), |s| {
        let h = host();
        let t = viewed(s, take, list, true, |v| {
            let diff = match h { Some(h) => lanes::differing_in(h, Clip(take), v), None => lanes::differing(v) };
            let mut out = String::from("return {");
            for (i, e) in v.events.iter().enumerate() {
                if e.notation && !e.muted && e.chanmsg == 0xB0 {
                    out.push_str(&format!("{{{i},{:?},{},{},{},{},{}}},", e.ppq, e.chan, e.msg2, e.msg3, e.shape, diff[i] as i32));
                }
            }
            out.push('}');
            out
        }).unwrap_or_else(|| "return nil".into());
        give(s, t)
    })
}
/// one of what a track keeps for the score, read (score/source.lua's S.clef_changes, S.ottavas,
/// S.lyrics, S.mark_offsets, S.text_pins, S.slur_shapes, S.slur_flips, S.transposition:
/// score_core/src/track.rs), by "reader:key" (key empty: the reader's own): a Lua chunk with its
/// answer; null without a host or for no such reader
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_TrackRead(track: *mut c_void, what: *const c_char) -> *const c_char {
    let what = String::from_utf8_lossy(bytes(what)).into_owned();
    with(std::ptr::null(), |s| {
        let Some(h) = host().filter(|_| !track.is_null()) else { s.error = "track: no host".into(); return std::ptr::null() };
        let (reader, which) = what.split_once(':').unwrap_or((what.as_str(), ""));
        match score_core::track::read_lua(h, score_host::Track(track), reader, which) {
            Ok(t) => give(s, t),
            Err(e) => { s.error = e; std::ptr::null() }
        }
    })
}
/// a track's notes as the score reads them (score/source.lua's S.notes: score_core/src/source.rs):
/// "return { { item, index, s, e, p, sel, spell, diff, ... }, ... }", each note's take its item's
/// (by index), its MIDI note by index; null without a host
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_SourceNotes(track: *mut c_void) -> *const c_char {
    with(std::ptr::null(), |s| {
        let Some(h) = host().filter(|_| !track.is_null()) else { s.error = "source: no host".into(); return std::ptr::null() };
        // (S.keyswitch_out: with the notation lanes on, the profile's keyswitch pitches and the editor's keyswitch notes)
        let lanes_on = h.setting_get("ScoreEditor", "notation_lanes").as_deref() != Some("0");
        let mut ks = |clip: Clip| if lanes_on { keyswitches_of(s, h, clip) } else { None };
        let notes = score_core::source::track_notes(h, score_host::Track(track), &mut ks);
        let t = score_core::source::notes_lua(&notes);
        give(s, t)
    })
}
/// a clip's notation events as S.ccs reads them (its view's: notation, not muted, controllers),
/// and whether its instrument has no MIDI profile (None, or one not found): its markings unplayed
fn lane_view(s: &mut State, h: &dyn Host, clip: Clip, lanes: &[i64]) -> (Vec<score_core::source::ViewEv>, bool) {
    let ctx = ctx_of(s, h, clip.0);
    let none = ctx.rendering == score_core::link::Rendering::Nothing;
    let v = s.views.get(h, clip, lanes, &ctx, true);
    let diff = lanes::differing_in(h, clip, v);
    let events = v.events.iter().enumerate()
        .filter(|(_, e)| e.notation && !e.muted && e.chanmsg == 0xB0)
        .map(|(i, e)| score_core::source::ViewEv { index: i, ppq: e.ppq, chan: e.chan, cc: e.msg2, v: e.msg3, shape: e.shape, differs: diff[i] })
        .collect();
    (events, none)
}
/// a clip's keyswitch notes the score leaves out (S.keyswitch_out), with the notation lanes on:
/// its profile's keyswitch pitches and the editor's keyswitch notes
fn keyswitches_of(s: &mut State, h: &dyn Host, clip: Clip) -> Option<score_core::source::Keyswitches> {
    let pitches: HashSet<i64> = score_core::link::keyswitch_pitches(&ctx_of(s, h, clip.0).rendering).into_iter().collect();
    let notes = score_core::keyswitch::written(h, clip);
    (!pitches.is_empty() || !notes.is_empty()).then_some(score_core::source::Keyswitches { pitches, notes })
}
/// whether the notation lanes are on (LN.enabled: the default); off, the MIDI is read as it is,
/// whatever the profiles
fn lanes_on(h: &dyn Host) -> bool { h.setting_get("ScoreEditor", "notation_lanes").as_deref() != Some("0") }
/// what reading a track needs of the core's own state (score_core's input::Reads): the notation
/// lanes' views and the keyswitches, as ScoreCore_LanesView and ScoreCore_SourceNotes have them
struct CoreReads<'a> { s: &'a mut State, h: Dyn, lanes_on: bool }
impl score_core::input::Reads for CoreReads<'_> {
    fn lanes_on(&self) -> bool { self.lanes_on }
    fn keyswitches(&mut self, clip: Clip) -> Option<score_core::source::Keyswitches> {
        if self.lanes_on { keyswitches_of(self.s, self.h, clip) } else { None }
    }
    fn view(&mut self, clip: Clip, lanes: &[i64]) -> (Vec<score_core::source::ViewEv>, bool) { lane_view(self.s, self.h, clip, lanes) }
    fn kit(&mut self, t: score_host::Track) -> Option<Vec<u8>> {
        let (factory, user) = self.s.profile_dirs.clone()?;
        let profiles = self.s.profiles.get_or_insert_with(|| score_core::link::Profiles::read(&factory, &user));
        let name = self.h.track_get(t, "ScoreEditor.midi_profile")?;
        score_core::drums::kit_of(&profiles.find(&name)?.0)
    }
}
/// one staff's input as the score reads it (score/source.lua's S.collect, its body for one track:
/// score_core/src/input.rs). `hand`: empty, or a keyboard's name, a newline, and its hands'
/// tracks' indexes in the project ("Piano\n3,4"). A Lua chunk; null without a host, or where the
/// Lua's fails
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_SourceInput(track: *const c_void, hand: *const c_char) -> *const c_char {
    let track = track as *mut c_void;
    let hand = String::from_utf8_lossy(bytes(hand)).into_owned();
    with(std::ptr::null(), |s| {
        let Some(h) = host().filter(|_| !track.is_null()) else { s.error = "input: no host".into(); return std::ptr::null() };
        let hand = match hand.split_once('\n') {
            None => None,
            Some((name, list)) => {
                let tracks: Option<Vec<score_host::Track>> =
                    list.split(',').filter(|x| !x.is_empty()).map(|x| x.trim().parse::<i32>().ok().and_then(|i| h.track_at(i))).collect();
                let Some(tracks) = tracks else { s.error = format!("input: no such hands {list:?}"); return std::ptr::null() };
                Some(score_core::input::Hand { name: name.to_string(), tracks })
            }
        };
        match read_track(s, h, score_host::Track(track), hand.as_ref()) {
            Ok((i, token)) => { let t = score_core::input::input_lua(&i, token); give(s, t) }
            Err(e) => { s.error = e; std::ptr::null() }
        }
    })
}
/// a track read, and its token: kept, the track's last reading only, for the rebuild to take as it is
fn read_track(s: &mut State, h: Dyn, track: score_host::Track, hand: Option<&score_core::input::Hand>) -> Result<(score_core::input::TrackInput, u32), String> {
    let lanes_on = lanes_on(h);
    let i = score_core::input::track_input(h, &mut CoreReads { s: &mut *s, h, lanes_on }, track, hand)?;
    s.next_token = s.next_token.wrapping_add(1).max(1) & 0x7fff_ffff;
    let token = s.next_token.max(1);
    s.readings.retain(|_, r| r.track != track.0 as usize);
    s.taken.remove(&(track.0 as usize));
    let guid = |k: usize| h.track_guid(if k == 0 { track } else { hand?.tracks.get(k - 1).copied()? });
    let diffs = i.diffs.iter().filter_map(|&(k, cc, t)| Some((guid(k)?, cc, t as f64))).collect();
    s.default_clefs.insert(track.0 as usize, i.default_clef.clone());
    s.readings.insert(token, Reading { track: track.0 as usize, lua: i.lua.clone(), diffs, no_profile: i.no_profile });
    Ok((i, token))
}
/// what a writer of a track's score data would write (score/source.lua's set_lyric,
/// set_mark_offset, set_ottava, set_clef_change, set_text_pin, set_slur_shape, toggle_slur_flip,
/// set_transposition: score_core/src/writes.rs), by JSON ({"op": ..., its arguments; strings as
/// hex; "hands": a keyboard's hands' track indexes}): a Lua chunk with the writes, which the Lua
/// makes; null without a host, or where the Lua's fails
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_TrackWrite(track: *const c_void, json: *const c_char) -> *const c_char {
    let track = track as *mut c_void;
    let json = bytes(json).to_vec();
    with(std::ptr::null(), |s| {
        let Some(h) = host().filter(|_| !track.is_null()) else { s.error = "writes: no host".into(); return std::ptr::null() };
        let op: serde_json::Value = match serde_json::from_slice(&json) {
            Ok(v) => v,
            Err(e) => { s.error = format!("writes: {e}"); return std::ptr::null() }
        };
        let hands: Option<Vec<score_host::Track>> = op.get("hands").and_then(|v| v.as_array()).map(|a| a.iter()
            .map(|x| x.as_i64().and_then(|i| h.track_at(i as i32))).collect()).unwrap_or(Some(Vec::new()));
        let Some(hands) = hands else { s.error = "writes: no such hands".into(); return std::ptr::null() };
        match score_core::writes::plan(h, score_host::Track(track), &op, &hands) {
            Ok(p) => { let t = score_core::writes::plan_lua(&p); give(s, t) }
            Err(e) => { s.error = e; std::ptr::null() }
        }
    })
}
/// the score's measures or tempo markings (score_core/src/tempo.rs), by "measures:<end tick>" or
/// "tempo_marks:<last tick>": a Lua chunk; null without a host, or where they can't be read. For
/// the tests: a rebuild reads them itself (the script no longer asks for them)
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_SourceTempo(what: *const c_char) -> *const c_char {
    let what = String::from_utf8_lossy(bytes(what)).into_owned();
    with(std::ptr::null(), |s| {
        let Some(h) = host() else { s.error = "tempo: no host".into(); return std::ptr::null() };
        let (reader, tick) = what.split_once(':').unwrap_or((what.as_str(), ""));
        let Ok(tick) = tick.trim().parse::<f64>() else { s.error = format!("tempo: no tick in {what:?}"); return std::ptr::null() };
        let r = match reader {
            "measures" => score_core::tempo::measures(h, tick).map(|m| score_core::tempo::measures_lua(&m)),
            "tempo_marks" => score_core::tempo::tempo_marks(h, tick).map(|m| score_core::tempo::marks_lua(&m)),
            _ => Err(format!("tempo: no reader {reader:?}")),
        };
        match r {
            Ok(t) => give(s, t),
            Err(e) => { s.error = e; std::ptr::null() }
        }
    })
}
/// which tracks the score shows (score/source.lua's S.tracks: score_core/src/tracks.rs; what:
/// "tracks"): a Lua chunk with the tracks' indexes; null without a host, or where the host can't tell
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_SourceTracks(what: *const c_char) -> *const c_char {
    let what = String::from_utf8_lossy(bytes(what)).into_owned();
    with(std::ptr::null(), |s| {
        let Some(h) = host() else { s.error = "tracks: no host".into(); return std::ptr::null() };
        match score_core::tracks::read_lua(h, &what) {
            Ok(t) => give(s, t),
            Err(e) => { s.error = e; std::ptr::null() }
        }
    })
}
/// the score's reading planned, for the tests (score_core/src/collect.rs; JSON: { id the editor's, whose
/// focus narrows what's shown (none: no editor's) }): the tracks shown (score_core/src/shown.rs),
/// the keyboards, the profiles seeded, each track's reading key, as a Lua chunk; null without a
/// host, or where it can't tell
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_Collect(json: *const c_char) -> *const c_char {
    let json = bytes(json).to_vec();
    with(std::ptr::null(), |s| {
        let Some(h) = host() else { s.error = "collect: no host".into(); return std::ptr::null() };
        let r = serde_json::from_slice::<serde_json::Value>(&json).map_err(|e| format!("collect: {e}")).and_then(|op| {
            let id = op.get("id").and_then(serde_json::Value::as_f64).map(|v| v as c_int);
            let shown = score_core::shown::shown(h, id.map(|id| s.editors.entry(id).or_default()))?;
            let ts: Vec<score_host::Track> = shown.iter().map(|e| e.1).collect();
            let asks = plan_asks(s);
            // (the profiles counted, notation lanes or not: a drum set's kit is its profile's)
            let p = score_core::collect::plan(h, &ts, s.profiles_given, &asks)?;
            Ok(score_core::collect::plan_lua(&p, &shown))
        });
        match r {
            Ok(t) => give(s, t),
            Err(e) => { s.error = e; std::ptr::null() }
        }
    })
}
/// one of what the project keeps for the score, read (score/source.lua's project readers:
/// score_core/src/project.rs), by name ("breaks", "line_gaps", "credits"...): a Lua chunk; null
/// without a host, or where the Lua's fails
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_ProjectRead(what: *const c_char) -> *const c_char {
    let what = String::from_utf8_lossy(bytes(what)).into_owned();
    with(std::ptr::null(), |s| {
        let Some(h) = host() else { s.error = "project: no host".into(); return std::ptr::null() };
        match score_core::project::read_lua(h, &what) {
            Ok(t) => give(s, t),
            Err(e) => { s.error = e; std::ptr::null() }
        }
    })
}
/// what a writer of the project's score data would write (score/source.lua's project writers:
/// score_core/src/project.rs; JSON: the op and its arguments, strings as hex): "return { { key =,
/// value = }, ... }"; null without a host, or where the Lua's fails
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_ProjectWrite(json: *const c_char) -> *const c_char {
    let json = bytes(json).to_vec();
    with(std::ptr::null(), |s| {
        let Some(h) = host() else { s.error = "project: no host".into(); return std::ptr::null() };
        let r = serde_json::from_slice::<serde_json::Value>(&json).map_err(|e| format!("project: {e}"))
            .and_then(|op| score_core::project::plan(h, &op));
        match r {
            Ok(w) => { let t = score_core::project::writes_lua(&w); give(s, t) }
            Err(e) => { s.error = e; std::ptr::null() }
        }
    })
}
/// one of what a take keeps for the score, read (score/source.lua's take readers:
/// score_core/src/take.rs), by name ("spellings", "looks", "custom_marks"...): a Lua chunk; null
/// without a host
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_TakeRead(take: *mut c_void, what: *const c_char) -> *const c_char {
    let what = String::from_utf8_lossy(bytes(what)).into_owned();
    with(std::ptr::null(), |s| {
        let Some(h) = host().filter(|_| !take.is_null()) else { s.error = "take: no host".into(); return std::ptr::null() };
        match score_core::take::read_lua(h, Clip(take), &what) {
            Ok(t) => give(s, t),
            Err(e) => { s.error = e; std::ptr::null() }
        }
    })
}
/// a track's CC events for the CCs in `wanted` ("15,16,..."), as the score reads them
/// (score/source.lua's S.ccs: score_core/src/source.rs): with the notation lanes (`list`, the
/// lanes its takes keep as ScoreCore_LanesView takes them; empty: off, the MIDI's CCs), each take's
/// view's events. "return { lanes = { [cc] = { ... } }, v2 = { ... } }", each event's take its
/// item's (by index); null without a host, or where the Lua's fails
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_SourceCcs(track: *mut c_void, list: *const c_char, wanted: *const c_char) -> *const c_char {
    let list = bytes(list).to_vec();
    let wanted: Vec<i64> = String::from_utf8_lossy(bytes(wanted)).split(',').filter_map(|x| x.trim().parse().ok()).collect();
    with(std::ptr::null(), |s| {
        let Some(h) = host().filter(|_| !track.is_null()) else { s.error = "source: no host".into(); return std::ptr::null() };
        let lanes = (!list.is_empty()).then(|| lanes::lane_set(&list));
        let mut view = |clip: Clip, lanes: &[i64]| lane_view(s, h, clip, lanes);
        match score_core::source::track_ccs(h, score_host::Track(track), &wanted, lanes.as_deref(), &mut view) {
            Ok(c) => { let t = score_core::source::ccs_lua(&c); give(s, t) }
            Err(e) => { s.error = e; std::ptr::null() }
        }
    })
}
/// a take's store made from its MIDI's lanes and written: how many events (-1: no host or no take)
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_LanesSeed(take: *mut c_void, lanes_list: *const c_char) -> c_int {
    let before = host().and_then(|h| h.change_count());
    let r = lanes_seed_body(take, lanes_list);
    wrote_take(take, before);
    r
}
unsafe fn lanes_seed_body(take: *mut c_void, lanes_list: *const c_char) -> c_int {
    let list = bytes(lanes_list);
    with(-1, |_| {
        let Some(h) = host().filter(|_| !take.is_null()) else { return -1 };
        let st = lanes::from_midi(h, Clip(take), &lanes::lane_set(list));
        if lanes::write(h, Clip(take), &st) { st.events.len() as c_int } else { -1 }
    })
}
/// a take's store written ({"lanes": [...], "events": [[cc, chan, ppq, v, shape]...]}), with its
/// MIDI's hash: 1, or 0 (ScoreCore_Error says why)
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_LanesWrite(take: *mut c_void, json: *const c_char) -> c_int {
    let before = host().and_then(|h| h.change_count());
    let r = lanes_write_body(take, json);
    wrote_take(take, before);
    r
}
unsafe fn lanes_write_body(take: *mut c_void, json: *const c_char) -> c_int {
    let json = bytes(json);
    with(0, |s| {
        let Some(h) = host().filter(|_| !take.is_null()) else { s.error = "lanes: no host".into(); return 0 };
        match lanes::store_json(json) {
            Ok(st) => lanes::write(h, Clip(take), &st) as c_int,
            Err(e) => { s.error = e; 0 }
        }
    })
}

// ---- the notes of an edit (score_core/src/notes.rs) ----

/// a take's stage written back; flags: 1 its written layer following the edit first, with what the
/// edit intends (want); 2 Push to MIDI runs (the MIDI written as the layer says, whatever the mode); 4
/// the Link mode applies (the notation lanes on: in Off and Pull a kept note's MIDI length and velocity
/// stay). How many overlapping notes were cut or dropped.
fn commit_notes(h: &dyn Host, take: Clip, mut st: notes::Stage, want: &notes::Intended, flags: c_int) -> c_int {
    if flags & 1 != 0 && st.changed { notes::update_layer(h, take, &st, want); }
    if flags & 4 != 0 && flags & 2 == 0 && !score_core::link::mode_of(h).pushes() { notes::keep_performance(&mut st); }
    notes::commit(h, take, &st) as c_int
}
// ---- the edits (score_core/src/edits.rs) ----

/// what an edit works on (edits::Env): a copy of the stages (kept when it succeeds), and what goes
/// beside them (the notation lanes' view touched and sorted, the take sorted, its events unselected,
/// its CCs written)
struct EditEnv<'a> {
    s: &'a mut State,
    stages: notes::Stages,
    h: Dyn,
    lanes: Vec<(Clip, Option<Vec<u8>>)>,
}
/// a controller's event as MIDI_InsertCC adds it (unselected, unmuted, square)
fn midi_cc(index: usize, ppq: f64, chan: i32, cc: i32, value: i32) -> score_host::Cc {
    score_host::Cc { index: index as i32, selected: false, muted: false, ppq, chanmsg: 0xB0, chan, msg2: cc, msg3: value, shape: 0, tension: 0.0 }
}
impl EditEnv<'_> {
    fn lanes_of(&self, clip: Clip) -> Option<Vec<u8>> { self.lanes.iter().find(|(c, _)| *c == clip).and_then(|(_, l)| l.clone()) }
    /// a change to the take's view (lanes on: kept until the edit ends, as the tests' ScoreCore_LanesInsert's
    /// and the others'), or None with the lanes off
    fn live_view(&mut self, clip: Clip, f: impl FnOnce(&mut lanes::Stage) -> bool) -> Option<bool> {
        let l = self.lanes_of(clip)?;
        let done = viewed(self.s, clip.0, &l, false, |v| { let done = f(v); if done { v.changed = true } done }).unwrap_or(false);
        if done { changed(self.s, clip.0) }
        Some(done)
    }
}
impl edits::Env for EditEnv<'_> {
    fn give(&mut self, clip: Clip, lanes: Option<Vec<u8>>) {
        match self.lanes.iter_mut().find(|(c, _)| *c == clip) {
            Some(e) => e.1 = lanes,
            None => self.lanes.push((clip, lanes)),
        }
    }
    fn lanes_commit(&mut self, clip: Clip) {
        if self.lanes_of(clip).is_none() { return }
        if let Some(h) = host() { self.s.views.commit(h, clip); }
    }
    fn lanes_replaced(&mut self, clip: Clip) {
        let (Some(l), Some(h)) = (self.lanes_of(clip), host()) else { return };
        let ctx = ctx_of(self.s, h, clip.0);
        self.s.views.replaced(clip, &lanes::lane_set(&l), &ctx);
    }
    fn stage(&mut self, clip: Clip) -> &mut notes::Stage {
        if !self.stages.has(clip) {
            if let Some(l) = self.lanes_of(clip) { viewed(self.s, clip.0, &l, true, |_| ()); }   // (whether its store is current, before the notes change)
        }
        self.stages.stage(self.h, clip)
    }
    fn staged(&self, clip: Clip) -> Option<&notes::Stage> { self.stages.get(clip) }
    fn sort(&mut self, clip: Clip) {
        self.stage(clip).sort();
        if let Some(l) = self.lanes_of(clip) { lanes_sort(self.s, clip.0, &l) }
        self.h.cc_sort(clip);                     // (MIDI_Sort)
    }
    fn select_all(&mut self, clip: Clip, sel: bool) {
        self.stage(clip).select_all(sel);
        self.h.select_all(clip, sel);
    }
    fn insert(&mut self, clip: Clip, sel: bool, muted: bool, s: f64, e: f64, chan: i32, pitch: i32, vel: i32, nosort: bool) {
        self.stage(clip);
        self.stages.insert(self.h, clip, sel, muted, s, e, Some(chan), pitch, Some(vel), nosort);
    }
    fn lanes_on(&self, clip: Clip) -> bool { self.lanes_of(clip).is_some() }
    fn view_lane(&mut self, clip: Clip, cc: i32, chan2: bool) -> Vec<(usize, f64, i32)> {
        let Some(l) = self.lanes_of(clip) else { return Vec::new() };
        viewed(self.s, clip.0, &l, true, |v| lanes::lane(v, cc, chan2)).unwrap_or_default()
    }
    fn shorten(&mut self, clip: Clip) -> Option<Vec<(i64, f64)>> {
        let (factory, user) = self.s.profile_dirs.clone()?;
        let name = self.h.clip_track(clip).and_then(|t| self.h.track_get(t, "ScoreEditor.midi_profile"));
        let profiles = self.s.profiles.get_or_insert_with(|| score_core::link::Profiles::read(&factory, &user));
        Some(profiles.shorten(name.as_deref()))
    }
    fn repeats(&mut self, clip: Clip) -> Vec<(i64, f64)> {
        if !self.lanes_on(clip) { return Vec::new() }
        let Some((factory, user)) = self.s.profile_dirs.clone() else { return Vec::new() };
        let name = self.h.clip_track(clip).and_then(|t| self.h.track_get(t, "ScoreEditor.midi_profile"));
        self.s.profiles.get_or_insert_with(|| score_core::link::Profiles::read(&factory, &user)).repeats(name.as_deref())
    }
    fn cc_places(&mut self, clip: Clip) -> Vec<f64> {
        match self.lanes_of(clip) {
            Some(l) => viewed(self.s, clip.0, &l, true, |v| v.events.iter().map(|e| e.ppq).collect()).unwrap_or_default(),
            None => self.h.ccs(clip).iter().map(|c| c.ppq).collect(),
        }
    }
    fn cc_move(&mut self, clip: Clip, index: usize, ppq: f64) {
        if self.live_view(clip, |v| match v.events.get_mut(index) { Some(e) => { e.ppq = ppq; true } None => false }).is_none() {
            self.h.cc_move(clip, index as i32, ppq);
        }
    }
    fn midi_ccs(&mut self, clip: Clip) -> Vec<score_host::Cc> {
        self.h.ccs(clip)
    }
    fn cc_insert(&mut self, clip: Clip, ppq: f64, chan: i32, cc: i32, value: i32) {
        let pushed = self.live_view(clip, |v| {
            let mut e = lanes::Ev { sel: false, muted: false, ppq, chanmsg: 0xB0, chan, msg2: cc, msg3: value, shape: 0,
                                    tension: Some(0.0), notation: false };
            e.notation = e.in_lanes(&v.lanes);
            v.events.push(e);
            true
        });
        if pushed.is_none() {
            self.h.cc_insert(clip, &midi_cc(0, ppq, chan, cc, value));
        }
    }
    fn cc_delete(&mut self, clip: Clip, index: usize) {
        if self.live_view(clip, |v| if index < v.events.len() { v.events.remove(index); true } else { false }).is_none() {
            self.h.cc_delete(clip, index as i32);
        }
    }
    fn cc_shape(&mut self, clip: Clip, index: usize) -> i32 {
        match self.lanes_of(clip) {
            Some(l) => viewed(self.s, clip.0, &l, false, |v| v.events.get(index).map_or(0, |e| e.shape)).unwrap_or(0),
            None => self.h.ccs(clip).get(index).map_or(0, |e| e.shape),
        }
    }
    fn cc_set_shape(&mut self, clip: Clip, index: usize, shape: i32) {
        let set = self.live_view(clip, |v| match v.events.get_mut(index) {
            Some(e) => { e.shape = shape; e.tension = Some(0.0); true }
            None => false,
        });
        if set.is_none() {
            self.h.cc_set_shape(clip, index as i32, shape, 0.0);
        }
    }
    fn notes_played(&mut self, clip: Clip) -> bool {
        // (LN.notes_played: the lanes off, or the instrument's profile says so)
        if !self.lanes_on(clip) { return true }
        match ctx_of(self.s, self.h, clip.0).rendering {
            score_core::link::Rendering::Identity => true,
            score_core::link::Rendering::Rules(r) => r.note_timing,
            score_core::link::Rendering::Nothing => false,
        }
    }
}

/// an edit (f) run on the takes given, with their notation lanes, and the tracks it may write to, in
/// the edit's stages: its writes made, through the undo; where it fails, the stages as they were
fn run_edit(s: &mut State, h: Dyn, takes: Vec<(Clip, Option<Vec<u8>>)>, tracks: &[score_host::Track],
            f: &mut score_core::desk::EditFn) -> Result<edits::Out, String> {
    let clips: Vec<Clip> = takes.iter().map(|(c, _)| *c).collect();
    let staged = score_host::Staged::new(h);
    let stages = s.stages.clone();
    let mut env = EditEnv { s: &mut *s, stages, h, lanes: takes };
    // (what the items it needs longer hid past their ends gone first)
    let r = f(&staged, &mut env).and_then(|out| edits::uncover_fits(&staged, &mut env, &clips, &out.fits).map(|_| out));
    let EditEnv { stages, .. } = env;
    let out = r?;
    s.stages = stages;
    edits::fit_items(h, &clips, &out.fits)?;            // (the items it needs longer)
    for (t, k, v) in staged.writes() {
        match t {
            score_host::Target::Clip(c) => {
                let before = h.change_count();
                h.clip_set_bytes(c, &k, &v);
                s.undo.reads.mark(h, c.0, before);
            }
            score_host::Target::Track(tr) => if tracks.contains(&tr) {
                s.undo.set_track(h, tr, k.strip_prefix("ScoreEditor.").unwrap_or(&k), &v, false);
            },
            score_host::Target::Project(sec) => { s.undo.set_project(h, &sec, &k, &v); }
        }
    }
    Ok(out)
}
/// what an editor's actions change the notes with (score_core/src/desk.rs), on this state; shown:
/// whether a score is
struct StateDesk<'a> { s: &'a mut State, h: Dyn, shown: bool }
impl StateDesk<'_> {
    /// a take's notation lanes, when they're on (LN.of)
    fn lanes(&self, take: Clip) -> Option<Vec<u8>> {
        lanes_on(self.h).then(|| self.h.clip_track(take)).flatten().map(|_| edits::tracks::lane_text())
    }
    /// the score laid out (Desk's lay)
    fn laid(&mut self, read: bool, parts: &mut score_core::frame::Parts) -> Result<bool, String> {
        if read {
            let t = std::time::Instant::now();
            let any = self.read_score(self.h)?;
            parts.took("rebuild: MIDI read", t);
            if !any { return Ok(false) }
        }
        let t = std::time::Instant::now();
        let r = rebuild(self.s, self.h)?;
        parts.took("core: rebuild", t);
        parts.add("core: model (in the core)", r.model_ms / 1000.0);
        parts.add("core: layout and pages (in the core)", r.layout_ms / 1000.0);
        Ok(true)
    }
    /// the tracks shown read (shown.rs, collect.rs: the profiles seeded, written as the editor's own
    /// bookkeeping), each only when what it's read from changed, and taken as the score's inputs; false:
    /// none to show. view: the host as it says which those are (export_views: a part's, not kept)
    fn read_score(&mut self, view: &dyn Host) -> Result<bool, String> {
        let (s, h) = (&mut *self.s, self.h);
        let shown: Vec<score_host::Track> = score_core::shown::shown(view, Some(s.editor()))?.into_iter().map(|e| e.1).collect();
        let asks = plan_asks(s);
        let plan = score_core::collect::plan(h, &shown, s.profiles_given, &asks)?;
        for (t, key, value) in &plan.writes { s.undo.set_track(h, *t, key, value, true); }
        let (mut order, mut end) = (Vec::with_capacity(shown.len()), 0);
        for (i, &t) in shown.iter().enumerate() {
            let (at, name, guid) = (t.0 as usize, name_of(t.0), h.track_guid(t));
            let same = s.taken.get(&at).filter(|k| k.key == plan.keys[i] && k.guid == guid && s.readings.contains_key(&k.token)).map(|k| (k.token, k.last));
            let there = same.is_some() && s.core.inputs().iter().any(|e| e.0 == name);
            let (token, last) = match same {
                Some(k) => k,
                None => {
                    let hand = plan.hand_of[i].map(|g| &plan.hands[g])
                        .map(|g| score_core::input::Hand { name: String::from_utf8_lossy(&g.name).into_owned(), tracks: g.tracks.clone() });
                    let (r, token) = read_track(s, h, t, hand.as_ref())?;
                    s.taken.insert(at, Taken { key: plan.keys[i].clone(), guid, token, last: r.last });
                    (token, r.last)
                }
            };
            if !there { take_reading(s, h, &name, t, token)? }   // (read again, or let go since: hidden, another score's)
            end = end.max(last);
            order.push(name);
        }
        s.core.set_order(&order);
        s.read_to = Some(end as f64);
        s.core.as_read();
        s.undo.reads.collected(h);                 // (what's read is the host's as of now)
        Ok(!shown.is_empty())
    }
}
impl score_core::desk::Desk for StateDesk<'_> {
    fn act(&mut self) -> score_core::actions::Act<'_> { act_of(self.s, self.h, self.shown) }
    fn tracks(&mut self) -> Vec<score_host::Track> {
        let all: Vec<_> = (0..self.h.track_count().unwrap_or(0)).filter_map(|i| { let t = self.h.track_at(i)?; Some((self.h.track_guid(t)?, t)) }).collect();
        self.s.core.inputs().iter().filter_map(|(_, i)| { let g = i.guid.as_ref()?; all.iter().find(|e| e.0 == *g).map(|e| e.1) }).collect()
    }
    fn take_named(&mut self, name: &str) -> Option<Clip> {
        let &(track, item) = self.s.take_names.get(name)?;
        let track = (0..self.h.track_count()?).filter_map(|i| self.h.track_at(i)).find(|t| t.0 as usize == track)?;   // (still there)
        self.h.track_items(track).into_iter().find(|e| e.0 == item).map(|e| e.1)
    }
    fn begin(&mut self) { if lanes_on(self.h) { self.s.views.begin(); self.s.undo.reads.lanes_begin() } }
    fn finish(&mut self, ok: bool, meant: Option<&HashMap<usize, notes::Intended>>) -> bool {
        let flags = if meant.is_some() { 1 } else { 2 } | if lanes_on(self.h) { 4 } else { 0 };   // (the written layer follows, or leads; the Link mode's)
        let none = notes::Intended::new();
        for (take, st) in self.s.stages.take_all() {
            if !ok { continue }
            let before = self.h.change_count();
            commit_notes(self.h, take, st, meant.and_then(|m| m.get(&(take.0 as usize))).unwrap_or(&none), flags);
            self.s.undo.reads.mark_take(self.h, take, before);
        }
        let before = self.h.change_count();
        let n = self.s.views.commit_all(self.h, ok);
        self.s.undo.reads.lanes_end(self.h, before);
        n > 0
    }
    fn edit(&mut self, takes: &[Clip], tracks: &[score_host::Track], f: &mut score_core::desk::EditFn) -> Result<edits::Out, String> {
        let takes = takes.iter().map(|&t| (t, self.lanes(t))).collect();
        run_edit(self.s, self.h, takes, tracks, f)
    }
    fn check(&mut self, take: Clip) {
        if let Some(l) = self.lanes(take) {                          // (LN.touch)
            let before = self.h.change_count();
            viewed(self.s, take.0, &l, true, |_| ());
            self.s.undo.reads.mark_take(self.h, take, before);
        }
        self.s.stages.stage(self.h, take).check = true;
    }
    fn changed(&mut self) -> Vec<Clip> { self.s.stages.changed() }
    fn picks(&mut self) -> score_core::selection::Picks<'_> { score_core::selection::Picks::new(self.h, &mut self.s.stages) }
    fn show_selection(&mut self) -> Result<(), String> {
        let names: HashMap<(usize, i32), String> = self.s.take_names.iter().map(|(n, &at)| (at, n.clone())).collect();
        let mut picked = Vec::new();
        for track in self.tracks() {
            for (item, take) in self.h.track_items(track) {
                let name = names.get(&(track.0 as usize, item));
                picked.extend(self.picks().chosen(take).into_iter().map(|i| (name.cloned(), i)));
            }
        }
        let ed = self.s.editors.entry(self.s.editor_id).or_default();
        if score_core::select_acts::show(&mut self.s.core, ed, &picked)? { redraw(self.s) }
        Ok(())
    }
    fn score_notes(&mut self, q1: f64, q2: f64) -> Vec<(Option<score_host::Track>, score_core::rubato::Expected)> {
        score_core::live::expected_of(self.h, self.s.core.inputs(), q1, q2)
    }
    fn lay_out(&mut self, tracks: &[score_host::Track]) -> Result<(), String> {
        let shown = self.tracks();
        let (hands, hand_of) = score_core::collect::keyboards(self.h, &shown);
        for (&t, &g) in shown.iter().zip(&hand_of) {
            // (a keyboard's hands read each other's markings)
            let hand = g.map(|g| score_core::input::Hand { name: String::from_utf8_lossy(&hands[g].name).into_owned(), tracks: hands[g].tracks.clone() });
            if !tracks.iter().any(|x| *x == t || hand.as_ref().is_some_and(|h| h.tracks.contains(x))) { continue }
            let guid = self.h.track_guid(t);
            let Some(key) = self.s.core.inputs().iter().find(|(_, i)| i.guid == guid).map(|e| e.0.clone()) else { continue };
            let (_, token) = read_track(self.s, self.h, t, hand.as_ref())?;
            take_reading(self.s, self.h, &key, t, token)?;
        }
        rebuild(self.s, self.h).map(|_| ())
    }
    fn sync_layers(&mut self, tracks: &[score_host::Track], open: Option<Clip>) {
        let linked = lanes_on(self.h);
        for &t in tracks { sync_track(self.s, self.h, t, open, linked); }
    }
    fn lay(&mut self, read: bool, parts: &mut score_core::frame::Parts) -> Result<bool, String> {
        // (failing there, whatever way: said in the score's place, not the frame's end)
        let r = catch_unwind(std::panic::AssertUnwindSafe(|| self.laid(read, parts))).unwrap_or_else(|_| Err("the score core failed".into()));
        self.shown = r == Ok(true);
        r
    }
    fn read_lanes(&mut self, f: &mut score_core::desk::LanesFn) -> Result<(), String> {
        let h = self.h;
        let mut lists: Vec<(Clip, Option<Vec<u8>>)> = Vec::new();
        f(h, &mut |clip, cc, chan2| {
            let k = lists.iter().position(|e| e.0 == clip).unwrap_or_else(|| { lists.push((clip, self.lanes(clip))); lists.len() - 1 });
            // (as LN.lane, then LN.get_shape: the take's view, made when first read)
            Some(viewed(self.s, clip.0, lists[k].1.as_ref()?, true, |v| {
                lanes::lane(v, cc, chan2).into_iter().map(|(i, ppq, val)| (i, ppq, val, v.events[i].shape)).collect()
            }).unwrap_or_default())
        })
    }
    fn follows_velocity(&mut self, take: Clip) -> bool {
        use score_core::link::Rendering;
        if lanes_on(self.h) {
            match ctx_of(self.s, self.h, take.0).rendering {
                Rendering::Nothing => return false,
                Rendering::Rules(r) => return r.dyn_velocity,
                Rendering::Identity => {}
            }
        }
        true
    }
    fn lanes_on(&mut self) -> bool { lanes_on(self.h) }
    fn settle(&mut self, take: Clip, spans: &[(f64, f64)], to_midi: bool) -> usize {
        let Some(l) = self.lanes(take) else { return 0 };
        let before = self.h.change_count();
        let ctx = ctx_of(self.s, self.h, take.0);
        let how = if to_midi { lanes::Settle::Push } else { lanes::Settle::Pull };
        let n = self.s.views.settle(self.h, take, &lanes::lane_set(&l), &ctx, spans, how);
        self.s.undo.reads.mark_take(self.h, take, before);
        n
    }
    fn render_again(&mut self, take: Clip) {
        let Some(l) = self.lanes(take) else { return };
        let before = self.h.change_count();
        viewed(self.s, take.0, &l, true, |v| v.changed = true);
        self.s.undo.reads.mark_take(self.h, take, before);
    }
    fn line_room(&mut self, k: usize) -> Result<f64, String> { let h = self.h; self.s.line_room(h, k) }
    fn default_clef(&mut self, track: score_host::Track) -> Option<String> { self.s.default_clefs.get(&(track.0 as usize)).cloned() }
    fn profiles(&mut self) -> &score_core::link::Profiles {
        let (factory, user) = self.s.profile_dirs.clone().unwrap_or_default();
        self.s.profiles.get_or_insert_with(|| score_core::link::Profiles::read(&factory, &user))
    }
    fn profile_dirs(&mut self) -> (String, String) {
        let (factory, user) = self.s.profile_dirs.clone().unwrap_or_default();
        (factory.to_string_lossy().into_owned(), user.to_string_lossy().into_owned())
    }
    fn profiles_changed(&mut self) { self.s.profiles = None; self.s.profiles_given = self.s.profiles_given.wrapping_add(1); }
    fn dialog(&mut self, op: &serde_json::Value) -> Result<serde_json::Value, String> {
        let s = &mut *self.s;
        let ed = s.editors.entry(s.editor_id).or_default();
        if s.mock { ed.dialog_call(op, &MockFonts) } else { ed.dialog_call(op, &s.fonts) }
    }
    fn ribbon(&mut self, op: &serde_json::Value) -> Result<serde_json::Value, String> { ribbon(self.s, op) }
    fn skip(&mut self, i: usize) {
        let s = &mut *self.s;
        query::flag_marks(&mut s.core.layout, &|k, _| k + 1 == i, query::Flag::Skip);
        s.core.layout.skipped = i > 0;            // (its prims flagged: its parts not taken again)
        redraw(s)
    }
    fn export(&mut self, path: &str, fmt: &str) -> Result<Vec<String>, String> {
        // (the MIDI lanes are the screen's only: the pages laid out without them, then with them again)
        let lanes = std::mem::take(&mut self.s.core.lopts.lanes);
        if !lanes.is_empty() { self.s.core.rebuild(None); }
        let fonts: &dyn render::Fonts = if self.s.mock { &MockFonts } else { &self.s.fonts };
        let out = match self.s.core.pages.as_ref() {
            // (a video: its drawing list (its pages, then each line alone), and beside it its timeline, by the project's tempo)
            Some(pages) if fmt == "video" => score_core::export::write(&self.s.core.layout, pages, fonts, path, "video").and_then(|files| {
                let tl = score_core::video::of_host(self.h, &self.s.core.layout, pages).ok_or("no bars to play")?;
                std::fs::write(score_core::export::timeline_file(path), tl.value().to_string()).map_err(|e| format!("{path}: {e}"))?;
                Ok(files)
            }),
            Some(pages) => score_core::export::write(&self.s.core.layout, pages, fonts, path, fmt),
            None => Err("no pages".into()),
        };
        if !lanes.is_empty() {
            self.s.core.lopts.lanes = lanes;
            self.s.core.rebuild(None);
            self.s.lines = vec![None; self.s.core.pages.as_ref().map_or(0, |p| p.systems.len())];
        }
        out
    }
    fn export_views(&mut self, views: &[(score_core::project::Writes, String)], fmt: &str) -> Vec<Result<Vec<String>, String>> {
        let h = self.h;
        // (the editor as it is, its selection and what it's focused on: given back after)
        let was = self.s.editor().clone();
        let ed = self.s.editor();
        ed.set_focus(None);
        ed.drag = None;
        let out = views.iter().map(|(set, path)| {
            let view = score_host::Staged::new(h);
            for (k, v) in set { view.project_set_bytes(score_core::editor::SECTION, k, v); }
            catch_unwind(std::panic::AssertUnwindSafe(|| {
                if !self.read_score(&view)? { return Err("no instrument".into()) }
                rebuild(self.s, &view)?;
                if fmt == "musicxml" { score_core::export::write_musicxml(&act_of(self.s, &view, true), path) } else { self.export(path, fmt) }
            })).unwrap_or_else(|_| Err("the score core failed".into()))
        }).collect();
        *self.s.editor() = was;
        let back = self.lay(true, &mut score_core::frame::Parts::new(false));
        if back != Ok(true) || self.show_selection().is_err() { self.s.editor().frame.edited() }
        out
    }
}
/// what an action is done on: the host, the undo, the editor last named, the score laid out now
fn act_of<'a>(s: &'a mut State, h: &'a dyn Host, shown: bool) -> score_core::actions::Act<'a> {
    score_core::actions::Act {
        h, undo: &mut s.undo, live: &mut s.live, ed: s.editors.entry(s.editor_id).or_default(),
        lay: &s.core.layout, staves: &s.core.staves, pages: s.core.pages.as_ref(), ids: s.core.staff_ids(), shown,
    }
}
/// a track's takes' written layers in step with their MIDI (S.sync_layers, ported: score_core's
/// sync.rs); open: the take open in the MIDI editor (null: none), left until it closes; linked 1:
/// the Link mode applies. How many takes' layers were written.
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_SyncLayers(track: *mut c_void, open: *mut c_void, linked: c_int) -> c_int {
    with(0, |s| match host().filter(|_| !track.is_null()) {
        Some(h) => sync_track(s, h, score_host::Track(track), (!open.is_null()).then_some(Clip(open)), linked != 0) as c_int,
        None => 0,
    })
}
/// ...the track, and every take of it, read again when some were written
fn sync_track(s: &mut State, h: &dyn Host, track: score_host::Track, open: Option<Clip>, linked: bool) -> usize {
    let before = h.change_count();
    // (linked: the notation lanes on, the Link mode applies: in Pull and Bidirectional the MIDI's
    // lengths and velocities are taken in)
    let pull = linked && score_core::link::mode_of(h).pulls();
    // (the track's keyswitch pitches: its notes there aren't the score's)
    let ks = if linked { score_core::link::keyswitch_pitches(&track_rendering(s, h, track)) } else { Vec::new() };
    let n = s.sync.track_linked(h, track, open, pull, &|_| ks.clone());
    if n > 0 { s.undo.reads.mark_track_takes(h, track, before) }
    n
}
unsafe fn bytes<'a>(p: *const c_char) -> &'a [u8] { if p.is_null() { &[] } else { CStr::from_ptr(p).to_bytes() } }
/// bytes handed out (valid until the next string; they hold no NUL: the writer escapes it)
fn give_bytes(s: &mut State, b: Vec<u8>) -> *const c_char {
    s.out = CString::new(b.into_iter().filter(|&c| c != 0).collect::<Vec<u8>>()).unwrap_or_default();
    s.out.as_ptr()
}

/// a profile file's text read: "return { name = ..., rules = { ... } }" or "return { error = ... }"
/// (P.from_json's profile, or why not)
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_ProfileFromJson(text: *const c_char) -> *const c_char {
    let text = bytes(text);
    with(std::ptr::null(), |s| { let t = profiles::from_json_lua(text); give(s, t) })
}
/// a profile ({ name, rules } as JSON) as its file is written (P.to_json's text); null when that
/// isn't JSON
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_ProfileToJson(json: *const c_char) -> *const c_char {
    let json = bytes(json);
    with(std::ptr::null(), |s| match profiles::decode(json) {
        Ok(Some(v)) => give_bytes(s, profiles::to_json(&v)),
        Ok(None) => { s.error = "profile: no profile".into(); std::ptr::null() }
        Err(e) => { s.error = format!("profile: {}", String::from_utf8_lossy(&e)); std::ptr::null() }
    })
}

/// the profiles' files (tests/score_profiles.lua's P.list, P.exists, P.save, P.create, P.duplicate,
/// P.rename, P.delete: score_core/src/profile_files.rs): JSON in ({ op, factory, user, ... }), a
/// Lua chunk out; null when it isn't asked right (ScoreCore_Error says why). A write reads the
/// profiles again for the lanes.
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_ProfileFiles(json: *const c_char) -> *const c_char {
    let json = bytes(json);
    with(std::ptr::null(), |s| match score_core::profile_files::op_lua(json) {
        Ok((t, wrote)) => {
            if wrote { s.profiles = None; }
            give(s, t)
        }
        Err(e) => { s.error = e; std::ptr::null() }
    })
}

// ---- the banner and the dialogs in the view (score_core/src/dialogs.rs) ----

/// the banner, a dialog, or where a press in a field puts its caret (JSON: op = "banner",
/// "dialog" or "caret_at" and score_core::dialogs' fields): a Lua chunk returning its answer;
/// text measured as the view draws it
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_Dialogs(json: *const c_char) -> *const c_char {
    let json = text(json);
    with(std::ptr::null(), |s| {
        let r = serde_json::from_str::<serde_json::Value>(json).map_err(|e| format!("dialogs: {e}")).and_then(|v| {
            if s.mock { score_core::dialogs::run_lua(&v, &MockFonts) } else { score_core::dialogs::run_lua(&v, &s.fonts) }
        });
        match r {
            Ok(t) => give(s, t),
            Err(e) => { s.error = e; std::ptr::null() }
        }
    })
}

// ---- the note palette (score_core/src/palette.rs) ----

// ---- the editor's state (score_core/src/editor.rs) ----

/// a field of editor `id`'s state set by the script (kind 0 none, 1 the number value, 2 a boolean:
/// value 0 false, else true): 1, 2 when a boolean was given none (kept as false), 0 when it has no
/// such field or the value isn't of its kind (ScoreCore_Error says). name "": a new editor's state
/// (the script starting), with the user's saved settings, its id given. Either way the editor the
/// keys go to
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_EditorSet(name: *const c_char, value: f64, kind: c_int, id: c_int) -> c_int {
    let name = String::from_utf8_lossy(bytes(name)).into_owned();
    with(0, |s| {
        if name.is_empty() { return new_editor(s) }
        s.editor_id = id;
        use score_core::editor::Field;
        let v = match kind { 1 => Field::Num(value), 2 => Field::Bool(value != 0.0), _ => Field::Nil };
        let e = s.editor();
        let was = e.get(&name);
        let r = e.set(&name, v);
        if e.get(&name) != was { e.frame.redraw() }        // (what the core changes itself moves the version)
        match r {
            Ok(()) if v == Field::Nil && matches!(e.get(&name), Some(Field::Bool(_))) => 2,
            Ok(()) => 1,
            Err(e) => { s.error = e; 0 }
        }
    })
}
/// a new editor's state, with the user's saved settings: its id
fn new_editor(s: &mut State) -> c_int {
    let id = s.editors.keys().max().copied().unwrap_or(0).max(s.editor_id) + 1;
    s.editors.insert(id, host().map(|h| score_core::editor::Editor::load(h)).unwrap_or_default());
    s.editor_id = id;
    id
}
/// how many times the core changed editor `id`'s state (the script reads it again when it moved;
/// asked once a frame: a notice whose time is past let go first); the editor the keys go to from now
#[no_mangle]
pub extern "C" fn ScoreCore_EditorVersion(id: c_int) -> c_int {
    let now = host().and_then(|h| h.now());           // (a notice's time past: let go, messages.rs)
    with(0, |s| { s.editor_id = id; let e = s.editor(); e.expire(now); e.version as c_int })
}
/// the state of the editor last named, as a Lua chunk returning { field = value } (a field with
/// none left out)
#[no_mangle]
pub extern "C" fn ScoreCore_EditorState() -> *const c_char {
    with(std::ptr::null(), |s| { let t = s.editor().lua(); give(s, t) })
}

/// the bar selection of an editor (score_core/src/sel_bars.rs; JSON: id the editor's, op: range,
/// select, set, bars, clear, move, check, and its facts), on the score laid out now: a Lua chunk
/// returning { range = { s1, s2, m1, m2, t1, t2 }, show, check } (sel_bars.rs's passage_call), nil
/// when it can't be (ScoreCore_Error says)
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_EditorBars(json: *const c_char) -> *const c_char {
    call(json, "passage", |s, op| s.editors.entry(s.editor_id).or_default().passage_call(&s.core.layout, op))
}

/// the marking an editor has selected (score_core/src/sel_mark.rs; JSON: id the editor's, op: set
/// (i its place among the layout's marks, none: none), moved (tick)), on the
/// score laid out now: a Lua chunk returning { i } (none selected: {}), nil when it can't be
/// (ScoreCore_Error says)
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_EditorMark(json: *const c_char) -> *const c_char {
    call(json, "mark", |s, op| s.editors.entry(s.editor_id).or_default().mark_call(&s.core.layout, op))
}

/// the dialog in an editor's view (score_core/src/view_dialog.rs; JSON: id the editor's, op: open,
/// close, key, paste, fill, mouse, and its facts): a Lua chunk returning { act, values, copied }, or, OK
/// pressed, { done }: the answer of the act it was opened for (asks.rs), nil when it can't be
/// (ScoreCore_Error says); text measured as the view draws it
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_EditorDialog(json: *const c_char) -> *const c_char {
    call(json, "dialog", |s, op| score_core::asks::dialog(&mut desk(s)?, op))
}

/// what an editor says to the user (score_core/src/messages.rs; JSON: id the editor's, op: say,
/// answer, notice, clear_notice, message): a Lua chunk returning { done } (a question's yes: the answer of
/// the act it was for, asks.rs), nil when it can't be (ScoreCore_Error says)
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_EditorSay(json: *const c_char) -> *const c_char {
    call(json, "say", |s, op| say(s, op))
}

/// an action of an editor's, done whole (score_core/src/actions.rs; JSON: id the editor's, act its
/// name, its facts, shown: whether a score is; held: the left button is down): the project's data written,
/// the undo step made, the notice said, what it asks first put to the user (asks.rs); a Lua chunk returning
/// { edited } (the score to be read again), nil when it can't be (ScoreCore_Error says)
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_EditorAct(json: *const c_char) -> *const c_char {
    call(json, "act", |s, op| {
        let shown = op["shown"] == true;
        score_core::asks::act(&mut StateDesk { shown, ..desk(s)? }, op)
    })
}


/// a frame of an editor (score_core/src/frame.rs; JSON: id the editor's, op open, begin, end, look, edited, close,
/// and what it needs of the window and the mouse; multirest: the tests'): the project looked at, the score
/// read and laid out again when it changed, what a frame steps, the window's place saved. A Lua chunk
/// returning { laid, draw, parts }: the score laid out again (its tables: ScoreCore_Layout, ScoreCore_Pages)
/// or none any more (false), something new to draw; nil when it can't be (ScoreCore_Error says)
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_EditorFrame(json: *const c_char) -> *const c_char {
    call(json, "frame", |s, op| {
        s.multirest = op["multirest"] == true;
        score_core::frame::run(&mut desk(s)?, op)
    })
}

/// the tests': the mouse's press in an editor, a step at a time (ScoreCore_EditorMouse does them all;
/// score_core/src/press_view.rs; JSON: id the editor's, op: press,
/// end, set; drag, lift, crossed: lifts.rs; release: drops.rs; layout, for those: a score is
/// shown; mx, my, view for drag and release: under.rs): a Lua chunk returning drag's answer ({ moved, act,
/// edited, live, target }: the score to be read again, or laid out again as dragged), crossed's { edited } (a beam
/// dragged past its notes has turned their stems), release's ({ undrag, act, edited }: what was dragged
/// done with), else {}; nil when it can't be (ScoreCore_Error says)
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_EditorPress(json: *const c_char) -> *const c_char {
    let json = text(json);
    with(std::ptr::null(), |s| {
        let r = (|| -> Result<String, String> {
            let op: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("press: {e}"))?;
            s.editor_id = op.get("id").and_then(serde_json::Value::as_f64).ok_or("press: no editor")? as c_int;
            let name = op.get("op").and_then(serde_json::Value::as_str).unwrap_or("");
            if matches!(name, "drag" | "lift" | "crossed" | "release") {
                let h = host().ok_or("press: no host")?;
                let shown = op.get("layout").and_then(serde_json::Value::as_bool).unwrap_or(false);
                let mut desk = StateDesk { s: &mut *s, h, shown };
                use score_core::{frame, lifts, profiles::Value as V};
                let v = match name {
                    "lift" => { lifts::start(&mut desk, &op)?; V::Object(Default::default()) }
                    "crossed" => V::Object([(b"edited".to_vec(), V::Bool(lifts::crossed(&mut desk, &op)))].into_iter().collect()),
                    _ => frame::press(&mut desk, name, &op)?,
                };
                let mut out = String::from("return ");
                score_core::profiles::lua(&v, &mut out);
                return Ok(out)
            }
            s.editors.entry(s.editor_id).or_default().press_call(&s.core.layout, &s.core.staves, &op)
        })();
        match r {
            Ok(t) => give(s, t),
            Err(e) => { s.error = e; std::ptr::null() }
        }
    })
}

/// what an editor says (messages.rs's ops), its message answered (asks.rs)
fn say(s: &mut State, op: &serde_json::Value) -> Result<serde_json::Value, String> {
    if op["op"] == "answer" { return score_core::asks::said(&mut desk(s)?, op["yes"] == true, op["held"] == true) }
    s.editor().say_call(op)
}

/// what the window shows over and around the pages at a frame (above.rs: op its facts)
fn overlays(s: &mut State, op: &serde_json::Value) -> Result<serde_json::Value, String> {
    let h = host().ok_or("overlays: no host")?;
    let given = if op["how"] == "lines" { Default::default() } else {
        let shown = op["view"]["layout"] == true;
        let tables = if s.editor().setup.is_some() {
            score_core::setup_acts::tables(&mut StateDesk { s: &mut *s, h, shown }, op)?
        } else if s.editor().export.is_some() {
            score_core::export_panel::tables(&mut StateDesk { s: &mut *s, h, shown }, op)?
        } else if s.editor().shortcuts.is_some() {
            score_core::shortcuts_panel::tables(&mut StateDesk { s: &mut *s, h, shown }, op)?
        } else if s.editor().settings.is_some() {
            score_core::settings_panel::tables(&mut StateDesk { s: &mut *s, h, shown }, op)?
        } else { vec![] };
        score_core::above::Given { tables, ribbon: ribbon_state(s, op, false) }
    };
    let ed = s.editors.entry(s.editor_id).or_default();
    let fonts: &dyn score_core::render::Fonts = if s.mock { &MockFonts } else { &s.fonts };
    score_core::above::run(op, ed, h, &s.core.layout, &s.core.staves, s.core.pages.as_ref(), fonts, given)
}

/// the ribbon's state in an editor's window (op: view the window, mx, my the mouse in it, given: what only the
/// script knows of its items; press: every tab's items): score_core/src/ribbon_view.rs's frame, with the items'
/// state (tab_menus.rs's) and the warning put in: the instruments with markings and no MIDI profile, unless a
/// message stands in the score's place
fn ribbon_state(s: &mut State, op: &serde_json::Value, press: bool) -> serde_json::Value {
    let mut state = score_core::ribbon_view::frame(op, if s.mock { &MockFonts } else { &s.fonts });
    if let Some(v) = update::running() { state["row"]["version"] = v.into() }
    let Some(h) = host() else { return state };
    let shown = op["view"]["layout"] == true;
    score_core::tab_menus::fill(&mut StateDesk { s: &mut *s, h, shown }, &mut state, &op["given"], press);
    if s.editor().message.is_none() {
        if let Some(w) = s.core.unplayed_warning(score_core::link::mode_of(h)) { state["row"]["warn"] = w.into() }
    }
    state
}

/// a call of the ribbon's (ribbon_view.rs's ribbon_call: click, tab, frame), the items' state worked out
fn ribbon(s: &mut State, op: &serde_json::Value) -> Result<serde_json::Value, String> {
    let state = ribbon_state(s, op, op["op"] == "click");
    let h = host();
    let ed = s.editors.entry(s.editor_id).or_default();
    let fonts: &dyn score_core::render::Fonts = if s.mock { &MockFonts } else { &s.fonts };
    ed.ribbon_call(op, &state, h, fonts)
}

/// the ribbon toolbar in an editor (score_core/src/ribbon_view.rs; JSON: id the editor's, op:
/// tab, and the tests' frame; ribbon_state's): a Lua chunk returning its answer, nil when it can't be
/// (ScoreCore_Error says); a tab shown saved as the user's. Its drawing: ScoreCore_Overlays, a press on it:
/// ScoreCore_EditorMouse
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_EditorRibbon(json: *const c_char) -> *const c_char {
    call(json, "ribbon", |s, op| ribbon(s, op))
}

/// the radial note menu open in an editor (score_core/src/radial_view.rs; JSON: id the editor's, op:
/// close, mouse, draw, menu; ScoreCore_EditorAct's note_radial opens it): a Lua chunk returning mouse's
/// { act, pick }, draw's { draw, need }, menu's { pages }, nil when it can't be (ScoreCore_Error says)
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_EditorRadial(json: *const c_char) -> *const c_char {
    call(json, "radial", |s, op| s.editor().radial_call(op))
}

/// the other selections in an editor (score_core/src/sel_other.rs; JSON: id the editor's, op:
/// marks, break, barline, dyn_span, anchor, pressed, deselect): a Lua chunk returning {}, nil when it
/// can't be (ScoreCore_Error says)
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_EditorSel(json: *const c_char) -> *const c_char {
    call(json, "sel", |s, op| s.editors.entry(s.editor_id).or_default().sel_call(&s.core.layout, op))
}

/// recorded rubato as an editor shows it (score_core/src/rubato_view.rs; JSON: id the editor's, op:
/// keep, again, drop, banner): a Lua chunk returning { q1, q2 } (again), { banner } (banner), nil
/// when it can't be (ScoreCore_Error says)
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_EditorRubato(json: *const c_char) -> *const c_char {
    call(json, "rubato", |s, op| s.editor().rubato_call(op))
}

/// Instrument Setup and MIDI Setup in an editor (score_core/src/setup_acts.rs and setup_view.rs;
/// JSON: id the editor's, shown: whether a score is, op: open, close, key, mouse): a Lua chunk
/// returning { act, which, row, col, id }, nil when it can't be (ScoreCore_Error says)
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_EditorSetup(json: *const c_char) -> *const c_char {
    call(json, "setup", |s, op| score_core::setup_acts::call(&mut desk(s)?, op))
}

// ---- what the editor keeps of the host's data (score_core/src/reads.rs) ----

/// a take one of the core's writers wrote to (`before`: the change count before it): it and its
/// track read again
fn wrote_take(take: *mut c_void, before: Option<i64>) {
    if take.is_null() { return }
    with((), |s| if let Some(h) = host() { s.undo.reads.mark_take(h, Clip(take), before) });
}
/// what the editor keeps of the host's data (reads.rs), for the tests: "collected" (everything read as of now), "wrote" (obj
/// a take or a track the Lua wrote to, n the change count before the write). -1: no host
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_Reads(op: *const c_char, obj: *mut c_void, n: c_int) -> c_int {
    let op = String::from_utf8_lossy(bytes(op)).into_owned();
    with(-1, |s| {
        let Some(h) = host() else { s.error = "reads: no host".into(); return -1 };
        match op.as_str() {
            "collected" => { s.undo.reads.collected(h); 1 }
            "wrote" => { if !obj.is_null() { s.undo.reads.mark(h, obj, Some(n as i64)) } 1 }
            _ => { s.error = format!("reads: no op {op:?}"); -1 }
        }
    })
}
/// a take's Score Editor data as the editor keeps it, as one text (each value as <length>:<bytes>);
/// null without a host or take
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_TakeData(take: *mut c_void) -> *const c_char {
    with(std::ptr::null(), |s| {
        let Some(h) = host().filter(|_| !take.is_null()) else { s.error = "reads: no host or take".into(); return std::ptr::null() };
        let t = s.undo.reads.take_text(h, Clip(take));
        give(s, String::from_utf8_lossy(&t).into_owned())
    })
}
// ---- the editor's undo (score_core/src/undo.rs) ----

/// the editor's undo, for the tests' own edits (tests/score_undo.lua): "start" (the layout's
/// mirror read, its steps from now on), "begin", "end" (name, flags), "point" (name, flags: REAPER's
/// Undo_OnStateChangeEx), "flush" (the layout's own step closed), "poll" (the mirror copied back
/// after an undo or redo: 1 it was), "mirror", "touch"
/// (flags: what the step open touched besides), "touched" and "depth" (answered). -1: failed
/// (ScoreCore_Error)
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_Undo(op: *const c_char, name: *const c_char, flags: c_int) -> c_int {
    let op = String::from_utf8_lossy(bytes(op)).into_owned();
    let name = String::from_utf8_lossy(bytes(name)).into_owned();
    with(-1, |s| {
        let Some(h) = host() else { s.error = "undo: no host".into(); return -1 };
        let u = &mut s.undo;
        match op.as_str() {
            "start" => match u.start(h) {
                Ok(()) => 1,
                Err(e) => { s.error = e; -1 }
            },
            "begin" => { u.begin(h); 1 }
            "end" => { u.end(h, &mut s.live, &name, flags); 1 }
            "point" => { u.point(h, &mut s.live, &name, flags); 1 }
            "flush" => { u.flush(h, &mut s.live); 1 }
            "poll" => u.poll(h) as c_int,
            "mirror" => { u.mirror(h); 1 }
            "touch" => { u.touch(flags); u.touched() }
            "touched" => u.touched(),
            "depth" => u.depth() as c_int,
            _ => { s.error = format!("undo: no op {op:?}"); -1 }
        }
    })
}
/// a value the project keeps, written where the undo sees it (the tests': a layout setting's change is a step's, mirrored). 1 written, 0 not, -1 no host
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_UndoProject(section: *const c_char, key: *const c_char, value: *const c_char) -> c_int {
    let (section, key, value) = (String::from_utf8_lossy(bytes(section)).into_owned(), String::from_utf8_lossy(bytes(key)).into_owned(), bytes(value).to_vec());
    with(-1, |s| {
        let Some(h) = host() else { s.error = "undo: no host".into(); return -1 };
        s.undo.set_project(h, &section, &key, &value) as c_int
    })
}
/// a track's Score Editor data written where the undo sees it (the tests'; key past "P_EXT:ScoreEditor."; quiet 1: the editor's bookkeeping,
/// no step of its own). 1 written, 0 not, -1 no host
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_UndoTrack(track: *mut c_void, key: *const c_char, value: *const c_char, quiet: c_int) -> c_int {
    let (key, value) = (String::from_utf8_lossy(bytes(key)).into_owned(), bytes(value).to_vec());
    with(-1, |s| {
        let Some(h) = host() else { s.error = "undo: no host".into(); return -1 };
        if track.is_null() { s.error = "undo: no track".into(); return -1 }
        s.undo.set_track(h, score_host::Track(track), &key, &value, quiet != 0) as c_int
    })
}
// ---- the notes' selection (score_core/src/selection.rs) ----


/// the least room by hand over a page line that keeps it clear of the one before, on the core's layout,
/// pages and drawing of the lines (JSON: k, the line's place, 1-based; the tests', the editor's own is
/// a staff's drag, lifts.rs): a Lua chunk with it; null without pages or a host
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_Spacing(json: *const c_char) -> *const c_char {
    let json = text(json);
    with(std::ptr::null(), |s| {
        let r = (|| -> Result<f64, String> {
            let op: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("spacing: {e}"))?;
            let h = host().ok_or("spacing: no host")?;
            s.line_room(h, op.get("k").and_then(serde_json::Value::as_u64).unwrap_or(0) as usize)
        })();
        match r {
            Ok(v) => give(s, wire::lua(&serde_json::json!(v))),
            Err(e) => { s.error = e; std::ptr::null() }
        }
    })
}

/// A text field typed into in the view (JSON: op key, text as hex, caret, anchor, c, cap): what a key
/// does to it (field.rs): a Lua chunk with the text, the caret, the anchor and the act
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_Field(json: *const c_char) -> *const c_char {
    let json = text(json);
    with(std::ptr::null(), |s| {
        let r = (|| -> Result<String, String> {
            let op: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("field: {e}"))?;
            score_core::field::run(&op)
        })();
        match r {
            Ok(t) => give(s, t),
            Err(e) => { s.error = e; std::ptr::null() }
        }
    })
}

/// What the window shows at this frame over the score's lines (JSON: id the editor's, mx, my the mouse, view the
/// window as the pages are in it, native: the view shows the pages, updated, given: ribbon_state's; above.rs): a
/// Lua chunk with the native view's overlay whole (text) and the toolbar's height (toolbar)
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_Overlays(json: *const c_char) -> *const c_char {
    call(json, "overlays", |s, op| overlays(s, op))
}

// ---- the ReaScript wrappers (varargs: ints as pointers, strings as pointers) ----

unsafe fn int(p: *mut c_void) -> c_int { p as isize as c_int }
unsafe fn dbl(p: *mut c_void) -> f64 { if p.is_null() { 0.0 } else { *(p as *const f64) } }
macro_rules! vararg {
    ($name:ident, $n:literal, |$a:ident| $body:expr) => {
        unsafe extern "C" fn $name($a: *mut *mut c_void, n: c_int) -> *mut c_void {
            if n < $n { return std::ptr::null_mut() }
            $body
        }
    };
}
vararg!(set_input_v, 2, |a| ScoreCore_SetInput(*a as *const c_char, *a.add(1) as *const c_char) as isize as *mut c_void);
vararg!(set_order_v, 1, |a| { ScoreCore_SetOrder(*a as *const c_char); std::ptr::null_mut() });
vararg!(set_fonts_v, 1, |a| { ScoreCore_SetFonts(int(*a)); std::ptr::null_mut() });
vararg!(pages_v, 0, |_a| ScoreCore_Pages() as *mut c_void);
vararg!(line_v, 2, |a| ScoreCore_Line(int(*a), int(*a.add(1))) as *mut c_void);
vararg!(error_v, 0, |_a| ScoreCore_Error() as *mut c_void);
vararg!(reset_v, 0, |_a| { ScoreCore_Reset(); std::ptr::null_mut() });
vararg!(layout_v, 0, |_a| ScoreCore_Layout() as *mut c_void);
// (a double result: written where REAPER's last argument points, that pointer returned)
unsafe extern "C" fn x_at_v(a: *mut *mut c_void, n: c_int) -> *mut c_void {
    if n < 2 { return std::ptr::null_mut() }
    let out = *a.add(n as usize - 1);
    if !out.is_null() { *(out as *mut f64) = ScoreCore_XAt(dbl(*a)) }
    out
}
unsafe extern "C" fn tick_at_v(a: *mut *mut c_void, n: c_int) -> *mut c_void {
    if n < 2 { return std::ptr::null_mut() }
    let out = *a.add(n as usize - 1);
    if !out.is_null() { *(out as *mut f64) = ScoreCore_TickAt(dbl(*a)) }
    out
}
vararg!(hits_v, 1, |a| ScoreCore_Hits(*a as *const c_char) as *mut c_void);
vararg!(marks_v, 1, |a| ScoreCore_Marks(*a as *const c_char) as *mut c_void);
vararg!(find_notes_v, 1, |a| ScoreCore_FindNotes(*a as *const c_char) as *mut c_void);
vararg!(find_marks_v, 1, |a| ScoreCore_FindMarks(*a as *const c_char) as *mut c_void);
vararg!(note_at_v, 2, |a| ScoreCore_NoteAt(dbl(*a), dbl(*a.add(1))) as isize as *mut c_void);
vararg!(mark_at_v, 2, |a| ScoreCore_MarkAt(dbl(*a), dbl(*a.add(1))) as isize as *mut c_void);
vararg!(pieces_v, 2, |a| ScoreCore_Pieces(*a as *const c_char, int(*a.add(1))) as *mut c_void);


vararg!(track_read_v, 2, |a| ScoreCore_TrackRead(*a, *a.add(1) as *const c_char) as *mut c_void);
vararg!(source_notes_v, 1, |a| ScoreCore_SourceNotes(*a) as *mut c_void);
vararg!(source_input_v, 2, |a| ScoreCore_SourceInput(*a, *a.add(1) as *const c_char) as *mut c_void);
vararg!(track_write_v, 2, |a| ScoreCore_TrackWrite(*a, *a.add(1) as *const c_char) as *mut c_void);
vararg!(source_tempo_v, 1, |a| ScoreCore_SourceTempo(*a as *const c_char) as *mut c_void);
vararg!(collect_v, 1, |a| ScoreCore_Collect(*a as *const c_char) as *mut c_void);
vararg!(source_tracks_v, 1, |a| ScoreCore_SourceTracks(*a as *const c_char) as *mut c_void);
vararg!(project_read_v, 1, |a| ScoreCore_ProjectRead(*a as *const c_char) as *mut c_void);
vararg!(project_write_v, 1, |a| ScoreCore_ProjectWrite(*a as *const c_char) as *mut c_void);
vararg!(take_read_v, 2, |a| ScoreCore_TakeRead(*a, *a.add(1) as *const c_char) as *mut c_void);
vararg!(source_ccs_v, 3, |a| ScoreCore_SourceCcs(*a, *a.add(1) as *const c_char, *a.add(2) as *const c_char) as *mut c_void);
vararg!(profile_files_v, 1, |a| ScoreCore_ProfileFiles(*a as *const c_char) as *mut c_void);
vararg!(layer_write_v, 2, |a| ScoreCore_LayerWrite(*a, *a.add(1) as *const c_char) as isize as *mut c_void);
vararg!(lanes_profiles_v, 1, |a| { ScoreCore_LanesProfiles(*a as *const c_char); std::ptr::null_mut() });
vararg!(sync_layers_v, 3, |a| ScoreCore_SyncLayers(*a, *a.add(1), int(*a.add(2))) as isize as *mut c_void);
vararg!(lanes_begin_v, 0, |_a| { ScoreCore_LanesBegin(); std::ptr::null_mut() });
vararg!(lanes_end_v, 1, |a| ScoreCore_LanesEnd(int(*a)) as isize as *mut c_void);
vararg!(lanes_count_v, 2, |a| ScoreCore_LanesCount(*a, *a.add(1) as *const c_char) as isize as *mut c_void);
vararg!(lanes_insert_v, 3, |a| ScoreCore_LanesInsert(*a, *a.add(1) as *const c_char, *a.add(2) as *const c_char) as isize as *mut c_void);
vararg!(lanes_delete_v, 3, |a| ScoreCore_LanesDelete(*a, *a.add(1) as *const c_char, int(*a.add(2))) as isize as *mut c_void);
vararg!(lanes_set_shape_v, 4, |a| ScoreCore_LanesSetShape(*a, *a.add(1) as *const c_char, int(*a.add(2)), *a.add(3) as *const c_char) as isize as *mut c_void);
vararg!(lanes_sort_v, 2, |a| { ScoreCore_LanesSort(*a, *a.add(1) as *const c_char); std::ptr::null_mut() });
vararg!(lanes_lane_v, 4, |a| ScoreCore_LanesLane(*a, *a.add(1) as *const c_char, int(*a.add(2)), int(*a.add(3))) as *mut c_void);
vararg!(lanes_view_v, 2, |a| ScoreCore_LanesView(*a, *a.add(1) as *const c_char) as *mut c_void);
vararg!(lanes_seed_v, 2, |a| ScoreCore_LanesSeed(*a, *a.add(1) as *const c_char) as isize as *mut c_void);
vararg!(lanes_write_v, 2, |a| ScoreCore_LanesWrite(*a, *a.add(1) as *const c_char) as isize as *mut c_void);

vararg!(profile_from_json_v, 1, |a| ScoreCore_ProfileFromJson(*a as *const c_char) as *mut c_void);
vararg!(profile_to_json_v, 1, |a| ScoreCore_ProfileToJson(*a as *const c_char) as *mut c_void);
vararg!(dialogs_v, 1, |a| ScoreCore_Dialogs(*a as *const c_char) as *mut c_void);
vararg!(field_v, 1, |a| ScoreCore_Field(*a as *const c_char) as *mut c_void);
vararg!(app_v, 1, |a| app::ScoreCore_App(*a as *const c_char) as *mut c_void);
vararg!(startup_v, 1, |a| { app::ScoreCore_Startup(int(*a)); std::ptr::null_mut() });
vararg!(run_v, 2, |a| app::ScoreCore_Run(int(*a), int(*a.add(1))) as isize as *mut c_void);
vararg!(overlays_v, 1, |a| ScoreCore_Overlays(*a as *const c_char) as *mut c_void);
vararg!(spacing_v, 1, |a| ScoreCore_Spacing(*a as *const c_char) as *mut c_void);
vararg!(editor_set_v, 4, |a| ScoreCore_EditorSet(*a as *const c_char, dbl(*a.add(1)), int(*a.add(2)), int(*a.add(3))) as isize as *mut c_void);
vararg!(editor_version_v, 1, |a| ScoreCore_EditorVersion(int(*a)) as isize as *mut c_void);
vararg!(editor_state_v, 0, |_a| ScoreCore_EditorState() as *mut c_void);
vararg!(editor_bars_v, 1, |a| ScoreCore_EditorBars(*a as *const c_char) as *mut c_void);
vararg!(editor_mark_v, 1, |a| ScoreCore_EditorMark(*a as *const c_char) as *mut c_void);
vararg!(editor_dialog_v, 1, |a| ScoreCore_EditorDialog(*a as *const c_char) as *mut c_void);
vararg!(editor_say_v, 1, |a| ScoreCore_EditorSay(*a as *const c_char) as *mut c_void);
vararg!(editor_setup_v, 1, |a| ScoreCore_EditorSetup(*a as *const c_char) as *mut c_void);
vararg!(editor_rubato_v, 1, |a| ScoreCore_EditorRubato(*a as *const c_char) as *mut c_void);
vararg!(editor_sel_v, 1, |a| ScoreCore_EditorSel(*a as *const c_char) as *mut c_void);
vararg!(editor_radial_v, 1, |a| ScoreCore_EditorRadial(*a as *const c_char) as *mut c_void);
vararg!(editor_ribbon_v, 1, |a| ScoreCore_EditorRibbon(*a as *const c_char) as *mut c_void);
vararg!(editor_press_v, 1, |a| ScoreCore_EditorPress(*a as *const c_char) as *mut c_void);
vararg!(editor_frame_v, 1, |a| ScoreCore_EditorFrame(*a as *const c_char) as *mut c_void);
vararg!(editor_act_v, 1, |a| ScoreCore_EditorAct(*a as *const c_char) as *mut c_void);
vararg!(reads_v, 3, |a| ScoreCore_Reads(*a as *const c_char, *a.add(1), int(*a.add(2))) as isize as *mut c_void);
vararg!(take_data_v, 1, |a| ScoreCore_TakeData(*a) as *mut c_void);
vararg!(undo_v, 3, |a| ScoreCore_Undo(*a as *const c_char, *a.add(1) as *const c_char, int(*a.add(2))) as isize as *mut c_void);
vararg!(undo_project_v, 3, |a| ScoreCore_UndoProject(*a as *const c_char, *a.add(1) as *const c_char, *a.add(2) as *const c_char) as isize as *mut c_void);
vararg!(undo_track_v, 4, |a| ScoreCore_UndoTrack(*a, *a.add(1) as *const c_char, *a.add(2) as *const c_char, int(*a.add(3))) as isize as *mut c_void);
type V = unsafe extern "C" fn(*mut *mut c_void, c_int) -> *mut c_void;

/// (name, function, its vararg wrapper, its definition: return type, argument types, names, help)
pub fn apis() -> Vec<(&'static str, *mut c_void, *mut c_void, &'static str)> {
    vec![
        ("ScoreCore_SetInput", ScoreCore_SetInput as unsafe extern "C" fn(*const c_char, *const c_char) -> c_int as *mut c_void, set_input_v as V as *mut c_void,
         "int\0const char*,const char*\0key,json\0An instrument's input (JSON), by key: built again at the next rebuild. 0: it didn't read (ScoreCore_Error).\0"),
        ("ScoreCore_SetOrder", ScoreCore_SetOrder as unsafe extern "C" fn(*const c_char) as *mut c_void, set_order_v as V as *mut c_void,
         "void\0const char*\0keys\0The score's instruments in order, their keys one per line.\0"),
        ("ScoreCore_SetFonts", ScoreCore_SetFonts as extern "C" fn(c_int) as *mut c_void, set_fonts_v as V as *mut c_void,
         "void\0int\0mock\0Text measured as the tests' fake REAPER does (1) or as the view draws it (0).\0"),
        ("ScoreCore_Pages", ScoreCore_Pages as extern "C" fn() -> *const c_char as *mut c_void, pages_v as V as *mut c_void,
         "const char*\0\0\0The pages and their lines: a Lua chunk returning them (nil: no pages).\0"),
        ("ScoreCore_Line", ScoreCore_Line as extern "C" fn(c_int, c_int) -> *const c_char as *mut c_void, line_v as V as *mut c_void,
         "const char*\0int,int\0k,diff\0Page line k's drawing (1-based), as the view takes it.\0"),
        ("ScoreCore_Error", ScoreCore_Error as extern "C" fn() -> *const c_char as *mut c_void, error_v as V as *mut c_void,
         "const char*\0\0\0What the last call that failed said.\0"),
        ("ScoreCore_Reset", ScoreCore_Reset as extern "C" fn() as *mut c_void, reset_v as V as *mut c_void,
         "void\0\0\0Everything let go: no inputs, no project.\0"),
        ("ScoreCore_Layout", ScoreCore_Layout as extern "C" fn() -> *const c_char as *mut c_void, layout_v as V as *mut c_void,
         "const char*\0\0\0The layout's small tables (staves, bars, time map...): a Lua chunk returning them.\0"),
        ("ScoreCore_Hits", ScoreCore_Hits as unsafe extern "C" fn(*const c_char) -> *const c_char as *mut c_void, hits_v as V as *mut c_void,
         "const char*\0const char*\0list\0The hits by index (1-based, spaces between): a Lua chunk returning them.\0"),
        ("ScoreCore_Marks", ScoreCore_Marks as unsafe extern "C" fn(*const c_char) -> *const c_char as *mut c_void, marks_v as V as *mut c_void,
         "const char*\0const char*\0list\0The markings by index: a Lua chunk returning them.\0"),
        ("ScoreCore_FindNotes", ScoreCore_FindNotes as unsafe extern "C" fn(*const c_char) -> *const c_char as *mut c_void, find_notes_v as V as *mut c_void,
         "const char*\0const char*\0filter\0The hits fitting a filter (JSON): a Lua chunk returning their indices.\0"),
        ("ScoreCore_FindMarks", ScoreCore_FindMarks as unsafe extern "C" fn(*const c_char) -> *const c_char as *mut c_void, find_marks_v as V as *mut c_void,
         "const char*\0const char*\0filter\0The markings fitting a filter (JSON): a Lua chunk returning their indices.\0"),
        ("ScoreCore_XAt", ScoreCore_XAt as extern "C" fn(f64) -> f64 as *mut c_void, x_at_v as V as *mut c_void,
         "double\0double\0tick\0x for a tick, in staff spaces (the layout's time map).\0"),
        ("ScoreCore_TickAt", ScoreCore_TickAt as extern "C" fn(f64) -> f64 as *mut c_void, tick_at_v as V as *mut c_void,
         "double\0double\0x\0The tick at an x (the layout's time map).\0"),
        ("ScoreCore_NoteAt", ScoreCore_NoteAt as extern "C" fn(f64, f64) -> c_int as *mut c_void, note_at_v as V as *mut c_void,
         "int\0double,double\0x,y\0The note under (x, y), in staff spaces: its hit's index, 0 none.\0"),
        ("ScoreCore_MarkAt", ScoreCore_MarkAt as extern "C" fn(f64, f64) -> c_int as *mut c_void, mark_at_v as V as *mut c_void,
         "int\0double,double\0x,y\0The marking under (x, y): its index, 0 none.\0"),
        ("ScoreCore_Pieces", ScoreCore_Pieces as unsafe extern "C" fn(*const c_char, c_int) -> *const c_char as *mut c_void, pieces_v as V as *mut c_void,
         "const char*\0const char*,int\0take,index\0A note's hits, in time order: a Lua chunk returning their indices.\0"),
        ("ScoreCore_TrackRead", ScoreCore_TrackRead as unsafe extern "C" fn(*mut c_void, *const c_char) -> *const c_char as *mut c_void, track_read_v as V as *mut c_void,
         "const char*\0MediaTrack*,const char*\0track,what\0One of what a track keeps for the score, read (\"clef_changes:clefs_upper\", \"lyrics:\"...): a Lua chunk with it.\0"),
        ("ScoreCore_SourceNotes", ScoreCore_SourceNotes as unsafe extern "C" fn(*mut c_void) -> *const c_char as *mut c_void, source_notes_v as V as *mut c_void,
         "const char*\0MediaTrack*\0track\0A track's notes as the score reads them (S.notes): a Lua chunk returning them, each with its item's index and its MIDI note's.\0"),
        ("ScoreCore_SourceInput", ScoreCore_SourceInput as unsafe extern "C" fn(*const c_void, *const c_char) -> *const c_char as *mut c_void, source_input_v as V as *mut c_void,
         "const char*\0MediaTrack*,const char*\0track,hand\0One staff's input as the score reads it (S.collect's, for one track; hand: \"\" or a keyboard's name and its hands' track indexes): a Lua chunk.\0"),
        ("ScoreCore_TrackWrite", ScoreCore_TrackWrite as unsafe extern "C" fn(*const c_void, *const c_char) -> *const c_char as *mut c_void, track_write_v as V as *mut c_void,
         "const char*\0MediaTrack*,const char*\0track,json\0What a writer of a track's score data would write (JSON: op and its arguments): a Lua chunk with the writes.\0"),
        ("ScoreCore_SourceTempo", ScoreCore_SourceTempo as unsafe extern "C" fn(*const c_char) -> *const c_char as *mut c_void, source_tempo_v as V as *mut c_void,
         "const char*\0const char*\0what\0The score's measures or tempo markings (\"measures:<end tick>\", \"tempo_marks:<last tick>\"): a Lua chunk.\0"),
        ("ScoreCore_SourceTracks", ScoreCore_SourceTracks as unsafe extern "C" fn(*const c_char) -> *const c_char as *mut c_void, source_tracks_v as V as *mut c_void,
         "const char*\0const char*\0what\0The tracks the score shows (\"tracks\"): a Lua chunk with their indexes.\0"),
        ("ScoreCore_Collect", ScoreCore_Collect as unsafe extern "C" fn(*const c_char) -> *const c_char as *mut c_void, collect_v as V as *mut c_void,
         "const char*\0const char*\0json\0The score's reading planned for the tracks shown (JSON: their indexes): keyboards, profiles seeded, reading keys, as a Lua chunk.\0"),
        ("ScoreCore_ProjectRead", ScoreCore_ProjectRead as unsafe extern "C" fn(*const c_char) -> *const c_char as *mut c_void, project_read_v as V as *mut c_void,
         "const char*\0const char*\0what\0One of what the project keeps for the score, read (\"breaks\", \"line_gaps\", \"credits\"...): a Lua chunk with it.\0"),
        ("ScoreCore_ProjectWrite", ScoreCore_ProjectWrite as unsafe extern "C" fn(*const c_char) -> *const c_char as *mut c_void, project_write_v as V as *mut c_void,
         "const char*\0const char*\0json\0What a writer of the project's score data would write (JSON: op and its arguments): a Lua chunk with the writes.\0"),
        ("ScoreCore_TakeRead", ScoreCore_TakeRead as unsafe extern "C" fn(*mut c_void, *const c_char) -> *const c_char as *mut c_void, take_read_v as V as *mut c_void,
         "const char*\0MediaItem_Take*,const char*\0take,what\0One of what a take keeps for the score, read (\"spellings\", \"looks\", \"custom_marks\"...): a Lua chunk with it.\0"),
        ("ScoreCore_SourceCcs", ScoreCore_SourceCcs as unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char) -> *const c_char as *mut c_void, source_ccs_v as V as *mut c_void,
         "const char*\0MediaTrack*,const char*,const char*\0track,lanes,wanted\0A track's CC events as the score reads them (S.ccs; lanes: the notation lanes, empty when off; wanted: \"15,16,...\"): a Lua chunk.\0"),
        ("ScoreCore_ProfileFiles", ScoreCore_ProfileFiles as unsafe extern "C" fn(*const c_char) -> *const c_char as *mut c_void, profile_files_v as V as *mut c_void,
         "const char*\0const char*\0json\0The MIDI profiles' files (JSON: op list, exists, save, create, duplicate, rename or delete; factory, user...): a Lua chunk with the answer.\0"),
        ("ScoreCore_LayerWrite", ScoreCore_LayerWrite as unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int as *mut c_void, layer_write_v as V as *mut c_void,
         "int\0MediaItem_Take*,const char*\0take,json\0Written records ([s, p, len, vel, cuts] as JSON) written as a take's layer when its text changes: 1, 0 when they can't be (-1: no host).\0"),
        ("ScoreCore_SyncLayers", ScoreCore_SyncLayers as unsafe extern "C" fn(*mut c_void, *mut c_void, c_int) -> c_int as *mut c_void, sync_layers_v as V as *mut c_void,
         "int\0MediaTrack*,MediaItem_Take*,int\0track,open,linked\0A track's takes' written layers in step with their MIDI (open: the take in the MIDI editor, left): how many were written.\0"),
        ("ScoreCore_LanesProfiles", ScoreCore_LanesProfiles as unsafe extern "C" fn(*const c_char) as *mut c_void, lanes_profiles_v as V as *mut c_void,
         "void\0const char*\0dirs\0The MIDI profiles' folders (the editor's, the user's, a line each): read again.\0"),
        ("ScoreCore_LanesBegin", ScoreCore_LanesBegin as extern "C" fn() as *mut c_void, lanes_begin_v as V as *mut c_void,
         "void\0\0\0An edit starts: the takes' notation lanes it touches are staged until it ends.\0"),
        ("ScoreCore_LanesEnd", ScoreCore_LanesEnd as extern "C" fn(c_int) -> c_int as *mut c_void, lanes_end_v as V as *mut c_void,
         "int\0int\0ok\0The edit ends: each take's notation lanes mirrored to its MIDI and kept (ok 1) or dropped (0); how many takes were written.\0"),
        ("ScoreCore_LanesCount", ScoreCore_LanesCount as unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int as *mut c_void, lanes_count_v as V as *mut c_void,
         "int\0MediaItem_Take*,const char*\0take,lanes\0How many CC events a take's view has (-1: no host).\0"),
        ("ScoreCore_LanesInsert", ScoreCore_LanesInsert as unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char) -> c_int as *mut c_void, lanes_insert_v as V as *mut c_void,
         "int\0MediaItem_Take*,const char*,const char*\0take,lanes,fields\0A CC event added to a take's view (sel muted ppq chanmsg chan msg2 msg3): 1 when it was.\0"),
        ("ScoreCore_LanesDelete", ScoreCore_LanesDelete as unsafe extern "C" fn(*mut c_void, *const c_char, c_int) -> c_int as *mut c_void, lanes_delete_v as V as *mut c_void,
         "int\0MediaItem_Take*,const char*,int\0take,lanes,index\0A CC event taken out of a take's view: 1 when it was.\0"),
        ("ScoreCore_LanesSetShape", ScoreCore_LanesSetShape as unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *const c_char) -> c_int as *mut c_void, lanes_set_shape_v as V as *mut c_void,
         "int\0MediaItem_Take*,const char*,int,const char*\0take,lanes,index,shape\0A CC event's shape in a take's view (shape tension): 1 when set.\0"),
        ("ScoreCore_LanesSort", ScoreCore_LanesSort as unsafe extern "C" fn(*mut c_void, *const c_char) as *mut c_void, lanes_sort_v as V as *mut c_void,
         "void\0MediaItem_Take*,const char*\0take,lanes\0A take's view of the CCs put in time order.\0"),
        ("ScoreCore_LanesLane", ScoreCore_LanesLane as unsafe extern "C" fn(*mut c_void, *const c_char, c_int, c_int) -> *const c_char as *mut c_void, lanes_lane_v as V as *mut c_void,
         "const char*\0MediaItem_Take*,const char*,int,int\0take,lanes,cc,chan2\0A controller's events in a take's view, in time order: a Lua chunk returning { index, ppq, value }s.\0"),
        ("ScoreCore_LanesView", ScoreCore_LanesView as unsafe extern "C" fn(*mut c_void, *const c_char) -> *const c_char as *mut c_void, lanes_view_v as V as *mut c_void,
         "const char*\0MediaItem_Take*,const char*\0take,lanes\0The notation lanes' events in a take's view: a Lua chunk returning { index, ppq, chan, cc, v, shape, differs }s.\0"),
        ("ScoreCore_LanesSeed", ScoreCore_LanesSeed as unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int as *mut c_void, lanes_seed_v as V as *mut c_void,
         "int\0MediaItem_Take*,const char*\0take,lanes\0A take's notation lanes made from its MIDI and kept: how many events (-1: none made).\0"),
        ("ScoreCore_LanesWrite", ScoreCore_LanesWrite as unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int as *mut c_void, lanes_write_v as V as *mut c_void,
         "int\0MediaItem_Take*,const char*\0take,json\0A take's notation lanes kept ({ lanes, events } as JSON): 1, or 0.\0"),
        ("ScoreCore_ProfileFromJson", ScoreCore_ProfileFromJson as unsafe extern "C" fn(*const c_char) -> *const c_char as *mut c_void, profile_from_json_v as V as *mut c_void,
         "const char*\0const char*\0text\0A MIDI profile's file read: a Lua chunk returning { name, rules }, or { error }.\0"),
        ("ScoreCore_ProfileToJson", ScoreCore_ProfileToJson as unsafe extern "C" fn(*const c_char) -> *const c_char as *mut c_void, profile_to_json_v as V as *mut c_void,
         "const char*\0const char*\0json\0A MIDI profile ({ name, rules } as JSON) as its file is written.\0"),
        ("ScoreCore_Dialogs", ScoreCore_Dialogs as unsafe extern "C" fn(*const c_char) -> *const c_char as *mut c_void, dialogs_v as V as *mut c_void,
         "const char*\0const char*\0json\0The banner, a dialog in the view, or the caret a press in a field puts (JSON: op and its state): a Lua chunk returning the answer.\0"),
        ("ScoreCore_EditorSet", ScoreCore_EditorSet as unsafe extern "C" fn(*const c_char, f64, c_int, c_int) -> c_int as *mut c_void, editor_set_v as V as *mut c_void,
         "int\0const char*,double,int,int\0name,value,kind,id\0A field of an editor's state set (kind 0 none, 1 a number, 2 a boolean; name empty: a new editor's state, its id given).\0"),
        ("ScoreCore_EditorVersion", ScoreCore_EditorVersion as extern "C" fn(c_int) -> c_int as *mut c_void, editor_version_v as V as *mut c_void,
         "int\0int\0id\0How many times the core changed an editor's state.\0"),
        ("ScoreCore_EditorState", ScoreCore_EditorState as extern "C" fn() -> *const c_char as *mut c_void, editor_state_v as V as *mut c_void,
         "const char*\0\0\0The editor's state, as a Lua chunk.\0"),
        ("ScoreCore_EditorBars", ScoreCore_EditorBars as unsafe extern "C" fn(*const c_char) -> *const c_char as *mut c_void, editor_bars_v as V as *mut c_void,
         "const char*\0const char*\0json\0An editor's bar selection (JSON: id, op range, select, set, bars, clear, move, check): a Lua chunk returning { range, show, check }.\0"),
        ("ScoreCore_EditorMark", ScoreCore_EditorMark as unsafe extern "C" fn(*const c_char) -> *const c_char as *mut c_void, editor_mark_v as V as *mut c_void,
         "const char*\0const char*\0json\0The marking an editor has selected (JSON: id, op set with i): a Lua chunk returning { i }.\0"),
        ("ScoreCore_EditorDialog", ScoreCore_EditorDialog as unsafe extern "C" fn(*const c_char) -> *const c_char as *mut c_void, editor_dialog_v as V as *mut c_void,
         "const char*\0const char*\0json\0The dialog in an editor's view (JSON: id, op open, close, reopen, key, paste, fill, mouse, draw): a Lua chunk returning { act, values, copied } or { draw, hits }.\0"),
        ("ScoreCore_EditorSay", ScoreCore_EditorSay as unsafe extern "C" fn(*const c_char) -> *const c_char as *mut c_void, editor_say_v as V as *mut c_void,
         "const char*\0const char*\0json\0What an editor says (JSON: id, op say, answer, notice, clear_notice, message): a Lua chunk returning { act }.\0"),
        ("ScoreCore_EditorSetup", ScoreCore_EditorSetup as unsafe extern "C" fn(*const c_char) -> *const c_char as *mut c_void, editor_setup_v as V as *mut c_void,
         "const char*\0const char*\0json\0Instrument Setup's and MIDI Setup's view in an editor (JSON: id, op open, close, midi_open, key, mouse, draw; midi): a Lua chunk returning { act, which, row, col, id }.\0"),
        ("ScoreCore_EditorRubato", ScoreCore_EditorRubato as unsafe extern "C" fn(*const c_char) -> *const c_char as *mut c_void, editor_rubato_v as V as *mut c_void,
         "const char*\0const char*\0json\0Recorded rubato as an editor shows it (JSON: id, op keep, drop, banner): a Lua chunk returning { banner }.\0"),
        ("ScoreCore_EditorSel", ScoreCore_EditorSel as unsafe extern "C" fn(*const c_char) -> *const c_char as *mut c_void, editor_sel_v as V as *mut c_void,
         "const char*\0const char*\0json\0The other selections in an editor (JSON: id, op marks, break, barline, dyn_span, anchor, pressed, deselect): a Lua chunk returning {}.\0"),
        ("ScoreCore_EditorRadial", ScoreCore_EditorRadial as unsafe extern "C" fn(*const c_char) -> *const c_char as *mut c_void, editor_radial_v as V as *mut c_void,
         "const char*\0const char*\0json\0The radial note menu open in an editor (JSON: id, op close, mouse, draw, menu): a Lua chunk returning its answer.\0"),
        ("ScoreCore_EditorRibbon", ScoreCore_EditorRibbon as unsafe extern "C" fn(*const c_char) -> *const c_char as *mut c_void, editor_ribbon_v as V as *mut c_void,
         "const char*\0const char*\0json\0The ribbon toolbar in an editor (JSON: id, op click, tab, frame; view the window, mx, my the mouse in it, given what only the script knows of its items): a Lua chunk returning its answer.\0"),
        ("ScoreCore_EditorPress", ScoreCore_EditorPress as unsafe extern "C" fn(*const c_char) -> *const c_char as *mut c_void, editor_press_v as V as *mut c_void,
         "const char*\0const char*\0json\0The mouse's press in an editor (JSON: id, op press, end, set, drag, release): a Lua chunk returning its answer.\0"),
        ("ScoreCore_EditorFrame", ScoreCore_EditorFrame as unsafe extern "C" fn(*const c_char) -> *const c_char as *mut c_void, editor_frame_v as V as *mut c_void,
         "const char*\0const char*\0json\0A frame of an editor (JSON: id, op open, begin, end, look, edited or close, view: the window, the mouse): the score read and laid out again when the project changed, what a frame steps: a Lua chunk returning { laid, draw, parts }.\0"),
        ("ScoreCore_EditorAct", ScoreCore_EditorAct as unsafe extern "C" fn(*const c_char) -> *const c_char as *mut c_void, editor_act_v as V as *mut c_void,
         "const char*\0const char*\0json\0An editor's action done whole: its writes, its undo step, its notice (JSON: id, act, shown and its facts): a Lua chunk returning { edited }.\0"),
        ("ScoreCore_Reads", ScoreCore_Reads as unsafe extern "C" fn(*const c_char, *mut c_void, c_int) -> c_int as *mut c_void, reads_v as V as *mut c_void,
         "int\0const char*,void*,int\0op,obj,n\0What the editor keeps of REAPER's data: collected, wrote (obj a take or track, n the state count before).\0"),
        ("ScoreCore_TakeData", ScoreCore_TakeData as unsafe extern "C" fn(*mut c_void) -> *const c_char as *mut c_void, take_data_v as V as *mut c_void,
         "const char*\0MediaItem_Take*\0take\0A take's Score Editor data as the editor keeps it, as one text.\0"),
        ("ScoreCore_Undo", ScoreCore_Undo as unsafe extern "C" fn(*const c_char, *const c_char, c_int) -> c_int as *mut c_void, undo_v as V as *mut c_void,
         "int\0const char*,const char*,int\0op,name,flags\0The editor's undo: start, begin, end, point, flush, poll, mirror, touch, touched, depth (name and flags: the step's); -1 failed.\0"),
        ("ScoreCore_UndoProject", ScoreCore_UndoProject as unsafe extern "C" fn(*const c_char, *const c_char, *const c_char) -> c_int as *mut c_void, undo_project_v as V as *mut c_void,
         "int\0const char*,const char*,const char*\0section,key,value\0A value the project keeps, written where the undo sees it (a layout setting's change: a step's, mirrored); 1 written.\0"),
        ("ScoreCore_UndoTrack", ScoreCore_UndoTrack as unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char, c_int) -> c_int as *mut c_void, undo_track_v as V as *mut c_void,
         "int\0MediaTrack*,const char*,const char*,int\0track,key,value,quiet\0A track's Score Editor data (key past P_EXT:ScoreEditor.) written where the undo sees it; quiet 1: no step of its own; 1 written.\0"),
        ("ScoreCore_Field", ScoreCore_Field as unsafe extern "C" fn(*const c_char) -> *const c_char as *mut c_void, field_v as V as *mut c_void,
         "const char*\0const char*\0json\0A text field typed into in the view (JSON: op key, text as hex, caret, anchor, c, cap): what a key does to it: a Lua chunk with the text, caret, anchor and act.\0"),
        ("ScoreCore_Run", app::ScoreCore_Run as extern "C" fn(c_int, c_int) -> bool as *mut c_void, run_v as V as *mut c_void,
         "bool\0int,int\0command_id,section_id\0Opens the Score Editor, or closes it when it's open, for its action (command_id, section_id: the action's). Whether it's open now.\0"),
        ("ScoreCore_Startup", app::ScoreCore_Startup as extern "C" fn(c_int) as *mut c_void, startup_v as V as *mut c_void,
         "void\0int\0command_id\0As REAPER starts, for the Score Editor's action (command_id): its toolbar button put back, the editor opened, unless switched off.\0"),
        ("ScoreCore_App", app::ScoreCore_App as unsafe extern "C" fn(*const c_char) -> *const c_char as *mut c_void, app_v as V as *mut c_void,
         "const char*\0const char*\0json\0The Score Editor itself (JSON: op, id the editor's, and its facts), for its tests: a Lua chunk returning the answer.\0"),
        ("ScoreCore_Overlays", ScoreCore_Overlays as unsafe extern "C" fn(*const c_char) -> *const c_char as *mut c_void, overlays_v as V as *mut c_void,
         "const char*\0const char*\0json\0What the window shows at a frame over the score's lines (JSON: id the editor's, mx, my the mouse, view the window, native: the pages shown): the cursors, what's selected, the notices, menus and dialogs, the toolbar and the palette: a Lua chunk returning { text, the score view's overlay whole; toolbar, the toolbar's height }.\0"),
        ("ScoreCore_Spacing", ScoreCore_Spacing as unsafe extern "C" fn(*const c_char) -> *const c_char as *mut c_void, spacing_v as V as *mut c_void,
         "const char*\0const char*\0json\0Page mode's spacing (JSON: k, a page line): a Lua chunk with the least room by hand over it.\0"),
    ]
}
