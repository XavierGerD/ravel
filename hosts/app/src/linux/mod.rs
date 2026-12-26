//! Ravel on its own on Linux: one MIDI file open in the editor, in a GTK window with a menu bar (window.rs). The
//! editor, its drawing and its window are the ones REAPER's extension has on Linux (linux/score_linux,
//! core/score_ffi): what they ask of REAPER by name is answered here (`find`). A GLib timer runs the editor's frames,
//! about 30 a second; closing the window quits. Dialogs wait for their answer in a loop of their own (the editor asks
//! and waits, as it does of REAPER).

mod midi;
mod synth;
mod window;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};

pub use synth::synth;

const UNTITLED: &str = "Untitled";
const ICON: &str = "ravel";

type Str = *const c_char;

thread_local! {
    /// what the editor and its window registered: its frame (REAPER's timer), the ScoreView_* functions by name
    static FRAME: Cell<Option<extern "C" fn()>> = const { Cell::new(None) };
    static GIVEN: RefCell<HashMap<String, usize>> = RefCell::new(HashMap::new());
    static SUPPORT: RefCell<CString> = RefCell::new(CString::default());
    /// a file was open: once none is, the app quits
    static WAS_OPEN: Cell<bool> = const { Cell::new(false) };
    /// opening one, or in a frame (a dialog's loop then runs no frame of the app's)
    static BUSY: Cell<bool> = const { Cell::new(false) };
    static IN_FRAME: Cell<bool> = const { Cell::new(false) };
    static TITLE: RefCell<String> = RefCell::new(String::new());
    static MAIN: RefCell<Option<glib::MainLoop>> = const { RefCell::new(None) };
    static MENUS: RefCell<Option<Menus>> = const { RefCell::new(None) };
    static INPUTS: RefCell<Option<midi::Inputs>> = const { RefCell::new(None) };
    static TOLD: Cell<bool> = const { Cell::new(false) };
}

unsafe fn string(p: Str) -> String { if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() } }
fn name_of(p: &Path) -> String { p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned()) }
fn documents() -> PathBuf {
    glib::user_special_dir(glib::UserDirectory::Documents).unwrap_or_else(glib::home_dir)
}

// ---- dialogs ----

/// a dialog shown until it's answered
fn answer(d: &gtk::Dialog) -> gtk::ResponseType {
    let lp = glib::MainLoop::new(None, false);
    let out = Rc::new(Cell::new(gtk::ResponseType::None));
    let (l, o) = (lp.clone(), out.clone());
    let id = d.connect_response(move |_, r| { o.set(r); l.quit(); });
    d.present();
    lp.run();
    d.disconnect(id);
    out.get()
}
fn dialog(title: &str, buttons: &[(&str, gtk::ResponseType)]) -> gtk::Dialog {
    let d = gtk::Dialog::new();
    d.set_title(Some(title));
    d.set_modal(true);
    d.set_transient_for(window::window().as_ref());
    for (t, r) in buttons { d.add_button(t, *r); }
    d.set_default_response(gtk::ResponseType::Ok);
    let area = d.content_area();
    area.set_margin_top(12);
    area.set_margin_bottom(12);
    area.set_margin_start(12);
    area.set_margin_end(12);
    area.set_spacing(8);
    d
}
fn tell(title: &str, text: &str) {
    let d = gtk::MessageDialog::builder().modal(true).message_type(gtk::MessageType::Info).buttons(gtk::ButtonsType::Ok)
        .text(title).secondary_text(text).build();
    d.set_transient_for(window::window().as_ref());
    answer(d.upcast_ref());
    d.destroy();
}

// ---- files ----

