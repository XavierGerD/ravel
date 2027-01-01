//! Drawing lists drawn with Direct2D / DirectWrite: onto a render target (a command list kept for
//! a line, the window's frame, or a bitmap for a test), with whatever transform the target has.

use std::collections::HashMap;
use std::mem::ManuallyDrop;

use windows::core::{Interface, Result, PCWSTR};
use windows::Win32::Foundation::BOOL;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Gdi::*;

use score_scene::format::Op;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// A font as REAPER's gfx makes it on Windows (GDI, its cell height the size asked for): its em
/// and its baseline as parts of that height, from GDI's own metrics; the DirectWrite face that
/// draws it.
pub struct Font {
    pub face: IDWriteFontFace,
    pub upem: f32,
    pub em: f32,
    pub ascent: f32,
}

pub struct Fonts {
    collection: IDWriteFontCollection,
    map: HashMap<(String, bool, bool), Option<Font>>,
}

unsafe fn gdi_ratios(face: &str, bold: bool, italic: bool) -> Option<(f32, f32)> {
    let name = wide(face);
    let font = CreateFontW(
        1000, 0, 0, 0,
        if bold { 700 } else { 400 },
        italic as u32, 0, 0,
        DEFAULT_CHARSET.0 as u32, OUT_DEFAULT_PRECIS.0 as u32, CLIP_DEFAULT_PRECIS.0 as u32, ANTIALIASED_QUALITY.0 as u32,
        0,
        PCWSTR(name.as_ptr()),
    );
    if font.is_invalid() {
        return None;
    }
    let dc = CreateCompatibleDC(None);
    let old = SelectObject(dc, font);
    let mut tm = TEXTMETRICW::default();
    let ok = GetTextMetricsW(dc, &mut tm).as_bool();
    SelectObject(dc, old);
    let _ = DeleteObject(font);
    let _ = DeleteDC(dc);
    if !ok || tm.tmHeight <= 0 {
        return None;
    }
    let h = tm.tmHeight as f32;
    Some(((tm.tmHeight - tm.tmInternalLeading) as f32 / h, tm.tmAscent as f32 / h))
}

/// The editor's own fonts (the music's, Leland and Leland Text, the icons', and the score's text, Edwin's four faces),
/// inside the DLL or the app: nothing needs to be installed for them (one the user has installed is there too, as well)
static OWN: [&[u8]; 7] = [score_core::export::LELAND, score_core::export::LELAND_TEXT, include_bytes!("../../../assets/fonts/lucide.ttf"),
                          score_core::export::EDWIN[0], score_core::export::EDWIN[1], score_core::export::EDWIN[2], score_core::export::EDWIN[3]];

/// the own fonts made GDI's, for this process alone (gdi_ratios reads their metrics through it)
fn own_for_gdi() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        for f in OWN {
            let mut n = 0u32;
            unsafe { AddFontMemResourceEx(f.as_ptr() as *const core::ffi::c_void, f.len() as u32, None, &mut n) };
        }
    });
}

/// the system's fonts and the own ones, in one collection (Windows 10's font sets)
unsafe fn with_own(dwrite: &IDWriteFactory) -> Result<IDWriteFontCollection> {
    let f5: IDWriteFactory5 = dwrite.cast()?;
    let loader = f5.CreateInMemoryFontFileLoader()?;
    f5.RegisterFontFileLoader(&loader)?;
    let builder: IDWriteFontSetBuilder1 = f5.CreateFontSetBuilder()?.cast()?;
    builder.AddFontSet(&f5.GetSystemFontSet()?)?;
    for data in OWN {
        let file = loader.CreateInMemoryFontFileReference(&f5, data.as_ptr() as *const core::ffi::c_void, data.len() as u32, None)?;
        builder.AddFontFile(&file)?;
    }
    let set = builder.CreateFontSet()?;
    f5.CreateFontCollectionFromFontSet(&set)?.cast()
}

impl Fonts {
    pub fn new(dwrite: &IDWriteFactory) -> Result<Fonts> {
        own_for_gdi();
        if let Ok(collection) = unsafe { with_own(dwrite) } {
            return Ok(Fonts { collection, map: HashMap::new() });
        }
        // (before Windows 10: the system's alone, the fonts installed by the REAPER package)
        let mut collection = None;
        unsafe { dwrite.GetSystemFontCollection(&mut collection, false)? };
        Ok(Fonts { collection: collection.unwrap(), map: HashMap::new() })
    }

    pub fn get(&mut self, face: &str, bold: bool, italic: bool) -> Option<&Font> {
        let key = (face.to_string(), bold, italic);
        if !self.map.contains_key(&key) {
            let font = unsafe { self.load(face, bold, italic) };
            self.map.insert(key.clone(), font);
        }
        self.map.get(&key).and_then(|f| f.as_ref())
    }

