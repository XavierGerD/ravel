//! The window the extension owns: made, docked in one of REAPER's dockers (DockWindowAddEx) or
//! floating on its own, closed; its keyboard through REAPER's accelerator hook; the mouse; a
//! frame timer; what it saw, drawn with GDI (the spike draws text only).
//!
//! Docking and floating again destroy the window and make a new one (as SWS's windows do): what
//! the editor keeps lives in Rust, not in the window, so nothing is lost.

use std::cell::{Cell, RefCell};
use std::ffi::CString;
use std::io::Write;
use std::time::Instant;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::reaper::{self, api};
use crate::test::{self, Key};

pub const TITLE: &str = "Score Editor (spike)";
const IDENT: &std::ffi::CStr = c"ScoreEditorSpike";
const CLASS: PCWSTR = w!("ScoreEditorSpikeWindow");

/// what the window and REAPER did, in order
#[derive(Clone, Debug)]
pub enum Ev {
    /// WM_KEYDOWN / WM_SYSKEYDOWN in the window, with the modifiers it saw (GetKeyState); `held`:
    /// a modifier physically held on the keyboard just then (GetAsyncKeyState: someone typing while
    /// the self-test runs, their key state reaching REAPER's)
    Key { vk: u16, ctrl: bool, shift: bool, alt: bool, sys: bool, held: bool, repeat: bool },
    /// WM_CHAR / WM_SYSCHAR
    Char { c: u32, sys: bool },
    Mouse { msg: u32, x: i32, y: i32, wheel: i16 },
    Focus(bool),
    /// an action REAPER ran (hookcommand, before; hookpostcommand, after)
    Cmd { cmd: i32, post: bool },
    /// the accelerator hook's answer for a message to the window
    Accel { msg: u32, vk: u16, ret: i32 },
}

thread_local! {
    static HINST: Cell<isize> = const { Cell::new(0) };
    static WIN: Cell<isize> = const { Cell::new(0) };
    static DOCKED: Cell<bool> = const { Cell::new(true) };
    static OPEN: Cell<bool> = const { Cell::new(false) };
    pub static CMD: Cell<i32> = const { Cell::new(0) };
    static EVENTS: RefCell<Vec<Ev>> = const { RefCell::new(Vec::new()) };
    /// keys given to REAPER's own shortcuts instead of the window (vk, ctrl, shift, alt)
    static PASS: RefCell<Vec<(u16, bool, bool, bool)>> = const { RefCell::new(Vec::new()) };
    /// hand mode: the checklist shown, everything else given to REAPER; the log written here
    static HAND: RefCell<Option<String>> = const { RefCell::new(None) };
    static FRAMES: Cell<u64> = const { Cell::new(0) };
    static DIRTY: Cell<bool> = const { Cell::new(true) };
    static OPENED_AT: Cell<Option<Instant>> = const { Cell::new(None) };
    /// the check by hand: the keys not on the checklist given to REAPER's shortcuts (else all the
    /// window's, as when typing a lyric)
    static PASS_REST: Cell<bool> = const { Cell::new(false) };
    static LOADED_AT: Cell<Option<Instant>> = const { Cell::new(None) };
}

pub fn hwnd() -> HWND {
    HWND(WIN.get() as *mut _)
}
pub fn is_open() -> bool {
    OPEN.get() && WIN.get() != 0
}
pub fn docked() -> bool {
    DOCKED.get()
}
pub fn frames() -> u64 {
    FRAMES.get()
}
pub fn events_len() -> usize {
    EVENTS.with(|e| e.borrow().len())
}
pub fn events_since(mark: usize) -> Vec<Ev> {
    EVENTS.with(|e| e.borrow()[mark.min(e.borrow().len())..].to_vec())
}
pub fn set_pass(keys: Vec<(u16, bool, bool, bool)>) {
    PASS.with(|p| *p.borrow_mut() = keys);
}

