//! What the editor's window gives a frame, on either platform (editor_window.rs on Windows, score_mac's
//! window.rs on macOS, which takes this file by its path): the mouse and the keys as gfx gave them, what
//! ScoreView_Window's "open" says, and the window's state in its answer.

use std::collections::VecDeque;

use serde_json::{json, Value};

/// gfx.mouse_cap's buttons
pub const LEFT: u32 = 1;
pub const RIGHT: u32 = 2;
pub const MIDDLE: u32 = 64;

/// The buttons and the wheel as the window's messages leave them between two frames
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mouse {
    /// the buttons held (gfx.mouse_cap's bits)
    pub held: u32,
    /// pressed since the last frame (a click within one frame still seen by it)
    pub pressed: u32,
    /// the wheel turned since the last frame, up and across (120 a notch, as gfx counts it)
    pub wheel: i32,
    pub hwheel: i32,
    /// the keys (gfx.mouse_cap's 4, 8, 16, 32) as they were with the first press since the last
    /// frame, else with the last button or wheel message: the frame sees a press with its own keys,
    /// even when they were let go before the frame came
    pub keys: Option<u32>,
}

impl Mouse {
    pub fn press(&mut self, b: u32, keys: u32) {
        if self.pressed == 0 {
            self.keys = Some(keys);
        }
        self.held |= b;
        self.pressed |= b;
    }
    pub fn release(&mut self, b: u32, keys: u32) {
        if self.pressed == 0 {
            self.keys = Some(keys);
        }
        self.held &= !b;
    }
    /// the capture lost (a menu, another window): no button held any more
    pub fn lost(&mut self) {
        self.held = 0;
    }
    pub fn turn(&mut self, delta: i32, across: bool, keys: u32) {
        if self.pressed == 0 {
            self.keys = Some(keys);
        }
        if across {
            self.hwheel = self.hwheel.saturating_add(delta);
        } else {
            self.wheel = self.wheel.saturating_add(delta);
        }
    }
    /// a frame's: the buttons (held, or pressed since the last frame), the wheel and the keys of
    /// the messages since the last frame (None: none came), taken
    pub fn take(&mut self) -> (u32, i32, i32, Option<u32>) {
        let r = (self.held | self.pressed, self.wheel, self.hwheel, self.keys);
        self.pressed = 0;
        self.wheel = 0;
        self.hwheel = 0;
        self.keys = None;
        r
    }
}

/// gfx.getchar's code for a key with a name ("up", "rght", "f12"): its letters' bytes
pub fn named(s: &[u8]) -> i64 {
    s.iter().fold(0, |c, &b| (c << 8) | b as i64)
}

/// a digit's key (the top row's, the numpad's: the same key on every layout): its digit
fn digit_of(vk: u16) -> Option<i64> {
    match vk {
        0x30..=0x39 => Some(vk as i64 - 0x30),
        0x60..=0x69 => Some(vk as i64 - 0x60),
        _ => None,
    }
}

/// The code a key pressed gives (WM_KEYDOWN, WM_SYSKEYDOWN; `repeat`: held, repeating), as
/// gfx.getchar gives it on Windows, when it gives one: the keys with a name (arrows, Home, End,
/// Page Up and Down, Insert, Delete, F1-F12), Enter, Backspace, Tab and Esc as their codes, Ctrl or
/// Alt with a letter (Ctrl: 1-26, with Shift too; Alt: + 256), Ctrl+[ and Ctrl+] (27, 29); and, which
/// gfx gives none for on Windows, Ctrl or Alt with a digit: the digit, once a press (as
/// ScoreView_DigitsDown gave them; a character the layout types with Ctrl+Alt, AltGr, still comes,
/// as with gfx). Everything else comes as its character (`char_code`).
pub fn key_code(vk: u16, ctrl: bool, alt: bool, repeat: bool) -> Option<i64> {
    let name = match vk {
        0x24 => Some(&b"home"[..]),
        0x26 => Some(&b"up"[..]),
        0x21 => Some(&b"pgup"[..]),
        0x25 => Some(&b"left"[..]),
        0x27 => Some(&b"rght"[..]),
        0x23 => Some(&b"end"[..]),
        0x28 => Some(&b"down"[..]),
        0x22 => Some(&b"pgdn"[..]),
        0x2D => Some(&b"ins"[..]),
        0x2E => Some(&b"del"[..]),
        _ => None,
    };
    if let Some(n) = name {
        return Some(named(n));
    }
    match vk {
        0x70..=0x7B => Some(named(format!("f{}", vk - 0x6F).as_bytes())),
        0x0D | 0x08 | 0x09 | 0x1B => Some(vk as i64),
        0x41..=0x5A if ctrl || alt => Some(if ctrl { vk as i64 - 0x40 } else { vk as i64 } + if alt { 256 } else { 0 }),
        0xDB if ctrl => Some(27),
        0xDD if ctrl => Some(29),
        _ if ctrl || alt => digit_of(vk).filter(|_| !repeat).map(|d| 48 + d),
        _ => None,
    }
}

