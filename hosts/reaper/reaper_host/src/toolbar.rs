//! The Score Editor's button on REAPER's main toolbar (REAPER 7.11 and later), for the extensions on Windows and Linux
//! as macOS's has it (hosts/reaper/extension/reaper_ScoreEditor.m): the API the editor asks for the button with,
//!
//!   reaper.ScoreEditor_ToolbarButton(command_id, add) -> 1: the button is on the main toolbar (added, or already there),
//!     0: it isn't (removed), -1: this REAPER has no toolbar API

use std::cell::Cell;
use std::ffi::{c_char, c_int, c_void, CStr};

use crate::GetFunc;

/// reaper_plugin_info_t's Register
pub type Register = unsafe extern "C" fn(*const c_char, *mut c_void) -> c_int;

type Get = unsafe extern "C" fn(*const c_char, c_int, *mut c_int, *mut c_int, *mut *const c_char, *mut *const c_char) -> bool;
type Add = unsafe extern "C" fn(*const c_char, c_int, c_int, c_int, *const c_char, *const c_char, c_int) -> bool;
type Delete = unsafe extern "C" fn(*const c_char, c_int, c_int) -> bool;
thread_local! { static F: Cell<Option<(Get, Add, Delete)>> = const { Cell::new(None) }; }
const TOOLBAR: &CStr = c"Main toolbar";

/// the button: Ravel's icon (Data/toolbar_icons/ravel.png in REAPER's resource folder, which the editor writes before
/// it asks for the button), its name the tooltip. An older one was its name in text (OLD_ICON).
const BUTTON: &CStr = c"Ravel";
const ICON: &CStr = c"ravel.png";
const OLD_ICON: &CStr = c"text_wide";

/// REAPER's toolbar functions found, and ScoreEditor_ToolbarButton registered
///
/// # Safety
/// `get` and `reg` must be REAPER's (reaper_plugin_info_t's GetFunc and Register), or of the same signatures.
pub unsafe fn install(get: GetFunc, reg: Register) {
    init(get);
    reg(c"API_ScoreEditor_ToolbarButton".as_ptr(), button as unsafe extern "C" fn(c_int, bool) -> c_int as *mut c_void);
    reg(c"APIdef_ScoreEditor_ToolbarButton".as_ptr(), b"int\0int,bool\0command_id,add\0Adds (add=true) or removes the Score Editor's button on REAPER's main toolbar, for that action. Returns 1 when the button is there, 0 when it isn't, -1 when REAPER has no toolbar API.\0".as_ptr() as *mut c_void);
    reg(c"APIvararg_ScoreEditor_ToolbarButton".as_ptr(), button_v as unsafe extern "C" fn(*mut *mut c_void, c_int) -> *mut c_void as *mut c_void);
}

unsafe fn init(get: GetFunc) {
    let (g, a, d) = (get(c"GetCustomMenuOrToolbarItem".as_ptr()), get(c"AddCustomMenuOrToolbarItem".as_ptr()), get(c"DeleteCustomMenuOrToolbarItem".as_ptr()));
    F.set((!g.is_null() && !a.is_null() && !d.is_null()).then(|| {
        (std::mem::transmute::<*mut c_void, Get>(g), std::mem::transmute::<*mut c_void, Add>(a), std::mem::transmute::<*mut c_void, Delete>(d))
    }));
}

/// the button's position on the main toolbar, and its icon
unsafe fn find(g: Get, command: c_int) -> Option<(c_int, *const c_char)> {
    for i in 0..1000 {
        let (mut c, mut icon) = (0, std::ptr::null());
        if !g(TOOLBAR.as_ptr(), i, &mut c, std::ptr::null_mut(), std::ptr::null_mut(), &mut icon) { return None }
        if c == command { return Some((i, icon)) }
    }
    None
}

unsafe extern "C" fn button(command: c_int, add: bool) -> c_int {
    let Some((g, a, d)) = F.get() else { return -1 };
    if command <= 0 { return 0 }
    let at = find(g, command);
    if add && at.is_none() {
        return a(TOOLBAR.as_ptr(), -1, command, 0, BUTTON.as_ptr(), ICON.as_ptr(), 0) as c_int;
    }
    match (add, at) {
        // (an older one: the icon in its place; one the user changed stays)
        (true, Some((i, icon))) if !icon.is_null() && CStr::from_ptr(icon) == OLD_ICON => {
            d(TOOLBAR.as_ptr(), i, 0);
            a(TOOLBAR.as_ptr(), i, command, 0, BUTTON.as_ptr(), ICON.as_ptr(), 0);
        }
        (false, Some((i, _))) => { d(TOOLBAR.as_ptr(), i, 0); }
        _ => {}
    }
    find(g, command).is_some() as c_int
}

