//! REAPER's extension on Windows (reaper_score_view.dll): the editor's window and its drawing (windows/score_win),
//! the core's ScoreCore_* API, video export's encoder (score_win's video.rs), and REAPER put under the editor
//! (reaper_host). The editor's action is the installed script's (scripts/ScoreEditor/Score Editor.lua).

#[cfg(windows)]
mod plugin {
    use std::ffi::{c_char, c_int, c_void};

    use windows::Win32::Foundation::HINSTANCE;

    const REAPER_PLUGIN_VERSION: c_int = 0x20E;

    #[repr(C)]
    pub struct ReaperPluginInfo {
        caller_version: c_int,
        hwnd_main: *mut c_void,
        register: Option<unsafe extern "C" fn(name: *const c_char, info: *mut c_void) -> c_int>,
        get_func: Option<unsafe extern "C" fn(name: *const c_char) -> *mut c_void>,
    }

    #[no_mangle]
    pub unsafe extern "C" fn ReaperPluginEntry(hinst: HINSTANCE, rec: *mut ReaperPluginInfo) -> c_int {
        if rec.is_null() {
            score_win::stop();       // (unloading)
            return 0;
        }
        let rec = &*rec;
        if rec.caller_version != REAPER_PLUGIN_VERSION {
            return 0;
        }
        let (Some(register), Some(get)) = (rec.register, rec.get_func) else { return 0 };
        score_win::start(hinst, get, register, rec.hwnd_main);
        // (REAPER's functions for the core's code that reaches the DAW: score_host)
        reaper_host::install(get);
        reaper_host::update::version(env!("CARGO_PKG_VERSION"));
        // (its button on the main toolbar, Ravel's icon: an older one, the words Score Editor, gets it in its place)
        reaper_host::toolbar::install(get, register);
        score_win::register(register);
        // (video export's encoder, for the editor alone; REAPER's render gives the video its sound)
        score_win::video::register(register);
        1
    }
}
