//! The self-test, run inside a throwaway REAPER (run.ps1): steps taken one at a time from REAPER's
//! timer, so that REAPER's own message loop handles what each step posts before the next looks.
//!
//! Keys are posted to the windows of this REAPER only (PostMessage, never SendInput), with the
//! modifiers set in this thread's keyboard state (SetKeyboardState), so they go through REAPER's
//! loop as typed keys do: its accelerator hooks, then its own shortcuts, then the window. The
//! first test types into REAPER's main window, to show REAPER runs its shortcuts from keys
//! posted this way (otherwise "REAPER didn't take it" would prove nothing).

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Instant;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{InvalidateRect, UpdateWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::reaper;
use crate::win::{self, Ev};

#[derive(Clone, Copy, Debug)]
pub struct Key {
    pub label: &'static str,
    pub vk: u16,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

const fn k(label: &'static str, vk: u16, ctrl: bool, shift: bool, alt: bool) -> Key {
    Key { label, vk, ctrl, shift, alt }
}

/// the editor's shortcuts, one of each kind (Score Editor.lua's header lists them all)
pub const KEYS: &[Key] = &[
    k("N", 0x4E, false, false, false),
    k("S", 0x53, false, false, false),
    k("T", 0x54, false, false, false),
    k("R", 0x52, false, false, false),
    k("5", 0x35, false, false, false),
    k("0", 0x30, false, false, false),
    k("Shift+3", 0x33, false, true, false),
    k("Ctrl+3", 0x33, true, false, false),
    k("Ctrl+Shift+1", 0x31, true, true, false),
    k("Alt+3", 0x33, false, false, true),
    k("Ctrl+Alt+2", 0x32, true, false, true),
    k("Shift+H", 0x48, false, true, false),
    k("Ctrl+Z", 0x5A, true, false, false),
    k("Ctrl+Y", 0x59, true, false, false),
    k("Ctrl+C", 0x43, true, false, false),
    k("Ctrl+V", 0x56, true, false, false),
    k("Ctrl+A", 0x41, true, false, false),
    k("Ctrl+S", 0x53, true, false, false),
    k("Ctrl+G", 0x47, true, false, false),
    k("Ctrl+F", 0x46, true, false, false),
    k("Ctrl+E", 0x45, true, false, false),
    k("Ctrl+T", 0x54, true, false, false),
    k("Ctrl+Shift+B", 0x42, true, true, false),
    k("Ctrl+Shift+H", 0x48, true, true, false),
    k("Left", 0x25, false, false, false),
    k("Right", 0x27, false, false, false),
    k("Up", 0x26, false, false, false),
    k("Down", 0x28, false, false, false),
    k("Shift+Left", 0x25, false, true, false),
    k("Alt+Left", 0x25, false, false, true),
    k("Ctrl+Shift+Down", 0x28, true, true, false),
    k("Home", 0x24, false, false, false),
    k("Space", 0x20, false, false, false),
    k("Enter", 0x0D, false, false, false),
    k("Esc", 0x1B, false, false, false),
    k("Delete", 0x2E, false, false, false),
    k("Backspace", 0x08, false, false, false),
    k("Tab", 0x09, false, false, false),
    k(".", 0xBE, false, false, false),
    k("/", 0xBF, false, false, false),
    k("+", 0xBB, false, true, false),
    k("-", 0xBD, false, false, false),
];

/// a few of them, for the window floating and docked again
const SOME: &[&str] = &["Ctrl+Z", "Alt+3", "Ctrl+3", "Space", "Left", "Enter", "Esc", "Delete"];

const INSERT_TRACK: i32 = 40001;      // REAPER's default Ctrl+T: Track: Insert new track

enum Step {
    /// waits while REAPER's window is disabled (a modal prompt up: the audio device's at start)
    Ready,
    Run(Box<dyn FnOnce()>),
    Wait(u32),
    Check(String, Box<dyn FnOnce() -> (bool, String)>),
    /// a check that can't tell (None): noted, not failed
    Check3(String, Box<dyn FnOnce() -> (Option<bool>, String)>),
    Info(Box<dyn FnOnce() -> String>),
}

struct Test {
    steps: VecDeque<Step>,
    wait: u32,
    path: String,
    /// started by the extension itself (start_auto): done.txt written there at the end, REAPER quit
    quit_dir: Option<String>,
    lines: Vec<String>,
    fails: u32,
    done: bool,
}

thread_local! {
    static TEST: RefCell<Option<Test>> = const { RefCell::new(None) };
}

pub fn done() -> bool {
    TEST.with(|t| t.borrow().as_ref().is_some_and(|t| t.done))
}

unsafe fn set_mods(ctrl: bool, shift: bool, alt: bool) {
    let mut ks = [0u8; 256];
    let _ = GetKeyboardState(&mut ks);
    for (vk, on) in [(VK_CONTROL, ctrl), (VK_LCONTROL, ctrl), (VK_SHIFT, shift), (VK_LSHIFT, shift), (VK_MENU, alt), (VK_LMENU, alt)] {
        ks[vk.0 as usize] = if on { 0x80 } else { 0 };
    }
    let _ = SetKeyboardState(&ks);
}

fn lparam(vk: u16, down: bool, alt: bool) -> LPARAM {
    let sc = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) };
    let ext = matches!(vk, 0x21..=0x28 | 0x2D | 0x2E);
    let mut l: u32 = 1 | (sc << 16) | ((ext as u32) << 24);
    if alt { l |= 1 << 29 }
    if !down { l |= (1 << 30) | (1 << 31) }
    LPARAM(l as i32 as isize)
}

