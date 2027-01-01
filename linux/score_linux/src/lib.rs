//! The editor's window and drawing on Linux, for any host: REAPER's extension (hosts/reaper/reaper_linux, its
//! window one of SWELL's) and Ravel's own app (hosts/app, its window GTK's). Drawn in software (tiny-skia, the
//! fonts read with ttf-parser: paint.rs, fonts.rs), as macOS draws with CoreGraphics and Windows with Direct2D;
//! the view and its scroll and zoom (view.rs), the window's mouse and keys (window.rs), the export's PNG pages
//! (export.rs), the ScoreView_* and ScoreEditor_Export* functions the editor finds by name (api.rs). Nothing here
//! is Linux's own: it's built and tested on any system.

pub mod api;
pub mod export;
pub mod fonts;
pub mod paint;
pub mod view;
pub mod window;

pub use api::{apis, install_core, register, Api};
pub use window::{install, Info, Shell};