fn char_text(c: u32) -> String {
    char::from_u32(c).filter(|c| !c.is_control()).map_or(format!("#{c}"), |ch| format!("'{ch}' ({c})"))
}

pub fn log_event(ev: Ev) {
    let hand_line = match &ev {
        Ev::Key { vk, ctrl, shift, alt, sys, repeat, .. } => Some(format!("key {} (vk {vk}){}{}", key_name(*vk, *ctrl, *shift, *alt),
            if *sys { " sys" } else { "" }, if *repeat { " repeat" } else { "" })),
        Ev::Char { c, sys } => Some(format!("char {}{}", char_text(*c), if *sys { " sys" } else { "" })),
        Ev::Cmd { cmd, post: false } if *cmd != CMD.get() => {
            let name = reaper::command_name(*cmd);
            Some(format!("REAPER ran action {cmd}{}", if name.is_empty() { String::new() } else { format!(" ({name})") }))
        }
        _ => None,
    };
    EVENTS.with(|e| {
        let mut e = e.borrow_mut();
        e.push(ev);
        if e.len() > 20_000 {
            e.drain(..10_000);
        }
    });
    DIRTY.set(true);
    if let Some(line) = hand_line {
        hand_note(&line);
    }
}

/// a line in the check by hand's log, with the seconds since REAPER loaded the spike
pub fn hand_note(line: &str) {
    let t = LOADED_AT.get().map_or(0.0, |t| t.elapsed().as_secs_f64());
    HAND.with(|h| {
        if let Some(path) = h.borrow().as_ref() {
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                let _ = writeln!(f, "{t:8.2}s {line}");
            }
        }
    });
}

fn held_now() -> String {
    let m: Vec<&str> = [(VK_SHIFT, "Shift"), (VK_CONTROL, "Ctrl"), (VK_MENU, "Alt")]
        .iter()
        .filter(|(k, _)| unsafe { GetAsyncKeyState(k.0 as i32) } < 0)
        .map(|(_, n)| *n)
        .collect();
    if m.is_empty() { "none".into() } else { m.join("+") }
}

/// REAPER loaded the spike outside the self-test: the check by hand's log, from now (REAPER's
/// actions too: the startup script's show whether REAPER ran it)
pub fn hand_at_load() {
    LOADED_AT.set(Some(Instant::now()));
    let dir = reaper::resource_path();
    if dir.is_empty() {
        return;
    }
    set_hand(Some(format!("{dir}/window_spike_hand.log")));
    let hkl = unsafe { GetKeyboardLayout(0) }.0 as usize;
    hand_note(&format!("---- REAPER {} loaded the spike; keyboard layout {:04X}:{:04X}; modifiers physically held: {}",
        reaper::app_version(), hkl >> 16 & 0xFFFF, hkl & 0xFFFF, held_now()));
}

pub fn key_name(vk: u16, ctrl: bool, shift: bool, alt: bool) -> String {
    let base = match vk {
        0x30..=0x39 | 0x41..=0x5A => (vk as u8 as char).to_string(),
        0x25 => "Left".into(),
        0x26 => "Up".into(),
        0x27 => "Right".into(),
        0x28 => "Down".into(),
        0x24 => "Home".into(),
        0x20 => "Space".into(),
        0x0D => "Enter".into(),
        0x1B => "Esc".into(),
        0x2E => "Delete".into(),
        0x08 => "Backspace".into(),
        0x09 => "Tab".into(),
        0xBE => ".".into(),
        0xBF => "/".into(),
        0xBB => "=".into(),
        0xBD => "-".into(),
        0x12 => "Alt".into(),
        0x11 => "Ctrl".into(),
        0x10 => "Shift".into(),
        _ => format!("vk{vk:02X}"),
    };
    let mut s = String::new();
    if ctrl && vk != 0x11 { s.push_str("Ctrl+") }
    if alt && vk != 0x12 { s.push_str("Alt+") }
    if shift && vk != 0x10 { s.push_str("Shift+") }
    s + &base
}

