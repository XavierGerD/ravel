//! The Score Editor itself: its window's frames, one after the other (was
//! Score Editor.lua until 2026-12-23). A frame: the window's state taken, the project looked at, the score
//! view attached, the key typed and the mouse done with (score_core's key_acts.rs, mouse_acts.rs), what a
//! frame steps, then what's new drawn. What the editor is and does is score_core's; here what's between it
//! and the window's side: the menus shown, the clipboard, REAPER's commands and dialogs, the drawing handed
//! to the view.
//!
//! The window's side (`shell!`) is functions found by name through REAPER's GetFunc: REAPER's own, and those
//! the extension gives it (the score view's ScoreView_*, macOS's ScoreEditor_*), so the tests hand over the
//! fake REAPER's (tools/luaenv.py). Each may run other windows' messages (a menu open, a dialog), so none is
//! called while the core's state is held (`with`), and an editor whose frame is going on is out of APPS: a
//! frame asked for meanwhile does nothing.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::sync::Mutex;
use std::time::Instant;

use score_core::{asks, export_panel, frame, key_acts, mouse_acts, scroll, setup_acts};
use serde_json::{json, Value};

use super::{bytes, desk, host, new_editor, overlays, page_drawing, platform, say, send_lines, with, State};
use super::{manual, update};

const TITLE: &str = "Score Editor";
/// the ribbon's height until it's drawn, the note palette's width (points)
const TOOLBAR: f64 = 94.0;
const PALETTE: f64 = 80.0;
/// points between the pages, and around them
const GAP: f64 = 24.0;
const PAD: f64 = 20.0;
/// the ground around the pages
const GROUND: [f64; 3] = [0x3f as f64 / 255.0, 0x42 as f64 / 255.0, 0x4d as f64 / 255.0];

// ---- the window's side ----

/// hands out a function by its name, null when it has none such (REAPER's GetFunc is one)
pub type GetFunc = unsafe extern "C" fn(*const c_char) -> *mut c_void;
static SHELL: Mutex<Option<GetFunc>> = Mutex::new(None);
/// where its functions are found from now on
pub fn shell(get: Option<GetFunc>) { *SHELL.lock().unwrap_or_else(|e| e.into_inner()) = get }
fn find(name: &CStr) -> Option<*mut c_void> {
    let get = (*SHELL.lock().unwrap_or_else(|e| e.into_inner()))?;
    Some(unsafe { get(name.as_ptr()) }).filter(|p| !p.is_null())
}
/// a function of the window's side called: its answer, None when it isn't there
macro_rules! shell {
    ($name:literal, fn($($t:ty),*) -> $r:ty, $($a:expr),*) => {
        find($name).map(|p| unsafe { std::mem::transmute::<*mut c_void, unsafe extern "C" fn($($t),*) -> $r>(p)($($a),*) })
    };
}
type Str = *const c_char;
fn c(s: &str) -> CString { CString::new(s.replace('\0', "")).unwrap_or_default() }
unsafe fn string(p: Str) -> String { if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() } }
/// a text a function writes into a buffer given it (`first`: in it already)
fn filled(size: usize, first: &str, f: impl FnOnce(*mut c_char, c_int)) -> String {
    let mut buf = vec![0u8; size];
    let n = first.len().min(size - 1);
    buf[..n].copy_from_slice(&first.as_bytes()[..n]);
    f(buf.as_mut_ptr() as *mut c_char, size as c_int);
    String::from_utf8_lossy(&buf[..buf.iter().position(|&b| b == 0).unwrap_or(size)]).into_owned()
}
fn console(text: &str) { shell!(c"ShowConsoleMsg", fn(Str) -> (), c(text).as_ptr()); }
/// REAPER's resource folder
fn resources() -> String { shell!(c"GetResourcePath", fn() -> Str,).map_or(String::new(), |p| unsafe { string(p) }) }
/// the toolbar button's image (assets/toolbar_icons, drawn by tools/app_icon.py) where REAPER looks for it, Data/toolbar_icons
/// in its resource folder, at each size it draws it: written before the button is put there, for REAPER to find it
fn toolbar_icons() {
    const ICONS: [(&str, &[u8]); 3] = [("", include_bytes!("../../../assets/toolbar_icons/ravel.png")),
                                       ("150/", include_bytes!("../../../assets/toolbar_icons/150/ravel.png")),
                                       ("200/", include_bytes!("../../../assets/toolbar_icons/200/ravel.png"))];
    let at = resources();
    if at.is_empty() || !std::path::Path::new(&at).is_dir() { return }
    for (folder, image) in ICONS {
        let dir = format!("{at}/Data/toolbar_icons/{folder}");
        if std::fs::read(format!("{dir}ravel.png")).is_ok_and(|has| has == image) { continue }
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(format!("{dir}ravel.png"), image);
    }
}
/// the button on REAPER's main toolbar (on), with its image, or taken off
fn toolbar_button(cmd: c_int, on: bool) {
    if on { toolbar_icons() }
    shell!(c"ScoreEditor_ToolbarButton", fn(c_int, bool) -> c_int, cmd, on);
}
/// what went wrong, in REAPER's resource folder (ScoreEditor/port.log)
fn note(what: &str) {
    let (at, dir) = (resources(), format!("{}/ScoreEditor", resources()));
    if at.is_empty() || !std::path::Path::new(&at).is_dir() { return }
    let _ = std::fs::create_dir(&dir);
    use std::io::Write;
    let at = date(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()));
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(format!("{dir}/port.log")) {
        let _ = writeln!(f, "{at} {what}");
    }
}

