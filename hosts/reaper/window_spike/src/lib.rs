//! Spike (docs/HOSTS.md, phase 5, step 2): can a Rust REAPER extension own the editor's window,
//! docked in REAPER's dockers, and get every key the editor uses? Windows only.
//!
//! - An action (command_id, hookcommand, toggleaction) with a default shortcut (gaccel) opens and
//!   closes the window; DockWindowAddEx docks it.
//! - REAPER's accelerator hook gives the window its keys (-1, -20 for Alt) or REAPER its own
//!   shortcuts (-666).
//! - The self-test (test.rs) in run.ps1's throwaway REAPER, started by the extension itself:
//!     cd hosts/reaper/window_spike; cargo build --release
//!     tests/reaper_rt/run.ps1 -Driver '' -Plugins hosts/reaper/window_spike/target/release/reaper_window_spike.dll
//!   (or WindowSpike_SelfTest(path) and WindowSpike_Done() from a script).
//! - The check by hand, in a REAPER the spike is installed in: its action (Ctrl+Alt+Shift+S, or the
//!   Actions list's "Score Editor (spike): open/close its window") opens the window with the
//!   checklist; the keys, characters, focus changes and REAPER's actions are logged from the load on
//!   in window_spike_hand.log, in REAPER's resource folder. WindowSpike_Hand(path) logs elsewhere.

mod reaper;
mod test;
mod win;

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::ptr::addr_of_mut;

use windows::Win32::Foundation::HINSTANCE;

use reaper::{AccelReg, GaccelReg, PluginInfo};

static mut ACCEL: AccelReg = AccelReg { translate: win::translate_accel, is_local: true, user: std::ptr::null_mut() };
// default shortcut: Ctrl+Alt+Shift+S (FVIRTKEY 1 | FSHIFT 4 | FCONTROL 8 | FALT 16)
static mut GACCEL: GaccelReg = GaccelReg { f_virt: 1 | 4 | 8 | 16, key: 0x53, cmd: 0, desc: c"Score Editor (spike): open/close its window".as_ptr() };

extern "C" fn hook_command(cmd: c_int, _flag: c_int) -> bool {
    win::log_event(win::Ev::Cmd { cmd, post: false });
    if cmd == win::CMD.get() && cmd != 0 {
        win::toggle();
        return true;
    }
    false
}
extern "C" fn toggle_action(cmd: c_int) -> c_int {
    if cmd != win::CMD.get() || cmd == 0 { -1 } else { win::is_open() as c_int }
}

unsafe fn text_arg(p: *const c_void) -> String {
    if p.is_null() { String::new() } else { CStr::from_ptr(p as *const c_char).to_string_lossy().into_owned() }
}
unsafe extern "C" fn self_test(path: *const c_char) {
    test::start(text_arg(path as *const c_void));
}
unsafe extern "C" fn self_test_v(a: *mut *mut c_void, n: c_int) -> *mut c_void {
    if n >= 1 { self_test(*a as *const c_char) }
    std::ptr::null_mut()
}
extern "C" fn done() -> bool {
    test::done()
}
unsafe extern "C" fn done_v(_: *mut *mut c_void, _: c_int) -> *mut c_void {
    done() as isize as *mut c_void
}
unsafe extern "C" fn hand(path: *const c_char) {
    win::set_hand(Some(text_arg(path as *const c_void)));
    win::open();
}
unsafe extern "C" fn hand_v(a: *mut *mut c_void, n: c_int) -> *mut c_void {
    if n >= 1 { hand(*a as *const c_char) }
    std::ptr::null_mut()
}

fn api(name: &str, func: *mut c_void, vararg: *mut c_void, def: &'static [u8]) {
    reaper::register(&format!("API_{name}"), func);
    reaper::register(&format!("APIdef_{name}"), def.as_ptr() as *mut c_void);
    reaper::register(&format!("APIvararg_{name}"), vararg);
}

unsafe fn unregister() {
    reaper::register("-accelerator", addr_of_mut!(ACCEL) as *mut c_void);
    reaper::register("-gaccel", addr_of_mut!(GACCEL) as *mut c_void);
    reaper::register("-hookcommand", hook_command as *mut c_void);
    reaper::register("-toggleaction", toggle_action as *mut c_void);
    reaper::register("-timer", test::tick as *mut c_void);
}

#[no_mangle]
pub unsafe extern "C" fn ReaperPluginEntry(hinst: HINSTANCE, rec: *mut PluginInfo) -> c_int {
    if rec.is_null() {
        win::close();
        unregister();
        return 0;
    }
    let rec = &*rec;
    if rec.caller_version != 0x20E || rec.register.is_none() {
        return 0;
    }
    reaper::load(rec);
    // (a panic aborts REAPER: its message kept in %TEMP%\window_spike_panic.txt)
    std::panic::set_hook(Box::new(|info| {
        let path = std::env::temp_dir().join("window_spike_panic.txt");
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            use std::io::Write;
            let _ = writeln!(f, "{info}");
        }
    }));
    win::init(hinst);
    let ident = CString::new("ScoreEditorSpike_Toggle").unwrap();
    let cmd = reaper::register("command_id", ident.as_ptr() as *mut c_void);
    win::CMD.set(cmd);
    GACCEL.cmd = cmd as u16;
    reaper::register("gaccel", addr_of_mut!(GACCEL) as *mut c_void);
    reaper::register("hookcommand", hook_command as *mut c_void);
    // (no "hookpostcommand": with one registered, even an empty one, REAPER 7.86 doesn't run
    // Scripts/__startup.lua, which starts the self-test in run.ps1's REAPER; 2026-12-08)
    reaper::register("toggleaction", toggle_action as *mut c_void);
    reaper::register("accelerator", addr_of_mut!(ACCEL) as *mut c_void);
    reaper::register("timer", test::tick as *mut c_void);
    api("WindowSpike_SelfTest", self_test as *mut c_void, self_test_v as *mut c_void,
        b"void\0const char*\0path\0Runs the window spike's self-test; results written to path.\0\0");
    api("WindowSpike_Done", done as *mut c_void, done_v as *mut c_void, b"bool\0\0\0Whether the self-test is done.\0\0");
    api("WindowSpike_Hand", hand as *mut c_void, hand_v as *mut c_void,
        b"void\0const char*\0path\0Opens the window with its checklist of keys, for a check by hand; what arrives is logged to path.\0\0");
    // run.ps1's throwaway REAPER: the self-test started here, no script needed; else the check by
    // hand (the action opens the checklist; what arrives is logged in REAPER's resource folder)
    match std::env::var("REAPER_RT_OUT") {
        Ok(dir) if !dir.is_empty() => test::start_auto(dir),
        _ => win::hand_at_load(),
    }
    1
}
