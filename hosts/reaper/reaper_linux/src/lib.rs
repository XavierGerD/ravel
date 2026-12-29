//! Ravel's extension for REAPER on Linux (reaper_ScoreEditor.so: hosts/reaper/build_linux.sh): the editor's window,
//! one of SWELL's (window.rs, swell.rs), drawn by linux/score_linux; REAPER put under the core (reaper_host); the
//! editor's action, which opens it as REAPER starts (score_ffi's action.rs); its button on the main toolbar.
//!
//! REAPER hands an extension SWELL's functions first (SWELL_dllMain, as WDL's swell-modstub-generic.cpp has a
//! plugin take them), then its own (ReaperPluginEntry).

pub mod swell;
pub mod window;

use std::cell::Cell;
use std::ffi::{c_int, c_void, CStr};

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

    reaper_host::toolbar::install(get, reg);   // (its button on the main toolbar)
    reaper_host::install(get);   // (before the core's API is registered)
    reaper_host::update::version(env!("CARGO_PKG_VERSION"));
    score_linux::install_core();
    score_linux::register(reg);
    score_ffi::action::install(reg);   // its action, and the editor opened as REAPER starts
    1
}
