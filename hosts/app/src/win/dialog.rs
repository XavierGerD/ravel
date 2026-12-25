//! The app's dialogs on Windows, made in memory (DLGTEMPLATE: no resource file): what GetUserInputs asks, a new
//! score's instruments, the first window's choice. Windows runs them modal (DialogBoxIndirectParamW): Tab, Enter
//! and Esc as everywhere.

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const OK: u16 = 1;
pub const CANCEL: u16 = 2;

/// the system's classes, by their atoms
#[derive(Clone, Copy)]
pub enum Kind { Button, Default, Edit, Lines, Number, Label, List }

/// a control: what, its id, its place (dialog units), its text
pub struct Item { pub kind: Kind, pub id: u16, pub at: [i16; 4], pub text: String }
pub fn item(kind: Kind, id: u16, at: [i16; 4], text: &str) -> Item { Item { kind, id, at, text: text.to_string() } }

/// what a dialog's events are told: it's shown (its window), a control's notification (its id, the code)
pub trait Events {
    fn shown(&mut self, _dlg: HWND) {}
    fn changed(&mut self, _dlg: HWND, _id: u16, _code: u16) {}
}
pub struct Plain;
impl Events for Plain {}

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }

/// the template: the dialog (DS_SETFONT, the system's dialog font) and its items, each on a DWORD
fn template(title: &str, size: (i16, i16), items: &[Item]) -> Vec<u16> {
    let mut t: Vec<u16> = Vec::new();
    let dword = |t: &mut Vec<u16>, v: u32| { t.push(v as u16); t.push((v >> 16) as u16) };
    let style = DS_MODALFRAME as u32 | DS_SETFONT as u32 | DS_CENTER as u32 | WS_POPUP.0 | WS_CAPTION.0 | WS_SYSMENU.0;
    dword(&mut t, style);
    dword(&mut t, 0);
    t.extend([items.len() as u16, 0, 0, size.0 as u16, size.1 as u16]);
    t.extend([0, 0]);                                           // (no menu, the dialog's own class)
    t.extend(wide(title));
    t.push(9);
    t.extend(wide("Segoe UI"));
    for it in items {
        if t.len() % 2 == 1 { t.push(0) }
        let (atom, style) = match it.kind {
            Kind::Button => (0x80, BS_PUSHBUTTON as u32 | WS_TABSTOP.0),
            Kind::Default => (0x80, BS_DEFPUSHBUTTON as u32 | WS_TABSTOP.0),
            Kind::Edit => (0x81, ES_AUTOHSCROLL as u32 | WS_BORDER.0 | WS_TABSTOP.0),
            Kind::Number => (0x81, ES_AUTOHSCROLL as u32 | ES_NUMBER as u32 | WS_BORDER.0 | WS_TABSTOP.0),
            Kind::Lines => (0x81, ES_MULTILINE as u32 | ES_WANTRETURN as u32 | ES_AUTOVSCROLL as u32 | WS_VSCROLL.0 | WS_BORDER.0 | WS_TABSTOP.0),
            Kind::Label => (0x82, 0),
            Kind::List => (0x85, CBS_DROPDOWNLIST as u32 | WS_VSCROLL.0 | WS_TABSTOP.0),
        };
        dword(&mut t, style | WS_CHILD.0 | WS_VISIBLE.0);
        dword(&mut t, 0);
        t.extend(it.at.map(|v| v as u16));
        t.push(it.id);
        t.extend([0xFFFF, atom]);
        t.extend(wide(&it.text));
        t.push(0);                                              // (no creation data)
    }
    t
}

struct Run<'a> { events: &'a mut dyn Events, ids: Vec<u16>, texts: Vec<String> }

unsafe extern "system" fn proc_(dlg: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    let run = GetWindowLongPtrW(dlg, GWLP_USERDATA) as *mut Run;
    match msg {
        WM_INITDIALOG => {
            SetWindowLongPtrW(dlg, GWLP_USERDATA, lp.0);
            let run = &mut *(lp.0 as *mut Run);
            run.events.shown(dlg);
            1
        }
        WM_COMMAND if !run.is_null() => {
            let (id, code) = ((wp.0 & 0xFFFF) as u16, ((wp.0 >> 16) & 0xFFFF) as u16);
            let run = &mut *run;
            // (a button clicked, Enter, Esc: done)
            if code == 0 && (id == OK || id == CANCEL || GetDlgItem(dlg, id as i32).is_ok_and(|h| is_button(h))) {
                run.texts = run.ids.iter().map(|&i| text_of(dlg, i)).collect();
                let _ = EndDialog(dlg, id as isize);
                return 1;
            }
            run.events.changed(dlg, id, code);
            0
        }
        _ => 0,
    }
}

unsafe fn is_button(h: HWND) -> bool {
    let mut class = [0u16; 16];
    let n = GetClassNameW(h, &mut class);
    String::from_utf16_lossy(&class[..n.max(0) as usize]).eq_ignore_ascii_case("button")
}

/// a control's text
pub fn text_of(dlg: HWND, id: u16) -> String {
    unsafe {
        let Ok(h) = GetDlgItem(dlg, id as i32) else { return String::new() };
        let n = GetWindowTextLengthW(h).max(0) as usize;
        let mut b = vec![0u16; n + 1];
        let got = GetWindowTextW(h, &mut b).max(0) as usize;
        String::from_utf16_lossy(&b[..got])
    }
}
/// a control's text set
pub fn set_text(dlg: HWND, id: u16, text: &str) {
    unsafe {
        if let Ok(h) = GetDlgItem(dlg, id as i32) {
            let _ = SetWindowTextW(h, PCWSTR(wide(text).as_ptr()));
        }
    }
}
/// a list's items, the one shown
pub fn fill_list(dlg: HWND, id: u16, items: &[&str], shown: usize) {
    unsafe {
        let Ok(h) = GetDlgItem(dlg, id as i32) else { return };
        for i in items {
            let w = wide(i);
            SendMessageW(h, CB_ADDSTRING, WPARAM(0), LPARAM(w.as_ptr() as isize));
        }
        SendMessageW(h, CB_SETCURSEL, WPARAM(shown), LPARAM(0));
    }
}
/// the list's item shown
pub fn list_shown(dlg: HWND, id: u16) -> usize {
    unsafe { GetDlgItem(dlg, id as i32).map_or(0, |h| SendMessageW(h, CB_GETCURSEL, WPARAM(0), LPARAM(0)).0.max(0) as usize) }
}

/// The dialog run until it's done: the button that ended it (CANCEL: closed) and each control's text then
pub fn run(owner: HWND, title: &str, size: (i16, i16), items: &[Item], events: &mut dyn Events) -> (u16, Vec<String>) {
    let t = template(title, size, items);
    let mut run = Run { events, ids: items.iter().map(|i| i.id).collect(), texts: vec![] };
    let r = unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        DialogBoxIndirectParamW(hinst, t.as_ptr() as *const DLGTEMPLATE, owner, Some(proc_), LPARAM(&mut run as *mut Run as isize))
    };
    let texts = std::mem::take(&mut run.texts);
    let texts = if texts.is_empty() { items.iter().map(|_| String::new()).collect() } else { texts };
    (if r <= 0 { CANCEL } else { r as u16 }, texts)
}
