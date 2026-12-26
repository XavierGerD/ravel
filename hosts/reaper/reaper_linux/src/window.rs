//! The editor's window in REAPER on Linux: one of SWELL's (as macOS's score_window.m makes it), docked in REAPER's
//! docker or floating, drawn by score_linux into a pixmap that SWELL's StretchBltFromMem puts on the window. Its
//! mouse comes to its window procedure; its keys to REAPER's accelerator hook first (registered while it's open), which
//! hands them to the editor rather than to REAPER's shortcuts.

use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::ptr::null_mut;

use score_core::popup::Entry;
use score_linux::{window as w, Info, Shell};
use score_scene::input::{self, Open};
use tiny_skia::Pixmap;

use crate::swell::*;

const IDENT: &CStr = c"ravel_score_editor";

/// REAPER's docker functions (from its GetFunc)
#[derive(Clone, Copy, Default)]
pub struct Dock {
    pub add: Option<unsafe extern "C" fn(HWND, *const c_char, *const c_char, bool)>,
    pub remove: Option<unsafe extern "C" fn(HWND)>,
    pub activate: Option<unsafe extern "C" fn(HWND)>,
    pub is_child: Option<unsafe extern "C" fn(HWND, *mut bool) -> c_int>,
    pub update_id: Option<unsafe extern "C" fn(*const c_char, c_int)>,
}

/// accelerator_register_t: asked about each key before REAPER's shortcuts are
#[repr(C)]
struct Accel { translate: unsafe extern "C" fn(*mut MSG, *mut Accel) -> c_int, local: bool, user: *mut c_void }
static mut HOOK: Accel = Accel { translate, local: true, user: null_mut() };

pub type Register = unsafe extern "C" fn(*const c_char, *mut c_void) -> c_int;

thread_local! {
    static S: Cell<Option<Swell>> = const { Cell::new(None) };
    static DOCK: Cell<Dock> = Cell::new(Dock::default());
    static SCALING: Cell<Option<Scaling>> = const { Cell::new(None) };
    static REG: Cell<Option<Register>> = const { Cell::new(None) };
    static MAIN: Cell<HWND> = const { Cell::new(null_mut()) };
    static HWND_: Cell<HWND> = const { Cell::new(null_mut()) };
    static DOCKED: Cell<bool> = const { Cell::new(false) };
    static HOOKED: Cell<bool> = const { Cell::new(false) };
    static PIXELS: RefCell<(Option<Pixmap>, Vec<u32>)> = const { RefCell::new((None, Vec::new())) };
    /// the buttons held (gfx.mouse_cap's)
    static HELD: Cell<u32> = const { Cell::new(0) };
}

fn s() -> Option<Swell> { S.get() }
fn hwnd() -> HWND { HWND_.get() }

/// What the window needs: SWELL's functions, REAPER's docker's, plugin_register, REAPER's main window. Whether there's
/// all a window needs
pub fn init(swell: Swell, scaling: Option<Scaling>, dock: Dock, reg: Register, main: HWND) -> bool {
    S.set(Some(swell));
    SCALING.set(scaling);
    DOCK.set(dock);
    REG.set(Some(reg));
    MAIN.set(main);
    if !swell.complete() { return false }
    w::install(std::rc::Rc::new(Window));
    true
}

fn hooked(on: bool) {
    if HOOKED.get() == on { return }
    let Some(reg) = REG.get() else { return };
    HOOKED.set(on);
    unsafe { reg(if on { c"<accelerator".as_ptr() } else { c"-accelerator".as_ptr() }, &raw mut HOOK as *mut c_void); }
}

/// the modifiers held now, as gfx.mouse_cap has them
fn keys() -> u32 {
    let Some(f) = s().and_then(|s| s.GetAsyncKeyState) else { return 0 };
    let down = |vk| unsafe { f(vk) } & 0x8000 != 0;
    (if down(VK_CONTROL) { 4 } else { 0 }) | (if down(VK_SHIFT) { 8 } else { 0 }) | (if down(VK_MENU) { 16 } else { 0 }) | (if down(VK_LWIN) { 32 } else { 0 })
}

fn ours(h: HWND) -> bool {
    let me = hwnd();
    !me.is_null() && !h.is_null() && (h == me || s().and_then(|s| s.IsChild).is_some_and(|f| unsafe { f(me, h) } != 0))
}

pub fn close() {
    let h = hwnd();
    if h.is_null() { return }
    hooked(false);
    HWND_.set(null_mut());
    let Some(s) = s() else { return };
    unsafe {
        if DOCKED.replace(false) { if let Some(f) = DOCK.get().remove { f(h) } }
        if let Some(f) = s.ReleaseCapture { if HELD.replace(0) != 0 { f() } }
        s.DestroyWindow.unwrap()(h);
    }
    PIXELS.set((None, Vec::new()));
}