/// a key typed into `to`, as REAPER would get it from the keyboard (the modifiers left down: the
/// next step lets them go, once REAPER has handled the key)
unsafe fn post_key(to: HWND, key: &Key) {
    set_mods(key.ctrl, key.shift, key.alt);
    let sys = key.alt && !key.ctrl;
    let (d, u) = if sys { (WM_SYSKEYDOWN, WM_SYSKEYUP) } else { (WM_KEYDOWN, WM_KEYUP) };
    let _ = PostMessageW(to, d, WPARAM(key.vk as usize), lparam(key.vk, true, key.alt));
    let _ = PostMessageW(to, u, WPARAM(key.vk as usize), lparam(key.vk, false, key.alt));
}

/// the key typing `ch` on this thread's keyboard layout (VkKeyScanW), with its modifiers: the
/// editor's punctuation is a character, on whichever key the layout puts it (the list's key, a US
/// keyboard's, when the layout has none)
fn layout_key(key: Key, ch: char) -> Key {
    let r = unsafe { VkKeyScanW(ch as u16) };
    if r == -1 {
        return key;
    }
    let (vk, m) = ((r & 0xFF) as u16, ((r >> 8) & 0xFF) as u8);
    Key { label: key.label, vk, shift: m & 1 != 0, ctrl: m & 2 != 0, alt: m & 4 != 0 }
}

pub fn typed(key: &Key) -> Key {
    match key.label {
        "/" => layout_key(*key, '/'),
        "+" => layout_key(*key, '+'),
        "." => layout_key(*key, '.'),
        "-" => layout_key(*key, '-'),
        _ => *key,
    }
}

/// the list as this keyboard layout types it (the check by hand's checklist)
pub fn checklist() -> Vec<Key> {
    KEYS.iter().map(typed).collect()
}

fn find(label: &str) -> Key {
    *KEYS.iter().find(|k| k.label == label).expect("a key of the list")
}

fn others(evs: &[Ev]) -> Vec<i32> {
    let ours = win::CMD.get();
    evs.iter().filter_map(|e| match e { Ev::Cmd { cmd, post: false } if *cmd != ours => Some(*cmd), _ => None }).collect()
}