    unsafe fn load(&self, face: &str, bold: bool, italic: bool) -> Option<Font> {
        let name = wide(face);
        let mut index = 0u32;
        let mut exists = BOOL(0);
        self.collection.FindFamilyName(PCWSTR(name.as_ptr()), &mut index, &mut exists).ok()?;
        if !exists.as_bool() {
            return None;
        }
        let family = self.collection.GetFontFamily(index).ok()?;
        let font = family
            .GetFirstMatchingFont(
                if bold { DWRITE_FONT_WEIGHT_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL },
                DWRITE_FONT_STRETCH_NORMAL,
                if italic { DWRITE_FONT_STYLE_ITALIC } else { DWRITE_FONT_STYLE_NORMAL },
            )
            .ok()?;
        let face_dw = font.CreateFontFace().ok()?;
        let mut m = DWRITE_FONT_METRICS::default();
        face_dw.GetMetrics(&mut m);
        let upem = m.designUnitsPerEm as f32;
        // (GDI's metrics, as REAPER's gfx has them; else DirectWrite's, which are near)
        let (em, ascent) = gdi_ratios(face, bold, italic).unwrap_or_else(|| {
            let cell = (m.ascent as f32 + m.descent as f32) / upem;
            (1.0 / cell, m.ascent as f32 / upem / cell)
        });
        Some(Font { face: face_dw, upem, em, ascent })
    }
}

/// The solid brushes of a render target, by colour (one each: a command list keeps the brush it
/// was drawn with).
#[derive(Default)]
pub struct Brushes {
    map: HashMap<[u32; 4], ID2D1SolidColorBrush>,
}

impl Brushes {
    pub fn get(&mut self, rt: &ID2D1RenderTarget, c: [f32; 4]) -> Result<ID2D1SolidColorBrush> {
        let key = [c[0].to_bits(), c[1].to_bits(), c[2].to_bits(), c[3].to_bits()];
        if let Some(b) = self.map.get(&key) {
            return Ok(b.clone());
        }
        let b = unsafe { rt.CreateSolidColorBrush(&D2D1_COLOR_F { r: c[0], g: c[1], b: c[2], a: c[3] }, None)? };
        self.map.insert(key, b.clone());
        Ok(b)
    }
    pub fn clear(&mut self) {
        self.map.clear();
    }
}

fn pt(x: f32, y: f32) -> D2D_POINT_2F {
    D2D_POINT_2F { x, y }
}

/// A text's width as drawn (`size`: its cell's, as the "T" op's), in the size's units.
pub fn text_width(font: &Font, size: f32, s: &str) -> f32 {
    glyphs(font, s).1.iter().sum::<f32>() * size * font.em
}

/// A text's glyphs: indices and advances (in ems), for a font.
fn glyphs(font: &Font, s: &str) -> (Vec<u16>, Vec<f32>) {
    let cps: Vec<u32> = s.chars().map(|c| c as u32).collect();
    let mut idx = vec![0u16; cps.len()];
    let mut gm = vec![DWRITE_GLYPH_METRICS::default(); cps.len()];
    unsafe {
        let _ = font.face.GetGlyphIndices(cps.as_ptr(), cps.len() as u32, idx.as_mut_ptr());
        let _ = font.face.GetDesignGlyphMetrics(idx.as_ptr(), idx.len() as u32, gm.as_mut_ptr(), false);
    }
    let adv = gm.iter().map(|g| g.advanceWidth as f32 / font.upem).collect();
    (idx, adv)
}

/// Draw `ops` onto `rt` (its transform as it is). Text whose font isn't there is left out.
pub use score_scene::pixel::{keep_in_clip, snap_glyph_y, snap_rect};