unsafe extern "C" fn button_v(a: *mut *mut c_void, n: c_int) -> *mut c_void {
    if n < 2 { return -1isize as *mut c_void }
    button(*a as isize as c_int, *a.add(1) as isize != 0) as isize as *mut c_void
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::ffi::CString;

    // a main toolbar of REAPER's: its buttons (command, name, icon), behind REAPER's three functions
    thread_local! { static BAR: RefCell<Vec<(c_int, CString, CString)>> = const { RefCell::new(Vec::new()) }; }
    unsafe extern "C" fn get_item(menu: *const c_char, i: c_int, cmd: *mut c_int, _flags: *mut c_int, name: *mut *const c_char,
                                  icon: *mut *const c_char) -> bool {
        assert_eq!(CStr::from_ptr(menu), TOOLBAR);
        BAR.with_borrow(|b| {
            let Some((c, n, ic)) = usize::try_from(i).ok().and_then(|i| b.get(i)) else { return false };
            *cmd = *c;
            if !name.is_null() { *name = n.as_ptr() }
            if !icon.is_null() { *icon = ic.as_ptr() }
            true
        })
    }
    unsafe extern "C" fn add_item(_: *const c_char, at: c_int, cmd: c_int, _: c_int, name: *const c_char, icon: *const c_char,
                                  _: c_int) -> bool {
        BAR.with_borrow_mut(|b| {
            let at = if at < 0 { b.len() } else { (at as usize).min(b.len()) };
            b.insert(at, (cmd, CStr::from_ptr(name).into(), CStr::from_ptr(icon).into()));
        });
        true
    }
    unsafe extern "C" fn delete_item(_: *const c_char, at: c_int, _: c_int) -> bool {
        BAR.with_borrow_mut(|b| { b.remove(at as usize); });
        true
    }
    unsafe extern "C" fn reaper(name: *const c_char) -> *mut c_void {
        match CStr::from_ptr(name).to_bytes() {
            b"GetCustomMenuOrToolbarItem" => get_item as *mut c_void,
            b"AddCustomMenuOrToolbarItem" => add_item as *mut c_void,
            b"DeleteCustomMenuOrToolbarItem" => delete_item as *mut c_void,
            _ => std::ptr::null_mut(),
        }
    }
    unsafe extern "C" fn none(_: *const c_char) -> *mut c_void { std::ptr::null_mut() }
    fn bar(buttons: &[(c_int, &str, &str)]) {
        BAR.set(buttons.iter().map(|&(c, n, i)| (c, CString::new(n).unwrap(), CString::new(i).unwrap())).collect());
    }
    fn buttons() -> Vec<(c_int, String, String)> {
        BAR.with_borrow(|b| b.iter().map(|(c, n, i)| (*c, n.to_str().unwrap().into(), i.to_str().unwrap().into())).collect())
    }
    fn own(b: &[(c_int, &str, &str)]) -> Vec<(c_int, String, String)> { b.iter().map(|&(c, n, i)| (c, n.into(), i.into())).collect() }

    #[test]
    fn the_button_is_ravels_icon() {
        unsafe {
            init(reaper);
            bar(&[(40001, "", "toolbar_new"), (40002, "", "toolbar_open")]);
            assert_eq!(button(77, true), 1);
            assert_eq!(buttons(), own(&[(40001, "", "toolbar_new"), (40002, "", "toolbar_open"), (77, "Ravel", "ravel.png")]));
            assert_eq!(button(77, true), 1);                                       // (already there: no second one)
            assert_eq!(buttons().len(), 3);
            assert_eq!(button(77, false), 0);
            assert_eq!(buttons(), own(&[(40001, "", "toolbar_new"), (40002, "", "toolbar_open")]));
            assert_eq!(button(77, false), 0);
            assert_eq!(button(0, true), 0);
        }
    }

    #[test]
    fn an_older_button_gets_the_icon_in_its_place() {
        unsafe {
            init(reaper);
            bar(&[(40001, "", "toolbar_new"), (77, "Score Editor", "text_wide"), (40002, "", "toolbar_open")]);
            assert_eq!(button(77, true), 1);
            assert_eq!(buttons(), own(&[(40001, "", "toolbar_new"), (77, "Ravel", "ravel.png"), (40002, "", "toolbar_open")]));
            // (one whose icon the user changed stays as it is)
            bar(&[(77, "Mine", "toolbar_misc"), (40001, "", "toolbar_new")]);
            assert_eq!(button(77, true), 1);
            assert_eq!(buttons(), own(&[(77, "Mine", "toolbar_misc"), (40001, "", "toolbar_new")]));
        }
    }

    #[test]
    fn no_toolbar_api() {
        unsafe {
            init(none);
            assert_eq!(button(77, true), -1);
            let args = [std::ptr::without_provenance_mut::<c_void>(77), std::ptr::without_provenance_mut(1)];
            assert_eq!(button_v(args.as_ptr() as *mut *mut c_void, 2) as isize, -1);
        }
    }
}