fn chars(evs: &[Ev]) -> String {
    evs.iter()
        .filter_map(|e| match e {
            Ev::Char { c, sys } => Some(format!("{}{}", char::from_u32(*c).filter(|c| !c.is_control()).map_or(format!("#{c}"), |c| format!("'{c}'")), if *sys { "(sys)" } else { "" })),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn got_key(evs: &[Ev], key: &Key) -> bool {
    evs.iter().any(|e| matches!(e, Ev::Key { vk, ctrl, shift, alt, .. } if *vk == key.vk && (*ctrl, *shift, *alt) == (key.ctrl, key.shift, key.alt)))
}

fn keys_seen(evs: &[Ev]) -> String {
    evs.iter()
        .filter_map(|e| match e { Ev::Key { vk, ctrl, shift, alt, .. } => Some(win::key_name(*vk, *ctrl, *shift, *alt)), _ => None })
        .collect::<Vec<_>>()
        .join(" ")
}

struct Plan(Vec<Step>);

impl Plan {
    fn run(&mut self, f: impl FnOnce() + 'static) { self.0.push(Step::Run(Box::new(f))) }
    fn wait(&mut self, n: u32) { self.0.push(Step::Wait(n)) }
    fn check(&mut self, label: impl Into<String>, f: impl FnOnce() -> (bool, String) + 'static) { self.0.push(Step::Check(label.into(), Box::new(f))) }
    fn info(&mut self, f: impl FnOnce() -> String + 'static) { self.0.push(Step::Info(Box::new(f))) }

    /// a key typed into the editor's window: it gets it, with its modifiers; REAPER runs nothing.
    /// Inconclusive when the window saw other modifiers while one was physically held: the
    /// keyboard's own state (someone typing meanwhile) reached REAPER's, not the test's keys
    fn key_to_window(&mut self, key: Key, where_: &'static str) {
        let mark = Rc::new(Cell::new(0usize));
        let tracks = Rc::new(Cell::new(0));
        let (m, t) = (mark.clone(), tracks.clone());
        self.run(move || unsafe {
            let _ = SetFocus(win::hwnd());
            m.set(win::events_len());
            t.set(reaper::count_tracks());
            post_key(win::hwnd(), &key);
        });
        self.wait(2);
        self.0.push(Step::Check3(format!("{where_}: {} reaches the window, REAPER runs nothing", key.label), Box::new(move || {
            let evs = win::events_since(mark.get());
            let cmds = others(&evs);
            let ok = got_key(&evs, &key) && cmds.is_empty() && reaper::count_tracks() == tracks.get();
            let held = evs.iter().any(|e| matches!(e, Ev::Key { held: true, .. }));
            let same_key = evs.iter().any(|e| matches!(e, Ev::Key { vk, .. } if *vk == key.vk));
            let verdict = if !ok && held && same_key && cmds.is_empty() { None } else { Some(ok) };
            (verdict, format!("keys {}; chars {}; REAPER actions {:?}{}", keys_seen(&evs), chars(&evs), cmds,
                              if held { "; a modifier physically held then" } else { "" }))
        })));
        self.run(|| unsafe { set_mods(false, false, false) });
    }

    fn opened_check(&mut self, label: &'static str, want_docked: bool) {
        self.check(label, move || {
            let h = win::hwnd();
            let (dock, floating) = reaper::dock_of(h);
            let visible = unsafe { IsWindowVisible(h).as_bool() };
            let root = unsafe { GetAncestor(h, GA_ROOT) };
            let owner = unsafe { GetWindow(h, GW_OWNER).unwrap_or_default() };
            let ok = !h.0.is_null()
                && visible
                && if want_docked { dock >= 0 } else { dock < 0 && root == h && owner == reaper::main_hwnd() };
            (ok, format!("docker {dock}{}; visible {visible}; top window {}; owned by REAPER's {}", if floating { " (floating docker)" } else { "" },
                         if root == reaper::main_hwnd() { "REAPER's".to_string() } else if root == h { "its own".into() } else { format!("{:?}", root.0) },
                         owner == reaper::main_hwnd()))
        });
    }
}

pub fn start(path: String) {
    let cmd = win::CMD.get();
    let mut p = Plan(Vec::new());
    p.0.push(Step::Ready);
    p.wait(15);                                   // (REAPER's window up and settled)
    p.info(|| format!("REAPER {}", reaper::app_version()));
    p.info(|| {
        let hkl = unsafe { GetKeyboardLayout(0) }.0 as usize;
        let slash = typed(&find("/"));
        format!("keyboard layout {:04X}:{:04X}; '/' typed with {}", hkl >> 16 & 0xFFFF, hkl & 0xFFFF, win::key_name(slash.vk, slash.ctrl, slash.shift, slash.alt))
    });

    // the action, its shortcut, its toggle state
    p.check("the action is registered", move || (cmd > 0, format!("command {cmd}")));
    p.check("its default shortcut (gaccel) is REAPER's", move || {
        let s = reaper::shortcuts(cmd);
        (!s.is_empty(), format!("{s:?}"))
    });
    p.check("its toggle state is off while closed", move || (reaper::toggle_state(cmd) == 0, format!("{}", reaper::toggle_state(cmd))));

    // opened by its action: docked
    p.run(move || reaper::run_command(cmd));
    p.wait(6);
    p.opened_check("the action opens the window in a docker", true);
    p.check("its toggle state is on", move || (reaper::toggle_state(cmd) == 1, format!("{}", reaper::toggle_state(cmd))));
    p.info(|| format!("keyboard focus after opening: {}", if unsafe { GetFocus() } == win::hwnd() { "the window" } else { "elsewhere" }));

    // the control: keys posted this way into REAPER's main window run REAPER's shortcuts
    {
        let mark = Rc::new(Cell::new(0usize));
        let tracks = Rc::new(Cell::new(0));
        let (m, t) = (mark.clone(), tracks.clone());
        p.run(move || unsafe {
            let main = reaper::main_hwnd();
            let _ = SetFocus(main);
            m.set(win::events_len());
            t.set(reaper::count_tracks());
            post_key(main, &find("Ctrl+T"));
        });
        p.wait(3);
        p.check("control: Ctrl+T typed into REAPER's main window runs its action (Insert new track)", move || {
            let evs = win::events_since(mark.get());
            let cmds = others(&evs);
            let ok = cmds.contains(&INSERT_TRACK) && reaper::count_tracks() == tracks.get() + 1;
            (ok, format!("REAPER actions {cmds:?}; tracks {} -> {}", tracks.get(), reaper::count_tracks()))
        });
        p.run(|| unsafe { set_mods(false, false, false) });
    }

    // every key of the list, the window docked
    for key in KEYS {
        p.key_to_window(typed(key), "docked");
    }

    // a key the editor gives to REAPER (-666): REAPER's shortcut runs, the window doesn't get it
    {
        let mark = Rc::new(Cell::new(0usize));
        let tracks = Rc::new(Cell::new(0));
        let (m, t) = (mark.clone(), tracks.clone());
        p.run(move || unsafe {
            win::set_pass(vec![(0x54, true, false, false)]);
            let _ = SetFocus(win::hwnd());
            m.set(win::events_len());
            t.set(reaper::count_tracks());
            post_key(win::hwnd(), &find("Ctrl+T"));
        });
        p.wait(3);
        p.check("a key given back to REAPER (Ctrl+T) runs REAPER's action, not the window's", move || {
            let evs = win::events_since(mark.get());
            let cmds = others(&evs);
            let ok = cmds.contains(&INSERT_TRACK) && !got_key(&evs, &find("Ctrl+T")) && reaper::count_tracks() == tracks.get() + 1;
            (ok, format!("keys {}; REAPER actions {cmds:?}; tracks {} -> {}", keys_seen(&evs), tracks.get(), reaper::count_tracks()))
        });
        p.run(|| unsafe {
            win::set_pass(vec![]);
            set_mods(false, false, false);
        });
    }

    // Alt alone: no menu bar
    {
        let mark = Rc::new(Cell::new(0usize));
        let m = mark.clone();
        p.run(move || unsafe {
            let h = win::hwnd();
            let _ = SetFocus(h);
            m.set(win::events_len());
            set_mods(false, false, true);
            let _ = PostMessageW(h, WM_SYSKEYDOWN, WPARAM(0x12), lparam(0x12, true, true));
            let _ = PostMessageW(h, WM_SYSKEYUP, WPARAM(0x12), lparam(0x12, false, true));
        });
        p.wait(3);
        p.check("Alt alone: the window keeps the focus, no menu opens", move || unsafe {
            let mut gti = GUITHREADINFO { cbSize: std::mem::size_of::<GUITHREADINFO>() as u32, ..Default::default() };
            let _ = GetGUIThreadInfo(0, &mut gti);
            let menu = gti.flags.0 & GUI_INMENUMODE.0 != 0;
            let focus = GetFocus() == win::hwnd();
            let evs = win::events_since(mark.get());
            (focus && !menu && others(&evs).is_empty(), format!("focus here {focus}; menu mode {menu}; REAPER actions {:?}", others(&evs)))
        });
        p.run(|| unsafe {
            set_mods(false, false, false);
            let _ = PostMessageW(reaper::main_hwnd(), WM_KEYDOWN, WPARAM(0x1B), lparam(0x1B, true, false));   // (a menu, if one opened)
        });
        p.wait(2);
    }

    // the mouse: a click takes the focus and the capture; the wheel arrives
    {
        let mark = Rc::new(Cell::new(0usize));
        let m = mark.clone();
        p.run(move || unsafe {
            let h = win::hwnd();
            let _ = SetFocus(reaper::main_hwnd());
            m.set(win::events_len());
            let _ = PostMessageW(h, WM_LBUTTONDOWN, WPARAM(1), LPARAM((60 << 16 | 80) as isize));
        });
        p.wait(2);
        p.check("a click in the window takes the keyboard focus and the mouse", move || unsafe {
            let focus = GetFocus() == win::hwnd();
            let capture = GetCapture() == win::hwnd();
            let evs = win::events_since(mark.get());
            let got = evs.iter().any(|e| matches!(e, Ev::Mouse { msg: WM_LBUTTONDOWN, .. }));
            (focus && capture && got, format!("focus {focus}; capture {capture}; got the click {got}"))
        });
        let mark2 = Rc::new(Cell::new(0usize));
        let m2 = mark2.clone();
        p.run(move || unsafe {
            let h = win::hwnd();
            m2.set(win::events_len());
            let _ = PostMessageW(h, WM_MOUSEMOVE, WPARAM(1), LPARAM((70 << 16 | 120) as isize));
            let _ = PostMessageW(h, WM_LBUTTONUP, WPARAM(0), LPARAM((70 << 16 | 120) as isize));
            let _ = PostMessageW(h, WM_MOUSEWHEEL, WPARAM(((-120i16 as u16 as usize) << 16) | 0), LPARAM((300 << 16 | 400) as isize));
        });
        p.wait(2);
        p.check("a drag and the wheel reach the window; the mouse let go after", move || unsafe {
            let evs = win::events_since(mark2.get());
            let moved = evs.iter().any(|e| matches!(e, Ev::Mouse { msg: WM_MOUSEMOVE, .. }));
            let up = evs.iter().any(|e| matches!(e, Ev::Mouse { msg: WM_LBUTTONUP, .. }));
            let wheel = evs.iter().any(|e| matches!(e, Ev::Mouse { msg: WM_MOUSEWHEEL, wheel: -120, .. }));
            let released = GetCapture() != win::hwnd();
            (moved && up && wheel && released, format!("drag {moved}; up {up}; wheel {wheel}; released {released}"))
        });
    }

    // floating, then docked again: a new window each time, the keys still the window's
    p.run(|| win::set_docked(false));
    p.wait(6);
    p.opened_check("floating: a window of its own, owned by REAPER's", false);
    for l in SOME {
        p.key_to_window(find(l), "floating");
    }
    p.run(|| win::set_docked(true));
    p.wait(6);
    p.opened_check("docked again", true);
    for l in SOME {
        p.key_to_window(find(l), "docked again");
    }

    // closed and opened again by the action
    p.run(move || reaper::run_command(cmd));
    p.wait(4);
    p.check("the action closes it", move || {
        let ok = !win::is_open() && reaper::toggle_state(cmd) == 0;
        (ok, format!("open {}; toggle {}", win::is_open(), reaper::toggle_state(cmd)))
    });
    p.run(move || reaper::run_command(cmd));
    p.wait(6);
    p.opened_check("the action opens it again, docked as it was", true);

    // a toolbar button, added by the extension (no menu files written, no REAPER restarted)
    p.check("a button on the main toolbar, added by the extension", move || {
        let before = reaper::toolbar_find(cmd);
        let added = match reaper::api().toolbar_add {
            Some(add) => unsafe { add(reaper::TOOLBAR.as_ptr(), -1, cmd, 0, c"Score Editor".as_ptr(), c"text_wide".as_ptr(), 0) },
            None => false,
        };
        let at = reaper::toolbar_find(cmd);
        if at >= 0 {
            if let Some(del) = reaper::api().toolbar_delete {
                unsafe { del(reaper::TOOLBAR.as_ptr(), at, 0) };
            }
        }
        let after = reaper::toolbar_find(cmd);
        (before < 0 && added && at >= 0 && after < 0, format!("before {before}; added {added} at {at}; removed: {after}"))
    });

    // the check by hand's mode (what the spike does in a person's REAPER): the checklist drawn, the
    // keys, characters and focus logged
    let hand_log = std::path::Path::new(&path).with_file_name("hand.log").to_string_lossy().into_owned();
    {
        let log = hand_log.clone();
        p.run(move || unsafe {
            let _ = std::fs::remove_file(&log);
            win::set_hand(Some(log.clone()));
            win::open();
            let h = win::hwnd();
            let _ = SetFocus(reaper::main_hwnd());
            let _ = SetFocus(h);
            post_key(h, &find("N"));
        });
        p.wait(2);
        p.run(|| unsafe { post_key(win::hwnd(), &find("Ctrl+3")) });
        p.wait(2);
        p.run(|| unsafe {
            set_mods(false, false, false);
            let h = win::hwnd();
            let _ = InvalidateRect(h, None, false);
            let _ = UpdateWindow(h);                  // (painted now: the checklist drawn)
        });
        let log = hand_log.clone();
        p.check("the check by hand's mode: its checklist drawn, the keys, characters and focus logged", move || {
            let text = std::fs::read_to_string(&log).unwrap_or_default();
            let ok = text.contains("key N (") && text.contains("char 'n'") && text.contains("key Ctrl+3 (") && text.contains("focus in, from");
            (ok, text.lines().map(|l| l.trim()).collect::<Vec<_>>().join(" | "))
        });
        p.run(|| win::set_hand(None));
    }

    let t0 = Instant::now();
    p.info(move || format!("the window's frame timer: {} frames in {:.1} s", win::frames(), t0.elapsed().as_secs_f64()));
    p.run(win::close);
    TEST.with(|t| {
        *t.borrow_mut() = Some(Test { steps: p.0.into(), wait: 0, path, quit_dir: None, lines: vec![], fails: 0, done: false });
    });
}

/// the self-test started by the extension itself, for run.ps1's throwaway REAPER (REAPER_RT_OUT set
/// in its environment): results.txt written in `dir`, then the project saved there, done.txt, and
/// REAPER quit. (Not through Scripts/__startup.lua: with the spike loaded, REAPER 7.86 skipped it in
/// about half the runs, 2026-12-08.)
pub fn start_auto(dir: String) {
    let _ = std::fs::create_dir_all(&dir);
    start(format!("{dir}/results.txt"));
    TEST.with(|t| {
        if let Some(t) = t.borrow_mut().as_mut() {
            t.quit_dir = Some(dir);
        }
    });
}

fn quit(dir: &str) {
    // (saved, then opened again: a clean project, so quitting doesn't ask to save the tracks added)
    let a = reaper::api();
    if let (Some(save), Some(open), Ok(path), Ok(again)) = (a.save_project_ex, a.open_project,
        std::ffi::CString::new(format!("{dir}/rt_test.rpp")), std::ffi::CString::new(format!("noprompt:{dir}/rt_test.rpp"))) {
        unsafe {
            save(std::ptr::null_mut(), path.as_ptr(), 0);
            open(again.as_ptr());
        }
    }
    let _ = std::fs::write(format!("{dir}/done.txt"), "done\n");
    reaper::run_command(40004);                   // File: Quit REAPER
}

/// REAPER's timer: the next steps, until one waits
pub extern "C" fn tick() {
    loop {
        let step = TEST.with(|t| {
            let mut t = t.borrow_mut();
            let t = t.as_mut()?;
            if t.done {
                return None;
            }
            if t.wait > 0 {
                t.wait -= 1;
                return None;
            }
            if matches!(t.steps.front(), Some(Step::Ready)) {
                if !unsafe { IsWindowEnabled(reaper::main_hwnd()).as_bool() } {
                    return None;
                }
                t.steps.pop_front();
            }
            let s = t.steps.pop_front();
            if s.is_none() {
                t.done = true;
                let text = format!("{}\nFAILS: {}\n", t.lines.join("\n"), t.fails);
                let _ = std::fs::write(&t.path, text);
                if let Some(dir) = t.quit_dir.take() {
                    return Some(Step::Run(Box::new(move || quit(&dir))));
                }
            }
            s
        });
        let Some(step) = step else { return };
        let line = match step {
            Step::Ready => None,
            Step::Run(f) => {
                f();
                None
            }
            Step::Wait(n) => {
                TEST.with(|t| {
                    if let Some(t) = t.borrow_mut().as_mut() {
                        t.wait = n;
                    }
                });
                return;
            }
            Step::Info(f) => Some(("INFO", f(), true)),
            Step::Check(label, f) => {
                let (ok, detail) = f();
                Some((if ok { "PASS" } else { "FAIL" }, format!("{label}  ({detail})"), ok))
            }
            Step::Check3(label, f) => match f() {
                (Some(ok), detail) => Some((if ok { "PASS" } else { "FAIL" }, format!("{label}  ({detail})"), ok)),
                (None, detail) => Some(("INCONCLUSIVE", format!("{label}  ({detail})"), true)),
            },
        };
        if let Some((tag, text, ok)) = line {
            TEST.with(|t| {
                if let Some(t) = t.borrow_mut().as_mut() {
                    t.lines.push(format!("{tag} {text}"));
                    if !ok {
                        t.fails += 1;
                    }
                    let _ = std::fs::write(&t.path, t.lines.join("\n") + "\n");
                }
            });
        }
    }
}
