//! The editor's window (docs/HOSTS.md, phase 5 step 2): made by the extension, docked in one of REAPER's
//! dockers (DockWindowAddEx) or floating, owned by REAPER's main window. The editor (score_ffi's app.rs) drives
//! it a frame at a time through ScoreView_Window (JSON in and out):
//!
//! - "open": made as the editor's window was (gfx.dock's state: bit 0 docked, the second byte the
//!   docker; the floating window's place and inside), or the one already open;
//! - "frame": its inside's size, the screen's scale, where it is (docked: in which docker; floating:
//!   its place and inside, kept for when it floats again), whether it's shown, and the score view's
//!   frames drawn; `open` false once it was closed (the docker's close, its own close box): the
//!   editor then ends;
//! - "dock": put in the docker it was last in, or, docked, made to float where it last did (made anew);
//! - "close": taken away;
//! - "user_close": closed as its close box closes it, "user_mouse": a button or the wheel as the
//!   user's, at a place of the test's, "user_keys": Ctrl, Shift or Alt held, "user_key": a key
//!   typed into the window, "user_menu": the next menu shown over it seen (its place answered as
//!   `menu`) and keys typed into it (for the real REAPER's check).
//!
//! The mouse as gfx gives it (chunk 3): "open" and "frame" answer its place in the window's inside
//! (wherever it is, as gfx.mouse_x and gfx.mouse_y follow it), gfx.mouse_cap (the buttons held, or
//! pressed since the last frame: a click within one frame still seen; Ctrl, Shift, Alt and Win as
//! they were with the frame's press, else its last mouse message, else as they are, while the
//! window has the focus, the mouse is over it or a button is held) and the wheel turned since the
//! last frame (but over the score, where the view takes it: window.rs), each frame's taken. A
//! press captures the mouse until its buttons are let go, and takes the keyboard's focus (as the gfx
//! window did); the focus and the mouse over it answered too (gfx.getchar(65536)'s).
//!
//! The keys as gfx.getchar gives them (chunk 4): REAPER's accelerator hook, registered while the
//! window is open (nothing is registered with REAPER at load: a hook there kept REAPER from running
//! Scripts/__startup.lua in the spike's runs), gives the window the keys typed in it, REAPER's own
//! shortcuts left out (as a gfx window's are); each becomes gfx.getchar's code (`key_code`,
//! `char_code`: WDL's eel_lice_key_xlate on Windows), with the modifiers held when it was typed,
//! and "frame" hands over one a frame, as gfx.getchar does (a queue of 64, as gfx's). Unlike gfx,
//! Ctrl or Alt with a digit gives the digit (gfx gives none on Windows: ScoreView_DigitsDown read
//! them), each press once; a character the layout types with AltGr still comes after it.
//!
//! The score view goes in it and covers it (window.rs).

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ffi::{c_char, c_int, c_void, CString};
use std::ptr::addr_of_mut;
use std::sync::OnceLock;

use serde_json::{json, Value};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{BOOL, COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetFocus, GetKeyState, GetKeyboardState, MapVirtualKeyW, ReleaseCapture, SetCapture, SetFocus, SetKeyboardState,
    VkKeyScanW, MAPVK_VK_TO_VSC, VIRTUAL_KEY, VK_CONTROL, VK_F4, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RWIN,
    VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::*;

use score_scene::input::*;

const CLASS: PCWSTR = w!("ScoreEditorWindow");
/// the docker's key for the window (REAPER keeps the docker it was last in under it)
const IDENT: &std::ffi::CStr = c"ScoreEditor";

type Raw = *mut c_void;

/// REAPER's functions the window uses (its C API)
#[derive(Default)]
struct Api {
    main: usize,
    /// plugin_register (the accelerator hook, while the window is open)
    register: Option<unsafe extern "C" fn(*const c_char, *mut c_void) -> c_int>,
    dock_add: Option<unsafe extern "C" fn(Raw, *const c_char, *const c_char, bool)>,
    dock_remove: Option<unsafe extern "C" fn(Raw)>,
    dock_activate: Option<unsafe extern "C" fn(Raw)>,
    dock_is_child: Option<unsafe extern "C" fn(Raw, *mut bool) -> c_int>,
    dock_update_id: Option<unsafe extern "C" fn(*const c_char, c_int)>,
}

static API: OnceLock<Api> = OnceLock::new();

fn api() -> &'static Api {
    API.get_or_init(Api::default)
}