fn down(vk: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(vk.0 as i32) < 0 }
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

/// the window opened (docked or floating, as last), or brought forward
pub fn open() {
    if WIN.get() != 0 {
        if let (true, Some(act)) = (DOCKED.get(), api().dock_activate) {
            unsafe { act(hwnd().0) }
        }
        return;
    }
    OPEN.set(true);
    if OPENED_AT.get().is_none() {
        OPENED_AT.set(Some(Instant::now()));
    }
    hand_note(if DOCKED.get() { "window opened, docked" } else { "window opened, floating" });
    let title: Vec<u16> = TITLE.encode_utf16().chain([0]).collect();
    let main = reaper::main_hwnd();
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(main, &mut r);
        let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_CLIPCHILDREN;
        let h = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            CLASS,
            PCWSTR(title.as_ptr()),
            style,
            r.left + 120,
            r.top + 120,
            900,
            520,
            main,
            HMENU::default(),
            HINSTANCE(HINST.get() as *mut _),
            None,
        );
        let Ok(h) = h else {
            reaper::log("the window could not be made");
            OPEN.set(false);
            return;
        };
        WIN.set(h.0 as isize);
        if DOCKED.get() {
            let name = CString::new(TITLE).unwrap();
            if let Some(add) = api().dock_add {
                add(h.0, name.as_ptr(), IDENT.as_ptr(), true);
            }
            if let Some(act) = api().dock_activate {
                act(h.0);
            }
        } else {
            let _ = ShowWindow(h, SW_SHOW);
        }
    }
    refresh_toolbar();
}

pub fn close() {
    OPEN.set(false);
    let h = hwnd();
    if h.0.is_null() {
        return;
    }
    hand_note("window closed");
    unsafe {
        if DOCKED.get() {
            if let Some(rm) = api().dock_remove {
                rm(h.0);
            }
        }
        let _ = DestroyWindow(h);
    }
    WIN.set(0);
    refresh_toolbar();
}

pub fn toggle() {
    if is_open() { close() } else { open() }
}

/// docked or floating: the window made again
pub fn set_docked(docked: bool) {
    let was_open = is_open();
    close();
    DOCKED.set(docked);
    if was_open {
        open();
    }
}

/// the action's toolbar button (and menus) shown on or off again
fn refresh_toolbar() {
    if let Some(f) = api().refresh_toolbar {
        unsafe { f(0, CMD.get()) }
    }
}

pub fn set_hand(path: Option<String>) {
    HAND.with(|h| *h.borrow_mut() = path);
    DIRTY.set(true);
}
fn hand() -> bool {
    HAND.with(|h| h.borrow().is_some())
}

// ---- the keyboard: REAPER's accelerator hook ----

fn mods() -> (bool, bool, bool) {
    (down(VK_CONTROL), down(VK_SHIFT), down(VK_MENU))
}

fn on_checklist(vk: u16, m: (bool, bool, bool)) -> bool {
    test::checklist().iter().any(|k: &Key| k.vk == vk && (k.ctrl, k.shift, k.alt) == m)
}

pub unsafe extern "C" fn translate_accel(msg: *mut MSG, _ctx: *mut reaper::AccelReg) -> i32 {
    let ours = hwnd();
    if msg.is_null() || ours.0.is_null() {
        return 0;
    }
    let m = &*msg;
    if m.hwnd != ours && !IsChild(ours, m.hwnd).as_bool() {
        return 0;
    }
    let vk = m.wParam.0 as u16;
    let ret = match m.message {
        WM_KEYDOWN | WM_KEYUP => {
            let md = mods();
            let pass = PASS.with(|p| p.borrow().iter().any(|&(v, c, s, a)| v == vk && (c, s, a) == md))
                || (hand() && PASS_REST.get() && !on_checklist(vk, md) && !matches!(vk, 0x10..=0x12));
            if pass { -666 } else { -1 }
        }
        WM_CHAR => -1,
        WM_SYSKEYDOWN | WM_SYSKEYUP | WM_SYSCHAR => -20,
        _ => 0,
    };
    if ret != 0 && m.message != WM_KEYUP && m.message != WM_SYSKEYUP {
        log_event(Ev::Accel { msg: m.message, vk, ret });
    }
    ret
}