/// a time (seconds since 1970) as the log has it, UTC
fn date(secs: u64) -> String {
    let (days, s) = ((secs / 86400) as i64 + 719_468, secs % 86400);          // (days since 0000-03-01, years from March)
    let (era, doe) = (days / 146_097, days % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    format!("{:04}-{m:02}-{d:02} {:02}:{:02}:{:02} UTC", yoe + era * 400 + (m <= 2) as i64, s / 3600, s / 60 % 60, s % 60)
}

/// The editor's window as its last frame had it (ScoreView_Window's answer): its size, its place (docked:
/// dock's bit 0), the screen's pixels a point, the mouse in it (gfx.mouse_cap's bits), the key typed
#[derive(Clone, Default)]
struct Win { open: bool, w: f64, h: f64, scale: f64, dock: i64, x: f64, y: f64, fw: f64, fh: f64,
             mx: f64, my: f64, cap: i64, wheel: f64, hwheel: f64, focus: bool, key: i64 }
impl Win {
    /// what's told of it taken on (the rest as it was)
    fn take(&mut self, v: &Value) {
        for (k, at) in [("w", &mut self.w), ("h", &mut self.h), ("scale", &mut self.scale), ("x", &mut self.x), ("y", &mut self.y), ("fw", &mut self.fw),
                        ("fh", &mut self.fh), ("mx", &mut self.mx), ("my", &mut self.my), ("wheel", &mut self.wheel), ("hwheel", &mut self.hwheel)] {
            if let Some(n) = v[k].as_f64() { *at = n }
        }
        for (k, at) in [("dock", &mut self.dock), ("cap", &mut self.cap), ("key", &mut self.key)] {
            if let Some(n) = v[k].as_f64() { *at = n as i64 }
        }
        for (k, at) in [("open", &mut self.open), ("focus", &mut self.focus)] {
            if let Some(b) = v[k].as_bool() { *at = b }
        }
    }
    fn docked(&self) -> bool { self.dock & 1 == 1 }
}

/// What the score view was last sent (nothing while it isn't attached): where the score goes, the scene, what's
/// over it, its scroll and zoom; each page's own drawing, for the score laid out then (frame.rs's count)
#[derive(Default)]
struct View { on: bool, retry: f64, tries: u32, rect: Option<[i32; 4]>, scene: Option<String>, overlay: Option<String>, at: Option<[f64; 3]>,
              pages: Option<(u64, Vec<String>)>, freed: Option<u64> }

/// Slow frames logged, for diagnostics (no button: ScoreEditor/perf_log set to 1 in REAPER's
/// reaper-extstate.ini before the editor opens): how long each part of an action took (its frames added up: an edit, then the
/// score laid out and drawn after it), listed in REAPER's console when it took 50 ms or more
#[derive(Default)]
struct Slow { on: bool, began: Option<Instant>, last: BTreeMap<String, f64>, parts: BTreeMap<String, f64>, action: Option<Took>, before: Option<Took>, least: Option<f64> }
#[derive(Default, Clone)]
struct Took { total: f64, frames: usize, parts: BTreeMap<String, f64> }
impl Took {
    fn add(&mut self, o: &Took) {
        self.total += o.total;
        self.frames += o.frames;
        for (k, v) in &o.parts { *self.parts.entry(k.clone()).or_default() += v }
    }
}
/// the parts that make a frame up (the others are parts of these)
const WHOLE: [&str; 13] = ["frame: the window", "frame: the native view's scroll and zoom", "frame: playback, solo, pinch, its key",
    "input (keys, mouse, their edits)", "draw (all)", "what changed (state signature)", "voices checked", "written layers synced",
    "what changed (content key)", "rebuild (all)", "after the rebuild (late instruments, scroll)",
    "after the rebuild: the passage selected again", "frame: what's let go freed"];
impl Slow {
    fn add(&mut self, name: &str, secs: f64) { if self.on { *self.parts.entry(name.to_string()).or_default() += secs } }
    fn took(&mut self, name: &str, t: Instant) { self.add(name, t.elapsed().as_secs_f64()) }
    /// A frame done. A slow one (10 ms or more) is part of an action, with the quick frame just before it (the
    /// edit, say, before the score is laid out again); a quick frame after it ends the action: the action's line
    /// when it took 50 ms or more
    fn frame(&mut self) -> Option<String> {
        let total = self.began.take()?.elapsed().as_secs_f64();
        self.done(total)
    }
    fn done(&mut self, total: f64) -> Option<String> {
        if !self.on { return None }
        let mut parts = std::mem::take(&mut self.parts);
        self.last = parts.clone();
        let timed: f64 = WHOLE.iter().filter_map(|k| parts.get(*k)).sum();
        if total > timed { parts.insert("not timed".into(), total - timed); }
        let mut this = Some(Took { total, frames: 1, parts });
        if total >= self.least.unwrap_or(0.01) {
            let a = self.action.get_or_insert_with(Took::default);
            if let Some(p) = self.before.take() { a.add(&p) }
            a.add(&this.take().unwrap_or_default());
            if a.frames < 30 { return None }
        }
        let a = self.action.take();
        self.before = this;
        let a = a.filter(|a| a.total >= self.least.unwrap_or(0.05))?;
        let mut parts: Vec<(&String, &f64)> = a.parts.iter().filter(|p| *p.1 >= 0.001).collect();
        parts.sort_by(|x, y| y.1.total_cmp(x.1));
        let list = parts.iter().map(|(k, v)| format!("{k} {:.0}", *v * 1000.0)).collect::<Vec<_>>().join(", ");
        Some(format!("Score Editor: an action took {:.0} ms ({} frame{}): {list} (ms)\n", a.total * 1000.0, a.frames, if a.frames == 1 { "" } else { "s" }))
    }
}

/// whether it runs in Ravel's own app (hosts/app), not in a DAW: no docker, no action to give a shortcut
fn own_app() -> bool { find(c"Ravel_App").is_some() }

/// what the host's export (ScoreEditor_Export) writes of the pages, as the export's facts say it: PDF and PNG
/// (macOS's, which doesn't say), or the formats ScoreEditor_ExportFormats names (Linux's: png); none without one
fn export_formats() -> Value {
    if find(c"ScoreEditor_Export").is_none() { return json!({ "pdf": false, "png": false }) }
    let Some(said) = shell!(c"ScoreEditor_ExportFormats", fn() -> Str,) else { return json!({ "pdf": true, "png": true }) };
    let said = unsafe { string(said) };
    let has = |f: &str| said.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w.eq_ignore_ascii_case(f));
    json!({ "pdf": has("pdf"), "png": has("png") })
}

/// REAPER's commands: the ribbon's transport, and the keys'
fn command_of(run: &str) -> Option<c_int> {
    Some(match run {
        "t_start" => 40042, "t_play" => 1007, "t_pause" => 1008, "t_stop" => 1016, "t_end" => 40043,
        "undo" => 40029, "redo" => 40030, "save" => 40026, "play" => 40044,       // (Edit: Undo, Redo, File: Save project, Transport: Play/stop)
        _ => return None,
    })
}
fn on(v: &Value) -> bool { !matches!(v, Value::Null | Value::Bool(false)) }

/// An editor open: its state is the core's, by its id (editor.rs); here its window's
struct App {
    id: c_int,
    /// its action in REAPER, in its section (0: none)
    cmd: c_int,
    section: c_int,
    /// the screen's pixels a point, the ribbon's height and the palette's width in them (0: hidden)
    ui: f64,
    toolbar: f64,
    gutter: f64,
    win: Win,
    view: View,
    slow: Slow,
    /// what an act left that isn't done here (the tests')
    left: Vec<Value>,
    /// videos being made (export_video), one after another; the native view locked meanwhile
    video: Option<Videos>,
    locked: bool,
}
type R<T> = Result<T, String>;

/// videos being made, one after another (export.rs's export_video: each one's name, list, film, out, start, end and
/// solo, or why not): the one at, how far it is, whether the banner's Cancel was pressed, frames to wait before the
/// next step (the banner painted before what holds everything up), the export asked for whose pages are to be laid
/// out first (export_to's facts: export_video_soon)
struct Videos { files: Vec<Value>, at: usize, step: Step, cancel: bool, wait: u32, pending: Option<Value> }
/// frames the banner gets to be painted in before what holds everything up
const PAINT: u32 = 3;
#[derive(Clone, Copy, PartialEq)]
enum Step { Next, Sound, Frames }
/// the sound a video is made with, while it is
fn video_wav() -> String { std::env::temp_dir().join(format!("ravel-video-{}.wav", std::process::id())).to_string_lossy().into_owned() }

impl App {
    /// the core's state, with this editor the one asked about
    fn core<T>(&self, f: impl FnOnce(&mut State) -> R<T>) -> R<T> {
        with(Err("the editor's core stopped on an error of its own".into()), |s| { s.editor_id = self.id; f(s) })
    }
    fn px(&self, v: f64) -> f64 { (v * self.ui + 0.5).floor() }

