//! Ravel on its own on Windows: one MIDI file open in the editor, in its window with a menu bar. The editor, its
//! drawing and its window are the ones REAPER's extension has (windows/score_win, core/score_ffi): what they ask of
//! REAPER by name is answered here (`find`). A hidden window of the app's own keeps the timer (the editor's frames,
//! about 30 a second), owns the clipboard and takes the MIDI keyboards' messages. Closing the editor's window quits.

mod dialog;
mod midi;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};

use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromRect, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::Diagnostics::Debug::OutputDebugStringW;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::Dialogs::*;
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::*;

use score_win::editor_window;

use dialog::{item, Kind};

pub use midi::synth;

// the menu bar's commands
const NEW: u16 = 100;
const OPEN: u16 = 101;
const SAVE_IT: u16 = 102;
const SAVE_AS: u16 = 103;
const EXIT: u16 = 104;
const UNDO_IT: u16 = 110;
const REDO_IT: u16 = 111;
const PLAY_IT: u16 = 120;
const START: u16 = 121;
const ABOUT: u16 = 130;

const TIMER: usize = 1;
/// a MIDI keyboard's message (wParam: it, packed), posted to the hidden window from midi.rs's thread
pub const WM_PLAYED: u32 = WM_APP + 1;
const UNTITLED: &str = "Untitled";

type Str = *const c_char;

thread_local! {
    /// what the editor and its window registered: its frame (REAPER's timer), the ScoreView_* functions by name
    static FRAME: Cell<Option<extern "C" fn()>> = const { Cell::new(None) };
    static GIVEN: RefCell<HashMap<String, usize>> = RefCell::new(HashMap::new());
    static SUPPORT: RefCell<CString> = RefCell::new(CString::default());
    static HIDDEN: Cell<isize> = const { Cell::new(0) };
    /// a file was open: once none is, the app quits
    static WAS_OPEN: Cell<bool> = const { Cell::new(false) };
    /// opening one (a message box then doesn't run a frame of the app's)
    static BUSY: Cell<bool> = const { Cell::new(false) };
    static TITLE: RefCell<String> = RefCell::new(String::new());
}

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }
unsafe fn string(p: Str) -> String { if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() } }
/// the editor's window, else none: what dialogs are shown over
fn owner() -> HWND { editor_window::open_hwnd().unwrap_or_default() }
fn name_of(p: &Path) -> String { p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned()) }

fn tell(title: &str, text: &str) {
    let (t, x) = (wide(title), wide(text));
    unsafe { MessageBoxW(owner(), PCWSTR(x.as_ptr()), PCWSTR(t.as_ptr()), MB_OK | MB_ICONINFORMATION) };
}
fn documents() -> PathBuf {
    std::env::var_os("USERPROFILE").map_or_else(|| PathBuf::from("."), |p| PathBuf::from(p).join("Documents"))
}

// ---- files ----

/// a file's name asked for: to open (else to save, as `was`)
fn ask_path(open: bool, title: &str, was: Option<&Path>, ext: &str) -> Option<PathBuf> {
    let filter: Vec<u16> = if ext.is_empty() || ext == "mid" {
        "MIDI files (*.mid, *.midi)\0*.mid;*.midi\0All files\0*.*\0\0".encode_utf16().collect()
    } else {
        format!("{} files (*.{ext})\0*.{ext}\0All files\0*.*\0\0", ext.to_uppercase()).encode_utf16().collect()
    };
    let mut buf = vec![0u16; 4096];
    if let Some(n) = was.map(name_of) {
        for (i, u) in n.encode_utf16().take(4000).enumerate() { buf[i] = u }
    }
    let dir = was.and_then(Path::parent).map(|d| wide(&d.to_string_lossy()));
    let (title, def) = (wide(title), wide("mid"));
    let mut o = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner(),
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        lpstrInitialDir: dir.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
        lpstrDefExt: if open { PCWSTR::null() } else { PCWSTR(def.as_ptr()) },
        Flags: OFN_EXPLORER | OFN_NOCHANGEDIR | if open { OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST } else { OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST },
        ..Default::default()
    };
    let ok = unsafe { if open { GetOpenFileNameW(&mut o) } else { GetSaveFileNameW(&mut o) } }.as_bool();
    let n = buf.iter().position(|&u| u == 0).unwrap_or(0);
    (ok && n > 0).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..n])))
}