unsafe fn find<T: Copy>(get: unsafe extern "C" fn(*const c_char) -> *mut c_void, name: &str) -> Option<T> {
    let c = CString::new(name).ok()?;
    let p = get(c.as_ptr());
    if p.is_null() { None } else { Some(std::mem::transmute_copy::<*mut c_void, T>(&p)) }
}

/// REAPER's functions found (the plugin's entry)
pub fn load(
    get: unsafe extern "C" fn(*const c_char) -> *mut c_void,
    register: unsafe extern "C" fn(*const c_char, *mut c_void) -> c_int,
    main: Raw,
) {
    unsafe {
        let a = Api {
            main: main as usize,
            register: Some(register),
            dock_add: find(get, "DockWindowAddEx"),
            dock_remove: find(get, "DockWindowRemove"),
            dock_activate: find(get, "DockWindowActivate"),
            dock_is_child: find(get, "DockIsChildOfDock"),
            dock_update_id: find(get, "Dock_UpdateDockID"),
        };
        let _ = API.set(a);
    }
}

thread_local! {
    static HINST: Cell<isize> = const { Cell::new(0) };
    static WIN: Cell<isize> = const { Cell::new(0) };
    /// closed by the user (its close box, the docker's): the script ends at its next frame
    static CLOSED: Cell<bool> = const { Cell::new(false) };
    /// in a docker (DockWindowAddEx): taken out of it before it's destroyed
    static IN_DOCK: Cell<bool> = const { Cell::new(false) };
    /// the docker it was last in (gfx.dock's second byte)
    static DOCKER: Cell<i32> = const { Cell::new(0) };
    /// floating: its top left on the screen, its inside's size (kept while it's docked)
    static FLOAT: Cell<(i32, i32, i32, i32)> = const { Cell::new((120, 120, 1000, 420)) };
    static BG: Cell<u32> = const { Cell::new(0x0026_2321) };
    static TITLE: RefCell<String> = const { RefCell::new(String::new()) };
    /// the buttons and the wheel since the last frame
    static MOUSE: Cell<Mouse> = const { Cell::new(Mouse { held: 0, pressed: 0, wheel: 0, hwheel: 0, keys: None }) };
    /// the mouse's last place in the window's inside (kept when the cursor can't be read)
    static AT: Cell<(i32, i32)> = const { Cell::new((-1, -1)) };
    /// (the real REAPER's check: the mouse's place in the window's inside, "user_mouse"'s x and y,
    /// in place of the cursor's)
    static TEST_AT: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
    /// the keys typed, not yet handed over: gfx.getchar's code, the modifiers held (as
    /// gfx.mouse_cap has them)
    static KEYS: RefCell<VecDeque<(i64, u32)>> = const { RefCell::new(VecDeque::new()) };
    /// a character's first half (UTF-16), waiting for its second
    static HIGH: Cell<u16> = const { Cell::new(0) };
    /// REAPER's accelerator hook registered
    static HOOKED: Cell<bool> = const { Cell::new(false) };
    /// (the real REAPER's check, "user_menu") the keys for the next menu shown, the frames waited
    /// for it, where it was seen (its top left in the window's inside)
    static MENU_KEYS: RefCell<Option<Vec<u16>>> = const { RefCell::new(None) };
    static MENU_WAIT: Cell<u32> = const { Cell::new(0) };
    static MENU_AT: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
}

/// Ravel's own app's window (hosts/app): a main window of its own (in the taskbar, minimized and maximized), with
/// the app's menu bar, its icon, its close box asking the app first, in place of one REAPER owns
#[derive(Clone, Copy)]
pub struct Own {
    /// its menu bar, made anew each time the window is (destroyed with it)
    pub menu: fn() -> HMENU,
    pub icon: HICON,
    /// a command of the menu bar
    pub command: fn(u16),
    /// its close box (Alt+F4): whether it may close (the file saved, or not to be)
    pub closing: fn() -> bool,
    /// a menu of the bar about to open: its items brought up to date
    pub opening: fn(HMENU),
}

thread_local! {
    static OWN: Cell<Option<Own>> = const { Cell::new(None) };
}

/// The window from now on the app's own (`Own`)
pub fn own(o: Own) {
    OWN.set(Some(o))
}