    /// a new editor, its window open; cmd, section: its action's
    fn open(cmd: c_int, section: c_int) -> R<App> {
        let h = host().ok_or("REAPER's functions weren't found")?;
        // (the MIDI profiles: the editor's own, and the user's, JSON files in REAPER's resource folder)
        let user = format!("{}/ScoreEditor/MIDI Profiles", resources());
        let id = with(0, |s| {
            s.profile_dirs = Some((Default::default(), user.into()));
            s.profiles = None;
            s.profiles_given = s.profiles_given.wrapping_add(1);
            new_editor(s)
        });
        if id <= 0 { return Err("the editor's state wasn't made".into()) }
        let mut app = App { id, cmd, section, ui: 1.0, toolbar: TOOLBAR, gutter: 0.0, win: Win { scale: 1.0, ..Win::default() }, view: View::default(),
                            slow: Slow { on: h.setting_get("ScoreEditor", "perf_log").as_deref() == Some("1"), ..Slow::default() }, left: vec![], video: None, locked: false };
        app.palette(app.core(|s| Ok(s.editor().palette))?);
        app.tick("open", json!({}))?;
        // (whether a newer Ravel is out: asked once a run, unless the user's setting says not to)
        let ask_newer = h.setting_get("ScoreEditor", "update_check").as_deref() != Some("0");
        let (dock, x, y, w, h) = first_place(h.setting_get("ScoreEditor", "window").as_deref());
        app.window(json!({ "op": "open", "title": TITLE, "dock": dock, "x": x, "y": y, "w": w, "h": h, "bg": GROUND }));
        if !app.win.open { return Err("its window couldn't be made".into()) }
        app.scale()?;
        if ask_newer { update::check() }
        Ok(app)
    }
    /// its window closed, what it holds of REAPER given back
    fn close(&mut self) {
        // (a video being made: stopped, its file let go)
        if self.video.take().is_some_and(|v| v.step == Step::Frames) { shell!(c"ScoreEditor_VideoCancel", fn() -> (),); }
        if self.locked { shell!(c"ScoreView_SetLocked", fn(bool) -> (), false); }
        let place = self.place();
        if let Err(e) = self.tick("close", json!({ "window": place })) { note(&format!("closing: {e}")) }   // (a track armed to hear a note put back)
        shell!(c"ScoreView_Detach", fn() -> (),);
        self.window(json!({ "op": "close" }));
    }

    /// its window told something: its state as it answers
    fn window(&mut self, op: Value) {
        let text = shell!(c"ScoreView_Window", fn(Str) -> Str, c(&op.to_string()).as_ptr()).map_or(String::new(), |p| unsafe { string(p) });
        let v = serde_json::from_str(&text).unwrap_or(json!({ "open": false }));
        self.win.open = false;
        self.win.take(&v);
    }
    /// where the window is, as it's saved: its dock state, the floating window's place and inside
    fn place(&self) -> Value { let w = &self.win; json!([w.dock, w.x, w.y, w.fw, w.fh]) }
    /// the screen's density taken on: the ribbon, the palette, the scroll and the zoom keep their size in points
    fn scale(&mut self) -> R<()> {
        let to = if self.win.scale > 0.0 { self.win.scale } else { 1.0 };
        if to == self.ui { return Ok(()) }
        let k = to / self.ui;
        self.ui = to;
        self.toolbar = self.px(TOOLBAR);
        let palette = self.core(|s| {
            let e = s.editor();
            (e.sp, e.scroll_x, e.scroll_y) = (e.sp * k, e.scroll_x * k, e.scroll_y * k);
            e.version += 1;
            Ok(e.palette)
        })?;
        self.palette(palette);
        Ok(())
    }
    /// the note palette's column, shown or not
    fn palette(&mut self, shown: bool) { self.gutter = if shown { self.px(PALETTE) } else { 0.0 } }
    /// the window as the core takes it
    fn seen(&self) -> R<Value> {
        let shown = self.core(|s| Ok(s.editor().frame.laid))?;
        Ok(json!({ "layout": shown, "w": self.win.w, "h": self.win.h, "gutter": self.gutter, "toolbar": self.toolbar, "ui": self.ui, "docked": self.win.docked() }))
    }
    /// a part of a frame that's the core's (frame.rs's ops): its answer
    fn tick(&mut self, op: &str, mut facts: Value) -> R<Value> {
        facts["op"] = json!(op);
        facts["view"] = self.seen()?;
        facts["log"] = json!(self.slow.on);
        let r = self.core(|s| frame::run(&mut desk(s)?, &facts))?;
        for p in r["parts"].as_array().into_iter().flatten() { self.slow.add(p[0].as_str().unwrap_or(""), p[1].as_f64().unwrap_or(0.0)) }
        Ok(r)
    }
    /// the view scrolled or zoomed (scroll.rs's ops)
    fn scroll(&mut self, op: &str, mut facts: Value) -> R<()> {
        facts["op"] = json!(op);
        facts["view"] = self.seen()?;
        self.core(|s| {
            let h = host().ok_or("no host")?;
            let ed = s.editors.entry(s.editor_id).or_default();
            scroll::run(&facts, ed, h, &s.core.layout, s.core.pages.as_ref())
        })
    }
    /// whether the left button is down (a dialog opened now: its release isn't a press in it)
    fn held(&self) -> bool { self.win.cap & 1 == 1 }

    // ---- an act, and what it leaves to do ----

    /// an act done by its name (asks.rs), with its facts, and what it leaves
    fn act(&mut self, name: &str, mut facts: Value) -> R<Value> {
        let t = Instant::now();
        facts["act"] = json!(name);
        facts["held"] = json!(self.held());
        let r = self.core(|s| asks::act(&mut desk(s)?, &facts))?;
        self.acted(r, name, t)
    }
    /// what an act's answer leaves to do: the score laid out within it taken, a tick kept in view (at the frame's
    /// end, once what it did is laid out: frame.rs's reveal), something done here (run), a menu to pick from at the mouse
    fn acted(&mut self, r: Value, name: &str, t: Instant) -> R<Value> {
        if on(&r["edited"]) {
            self.slow.took(&format!("edit: {}", r["did"].as_str().unwrap_or(name)), t);
            if on(&r["laid"]) { self.tick("look", json!({}))?; }
        }
        if on(&r["to"]) { self.scroll("reveal", json!({ "tick": r["to"] }))? }
        if let Some(run) = r["run"].as_str() { self.run(run, &r["on"])? }
        if on(&r["pick"]) {
            let picked = self.menu(self.win.mx, self.win.my, r["pick"]["menu"].as_str().unwrap_or(""));
            if picked > 0 {
                let mut facts = r["pick"]["facts"].clone();
                if !facts.is_object() { facts = json!({}) }
                facts["picked"] = json!(picked);
                return self.act(r["pick"]["act"].as_str().unwrap_or(""), facts)
            }
        }
        Ok(r)
    }
    /// a popup menu at x, y in the window (gfx.showmenu's text and numbers): the item picked, 0 none
    fn menu(&self, x: f64, y: f64, text: &str) -> c_int {
        shell!(c"ScoreView_ShowMenu", fn(c_int, c_int, Str) -> c_int, x.floor() as c_int, y.floor() as c_int, c(text).as_ptr()).unwrap_or(0)
    }
    /// the banner's message answered: yes (its OK, a question's yes) or no
    fn answer(&mut self, yes: bool) -> R<()> {
        let (t, held) = (Instant::now(), self.held());
        let r = self.core(|s| say(s, &json!({ "op": "answer", "yes": yes, "held": held })))?;
        self.done(&r, t)
    }
    /// ...or a dialog's OK: what the act it was for leaves
    fn done(&mut self, r: &Value, t: Instant) -> R<()> {
        if on(&r["done"]) { self.acted(r["done"].clone(), r["done"]["did"].as_str().unwrap_or("").to_string().as_str(), t)?; }
        Ok(())
    }

