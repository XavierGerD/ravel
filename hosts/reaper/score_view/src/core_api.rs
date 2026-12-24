//! The score's core in the view's DLL: its ScoreCore_* API is score_ffi's (any platform; the C
//! symbols come from there too), given the view's own text measurement (DirectWrite, REAPER's GDI
//! sizes) and the view's window, to send its lines to.

use std::cell::RefCell;

use score_core::render::{Fonts as Measure, MockFonts};
use score_ffi::Platform;
use windows::Win32::Graphics::DirectWrite::*;

use crate::render::{text_width, Font, Fonts};
use crate::window;

pub use score_ffi::apis;

/// text measured as the view draws it (DirectWrite, REAPER's GDI sizes)
struct ViewFonts(RefCell<Option<Fonts>>);
impl ViewFonts {
    /// the face's font, f(it) (None: not installed)
    fn font<T>(&self, face: &str, bold: bool, italic: bool, f: impl FnOnce(&Font) -> T) -> Option<T> {
        let mut fonts = self.0.borrow_mut();
        if fonts.is_none() {
            *fonts = unsafe { DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED) }.ok().and_then(|d| Fonts::new(&d).ok());
        }
        fonts.as_mut().and_then(|x| x.get(face, bold, italic)).map(f)
    }
}
impl Measure for ViewFonts {
    fn measure(&self, face: &str, px: f64, bold: bool, italic: bool, s: &str) -> (f64, f64) {
        self.font(face, bold, italic, |f| (text_width(f, px as f32, s) as f64, px)).unwrap_or_else(|| MockFonts.measure(face, px, bold, italic, s))
    }
    fn has(&self, face: &str) -> bool { self.font(face, false, false, |_| ()).is_some() }
}

fn view_fonts() -> Option<Box<dyn Measure>> { Some(Box::new(ViewFonts(RefCell::new(None)))) }
fn set_line(id: i32, text: &str) { window::set_line(id, text) }

/// the core given the view's text and window (before REAPER is handed the API)
pub fn install() {
    score_ffi::install(Platform { fonts: view_fonts, view_ready: window::ready, has_line: window::has_line, set_line });
}