/// (the real REAPER's check) the timer that looks for the menu shown over the window
const MENU_TIMER: usize = 0x5E5;

// ---- the mouse, as gfx gives it ----

fn mouse(f: impl FnOnce(&mut Mouse)) {
    let mut m = MOUSE.get();
    f(&mut m);
    MOUSE.set(m);
}

fn key_down(vk: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(vk.0 as i32) < 0 }
}

/// gfx.mouse_cap's keys now (REAPER's thread's state, as the view reads them: window.rs): Ctrl 4,
/// Shift 8, Alt 16, Win 32
fn modifiers() -> u32 {
    [(VK_CONTROL, 4), (VK_SHIFT, 8), (VK_MENU, 16), (VK_LWIN, 32), (VK_RWIN, 32)]
        .into_iter()
        .filter(|&(vk, _)| key_down(vk))
        .fold(0, |m, (_, b)| m | b)
}

/// the keys with a mouse message: Ctrl and Shift as it has them (MK_CONTROL, MK_SHIFT), Alt and
/// Win as they were when it came
pub fn message_keys(wp: WPARAM, alt: bool, win: bool) -> u32 {
    let mk = wp.0 & 0xFFFF;
    (if mk & 0x8 != 0 { 4 } else { 0 }) | (if mk & 0x4 != 0 { 8 } else { 0 }) | (if alt { 16 } else { 0 }) | (if win { 32 } else { 0 })
}

fn keys_of(wp: WPARAM) -> u32 {
    message_keys(wp, key_down(VK_MENU), key_down(VK_LWIN) || key_down(VK_RWIN))
}

/// whether `w` is h or a window inside it
fn inside(h: HWND, w: HWND) -> bool {
    !w.0.is_null() && (w == h || unsafe { IsChild(h, w).as_bool() })
}

/// a button pressed in the window: the mouse captured until its buttons are let go, the keyboard's
/// focus taken (as the gfx window took it)
fn pressed(h: HWND, b: u32, wp: WPARAM) {
    mouse(|m| m.press(b, keys_of(wp)));
    unsafe {
        if GetCapture() != h {
            SetCapture(h);
        }
        if !inside(h, GetFocus()) {
            let _ = SetFocus(h);
        }
    }
}

fn released(h: HWND, b: u32, wp: WPARAM) {
    mouse(|m| m.release(b, keys_of(wp)));
    if MOUSE.get().held == 0 && unsafe { GetCapture() } == h {
        unsafe {
            let _ = ReleaseCapture();
        }
    }
}

/// a wheel's message: its turn (the view took those over the score before they got here)
fn turned(wp: WPARAM, across: bool) {
    let delta = ((wp.0 >> 16) & 0xFFFF) as i16 as i32;
    mouse(|m| m.turn(delta, across, keys_of(wp)));
}

// ---- the keys, as gfx.getchar gives them ----

fn push_key(code: i64, keys: u32) {
    KEYS.with(|q| queue_key(&mut q.borrow_mut(), code, keys));
}

/// a key pressed in the window (its modifiers as they are with its message)
fn key_pressed(vk: u16, repeat: bool) {
    let keys = modifiers();
    let (ctrl, alt) = (keys & 4 != 0, keys & 16 != 0);
    if let Some(c) = key_code(vk, ctrl, alt, repeat) {
        push_key(c, keys);
    }
}

/// a character typed in the window (UTF-16: a pair's halves put together)
fn char_typed(u: u16) {
    let c = match u {
        0xD800..=0xDBFF => {
            HIGH.set(u);
            return;
        }
        0xDC00..=0xDFFF => {
            let hi = HIGH.replace(0);
            if hi == 0 {
                return;
            }
            0x10000 + ((hi as u32 - 0xD800) << 10) + (u as u32 - 0xDC00)
        }
        _ => u as u32,
    };
    if let Some(code) = char_code(c) {
        push_key(code, modifiers());
    }
}

/// REAPER's accelerator_register_t
#[repr(C)]
struct AccelReg {
    translate: unsafe extern "C" fn(*mut MSG, *mut AccelReg) -> c_int,
    is_local: bool,
    user: *mut c_void,
}

static mut ACCEL: AccelReg = AccelReg { translate: translate_accel, is_local: true, user: std::ptr::null_mut() };