fn open_path(path: &Path) -> bool {
    if !let_go() { return false }
    BUSY.set(true);
    let r = crate::open(path);
    BUSY.set(false);
    let ok = r.is_ok();
    match r {
        Ok(Some(said)) => tell(&name_of(path), &said),
        Err(said) => tell("The file couldn't be opened", &said),
        Ok(None) => {}
    }
    frame();
    ok
}
fn open_asked() -> bool {
    match ask_path(true, "Open a MIDI file", None, "mid") { Some(p) => open_path(&p), None => false }
}
fn new_score(names: &str, bars: i32) -> bool {
    if !let_go() { return false }
    BUSY.set(true);
    let r = crate::new(names, bars);
    BUSY.set(false);
    let ok = r.is_ok();
    match r {
        Ok(Some(said)) => tell(UNTITLED, &said),
        Err(said) => tell("The score couldn't be made", &said),
        Ok(None) => {}
    }
    frame();
    ok
}

/// a new score's panel: an ensemble to start from, the instruments (one a line), the bars
struct NewScore;
const WHICH: u16 = 200;
const NAMES: u16 = 201;
const BARS: u16 = 202;
impl dialog::Events for NewScore {
    fn shown(&mut self, dlg: HWND) {
        dialog::fill_list(dlg, WHICH, &crate::ENSEMBLES.map(|e| e.0), 0);
        dialog::set_text(dlg, NAMES, &crate::ENSEMBLES[0].1.replace('\n', "\r\n"));
    }
    fn changed(&mut self, dlg: HWND, id: u16, code: u16) {
        if id == WHICH && code == CBN_SELCHANGE as u16 {
            let e = crate::ENSEMBLES.get(dialog::list_shown(dlg, WHICH)).unwrap_or(&crate::ENSEMBLES[0]);
            dialog::set_text(dlg, NAMES, &e.1.replace('\n', "\r\n"));
        }
    }
}
fn ask_new() -> bool {
    let items = [
        item(Kind::Label, 0, [8, 8, 230, 18], "One instrument a line. Its name chooses its clef, its transposition and its sound."),
        item(Kind::Label, 0, [8, 32, 50, 10], "Start from"),
        item(Kind::List, WHICH, [62, 30, 176, 120], ""),
        item(Kind::Label, 0, [8, 50, 50, 10], "Instruments"),
        item(Kind::Lines, NAMES, [62, 48, 176, 90], ""),
        item(Kind::Label, 0, [8, 146, 50, 10], "Bars"),
        item(Kind::Number, BARS, [62, 144, 40, 13], "32"),
        item(Kind::Default, dialog::OK, [130, 166, 50, 14], "Create"),
        item(Kind::Button, dialog::CANCEL, [188, 166, 50, 14], "Cancel"),
    ];
    let (r, t) = dialog::run(owner(), "New score", (246, 188), &items, &mut NewScore);
    if r != dialog::OK { return false }
    new_score(&t[4].replace("\r\n", "\n"), t[6].trim().parse().unwrap_or(32))
}

