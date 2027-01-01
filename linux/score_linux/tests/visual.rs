//! The export's pages, pixel by pixel. Each project in tests/visual/ (<name>/score.mid and its .rv) opened on a file
//! host, the editor run on it in a window of this crate's that's no more than pixels (as examples/look.rs runs it),
//! its full score exported as PNG pages as Linux's hosts write them (export.rs, at the 300 dpi the editor asks for),
//! and each page compared with the one kept, <name>/expected/page-<n>.png. A pixel differs when one of its colours
//! does by more than CHANNEL (of 255); a project fails when more than PIXELS of a page's do, or a page's size or the
//! count of pages isn't the one kept. What was drawn, and a picture of where it differs (in red), are left in
//! target/visual/<name>/.
//!
//! concerto/ is examples/Concerto Test.rpp (a movement of Moszkowski's piano concerto, as laid out in REAPER) saved
//! as Ravel's app saves a project: the same tracks, MIDI, tempo and Ravel's data. Its instruments' MIDI profile,
//! NotePerformer, is tests/visual/profiles' (the markings its controllers carry).
//!
//! The fonts are the editor's own and tests/visual/fonts' (DejaVu, standing in for the score's Arial and Times New
//! Roman), never the system's: the pages are drawn the same on any system.
//!
//! After a change that's meant to change the pages: `cargo test --test visual -- --ignored bless` keeps what's drawn
//! now as expected (and says what changed); the pictures are then in the commit, for its review.

use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Mutex;

use score_core::popup::Entry;
use score_ffi::app;
use score_linux::{Info, Shell};
use score_scene::input::Open;

/// how far a pixel's colour may be from the one kept (of 255 a colour): the edges' smoothing, not what's drawn
const CHANNEL: u8 = 32;
/// how many pixels of a page may differ by more than that
const PIXELS: usize = 0;

/// the window: 1400 by 900 pixels, no more
struct Pixels(RefCell<Option<Info>>);
impl Shell for Pixels {
    fn open(&self, o: &Open) -> bool {
        *self.0.borrow_mut() = Some(Info { w: 1400.0, h: 900.0, scale: 1.0, x: o.x as f64, y: o.y as f64, fw: 1400.0, fh: 900.0, docker: -1,
                                           visible: true, focus: true, ..Info::default() });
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
    static RESOURCES: RefCell<CString> = RefCell::new(CString::default());
    /// what the editor said in a message box (a project that doesn't open as it should)
    static SAID: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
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
unsafe extern "C" fn console(_: *const c_char) {}
unsafe extern "C" fn message(t: *const c_char, _: *const c_char, _: c_int) -> c_int { let t = s(t); SAID.with_borrow_mut(|m| m.push(t)); 1 }
unsafe extern "C" fn resources() -> *const c_char { RESOURCES.with_borrow(|d| d.as_ptr()) }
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

/// the editor asked something (score_ffi's ScoreCore_App): its answer, as the Lua chunk it is
fn ask(op: serde_json::Value) -> String {
    let op = CString::new(op.to_string()).unwrap();
    let r = unsafe { app::ScoreCore_App(op.as_ptr()) };
    assert!(!r.is_null(), "the editor didn't answer {op:?}");
    unsafe { s(r) }
}
fn frames(n: usize) { for _ in 0..n { if let Some(f) = FRAME.get() { f() } } }

/// the projects kept: each folder of tests/visual with a score.mid
fn projects() -> Vec<(String, PathBuf)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/visual");
    let mut out: Vec<(String, PathBuf)> = std::fs::read_dir(&root).unwrap().flatten().map(|e| e.path()).filter(|p| p.join("score.mid").exists())
        .map(|p| (p.file_name().unwrap().to_string_lossy().into_owned(), p)).collect();
    out.sort();
    assert!(!out.is_empty(), "no projects in {}", root.display());
    out
}

/// where what a run drew is left: target/visual/<name> (beside the test's own program, target/debug/deps)
fn left(name: &str) -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    let target = exe.ancestors().nth(3).unwrap_or(Path::new(".")).to_path_buf();
    let d = target.join("visual").join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// a PNG's pixels: its size, then RGB
/// a PNG's pixels: its size, the bytes of a pixel (1 to 4: grey, grey and alpha, RGB, RGBA) and its bytes
fn read_png(path: &Path) -> (u32, u32, usize, Vec<u8>) {
    let mut dec = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))));
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut r = dec.read_info().unwrap();
    let mut buf = vec![0; r.output_buffer_size().unwrap()];
    let info = r.next_frame(&mut buf).unwrap();
    buf.truncate(info.buffer_size());
    (info.width, info.height, info.color_type.samples(), buf)
}
/// pixels of `n` bytes as RGB
fn rgb(n: usize, px: Vec<u8>) -> Vec<u8> {
    if n == 3 { return px }
    px.chunks(n).flat_map(|p| if n > 2 { [p[0], p[1], p[2]] } else { [p[0]; 3] }).collect()
}
fn write_png(path: &Path, (w, h): (u32, u32), rgb: &[u8]) {
    let mut enc = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path).unwrap()), w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(rgb).unwrap();
}