/// a file's name asked for: to open (else to save, as `was`)
fn ask_path(open: bool, title: &str, was: Option<&Path>, ext: &str) -> Option<PathBuf> {
    let action = if open { gtk::FileChooserAction::Open } else { gtk::FileChooserAction::Save };
    let c = gtk::FileChooserNative::new(Some(title), window::window().as_ref(), action, Some(if open { "_Open" } else { "_Save" }), Some("_Cancel"));
    c.set_modal(true);
    let filter = gtk::FileFilter::new();
    if ext.is_empty() || ext == "mid" {
        filter.set_name(Some("MIDI files"));
        for p in ["*.mid", "*.midi", "*.MID", "*.MIDI"] { filter.add_pattern(p) }
    } else {
        filter.set_name(Some(&format!("{} files", ext.to_uppercase())));
        filter.add_pattern(&format!("*.{ext}"));
        filter.add_pattern(&format!("*.{}", ext.to_uppercase()));
    }
    c.add_filter(&filter);
    let all = gtk::FileFilter::new();
    all.set_name(Some("All files"));
    all.add_pattern("*");
    c.add_filter(&all);
    if let Some(dir) = was.and_then(Path::parent).filter(|d| d.is_dir()) { let _ = c.set_current_folder(Some(&gio::File::for_path(dir))); }
    if let (false, Some(w)) = (open, was) { c.set_current_name(&name_of(w)) }
    let lp = glib::MainLoop::new(None, false);
    let got: Rc<RefCell<Option<PathBuf>>> = Rc::default();
    let (l, g) = (lp.clone(), got.clone());
    c.connect_response(move |c, r| {
        if r == gtk::ResponseType::Accept { *g.borrow_mut() = c.file().and_then(|f| f.path()) }
        l.quit();
    });
    c.show();
    lp.run();
    let mut p = got.take()?;
    if !open && p.extension().is_none() { p.set_extension("mid"); }
    Some(p)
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
fn ask_new() -> bool {
    let d = dialog("New score", &[("Cancel", gtk::ResponseType::Cancel), ("Create", gtk::ResponseType::Ok)]);
    let area = d.content_area();
    let intro = gtk::Label::new(Some("One instrument a line. Its name chooses its clef, its transposition and its sound."));
    intro.set_wrap(true);
    intro.set_xalign(0.0);
    area.append(&intro);
    let grid = gtk::Grid::new();
    grid.set_row_spacing(8);
    grid.set_column_spacing(10);
    let names: Vec<&str> = crate::ENSEMBLES.iter().map(|e| e.0).collect();
    let which = gtk::DropDown::from_strings(&names);
    let text = gtk::TextView::new();
    text.buffer().set_text(crate::ENSEMBLES[0].1);
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_child(Some(&text));
    scroll.set_min_content_height(180);
    scroll.set_min_content_width(320);
    scroll.set_has_frame(true);
    let t = text.clone();
    which.connect_selected_notify(move |w| {
        let e = crate::ENSEMBLES.get(w.selected() as usize).unwrap_or(&crate::ENSEMBLES[0]);
        t.buffer().set_text(e.1);
    });
    let bars = gtk::SpinButton::with_range(1.0, 999.0, 1.0);
    bars.set_value(32.0);
    for (row, (l, w)) in [("Start from", which.upcast_ref::<gtk::Widget>()), ("Instruments", scroll.upcast_ref()), ("Bars", bars.upcast_ref())].into_iter().enumerate() {
        let label = gtk::Label::new(Some(l));
        label.set_xalign(0.0);
        label.set_valign(gtk::Align::Start);
        grid.attach(&label, 0, row as i32, 1, 1);
        grid.attach(w, 1, row as i32, 1, 1);
    }
    area.append(&grid);
    let r = answer(&d);
    let b = text.buffer();
    let (names, n) = (b.text(&b.start_iter(), &b.end_iter(), false).to_string(), bars.value_as_int());
    d.destroy();
    r == gtk::ResponseType::Ok && new_score(&names, n)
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
    let d = gtk::MessageDialog::builder().modal(true).message_type(gtk::MessageType::Warning).buttons(gtk::ButtonsType::None)
        .text(format!("Save the changes made to \u{201C}{name}\u{201D}?")).secondary_text("Your changes will be lost if you don't save them.").build();
    d.set_transient_for(window::window().as_ref());
    d.add_button("Don't Save", gtk::ResponseType::No);
    d.add_button("Cancel", gtk::ResponseType::Cancel);
    d.add_button("Save", gtk::ResponseType::Yes);
    d.set_default_response(gtk::ResponseType::Yes);
    let r = answer(d.upcast_ref());
    d.destroy();
    match r {
        gtk::ResponseType::Yes => save() && !crate::now().unsaved,
        gtk::ResponseType::No => true,
        _ => false,
    }
}
fn quit() { MAIN.with_borrow(|m| if let Some(m) = m { m.quit() }) }
/// the window's close box, File > Quit: once the file is let go
fn closing() { if let_go() { quit() } }

// ---- what the editor asks of REAPER (score_ffi's app.rs) ----

unsafe extern "C" fn re_command(cmd: c_int, _flag: c_int) { if cmd == crate::SAVE { save(); } else { crate::command(cmd) } }
unsafe extern "C" fn re_console(text: Str) { eprint!("{}", string(text)) }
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
    let d = dialog(&string(title), &[("Cancel", gtk::ResponseType::Cancel), ("OK", gtk::ResponseType::Ok)]);
    let grid = gtk::Grid::new();
    grid.set_row_spacing(6);
    grid.set_column_spacing(10);
    let mut entries = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let label = gtk::Label::new(Some(name));
        label.set_xalign(0.0);
        let e = gtk::Entry::new();
        e.set_text(was.get(i).map_or("", |s| s.as_str()));
        e.set_activates_default(true);
        e.set_width_chars((24.0 + extra / 8.0).clamp(24.0, 60.0) as i32);
        e.set_hexpand(true);
        grid.attach(&label, 0, i as i32, 1, 1);
        grid.attach(&e, 1, i as i32, 1, 1);
        entries.push(e);
    }
    d.content_area().append(&grid);
    let r = answer(&d);
    let answers: Vec<String> = entries.iter().map(|e| e.text().to_string()).collect();
    d.destroy();
    r == gtk::ResponseType::Ok && crate::put(buf, n, &answers.join(&sep))
}
/// the screen a rectangle is on, or the first: where a window can be
unsafe extern "C" fn re_viewport(r: *mut c_int, at: *const c_int, _work: bool) {
    if r.is_null() { return }
    let mut out = [0, 0, 1920, 1080];
    if let Some(list) = gdk::Display::default().map(|d| d.monitors()) {
        let screens: Vec<gdk::Rectangle> = (0..list.n_items()).filter_map(|i| list.item(i)?.downcast::<gdk::Monitor>().ok()).map(|m| m.geometry()).collect();
        let centre = (!at.is_null()).then(|| { let a = std::slice::from_raw_parts(at, 4); ((a[0] + a[2]) / 2, (a[1] + a[3]) / 2) });
        let on = centre.and_then(|(x, y)| screens.iter().find(|g| x >= g.x() && x < g.x() + g.width() && y >= g.y() && y < g.y() + g.height()));
        if let Some(g) = on.or(screens.first()) { out = [g.x(), g.y(), g.x() + g.width(), g.y() + g.height()] }
    }
    std::ptr::copy_nonoverlapping(out.as_ptr(), r, 4);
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

/// the menus whose items change (Undo's name, Play or Stop), and what they said last
struct Menus { edit: gio::Menu, transport: gio::Menu, actions: gio::SimpleActionGroup, said: (String, String, String) }

fn item(label: &str, action: &str, accel: &str) -> gio::MenuItem {
    let i = gio::MenuItem::new(Some(label), Some(action));
    if !accel.is_empty() { i.set_attribute_value("accel", Some(&accel.to_variant())) }
    i
}
fn section(items: &[gio::MenuItem]) -> gio::Menu {
    let m = gio::Menu::new();
    for i in items { m.append_item(i) }
    m
}
fn menu_bar() -> (gio::Menu, gio::SimpleActionGroup) {
    let actions = gio::SimpleActionGroup::new();
    let act = |name: &str, f: fn()| {
        let a = gio::SimpleAction::new(name, None);
        a.connect_activate(move |_, _| f());
        actions.add_action(&a);
    };
    act("new", || { ask_new(); });
    act("open", || { open_asked(); });
    act("save", || { save(); });
    act("save-as", || { save_as(); });
    act("quit", closing);
    act("undo", || crate::command(crate::UNDO));
    act("redo", || crate::command(crate::REDO));
    act("play", || crate::command(crate::PLAY));
    act("start", || crate::command(crate::TO_START));
    act("about", || tell("Ravel", &format!("Ravel {}\n\nA score editor for your MIDI.\nhttps://github.com/XavierGerD/ravel", env!("CARGO_PKG_VERSION"))));

    let bar = gio::Menu::new();
    let file = gio::Menu::new();
    file.append_section(None, &section(&[item("_New\u{2026}", "app.new", "<Control>n"), item("_Open\u{2026}", "app.open", "<Control>o")]));
    file.append_section(None, &section(&[item("_Save", "app.save", "<Control>s"), item("Save _As\u{2026}", "app.save-as", "<Control><Shift>s")]));
    file.append_section(None, &section(&[item("_Quit", "app.quit", "<Control>q")]));
    bar.append_submenu(Some("_File"), &file);
    let (edit, transport) = (gio::Menu::new(), gio::Menu::new());
    bar.append_submenu(Some("_Edit"), &edit);
    bar.append_submenu(Some("_Transport"), &transport);
    bar.append_submenu(Some("_Help"), &section(&[item("_About Ravel", "app.about", "")]));
    MENUS.set(Some(Menus { edit, transport, actions: actions.clone(), said: Default::default() }));
    menus();
    (bar, actions)
}
/// the menus' items as they are now
fn menus() {
    let now = crate::now();
    MENUS.with_borrow_mut(|m| {
        let Some(m) = m else { return };
        let said = (crate::undo_label("_Undo", now.undo.as_deref()), crate::undo_label("_Redo", now.redo.as_deref()),
                    if now.playing { "_Stop" } else { "_Play" }.to_string());
        let enable = |name: &str, on: bool| {
            if let Some(a) = m.actions.lookup_action(name).and_downcast::<gio::SimpleAction>() { a.set_enabled(on) }
        };
        enable("undo", now.undo.is_some());
        enable("redo", now.redo.is_some());
        enable("play", now.open);
        enable("start", now.open);
        enable("save", now.open);
        enable("save-as", now.open);
        if said == m.said { return }
        m.edit.remove_all();
        m.edit.append_item(&item(&said.0, "app.undo", "<Control>z"));
        m.edit.append_item(&item(&said.1, "app.redo", "<Control>y"));
        m.transport.remove_all();
        m.transport.append_item(&item(&said.2, "app.play", "space"));
        m.transport.append_item(&item("Go to _Start", "app.start", "Home"));
        m.said = said;
    });
}
/// Ctrl with a key the menu bar keeps (the others are the editor's first: its own undo and save among them)
fn menus_key(key: gdk::Key, m: gdk::ModifierType) -> bool {
    let (ctrl, shift, alt) = (m.contains(gdk::ModifierType::CONTROL_MASK), m.contains(gdk::ModifierType::SHIFT_MASK), m.contains(gdk::ModifierType::ALT_MASK));
    if !ctrl || alt { return false }
    let f: fn() = match (key.to_lower(), shift) {
        (gdk::Key::n, false) => || { ask_new(); },
        (gdk::Key::o, false) => || { open_asked(); },
        (gdk::Key::s, true) => || { save_as(); },
        (gdk::Key::q, false) | (gdk::Key::w, false) => closing,
        _ => return false,
    };
    // (after the key's event: a dialog's loop isn't run inside it)
    glib::idle_add_local_once(f);
    true
}

// ---- the app ----

/// a frame: the editor's, then the file's (what's played), the window's title; no file open any more: quit
fn frame() {
    if IN_FRAME.replace(true) { return }
    if let Some(f) = FRAME.get() { f() }
    if !BUSY.get() {
        if let Some(taken) = INPUTS.with_borrow(|i| i.as_ref().map(midi::Inputs::taken)) {
            for (msg, ago) in taken { crate::played(&msg, ago) }
        }
        crate::tick();
        let now = crate::now();
        if now.open {
            WAS_OPEN.set(true);
            if let Some(w) = window::window() {
                let name = now.path.as_deref().map_or(UNTITLED.to_string(), name_of);
                let title = format!("{}{name} - Ravel", if now.unsaved { "*" } else { "" });
                if TITLE.with_borrow(|t| *t != title) {
                    w.set_title(Some(&title));
                    TITLE.set(title);
                }
            }
            menus();
            told();
        } else if WAS_OPEN.get() {
            quit();
        }
    }
    IN_FRAME.set(false);
}
/// no sound: said once, as the score is first played
fn told() {
    if TOLD.get() || !crate::now().playing { return }
    let why = synth::WHY.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(why) = why {
        TOLD.set(true);
        glib::idle_add_local_once(move || tell("Ravel can't play the score", &why));
    }
}

/// where the window opens the first time: most of the first screen ("dock x y w h", as the editor keeps it)
fn first_place() -> String {
    let mut r = [0; 4];
    unsafe { re_viewport(r.as_mut_ptr(), std::ptr::null(), true) };
    let (w, h) = ((r[2] - r[0] - 120).clamp(600, 1400), (r[3] - r[1] - 160).clamp(400, 1000));
    format!("0 {} {} {w} {h}", r[0] + 60, r[1] + 40)
}

/// the first window's choice, when the app starts with no file: a new score, a file, or quitting
fn start_choice() -> bool {
    const OPEN: u16 = 1;
    const NEW: u16 = 2;
    loop {
        let d = gtk::MessageDialog::builder().modal(true).message_type(gtk::MessageType::Other).buttons(gtk::ButtonsType::None)
            .text("Ravel").secondary_text("Open a MIDI file to engrave and edit it, or start a new score.").build();
        d.add_button("Quit", gtk::ResponseType::Cancel);
        d.add_button("_New Score\u{2026}", gtk::ResponseType::Other(NEW));
        d.add_button("_Open\u{2026}", gtk::ResponseType::Other(OPEN));
        d.set_default_response(gtk::ResponseType::Other(OPEN));
        let r = answer(d.upcast_ref());
        d.destroy();
        let opened = match r {
            gtk::ResponseType::Other(OPEN) => open_asked(),
            gtk::ResponseType::Other(NEW) => ask_new(),
            _ => return false,
        };
        if opened && crate::now().open { return true }
    }
}

pub fn run() {
    if let Err(e) = gtk::init() {
        eprintln!("Ravel needs a display (GTK couldn't start: {e})");
        std::process::exit(1);
    }
    glib::set_application_name("Ravel");
    glib::set_prgname(Some(ICON));
    gtk::Window::set_default_icon_name(ICON);
    let support = glib::user_config_dir().join("Ravel");
    let _ = std::fs::create_dir_all(&support);
    SUPPORT.set(CString::new(support.to_string_lossy().as_bytes()).unwrap_or_default());

    let (menu, actions) = menu_bar();
    window::install(window::App { menu, actions, closing, key: menus_key, icon: ICON });
    crate::start(Some(find), &support, &first_place());
    score_linux::install_core();
    unsafe { score_linux::register(reg) };
    INPUTS.set(midi::listen());
    let main = glib::MainLoop::new(None, false);
    MAIN.set(Some(main.clone()));
    let timer = glib::timeout_add_local(Duration::from_millis(33), || {
        let _ = std::panic::catch_unwind(frame);
        glib::ControlFlow::Continue
    });

    let given = std::env::args_os().nth(1).map(PathBuf::from);
    let started = match given { Some(p) => open_path(&p) && crate::now().open || start_choice(), None => start_choice() };
    if started { main.run() }
    timer.remove();
    crate::close();                                              // (its window's place kept)
    score_linux::window::detach();
    INPUTS.set(None);
}
