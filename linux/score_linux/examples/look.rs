//! cargo run --release --example look -- <out.png> [instruments, a line each] [w h]: the editor on a new score of
//! its own (a FileHost), in a window of this crate's that's no more than pixels: a few of its frames run, what its
//! window shows then drawn by view.rs and written as a PNG. What Linux's hosts draw, seen on any system.

use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::rc::Rc;

use score_core::popup::Entry;
use score_ffi::app;
use score_linux::{Info, Shell};
use score_scene::input::Open;
use tiny_skia::Pixmap;

struct Pixels(RefCell<Option<Info>>);
impl Shell for Pixels {
    fn open(&self, o: &Open) -> bool {
        let (w, h) = SIZE.get();
        *self.0.borrow_mut() = Some(Info { w, h, scale: 1.0, x: o.x as f64, y: o.y as f64, fw: w, fh: h, docker: -1, visible: true, focus: true, ..Info::default() });
        true
    }
    fn close(&self) { *self.0.borrow_mut() = None }
    fn info(&self) -> Option<Info> { *self.0.borrow() }
    fn redraw(&self) {}
    fn menu(&self, _: i32, _: i32, _: &[Entry]) -> i32 { 0 }
    fn clipboard(&self) -> Option<String> { None }
    fn set_clipboard(&self, _: &str) -> bool { false }
}

thread_local! {
    static FRAME: Cell<Option<extern "C" fn()>> = const { Cell::new(None) };
    static SIZE: Cell<(f64, f64)> = const { Cell::new((1400.0, 900.0)) };
    static DIR: RefCell<CString> = RefCell::new(CString::default());
}

unsafe fn s(p: *const c_char) -> String { if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() } }
unsafe extern "C" fn reg(name: *const c_char, what: *mut c_void) -> c_int {
    match s(name).as_str() {
        "timer" => FRAME.set(Some(std::mem::transmute::<*mut c_void, extern "C" fn()>(what))),
        "-timer" => FRAME.set(None),
        _ => {}
    }
    1
}
unsafe extern "C" fn console(t: *const c_char) { eprint!("{}", s(t)) }
unsafe extern "C" fn message(t: *const c_char, title: *const c_char, _: c_int) -> c_int { eprintln!("{}: {}", s(title), s(t)); 1 }
unsafe extern "C" fn resources() -> *const c_char { DIR.with_borrow(|d| d.as_ptr()) }
extern "C" fn in_app() {}
unsafe extern "C" fn find(name: *const c_char) -> *mut c_void {
    let name = s(name);
    match name.as_str() {
        "plugin_register" => return reg as unsafe extern "C" fn(*const c_char, *mut c_void) -> c_int as *mut c_void,
        "ShowConsoleMsg" => return console as unsafe extern "C" fn(*const c_char) as *mut c_void,
        "ShowMessageBox" => return message as unsafe extern "C" fn(*const c_char, *const c_char, c_int) -> c_int as *mut c_void,
        "GetResourcePath" => return resources as unsafe extern "C" fn() -> *const c_char as *mut c_void,
        "Ravel_App" => return in_app as extern "C" fn() as *mut c_void,
        _ => {}
    }
    score_linux::apis().into_iter().find(|a| a.0 == name).map_or(std::ptr::null_mut(), |a| a.1)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = args.get(1).cloned().unwrap_or_else(|| "look.png".into());
    let names = args.get(2).cloned().unwrap_or_else(|| "Flute\nViolin\nPiano".into()).replace("\\n", "\n");
    if let (Some(w), Some(h)) = (args.get(3).and_then(|v| v.parse().ok()), args.get(4).and_then(|v| v.parse().ok())) { SIZE.set((w, h)) }
    let dir = std::env::temp_dir().join("ravel-look");
    let _ = std::fs::create_dir_all(&dir);
    DIR.set(CString::new(dir.to_string_lossy().as_bytes()).unwrap());

    score_linux::install(Rc::new(Pixels(RefCell::new(None))));
    score_linux::install_core();
    app::shell(Some(find));
    let names: Vec<&str> = names.lines().collect();
    let h: &'static file_host::FileHost = Box::leak(Box::new(file_host::FileHost::new(&names, 8)));
    h.settings(&dir.join("settings.json"));
    score_ffi::another_project();
    score_ffi::install_any(Some(h));
    if !app::ScoreCore_Run(0, 0) { eprintln!("the editor didn't open"); std::process::exit(1) }
    for _ in 0..12 { if let Some(f) = FRAME.get() { f() } }
    let (w, h) = SIZE.get();
    let mut p = Pixmap::new(w as u32, h as u32).unwrap();
    let t = std::time::Instant::now();
    score_linux::window::paint(&mut p.as_mut());
    let first = t.elapsed();
    let t = std::time::Instant::now();
    score_linux::window::paint(&mut p.as_mut());
    eprintln!("drawn in {:.1} ms, again (its lines kept) in {:.1} ms", first.as_secs_f64() * 1e3, t.elapsed().as_secs_f64() * 1e3);
    p.save_png(&out).unwrap();
    println!("{out}");
}
