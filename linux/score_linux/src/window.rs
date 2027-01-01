//! The editor's window on Linux, as score_win's editor_window.rs is Windows' and score_mac's window.rs macOS':
//! ScoreView_Window's ops and its answer, the mouse and the keys between two frames, what the view takes of them
//! (view.rs). The window itself is its host's (`Shell`): one of SWELL's in REAPER (hosts/reaper/reaper_linux), a
//! GTK window in the app (hosts/app); each hands its events here as they come (`press`, `key`...) and draws it
//! with `paint`.
//!
//! The keys and the modifiers are as REAPER's gfx has them: Ctrl is gfx.mouse_cap's 4, Shift 8, Alt 16, the Super
//! key 32. Sizes and places are in the screen's pixels.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use score_core::popup::Entry;
use score_scene::input::{self, Mouse, Open};
use serde_json::Value;
use tiny_skia::PixmapMut;

use crate::fonts::Fonts;
use crate::view::{self, Nav};

/// the window as its host has it now
#[derive(Clone, Copy, Debug, Default)]
pub struct Info {
    /// its inside (pixels), the screen's pixels a point
    pub w: f64,
    pub h: f64,
    pub scale: f64,
    /// floating: its top left on the screen, its inside's size
    pub x: f64,
    pub y: f64,
    pub fw: f64,
    pub fh: f64,
    /// the mouse's place in its inside, from its top left (pixels)
    pub mx: f64,
    pub my: f64,
    /// the docker it's in (-1: floating)
    pub docker: i32,
    /// the modifiers held now (gfx.mouse_cap's)
    pub keys: u32,
    pub visible: bool,
    pub focus: bool,
    pub over: bool,
}

/// What a host does of the window
pub trait Shell {
    /// made (docked in `o.docker`, or floating where `o` says), or the one there given that place: whether it was
    fn open(&self, o: &Open) -> bool;
    /// taken away
    fn close(&self);
    /// None: none's open
    fn info(&self) -> Option<Info>;
    /// to be drawn again (`paint`), soon
    fn redraw(&self);
    /// a popup menu at (x, y) in the window's inside: the item picked, numbered as gfx.showmenu numbers them; 0 none
    fn menu(&self, x: i32, y: i32, entries: &[Entry]) -> i32;
    fn clipboard(&self) -> Option<String>;
    fn set_clipboard(&self, text: &str) -> bool;
}

/// how it's to be made again (docked or floated): its title, its ground
#[derive(Default)]
struct Made { title: String, bg: u32 }

thread_local! {
    static SHELL: RefCell<Option<Rc<dyn Shell>>> = RefCell::new(None);
    static VIEW: RefCell<view::State> = RefCell::new(view::State::default());
    static FONTS: RefCell<Option<Fonts>> = const { RefCell::new(None) };
    static ATTACHED: Cell<bool> = const { Cell::new(false) };
    static MOUSE: Cell<Mouse> = const { Cell::new(Mouse { held: 0, pressed: 0, wheel: 0, hwheel: 0, keys: None }) };
    static KEYS: RefCell<VecDeque<(i64, u32)>> = const { RefCell::new(VecDeque::new()) };
    /// the docker it was last in; where it floats, kept while it's docked
    static DOCKER: Cell<i32> = const { Cell::new(0) };
    static FLOAT: Cell<(i32, i32, i32, i32)> = const { Cell::new((120, 120, 1000, 420)) };
    static MADE: RefCell<Made> = RefCell::new(Made::default());
}

/// The host's window from now on
pub fn install(shell: Rc<dyn Shell>) { SHELL.set(Some(shell)) }
fn shell() -> Option<Rc<dyn Shell>> { SHELL.with_borrow(|s| s.clone()) }
fn info() -> Option<Info> { shell()?.info() }
fn mouse(f: impl FnOnce(&mut Mouse)) {
    let mut m = MOUSE.get();
    f(&mut m);
    MOUSE.set(m);
}
/// the fonts, as the view draws them (the system's read the first time one is asked for)
pub fn with_fonts<T>(f: impl FnOnce(&mut Fonts) -> T) -> Option<T> {
    FONTS.with(|x| { let mut x = x.try_borrow_mut().ok()?; Some(f(x.get_or_insert_with(|| Fonts::new(true)))) })
}
/// the fonts the view measures and draws with from now on, in place of the system's (a test's, as on any system)
pub fn use_fonts(fonts: Fonts) { FONTS.with(|x| *x.borrow_mut() = Some(fonts)) }
/// the view's state, if it isn't in use already (a host's event arriving while the editor's call holds it)
pub fn with_view<T>(f: impl FnOnce(&mut view::State) -> T) -> Option<T> { VIEW.with(|v| v.try_borrow_mut().ok().map(|mut v| f(&mut v))) }

