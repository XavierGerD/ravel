//! The parts of SWELL (WDL's Win32 for Linux, which REAPER's windows are made with) this uses: its functions, found
//! by name through the GetFunc REAPER hands the extension's SWELL_dllMain, and its types and numbers as WDL's
//! swell-types.h has them for Linux (not always Windows': a BOOL is a signed char, ShowWindow's SW_SHOW is 2, a key's
//! lParam is its modifiers).

#![allow(non_snake_case, clippy::upper_case_acronyms)]

use std::ffi::{c_char, c_int, c_void};

pub type HWND = *mut c_void;
pub type HDC = *mut c_void;
pub type HMENU = *mut c_void;
pub type HANDLE = *mut c_void;
pub type BOOL = i8;
pub type WndProc = unsafe extern "C" fn(HWND, u32, usize, isize) -> isize;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct RECT { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 }
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct POINT { pub x: i32, pub y: i32 }
#[repr(C)]
pub struct PAINTSTRUCT { pub hdc: HDC, pub erase: BOOL, pub paint: RECT }
#[repr(C)]
pub struct MSG { pub hwnd: HWND, pub message: u32, pub wparam: usize, pub lparam: isize, pub time: u32, pub pt: POINT }
#[repr(C)]
pub struct MENUITEMINFO {
    pub size: u32,
    pub mask: u32,
    pub kind: u32,
    pub state: u32,
    pub id: u32,
    pub submenu: HMENU,
    pub checked: *mut c_void,
    pub unchecked: *mut c_void,
    pub data: usize,
    pub text: *mut c_char,
    pub cch: c_int,
    pub bitmap: *mut c_void,
}

pub const WM_DESTROY: u32 = 0x0002;
pub const WM_SIZE: u32 = 0x0005;
pub const WM_PAINT: u32 = 0x000F;
pub const WM_CLOSE: u32 = 0x0010;
pub const WM_ERASEBKGND: u32 = 0x0014;
pub const WM_SETCURSOR: u32 = 0x0020;
pub const WM_KEYDOWN: u32 = 0x0100;
pub const WM_KEYUP: u32 = 0x0101;
pub const WM_SYSKEYDOWN: u32 = 0x0104;
pub const WM_SYSKEYUP: u32 = 0x0105;
pub const WM_COMMAND: u32 = 0x0111;
pub const WM_MOUSEMOVE: u32 = 0x0200;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_LBUTTONDBLCLK: u32 = 0x0203;
pub const WM_RBUTTONDOWN: u32 = 0x0204;
pub const WM_RBUTTONUP: u32 = 0x0205;
pub const WM_RBUTTONDBLCLK: u32 = 0x0206;
pub const WM_MBUTTONDOWN: u32 = 0x0207;
pub const WM_MBUTTONUP: u32 = 0x0208;
pub const WM_MBUTTONDBLCLK: u32 = 0x0209;
pub const WM_MOUSEWHEEL: u32 = 0x020A;
pub const WM_MOUSEHWHEEL: u32 = 0x020E;
pub const WM_CAPTURECHANGED: u32 = 0x0215;
pub const IDCANCEL: usize = 2;

pub const FVIRTKEY: isize = 1;
pub const FSHIFT: isize = 4;
pub const FCONTROL: isize = 8;
pub const FALT: isize = 0x10;
pub const FLWIN: isize = 0x20;
pub const VK_SHIFT: c_int = 0x10;
pub const VK_CONTROL: c_int = 0x11;
pub const VK_MENU: c_int = 0x12;
pub const VK_LWIN: c_int = 0x5B;

pub const SW_SHOW: c_int = 2;
pub const SWP_NOZORDER: c_int = 4;
pub const SWP_NOACTIVATE: c_int = 8;
pub const TPM_NONOTIFY: c_int = 0x80;
pub const TPM_RETURNCMD: c_int = 0x100;
pub const MIIM_ID: u32 = 1;
pub const MIIM_STATE: u32 = 2;
pub const MIIM_TYPE: u32 = 4;
pub const MIIM_SUBMENU: u32 = 8;
pub const MFT_STRING: u32 = 0;
pub const MFT_SEPARATOR: u32 = 0x800;
pub const MFS_GRAYED: u32 = 3;
pub const MFS_CHECKED: u32 = 8;
pub const CF_TEXT: u32 = 1;

