//! The system clipboard's text, for the Score Editor's dialogs in the view (Ctrl+C, X and V in a
//! field: score_core's field.rs decides what they do, the Lua asks here for the clipboard): HOSTS.md
//! phase 5 step 1. Windows' CF_UNICODETEXT, owned by REAPER's main window (SetClipboardData needs an
//! owner). macOS later (score_mac).

use std::sync::atomic::{AtomicIsize, Ordering};

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable,
                                           OpenClipboard, SetClipboardData};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

const CF_UNICODETEXT: u32 = 13;
static OWNER: AtomicIsize = AtomicIsize::new(0);

/// the window that owns what is put on the clipboard (REAPER's main window, given at the start)
pub fn set_owner(hwnd: *mut core::ffi::c_void) {
    OWNER.store(hwnd as isize, Ordering::Relaxed)
}

/// the clipboard opened (another program may hold it a moment: tried a few times)
fn open() -> bool {
    let owner = HWND(OWNER.load(Ordering::Relaxed) as *mut core::ffi::c_void);
    for _ in 0..5 {
        if unsafe { OpenClipboard(owner) }.is_ok() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    false
}

/// The clipboard's text, None when it has none (or can't be opened)
pub fn get() -> Option<String> {
    unsafe {
        IsClipboardFormatAvailable(CF_UNICODETEXT).ok()?;
        if !open() {
            return None;
        }
        let text = (|| {
            let g = HGLOBAL(GetClipboardData(CF_UNICODETEXT).ok()?.0);
            let p = GlobalLock(g) as *const u16;
            if p.is_null() {
                return None;
            }
            let mut n = 0;
            while *p.add(n) != 0 {
                n += 1;
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
            let _ = GlobalUnlock(g);
            Some(s)
        })();
        let _ = CloseClipboard();
        text
    }
}

/// The clipboard's text set: whether it was
pub fn set(text: &str) -> bool {
    let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    unsafe {
        if !open() {
            return false;
        }
        let done = (|| {
            EmptyClipboard().ok()?;
            let g = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2).ok()?;
            let p = GlobalLock(g) as *mut u16;
            if p.is_null() {
                let _ = GlobalFree(g);
                return None;
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
            let _ = GlobalUnlock(g);
            if SetClipboardData(CF_UNICODETEXT, HANDLE(g.0)).is_err() {
                let _ = GlobalFree(g);          // (still ours: the clipboard didn't take it)
                return None;
            }
            Some(())
        })()
        .is_some();
        let _ = CloseClipboard();
        done
    }
}

#[cfg(test)]
mod tests {
    // (the system clipboard: another program may change it meanwhile, so one round trip, its text put
    // back. Ignored: it replaces what the user has copied, an image or a file lost; cargo test --
    // --ignored to run it)
    #[test]
    #[ignore]
    fn a_round_trip() {
        let before = super::get();
        assert!(super::set("7/8 é€乐"));
        assert_eq!(super::get().as_deref(), Some("7/8 é€乐"));
        if let Some(b) = before {
            super::set(&b);
        }
    }
}
