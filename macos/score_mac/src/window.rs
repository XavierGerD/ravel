//! The editor's window on macOS (docs/HOSTS.md phase 7 step 5), as score_view's editor_window.rs is
//! Windows': ScoreView_Window's ops and its answer, the mouse and the keys between two frames, and the
//! popup menus. What's AppKit's is hosts/reaper/extension/score_window.m's: the window itself (`Hooks`), and the
//! events, handed here as they come (score_mac_press...).
//!
//! The keys and the modifiers are as REAPER's gfx has them on macOS: Command is gfx.mouse_cap's 4
//! (Windows' Ctrl), Control its 32. The window's size, the mouse and the wheel are in the screen's
//! pixels; the floating window's place (its bottom left: macOS's y goes up) and its size in points, as
//! gfx.dock gave them.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ffi::{c_char, c_void, CString};

use score_core::popup::{self, Entry};
use serde_json::Value;

use score_scene::input::{self, Mouse};

/// the window as AppKit has it now
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Info {
    /// its inside (pixels), the screen's pixels a point
    pub w: f64,
    pub h: f64,
    pub scale: f64,
    /// floating: its bottom left, its inside's size (points)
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

/// what the extension does of it (each may be missing: no window then)
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Hooks {
    /// made: title, docked, the docker, floating: x, y, w, h (points), its ground (0xBBGGRR); whether it was
    pub open: Option<unsafe extern "C" fn(*const c_char, bool, i32, f64, f64, f64, f64, u32) -> bool>,
    pub close: Option<extern "C" fn()>,
    /// false: none's open
    pub info: Option<unsafe extern "C" fn(*mut Info) -> bool>,
    /// (the real REAPER's check: tests/reaper_rt/mac.py) an event as the user's, through REAPER: what ("left",
    /// "right", "wheel", "key", "focus", "close",
    /// "picture", "menu"), down, its place (pixels), the wheel's turn or the key's code, its
    /// characters, without its modifiers, the modifiers
    pub user: Option<unsafe extern "C" fn(*const c_char, bool, f64, f64, i32, *const c_char, *const c_char, u32)>,
}
impl Hooks {
    pub const NONE: Hooks = Hooks { open: None, close: None, info: None, user: None };
}

/// how it's to be made again (docked or floated): its title, its ground
#[derive(Default)]
struct Made {
    title: String,
    bg: u32,
}

thread_local! {
    static MOUSE: Cell<Mouse> = const { Cell::new(Mouse { held: 0, pressed: 0, wheel: 0, hwheel: 0, keys: None }) };
    static KEYS: RefCell<VecDeque<(i64, u32)>> = const { RefCell::new(VecDeque::new()) };
    /// the docker it was last in; where it floats, kept while it's docked
    static DOCKER: Cell<i32> = const { Cell::new(0) };
    static FLOAT: Cell<(i32, i32, i32, i32)> = const { Cell::new((120, 120, 1000, 420)) };
    static MADE: RefCell<Made> = RefCell::new(Made::default());
    /// (the real REAPER's check: the mouse's place from now on)
    static TEST_AT: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
    static ANSWER: RefCell<CString> = RefCell::new(CString::default());
}

fn hooks() -> Hooks {
    crate::hooks().window
}
fn info() -> Option<Info> {
    let mut i = Info::default();
    unsafe { hooks().info?(&mut i) }.then_some(i)
}
fn mouse(f: impl FnOnce(&mut Mouse)) {
    let mut m = MOUSE.get();
    f(&mut m);
    MOUSE.set(m);
}
fn cstr(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

/// its state (`take`: a frame's, what came since the last one handed over: editor_window.rs's `state`)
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
    let (mx, my) = TEST_AT.get().unwrap_or((i.mx.floor() as i32, i.my.floor() as i32));
    let over = i.over || TEST_AT.get().is_some();
    Some(input::State {
        w: r(i.w),
        h: r(i.h),
        scale: if i.scale > 0.0 { i.scale } else { 1.0 },
        dock: input::dock_value(i.docker, DOCKER.get()),
        float: FLOAT.get(),
        visible: i.visible,
        painted: 0,
        mx,
        my,
        cap: input::cap(buttons, keys.unwrap_or(i.keys), i.focus || keys.is_some(), over),
        wheel,
        hwheel,
        focus: i.focus,
        over,
        key: key.map_or(0, |k| k.0),
        menu: None,
    })
}

fn open(o: &input::Open) {
    close();
    MOUSE.set(Mouse::default());
    KEYS.with(|q| q.borrow_mut().clear());
    DOCKER.set(o.docker);
    FLOAT.set((o.x, o.y, o.w, o.h));
    MADE.with(|m| *m.borrow_mut() = Made { title: o.title.clone(), bg: o.bg });
    if let Some(f) = hooks().open {
        unsafe { f(cstr(&o.title).as_ptr(), o.docked, o.docker, o.x as f64, o.y as f64, o.w as f64, o.h as f64, o.bg) };
    }
}
fn close() {
    if let Some(f) = hooks().close {
        f()
    }
}

/// (the real REAPER's check) an op as the user's: "user_mouse" (button, down, or wheel; x, y: the mouse's place
/// from now on, until "free"), "user_key" (code: macOS's of the key; chars, plain: its characters, and without
/// its modifiers), "user_focus" (REAPER in front, the keyboard's focus in the window), "user_close", "user_picture" (chars: the PNG's path), "user_menu" (pick: the item picked in
/// the next menu shown, 0: closed); keys: the modifiers with it
fn user(op: &str, v: &Value) {
    let flag = |k: &str| v[k].as_bool().unwrap_or(false);
    let text = |k: &str| cstr(v[k].as_str().unwrap_or(""));
    if let (Some(x), Some(y)) = (v["x"].as_f64(), v["y"].as_f64()) {
        TEST_AT.set(Some((x.round() as i32, y.round() as i32)));
    }
    if flag("free") {
        TEST_AT.set(None);
    }
    let (what, n) = match op {
        "user_key" => ("key".to_string(), input::int(v, "code", 0)),
        "user_close" => ("close".to_string(), 0),
        "user_focus" => ("focus".to_string(), 0),
        "user_menu" => ("menu".to_string(), input::int(v, "pick", 0)),
        "user_picture" => ("picture".to_string(), 0),
        _ if v["wheel"].is_number() => ("wheel".to_string(), input::int(v, "wheel", 0)),
        _ => (v["button"].as_str().unwrap_or("").to_string(), 0),
    };
    let (x, y) = TEST_AT.get().unwrap_or((0, 0));
    if let (Some(f), false) = (hooks().user, what.is_empty()) {
        unsafe {
            f(cstr(&what).as_ptr(), flag("down"), x as f64, y as f64, n, text("chars").as_ptr(), text("plain").as_ptr(), input::int(v, "keys", 0) as u32)
        }
    }
}

/// ScoreView_Window's answer to `json` (its ops: editor_window.rs)
pub fn op(json: &str) -> String {
    let v: Value = serde_json::from_str(json).unwrap_or(Value::Null);
    let op = v["op"].as_str().unwrap_or("");
    match op {
        "open" => {
            if info().is_none() {
                open(&input::parse_open(&v));
            }
        }
        "dock" => {
            if let Some(s) = state(false) {
                let (x, y, w, h) = FLOAT.get();
                let (title, bg) = MADE.with(|m| { let m = m.borrow(); (m.title.clone(), m.bg) });
                open(&input::Open { title, docked: s.dock & 1 == 0, docker: DOCKER.get(), x, y, w, h, bg });
            }
        }
        "close" => close(),
        "user_mouse" | "user_key" | "user_focus" | "user_close" | "user_picture" | "user_menu" => user(op, &v),
        _ => {}
    }
    input::state_text(state(op == "open" || op == "frame").as_ref())
}

// ---- the keys ----

/// a key as Windows numbers it (input.rs's `key_code` takes that), from macOS's code for it (the place it has on
/// any layout) and the character it types without its modifiers
pub fn vk(code: u16, plain: u32) -> u16 {
    const DIGITS: [u16; 10] = [29, 18, 19, 20, 21, 23, 22, 26, 28, 25];
    const PAD: [u16; 10] = [82, 83, 84, 85, 86, 87, 88, 89, 91, 92];
    const F: [u16; 12] = [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111];
    let at = |keys: &[u16]| keys.iter().position(|&k| k == code).map(|i| i as u16);
    if let Some(i) = at(&DIGITS) { return 0x30 + i }
    if let Some(i) = at(&PAD) { return 0x60 + i }
    if let Some(i) = at(&F) { return 0x70 + i }
    match code {
        115 => 0x24,                              // Home, Up, Page Up, Left, Right, End, Down, Page Down, Help (Insert), Delete
        126 => 0x26,
        116 => 0x21,
        123 => 0x25,
        124 => 0x27,
        119 => 0x23,
        125 => 0x28,
        121 => 0x22,
        114 => 0x2D,
        117 => 0x2E,
        36 | 76 => 0x0D,                          // Return, Enter; Backspace, Tab, Esc
        51 => 0x08,
        48 => 0x09,
        53 => 0x1B,
        _ => match char::from_u32(plain).map(|c| c.to_ascii_uppercase()) {
            Some(c @ 'A'..='Z') => c as u16,
            Some('[') => 0xDB,
            Some(']') => 0xDD,
            _ => 0,
        },
    }
}

/// the codes a key pressed gives, as gfx.getchar gave them: its own, else its characters (Command with a
/// letter: 1-26; Option with one: 256 + it)
pub fn codes(code: u16, chars: &str, plain: &str, keys: u32, repeat: bool) -> Vec<i64> {
    let vk = vk(code, plain.chars().next().map_or(0, |c| c as u32));
    let (command, option) = (keys & 4 != 0, keys & 16 != 0);
    if let Some(c) = input::key_code(vk, command, option, repeat) {
        return vec![c];
    }
    // (a digit held with Command or Option: once a press)
    if (command || option) && matches!(vk, 0x30..=0x39 | 0x60..=0x69) {
        return vec![];
    }
    // (F700-F8FF: AppKit's own, for keys that type nothing)
    chars.chars().map(|c| c as u32).filter(|c| !(0xF700..=0xF8FF).contains(c)).filter_map(input::char_code).collect()
}

/// a key macOS or REAPER keeps: Command with Q, ` or (no Shift) H
pub fn theirs(plain: &str, keys: u32) -> bool {
    keys & 4 != 0 && keys & 16 == 0 && match plain.chars().next().map(|c| c.to_ascii_lowercase()) {
        Some('q' | '`') => true,
        Some('h') => keys & 8 == 0,
        _ => false,
    }
}

// ---- what AppKit hands over ----

/// a button (gfx.mouse_cap's bit) pressed or let go, with the modifiers held
#[no_mangle]
pub extern "C" fn score_mac_press(button: u32, down: bool, keys: u32) {
    mouse(|m| if down { m.press(button, keys) } else { m.release(button, keys) })
}
/// the wheel turned (120 a notch), up and to the right
#[no_mangle]
pub extern "C" fn score_mac_turn(up: f64, across: f64, keys: u32) {
    mouse(|m| {
        for (d, a) in [(up, false), (across, true)] {
            if d != 0.0 && d.is_finite() { m.turn(d.round() as i32, a, keys) }
        }
    })
}
/// a menu, or another window, took the mouse: no button held any more
#[no_mangle]
pub extern "C" fn score_mac_lost() {
    mouse(Mouse::lost)
}
/// a key pressed in the window: whether it's the window's (else it's REAPER's or macOS's)
#[no_mangle]
pub unsafe extern "C" fn score_mac_key(code: u16, chars: *const c_char, plain: *const c_char, keys: u32, repeat: bool) -> bool {
    let (chars, plain) = (crate::text(chars), crate::text(plain));
    if theirs(plain, keys) {
        return false;
    }
    for c in codes(code, chars, plain, keys, repeat) {
        KEYS.with(|q| input::queue_key(&mut q.borrow_mut(), c, keys));
    }
    true
}
/// ScoreView_Window (its answer kept until the next)
#[no_mangle]
pub unsafe extern "C" fn score_mac_window(json: *const c_char) -> *const c_char {
    let text = std::panic::catch_unwind(|| op(crate::text(json))).unwrap_or_else(|_| r#"{"open":false}"#.into());
    ANSWER.with(|a| {
        *a.borrow_mut() = cstr(&text);
        a.borrow().as_ptr()
    })
}

/// a menu's items (gfx.showmenu's text: popup.rs), each handed to add in turn: what (0 a separator, 1 an item, 2 a
/// submenu's start, 3 its end), its number, grayed, checked, its label (a tab before its shortcut)
pub type AddItem = unsafe extern "C" fn(*mut c_void, i32, i32, bool, bool, *const c_char);
#[no_mangle]
pub unsafe extern "C" fn score_mac_menu(menu: *const c_char, ctx: *mut c_void, add: AddItem) {
    unsafe fn all(entries: &[Entry], ctx: *mut c_void, add: AddItem) {
        for e in entries {
            match e {
                Entry::Separator => add(ctx, 0, 0, false, false, c"".as_ptr()),
                Entry::Item { label, number, grayed, checked } => add(ctx, 1, *number as i32, *grayed, *checked, cstr(label).as_ptr()),
                Entry::Submenu { label, entries } => {
                    add(ctx, 2, 0, false, false, cstr(label).as_ptr());
                    all(entries, ctx, add);
                    add(ctx, 3, 0, false, false, c"".as_ptr());
                }
            }
        }
    }
    all(&popup::parse(crate::text(menu)), ctx, add)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_as_gfx_gave_them_on_macos() {
        let k = |code, chars: &str, plain: &str, keys| codes(code, chars, plain, keys, false);
        assert_eq!(k(0, "a", "a", 0), [97]);
        assert_eq!(k(0, "A", "A", 8), [65]);
        assert_eq!((k(6, "z", "z", 4), k(6, "z", "Z", 4 | 8)), (vec![26], vec![26]), "Command+Z, Shift or not");
        assert_eq!(k(0, "å", "a", 16), [65 + 256], "Option+A");
        assert_eq!((k(126, "\u{F700}", "\u{F700}", 0), k(123, "\u{F702}", "\u{F702}", 16)), (vec![30064], vec![1818584692]), "Up, Option+Left");
        assert_eq!((k(51, "\u{7f}", "\u{7f}", 0), k(117, "\u{F728}", "\u{F728}", 0)), (vec![8], vec![6579564]), "Backspace, Delete");
        assert_eq!((k(36, "\r", "\r", 0), k(76, "\u{3}", "\u{3}", 0), k(53, "\u{1b}", "\u{1b}", 0)), (vec![13], vec![13], vec![27]));
        // digits: by their place with Command or Option (AZERTY's & is 1), else as typed
        assert_eq!((k(18, "&", "&", 4), k(18, "&", "&", 0), k(85, "3", "3", 4)), (vec![49], vec![38], vec![51]));
        assert_eq!(codes(18, "1", "1", 4, true), [0i64; 0], "held: once a press");
        assert_eq!(codes(123, "", "", 0, true), [1818584692], "an arrow held: again");
        assert_eq!((k(14, "é", "é", 0), k(0, "€", "€", 0)), (vec![233], vec![0x7500_20AC]));
        assert_eq!(k(105, "\u{F710}", "\u{F710}", 0), [0i64; 0], "F13");
        assert_eq!(k(24, "=", "=", 4), [61], "Command+=");
        assert!(theirs("q", 4) && theirs("h", 4) && !theirs("h", 4 | 8) && !theirs("q", 0) && !theirs("s", 4));
    }

    #[test]
    fn a_menu_handed_over() {
        unsafe extern "C" fn add(ctx: *mut c_void, what: i32, n: i32, gray: bool, check: bool, label: *const c_char) {
            (*(ctx as *mut Vec<String>)).push(format!("{what} {n} {gray} {check} {}", crate::text(label)));
        }
        let mut got = Vec::<String>::new();
        unsafe { score_mac_menu(c"a||>sub|#b|<!c\tX".as_ptr(), &mut got as *mut _ as *mut c_void, add) };
        assert_eq!(got, ["1 1 false false a", "0 0 false false ", "2 0 false false sub", "1 2 true false b", "1 3 false true c\tX", "3 0 false false "]);
    }

    #[test]
    fn no_window() {
        assert_eq!(op(r#"{"op":"frame"}"#), r#"{"open":false}"#);
        assert_eq!(op("nonsense"), r#"{"open":false}"#);
    }
}