/// REAPER's accelerator hook: the keys typed in the window are the window's (-1; Windows' system
/// keys, with Alt: -20), REAPER's shortcuts left out, as a gfx window's are
unsafe extern "C" fn translate_accel(msg: *mut MSG, _reg: *mut AccelReg) -> c_int {
    let Some(h) = open_hwnd() else { return 0 };
    if msg.is_null() || !inside(h, (*msg).hwnd) {
        return 0;
    }
    match (*msg).message {
        WM_KEYDOWN | WM_KEYUP | WM_CHAR | WM_DEADCHAR => -1,
        WM_SYSKEYDOWN | WM_SYSKEYUP | WM_SYSCHAR | WM_SYSDEADCHAR => -20,
        _ => 0,
    }
}

/// the accelerator hook registered (the window open) or taken away
fn hook(on: bool) {
    if HOOKED.get() == on {
        return;
    }
    if let Some(reg) = api().register {
        let name = if on { c"accelerator" } else { c"-accelerator" };
        unsafe {
            reg(name.as_ptr(), addr_of_mut!(ACCEL) as *mut c_void);
        }
        HOOKED.set(on);
    }
}

pub fn init(hinst: HINSTANCE) {
    HINST.set(hinst.0 as isize);
    unsafe {
        let wc = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(proc_),
            hInstance: hinst,
            hCursor: LoadCursorW(HINSTANCE::default(), IDC_ARROW).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassW(&wc);
    }
}

fn hwnd() -> HWND {
    HWND(WIN.get() as *mut c_void)
}

/// the window, while it's open
/// the editor's window, while it's open
pub fn open_hwnd() -> Option<HWND> {
    let h = hwnd();
    (!h.0.is_null() && !CLOSED.get() && unsafe { IsWindow(h).as_bool() }).then_some(h)
}

// ---- what the editor asks: its JSON, its answer ----

/// The window's state; `take`: a frame's (the buttons pressed and the wheel turned since the last
/// one handed over, and a key typed: gfx.mouse_cap's keys then the press's, else the key's, else as
/// they are)
fn state(take: bool) -> Option<State> {
    let h = open_hwnd()?;
    unsafe {
        let mut p = POINT::default();
        if let Some(at) = TEST_AT.get() {
            AT.set(at);
        } else if GetCursorPos(&mut p).is_ok() && ScreenToClient(h, &mut p).as_bool() {
            AT.set((p.x, p.y));
        }
        let (mx, my) = AT.get();
        let mut screen = POINT::default();
        let over = IsWindowVisible(h).as_bool()
            && (TEST_AT.get().is_some() || GetCursorPos(&mut screen).is_ok() && inside(h, WindowFromPoint(screen)));
        let focus = inside(h, GetFocus());
        let (buttons, wheel, hwheel, keys) = if take {
            let mut m = MOUSE.get();
            let r = m.take();
            MOUSE.set(m);
            r
        } else {
            let m = MOUSE.get();
            (m.held | m.pressed, 0, 0, None)
        };
        let key = if take { KEYS.with(|q| q.borrow_mut().pop_front()) } else { None };
        let keys = keys.or(key.map(|k| k.1));
        let mut r = RECT::default();
        let _ = GetClientRect(h, &mut r);
        let dpi = GetDpiForWindow(h);
        let mut floating_docker = false;
        let idx = api().dock_is_child.map_or(-1, |f| f(h.0, &mut floating_docker));
        if idx >= 0 {
            DOCKER.set(idx);
        } else {
            let mut wr = RECT::default();
            let _ = GetWindowRect(h, &mut wr);
            if r.right > 0 && r.bottom > 0 && !IsIconic(h).as_bool() {
                FLOAT.set((wr.left, wr.top, r.right - r.left, r.bottom - r.top));
            }
        }
        Some(State {
            w: r.right - r.left,
            h: r.bottom - r.top,
            scale: if dpi > 0 { dpi as f64 / 96.0 } else { 1.0 },
            dock: dock_value(idx, DOCKER.get()),
            float: FLOAT.get(),
            visible: IsWindowVisible(h).as_bool(),
            painted: crate::window::stats().0,
            mx,
            my,
            cap: cap(buttons, keys.unwrap_or_else(modifiers), focus || keys.is_some(), over),
            key: key.map_or(0, |k| k.0),
            menu: MENU_AT.get(),
            wheel,
            hwheel,
            focus,
            over,
        })
    }
}