// ---- the window ----

unsafe extern "system" fn proc_(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let x = (lp.0 & 0xFFFF) as i16 as i32;
    let y = ((lp.0 >> 16) & 0xFFFF) as i16 as i32;
    match msg {
        WM_CREATE => {
            SetTimer(hwnd, 1, 15, None);
            LRESULT(0)
        }
        WM_TIMER => {
            FRAMES.set(FRAMES.get() + 1);
            if DIRTY.get() || FRAMES.get() % 16 == 0 {
                DIRTY.set(false);
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_GETDLGCODE => LRESULT(DLGC_WANTALLKEYS as isize),
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let (ctrl, shift, alt) = mods();
            let held = [VK_SHIFT, VK_CONTROL, VK_MENU].iter().any(|k| GetAsyncKeyState(k.0 as i32) < 0);
            let repeat = lp.0 & (1 << 30) != 0;
            log_event(Ev::Key { vk: wp.0 as u16, ctrl, shift, alt, sys: msg == WM_SYSKEYDOWN, held, repeat });
            if msg == WM_SYSKEYDOWN && wp.0 == VK_F4.0 as usize {
                return DefWindowProcW(hwnd, msg, wp, lp);       // (Alt+F4 still closes a floating window)
            }
            LRESULT(0)
        }
        WM_KEYUP | WM_SYSKEYUP => LRESULT(0),                 // (no menu bar from a lone Alt)
        WM_CHAR | WM_SYSCHAR => {
            log_event(Ev::Char { c: wp.0 as u32, sys: msg == WM_SYSCHAR });
            LRESULT(0)
        }
        WM_LBUTTONDOWN | WM_MBUTTONDOWN | WM_RBUTTONDOWN => {
            let _ = SetFocus(hwnd);
            if msg != WM_RBUTTONDOWN {
                SetCapture(hwnd);
            }
            log_event(Ev::Mouse { msg, x, y, wheel: 0 });
            LRESULT(0)
        }
        WM_LBUTTONUP | WM_MBUTTONUP => {
            let _ = ReleaseCapture();
            log_event(Ev::Mouse { msg, x, y, wheel: 0 });
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            log_event(Ev::Mouse { msg, x, y, wheel: 0 });
            menu(hwnd, x, y);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if GetCapture() == hwnd {
                log_event(Ev::Mouse { msg, x, y, wheel: 0 });
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            log_event(Ev::Mouse { msg, x, y, wheel: ((wp.0 >> 16) & 0xFFFF) as i16 });
            LRESULT(0)
        }
        WM_SETFOCUS => {
            log_event(Ev::Focus(true));
            hand_note(&format!("focus in, from {}", window_name(HWND(wp.0 as *mut _))));
            LRESULT(0)
        }
        WM_KILLFOCUS => {
            log_event(Ev::Focus(false));
            hand_note(&format!("focus out, to {}", window_name(HWND(wp.0 as *mut _))));
            LRESULT(0)
        }
        WM_DEADCHAR | WM_SYSDEADCHAR => {
            hand_note(&format!("dead key {}", char_text(wp.0 as u32)));
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_SIZE => {
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_COMMAND if wp.0 & 0xFFFF == 2 => {
            close();                                           // (IDCANCEL: Esc in a dialog, a docker's close)
            LRESULT(0)
        }
        WM_CLOSE => {
            close();
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = KillTimer(hwnd, 1);
            if WIN.get() == hwnd.0 as isize {
                WIN.set(0);
                OPEN.set(false);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// right-click: a native menu, from Rust (dock / float / close)
unsafe fn menu(hwnd: HWND, x: i32, y: i32) {
    let Ok(m) = CreatePopupMenu() else { return };
    let docked = DOCKED.get();
    let _ = AppendMenuW(m, if docked { MF_STRING | MF_CHECKED } else { MF_STRING }, 1, w!("Dock in a docker"));
    let _ = AppendMenuW(m, if docked { MF_STRING } else { MF_STRING | MF_CHECKED }, 2, w!("Float"));
    let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
    if hand() {
        let pass = PASS_REST.get();
        let _ = AppendMenuW(m, if pass { MF_STRING | MF_CHECKED } else { MF_STRING }, 4, w!("Give REAPER the keys not on the list"));
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
    }
    let _ = AppendMenuW(m, MF_STRING, 3, w!("Close"));
    let mut p = POINT { x, y };
    let _ = ClientToScreen(hwnd, &mut p);
    let chosen = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY, p.x, p.y, 0, hwnd, None).0;
    let _ = DestroyMenu(m);
    match chosen {
        1 if !docked => set_docked(true),
        2 if docked => set_docked(false),
        3 => close(),
        4 => {
            PASS_REST.set(!PASS_REST.get());
            hand_note(&format!("keys not on the list given to REAPER: {}", PASS_REST.get()));
            DIRTY.set(true);
        }
        _ => {}
    }
}

/// a window's class and title, for the log ("none": no window)
fn window_name(h: HWND) -> String {
    if h.0.is_null() {
        return "none (another application, or nothing)".into();
    }
    let mut cls = [0u16; 64];
    let mut title = [0u16; 64];
    // (clamped: REAPER's main window answers its whole title's length, past the buffer)
    let (n, m) = unsafe { (GetClassNameW(h, &mut cls).max(0) as usize, GetWindowTextW(h, &mut title).max(0) as usize) };
    let (n, m) = (n.min(cls.len()), m.min(title.len()));
    format!("{} '{}'", String::from_utf16_lossy(&cls[..n]), String::from_utf16_lossy(&title[..m]))
}

fn text(hdc: HDC, s: &str, x: i32, y: i32, color: u32) {
    let mut w: Vec<u16> = s.encode_utf16().collect();
    let mut r = RECT { left: x, top: y, right: x + 2000, bottom: y + 40 };
    unsafe {
        SetTextColor(hdc, COLORREF(color));
        DrawTextW(hdc, &mut w, &mut r, DT_LEFT | DT_TOP | DT_NOPREFIX | DT_SINGLELINE);
    }
}

fn describe(ev: &Ev) -> (String, u32) {
    const GREY: u32 = 0x00B0B0B0;
    match ev {
        Ev::Key { vk, ctrl, shift, alt, sys, .. } => (format!("key  {}{}", key_name(*vk, *ctrl, *shift, *alt), if *sys { "  (sys)" } else { "" }), 0x00F0F0F0),
        Ev::Char { c, sys } => (format!("char {}{}", char::from_u32(*c).filter(|c| !c.is_control()).map_or(format!("#{c}"), |c| c.to_string()), if *sys { "  (sys)" } else { "" }), GREY),
        Ev::Mouse { msg, x, y, wheel } => (format!("mouse {msg:#06x} at {x},{y}{}", if *wheel != 0 { format!(" wheel {wheel}") } else { String::new() }), GREY),
        Ev::Focus(f) => (format!("focus {}", if *f { "in" } else { "out" }), 0x0080C0FF),
        Ev::Cmd { cmd, post } => (format!("REAPER action {cmd}{}", if *post { " (done)" } else { "" }), if *cmd == CMD.get() { GREY } else { 0x006060FF }),
        Ev::Accel { msg, vk, ret } => (format!("hook {msg:#06x} vk {vk:#04x}: {ret}"), 0x00808080),
    }
}

unsafe fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let mut rc = RECT::default();
    let _ = GetClientRect(hwnd, &mut rc);
    let bg = CreateSolidBrush(COLORREF(0x00241E1E));
    FillRect(hdc, &rc, bg);
    let _ = DeleteObject(bg);
    SelectObject(hdc, GetStockObject(DEFAULT_GUI_FONT));
    SetBkMode(hdc, TRANSPARENT);

    let (dock, floating_docker) = reaper::dock_of(hwnd);
    let focus = GetFocus() == hwnd;
    let secs = OPENED_AT.get().map_or(1.0, |t| t.elapsed().as_secs_f64().max(0.001));
    let state = if dock >= 0 {
        format!("docked (docker {dock}{})", if floating_docker { ", a floating docker" } else { "" })
    } else {
        "floating".into()
    };
    text(hdc, &format!("{TITLE}: {state}; keyboard focus {}; {:.0} frames a second", if focus { "here" } else { "elsewhere" }, FRAMES.get() as f64 / secs), 12, 8, 0x00FFFFFF);
    text(hdc, "Click here, then press the keys below. Right-click: dock, float, close.", 12, 26, 0x00B0B0B0);

    let evs = EVENTS.with(|e| e.borrow().clone());
    let mut y = 50;
    if hand() {
        // the checklist: green once the key arrived here with its modifiers
        let list = test::checklist();
        let got = |k: &Key| evs.iter().any(|e| matches!(e, Ev::Key { vk, ctrl, shift, alt, .. } if *vk == k.vk && (*ctrl, *shift, *alt) == (k.ctrl, k.shift, k.alt)));
        let cols = ((rc.right - 24) / 118).max(1);
        for (i, k) in list.iter().enumerate() {
            let cx = 12 + (i as i32 % cols) * 118;
            let cy = y + (i as i32 / cols) * 18;
            let ok = got(k);
            text(hdc, &format!("{} {}", if ok { "\u{2714}" } else { "\u{00B7}" }, k.label), cx, cy, if ok { 0x0060E060 } else { 0x00909090 });
        }
        y += ((list.len() as i32 + cols - 1) / cols) * 18 + 10;
        let done = list.iter().filter(|k| got(k)).count();
        text(hdc, &format!("{done} of {} keys arrived{}", list.len(), if done == list.len() { ": all of them" } else { "" }),
             12, y, if done == list.len() { 0x0060E060 } else { 0x00B0B0B0 });
        y += 20;
        for line in [
            "Then: hold a key down a moment; type a few accented letters (a dead key, then a letter);",
            "Alt+Tab to another program and back, and type; click REAPER's arrange, click here again, and type;",
            "right-click: Float, type, Dock in a docker, type. Right-click also gives REAPER the keys not on the list.",
        ] {
            text(hdc, line, 12, y, 0x00B0B0B0);
            y += 16;
        }
        let typed: String = evs.iter().filter_map(|e| match e { Ev::Char { c, .. } => char::from_u32(*c).filter(|c| !c.is_control()), _ => None }).collect();
        let tail: String = typed.chars().rev().take(60).collect::<Vec<_>>().into_iter().rev().collect();
        text(hdc, &format!("Typed: {tail}"), 12, y + 4, 0x00F0F0F0);
        y += 26;
        let others: Vec<String> = evs.iter().filter_map(|e| match e {
            Ev::Cmd { cmd, post: false } if *cmd != CMD.get() => Some(format!("{cmd}")),
            _ => None,
        }).collect();
        if !others.is_empty() {
            text(hdc, &format!("REAPER's actions lately: {}", others[others.len().saturating_sub(8)..].join(" ")), 12, y, 0x006060FF);
            y += 20;
        }
    }
    let shown: Vec<&Ev> = evs.iter().rev().filter(|e| !matches!(e, Ev::Accel { .. } | Ev::Cmd { post: true, .. })).take(((rc.bottom - y) / 16).max(0) as usize).collect();
    for ev in shown {
        let (s, c) = describe(ev);
        text(hdc, &s, 12, y, c);
        y += 16;
    }
    let _ = EndPaint(hwnd, &ps);
}