    /// What's done here of the ribbon's buttons, its tabs' menus and the keys (`with`: how a setting or a switch is
    /// turned now, saved by the core; export.rs's dialog and drawing list)
    fn run(&mut self, name: &str, with: &Value) -> R<()> {
        if let Some(cmd) = command_of(name) {
            shell!(c"Main_OnCommand", fn(c_int, c_int) -> (), cmd, 0);
            if matches!(name, "undo" | "redo") { self.tick("edited", json!({}))?; }
            return Ok(())
        }
        match name {
            "setup" => {
                let op = json!({ "op": "open", "left": self.held() });
                self.core(|s| setup_acts::call(&mut desk(s)?, &op))?;
            }
            // (Export, the pages as printed: export.rs. The project's file told to the core, the dialog it asks for shown,
            // and with the host's export (macOS's, Linux's) its drawing list made a PDF or PNG pages)
            "export" | "export_parts" => {
                let dir = filled(4096, "", |b, n| { shell!(c"GetProjectPath", fn(*mut c_char, c_int) -> (), b, n); });
                let project = filled(4096, "", |b, n| { shell!(c"EnumProjects", fn(c_int, *mut c_char, c_int) -> *mut c_void, -1, b, n); });
                // (a video: the extension's encoder, and REAPER's render for its sound)
                let video = find(c"ScoreEditor_VideoStart").is_some() && !own_app();
                let mut facts = export_formats();
                facts.as_object_mut().unwrap().extend([("video".into(), json!(video)), ("dir".into(), json!(dir)), ("project".into(), json!(project)),
                                                       ("parts".into(), json!(name == "export_parts"))]);
                self.act("export", facts)?;
            }
            // (a MusicXML file chosen: from the project's folder)
            "import" => {
                let mut ok = false;
                let file = filled(4096, "", |b, _| {
                    ok = shell!(c"GetUserFileNameForRead", fn(*mut c_char, Str, Str) -> bool, b, c"Import MusicXML".as_ptr(), c"".as_ptr()) == Some(true);
                });
                if ok { self.act("import_from", json!({ "path": file }))?; }
            }
            // (MIDI profiles, from MIDI Setup: the file picked, or the folder to offer)
            "profiles_import" => {
                let mut ok = false;
                let file = filled(4096, "", |b, _| {
                    ok = shell!(c"GetUserFileNameForRead", fn(*mut c_char, Str, Str) -> bool, b, c"Import MIDI profiles".as_ptr(), c"json".as_ptr()) == Some(true);
                });
                if ok { self.act("profiles_import", json!({ "path": file }))?; }
            }
            "profiles_export" => {
                let dir = filled(4096, "", |b, n| { shell!(c"GetProjectPath", fn(*mut c_char, c_int) -> (), b, n); });
                self.act("profiles_export", json!({ "all": with["all"], "dir": dir }))?;
            }
            "export_ask" => {
                let text = |k: &str| c(with[k].as_str().unwrap_or(""));
                let (title, captions, mut ok) = (text("title"), text("captions"), false);
                // (the format chosen in the Export panel: the file alone asked for, the format put after it)
                let fields = with["fields"].as_i64().unwrap_or(2) as c_int;
                let typed = filled(8192, with["defaults"].as_str().unwrap_or(""), |b, n| {
                    ok = shell!(c"GetUserInputs", fn(Str, c_int, Str, *mut c_char, c_int) -> bool, title.as_ptr(), fields, captions.as_ptr(), b, n) == Some(true);
                });
                let typed = match with["fmt"].as_str() { Some(f) => format!("{typed}|{f}"), None => typed };
                if ok {
                    // (what it's for, as the core said: export.rs's Subset)
                    let mut facts = json!({ "typed": typed, "pdf": with["pdf"], "png": with["png"], "video": with["video"], "parts": with["parts"] });
                    for k in ["subset", "only", "fmt"] { if !with[k].is_null() { facts[k] = with[k].clone() } }
                    self.act("export_to", facts)?;
                }
            }
            "export_pages" => {
                let made = |f: &mut Value| {
                    let text = |k: &str| c(f[k].as_str().unwrap_or(""));
                    let (list, out, fmt) = (text("list"), text("out"), text("fmt"));
                    f["n"] = json!(shell!(c"ScoreEditor_Export", fn(Str, Str, Str, f64) -> c_int, list.as_ptr(), out.as_ptr(), fmt.as_ptr(), 300.0).unwrap_or(0));
                };
                let mut facts = with.clone();
                // (every part: a file each, but those that couldn't be laid out)
                match facts["files"].as_array_mut() { Some(files) => files.iter_mut().filter(|f| f["list"].is_string()).for_each(made), None => made(&mut facts) }
                self.act("exported", facts)?;
            }
            // (videos: made one after another, a frame at a time: video_step)
            "export_video_soon" => if self.video.is_none() {
                self.video = Some(Videos { files: vec![], at: 0, step: Step::Next, cancel: false, wait: PAINT, pending: Some(with["facts"].clone()) })
            },
            "export_video" => {
                let files = with["files"].as_array().cloned().unwrap_or_default();
                if self.video.is_some() { self.core(|s| { s.editor().say("A video is being exported: wait for it, or cancel it."); Ok(()) })? }
                else if !files.is_empty() { self.video = Some(Videos { files, at: 0, step: Step::Next, cancel: false, wait: 0, pending: None }) }
            }
            "video_cancel" => if let Some(v) = &mut self.video {
                v.cancel = true;
                if v.step == Step::Frames { shell!(c"ScoreEditor_VideoCancel", fn() -> (),); }
            },
            "zoom_in" | "zoom_out" => self.scroll("zoom", json!({ "dir": if name == "zoom_in" { 1 } else { -1 } }))?,
            "dock" => self.window(json!({ "op": "dock" })),
            "open_releases" => update::open(update::RELEASES),
            "manual" => {
                let keys = self.core(|s| Ok(s.editor().keys.clone()))?;
                manual::open(&resources(), self.given()["shortcut"].as_str(), &keys)
            }
            "palette" => { self.palette(on(with)); self.scroll("clamp", json!({}))? }
            "toolbar_button" => toolbar_button(self.cmd, on(with)),
            "perf_log" => {
                self.slow.on = on(with);
                if self.slow.on { console("Score Editor: frames of 50 ms or more are listed here, with their parts.\n") }
            }
            "shortcut" => {
                let (main, section) = (shell!(c"GetMainHwnd", fn() -> *mut c_void,), shell!(c"SectionFromUniqueID", fn(c_int) -> *mut c_void, self.section));
                shell!(c"DoActionShortcutDialog", fn(*mut c_void, *mut c_void, c_int, c_int) -> bool,
                       main.unwrap_or(std::ptr::null_mut()), section.unwrap_or(std::ptr::null_mut()), self.cmd, 0);
            }
            _ => self.left.push(json!({ "run": name, "on": with })),
        }
        Ok(())
    }

    /// what only REAPER knows of the View tab's items: the editor's action, its shortcut, whether its dialog and a
    /// toolbar button can be asked for
    fn given(&self) -> Value {
        let section = (self.cmd != 0).then(|| shell!(c"SectionFromUniqueID", fn(c_int) -> *mut c_void, self.section)).flatten();
        let key = section.filter(|&s| shell!(c"CountActionShortcuts", fn(*mut c_void, c_int) -> c_int, s, self.cmd).unwrap_or(0) > 0).map(|s| {
            filled(256, "", |b, n| { shell!(c"GetActionShortcutDesc", fn(*mut c_void, c_int, c_int, *mut c_char, c_int) -> bool, s, self.cmd, 0, b, n); })
        });
        json!({ "app": own_app(), "cmd": self.cmd != 0, "shortcut": key, "dialog": find(c"DoActionShortcutDialog").is_some(), "button": find(c"ScoreEditor_ToolbarButton").is_some() })
    }

    // ---- the keys and the mouse ----