unsafe extern "C" fn proc_(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    let Some(s) = s() else { return 0 };
    let def = |s: &Swell| s.DefWindowProc.map_or(0, |f| f(h, msg, wp, lp));
    if h != hwnd() || h.is_null() { return def(&s) }
    let button = |b: u32, down: bool| {
        let (x, y) = point(lp);
        let held = if down { HELD.get() | b } else { HELD.get() & !b };
        if down && HELD.get() == 0 { if let Some(f) = s.SetCapture { f(h); } }
        if !down && held == 0 && HELD.get() != 0 { HELD.set(0); if let Some(f) = s.ReleaseCapture { f() } }
        HELD.set(held);
        if down { if let Some(f) = s.SetFocus { f(h) } }
        w::press(b, down, x as f64, y as f64, keys());
        1
    };
    match msg {
        WM_PAINT => { paint(&s, h); 1 }
        WM_ERASEBKGND => 1,
        WM_SIZE => { s.InvalidateRect.unwrap()(h, std::ptr::null(), 0); def(&s) }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => button(input::LEFT, true),
        WM_LBUTTONUP => button(input::LEFT, false),
        WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => button(input::RIGHT, true),
        WM_RBUTTONUP => button(input::RIGHT, false),
        WM_MBUTTONDOWN | WM_MBUTTONDBLCLK => button(input::MIDDLE, true),
        WM_MBUTTONUP => button(input::MIDDLE, false),
        WM_MOUSEMOVE => { let (x, y) = point(lp); w::moved(x as f64, y as f64); 1 }
        WM_CAPTURECHANGED => { if HELD.replace(0) != 0 { w::lost() } 0 }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            // (a notch: 120, up or to the left; its place on the screen)
            let d = ((wp >> 16) & 0xFFFF) as u16 as i16 as f64 / 120.0;
            let (x, y) = point(lp);
            let mut p = POINT { x, y };
            s.ScreenToClient.unwrap()(h, &mut p);
            let k = keys();
            if msg == WM_MOUSEWHEEL { w::turn(p.x as f64, p.y as f64, d, 0.0, k) } else { w::turn(p.x as f64, p.y as f64, 0.0, -d, k) }
            1
        }
        WM_SETCURSOR => def(&s),
        WM_CLOSE => { close(); 1 }
        WM_COMMAND if wp & 0xFFFF == IDCANCEL => { close(); 1 }
        WM_DESTROY => {
            // (by REAPER: its docker closed, or REAPER quitting)
            hooked(false);
            HWND_.set(null_mut());
            DOCKED.set(false);
            0
        }
        _ => def(&s),
    }
}

/// the window drawn: the pixmap made the window's size, drawn into, its pixels as SWELL's (0xAARRGGBB) put on it
unsafe fn paint(s: &Swell, h: HWND) {
    let mut ps = PAINTSTRUCT { hdc: null_mut(), erase: 0, paint: RECT::default() };
    let dc = s.BeginPaint.unwrap()(h, &mut ps);
    if !dc.is_null() {
        let mut r = RECT::default();
        s.GetClientRect.unwrap()(h, &mut r);
        let (cw, ch) = ((r.right - r.left).max(1) as u32, (r.bottom - r.top).max(1) as u32);
        PIXELS.with_borrow_mut(|(p, out)| {
            if p.as_ref().is_none_or(|p| p.width() != cw || p.height() != ch) { *p = Pixmap::new(cw, ch) }
            let Some(p) = p else { return };
            w::paint(&mut p.as_mut());
            out.clear();
            out.extend(p.pixels().iter().map(|c| {
                let c = c.demultiply();
                0xFF00_0000 | (c.red() as u32) << 16 | (c.green() as u32) << 8 | c.blue() as u32
            }));
            s.StretchBltFromMem.unwrap()(dc, 0, 0, cw as c_int, ch as c_int, out.as_ptr() as *const c_void, cw as c_int, ch as c_int, cw as c_int);
        });
    }
    s.EndPaint.unwrap()(h, &mut ps);
}

