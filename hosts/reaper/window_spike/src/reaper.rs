//! REAPER's side: the plugin entry's record, the functions found through GetFunc, and the
//! records registered with plugin_register (they must stay where they are while registered).

use std::ffi::{c_char, c_int, c_void, CString};
use std::sync::OnceLock;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::MSG;

pub type Raw = *mut c_void;
pub type Register = unsafe extern "C" fn(*const c_char, *mut c_void) -> c_int;
pub type GetFunc = unsafe extern "C" fn(*const c_char) -> *mut c_void;

#[repr(C)]
pub struct PluginInfo {
    pub caller_version: c_int,
    pub hwnd_main: Raw,
    pub register: Option<Register>,
    pub get_func: Option<GetFunc>,
}

/// REAPER's functions the spike uses (all from REAPER's C API: nothing here is ReaScript only)
#[derive(Default)]
pub struct Api {
    pub register: Option<Register>,
    pub main: usize,
    pub console: Option<unsafe extern "C" fn(*const c_char)>,
    pub version: Option<unsafe extern "C" fn() -> *const c_char>,
    pub dock_add: Option<unsafe extern "C" fn(Raw, *const c_char, *const c_char, bool)>,
    pub dock_remove: Option<unsafe extern "C" fn(Raw)>,
    pub dock_activate: Option<unsafe extern "C" fn(Raw)>,
    pub dock_is_child: Option<unsafe extern "C" fn(Raw, *mut bool) -> c_int>,
    pub main_on_command: Option<unsafe extern "C" fn(c_int, c_int)>,
    pub save_project_ex: Option<unsafe extern "C" fn(Raw, *const c_char, c_int)>,
    pub open_project: Option<unsafe extern "C" fn(*const c_char)>,
    pub resource_path: Option<unsafe extern "C" fn() -> *const c_char>,
    pub reverse_named: Option<unsafe extern "C" fn(c_int) -> *const c_char>,
    pub toggle_state: Option<unsafe extern "C" fn(c_int) -> c_int>,
    pub refresh_toolbar: Option<unsafe extern "C" fn(c_int, c_int)>,
    pub count_tracks: Option<unsafe extern "C" fn(Raw) -> c_int>,
    pub section: Option<unsafe extern "C" fn(c_int) -> Raw>,
    pub count_shortcuts: Option<unsafe extern "C" fn(Raw, c_int) -> c_int>,
    pub shortcut_desc: Option<unsafe extern "C" fn(Raw, c_int, c_int, *mut c_char, c_int) -> bool>,
    pub toolbar_get: Option<unsafe extern "C" fn(*const c_char, c_int, *mut c_int, *mut c_int, *mut *const c_char, *mut *const c_char) -> bool>,
    pub toolbar_add: Option<unsafe extern "C" fn(*const c_char, c_int, c_int, c_int, *const c_char, *const c_char, c_int) -> bool>,
    pub toolbar_delete: Option<unsafe extern "C" fn(*const c_char, c_int, c_int) -> bool>,
}

static API: OnceLock<Api> = OnceLock::new();

pub fn api() -> &'static Api {
    API.get_or_init(Api::default)
}

unsafe fn find<T: Copy>(get: GetFunc, name: &str) -> Option<T> {
    let c = CString::new(name).ok()?;
    let p = get(c.as_ptr());
    if p.is_null() { None } else { Some(std::mem::transmute_copy::<*mut c_void, T>(&p)) }
}

pub unsafe fn load(rec: &PluginInfo) {
    let mut a = Api { register: rec.register, main: rec.hwnd_main as usize, ..Api::default() };
    if let Some(g) = rec.get_func {
        a.console = find(g, "ShowConsoleMsg");
        a.version = find(g, "GetAppVersion");
        a.dock_add = find(g, "DockWindowAddEx");
        a.dock_remove = find(g, "DockWindowRemove");
        a.dock_activate = find(g, "DockWindowActivate");
        a.dock_is_child = find(g, "DockIsChildOfDock");
        a.main_on_command = find(g, "Main_OnCommand");
        a.save_project_ex = find(g, "Main_SaveProjectEx");
        a.open_project = find(g, "Main_openProject");
        a.resource_path = find(g, "GetResourcePath");
        a.reverse_named = find(g, "ReverseNamedCommandLookup");
        a.toggle_state = find(g, "GetToggleCommandState");
        a.refresh_toolbar = find(g, "RefreshToolbar2");
        a.count_tracks = find(g, "CountTracks");
        a.section = find(g, "SectionFromUniqueID");
        a.count_shortcuts = find(g, "CountActionShortcuts");
        a.shortcut_desc = find(g, "GetActionShortcutDesc");
        a.toolbar_get = find(g, "GetCustomMenuOrToolbarItem");
        a.toolbar_add = find(g, "AddCustomMenuOrToolbarItem");
        a.toolbar_delete = find(g, "DeleteCustomMenuOrToolbarItem");
    }
    let _ = API.set(a);
}