fn save_as() -> bool {
    let was = crate::now().path.unwrap_or_else(|| documents().join(format!("{UNTITLED}.mid")));
    let Some(to) = ask_path(false, "Save the score as", Some(&was), "mid") else { return false };
    match crate::save(Some(&to)) {
        Ok(()) => true,
        Err(e) => { tell("The file couldn't be saved", &e); false }
    }
}
fn save() -> bool {
    if crate::now().path.is_none() { return save_as() }          // (a new score)
    match crate::save(None) {
        Ok(()) => true,
        Err(e) => { tell("The file couldn't be saved", &e); false }
    }
}
/// whether the file open can be let go: saved, or not to be
fn let_go() -> bool {
    let now = crate::now();
    if !now.open || !now.unsaved { return true }
    let name = now.path.as_deref().map_or(UNTITLED.to_string(), name_of);
    let text = wide(&format!("Do you want to save the changes made to \u{201C}{name}\u{201D}?\n\nYour changes will be lost if you don't save them."));
    match unsafe { MessageBoxW(owner(), PCWSTR(text.as_ptr()), w!("Ravel"), MB_YESNOCANCEL | MB_ICONWARNING) } {
        IDYES => save() && !crate::now().unsaved,
        IDNO => true,
        _ => false,
    }
}

// ---- what the editor asks of REAPER (score_ffi's app.rs) ----