/// "user_mouse"'s message: a button pressed or let go ("button": left, right or middle; "down"), or
/// the wheel turned ("wheel" or "hwheel": by so much), with Ctrl or Shift ("ctrl", "shift": as the
/// message has them), at the window's top left; its lParam made by the caller
fn user_mouse(v: &Value) -> Option<(u32, WPARAM)> {
    let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
    let mk = if flag("ctrl") { 0x8 } else { 0 } | if flag("shift") { 0x4 } else { 0 };
    let turn = |k: &str| v.get(k).and_then(Value::as_f64).map(|d| WPARAM((((d as i32 as u32 as usize) & 0xFFFF) << 16) | mk));
    if let Some(wp) = turn("wheel") {
        return Some((WM_MOUSEWHEEL, wp));
    }
    if let Some(wp) = turn("hwheel") {
        return Some((WM_MOUSEHWHEEL, wp));
    }
    let down = v.get("down").and_then(Value::as_bool).unwrap_or(false);
    let msg = match (v.get("button").and_then(Value::as_str)?, down) {
        ("left", true) => WM_LBUTTONDOWN,
        ("left", false) => WM_LBUTTONUP,
        ("right", true) => WM_RBUTTONDOWN,
        ("right", false) => WM_RBUTTONUP,
        ("middle", true) => WM_MBUTTONDOWN,
        ("middle", false) => WM_MBUTTONUP,
        _ => return None,
    };
    Some((msg, WPARAM(mk)))
}

/// (the real REAPER's check) REAPER's thread's keys as the user's: Ctrl, Shift, Alt down or up
fn user_keys(v: &Value) {
    let mut keys = [0u8; 256];
    unsafe {
        if GetKeyboardState(&mut keys).is_err() {
            return;
        }
        for (k, vks) in [("ctrl", [VK_CONTROL, VK_LCONTROL]), ("shift", [VK_SHIFT, VK_LSHIFT]), ("alt", [VK_MENU, VK_LMENU])] {
            if let Some(down) = v.get(k).and_then(Value::as_bool) {
                for vk in vks {
                    keys[vk.0 as usize] = if down { 0x80 } else { 0 };
                }
            }
        }
        let _ = SetKeyboardState(&keys);
    }
}

/// (the real REAPER's check) a key typed into the window as the user's, through REAPER's loop (its
/// accelerator hook, then the window; its character made by REAPER's TranslateMessage): "vk" (a
/// key's code) or "char" (the key typing it on this keyboard's layout, with its Shift), with "ctrl",
/// "shift", "alt" set in REAPER's thread's keys and left so (the next step lets them go, once
/// REAPER has handled the key: "user_keys"); "repeat": a press of a key held; "wm_char": a
/// character's message alone (UTF-16: one half of a pair each); "to_main": typed into REAPER's main
/// window instead (the check's control: REAPER's shortcut runs)
fn user_key(h: HWND, v: &Value) {
    let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
    let h = if flag("to_main") { HWND(api().main as *mut c_void) } else { h };
    if let Some(c) = v.get("wm_char").and_then(Value::as_u64) {
        unsafe {
            let _ = PostMessageW(h, WM_CHAR, WPARAM(c as usize), LPARAM(1));
        }
        return;
    }
    let (mut vk, mut shift) = (int(v, "vk", 0) as u16, flag("shift"));
    if let Some(c) = v.get("char").and_then(Value::as_str).and_then(|t| t.encode_utf16().next()) {
        let r = unsafe { VkKeyScanW(c) };
        if r != -1 {
            vk = (r & 0xFF) as u16;
            shift = shift || r & 0x100 != 0;
        }
    }
    let (ctrl, alt) = (flag("ctrl"), flag("alt"));
    user_keys(&json!({ "ctrl": ctrl, "shift": shift, "alt": alt }));
    let sys = alt && !ctrl;
    let (down, up) = if sys { (WM_SYSKEYDOWN, WM_SYSKEYUP) } else { (WM_KEYDOWN, WM_KEYUP) };
    unsafe {
        let _ = PostMessageW(h, down, WPARAM(vk as usize), key_lparam(vk, true, alt, flag("repeat")));
        let _ = PostMessageW(h, up, WPARAM(vk as usize), key_lparam(vk, false, alt, false));
    }
}

