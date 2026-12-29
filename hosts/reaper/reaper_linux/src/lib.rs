//! Ravel's extension for REAPER on Linux (reaper_ScoreEditor.so: hosts/reaper/build_linux.sh): the editor's window,
//! one of SWELL's (window.rs, swell.rs), drawn by linux/score_linux; REAPER put under the core (reaper_host); the
//! editor's action, which opens it as REAPER starts (score_ffi's action.rs); its button on the main toolbar.
//!
//! REAPER hands an extension SWELL's functions first (SWELL_dllMain, as WDL's swell-modstub-generic.cpp has a
//! plugin take them), then its own (ReaperPluginEntry).

pub mod swell;
pub mod window;

use std::cell::Cell;
use std::ffi::{c_char, c_int, c_void, CStr};

use swell::{GetFunc, HWND};

thread_local! { static SWELL_GET: Cell<Option<GetFunc>> = const { Cell::new(None) }; }

/// SWELL's GetFunc handed over (callMode 1: DLL_PROCESS_ATTACH)
///
/// # Safety
/// As REAPER calls it: `get` SWELL's GetFunc.
#[no_mangle]
pub unsafe extern "C" fn SWELL_dllMain(_instance: *mut c_void, mode: u32, get: Option<GetFunc>) -> c_int {
    if mode == 1 {
        let Some(get) = get else { return 0 };
        SWELL_GET.set(Some(get));
    }
    1
}

/// reaper_plugin_info_t
#[repr(C)]
pub struct PluginInfo {
    caller_version: c_int,
    hwnd_main: HWND,
    register: Option<window::Register>,
    get_func: Option<GetFunc>,
}
const REAPER_PLUGIN_VERSION: c_int = 0x20E;

/// The extension loaded (`rec`), or unloaded (null): 1 loaded
///
/// # Safety
/// As REAPER calls it.
#[no_mangle]
pub unsafe extern "C" fn ReaperPluginEntry(_instance: *mut c_void, rec: *const PluginInfo) -> c_int {
    let Some(rec) = rec.as_ref() else {
        score_ffi::action::remove();
        score_linux::window::detach();
        window::close();
        return 0;
    };
    let (Some(reg), Some(get)) = (rec.register, rec.get_func) else { return 0 };
    if rec.caller_version != REAPER_PLUGIN_VERSION { return 0 }
    let Some(swell_get) = SWELL_GET.get() else { return 0 };
    let find = |name: &CStr| { let p = get(name.as_ptr()); (!p.is_null()).then_some(p) };
    let dock = window::Dock {
        add: find(c"DockWindowAddEx").map(|p| std::mem::transmute::<*mut c_void, _>(p)),
        remove: find(c"DockWindowRemove").map(|p| std::mem::transmute::<*mut c_void, _>(p)),
        activate: find(c"DockWindowActivate").map(|p| std::mem::transmute::<*mut c_void, _>(p)),
        is_child: find(c"DockIsChildOfDock").map(|p| std::mem::transmute::<*mut c_void, _>(p)),
        update_id: find(c"Dock_UpdateDockID").map(|p| std::mem::transmute::<*mut c_void, _>(p)),
    };
    let sw = swell::Swell::load(swell_get);
    let scaling = { let p = swell_get(c"SWELL_GetScaling256".as_ptr()); (!p.is_null()).then(|| std::mem::transmute::<*mut c_void, swell::Scaling>(p)) };
    if !window::init(sw, scaling, dock, reg, rec.hwnd_main) { return 0 }

    toolbar::init(get);
    reg(c"API_ScoreEditor_ToolbarButton".as_ptr(), toolbar::button as unsafe extern "C" fn(c_int, bool) -> c_int as *mut c_void);
    reg(c"APIdef_ScoreEditor_ToolbarButton".as_ptr(), b"int\0int,bool\0command_id,add\0Adds (add=true) or removes the Score Editor's button on REAPER's main toolbar, for that action. Returns 1 when the button is there, 0 when it isn't, -1 when REAPER has no toolbar API.\0".as_ptr() as *mut c_void);
    reg(c"APIvararg_ScoreEditor_ToolbarButton".as_ptr(), toolbar::button_v as unsafe extern "C" fn(*mut *mut c_void, c_int) -> *mut c_void as *mut c_void);

    reaper_host::install(get);   // (before the core's API is registered)
    reaper_host::update::version(env!("CARGO_PKG_VERSION"));
    score_linux::install_core();
    score_linux::register(reg);
    score_ffi::action::install(reg);   // its action, and the editor opened as REAPER starts
    1
}