/// Draw a drawing list; snap: a line's, recorded for `k` pixels per page unit (see snap_rect).
pub fn draw_ops(rt: &ID2D1RenderTarget, factory: &ID2D1Factory, fonts: &mut Fonts, brushes: &mut Brushes, ops: &[Op], snap: Option<f32>) -> Result<()> {
    // (snapped: the staff and ledger lines, for putting glyphs on their pixels: snap_glyph_y)
    let mut lines: Vec<(f32, f32)> = Vec::new();
    if let Some(k) = snap {
        for op in ops {
            if let Op::Rect { y, w, h, .. } = op {
                if h * k <= 12.0 && *w > 4.0 * h { lines.push((y + h / 2.0, *h)) }
            }
        }
        lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    }
    let mut color = [0.0, 0.0, 0.0, 1.0];
    let mut brush = brushes.get(rt, color)?;
    let mut clips = 0;
    let mut clip_x: Option<(f32, f32)> = None;   // (the clip's x range: rects cut to it, see Rect)
    // (snapped: the clip as recorded and as drawn, snapped rects kept inside it: keep_in_clip)
    type R4 = (f32, f32, f32, f32);
    let mut clip_r: Option<(R4, R4)> = None;
    unsafe {
        for op in ops {
            match op {
                Op::Color(c) => {
                    if *c != color {
                        color = *c;
                        brush = brushes.get(rt, color)?;
                    }
                }
                Op::Rect { x, y, w, h } => {
                    // cut to the clip's width first: a staff line runs the whole score (thousands of
                    // pixels either side, zoomed in), and the graphics card drew such a rect a pixel
                    // short (one row of two), where a short one at its height had both
                    let (x, w) = match clip_x {
                        Some((cx1, cx2)) => {
                            let (x1, x2) = (x.max(cx1), (x + w).min(cx2));
                            if x2 <= x1 { continue }
                            (x1, x2 - x1)
                        }
                        None => (*x, *w),
                    };
                    // (snapped, then kept inside the clip: a line's final barline, flush with its end,
                    // was put wholly past it at some zooms and vanished)
                    let (x, y, w, h) = match snap {
                        Some(k) => {
                            let s = snap_rect(x, *y, w, *h, k, color == [1.0, 1.0, 1.0, 1.0]);
                            match clip_r {
                                Some((c, d)) => keep_in_clip(s, (x, *y, w, *h), c, d, k),
                                None => s,
                            }
                        }
                        None => (x, *y, w, *h),
                    };
                    rt.FillRectangle(&D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h }, &brush);
                }
                Op::Line { x1, y1, x2, y2, w } => rt.DrawLine(pt(*x1, *y1), pt(*x2, *y2), &brush, *w, None),
                Op::Poly(pts) if pts.len() >= 3 => {
                    let geo = factory.CreatePathGeometry()?;
                    let sink = geo.Open()?;
                    sink.SetFillMode(D2D1_FILL_MODE_WINDING);
                    sink.BeginFigure(pt(pts[0].0, pts[0].1), D2D1_FIGURE_BEGIN_FILLED);
                    let rest: Vec<D2D_POINT_2F> = pts[1..].iter().map(|&(x, y)| pt(x, y)).collect();
                    sink.AddLines(&rest);
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    sink.Close()?;
                    rt.FillGeometry(&geo, &brush, None);
                }
                Op::Text { face, bold, italic, x, y, s, .. } | Op::Glyph { face, bold, italic, x, y, s, .. } => {
                    let Some(font) = fonts.get(face, *bold, *italic) else { continue };
                    // (text: its size its cell's, as REAPER's gfx sizes it; a glyph: at its em, on its baseline)
                    let (em, base) = match op {
                        Op::Text { size, .. } => (size * font.em, y + size * font.ascent),
                        Op::Glyph { em, .. } => (*em, *y),
                        _ => unreachable!(),
                    };
                    let (idx, adv) = glyphs(font, s);
                    if idx.is_empty() {
                        continue;
                    }
                    let adv: Vec<f32> = adv.iter().map(|a| a * em).collect();
                    // (snapped: a music glyph on a whole pixel across, on the staff's pixels up and down)
                    let (x, base) = match (op, snap) {
                        (Op::Glyph { .. }, Some(k)) => ((x * k).round() / k, snap_glyph_y(base, em / 4.0, &lines, k)),
                        _ => (*x, base),
                    };
                    let run = DWRITE_GLYPH_RUN {
                        fontFace: ManuallyDrop::new(Some(font.face.clone())),
                        fontEmSize: em,
                        glyphCount: idx.len() as u32,
                        glyphIndices: idx.as_ptr(),
                        glyphAdvances: adv.as_ptr(),
                        glyphOffsets: std::ptr::null(),
                        isSideways: BOOL(0),
                        bidiLevel: 0,
                    };
                    rt.DrawGlyphRun(pt(x, base), &run, &brush, DWRITE_MEASURING_MODE_NATURAL);
                    drop(ManuallyDrop::into_inner(run.fontFace));
                }
                Op::Clip { x, y, w, h } => {
                    clip_x = Some((*x, x + w));
                    let (x, y, w, h) = match snap {
                        Some(k) => {
                            let d = snap_rect(*x, *y, *w, *h, k, true);
                            clip_r = Some(((*x, *y, *w, *h), d));
                            d
                        }
                        None => (*x, *y, *w, *h),
                    };
                    rt.PushAxisAlignedClip(&D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h }, D2D1_ANTIALIAS_MODE_ALIASED);
                    clips += 1;
                }
                Op::Unclip => {
                    if clips > 0 {
                        rt.PopAxisAlignedClip();
                        clips -= 1;
                    }
                    clip_x = None;
                    clip_r = None;
                }
                _ => {}
            }
        }
        for _ in 0..clips {
            rt.PopAxisAlignedClip();
        }
    }
    Ok(())
}

/// The factories everything is made with.
pub struct Factories {
    pub d2d: ID2D1Factory1,
    pub dwrite: IDWriteFactory,
}

impl Factories {
    pub fn new() -> Result<Factories> {
        unsafe {
            let d2d: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, Some(&D2D1_FACTORY_OPTIONS::default()))?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            Ok(Factories { d2d, dwrite })
        }
    }
    pub fn base(&self) -> ID2D1Factory {
        self.d2d.cast().unwrap()
    }
}