/// its state (`take`: a frame's, what came since the last one handed over)
fn state(take: bool) -> Option<input::State> {
    let i = info()?;
    let r = |v: f64| v.round() as i32;
    if i.docker >= 0 {
        DOCKER.set(i.docker);
    } else if i.fw >= 1.0 && i.fh >= 1.0 {
        FLOAT.set((r(i.x), r(i.y), r(i.fw), r(i.fh)));
    }
    let (buttons, wheel, hwheel, keys) = if take {
        let mut m = MOUSE.get();
        let t = m.take();
        MOUSE.set(m);
        t
    } else {
        let m = MOUSE.get();
        (m.held | m.pressed, 0, 0, None)
    };
    let key = if take { KEYS.with(|q| q.borrow_mut().pop_front()) } else { None };
    let keys = keys.or(key.map(|k| k.1));
    Some(input::State {
        w: r(i.w),
        h: r(i.h),
        scale: if i.scale > 0.0 { i.scale } else { 1.0 },
        dock: input::dock_value(i.docker, DOCKER.get()),
        float: FLOAT.get(),
        visible: i.visible,
        painted: 0,
        mx: i.mx.floor() as i32,
        my: i.my.floor() as i32,
        cap: input::cap(buttons, keys.unwrap_or(i.keys), i.focus || keys.is_some(), i.over),
        wheel,
        hwheel,
        focus: i.focus,
        over: i.over,
        key: key.map_or(0, |k| k.0),
        menu: None,
    })
}

fn open(o: &Open) {
    close();
    MOUSE.set(Mouse::default());
    KEYS.with(|q| q.borrow_mut().clear());
    DOCKER.set(o.docker);
    FLOAT.set((o.x, o.y, o.w, o.h));
    MADE.set(Made { title: o.title.clone(), bg: o.bg });
    if let Some(s) = shell() { s.open(o); }
}
fn close() {
    ATTACHED.set(false);
    if let Some(s) = shell() { s.close() }
}

/// ScoreView_Window's answer to `json` (its ops: score_win's editor_window.rs)
pub fn op(json: &str) -> String {
    let v: Value = serde_json::from_str(json).unwrap_or(Value::Null);
    let op = v["op"].as_str().unwrap_or("");
    match op {
        "open" => if info().is_none() { open(&input::parse_open(&v)) },
        "dock" => if let Some(s) = state(false) {
            let (x, y, w, h) = FLOAT.get();
            let (title, bg) = MADE.with_borrow(|m| (m.title.clone(), m.bg));
            open(&Open { title, docked: s.dock & 1 == 0, docker: DOCKER.get(), x, y, w, h, bg });
        },
        "close" => close(),
        _ => {}
    }
    input::state_text(state(op == "open" || op == "frame").as_ref())
}

// ---- the view's side of it (ScoreView_*) ----

/// the view put in the window: whether there's one to put it in
pub fn attach() -> bool {
    let there = info().is_some_and(|i| i.visible);
    ATTACHED.set(there);
    there
}
pub fn detach() {
    ATTACHED.set(false);
    with_view(|v| v.set_rect(0, 0, 0, 0));
}
pub fn attached() -> bool { ATTACHED.get() }
/// the view changed by the editor: drawn again
pub fn changed(f: impl FnOnce(&mut view::State)) {
    with_view(f);
    if let Some(s) = shell() { s.redraw() }
}
pub fn show_menu(x: i32, y: i32, menu: &str) -> i32 {
    let entries = score_core::popup::parse(menu);
    mouse(Mouse::lost);
    shell().map_or(0, |s| s.menu(x, y, &entries))
}
pub fn get_clipboard() -> String { shell().and_then(|s| s.clipboard()).unwrap_or_default() }
pub fn set_clipboard(t: &str) -> bool { shell().is_some_and(|s| s.set_clipboard(t)) }

// ---- what the host hands over ----