    /// the key typed (the window's code for it, as gfx.getchar gave them): to the dialog, the radial menu,
    /// Instrument Setup, the Export or the Shortcuts panel or Settings while one is open, else the score's
    fn key(&mut self, key: i64) -> R<()> {
        let (dialog, radial, setup, export, said, video, shortcuts, settings) = self.core(|s| {
            let e = s.editor();
            Ok((e.dialog.is_some(), e.radial.is_some(), e.setup.is_some(), e.export.is_some(), e.said.is_some(), e.video.is_some(),
                e.shortcuts.is_some(), e.settings.is_some()))
        })?;
        // (a video being exported: its modal's, which takes no keys)
        if video { return Ok(()) }
        // (the Shortcuts panel: every key, with its modifiers, since any can be given)
        if shortcuts && !dialog {
            if said && (key == 13 || key == 27) { return self.answer(key == 13) }
            let cap = self.win.cap;
            return self.core(|s| { score_core::shortcuts_panel::key(&mut desk(s)?, key, cap); Ok(()) })
        }
        if settings && !dialog {
            if said && (key == 13 || key == 27) { return self.answer(key == 13) }
            return self.core(|s| { score_core::settings_panel::key(&mut desk(s)?, key); Ok(()) })
        }
        // (Ctrl or Alt with a digit comes as the digit: not theirs)
        if (dialog || radial || setup || export) && (48..=57).contains(&key) && self.win.cap & (4 | 16) != 0 { return Ok(()) }
        if dialog { return self.dialog_key(key) }
        if radial {
            if key == 27 { self.core(|s| { s.editor().close_radial(); Ok(()) })? }
            return Ok(())
        }
        if setup {
            if said && (key == 13 || key == 27) { return self.answer(key == 13) }
            return self.core(|s| setup_acts::call(&mut desk(s)?, &json!({ "op": "key", "c": key })).map(|_| ()))
        }
        if export {
            if said && (key == 13 || key == 27) { return self.answer(key == 13) }
            let t = Instant::now();
            let r = self.core(|s| export_panel::key(&mut desk(s)?, key))?;
            if r.get("did").is_some() { self.acted(r, "export_go", t)?; }
            return Ok(())
        }
        let t = Instant::now();
        let op = json!({ "c": key, "cap": self.win.cap, "mx": self.win.mx, "my": self.win.my, "view": self.seen()? });
        let r = self.core(|s| key_acts::press(&mut desk(s)?, &op))?;
        self.acts(&r, t)?;
        if on(&r["clamp"]) { self.scroll("clamp", json!({}))? }
        Ok(())
    }
    fn acts(&mut self, r: &Value, t: Instant) -> R<()> {
        for a in r["acts"].as_array().into_iter().flatten() { self.acted(a.clone(), a["did"].as_str().unwrap_or(""), t)?; }
        Ok(())
    }
    /// a key in the dialog (asks.rs): OK's act and what it leaves, the clipboard's text put or read
    fn dialog_key(&mut self, key: i64) -> R<()> {
        let t = Instant::now();
        let op = json!({ "op": "key", "c": key, "cap": self.win.cap });
        let a = self.core(|s| asks::dialog(&mut desk(s)?, &op))?;
        match a["act"].as_str() {
            Some("copy") => { shell!(c"ScoreView_SetClipboard", fn(Str) -> bool, c(a["copied"].as_str().unwrap_or("")).as_ptr()); }
            Some("paste") => {
                let text = shell!(c"ScoreView_GetClipboard", fn() -> Str,).map_or(String::new(), |p| unsafe { string(p) });
                let hex: String = text.bytes().map(|b| format!("{b:02x}")).collect();
                if !hex.is_empty() { self.core(|s| asks::dialog(&mut desk(s)?, &json!({ "op": "paste", "text": hex })))?; }
            }
            _ => self.done(&a, t)?,
        }
        Ok(())
    }
    /// the mouse at this frame (mouse_acts.rs), what its acts leave, and the ribbon's menu to pick from
    fn mouse(&mut self) -> R<()> {
        let t = Instant::now();
        let given = if self.win.cap & 3 != 0 { self.given() } else { json!({ "app": own_app() }) };
        let w = &self.win;
        let op = json!({ "mx": w.mx, "my": w.my, "cap": w.cap, "wheel": w.wheel, "hwheel": w.hwheel, "view": self.seen()?, "given": given,
                         "native": self.view.on && self.pages()?, "focus": w.focus || !self.core(|s| Ok(s.editor().radial.is_some()))? });
        (self.win.wheel, self.win.hwheel) = (0.0, 0.0);
        let r = self.core(|s| mouse_acts::frame(&mut desk(s)?, &op))?;
        self.acts(&r, t)?;
        let m = &r["menu"];
        if on(m) {
            let picked = self.menu(m["x"].as_f64().unwrap_or(0.0), m["y"].as_f64().unwrap_or(0.0), m["menu"].as_str().unwrap_or(""));
            if picked > 0 { self.act("menu_item", json!({ "picked": picked }))?; }
        }
        Ok(())
    }

    // ---- the drawing ----

    /// whether there's a score to show, on its pages
    fn pages(&self) -> R<bool> { self.core(|s| Ok(s.editor().frame.laid && s.core.pages.is_some())) }
    /// the score view put in the window (another is made when it's docked or floated), and what was scrolled or
    /// zoomed over it since the last frame taken on
    fn attach(&mut self) -> R<()> {
        let now = host().and_then(|h| h.now()).unwrap_or(0.0);
        let mut there = false;
        if self.view.on || now >= self.view.retry {
            there = shell!(c"ScoreView_Attach", fn() -> bool,) == Some(true);
            if !there {                                             // (asked again in a second; said after a few)
                self.view.retry = now + 1.0;
                self.view.tries += 1;
                if self.view.tries == 5 { console("Score Editor: the score can't be shown in its window. Close it and open it again; if that doesn't help, restart REAPER.\n") }
            }
        }
        if there != self.view.on { self.view = View { on: there, retry: self.view.retry, tries: if there { 0 } else { self.view.tries }, freed: self.view.freed, ..View::default() } }   // (all of it sent afresh)
        if !(there && self.pages()?) { return Ok(()) }
        let (mut x, mut y, mut sp, mut moved) = (0f64, 0f64, 0f64, 0 as c_int);
        shell!(c"ScoreView_GetView", fn(*mut f64, *mut f64, *mut f64, *mut c_int) -> (), &mut x, &mut y, &mut sp, &mut moved);
        if moved != 0 && sp > 0.0 {
            self.scroll("moved", json!({ "x": x, "y": y, "sp": sp }))?;
            self.view.at = Some([x, y, sp]);
        }
        Ok(())
    }
    /// a frame's drawing: the pages in their place, then what the window shows over and around them (above.rs),
    /// each sent when it changes
    fn draw(&mut self) -> R<()> {
        if !self.view.on { return Ok(()) }
        let native = self.pages()?;
        if native { self.draw_pages()? } else { self.rect([0; 4]) }
        let t = Instant::now();
        // (what only REAPER knows: for the View tab's menu, Settings' and the Shortcuts panel's rows)
        let tab = self.core(|s| { let e = s.editor(); Ok(e.ribbon_tab == "view" || e.settings.is_some() || e.shortcuts.is_some()) })?;
        let op = json!({ "native": native, "mx": self.win.mx, "my": self.win.my, "view": self.seen()?, "given": if tab { self.given() } else { json!({ "app": own_app() }) } });
        let r = self.core(|s| overlays(s, &op))?;
        if self.view.overlay.as_deref() != r["text"].as_str() {
            let text = r["text"].as_str().unwrap_or("").to_string();
            shell!(c"ScoreView_SetOverlay", fn(Str) -> (), c(&text).as_ptr());
            self.view.overlay = Some(text);
        }
        if let Some(h) = r["toolbar"].as_f64() { self.toolbar = h }
        self.slow.took("draw: over and around the pages", t);
        Ok(())
    }
    /// where the score goes in the window (none: 0 wide)
    fn rect(&mut self, to: [i32; 4]) {
        if self.view.rect == Some(to) { return }
        shell!(c"ScoreView_SetRect", fn(c_int, c_int, c_int, c_int) -> (), to[0], to[1], to[2], to[3]);
        self.view.rect = Some(to);
    }
    fn draw_pages(&mut self) -> R<()> {
        self.rect([self.gutter, self.toolbar, self.win.w - self.gutter, self.win.h - self.toolbar].map(|v| v as i32));
        let t = Instant::now();
        let (ids, diff) = self.core(|s| { let d = s.editor().show_diff; Ok((send_lines(s, d), d)) })?;
        if !(platform().view_ready)() {                          // (the tests: the view is the window's side's)
            for (k, &id) in ids.iter().enumerate() {
                if shell!(c"ScoreView_HasLine", fn(c_int) -> bool, id) == Some(true) { continue }
                let line = self.core(|s| Ok(s.line(k, diff).unwrap_or("").to_string()))?;
                shell!(c"ScoreView_SetLine", fn(c_int, Str) -> (), id, c(&line).as_ptr());
            }
        }
        self.slow.took("draw: the core's lines", t);
        let t = Instant::now();
        let (scene, at) = self.scene(&ids)?;
        if self.view.scene.as_ref() != Some(&scene) {
            shell!(c"ScoreView_SetScene", fn(Str) -> (), c(&scene).as_ptr());
            self.view.scene = Some(scene);
        }
        if self.view.at != Some(at) {
            shell!(c"ScoreView_SetView", fn(f64, f64, f64) -> (), at[0], at[1], at[2]);
            self.view.at = Some(at);
        }
        self.slow.took("draw: scene", t);
        Ok(())
    }
    /// The scene (the pages as the window has them, their zoom's limits, the ground, the paper, each page's own
    /// drawing, the lines in their places by id), and the scroll and zoom
    fn scene(&mut self, ids: &[i32]) -> R<(String, [f64; 3])> {
        let (gap, pad, ui, kept) = (self.px(GAP), self.px(PAD), self.ui, self.view.pages.take());
        let (text, at, pages) = self.core(|s| {
            let (laid, at) = { let e = s.editor(); (e.frame.count, [e.scroll_x, e.scroll_y, e.sp]) };
            let pages = match kept.filter(|k| k.0 == laid) {
                Some(k) => k,
                None => (laid, (1..=s.core.pages.as_ref().map_or(0, |p| p.count)).map(|i| page_drawing(s, i)).collect()),
            };
            let pg = s.core.pages.as_ref().ok_or("no pages")?;
            let mut out = vec![format!("G {} {:.4} {:.4} {gap} {pad} {:.4} {:.4} {:.4}", pg.count, pg.paper.w, pg.paper.h, pg.space, 1.5 * ui, 30.0 * ui),
                               format!("B {:.4} {:.4} {:.4}", GROUND[0], GROUND[1], GROUND[2]), "W 1 1 1".into(), "S 0 0 0 0.35".into()];
            for (i, d) in pages.1.iter().enumerate() { out.push(format!("P {}\n{d}", i + 1)) }
            for (sy, id) in pg.systems.iter().zip(ids) { out.push(format!("I {} {:.4} {:.4} {id}", sy.page, pg.paper.margin, pg.paper.margin + sy.y * pg.space)) }
            Ok((out.join("\n") + "\n", at, pages))
        })?;
        self.view.pages = Some(pages);
        Ok((text, at))
    }

