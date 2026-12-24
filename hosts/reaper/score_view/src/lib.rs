//! The Score Editor's score view: a REAPER extension (reaper_score_view.dll) drawing the page
//! view's pages with Direct2D, and panning / zooming them at once, over the Score Editor's own
//! window. The Lua sends what to draw (format.rs).

#[cfg(windows)]
pub mod clipboard;
#[cfg(windows)]
pub mod core_api;
#[cfg(windows)]
pub mod editor_window;
#[cfg(windows)]
pub mod frame;
#[cfg(windows)]
pub mod offscreen;
#[cfg(windows)]
pub mod popup;
#[cfg(windows)]
pub mod render;
#[cfg(windows)]
pub mod window;

#[cfg(windows)]
mod plugin {
    use std::ffi::{c_char, c_int, c_void, CStr, CString};
    use std::panic::catch_unwind;

    use windows::Win32::Foundation::HINSTANCE;

    use crate::window;

    const REAPER_PLUGIN_VERSION: c_int = 0x20E;

    #[repr(C)]
    pub struct ReaperPluginInfo {
        caller_version: c_int,
        hwnd_main: *mut c_void,
        register: Option<unsafe extern "C" fn(name: *const c_char, info: *mut c_void) -> c_int>,
        get_func: Option<unsafe extern "C" fn(name: *const c_char) -> *mut c_void>,
    }

    static mut SHOW_CONSOLE: Option<unsafe extern "C" fn(*const c_char)> = None;

    /// a line in REAPER's console (errors, what Attach found)
    pub fn log(msg: &str) {
        unsafe {
            if let Some(f) = SHOW_CONSOLE {
                if let Ok(s) = CString::new(format!("Score view: {msg}\n")) {
                    f(s.as_ptr());
                }
            }
        }
    }

    unsafe fn cstr<'a>(p: *const c_void) -> &'a str {
        if p.is_null() { "" } else { CStr::from_ptr(p as *const c_char).to_str().unwrap_or("") }
    }
    unsafe fn int(p: *const c_void) -> i32 {
        p as isize as i32
    }
    unsafe fn dbl(p: *const c_void) -> f64 {
        if p.is_null() { 0.0 } else { *(p as *const f64) }
    }
    fn guard<T>(default: T, f: impl FnOnce() -> T) -> T {
        catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or(default)
    }

    // ---- the API (C signatures, for extensions) and its ReaScript wrappers (varargs) ----