/// The Score Editor's button on REAPER's main toolbar (REAPER 7.11 and later), as macOS's extension has it
mod toolbar {
    use super::*;

    type Get = unsafe extern "C" fn(*const c_char, c_int, *mut c_int, *mut c_int, *mut *const c_char, *mut *const c_char) -> bool;
    type Add = unsafe extern "C" fn(*const c_char, c_int, c_int, c_int, *const c_char, *const c_char, c_int) -> bool;
    type Delete = unsafe extern "C" fn(*const c_char, c_int, c_int) -> bool;
    thread_local! { static F: Cell<Option<(Get, Add, Delete)>> = const { Cell::new(None) }; }
    const TOOLBAR: &CStr = c"Main toolbar";

    pub unsafe fn init(get: GetFunc) {
        let (g, a, d) = (get(c"GetCustomMenuOrToolbarItem".as_ptr()), get(c"AddCustomMenuOrToolbarItem".as_ptr()), get(c"DeleteCustomMenuOrToolbarItem".as_ptr()));
        if !g.is_null() && !a.is_null() && !d.is_null() {
            F.set(Some((std::mem::transmute::<*mut c_void, Get>(g), std::mem::transmute::<*mut c_void, Add>(a), std::mem::transmute::<*mut c_void, Delete>(d))));
        }
    }
    /// the button: Ravel's icon (Data/toolbar_icons/ravel.png in REAPER's resource folder, which the editor writes before
    /// it asks for the button), its name the tooltip. An older one was its name in text (OLD_ICON).
    const BUTTON: &CStr = c"Ravel";
    const ICON: &CStr = c"ravel.png";
    const OLD_ICON: &CStr = c"text_wide";

    /// the button's position on the main toolbar, and its icon
    unsafe fn find(g: Get, command: c_int) -> Option<(c_int, *const c_char)> {
        for i in 0..1000 {
            let (mut c, mut icon) = (0, std::ptr::null());
            if !g(TOOLBAR.as_ptr(), i, &mut c, std::ptr::null_mut(), std::ptr::null_mut(), &mut icon) { return None }
            if c == command { return Some((i, icon)) }
        }
        None
    }
    pub unsafe extern "C" fn button(command: c_int, add: bool) -> c_int {
        let Some((g, a, d)) = F.get() else { return -1 };
        if command <= 0 { return 0 }
        let at = find(g, command);
        if add && at.is_none() {
            return a(TOOLBAR.as_ptr(), -1, command, 0, BUTTON.as_ptr(), ICON.as_ptr(), 0) as c_int;
        }
        match (add, at) {
            // (an older one: the icon in its place; one the user changed stays)
            (true, Some((i, icon))) if !icon.is_null() && CStr::from_ptr(icon) == OLD_ICON => {
                d(TOOLBAR.as_ptr(), i, 0);
                a(TOOLBAR.as_ptr(), i, command, 0, BUTTON.as_ptr(), ICON.as_ptr(), 0);
            }
            (false, Some((i, _))) => { d(TOOLBAR.as_ptr(), i, 0); }
            _ => {}
        }
        find(g, command).is_some() as c_int
    }
    pub unsafe extern "C" fn button_v(a: *mut *mut c_void, n: c_int) -> *mut c_void {
        if n < 2 { return -1isize as *mut c_void }
        button(*a as isize as c_int, *a.add(1) as isize != 0) as isize as *mut c_void
    }
}