    // ---- a frame ----

    /// a frame's start: the window's state (false: it's closed), the project looked at, the score view
    fn begin(&mut self) -> R<bool> {
        let t = Instant::now();
        self.slow.began = Some(t);
        self.slow.parts.clear();
        self.window(json!({ "op": "frame" }));
        if !self.win.open { return Ok(false) }
        self.scale()?;                                           // (moved to a screen of another density)
        self.slow.took("frame: the window", t);
        self.tick("begin", json!({}))?;
        let t = Instant::now();
        self.attach()?;
        self.slow.took("frame: the native view's scroll and zoom", t);
        self.video_step()?;
        // (a video being exported: the score neither scrolled nor zoomed under its modal)
        let lock = self.video.is_some();
        if lock != self.locked { shell!(c"ScoreView_SetLocked", fn(bool) -> (), lock); self.locked = lock }
        Ok(true)
    }
    /// ...the key typed, the mouse
    fn input(&mut self) -> R<()> {
        let t = Instant::now();
        if self.win.key > 0 { self.key(self.win.key)? }
        self.mouse()?;
        self.slow.took("input (keys, mouse, their edits)", t);
        Ok(())
    }
    /// ...what they did laid out, what a frame steps, and what's new drawn: whether something was
    fn end(&mut self) -> R<bool> {
        let native = self.view.on && self.pages()?;
        // (the trackpad's pinch: macOS's extension collects it; on Windows it comes as Ctrl+wheel)
        let facts = json!({ "mx": self.win.mx, "my": self.win.my, "cap": self.win.cap, "dock": self.win.dock, "native": self.view.on,
                            "pinch": shell!(c"ScoreEditor_Pinch", fn() -> f64,), "window": self.place(),
                            "panning": native && shell!(c"ScoreView_Panning", fn() -> bool,) == Some(true) });
        let draw = on(&self.tick("end", facts)?["draw"]);
        let t = Instant::now();
        if draw {
            self.draw()?;
            self.slow.took("draw (all)", t);
        } else if native {
            // (what the last score laid out let go, freed in a frame that draws nothing)
            let laid = self.core(|s| { let n = s.editor().frame.count; if self.view.freed != Some(n) { s.core.idle() } Ok(n) })?;
            self.view.freed = Some(laid);
            self.slow.took("frame: what's let go freed", t);
        }
        if let Some(line) = self.slow.frame() { console(&line) }
        Ok(draw)
    }
    /// a newer Ravel found (update.rs): put to the user in a popup, once it has nothing else to say and no
    /// dialog is open; its yes opens the releases page
    fn newer(&mut self) -> R<()> {
        self.core(|s| {
            let e = s.editor();
            if e.said.is_some() || e.dialog.is_some() || e.video.is_some() { return Ok(()) }
            if let Some((latest, running)) = update::take() {
                let asked = asks::Asked { act: "own".into(), facts: json!({ "run": "open_releases" }) };
                e.ask_popup("Update available", &update::text(&latest, running), "Download", Some(asked));
            }
            Ok(())
        })
    }
    /// a frame whole (false: its window is closed)
    /// the videos being made taken on: the next one's banner shown (its sound rendered at the next frame: REAPER's
    /// render holds everything till it's done), its sound rendered and its frames started, how far they are shown;
    /// once all are done, the user told
    fn video_step(&mut self) -> R<()> {
        let Some(mut v) = self.video.take() else { return Ok(()) };
        // (cancelled before its pages were laid out: nothing done)
        if v.pending.is_some() && v.cancel {
            self.core(|s| { s.editor().video_progress(None); Ok(()) })?;
            self.act("exported", json!({ "files": [], "cancelled": true }))?;
            return Ok(())
        }
        if v.wait > 0 { v.wait -= 1; self.video = Some(v); return Ok(()) }
        // (the pages laid out, each video's film made: export_video's, the videos then made)
        if let Some(facts) = v.pending.take() {
            self.act("export_to", facts)?;
            if self.video.is_none() { self.core(|s| { s.editor().video_progress(None); Ok(()) })? }
            return Ok(())
        }
        let n = v.files.len();
        let mut banner = None;
        while v.at < n {
            let f = v.files[v.at].clone();
            let done = |v: &mut Videos, why: Option<String>| {
                match why { Some(w) => v.files[v.at]["why"] = json!(w), None => v.files[v.at]["n"] = json!(1) }
                v.at += 1;
                v.step = Step::Next;
            };
            if f["why"].is_string() { v.at += 1; continue }
            if v.cancel && v.step != Step::Frames { done(&mut v, Some("cancelled".into())); continue }
            let name = f["name"].as_str().map_or("the score".to_string(), String::from);
            let title = if n > 1 { format!("Exporting videos ({} of {n})", v.at + 1) } else { "Exporting the video".into() };
            let shown = |text: String, done: Option<f64>| Some(export_panel::Progress { title: title.clone(), text, done, left: false });
            let word = |k: &str| c(f[k].as_str().unwrap_or(""));
            match v.step {
                Step::Next => {
                    banner = shown(format!("Rendering the sound of {name}..."), None);
                    v.step = Step::Sound;
                    v.wait = PAINT;
                    break
                }
                Step::Sound => {
                    let wav = video_wav();
                    let (start, end) = (f["start"].as_f64().unwrap_or(0.0), f["end"].as_f64().unwrap_or(0.0));
                    let rendered = host().is_some_and(|h| {
                        let solo: Option<Vec<score_host::Track>> = f["solo"].as_array().map(|l| l.iter().filter_map(|i| h.track_at(i.as_i64()? as i32)).collect());
                        h.render_audio(&wav, start, end, solo.as_deref())
                    });
                    if !rendered { done(&mut v, Some("its sound couldn't be rendered".into())); continue }
                    let (list, film, out, wav) = (word("list"), word("film"), word("out"), c(&wav));
                    if shell!(c"ScoreEditor_VideoStart", fn(Str, Str, Str, Str) -> c_int, list.as_ptr(), film.as_ptr(), wav.as_ptr(), out.as_ptr()) != Some(1) {
                        let _ = std::fs::remove_file(video_wav());
                        done(&mut v, Some("its frames couldn't be started".into()));
                        continue
                    }
                    v.step = Step::Frames;
                    banner = shown(format!("Drawing the frames of {name}: 0%"), Some(0.0));
                    break
                }
                Step::Frames => {
                    let p = shell!(c"ScoreEditor_VideoProgress", fn() -> f64,).unwrap_or(-1.0);
                    if (0.0..=1.0).contains(&p) { banner = shown(format!("Drawing the frames of {name}: {:.0}%", (p * 100.0).floor()), Some(p)); break }
                    let _ = std::fs::remove_file(video_wav());
                    let why = shell!(c"ScoreEditor_VideoError", fn() -> Str,).map(|p| unsafe { string(p) }).filter(|w| !w.is_empty());
                    done(&mut v, match p { 2.0 => None, -2.0 => Some("cancelled".into()), _ => Some(why.unwrap_or_else(|| "the video couldn't be written".into())) });
                }
            }
        }
        if v.at < n {
            if let Some(p) = banner { self.core(|s| { s.editor().video_progress(Some(p)); Ok(()) })? }
            self.video = Some(v);
            return Ok(())
        }
        self.core(|s| { s.editor().video_progress(None); Ok(()) })?;
        self.act("exported", json!({ "files": v.files, "cancelled": v.cancel }))?;
        Ok(())
    }