/// A character typed (WM_CHAR), as gfx.getchar gives it: up to 255 as itself, above as 'u' << 24
/// + it; none for a control character (Ctrl+letter, Enter...: their key gave them) or Delete's (127,
/// Ctrl+Backspace)
pub fn char_code(c: u32) -> Option<i64> {
    match c {
        0..=31 | 127 => None,
        32..=255 => Some(c as i64),
        _ => Some(((b'u' as i64) << 24) + c as i64),
    }
}

/// the keys typed, kept until the frames take them (64 at most, the oldest dropped: gfx's queue)
pub fn queue_key(q: &mut VecDeque<(i64, u32)>, code: i64, keys: u32) {
    if q.len() >= 64 {
        q.pop_front();
    }
    q.push_back((code, keys));
}

/// "open"'s fields
#[derive(Debug, PartialEq)]
pub struct Open {
    pub title: String,
    pub docked: bool,
    pub docker: i32,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub bg: u32,
}

pub fn int(v: &Value, k: &str, default: i32) -> i32 {
    v.get(k).and_then(Value::as_f64).map_or(default, |f| f.round() as i32)
}

/// a colour (r, g, b from 0 to 1) as GDI takes it
pub fn colorref(rgb: &Value) -> Option<u32> {
    let c: Vec<f64> = rgb.as_array()?.iter().filter_map(Value::as_f64).collect();
    if c.len() < 3 {
        return None;
    }
    let b = |f: f64| (f.clamp(0.0, 1.0) * 255.0).round() as u32;
    Some(b(c[0]) | b(c[1]) << 8 | b(c[2]) << 16)
}

pub fn parse_open(v: &Value) -> Open {
    let dock = v.get("dock").and_then(Value::as_f64).map_or(1, |f| f as i64);
    Open {
        title: v.get("title").and_then(Value::as_str).unwrap_or("Score Editor").to_string(),
        docked: dock & 1 == 1,
        docker: ((dock >> 8) & 0xFF) as i32,
        x: int(v, "x", 120),
        y: int(v, "y", 120),
        w: int(v, "w", 1000).max(100),
        h: int(v, "h", 420).max(60),
        bg: v.get("bg").and_then(colorref).unwrap_or(0x0026_2321),
    }
}

/// gfx.dock's state for a window in docker `idx` (-1: floating), the docker it was last in `last`
pub fn dock_value(idx: i32, last: i32) -> i64 {
    if idx >= 0 { 1 | (idx as i64) << 8 } else { (last.max(0) as i64) << 8 }
}

pub struct State {
    pub w: i32,
    pub h: i32,
    pub scale: f64,
    pub dock: i64,
    pub float: (i32, i32, i32, i32),
    pub visible: bool,
    pub painted: u64,
    /// the mouse: its place in the window's inside, gfx.mouse_cap, the wheel since the last frame
    pub mx: i32,
    pub my: i32,
    pub cap: u32,
    pub wheel: i32,
    pub hwheel: i32,
    /// the keyboard's focus in the window, the mouse over it
    pub focus: bool,
    pub over: bool,
    /// the key typed, as gfx.getchar gives it (one a frame; 0: none)
    pub key: i64,
    /// (the real REAPER's check) where "user_menu"'s menu was seen, in the window's inside
    pub menu: Option<(i32, i32)>,
}

pub fn state_text(s: Option<&State>) -> String {
    let Some(s) = s else { return json!({ "open": false }).to_string() };
    let mut v = json!({
        "open": true, "w": s.w, "h": s.h, "scale": s.scale, "dock": s.dock, "x": s.float.0, "y": s.float.1, "fw": s.float.2, "fh": s.float.3,
        "visible": s.visible, "painted": s.painted, "mx": s.mx, "my": s.my, "cap": s.cap, "wheel": s.wheel, "hwheel": s.hwheel,
        "focus": s.focus, "over": s.over, "key": s.key,
    });
    if let Some((x, y)) = s.menu { v["menu"] = json!({ "x": x, "y": y }) }
    v.to_string()
}

