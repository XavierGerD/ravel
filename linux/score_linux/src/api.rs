//! The ScoreView_* functions the editor finds by name (score_ffi's app.rs), as REAPER takes an extension's API (C
//! signatures and their ReaScript wrappers), and the core given the view's text measurement and the view.

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::panic::catch_unwind;
use std::sync::Mutex;

use score_core::render::{Fonts as Measure, MockFonts};

use crate::window;

unsafe fn text(p: *const c_char) -> String { if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() } }
unsafe fn int(p: *const c_void) -> i32 { p as isize as i32 }
unsafe fn dbl(p: *const c_void) -> f64 { if p.is_null() { 0.0 } else { *(p as *const f64) } }
fn guard<T>(default: T, f: impl FnOnce() -> T) -> T { catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or(default) }
type V = unsafe extern "C" fn(*mut *mut c_void, c_int) -> *mut c_void;
const NONE: *mut c_void = std::ptr::null_mut();

/// a text handed back, kept until the next call
fn kept(at: &Mutex<Option<CString>>, s: String) -> *const c_char {
    let mut k = at.lock().unwrap_or_else(|e| e.into_inner());
    k.insert(CString::new(s.replace('\0', "")).unwrap_or_default()).as_ptr()
}

unsafe extern "C" fn attach() -> bool { guard(false, window::attach) }
unsafe extern "C" fn attach_v(_: *mut *mut c_void, _: c_int) -> *mut c_void { attach() as isize as *mut c_void }
unsafe extern "C" fn detach() { guard((), window::detach) }
unsafe extern "C" fn detach_v(_: *mut *mut c_void, _: c_int) -> *mut c_void { detach(); NONE }
unsafe extern "C" fn set_rect(x: c_int, y: c_int, w: c_int, h: c_int) { guard((), || window::changed(|v| v.set_rect(x, y, w, h))) }
unsafe extern "C" fn set_rect_v(a: *mut *mut c_void, n: c_int) -> *mut c_void {
    if n >= 4 { set_rect(int(*a), int(*a.add(1)), int(*a.add(2)), int(*a.add(3))) }
    NONE
}
unsafe extern "C" fn set_scene(t: *const c_char) { let t = text(t); guard((), || window::changed(|v| v.set_scene(&t))) }
unsafe extern "C" fn set_scene_v(a: *mut *mut c_void, n: c_int) -> *mut c_void { if n >= 1 { set_scene(*a as *const c_char) } NONE }
unsafe extern "C" fn set_line(id: c_int, t: *const c_char) { let t = text(t); guard((), || window::changed(|v| v.set_line(id, &t))) }
unsafe extern "C" fn set_line_v(a: *mut *mut c_void, n: c_int) -> *mut c_void { if n >= 2 { set_line(int(*a), *a.add(1) as *const c_char) } NONE }
unsafe extern "C" fn has_line(id: c_int) -> bool { guard(false, || window::with_view(|v| v.has_line(id)).unwrap_or(false)) }
unsafe extern "C" fn has_line_v(a: *mut *mut c_void, n: c_int) -> *mut c_void { if n < 1 { return NONE } has_line(int(*a)) as isize as *mut c_void }
unsafe extern "C" fn set_overlay(t: *const c_char) { let t = text(t); guard((), || window::changed(|v| v.set_overlay(&t))) }
unsafe extern "C" fn set_overlay_v(a: *mut *mut c_void, n: c_int) -> *mut c_void { if n >= 1 { set_overlay(*a as *const c_char) } NONE }
unsafe extern "C" fn set_view(x: f64, y: f64, sp: f64) { guard((), || window::changed(|v| v.set_view(x, y, sp))) }
unsafe extern "C" fn set_view_v(a: *mut *mut c_void, n: c_int) -> *mut c_void { if n >= 3 { set_view(dbl(*a), dbl(*a.add(1)), dbl(*a.add(2))) } NONE }
unsafe extern "C" fn get_view(x: *mut f64, y: *mut f64, sp: *mut f64, changed: *mut c_int) {
    let (vx, vy, vsp, ch) = guard(None, || window::with_view(|v| v.get_view())).unwrap_or((0.0, 0.0, 0.0, false));
    if !x.is_null() { *x = vx }
    if !y.is_null() { *y = vy }
    if !sp.is_null() { *sp = vsp }
    if !changed.is_null() { *changed = ch as c_int }
}
unsafe extern "C" fn get_view_v(a: *mut *mut c_void, n: c_int) -> *mut c_void {
    if n >= 4 { get_view(*a as *mut f64, *a.add(1) as *mut f64, *a.add(2) as *mut f64, *a.add(3) as *mut c_int) }
    NONE
}
unsafe extern "C" fn panning() -> bool { guard(false, || window::with_view(|v| v.panning()).unwrap_or(false)) }
unsafe extern "C" fn panning_v(_: *mut *mut c_void, _: c_int) -> *mut c_void { panning() as isize as *mut c_void }
unsafe extern "C" fn show_menu(x: c_int, y: c_int, menu: *const c_char) -> c_int { let m = text(menu); guard(0, || window::show_menu(x, y, &m)) }
unsafe extern "C" fn show_menu_v(a: *mut *mut c_void, n: c_int) -> *mut c_void {
    if n < 3 { return NONE }
    show_menu(int(*a), int(*a.add(1)), *a.add(2) as *const c_char) as isize as *mut c_void
}
static CLIP: Mutex<Option<CString>> = Mutex::new(None);
unsafe extern "C" fn get_clipboard() -> *const c_char { kept(&CLIP, guard(String::new(), window::get_clipboard)) }
unsafe extern "C" fn get_clipboard_v(_: *mut *mut c_void, _: c_int) -> *mut c_void { get_clipboard() as *mut c_void }
unsafe extern "C" fn set_clipboard(t: *const c_char) -> bool { let t = text(t); guard(false, || window::set_clipboard(&t)) }
unsafe extern "C" fn set_clipboard_v(a: *mut *mut c_void, n: c_int) -> *mut c_void { if n < 1 { return NONE } set_clipboard(*a as *const c_char) as isize as *mut c_void }
static ANSWER: Mutex<Option<CString>> = Mutex::new(None);
unsafe extern "C" fn editor_window(json: *const c_char) -> *const c_char {
    let j = text(json);
    kept(&ANSWER, guard(r#"{"open":false}"#.to_string(), || window::op(&j)))
}
unsafe extern "C" fn editor_window_v(a: *mut *mut c_void, n: c_int) -> *mut c_void { if n < 1 { return NONE } editor_window(*a as *const c_char) as *mut c_void }
/// the export's pages written (export.rs), with the fonts the view draws with (their own, when the view's are in use)
unsafe extern "C" fn export(list: *const c_char, out: *const c_char, fmt: *const c_char, dpi: f64) -> c_int {
    let (list, out, fmt) = (text(list), text(out), text(fmt));
    guard(0, || {
        let Ok(list) = std::fs::read_to_string(&list) else { return 0 };
        let write = |f: &mut crate::fonts::Fonts| crate::export::write(&list, &out, &fmt, dpi, f);
        window::with_fonts(write).unwrap_or_else(|| write(&mut crate::fonts::Fonts::new(true))) as c_int
    })
}
unsafe extern "C" fn export_v(a: *mut *mut c_void, n: c_int) -> *mut c_void {
    if n < 4 { return NONE }
    export(*a as *const c_char, *a.add(1) as *const c_char, *a.add(2) as *const c_char, dbl(*a.add(3))) as isize as *mut c_void
}
/// the formats ScoreEditor_Export writes here: PNG pages, not a PDF (macOS's writes both, and has no such function)
unsafe extern "C" fn export_formats() -> *const c_char { c"png".as_ptr() }
unsafe extern "C" fn export_formats_v(_: *mut *mut c_void, _: c_int) -> *mut c_void { export_formats() as *mut c_void }

/// a function given: its name, the function, its ReaScript wrapper, its definition (REAPER's APIdef_)
pub type Api = (&'static str, *mut c_void, *mut c_void, &'static str);

/// The window's ScoreView_* functions, and the export's ScoreEditor_Export*
pub fn apis() -> Vec<Api> {
    macro_rules! api {
        ($name:literal, $f:expr, $v:expr, $def:literal) => { ($name, $f as *mut c_void, $v as V as *mut c_void, $def) };
    }
    vec![
        api!("ScoreView_Attach", attach as unsafe extern "C" fn() -> bool, attach_v, "bool\0\0\0Put the score view in the Score Editor's window. Whether it's there.\0"),
        api!("ScoreView_Detach", detach as unsafe extern "C" fn(), detach_v, "void\0\0\0Take the score view away.\0"),
        api!("ScoreView_SetRect", set_rect as unsafe extern "C" fn(c_int, c_int, c_int, c_int), set_rect_v,
             "void\0int,int,int,int\0x,y,w,h\0Where the score goes in its window (pixels); w or h 0: no score.\0"),
        api!("ScoreView_SetScene", set_scene as unsafe extern "C" fn(*const c_char), set_scene_v, "void\0const char*\0scene\0The pages, their own drawing, where each line goes.\0"),
        api!("ScoreView_SetLine", set_line as unsafe extern "C" fn(c_int, *const c_char), set_line_v, "void\0int,const char*\0id,ops\0A line's drawing, kept by id.\0"),
        api!("ScoreView_HasLine", has_line as unsafe extern "C" fn(c_int) -> bool, has_line_v, "bool\0int\0id\0Whether the view has that line's drawing.\0"),
        api!("ScoreView_SetOverlay", set_overlay as unsafe extern "C" fn(*const c_char), set_overlay_v,
             "void\0const char*\0ops\0What's drawn over the score: on its pages, then in the window's pixels.\0"),
        api!("ScoreView_SetView", set_view as unsafe extern "C" fn(f64, f64, f64), set_view_v,
             "void\0double,double,double\0scroll_x,scroll_y,sp\0The view's scroll (pixels) and zoom (pixels per staff space).\0"),
        api!("ScoreView_GetView", get_view as unsafe extern "C" fn(*mut f64, *mut f64, *mut f64, *mut c_int), get_view_v,
             "void\0double*,double*,double*,int*\0scroll_xOut,scroll_yOut,spOut,changedOut\0The view's scroll and zoom; changed: moved by the view since the last Get or Set.\0"),
        api!("ScoreView_Panning", panning as unsafe extern "C" fn() -> bool, panning_v, "bool\0\0\0Whether the view is being dragged (the middle button, Alt + the left, held over it).\0"),
        api!("ScoreView_ShowMenu", show_menu as unsafe extern "C" fn(c_int, c_int, *const c_char) -> c_int, show_menu_v,
             "int\0int,int,const char*\0x,y,menu\0A popup menu at x, y (pixels) in the Score Editor's window, menu as gfx.showmenu takes it. The item picked, numbered as gfx.showmenu numbers it; 0 none.\0"),
        api!("ScoreView_Window", editor_window as unsafe extern "C" fn(*const c_char) -> *const c_char, editor_window_v,
             "const char*\0const char*\0json\0The Score Editor's window (docked or floating): op open (title, dock as gfx.dock gives it, x, y, w, h, bg), frame, dock (docked, or floated), close. Its state as JSON.\0"),
        api!("ScoreView_GetClipboard", get_clipboard as unsafe extern "C" fn() -> *const c_char, get_clipboard_v, "const char*\0\0\0The system clipboard's text (empty when it has none).\0"),
        api!("ScoreView_SetClipboard", set_clipboard as unsafe extern "C" fn(*const c_char) -> bool, set_clipboard_v, "bool\0const char*\0text\0The system clipboard's text set: whether it was.\0"),
        api!("ScoreEditor_Export", export as unsafe extern "C" fn(*const c_char, *const c_char, *const c_char, f64) -> c_int, export_v,
             "int\0const char*,const char*,const char*,double\0list_path,out_path,format,dpi\0The Score Editor's drawing list drawn as PNG pages (format png) at dpi: out_path itself for one page, else out-1.png, out-2.png... The pages written (0: failed).\0"),
        api!("ScoreEditor_ExportFormats", export_formats as unsafe extern "C" fn() -> *const c_char, export_formats_v,
             "const char*\0\0\0The formats ScoreEditor_Export writes: png.\0"),
    ]
}

/// text measured as the view draws it (fonts.rs; none at all: as the fake REAPER measures)
struct ViewFonts;
impl Measure for ViewFonts {
    fn measure(&self, face: &str, px: f64, bold: bool, italic: bool, s: &str) -> (f64, f64) {
        window::with_fonts(|f| f.measure(face, px, bold, italic, s)).flatten().map_or_else(|| MockFonts.measure(face, px, bold, italic, s), |w| (w, px))
    }
    fn has(&self, face: &str) -> bool { window::with_fonts(|f| f.get(face, false, false).is_some()).unwrap_or(false) }
}
fn view_fonts() -> Option<Box<dyn Measure>> { Some(Box::new(ViewFonts)) }
fn has(id: i32) -> bool { window::with_view(|v| v.has_line(id)).unwrap_or(false) }
fn line(id: i32, t: &str) { window::changed(|v| v.set_line(id, t)) }

/// The core given the view's text measurement and the view, to send its lines to
pub fn install_core() {
    score_ffi::install(score_ffi::Platform { fonts: view_fonts, view_ready: window::attached, has_line: has, set_line: line });
}

/// Each of the window's and the core's functions registered as REAPER takes an extension's: API_, APIdef_,
/// APIvararg_ (the definition's \0 separators kept: handed over as bytes, for good)
///
/// # Safety
/// `register` must be REAPER's plugin_register, or work as it does.
pub unsafe fn register(register: unsafe extern "C" fn(*const c_char, *mut c_void) -> c_int) {
    for (name, func, vararg, def) in apis().into_iter().chain(score_ffi::apis()) {
        let api = CString::new(format!("API_{name}")).unwrap();
        let defn = CString::new(format!("APIdef_{name}")).unwrap();
        let var = CString::new(format!("APIvararg_{name}")).unwrap();
        let text: &'static [u8] = Box::leak(def.as_bytes().to_vec().into_boxed_slice());
        register(api.as_ptr(), func);
        register(defn.as_ptr(), text.as_ptr() as *mut c_void);
        register(var.as_ptr(), vararg);
    }
}