    fn frame(&mut self) -> R<bool> {
        if !self.begin()? { return Ok(false) }
        self.newer()?;
        self.input()?;
        self.end()?;
        Ok(true)
    }
}

/// where to open the window: its saved place ("dock x y w h"), made visible: a sane size, at least partly on
/// a screen; none: a floating window
fn first_place(saved: Option<&str>) -> (i64, i64, i64, i64, i64) {
    let n: Vec<i64> = saved.unwrap_or("").split_whitespace().filter_map(|v| v.parse().ok()).collect();
    let [d, mut x, mut y, mut w, mut h] = n[..] else { return (0, 120, 120, 1000, 420) };
    if w < 300 || h < 150 { (w, h) = (1000, 420) }
    if d & 1 == 0 {
        let (mut r, at) = ([0 as c_int; 4], [x, y, x + w, y + h].map(|v| v as c_int));
        shell!(c"my_getViewport", fn(*mut c_int, *const c_int, bool) -> (), r.as_mut_ptr(), at.as_ptr(), true);
        let [l, t, r, b] = r.map(i64::from);
        if r > l && b != t {
            let (t, b) = (t.min(b), t.max(b));                   // (macOS: y goes up)
            (w, h) = (w.min(r - l), h.min(b - t));
            if x > r - 100 || x + w < l + 100 || y < t - 20 || y > b - 80 { (x, y) = (l + 80, t + 80) }
        }
    }
    (d, x, y, w, h)
}

// ---- the editors open ----

thread_local! {
    /// by id; one is out while it's doing something
    static APPS: RefCell<HashMap<c_int, App>> = RefCell::new(HashMap::new());
    /// the one the extension runs (0: none)
    static RUNNING: Cell<c_int> = const { Cell::new(0) };
}
/// something done with an editor open; None: there's none such, or it's in the middle of something
fn with_app<T>(id: c_int, f: impl FnOnce(&mut App) -> T) -> Option<T> {
    let mut app = APPS.with(|a| a.borrow_mut().remove(&id))?;
    let r = f(&mut app);
    APPS.with(|a| a.borrow_mut().insert(id, app));
    Some(r)
}