/// (the real REAPER's check) "user_menu"'s timer: the menu shown over the window (a menu's window,
/// in a menu's own loop, which still runs the window's timers), its place noted, the keys typed
/// into it; none after 6 s: given up
fn menu_seen(h: HWND) {
    unsafe {
        let menu = FindWindowW(w!("#32768"), PCWSTR::null()).ok().filter(|m| IsWindowVisible(*m).as_bool());
        let Some(m) = menu else {
            MENU_WAIT.set(MENU_WAIT.get() + 1);
            if MENU_WAIT.get() > 200 {
                let _ = KillTimer(h, MENU_TIMER);
                MENU_KEYS.with(|k| k.borrow_mut().take());
            }
            return;
        };
        let _ = KillTimer(h, MENU_TIMER);
        let mut r = RECT::default();
        let _ = GetWindowRect(m, &mut r);
        let mut p = POINT { x: r.left, y: r.top };
        let _ = ScreenToClient(h, &mut p);
        MENU_AT.set(Some((p.x, p.y)));
        for vk in MENU_KEYS.with(|k| k.borrow_mut().take()).unwrap_or_default() {
            let _ = PostMessageW(m, WM_KEYDOWN, WPARAM(vk as usize), key_lparam(vk, true, false, false));
            let _ = PostMessageW(m, WM_KEYUP, WPARAM(vk as usize), key_lparam(vk, false, false, false));
        }
    }
}

/// a key message's lParam: its scan code, extended (the arrows, Insert, Delete, Home, End, Page Up
/// and Down), with Alt, let go, held
fn key_lparam(vk: u16, down: bool, alt: bool, repeat: bool) -> LPARAM {
    let sc = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) };
    let ext = matches!(vk, 0x21..=0x28 | 0x2D | 0x2E);
    let mut l: u32 = 1 | (sc << 16) | ((ext as u32) << 24);
    if alt {
        l |= 1 << 29;
    }
    if repeat || !down {
        l |= 1 << 30;
    }
    if !down {
        l |= 1 << 31;
    }
    LPARAM(l as i32 as isize)
}

fn lparam(x: i32, y: i32) -> LPARAM {
    LPARAM(((y as u16 as isize) << 16) | x as u16 as isize)
}