    unsafe extern "C" fn attach() -> bool {
        guard(false, window::attach)
    }
    unsafe extern "C" fn attach_v(_: *mut *mut c_void, _: c_int) -> *mut c_void {
        attach() as isize as *mut c_void
    }
    unsafe extern "C" fn detach() {
        guard((), window::detach)
    }
    unsafe extern "C" fn detach_v(_: *mut *mut c_void, _: c_int) -> *mut c_void {
        detach();
        std::ptr::null_mut()
    }
    unsafe extern "C" fn set_rect(x: c_int, y: c_int, w: c_int, h: c_int) {
        guard((), || window::set_rect(x, y, w, h))
    }
    unsafe extern "C" fn set_rect_v(a: *mut *mut c_void, n: c_int) -> *mut c_void {
        if n >= 4 {
            set_rect(int(*a), int(*a.add(1)), int(*a.add(2)), int(*a.add(3)));
        }
        std::ptr::null_mut()
    }
    unsafe extern "C" fn set_scene(text: *const c_char) {
        let t = cstr(text as *const c_void);
        guard((), || window::set_scene(t))
    }
    unsafe extern "C" fn set_scene_v(a: *mut *mut c_void, n: c_int) -> *mut c_void {
        if n >= 1 { set_scene(*a as *const c_char) }
        std::ptr::null_mut()
    }
    unsafe extern "C" fn set_line(id: c_int, text: *const c_char) {
        let t = cstr(text as *const c_void);
        guard((), || window::set_line(id, t))
    }
    unsafe extern "C" fn set_line_v(a: *mut *mut c_void, n: c_int) -> *mut c_void {
        if n >= 2 { set_line(int(*a), *a.add(1) as *const c_char) }
        std::ptr::null_mut()
    }
    unsafe extern "C" fn has_line(id: c_int) -> bool {
        guard(false, || window::has_line(id))
    }
    unsafe extern "C" fn has_line_v(a: *mut *mut c_void, n: c_int) -> *mut c_void {
        if n < 1 { return std::ptr::null_mut() }
        has_line(int(*a)) as isize as *mut c_void
    }
    unsafe extern "C" fn set_overlay(text: *const c_char) {
        let t = cstr(text as *const c_void);
        guard((), || window::set_overlay(t))
    }
    unsafe extern "C" fn set_overlay_v(a: *mut *mut c_void, n: c_int) -> *mut c_void {
        if n >= 1 { set_overlay(*a as *const c_char) }
        std::ptr::null_mut()
    }
    unsafe extern "C" fn set_view(x: f64, y: f64, sp: f64) {
        guard((), || window::set_view(x, y, sp))
    }
    unsafe extern "C" fn set_view_v(a: *mut *mut c_void, n: c_int) -> *mut c_void {
        if n >= 3 { set_view(dbl(*a), dbl(*a.add(1)), dbl(*a.add(2))) }
        std::ptr::null_mut()
    }
    unsafe extern "C" fn get_view(x: *mut f64, y: *mut f64, sp: *mut f64, changed: *mut c_int) {
        let (vx, vy, vsp, ch) = guard((0.0, 0.0, 0.0, false), window::get_view);
        if !x.is_null() { *x = vx }
        if !y.is_null() { *y = vy }
        if !sp.is_null() { *sp = vsp }
        if !changed.is_null() { *changed = ch as c_int }
    }
    unsafe extern "C" fn get_view_v(a: *mut *mut c_void, n: c_int) -> *mut c_void {
        if n >= 4 {
            get_view(*a as *mut f64, *a.add(1) as *mut f64, *a.add(2) as *mut f64, *a.add(3) as *mut c_int);
        }
        std::ptr::null_mut()
    }
    unsafe extern "C" fn dump(path: *const c_char) -> bool {
        let p = cstr(path as *const c_void).to_string();
        guard(false, || window::dump(&p))
    }
    unsafe extern "C" fn dump_v(a: *mut *mut c_void, n: c_int) -> *mut c_void {
        if n < 1 { return std::ptr::null_mut() }
        dump(*a as *const c_char) as isize as *mut c_void
    }
    unsafe extern "C" fn show_menu(x: c_int, y: c_int, menu: *const c_char) -> c_int {
        // (the labels as REAPER's gfx.showmenu reads them: UTF-8, a stray byte not losing the menu)
        let m = if menu.is_null() { String::new() } else { CStr::from_ptr(menu).to_string_lossy().into_owned() };
        guard(0, || crate::popup::show(x, y, &m))
    }
    unsafe extern "C" fn show_menu_v(a: *mut *mut c_void, n: c_int) -> *mut c_void {
        if n < 3 { return std::ptr::null_mut() }
        show_menu(int(*a), int(*a.add(1)), *a.add(2) as *const c_char) as isize as *mut c_void
    }
    // (the text handed back: kept until the next call)
    static CLIP_TEXT: std::sync::Mutex<Option<CString>> = std::sync::Mutex::new(None);
    unsafe extern "C" fn get_clipboard() -> *const c_char {
        guard(std::ptr::null(), || {
            let t = crate::clipboard::get().unwrap_or_default().replace('\0', "");
            let mut kept = CLIP_TEXT.lock().unwrap_or_else(|e| e.into_inner());
            *kept = Some(CString::new(t).unwrap_or_default());
            kept.as_ref().map_or(std::ptr::null(), |c| c.as_ptr())
        })
    }
    unsafe extern "C" fn get_clipboard_v(_: *mut *mut c_void, _: c_int) -> *mut c_void {
        get_clipboard() as *mut c_void
    }
    unsafe extern "C" fn set_clipboard(text: *const c_char) -> bool {
        let t = if text.is_null() { String::new() } else { CStr::from_ptr(text).to_string_lossy().into_owned() };
        guard(false, || crate::clipboard::set(&t))
    }
    unsafe extern "C" fn set_clipboard_v(a: *mut *mut c_void, n: c_int) -> *mut c_void {
        if n < 1 { return std::ptr::null_mut() }
        set_clipboard(*a as *const c_char) as isize as *mut c_void
    }
    // (the answer handed back: kept until the next call)
    static WINDOW_TEXT: std::sync::Mutex<Option<CString>> = std::sync::Mutex::new(None);
    unsafe extern "C" fn editor_window(json: *const c_char) -> *const c_char {
        let j = if json.is_null() { String::new() } else { CStr::from_ptr(json).to_string_lossy().into_owned() };
        let text = guard(r#"{"open":false}"#.to_string(), || crate::editor_window::op(&j));
        let mut kept = WINDOW_TEXT.lock().unwrap_or_else(|e| e.into_inner());
        *kept = Some(CString::new(text).unwrap_or_default());
        kept.as_ref().map_or(std::ptr::null(), |c| c.as_ptr())
    }
    unsafe extern "C" fn editor_window_v(a: *mut *mut c_void, n: c_int) -> *mut c_void {
        if n < 1 { return std::ptr::null_mut() }
        editor_window(*a as *const c_char) as *mut c_void
    }
    unsafe extern "C" fn panning() -> bool {
        guard(false, window::panning)
    }
    unsafe extern "C" fn panning_v(_: *mut *mut c_void, _: c_int) -> *mut c_void {
        panning() as isize as *mut c_void
    }
    struct Api {
        name: &'static str,
        func: *mut c_void,
        vararg: *mut c_void,
        def: &'static str,
    }

    fn apis() -> Vec<Api> {
        macro_rules! api {
            ($name:literal, $f:expr, $v:expr, $def:literal) => {
                Api { name: $name, func: $f as *mut c_void, vararg: $v as *mut c_void, def: $def }
            };
        }
        vec![
            api!("ScoreView_Attach", attach as unsafe extern "C" fn() -> bool, attach_v as unsafe extern "C" fn(*mut *mut c_void, c_int) -> *mut c_void,
                 "bool\0\0\0Put the score view in the Score Editor's window, again when that was made anew. Whether it's there.\0"),
            api!("ScoreView_Detach", detach as unsafe extern "C" fn(), detach_v as unsafe extern "C" fn(*mut *mut c_void, c_int) -> *mut c_void,
                 "void\0\0\0Take the score view away.\0"),
            api!("ScoreView_SetRect", set_rect as unsafe extern "C" fn(c_int, c_int, c_int, c_int), set_rect_v as unsafe extern "C" fn(*mut *mut c_void, c_int) -> *mut c_void,
                 "void\0int,int,int,int\0x,y,w,h\0Where the score goes in its window (client pixels), which the view covers; w or h 0: no score.\0"),
            api!("ScoreView_SetScene", set_scene as unsafe extern "C" fn(*const c_char), set_scene_v as unsafe extern "C" fn(*mut *mut c_void, c_int) -> *mut c_void,
                 "void\0const char*\0scene\0The pages, their own drawing, where each line goes.\0"),
            api!("ScoreView_SetLine", set_line as unsafe extern "C" fn(c_int, *const c_char), set_line_v as unsafe extern "C" fn(*mut *mut c_void, c_int) -> *mut c_void,
                 "void\0int,const char*\0id,ops\0A line's drawing, kept by id.\0"),
            api!("ScoreView_HasLine", has_line as unsafe extern "C" fn(c_int) -> bool, has_line_v as unsafe extern "C" fn(*mut *mut c_void, c_int) -> *mut c_void,
                 "bool\0int\0id\0Whether the view has that line's drawing.\0"),
            api!("ScoreView_SetOverlay", set_overlay as unsafe extern "C" fn(*const c_char), set_overlay_v as unsafe extern "C" fn(*mut *mut c_void, c_int) -> *mut c_void,
                 "void\0const char*\0ops\0What's drawn over the score: on its pages, then in the window's pixels.\0"),
            api!("ScoreView_SetView", set_view as unsafe extern "C" fn(f64, f64, f64), set_view_v as unsafe extern "C" fn(*mut *mut c_void, c_int) -> *mut c_void,
                 "void\0double,double,double\0scroll_x,scroll_y,sp\0The view's scroll (pixels) and zoom (pixels per staff space).\0"),
            api!("ScoreView_GetView", get_view as unsafe extern "C" fn(*mut f64, *mut f64, *mut f64, *mut c_int), get_view_v as unsafe extern "C" fn(*mut *mut c_void, c_int) -> *mut c_void,
                 "void\0double*,double*,double*,int*\0scroll_xOut,scroll_yOut,spOut,changedOut\0The view's scroll and zoom; changed: moved by the view since the last Get or Set.\0"),
            api!("ScoreView_Dump", dump as unsafe extern "C" fn(*const c_char) -> bool, dump_v as unsafe extern "C" fn(*mut *mut c_void, c_int) -> *mut c_void,
                 "bool\0const char*\0path\0What the score view draws now (scene, lines, overlay, scroll and zoom, size) written to path, as its examples/render reads it. Whether it was written.\0"),
            api!("ScoreView_Panning", panning as unsafe extern "C" fn() -> bool, panning_v as unsafe extern "C" fn(*mut *mut c_void, c_int) -> *mut c_void,
                 "bool\0\0\0Whether the view is being dragged (the middle button, Alt + the left, held over it).\0"),
            api!("ScoreView_ShowMenu", show_menu as unsafe extern "C" fn(c_int, c_int, *const c_char) -> c_int, show_menu_v as unsafe extern "C" fn(*mut *mut c_void, c_int) -> *mut c_void,
                 "int\0int,int,const char*\0x,y,menu\0A popup menu at x, y (client pixels) in the Score Editor's window, menu as gfx.showmenu takes it. The item picked, numbered as gfx.showmenu numbers it; 0 none.\0"),
            api!("ScoreView_Window", editor_window as unsafe extern "C" fn(*const c_char) -> *const c_char, editor_window_v as unsafe extern "C" fn(*mut *mut c_void, c_int) -> *mut c_void,
                 "const char*\0const char*\0json\0The Score Editor's window (docked or floating): op open (title, dock as gfx.dock gives it, x, y, w, h, bg), frame, dock (docked, or floated), close. Its state as JSON: open, w, h, scale, dock, x, y, fw, fh, visible, painted; the mouse (mx, my, cap, wheel, hwheel, focus, over) and the key typed (key, as gfx.getchar gives it).\0"),
            api!("ScoreView_GetClipboard", get_clipboard as unsafe extern "C" fn() -> *const c_char, get_clipboard_v as unsafe extern "C" fn(*mut *mut c_void, c_int) -> *mut c_void,
                 "const char*\0\0\0The system clipboard's text (empty when it has none).\0"),
            api!("ScoreView_SetClipboard", set_clipboard as unsafe extern "C" fn(*const c_char) -> bool, set_clipboard_v as unsafe extern "C" fn(*mut *mut c_void, c_int) -> *mut c_void,
                 "bool\0const char*\0text\0The system clipboard's text set (Unicode): whether it was.\0"),
        ]
    }

    #[no_mangle]
    pub unsafe extern "C" fn ReaperPluginEntry(hinst: HINSTANCE, rec: *mut ReaperPluginInfo) -> c_int {
        if rec.is_null() {
            guard((), window::detach);       // (unloading)
            guard((), crate::editor_window::close);
            return 0;
        }
        let rec = &*rec;
        if rec.caller_version != REAPER_PLUGIN_VERSION {
            return 0;
        }
        let Some(register) = rec.register else { return 0 };
        if let Some(get) = rec.get_func {
            let f = get(c"ShowConsoleMsg".as_ptr());
            if !f.is_null() {
                SHOW_CONSOLE = Some(std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*const c_char)>(f));
            }
        }
        window::init(hinst);
        crate::editor_window::init(hinst);
        if let Some(get) = rec.get_func {
            crate::editor_window::load(get, register, rec.hwnd_main);
        }
        crate::clipboard::set_owner(rec.hwnd_main);
        crate::core_api::install();
        // (REAPER's functions for the core's code that reaches the DAW: score_host, HOSTS.md phase 2)
        if let Some(get) = rec.get_func {
            reaper_host::install(get);
        }
        let core = crate::core_api::apis().into_iter().map(|(name, func, vararg, def)| Api { name, func, vararg, def });
        for a in apis().into_iter().chain(core) {
            let api = CString::new(format!("API_{}", a.name)).unwrap();
            let def = CString::new(format!("APIdef_{}", a.name)).unwrap();
            let var = CString::new(format!("APIvararg_{}", a.name)).unwrap();
            // (the definition's \0 separators stay: it's handed over as bytes, kept for REAPER)
            let def_text: &'static [u8] = Box::leak(a.def.as_bytes().to_vec().into_boxed_slice());
            register(api.as_ptr(), a.func);
            register(def.as_ptr(), def_text.as_ptr() as *mut c_void);
            register(var.as_ptr(), a.vararg);
        }
        1
    }
}

#[cfg(windows)]
pub use plugin::log;