unsafe extern "C" fn re_command(cmd: c_int, _flag: c_int) { if cmd == crate::SAVE { save(); } else { crate::command(cmd) } }
unsafe extern "C" fn re_console(text: Str) {
    let t = wide(&string(text));
    OutputDebugStringW(PCWSTR(t.as_ptr()));
}
unsafe extern "C" fn re_resources() -> Str { SUPPORT.with_borrow(|s| s.as_ptr()) }
unsafe extern "C" fn re_message(text: Str, title: Str, _kind: c_int) -> c_int { tell(&string(title), &string(text)); 1 }
unsafe extern "C" fn re_folder(buf: *mut c_char, n: c_int) {
    let dir = crate::now().path.and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_else(documents);
    crate::put(buf, n, &dir.to_string_lossy());
}
unsafe extern "C" fn re_project(_i: c_int, buf: *mut c_char, n: c_int) -> *mut c_void {
    crate::put(buf, n, &crate::now().path.map_or(String::new(), |p| p.to_string_lossy().into_owned()));
    std::ptr::null_mut()
}
unsafe extern "C" fn re_ask_file(buf: *mut c_char, title: Str, ext: Str) -> bool {
    let Some(p) = ask_path(true, &string(title), None, &string(ext)) else { return false };
    crate::put(buf, 4096, &p.to_string_lossy())                // (4096: GetUserFileNameForRead's)
}
/// captions: "one,two,separator=|,extrawidth=320"; the answers in and out with that separator
unsafe extern "C" fn re_ask(title: Str, count: c_int, captions: Str, buf: *mut c_char, n: c_int) -> bool {
    let (names, sep, extra) = crate::captions(&string(captions), count.max(0) as usize);
    let was: Vec<String> = string(buf).split(sep.as_str()).map(str::to_string).collect();
    let field = (100.0 + extra / 1.75).clamp(100.0, 260.0) as i16;
    let label = 90i16;
    let mut items = vec![];
    for (i, name) in names.iter().enumerate() {
        let y = 8 + 18 * i as i16;
        items.push(item(Kind::Label, 0, [8, y + 2, label, 10], name));
        items.push(item(Kind::Edit, 300 + i as u16, [12 + label, y, field, 13], was.get(i).map_or("", |s| s.as_str())));
    }
    let (wd, y) = (20 + label + field, 12 + 18 * names.len() as i16);
    items.push(item(Kind::Default, dialog::OK, [wd - 112, y, 50, 14], "OK"));
    items.push(item(Kind::Button, dialog::CANCEL, [wd - 58, y, 50, 14], "Cancel"));
    let (r, t) = dialog::run(owner(), &string(title), (wd, y + 22), &items, &mut dialog::Plain);
    if r != dialog::OK { return false }
    let answers: Vec<&str> = (0..names.len()).map(|i| t[2 * i + 1].as_str()).collect();
    crate::put(buf, n, &answers.join(&sep))
}
/// the screen a rectangle is on, or the main one: where a window can be
unsafe extern "C" fn re_viewport(r: *mut c_int, at: *const c_int, work: bool) {
    if r.is_null() { return }
    let m = if at.is_null() {
        MonitorFromRect(&RECT::default(), MONITOR_DEFAULTTOPRIMARY)
    } else {
        let a = std::slice::from_raw_parts(at, 4);
        MonitorFromRect(&RECT { left: a[0], top: a[1], right: a[2], bottom: a[3] }, MONITOR_DEFAULTTONEAREST)
    };
    let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = GetMonitorInfoW(m, &mut info);
    let f = if work { info.rcWork } else { info.rcMonitor };
    std::ptr::copy_nonoverlapping([f.left, f.top, f.right, f.bottom].as_ptr(), r, 4);
}
/// what the editor and its window register: the timer (a frame of the editor's) and the ScoreView_* functions
unsafe extern "C" fn reg(name: Str, what: *mut c_void) -> c_int {
    let name = string(name);
    match name.as_str() {
        "timer" => FRAME.set(Some(std::mem::transmute::<*mut c_void, extern "C" fn()>(what))),
        "-timer" => FRAME.set(None),
        _ => if let Some(api) = name.strip_prefix("API_") { GIVEN.with_borrow_mut(|g| g.insert(api.to_string(), what as usize)); },
    }
    1
}
extern "C" fn in_app() {}
unsafe extern "C" fn find(name: Str) -> *mut c_void {
    let name = string(name);
    let own: *mut c_void = match name.as_str() {
        "Main_OnCommand" => re_command as unsafe extern "C" fn(c_int, c_int) as *mut c_void,
        "ShowConsoleMsg" => re_console as unsafe extern "C" fn(Str) as *mut c_void,
        "GetResourcePath" => re_resources as unsafe extern "C" fn() -> Str as *mut c_void,
        "ShowMessageBox" => re_message as unsafe extern "C" fn(Str, Str, c_int) -> c_int as *mut c_void,
        "GetProjectPath" => re_folder as unsafe extern "C" fn(*mut c_char, c_int) as *mut c_void,
        "EnumProjects" => re_project as unsafe extern "C" fn(c_int, *mut c_char, c_int) -> *mut c_void as *mut c_void,
        "GetUserFileNameForRead" => re_ask_file as unsafe extern "C" fn(*mut c_char, Str, Str) -> bool as *mut c_void,
        "GetUserInputs" => re_ask as unsafe extern "C" fn(Str, c_int, Str, *mut c_char, c_int) -> bool as *mut c_void,
        "my_getViewport" => re_viewport as unsafe extern "C" fn(*mut c_int, *const c_int, bool) as *mut c_void,
        "plugin_register" => reg as unsafe extern "C" fn(Str, *mut c_void) -> c_int as *mut c_void,
        "Ravel_App" => in_app as extern "C" fn() as *mut c_void,          // (the editor's own window: no docker, no action of REAPER's)
        _ => std::ptr::null_mut(),
    };
    if !own.is_null() { return own }
    GIVEN.with_borrow(|g| g.get(&name).copied().unwrap_or(0)) as *mut c_void
}

// ---- the menu bar ----