/// ScoreView_Window's answer to `json`
pub fn op(json: &str) -> String {
    let v: Value = serde_json::from_str(json).unwrap_or(Value::Null);
    let op = v.get("op").and_then(Value::as_str).unwrap_or("");
    match op {
        "open" => {
            if open_hwnd().is_none() {
                open(&parse_open(&v));
            }
        }
        "dock" => {
            if state(false).is_some() {              // (where it is now: FLOAT, DOCKER)
                let (x, y, w, h) = FLOAT.get();
                let title = TITLE.with(|t| t.borrow().clone());
                open(&Open { title, docked: !IN_DOCK.get(), docker: DOCKER.get(), x, y, w, h, bg: BG.get() });
            }
        }
        "close" => close(),
        "user_close" => {
            if let Some(h) = open_hwnd() {
                unsafe {
                    let _ = PostMessageW(h, WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
        }
        "user_mouse" => {
            // (x, y: the mouse's place in the window's inside from now on, in place of the
            // cursor's, until "free")
            if let (Some(x), Some(y)) = (v.get("x").and_then(Value::as_f64), v.get("y").and_then(Value::as_f64)) {
                TEST_AT.set(Some((x.round() as i32, y.round() as i32)));
            }
            if v.get("free").and_then(Value::as_bool).unwrap_or(false) {
                TEST_AT.set(None);
            }
            if let (Some(h), Some((msg, wp))) = (open_hwnd(), user_mouse(&v)) {
                let (x, y) = TEST_AT.get().unwrap_or((0, 0));
                let mut lp = lparam(x, y);
                if msg == WM_MOUSEWHEEL || msg == WM_MOUSEHWHEEL {
                    // (a wheel's place is on the screen)
                    let mut p = POINT { x, y };
                    unsafe {
                        let _ = ClientToScreen(h, &mut p);
                    }
                    lp = lparam(p.x, p.y);
                }
                unsafe {
                    let _ = PostMessageW(h, msg, wp, lp);
                }
            }
        }
        "user_keys" => user_keys(&v),
        "user_key" => {
            if let Some(h) = open_hwnd() {
                user_key(h, &v);
            }
        }
        "user_menu" => {
            // (the keys typed into the next menu shown over the window, Esc by default; looked for
            // every 30 ms for 6 s)
            let keys = v.get("keys").and_then(Value::as_array).map_or(vec![0x1B], |a| {
                a.iter().filter_map(Value::as_u64).map(|k| k as u16).collect()
            });
            MENU_KEYS.with(|m| *m.borrow_mut() = Some(keys));
            MENU_WAIT.set(0);
            MENU_AT.set(None);
            if let Some(h) = open_hwnd() {
                unsafe {
                    SetTimer(h, MENU_TIMER, 30, None);
                }
            }
        }
        _ => {}
    }
    state_text(state(op == "open" || op == "frame").as_ref())
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn open(o: &Open) {
    close();
    CLOSED.set(false);
    MOUSE.set(Mouse::default());
    KEYS.with(|q| q.borrow_mut().clear());
    HIGH.set(0);
    TITLE.with(|t| *t.borrow_mut() = o.title.clone());
    BG.set(o.bg);
    DOCKER.set(o.docker);
    FLOAT.set((o.x, o.y, o.w, o.h));
    let title = wide(&o.title);
    let main = HWND(api().main as *mut c_void);
    unsafe {
        let own = OWN.get();
        let style = if own.is_some() { WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN } else { WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_MAXIMIZEBOX | WS_CLIPCHILDREN };
        let mut r = RECT { left: 0, top: 0, right: o.w, bottom: o.h };
        let _ = AdjustWindowRectEx(&mut r, style, own.is_some(), WINDOW_EX_STYLE::default());
        let made = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            CLASS,
            PCWSTR(title.as_ptr()),
            style,
            o.x,
            o.y,
            r.right - r.left,
            r.bottom - r.top,
            if own.is_some() { HWND::default() } else { main },
            own.map_or(HMENU::default(), |o| (o.menu)()),
            HINSTANCE(HINST.get() as *mut c_void),
            None,
        );
        let Ok(h) = made else {
            crate::log("couldn't make the editor's window");
            return;
        };
        if let Some(o) = own.filter(|o| !o.icon.is_invalid()) {
            for size in [ICON_BIG, ICON_SMALL] {
                SendMessageW(h, WM_SETICON, WPARAM(size as usize), LPARAM(o.icon.0 as isize));
            }
        }
        WIN.set(h.0 as isize);
        hook(true);
        if o.docked && api().dock_add.is_some() {
            if let Some(f) = api().dock_update_id {
                f(IDENT.as_ptr(), o.docker);
            }
            let name = CString::new(o.title.clone()).unwrap_or_default();
            (api().dock_add.unwrap())(h.0, name.as_ptr(), IDENT.as_ptr(), true);
            IN_DOCK.set(true);
            if let Some(f) = api().dock_activate {
                f(h.0);
            }
        } else {
            let _ = ShowWindow(h, SW_SHOW);
        }
    }
}

/// the window taken away (out of its docker first)
pub fn close() {
    hook(false);
    let h = hwnd();
    WIN.set(0);
    if h.0.is_null() {
        return;
    }
    unsafe {
        if IN_DOCK.replace(false) {
            if let Some(f) = api().dock_remove {
                f(h.0);
            }
        }
        if IsWindow(h).as_bool() {
            let _ = DestroyWindow(h);
        }
    }
}

/// closed by the user: gone now, the script told at its next frame
fn closed_by_user() {
    CLOSED.set(true);
    close();
}

unsafe extern "system" fn proc_(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            let mut r = RECT::default();
            let _ = GetClientRect(h, &mut r);
            let brush = CreateSolidBrush(COLORREF(BG.get()));
            FillRect(dc, &r, brush);
            let _ = DeleteObject(brush);
            let _ = EndPaint(h, &ps);
            LRESULT(0)
        }
        WM_SIZE => {
            let _ = InvalidateRect(h, None, BOOL(0));
            LRESULT(0)
        }
        WM_GETDLGCODE => LRESULT(DLGC_WANTALLKEYS as isize),
        WM_TIMER if wp.0 == MENU_TIMER => {
            menu_seen(h);
            LRESULT(0)
        }
        // the keys (given to the window by the accelerator hook): Alt+F4 still closes it floating;
        // no menu from Alt alone, no beep from an Alt+key (the system's keys taken here)
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if msg == WM_SYSKEYDOWN && wp.0 == VK_F4.0 as usize && !IN_DOCK.get() {
                return DefWindowProcW(h, msg, wp, lp);
            }
            key_pressed(wp.0 as u16, lp.0 & (1 << 30) != 0);
            LRESULT(0)
        }
        WM_CHAR => {
            char_typed(wp.0 as u16);
            LRESULT(0)
        }
        WM_KEYUP | WM_SYSKEYUP | WM_SYSCHAR | WM_SYSDEADCHAR => LRESULT(0),
        // the mouse (a double click's second press as a press: the class has CS_DBLCLKS); what the
        // view takes over the score (the wheel, a middle or Alt drag) doesn't get here
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            pressed(h, LEFT, wp);
            LRESULT(0)
        }
        WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => {
            pressed(h, RIGHT, wp);
            LRESULT(0)
        }
        WM_MBUTTONDOWN | WM_MBUTTONDBLCLK => {
            pressed(h, MIDDLE, wp);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            released(h, LEFT, wp);
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            released(h, RIGHT, wp);
            LRESULT(0)
        }
        WM_MBUTTONUP => {
            released(h, MIDDLE, wp);
            LRESULT(0)
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            turned(wp, msg == WM_MOUSEHWHEEL);
            LRESULT(0)
        }
        // (the capture taken by a menu or another window: the buttons' releases won't come here)
        WM_CAPTURECHANGED => {
            if HWND(lp.0 as *mut c_void) != h {
                mouse(Mouse::lost);
            }
            LRESULT(0)
        }
        // (its close box; a docker's close: IDCANCEL; the app's: once it says so)
        WM_CLOSE => {
            if h == hwnd() && OWN.get().is_none_or(|o| (o.closing)()) {
                closed_by_user();
            }
            LRESULT(0)
        }
        // (the app's menu bar)
        WM_COMMAND if lp.0 == 0 && wp.0 & 0xFFFF != 2 && OWN.get().is_some() => {
            if let Some(o) = OWN.get() {
                (o.command)((wp.0 & 0xFFFF) as u16);
            }
            LRESULT(0)
        }
        WM_INITMENUPOPUP if OWN.get().is_some() => {
            if let Some(o) = OWN.get() {
                (o.opening)(HMENU(wp.0 as *mut c_void));
            }
            LRESULT(0)
        }
        WM_COMMAND if wp.0 & 0xFFFF == 2 => {
            if h == hwnd() {
                closed_by_user();
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            if h == hwnd() {                       // (destroyed by REAPER: closed too)
                hook(false);
                WIN.set(0);
                IN_DOCK.set(false);
                CLOSED.set(true);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mouse_messages_keys() {
        // Ctrl and Shift as the message has them, Alt and Win as they were
        assert_eq!(message_keys(WPARAM(0x8 | 0x1), false, false), 4);
        assert_eq!(message_keys(WPARAM(0x4 | (120 << 16)), true, true), 8 | 16 | 32);
    }

    #[test]
    fn the_users_mouse_as_messages() {
        let m = |j: &str| user_mouse(&serde_json::from_str(j).unwrap()).map(|(msg, wp)| (msg, wp.0));
        assert_eq!(m(r#"{"button":"left","down":true}"#), Some((WM_LBUTTONDOWN, 0)));
        assert_eq!(m(r#"{"button":"left","down":true,"ctrl":true,"x":10,"y":20}"#), Some((WM_LBUTTONDOWN, 0x8)));
        assert_eq!(m(r#"{"button":"middle"}"#), Some((WM_MBUTTONUP, 0)));
        assert_eq!(m(r#"{"wheel":240}"#), Some((WM_MOUSEWHEEL, 240 << 16)));
        assert_eq!(m(r#"{"wheel":120,"ctrl":true,"shift":true}"#), Some((WM_MOUSEWHEEL, 120 << 16 | 0xC)));
        assert_eq!(m(r#"{"hwheel":-120}"#), Some((WM_MOUSEHWHEEL, 0xFF88 << 16)));
        assert_eq!(m(r#"{"button":"side"}"#), None);
    }
}