/// a key: the editor's when its window has the focus (1: taken, 0: REAPER's)
unsafe extern "C" fn translate(msg: *mut MSG, _: *mut Accel) -> c_int {
    let Some(m) = msg.as_ref() else { return 0 };
    let Some(s) = s() else { return 0 };
    let focus = s.GetFocus.map_or(null_mut(), |f| f());
    if !ours(m.hwnd) && !ours(focus) { return 0 }
    match m.message {
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let f = m.lparam;
            let keys = (if f & FCONTROL != 0 { 4 } else { 0 }) | (if f & FSHIFT != 0 { 8 } else { 0 }) | (if f & FALT != 0 { 16 } else { 0 }) | (if f & FLWIN != 0 { 32 } else { 0 });
            let (vk, text) = key_of(m.wparam, f);
            if !matches!(vk as c_int, VK_SHIFT | VK_CONTROL | VK_MENU | VK_LWIN) { w::key(vk, &text, keys, false) }
            1
        }
        WM_KEYUP | WM_SYSKEYUP => 1,
        _ => 0,
    }
}

/// SWELL's key (wParam, with FVIRTKEY: a virtual key, letters and digits among them; else a character) as a virtual
/// key and what it types
pub fn key_of(wp: usize, flags: isize) -> (u16, String) {
    if flags & FVIRTKEY == 0 {
        let c = char::from_u32(wp as u32).unwrap_or('\0');
        return (if c == ' ' { 0x20 } else { 0 }, c.to_string());
    }
    let vk = wp as u16;
    let text = match vk {
        0x41..=0x5A => {
            let c = vk as u8 as char;
            if flags & FSHIFT != 0 { c.to_string() } else { c.to_ascii_lowercase().to_string() }
        }
        0x30..=0x39 => (vk as u8 as char).to_string(),
        0x60..=0x69 => ((b'0' + (vk - 0x60) as u8) as char).to_string(),
        _ => String::new(),
    };
    (vk, text)
}

struct Window;

impl Shell for Window {
    fn open(&self, o: &Open) -> bool {
        let Some(s) = s() else { return false };
        close();
        unsafe {
            // (no resource: an empty window; 0x400000: not a child of its parent, + 1: resizable)
            let h = s.SWELL_CreateDialog.unwrap()(null_mut(), 0x400001 as *const c_char, MAIN.get(), proc_, 0);
            if h.is_null() { return false }
            HWND_.set(h);
            let title = CString::new(o.title.replace('\0', "")).unwrap_or_default();
            s.SetDlgItemText.unwrap()(h, 0, title.as_ptr());
            hooked(true);
            let d = DOCK.get();
            if o.docked && d.add.is_some() {
                if let Some(f) = d.update_id { f(IDENT.as_ptr(), o.docker) }
                d.add.unwrap()(h, title.as_ptr(), IDENT.as_ptr(), true);
                DOCKED.set(true);
                if let Some(f) = d.activate { f(h) }
            } else {
                s.SetWindowPos.unwrap()(h, null_mut(), o.x, o.y, o.w.max(300), o.h.max(150), SWP_NOZORDER | SWP_NOACTIVATE);
                s.ShowWindow.unwrap()(h, SW_SHOW);
            }
            if let Some(f) = s.SetFocus { f(h) }
        }
        true
    }
    fn close(&self) { close() }
    fn info(&self) -> Option<Info> {
        let h = hwnd();
        let s = s()?;
        if h.is_null() { return None }
        unsafe {
            let mut r = RECT::default();
            s.GetClientRect.unwrap()(h, &mut r);
            let mut i = Info {
                w: (r.right - r.left) as f64,
                h: (r.bottom - r.top) as f64,
                scale: SCALING.get().map_or(1.0, |f| f() as f64 / 256.0).max(0.25),
                docker: -1,
                keys: keys(),
                ..Info::default()
            };
            if DOCKED.get() {
                let mut floating = false;
                i.docker = DOCK.get().is_child.map_or(-1, |f| f(h, &mut floating));
            }
            if i.docker < 0 {
                let mut wr = RECT::default();
                if s.GetWindowRect.unwrap()(h, &mut wr) {
                    i.x = wr.left as f64;
                    i.y = wr.top as f64;
                    i.fw = i.w;
                    i.fh = i.h;
                }
            }
            i.visible = s.IsWindowVisible.unwrap()(h);
            let mut p = POINT::default();
            s.GetCursorPos.unwrap()(&mut p);
            let under = s.WindowFromPoint.unwrap()(p);
            s.ScreenToClient.unwrap()(h, &mut p);
            i.mx = p.x as f64;
            i.my = p.y as f64;
            i.over = i.visible && ours(under) && p.x >= 0 && p.y >= 0 && (p.x as f64) < i.w && (p.y as f64) < i.h;
            i.focus = ours(s.GetFocus.unwrap()());
            Some(i)
        }
    }
    fn redraw(&self) {
        let h = hwnd();
        if let (Some(s), false) = (s(), h.is_null()) { unsafe { s.InvalidateRect.unwrap()(h, std::ptr::null(), 0); } }
    }
    fn menu(&self, x: i32, y: i32, entries: &[Entry]) -> i32 {
        let (Some(s), h) = (s(), hwnd()) else { return 0 };
        if h.is_null() || entries.is_empty() { return 0 }
        unsafe {
            let mut texts = Vec::new();
            let menu = build(&s, entries, &mut texts);
            let mut p = POINT { x, y };
            s.ClientToScreen.unwrap()(h, &mut p);
            let picked = s.TrackPopupMenu.unwrap()(menu, TPM_RETURNCMD | TPM_NONOTIFY, p.x, p.y, 0, h, std::ptr::null());
            s.DestroyMenu.unwrap()(menu);
            if HELD.replace(0) != 0 { if let Some(f) = s.ReleaseCapture { f() } }
            w::lost();
            picked.max(0)
        }
    }
    fn clipboard(&self) -> Option<String> {
        let s = s()?;
        unsafe {
            if !s.OpenClipboard.unwrap()(hwnd()) { return None }
            let d = s.GetClipboardData.unwrap()(CF_TEXT);
            let mut text = None;
            if !d.is_null() {
                let p = s.GlobalLock.unwrap()(d) as *const u8;
                if !p.is_null() {
                    let n = s.GlobalSize.unwrap()(d).max(0) as usize;
                    let bytes = std::slice::from_raw_parts(p, n);
                    let end = bytes.iter().position(|&b| b == 0).unwrap_or(n);
                    text = Some(String::from_utf8_lossy(&bytes[..end]).replace("\r\n", "\n"));
                    s.GlobalUnlock.unwrap()(d);
                }
            }
            s.CloseClipboard.unwrap()();
            text
        }
    }
    fn set_clipboard(&self, text: &str) -> bool {
        let Some(s) = s() else { return false };
        let bytes = text.replace('\0', "");
        unsafe {
            if !s.OpenClipboard.unwrap()(hwnd()) { return false }
            s.EmptyClipboard.unwrap()();
            let d = s.GlobalAlloc.unwrap()(0, bytes.len() as c_int + 1);
            let p = if d.is_null() { null_mut() } else { s.GlobalLock.unwrap()(d) as *mut u8 };
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
                *p.add(bytes.len()) = 0;
                s.GlobalUnlock.unwrap()(d);
                s.SetClipboardData.unwrap()(CF_TEXT, d);   // (SWELL's from now on)
            }
            s.CloseClipboard.unwrap()();
            !p.is_null()
        }
    }
}