fn menu_bar() -> HMENU {
    unsafe {
        let bar = CreateMenu().unwrap_or_default();
        let add = |m: HMENU, id: u16, text: &str| { let t = wide(text); let _ = AppendMenuW(m, MF_STRING, id as usize, PCWSTR(t.as_ptr())); };
        let sep = |m: HMENU| { let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null()); };
        let sub = |title: &str, f: &dyn Fn(HMENU)| {
            let m = CreatePopupMenu().unwrap_or_default();
            f(m);
            let t = wide(title);
            let _ = AppendMenuW(bar, MF_POPUP, m.0 as usize, PCWSTR(t.as_ptr()));
        };
        sub("&File", &|m| {
            add(m, NEW, "&New\u{2026}\tCtrl+N");
            add(m, OPEN, "&Open\u{2026}\tCtrl+O");
            sep(m);
            add(m, SAVE_IT, "&Save\tCtrl+S");
            add(m, SAVE_AS, "Save &As\u{2026}\tCtrl+Shift+S");
            sep(m);
            add(m, EXIT, "E&xit\tAlt+F4");
        });
        sub("&Edit", &|m| {
            add(m, UNDO_IT, "&Undo\tCtrl+Z");
            add(m, REDO_IT, "&Redo\tCtrl+Y");
        });
        sub("&Transport", &|m| {
            add(m, PLAY_IT, "&Play\tSpace");
            add(m, START, "Go to &Start\tHome");
        });
        sub("&Help", &|m| add(m, ABOUT, "&About Ravel"));
        bar
    }
}
/// a menu's items as they are now (Undo's name, Play or Stop)
fn opening(m: HMENU) {
    let now = crate::now();
    unsafe {
        let set = |id: u16, text: &str, on: bool| {
            let t = wide(text);
            if ModifyMenuW(m, id as u32, MF_BYCOMMAND | MF_STRING, id as usize, PCWSTR(t.as_ptr())).is_ok() {
                let _ = EnableMenuItem(m, id as u32, MF_BYCOMMAND | if on { MF_ENABLED } else { MF_GRAYED });
            }
        };
        set(UNDO_IT, &format!("{}\tCtrl+Z", crate::undo_label("&Undo", now.undo.as_deref())), now.undo.is_some());
        set(REDO_IT, &format!("{}\tCtrl+Y", crate::undo_label("&Redo", now.redo.as_deref())), now.redo.is_some());
        set(PLAY_IT, if now.playing { "&Stop\tSpace" } else { "&Play\tSpace" }, now.open);
    }
}
fn command(id: u16) {
    match id {
        NEW => { ask_new(); }
        OPEN => { open_asked(); }
        SAVE_IT => { save(); }
        SAVE_AS => { save_as(); }
        EXIT => if let Some(h) = editor_window::open_hwnd() { unsafe { let _ = PostMessageW(h, WM_CLOSE, WPARAM(0), LPARAM(0)); } },
        UNDO_IT => crate::command(crate::UNDO),
        REDO_IT => crate::command(crate::REDO),
        PLAY_IT => crate::command(crate::PLAY),
        START => crate::command(crate::TO_START),
        ABOUT => tell("Ravel", &format!("Ravel {}\n\nA score editor for your MIDI.\nhttps://github.com/XavierGerD/ravel", env!("CARGO_PKG_VERSION"))),
        _ => {}
    }
}
/// Ctrl with a key the menu bar keeps (the others are the editor's first: its own undo and save among them)
fn menus_key(msg: &MSG) -> Option<u16> {
    if msg.message != WM_KEYDOWN || editor_window::open_hwnd().is_none_or(|h| msg.hwnd != h) { return None }
    let down = |k: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
    if !down(VK_CONTROL) || down(VK_MENU) { return None }
    match (msg.wParam.0 as u8, down(VK_SHIFT)) {
        (b'N', false) => Some(NEW),
        (b'O', false) => Some(OPEN),
        (b'S', true) => Some(SAVE_AS),
        (b'W', false) => Some(EXIT),
        _ => None,
    }
}

// ---- the app ----

/// a frame: the editor's, then the file's (what's played), the window's title; no file open any more: quit
fn frame() {
    if let Some(f) = FRAME.get() { f() }
    if BUSY.get() { return }
    crate::tick();
    let now = crate::now();
    if now.open {
        WAS_OPEN.set(true);
        if let Some(h) = editor_window::open_hwnd() {
            let name = now.path.as_deref().map_or(UNTITLED.to_string(), name_of);
            let title = format!("{}{name} - Ravel", if now.unsaved { "*" } else { "" });
            if TITLE.with_borrow(|t| *t != title) {
                unsafe { let _ = SetWindowTextW(h, PCWSTR(wide(&title).as_ptr())); }
                TITLE.set(title);
            }
        }
    } else if WAS_OPEN.get() {
        unsafe { PostQuitMessage(0) };
    }
}