pub type GetFunc = unsafe extern "C" fn(*const c_char) -> *mut c_void;

macro_rules! swell {
    ($($name:ident : fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        /// SWELL's functions (None: this REAPER's SWELL hasn't it)
        #[derive(Clone, Copy)]
        pub struct Swell { $(pub $name: Option<unsafe extern "C" fn($($arg),*) $(-> $ret)?>,)* }
        impl Swell {
            /// each found by name (`get` must be SWELL's GetFunc)
            pub unsafe fn load(get: GetFunc) -> Swell {
                Swell { $($name: {
                    let p = get(concat!(stringify!($name), "\0").as_ptr() as *const c_char);
                    if p.is_null() { None } else { Some(std::mem::transmute::<*mut c_void, unsafe extern "C" fn($($arg),*) $(-> $ret)?>(p)) }
                },)* }
            }
            /// whether those a window needs are all there
            pub fn complete(&self) -> bool { true $(&& self.$name.is_some())* }
        }
    };
}

swell! {
    SWELL_CreateDialog: fn(*mut c_void, *const c_char, HWND, WndProc, isize) -> HWND;
    DestroyWindow: fn(HWND);
    ShowWindow: fn(HWND, c_int);
    SetDlgItemText: fn(HWND, c_int, *const c_char) -> BOOL;
    DefWindowProc: fn(HWND, u32, usize, isize) -> isize;
    InvalidateRect: fn(HWND, *const RECT, c_int) -> BOOL;
    BeginPaint: fn(HWND, *mut PAINTSTRUCT) -> HDC;
    EndPaint: fn(HWND, *mut PAINTSTRUCT) -> BOOL;
    StretchBltFromMem: fn(HDC, c_int, c_int, c_int, c_int, *const c_void, c_int, c_int, c_int);
    GetClientRect: fn(HWND, *mut RECT);
    GetWindowRect: fn(HWND, *mut RECT) -> bool;
    SetWindowPos: fn(HWND, HWND, c_int, c_int, c_int, c_int, c_int);
    ClientToScreen: fn(HWND, *mut POINT);
    ScreenToClient: fn(HWND, *mut POINT);
    GetCursorPos: fn(*mut POINT);
    GetFocus: fn() -> HWND;
    SetFocus: fn(HWND);
    WindowFromPoint: fn(POINT) -> HWND;
    IsChild: fn(HWND, HWND) -> c_int;
    IsWindowVisible: fn(HWND) -> bool;
    GetAsyncKeyState: fn(c_int) -> u16;
    SetCapture: fn(HWND) -> HWND;
    ReleaseCapture: fn();
    CreatePopupMenu: fn() -> HMENU;
    InsertMenuItem: fn(HMENU, c_int, BOOL, *mut MENUITEMINFO);
    TrackPopupMenu: fn(HMENU, c_int, c_int, c_int, c_int, HWND, *const RECT) -> c_int;
    DestroyMenu: fn(HMENU);
    OpenClipboard: fn(HWND) -> bool;
    CloseClipboard: fn();
    EmptyClipboard: fn();
    GetClipboardData: fn(u32) -> HANDLE;
    SetClipboardData: fn(u32, HANDLE);
    GlobalAlloc: fn(c_int, c_int) -> HANDLE;
    GlobalLock: fn(HANDLE) -> *mut c_void;
    GlobalUnlock: fn(HANDLE);
    GlobalSize: fn(HANDLE) -> c_int;
}

/// SWELL's own scale (256: 1), when it has one
pub type Scaling = unsafe extern "C" fn() -> c_int;

/// a mouse message's place (its lParam): x and y, signed
pub fn point(lp: isize) -> (i32, i32) { ((lp & 0xFFFF) as u16 as i16 as i32, ((lp >> 16) & 0xFFFF) as u16 as i16 as i32) }