/// gfx.mouse_cap: the buttons, with the keys while the window has the focus, the mouse over it or
/// a button held (elsewhere they're another window's)
pub fn cap(buttons: u32, keys: u32, focus: bool, over: bool) -> u32 {
    buttons | if focus || over || buttons != 0 { keys } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_reads_the_gfx_windows_state() {
        let v: Value = serde_json::from_str(r#"{"op":"open","title":"Score Editor","dock":513,"x":40,"y":60.4,"w":1100,"h":420,"bg":[1,0.5,0]}"#).unwrap();
        let o = parse_open(&v);
        assert_eq!(o, Open { title: "Score Editor".into(), docked: true, docker: 2, x: 40, y: 60, w: 1100, h: 420, bg: 0x0000_80FF });
        // floating, last in docker 3; a size too small made usable; no colour: the default
        let v: Value = serde_json::from_str(r#"{"op":"open","dock":768,"x":-5,"y":0,"w":20,"h":10}"#).unwrap();
        let o = parse_open(&v);
        assert!(!o.docked);
        assert_eq!((o.docker, o.x, o.w, o.h, o.bg, o.title.as_str()), (3, -5, 100, 60, 0x0026_2321, "Score Editor"));
    }

    #[test]
    fn dock_state_as_gfx_dock_gives_it() {
        assert_eq!(dock_value(0, 0), 1);
        assert_eq!(dock_value(2, 0), 513);
        assert_eq!(dock_value(-1, 2), 512);
        assert_eq!(dock_value(-1, -1), 0);
    }

    #[test]
    fn the_answer() {
        assert_eq!(state_text(None), r#"{"open":false}"#);
        let s = State { w: 800, h: 400, scale: 1.25, dock: 1, float: (10, 20, 1000, 420), visible: true, painted: 3,
                        mx: -4, my: 30, cap: 5, wheel: 240, hwheel: -120, focus: true, over: false, key: 30064, menu: None };
        let read = |s: &State| serde_json::from_str::<Value>(&state_text(Some(s))).unwrap();
        assert_eq!(read(&s), json!({ "open": true, "w": 800, "h": 400, "scale": 1.25, "dock": 1, "x": 10, "y": 20, "fw": 1000, "fh": 420, "visible": true,
                                     "painted": 3, "mx": -4, "my": 30, "cap": 5, "wheel": 240, "hwheel": -120, "focus": true, "over": false, "key": 30064 }));
        assert_eq!(read(&State { menu: Some((40, -3)), ..s })["menu"], json!({ "x": 40, "y": -3 }));
    }

    #[test]
    fn the_buttons_and_the_wheel_between_frames() {
        let mut m = Mouse::default();
        assert_eq!(m.take(), (0, 0, 0, None));
        // held across frames until let go
        m.press(LEFT, 0);
        assert_eq!(m.take(), (LEFT, 0, 0, Some(0)));
        assert_eq!(m.take(), (LEFT, 0, 0, None));
        m.release(LEFT, 0);
        assert_eq!(m.take(), (0, 0, 0, Some(0)));
        // a click within one frame: seen once, gone the next
        m.press(RIGHT, 0);
        m.release(RIGHT, 0);
        assert_eq!(m.take(), (RIGHT, 0, 0, Some(0)));
        assert_eq!(m.take(), (0, 0, 0, None));
        // two buttons, one let go; the capture lost lets go of the other
        m.press(LEFT, 0);
        m.press(MIDDLE, 0);
        m.release(LEFT, 0);
        assert_eq!(m.take(), (LEFT | MIDDLE, 0, 0, Some(0)));
        assert_eq!(m.take(), (MIDDLE, 0, 0, None));
        m.lost();
        assert_eq!(m.take(), (0, 0, 0, None));
        // the wheel added up until a frame takes it
        m.turn(120, false, 0);
        m.turn(120, false, 0);
        m.turn(-120, true, 0);
        assert_eq!(m.take(), (0, 240, -120, Some(0)));
        assert_eq!(m.take(), (0, 0, 0, None));
    }

    #[test]
    fn a_press_keeps_its_keys_until_its_frame() {
        let mut m = Mouse::default();
        // Ctrl+click, Ctrl let go before the frame: the frame sees the press with Ctrl
        m.press(LEFT, 4);
        m.release(LEFT, 4);
        assert_eq!(m.take(), (LEFT, 0, 0, Some(4)));
        // a press, then a wheel and its release with other keys: the press's
        m.press(LEFT, 8);
        m.turn(120, false, 4);
        m.release(LEFT, 0);
        assert_eq!(m.take(), (LEFT, 120, 0, Some(8)));
        // no press: the last message's (a drag let go with Shift)
        m.press(LEFT, 0);
        m.take();
        m.release(LEFT, 0);
        m.turn(120, false, 8);
        assert_eq!(m.take(), (0, 120, 0, Some(8)));
    }

    #[test]
    fn the_keys_in_the_cap_only_where_the_window_is_concerned() {
        assert_eq!(cap(0, 4 | 8, true, false), 12);
        assert_eq!(cap(0, 4, false, true), 4);
        assert_eq!(cap(LEFT, 8, false, false), LEFT | 8);   // (a drag out of it)
        assert_eq!(cap(0, 4 | 16, false, false), 0);        // (another window's)
    }

    #[test]
    fn the_keys_as_gfx_getchar_gives_them() {
        // the keys with a name, as the editor knows them (KEY_LEFT... in Score Editor.lua, keys.rs)
        let k = |vk: u16| key_code(vk, false, false, false);
        assert_eq!((k(0x25), k(0x27), k(0x26), k(0x28), k(0x24), k(0x2E)),
                   (Some(1818584692), Some(1919379572), Some(30064), Some(1685026670), Some(1752132965), Some(6579564)));
        assert_eq!((k(0x23), k(0x21), k(0x22), k(0x2D)), (Some(named(b"end")), Some(named(b"pgup")), Some(named(b"pgdn")), Some(named(b"ins"))));
        assert_eq!((k(0x70), k(0x7B)), (Some(0x6631), Some(0x663132)));                  // F1, F12
        assert_eq!((k(0x0D), k(0x08), k(0x09), k(0x1B)), (Some(13), Some(8), Some(9), Some(27)));
        // a letter or a digit alone, Space, punctuation: their characters
        assert_eq!((k(0x41), k(0x31), k(0x20), k(0xBE)), (None, None, None, None));
        // Ctrl+letter: 1-26 (Shift doesn't change it: gfx.mouse_cap tells); Alt: + 256
        assert_eq!(key_code(0x5A, true, false, false), Some(26));
        assert_eq!(key_code(0x41, true, false, true), Some(1));                           // (held: repeated)
        assert_eq!(key_code(0x41, false, true, false), Some(65 + 256));
        assert_eq!(key_code(0x41, true, true, false), Some(1 + 256));
        assert_eq!((key_code(0xDB, true, false, false), key_code(0xDD, true, false, false)), (Some(27), Some(29)));
        assert_eq!(key_code(0xDB, false, false, false), None);
        // Ctrl or Alt with a digit (the top row's or the numpad's): the digit, once a press; alone,
        // its character
        assert_eq!(key_code(0x31, true, false, false), Some(49));
        assert_eq!(key_code(0x32, true, true, false), Some(50));
        assert_eq!(key_code(0x37, false, true, false), Some(55));
        assert_eq!(key_code(0x63, true, false, false), Some(51));
        assert_eq!(key_code(0x69, false, true, false), Some(57));
        assert_eq!(key_code(0x31, true, false, true), None);
        // characters: up to 255 as themselves, above 'u' << 24 + it; control characters none
        assert_eq!((char_code(97), char_code(72), char_code(32), char_code(233)), (Some(97), Some(72), Some(32), Some(233)));
        assert_eq!(char_code(0x20AC), Some(0x7500_20AC));
        assert_eq!(char_code(0x1F3B5), Some(0x7501_F3B5));
        assert_eq!((char_code(13), char_code(26), char_code(127)), (None, None, None));
    }

    #[test]
    fn the_keys_kept_until_the_frames_take_them() {
        let mut q = VecDeque::new();
        for c in 0..70 {
            queue_key(&mut q, c, 4);
        }
        assert_eq!(q.len(), 64);
        assert_eq!(q.front(), Some(&(6, 4)));                                             // (the oldest dropped, as gfx's)
    }
}
