//! The Rust of REAPER's extension on macOS (hosts/reaper/extension has its Objective-C): the editor's window and
//! drawing (score_mac's functions, kept by naming it), and REAPER put under the editor.
extern crate score_mac;

/// REAPER's functions for the core's code that reaches the DAW, from the entry point's `rec->GetFunc`, before the
/// core is registered
///
/// # Safety
/// `get` must be REAPER's GetFunc.
#[no_mangle]
pub unsafe extern "C" fn reaper_mac_set_host(get: Option<reaper_host::GetFunc>) {
    if let Some(get) = get { reaper_host::install(get) }
    reaper_host::update::version(env!("CARGO_PKG_VERSION"));
}