static ONE: Mutex<()> = Mutex::new(());

/// The project's full score exported as PNG pages, as the Export panel's PNG writes them: the files, in order
fn exported(name: &str, project: &Path, to: &Path) -> Vec<PathBuf> {
    // (the editor's own profiles: those kept with the projects, tests/visual/profiles)
    std::env::set_var("RAVEL_OWN_PROFILES", concat!(env!("CARGO_MANIFEST_DIR"), "/tests/visual/profiles"));
    let work = std::env::temp_dir().join(format!("ravel-visual-{}", std::process::id())).join(name);
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(work.join("resources")).unwrap();
    RESOURCES.set(CString::new(work.join("resources").to_string_lossy().as_bytes()).unwrap());
    // (a copy opened: the editor never writes the project kept)
    for f in ["score.mid", "score.mid.rv"] { std::fs::copy(project.join(f), work.join(f)).unwrap_or_else(|e| panic!("{name}/{f}: {e}")); }
    let (h, said) = file_host::FileHost::open(&work.join("score.mid")).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(said, None, "{name}: opened as it was saved");
    let h: &'static file_host::FileHost = Box::leak(Box::new(h));
    h.settings(&work.join("resources/settings.json"));

    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/visual/fonts");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "ttf")).collect();
    files.sort();
    let fonts: Vec<Vec<u8>> = files.iter().map(|f| std::fs::read(f).unwrap()).collect();
    score_linux::window::use_fonts(score_linux::fonts::Fonts::only(&fonts.iter().map(Vec::as_slice).collect::<Vec<_>>()));
    score_linux::install(Rc::new(Pixels(RefCell::new(None))));
    score_linux::install_core();
    app::shell(Some(find));
    score_ffi::another_project();
    score_ffi::install_any(Some(h));
    SAID.with_borrow_mut(Vec::clear);
    assert!(app::ScoreCore_Run(0, 0), "{name}: the editor didn't open: {:?}", SAID.take());
    frames(12);
    let running = ask(serde_json::json!({ "op": "running" }));
    let id: i64 = running.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).skip_while(|w| *w != "id").nth(1)
        .and_then(|w| w.parse().ok()).unwrap_or_else(|| panic!("no editor running: {running}"));
    let out = to.join("page");
    ask(serde_json::json!({ "op": "act", "id": id, "act": "export_to",
                            "facts": { "typed": format!("{}|png", out.display()), "png": true, "sure": true, "subset": "score" } }));
    frames(2);
    app::ScoreCore_Run(0, 0);                                  // (closed)
    let _ = std::fs::remove_dir_all(&work);
    let said = SAID.take();
    assert!(said.is_empty(), "{name}: the editor said {said:?}");
    let one = to.join("page.png");
    if one.exists() { return vec![one] }
    let pages: Vec<PathBuf> = (1..).map(|i| to.join(format!("page-{i}.png"))).take_while(|p| p.exists()).collect();
    assert!(!pages.is_empty(), "{name}: no pages exported");
    pages
}