/// its action's state in REAPER, on or not: its toolbar button's and menu item's too
fn lit(cmd: c_int, section: c_int, on: bool) {
    if cmd == 0 { return }
    shell!(c"SetToggleCommandState", fn(c_int, c_int, c_int) -> bool, section, cmd, on as c_int);
    shell!(c"RefreshToolbar2", fn(c_int, c_int) -> (), section, cmd);
}
/// REAPER's timer (about 30 times a second), and its quitting: the frames run by it while the editor is open
fn timed(on: bool) {
    type Reg = unsafe extern "C" fn(Str, *mut c_void) -> c_int;
    for (name, f) in [(if on { c"timer" } else { c"-timer" }, frame as extern "C" fn()), (if on { c"atexit" } else { c"-atexit" }, close as extern "C" fn())] {
        if let Some(p) = find(c"plugin_register") { unsafe { std::mem::transmute::<*mut c_void, Reg>(p)(name.as_ptr(), f as *mut c_void); } }
    }
}
/// the editor opened by its action (cmd, section), in the window it had last
fn open(cmd: c_int, section: c_int) -> R<()> {
    with((), |s| s.editors.clear());                             // (the last one's state let go)
    let app = App::open(cmd, section)?;
    RUNNING.set(app.id);
    APPS.with(|a| a.borrow_mut().insert(app.id, app));
    lit(cmd, section, true);
    timed(true);
    Ok(())
}
/// a frame of it; once its window is closed, or it went wrong (said to the user, and in the log), it's closed
extern "C" fn frame() {
    let id = RUNNING.get();
    if id == 0 || modal() { return }
    // (its action, for when an error of its own loses the rest)
    let action = APPS.with(|a| a.borrow().get(&id).map(|a| (a.cmd, a.section)));
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| with_app(id, App::frame)));
    match r {
        Ok(None | Some(Ok(true))) => {}                          // (None: in the middle of one, a menu or a dialog open)
        Ok(Some(Ok(false))) => close(),
        Ok(Some(Err(e))) => { close(); stopped(&e) }
        Err(_) => {
            RUNNING.set(0);
            timed(false);
            if let Some((cmd, section)) = action { lit(cmd, section, false) }
            shell!(c"ScoreView_Detach", fn() -> (),);
            shell!(c"ScoreView_Window", fn(Str) -> Str, c(r#"{"op":"close"}"#).as_ptr());
            stopped("an error of its own");
        }
    }
}
/// it's closed (in the middle of something: once that's done, at its next frame)
extern "C" fn close() {
    let id = RUNNING.get();
    if let Some(mut app) = APPS.with(|a| a.borrow_mut().remove(&id)) {
        RUNNING.set(0);
        timed(false);
        lit(app.cmd, app.section, false);
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| app.close()));
    } else if id != 0 { shell!(c"ScoreView_Window", fn(Str) -> Str, c(r#"{"op":"close"}"#).as_ptr()); }
}
/// The Score Editor's action (the installed script's, Score Editor.lua: cmd, section its own): the editor opened,
/// or closed when it's open. Whether it's open now
#[no_mangle]
pub extern "C" fn ScoreCore_Run(cmd: c_int, section: c_int) -> bool {
    if RUNNING.get() != 0 { close(); return false }
    match std::panic::catch_unwind(|| open(cmd, section)) {
        Ok(Ok(())) => true,
        Ok(Err(e)) => { stopped(&e); false }
        Err(_) => { stopped("an error of its own"); false }
    }
}
/// As REAPER starts (Scripts/__startup.lua, once it has registered the action, cmd). Nothing when the extension has
/// an action of its own (action.rs): an older install's block is still there, and the button would be put twice
#[no_mangle]
pub extern "C" fn ScoreCore_Startup(cmd: c_int) {
    if super::action::command() == 0 { started(cmd) }
}
/// a dialog of REAPER's is up (macOS's extension says: ScoreEditor_Modal), its timer still running under it: as a project
/// loads, its warning about plug-ins it hasn't comes before the project is all there, and a score read then is laid out
/// wrong (its staves' room kept with the project too). The editor waits: it isn't opened, nor a frame run, till it's closed
pub(crate) fn modal() -> bool { shell!(c"ScoreEditor_Modal", fn() -> bool,) == Some(true) }
/// whether the editor is open
pub fn running() -> bool { RUNNING.get() != 0 }
/// the editor closed, if it's open (in the middle of something: once that's done)
pub fn quit() { if running() { close() } }
/// REAPER has started: the action's button put on the main toolbar (REAPER doesn't keep the one the extension puts there;
/// Windows' setup writes one into reaper-menu.ini, which it keeps), and the editor opened, unless the View tab has them
/// switched off (that button then taken off)
pub(crate) fn started(cmd: c_int) {
    let off = |k: &str| host().is_some_and(|h| h.setting_get("ScoreEditor", k).as_deref() == Some("0"));
    if cmd == 0 { return }
    toolbar_button(cmd, !off("toolbar_button"));
    if !off("autostart") && RUNNING.get() == 0 { ScoreCore_Run(cmd, 0); }
}
/// the user told that the editor couldn't open, or stopped
fn stopped(why: &str) {
    note(why);
    let text = format!("The Score Editor closed: {why}.\n\nThe score is in the project as you left it: open the Score Editor again to go on.");
    shell!(c"ShowMessageBox", fn(Str, Str, c_int) -> c_int, c(&text).as_ptr(), c(TITLE).as_ptr(), 0);
}

// ---- the tests' ----

/// The editor for its tests (tests/editor.lua runs it a frame at a time in the fake REAPER; JSON: op, id the
/// editor's, and win, what of the window's state to take as so). Ops: open (cmd, section): { id }; frame, whole
/// or by its parts (part begin, input, end): { open, draw }; close; act (act, facts), key (c), mouse, answer (yes),
/// run (run, on); view: the window as the core takes it; running: the extension's own, { id }. What an act left that
/// isn't the editor's (the tests' own): left; which score is shown, a count (0: none): score; a frame's
/// part, with log on: what of it took time, parts. A Lua chunk; null when it can't be (ScoreCore_Error says)
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_App(json: *const c_char) -> *const c_char {
    let op: Value = serde_json::from_str(&String::from_utf8_lossy(bytes(json))).unwrap_or(Value::Null);
    let r = match op["op"].as_str().unwrap_or("") {
        "running" => Ok(json!({ "id": RUNNING.get() })),
        "open" => {
            let n = |k: &str| op[k].as_i64().unwrap_or(0) as c_int;
            App::open(n("cmd"), n("section")).map(|app| {
                let id = app.id;
                APPS.with(|a| a.borrow_mut().insert(id, app));
                json!({ "id": id })
            })
        }
        name => with_app(op["id"].as_i64().unwrap_or(0) as c_int, |app| {
            if op["win"].is_object() { app.win.take(&op["win"]) }
            let mut out = asked(app, name, &op)?;
            if !out.is_object() { out = json!({}) }
            if !app.left.is_empty() { out["left"] = json!(std::mem::take(&mut app.left)) }
            out["score"] = json!(app.core(|s| { let f = &s.editor().frame; Ok(if f.laid { f.count } else { 0 }) })?);
            Ok(out)
        }).unwrap_or(Err("app: no such editor, or it's busy".into())),
    };
    with(std::ptr::null(), |s| match r {
        Ok(v) => super::give(s, score_core::wire::lua(&v)),
        Err(e) => { s.error = e; std::ptr::null() }
    })
}
fn asked(app: &mut App, name: &str, op: &Value) -> R<Value> {
    Ok(match name {
        "frame" if on(&op["part"]) => {
            let was = app.slow.parts.clone();
            let mut r = match op["part"].as_str().unwrap_or("") {
                "begin" => json!({ "open": app.begin()? }),
                "input" => { app.input()?; json!({ "open": true }) }
                _ => { let draw = app.end()?; app.slow.parts = std::mem::take(&mut app.slow.last); json!({ "open": true, "draw": draw }) }
            };
            r["parts"] = json!(app.slow.parts.iter().filter(|(k, v)| was.get(*k) != Some(*v)).map(|(k, _)| k).collect::<Vec<_>>());
            r
        }
        "frame" => json!({ "open": app.frame()? }),
        "close" => { app.close(); json!({}) }
        "act" => app.act(op["act"].as_str().unwrap_or(""), if op["facts"].is_object() { op["facts"].clone() } else { json!({}) })?,
        "key" => { app.key(op["c"].as_i64().unwrap_or(0))?; json!({}) }
        "mouse" => { app.mouse()?; json!({}) }
        "answer" => { app.answer(op["yes"] == true)?; json!({}) }
        "run" => { app.run(op["run"].as_str().unwrap_or(""), &op["on"])?; json!({}) }
        "log" => { app.slow.on = op["on"] == true; app.slow.least = op["least"].as_f64(); json!({}) }
        "view" => app.seen()?,
        other => return Err(format!("app: no op {other:?}")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn where_it_opens() {
        assert_eq!(first_place(None), (0, 120, 120, 1000, 420), "never opened: a floating window");
        assert_eq!(first_place(Some("1 10 20 640 480")), (1, 10, 20, 640, 480));
        assert_eq!(first_place(Some("0 10 20 200 480")), (0, 10, 20, 1000, 420), "too small to use");
        assert_eq!(first_place(Some("0 10 20")), (0, 120, 120, 1000, 420));
    }

    #[test]
    fn dates() {
        assert_eq!(date(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(date(951_782_400), "2000-02-29 00:00:00 UTC");
        assert_eq!(date(1_798_070_399), "2026-12-23 23:59:59 UTC");
    }

    #[test]
    fn slow_actions_listed() {
        let mut s = Slow { on: true, ..Slow::default() };
        assert_eq!(s.done(0.002), None);
        s.add("edit: transpose", 0.004);
        assert_eq!(s.done(0.005), None, "a quick frame: kept, if the next is slow");
        s.add("rebuild (all)", 0.080);
        assert_eq!(s.done(0.090), None);
        let line = s.done(0.002).unwrap();
        assert_eq!(line, "Score Editor: an action took 95 ms (2 frames): rebuild (all) 80, not timed 15, edit: transpose 4 (ms)\n");
        assert_eq!(s.done(0.012), None);
        assert_eq!(s.done(0.001), None, "under 50 ms: not listed");
        s.on = false;
        assert_eq!(s.done(0.500), None);
    }
}
