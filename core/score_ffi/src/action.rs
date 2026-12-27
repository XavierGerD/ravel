//! The editor's action, registered by the extension itself: no script and no __startup.lua block (docs/HOSTS.md,
//! phase 7 step 6). macOS's extension does (score_mac_action); Windows's still has its action from Score Editor.lua.

use std::cell::Cell;
use std::ffi::{c_char, c_int, c_void};
use std::ptr::addr_of_mut;

use super::app;

type Register = unsafe extern "C" fn(*const c_char, *mut c_void) -> c_int;

/// gaccel_register_t: an action, its default shortcut (ACCEL; none) and its name in the action list
#[repr(C)]
struct Gaccel { virt: u8, key: u16, cmd: u16, desc: *const c_char }
static mut GACCEL: Gaccel = Gaccel { virt: 0, key: 0, cmd: 0, desc: c"Ravel: Open/close the score editor".as_ptr() };

thread_local! {
    static REG: Cell<Option<Register>> = const { Cell::new(None) };
    static CMD: Cell<c_int> = const { Cell::new(0) };
}

/// the action's command, 0 when the extension didn't register it
pub(crate) fn command() -> c_int { CMD.get() }

extern "C" fn ran(cmd: c_int, _flag: c_int) -> bool {
    if cmd == 0 || cmd != CMD.get() { return false }
    app::ScoreCore_Run(cmd, 0);
    true
}
/// REAPER's toggleaction: 1 on, 0 off, -1 not ours
extern "C" fn state(cmd: c_int) -> c_int {
    if cmd == 0 || cmd != CMD.get() { -1 } else { app::running() as c_int }
}
/// the first tick of REAPER's timer with no dialog of its up (app::modal: the project it opens may not be all there
/// under one): it's up, the toolbar's button and the editor can be asked for
extern "C" fn started() {
    if app::modal() { return }
    if let Some(reg) = REG.get() { unsafe { reg(c"-timer".as_ptr(), started as extern "C" fn() as *mut c_void); } }
    app::started(CMD.get());
}

/// As the extension loads (install_host first): the action, and what it does as REAPER starts
pub fn install(reg: Register) {
    unsafe {
        // (the same name each time: REAPER keeps the user's shortcut and toolbar buttons by it)
        let cmd = reg(c"command_id".as_ptr(), c"RAVEL_SCORE_EDITOR".as_ptr() as *mut c_void);
        if cmd == 0 { return }
        REG.set(Some(reg));
        CMD.set(cmd);
        (*addr_of_mut!(GACCEL)).cmd = cmd as u16;
        reg(c"gaccel".as_ptr(), addr_of_mut!(GACCEL) as *mut c_void);
        reg(c"hookcommand".as_ptr(), ran as extern "C" fn(c_int, c_int) -> bool as *mut c_void);
        reg(c"toggleaction".as_ptr(), state as extern "C" fn(c_int) -> c_int as *mut c_void);
        reg(c"timer".as_ptr(), started as extern "C" fn() as *mut c_void);
    }
}
/// As it's unloaded
pub fn remove() {
    let Some(reg) = REG.take() else { return };
    CMD.set(0);
    unsafe {
        reg(c"-timer".as_ptr(), started as extern "C" fn() as *mut c_void);
        reg(c"-toggleaction".as_ptr(), state as extern "C" fn(c_int) -> c_int as *mut c_void);
        reg(c"-hookcommand".as_ptr(), ran as extern "C" fn(c_int, c_int) -> bool as *mut c_void);
        reg(c"-gaccel".as_ptr(), addr_of_mut!(GACCEL) as *mut c_void);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::ffi::CStr;

    thread_local! { static ASKED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) } }
    unsafe extern "C" fn reg(name: *const c_char, _: *mut c_void) -> c_int {
        let name = CStr::from_ptr(name).to_str().unwrap().to_string();
        let id = if name == "command_id" { 53000 } else { 1 };
        ASKED.with(|a| a.borrow_mut().push(name));
        id
    }
    #[test]
    fn registered_once_and_removed() {
        install(reg);
        assert_eq!((command(), unsafe { (*addr_of_mut!(GACCEL)).cmd }), (53000, 53000));
        assert_eq!((state(53000), state(53001), state(0)), (0, -1, -1));
        assert!(!ran(53001, 0) && !ran(0, 0), "another's action");
        remove();
        remove();
        assert_eq!((command(), state(53000)), (0, -1));
        let asked = ASKED.with(|a| a.take());
        assert_eq!(asked, ["command_id", "gaccel", "hookcommand", "toggleaction", "timer", "-timer", "-toggleaction", "-hookcommand", "-gaccel"]);
    }
}