/// a page against the one kept: None when it's the same (within CHANNEL and PIXELS), else what differs, with a
/// picture of it at `diff`: the page faded, where it differs in red
fn compare(got: &Path, want: &Path, diff: &Path) -> Option<String> {
    let (gw, gh, gn, g) = read_png(got);
    let (ww, wh, wn, w) = read_png(want);
    if (gw, gh) != (ww, wh) { return Some(format!("{gw} by {gh} pixels, not {ww} by {wh}")) }
    // (the same bytes: the same, at once; else the colours compared, as RGB)
    if gn == wn && g == w { return None }
    let (g, w) = (rgb(gn, g), rgb(wn, w));
    if g == w { return None }
    let by = |a: &[u8], b: &[u8]| a[0].abs_diff(b[0]).max(a[1].abs_diff(b[1])).max(a[2].abs_diff(b[2]));
    let (mut n, mut most) = (0usize, 0u8);
    for (a, b) in g.chunks_exact(3).zip(w.chunks_exact(3)) {
        if a == b { continue }
        let d = by(a, b);
        most = most.max(d);
        if d > CHANNEL { n += 1 }
    }
    if n <= PIXELS { return None }
    let picture: Vec<u8> = g.chunks_exact(3).zip(w.chunks_exact(3))
        .flat_map(|(a, b)| if by(a, b) > CHANNEL { [255, 0, 0] } else { [0, 1, 2].map(|i| 255 - (255 - a[i]) / 4) }).collect();
    write_png(diff, (gw, gh), &picture);
    Some(format!("{n} pixels differ (by up to {most} of 255): {}", diff.display()))
}

/// each project's pages drawn, and compared with those kept (bless: those kept replaced by them)
fn run(bless: bool) {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut failed = vec![];
    for (name, project) in projects() {
        let at = left(&name);
        let pages = exported(&name, &project, &at);
        let kept = project.join("expected");
        let kept_pages = |d: &Path| -> Vec<PathBuf> { (1..).map(|i| d.join(format!("page-{i}.png"))).take_while(|p| p.exists()).collect() };
        let before = kept_pages(&kept);
        let mut said = vec![];
        if before.len() != pages.len() { said.push(format!("{} pages, not {}", pages.len(), before.len())) }
        for (i, page) in pages.iter().enumerate() {
            let want = kept.join(format!("page-{}.png", i + 1));
            let was = want.exists().then(|| compare(page, &want, &at.join(format!("diff-{}.png", i + 1)))).flatten();
            if want.exists() && was.is_none() { continue }
            said.push(format!("page {}: {}", i + 1, was.unwrap_or_else(|| "none kept".into())));
        }
        if bless {
            let _ = std::fs::remove_dir_all(&kept);
            std::fs::create_dir_all(&kept).unwrap();
            for (i, page) in pages.iter().enumerate() { std::fs::copy(page, kept.join(format!("page-{}.png", i + 1))).unwrap(); }
            println!("{name}: {} pages kept{}", pages.len(), if said.is_empty() { ", as they were".to_string() } else { format!(": {}", said.join("; ")) });
        } else if !said.is_empty() {
            failed.push(format!("{name} (drawn: {}): {}", at.display(), said.join("; ")));
        }
    }
    assert!(failed.is_empty(), "the export's pages aren't those kept (after a change meant to change them: \
                                cargo test --test visual -- --ignored bless):\n{}", failed.join("\n"));
}

#[test]
fn the_pages_as_kept() { run(false) }

/// the pages drawn now kept as expected
#[test]
#[ignore]
fn bless() { run(true) }