/// a popup menu of the entries (their labels kept in `texts` until it's shown)
unsafe fn build(s: &Swell, entries: &[Entry], texts: &mut Vec<CString>) -> HMENU {
    let menu = s.CreatePopupMenu.unwrap()();
    for (i, e) in entries.iter().enumerate() {
        let mut mi = MENUITEMINFO { size: size_of::<MENUITEMINFO>() as u32, mask: MIIM_TYPE, kind: MFT_STRING, state: 0, id: 0, submenu: null_mut(),
                                    checked: null_mut(), unchecked: null_mut(), data: 0, text: null_mut(), cch: 0, bitmap: null_mut() };
        let mut label = |l: &str| { texts.push(CString::new(l.replace('\0', "")).unwrap_or_default()); texts.last_mut().unwrap().as_ptr() as *mut c_char };
        match e {
            Entry::Separator => mi.kind = MFT_SEPARATOR,
            Entry::Item { label: l, number, grayed, checked } => {
                mi.mask |= MIIM_ID | MIIM_STATE;
                mi.id = *number;
                mi.state = if *grayed { MFS_GRAYED } else { 0 } | if *checked { MFS_CHECKED } else { 0 };
                mi.text = label(l);
            }
            Entry::Submenu { label: l, entries } => {
                mi.mask |= MIIM_SUBMENU;
                mi.text = label(l);
                mi.submenu = build(s, entries, texts);
            }
        }
        s.InsertMenuItem.unwrap()(menu, i as c_int, 1, &mut mi);
    }
    menu
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swells_keys() {
        assert_eq!(key_of(0x41, FVIRTKEY), (0x41, "a".into()));
        assert_eq!(key_of(0x41, FVIRTKEY | FSHIFT), (0x41, "A".into()));
        assert_eq!(key_of(0x25, FVIRTKEY), (0x25, String::new()), "the left arrow");
        assert_eq!(key_of('!' as usize, 0), (0, "!".into()));
        assert_eq!(key_of(0xE9, 0), (0, "é".into()));
        assert_eq!(key_of(0x20, 0), (0x20, " ".into()));
        assert_eq!(key_of(0x63, FVIRTKEY), (0x63, "3".into()));
        assert_eq!(point(0xFFFF_0005), (5, -1));
    }
}
