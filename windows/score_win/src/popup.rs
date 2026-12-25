//! A popup menu over the Score Editor's window, in place of the script's gfx.showmenu: the same text
//! (read by score_core::popup), the same answer (the item's number, 0 for none). A Win32 menu, as
//! REAPER's own gfx.showmenu shows on Windows; HOSTS.md phase 5 step 1.

use windows::core::{Result, PCWSTR};
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::WindowsAndMessaging::*;

use score_core::popup::{self, Entry};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// The menu of `entries`, each item's id its number. The caller destroys it (DestroyMenu: its
/// submenus with it).
pub fn build(entries: &[Entry]) -> Result<HMENU> {
    unsafe {
        let menu = CreatePopupMenu()?;
        if let Err(e) = fill(menu, entries) {
            let _ = DestroyMenu(menu);
            return Err(e);
        }
        Ok(menu)
    }
}

unsafe fn fill(menu: HMENU, entries: &[Entry]) -> Result<()> {
    for e in entries {
        match e {
            Entry::Separator => AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null())?,
            Entry::Item { label, number, grayed, checked } => {
                let mut flags = MF_STRING;
                if *grayed {
                    flags |= MF_GRAYED;
                }
                if *checked {
                    flags |= MF_CHECKED;
                }
                let text = wide(label);                 // (a tab: the shortcut, on the right)
                AppendMenuW(menu, flags, *number as usize, PCWSTR(text.as_ptr()))?
            }
            Entry::Submenu { label, entries } => {
                let sub = CreatePopupMenu()?;
                let text = wide(label);
                let added = fill(sub, entries)
                    .and_then(|_| AppendMenuW(menu, MF_STRING | MF_POPUP, sub.0 as usize, PCWSTR(text.as_ptr())));
                if let Err(e) = added {
                    let _ = DestroyMenu(sub);           // (not in the menu: not destroyed with it)
                    return Err(e);
                }
            }
        }
    }
    Ok(())
}

/// The menu `text` (gfx.showmenu's) shown at x, y in the editor's window (client pixels), until an item is
/// picked or the menu is closed: the item's number, 0 for none
pub fn show(x: i32, y: i32, text: &str) -> i32 {
    let Some(hwnd) = crate::editor_window::open_hwnd() else { return 0 };
    let entries = popup::parse(text);
    if entries.is_empty() {
        return 0;
    }
    let Ok(menu) = build(&entries) else { return 0 };
    unsafe {
        let mut p = POINT { x, y };
        let _ = ClientToScreen(hwnd, &mut p);
        // (no WM_COMMAND to the window: the number comes back here, as gfx.showmenu's does)
        let picked = TrackPopupMenu(menu, TPM_NONOTIFY | TPM_RETURNCMD, p.x, p.y, 0, hwnd, None);
        let _ = DestroyMenu(menu);
        picked.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// what the menu holds at `pos`: its text, its id (-1 a submenu), its state's flags (an item's)
    unsafe fn at(menu: HMENU, pos: u32) -> (String, i32, u32) {
        let mut buf = [0u16; 128];
        let n = GetMenuStringW(menu, pos, Some(&mut buf), MF_BYPOSITION) as usize;
        let state = GetMenuState(menu, pos, MF_BYPOSITION);
        (String::from_utf16_lossy(&buf[..n]), GetMenuItemID(menu, pos as i32) as i32, state & 0xFFFF)
    }

    #[test]
    fn the_menu_built_as_gfx_showmenu_numbers_it() {
        let text = "first||!second|>sub|#in sub|<last in sub|Hide\tCtrl+Shift+H";
        unsafe {
            let menu = build(&popup::parse(text)).unwrap();
            assert_eq!(GetMenuItemCount(menu), 5);
            assert_eq!(at(menu, 0), ("first".into(), 1, MF_STRING.0));
            assert!(at(menu, 1).2 & MF_SEPARATOR.0 != 0);
            assert_eq!(at(menu, 2), ("second".into(), 2, MF_CHECKED.0));
            let (label, id, _) = at(menu, 3);
            assert_eq!((label.as_str(), id), ("sub", -1));
            let sub = GetSubMenu(menu, 3);
            assert_eq!(GetMenuItemCount(sub), 2);
            assert_eq!(at(sub, 0), ("in sub".into(), 3, MF_GRAYED.0));
            assert_eq!(at(sub, 1), ("last in sub".into(), 4, MF_STRING.0));
            assert_eq!(at(menu, 4), ("Hide\tCtrl+Shift+H".into(), 5, MF_STRING.0));
            DestroyMenu(menu).unwrap();
        }
    }

    #[test]
    fn no_window_no_menu() {
        assert_eq!(show(10, 10, "a|b"), 0);
    }
}