/// The window drawn into its pixels (all of them: the ground, the score, the window's own drawing)
pub fn paint(px: &mut PixmapMut) {
    let _ = with_fonts(|f| with_view(|v| v.paint(px, f)));
}
/// a button (gfx.mouse_cap's bit) pressed or let go at (x, y), with the modifiers held. The middle button, or the
/// left with Alt, over the score drags the view: then it's the view's alone
pub fn press(button: u32, down: bool, x: f64, y: f64, keys: u32) {
    let pan = button == input::MIDDLE || button == input::LEFT && keys & 16 != 0;
    if down && pan && navigate(Nav::Press { x, y }) { return }
    if !down && with_view(|v| v.panning()).unwrap_or(false) && navigate(Nav::Release) { return }
    mouse(|m| if down { m.press(button, keys) } else { m.release(button, keys) })
}
/// the mouse moved to (x, y): it drags the view, when that's being dragged
pub fn moved(x: f64, y: f64) { if with_view(|v| v.panning()).unwrap_or(false) { navigate(Nav::Move { x, y }); } }
/// the wheel turned at (x, y), in notches (up, to the right), with the modifiers held: over the score it's the
/// view's (scrolled, Ctrl: zoomed), else the editor's
pub fn turn(x: f64, y: f64, up: f64, across: f64, keys: u32) {
    let (ctrl, shift) = (keys & 4 != 0, keys & 8 != 0);
    if (up != 0.0 || across != 0.0) && navigate(Nav::Wheel { x, y, up, across, ctrl, shift }) { return }
    mouse(|m| {
        for (d, a) in [(up, false), (across, true)] {
            if d != 0.0 && d.is_finite() { m.turn((d * 120.0).round() as i32, a, keys) }
        }
    })
}
/// a touchpad's pinch at (x, y): the zoom multiplied
pub fn pinch(x: f64, y: f64, by: f64) { navigate(Nav::Pinch { x, y, by }); }
/// a menu, or another window, took the mouse: no button held any more, no drag
pub fn lost() {
    mouse(Mouse::lost);
    navigate(Nav::Release);
}
fn navigate(n: Nav) -> bool {
    let done = with_view(|v| v.navigate(n)).unwrap_or(false);
    if done { if let Some(s) = shell() { s.redraw() } }
    done
}
/// A key pressed: `vk` as Windows numbers it (0: none such), what it types (its characters, with Shift and AltGr
/// as the layout has them), the modifiers held. The codes as gfx.getchar gives them: input.rs's
pub fn key(vk: u16, text: &str, keys: u32, repeat: bool) {
    let (ctrl, alt) = (keys & 4 != 0, keys & 16 != 0);
    if let Some(c) = input::key_code(vk, ctrl, alt, repeat) {
        KEYS.with(|q| input::queue_key(&mut q.borrow_mut(), c, keys));
        return;
    }
    // (a digit held with Ctrl or Alt: once a press)
    if (ctrl || alt) && matches!(vk, 0x30..=0x39 | 0x60..=0x69) { return }
    for c in text.chars().filter_map(|c| input::char_code(c as u32)) {
        KEYS.with(|q| input::queue_key(&mut q.borrow_mut(), c, keys));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake(RefCell<Option<Info>>, Cell<u32>);
    impl Shell for Fake {
        fn open(&self, o: &Open) -> bool {
            *self.0.borrow_mut() = Some(Info { w: o.w as f64, h: o.h as f64, scale: 1.0, x: o.x as f64, y: o.y as f64, fw: o.w as f64, fh: o.h as f64,
                                              docker: -1, visible: true, focus: true, over: true, ..Info::default() });
            true
        }
        fn close(&self) { *self.0.borrow_mut() = None }
        fn info(&self) -> Option<Info> { *self.0.borrow() }
        fn redraw(&self) { self.1.set(self.1.get() + 1) }
        fn menu(&self, _: i32, _: i32, e: &[Entry]) -> i32 { e.len() as i32 }
        fn clipboard(&self) -> Option<String> { None }
        fn set_clipboard(&self, _: &str) -> bool { false }
    }

    #[test]
    fn a_window_its_mouse_and_keys() {
        assert_eq!(op(r#"{"op":"frame"}"#), r#"{"open":false}"#);
        let fake = Rc::new(Fake(RefCell::new(None), Cell::new(0)));
        install(fake.clone());
        let v: Value = serde_json::from_str(&op(r#"{"op":"open","dock":0,"x":10,"y":20,"w":800,"h":600}"#)).unwrap();
        assert_eq!((v["open"].as_bool(), v["w"].as_i64(), v["dock"].as_i64(), v["x"].as_i64()), (Some(true), Some(800), Some(0), Some(10)));
        assert!(attach());
        press(input::LEFT, true, 5.0, 5.0, 8);
        press(input::LEFT, false, 5.0, 5.0, 8);
        key(0x41, "", 4, false);
        key(0x41, "a", 0, false);
        key(0x35, "5", 4 | 16, false);
        key(0x35, "5", 4 | 16, true);
        let v: Value = serde_json::from_str(&op(r#"{"op":"frame"}"#)).unwrap();
        assert_eq!((v["cap"].as_i64(), v["key"].as_i64()), (Some(1 | 8), Some(1)), "a click within the frame, Shift with it; Ctrl+A");
        let keys: Vec<i64> = (0..3).map(|_| serde_json::from_str::<Value>(&op(r#"{"op":"frame"}"#)).unwrap()["key"].as_i64().unwrap()).collect();
        assert_eq!(keys, [97, 53, 0], "a, Ctrl+Alt+5 once, then none");
        // the wheel over no score: the editor's
        turn(5.0, 5.0, 1.0, 0.0, 0);
        let v: Value = serde_json::from_str(&op(r#"{"op":"frame"}"#)).unwrap();
        assert_eq!(v["wheel"].as_i64(), Some(120));
        assert_eq!(show_menu(0, 0, "a|b|c"), 3);
        op(r#"{"op":"close"}"#);
        assert!(!attached() && info().is_none());
    }
}
