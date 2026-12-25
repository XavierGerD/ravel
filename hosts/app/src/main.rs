//! Ravel's app on Windows and Linux (src/win, src/linux). On macOS the app is appkit/'s, built by build_mac.sh: this
//! does nothing there.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(any(windows, target_os = "linux"))]
fn main() { ravel_app::run() }

#[cfg(not(any(windows, target_os = "linux")))]
fn main() { eprintln!("Ravel's app on macOS is hosts/app/build_mac.sh's") }