unsafe extern "system" fn hidden_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER if wp.0 == TIMER => {
            let _ = std::panic::catch_unwind(frame);
            LRESULT(0)
        }
        WM_PLAYED => {
            let m = wp.0 as u32;
            let msg = [m as u8, (m >> 8) as u8 & 0x7F, (m >> 16) as u8 & 0x7F];
            crate::played(&msg[..if msg[0] & 0xE0 == 0xC0 { 2 } else { 3 }], 0.0);
            LRESULT(0)
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

/// where the window opens the first time: most of the main screen ("dock x y w h", as the editor keeps it)
fn first_place() -> String {
    let mut r = [0; 4];
    unsafe { re_viewport(r.as_mut_ptr(), std::ptr::null(), true) };
    let (w, h) = ((r[2] - r[0] - 120).clamp(600, 1400), (r[3] - r[1] - 120).clamp(400, 1000));
    format!("0 {} {} {w} {h}", r[0] + 60, r[1] + 40)
}

/// the first window's choice, when the app starts with no file: a new score, a file, or quitting
fn start_choice() -> bool {
    loop {
        let items = [
            item(Kind::Label, 0, [8, 10, 200, 20], "Open a MIDI file to engrave and edit it, or start a new score."),
            item(Kind::Default, OPEN, [8, 36, 64, 14], "&Open\u{2026}"),
            item(Kind::Button, NEW, [78, 36, 64, 14], "&New score\u{2026}"),
            item(Kind::Button, dialog::CANCEL, [148, 36, 60, 14], "Quit"),
        ];
        let (r, _) = dialog::run(HWND::default(), "Ravel", (216, 58), &items, &mut dialog::Plain);
        let opened = match r { OPEN => open_asked(), NEW => ask_new(), _ => return false };
        if opened && crate::now().open { return true }
    }
}

pub fn run() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let hinst = windows::Win32::Foundation::HINSTANCE(GetModuleHandleW(None).unwrap_or_default().0);
        let class = w!("RavelApp");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(hidden_proc), hInstance: hinst, lpszClassName: class, ..Default::default() });
        let hidden = CreateWindowExW(WINDOW_EX_STYLE::default(), class, w!("Ravel"), WINDOW_STYLE::default(), 0, 0, 0, 0, HWND_MESSAGE,
                                     HMENU::default(), hinst, None).unwrap_or_default();
        HIDDEN.set(hidden.0 as isize);

        let support = std::env::var_os("APPDATA").map_or_else(documents, PathBuf::from).join("Ravel");
        let _ = std::fs::create_dir_all(&support);
        SUPPORT.set(CString::new(support.to_string_lossy().as_bytes()).unwrap_or_default());
        crate::start(Some(find), &support, &first_place());
        score_win::start(hinst, find, reg, std::ptr::null_mut());
        score_win::clipboard::set_owner(hidden.0);
        score_win::register(reg);
        let icon = LoadIconW(hinst, PCWSTR(1 as *const u16)).unwrap_or_default();       // (the exe's own: ravel.rc)
        editor_window::own(editor_window::Own { menu: menu_bar, icon, command, closing: let_go, opening });
        midi::listen(hidden);
        SetTimer(hidden, TIMER, 33, None);

        let given = std::env::args_os().nth(1).map(PathBuf::from);
        let started = match given { Some(p) => open_path(&p) && crate::now().open || start_choice(), None => start_choice() };
        if started {
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
                if let Some(id) = menus_key(&msg) { command(id); continue }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        let _ = KillTimer(hidden, TIMER);
        crate::close();                                          // (its window's place kept)
        score_win::stop();
        midi::stop();
    }
}