pub fn main_hwnd() -> HWND {
    HWND(api().main as *mut c_void)
}

/// plugin_register(name, what): what REAPER answers (0: refused)
pub fn register(name: &str, what: *mut c_void) -> c_int {
    let Some(r) = api().register else { return 0 };
    let Ok(c) = CString::new(name) else { return 0 };
    unsafe { r(c.as_ptr(), what) }
}

pub fn log(msg: &str) {
    if let (Some(f), Ok(s)) = (api().console, CString::new(format!("Window spike: {msg}\n"))) {
        unsafe { f(s.as_ptr()) }
    }
}

pub fn app_version() -> String {
    match api().version {
        Some(f) => unsafe {
            let p = f();
            if p.is_null() { String::new() } else { std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned() }
        },
        None => String::new(),
    }
}

fn text_of(p: *const c_char) -> String {
    if p.is_null() { String::new() } else { unsafe { std::ffi::CStr::from_ptr(p) }.to_string_lossy().into_owned() }
}

/// REAPER's resource folder (the user's: %APPDATA%\REAPER)
pub fn resource_path() -> String {
    api().resource_path.map_or(String::new(), |f| text_of(unsafe { f() }))
}

/// an action's name for a script or an extension's action (its named command), else ""
pub fn command_name(cmd: i32) -> String {
    api().reverse_named.map_or(String::new(), |f| text_of(unsafe { f(cmd) }))
}

pub fn run_command(cmd: i32) {
    if let Some(f) = api().main_on_command {
        unsafe { f(cmd, 0) }
    }
}

pub fn toggle_state(cmd: i32) -> i32 {
    api().toggle_state.map_or(-2, |f| unsafe { f(cmd) })
}

pub fn count_tracks() -> i32 {
    api().count_tracks.map_or(-1, |f| unsafe { f(std::ptr::null_mut()) })
}

/// the docker the window is in (0...), -1 floating; whether that docker floats
pub fn dock_of(h: HWND) -> (i32, bool) {
    let mut floating = false;
    let d = api().dock_is_child.map_or(-2, |f| unsafe { f(h.0, &mut floating) });
    (d, floating)
}

/// the action's shortcuts in the main section, as REAPER describes them
pub fn shortcuts(cmd: i32) -> Vec<String> {
    let a = api();
    let (Some(sec), Some(count), Some(desc)) = (a.section, a.count_shortcuts, a.shortcut_desc) else { return vec![] };
    unsafe {
        let s = sec(0);
        (0..count(s, cmd))
            .map(|i| {
                let mut buf = [0 as c_char; 128];
                desc(s, cmd, i, buf.as_mut_ptr(), buf.len() as c_int);
                std::ffi::CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned()
            })
            .collect()
    }
}

pub const TOOLBAR: &std::ffi::CStr = c"Main toolbar";

/// the command's place on the main toolbar, or -1
pub fn toolbar_find(cmd: i32) -> i32 {
    let Some(get) = api().toolbar_get else { return -2 };
    for i in 0..1000 {
        let mut c = 0;
        if !unsafe { get(TOOLBAR.as_ptr(), i, &mut c, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) } {
            return -1;
        }
        if c == cmd {
            return i;
        }
    }
    -1
}

// ---- what's registered ----

/// accelerator_register_t: translateAccel answers 0 (not ours), 1 (eaten), -1 (to the window),
/// -20 (Windows: WM_SYSKEY* and VK_MENU to the window too), -666 (to REAPER's main shortcuts)
#[repr(C)]
pub struct AccelReg {
    pub translate: unsafe extern "C" fn(*mut MSG, *mut AccelReg) -> c_int,
    pub is_local: bool,
    pub user: *mut c_void,
}

/// gaccel_register_t: an action with its default shortcut (ACCEL, then its name)
#[repr(C)]
pub struct GaccelReg {
    pub f_virt: u8,
    pub key: u16,
    pub cmd: u16,
    pub desc: *const c_char,
}
