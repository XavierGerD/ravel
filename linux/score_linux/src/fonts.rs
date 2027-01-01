//! The fonts, as the view draws and measures them: the editor's own (the music's, Leland and Leland Text, and the
//! icons', inside the binary: nothing installed for them), else the system's by name (fontdb). Windows' faces most
//! systems here lack (Arial, Times New Roman) are drawn with the ones made to their measure (Liberation, Arimo,
//! Tinos...), else a sans-serif: a text is never left out. Sized as REAPER's gfx sizes them on Windows (GDI): a
//! text's size is its cell (the font's Windows ascent plus descent), its top the cell's.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use fontdb::{Database, Family, Query, Stretch, Style, Weight};
use tiny_skia::{Path, PathBuilder};

static OWN: [&[u8]; 7] = [score_core::export::LELAND, score_core::export::LELAND_TEXT, include_bytes!("../../../assets/fonts/lucide.ttf"),
                          score_core::export::EDWIN[0], score_core::export::EDWIN[1], score_core::export::EDWIN[2], score_core::export::EDWIN[3]];

/// A face: its data (kept for good: few are ever loaded), its metrics in ems, its glyphs' outlines (font units, y
/// up) as they're drawn
pub struct Font {
    face: ttf_parser::Face<'static>,
    upem: f32,
    /// the cell (ascent plus descent) and the ascent, in ems
    pub cell: f32,
    pub ascent: f32,
    outlines: RefCell<HashMap<u16, Option<Rc<Path>>>>,
}

impl Font {
    fn new(data: &'static [u8], index: u32) -> Option<Font> {
        let face = ttf_parser::Face::parse(data, index).ok()?;
        let upem = face.units_per_em() as f32;
        let (asc, desc) = face.tables().os2.map(|t| (t.windows_ascender() as f32, t.windows_descender().unsigned_abs() as f32))
            .filter(|(a, d)| a + d > 0.0)
            .unwrap_or((face.ascender() as f32, -(face.descender() as f32)));
        let cell = ((asc + desc) / upem).max(0.1);
        Some(Font { face, upem, cell, ascent: asc / upem, outlines: RefCell::default() })
    }
    /// a text's glyphs: each one's id and its advance (ems); one a character
    pub fn glyphs(&self, s: &str) -> Vec<(u16, f32)> {
        s.chars().map(|c| {
            let g = self.face.glyph_index(c).map_or(0, |g| g.0);
            (g, self.face.glyph_hor_advance(ttf_parser::GlyphId(g)).unwrap_or(0) as f32 / self.upem)
        }).collect()
    }
    /// a text's width, in ems
    pub fn width(&self, s: &str) -> f32 { self.glyphs(s).iter().map(|g| g.1).sum() }
    /// a glyph's outline, in ems (y up); None: it has none (a space)
    pub fn outline(&self, g: u16) -> Option<Rc<Path>> {
        self.outlines.borrow_mut().entry(g).or_insert_with(|| {
            let mut b = Outline(PathBuilder::new(), 1.0 / self.upem);
            self.face.outline_glyph(ttf_parser::GlyphId(g), &mut b)?;
            b.0.finish().map(Rc::new)
        }).clone()
    }
}

struct Outline(PathBuilder, f32);
impl ttf_parser::OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) { self.0.move_to(x * self.1, y * self.1) }
    fn line_to(&mut self, x: f32, y: f32) { self.0.line_to(x * self.1, y * self.1) }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) { let k = self.1; self.0.quad_to(x1 * k, y1 * k, x * k, y * k) }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let k = self.1;
        self.0.cubic_to(x1 * k, y1 * k, x2 * k, y2 * k, x * k, y * k)
    }
    fn close(&mut self) { self.0.close() }
}

/// the faces drawn for one asked for, in turn: itself, then those made to its measure
fn standing_in(face: &str) -> (&'static [&'static str], Family<'static>) {
    match face.to_ascii_lowercase().as_str() {
        "arial" | "helvetica" | "segoe ui" | "calibri" | "verdana" | "tahoma" =>
            (&["Liberation Sans", "Arimo", "Helvetica", "Nimbus Sans", "Nimbus Sans L", "DejaVu Sans", "FreeSans", "Noto Sans", "Cantarell"], Family::SansSerif),
        "times new roman" | "times" | "georgia" | "cambria" =>
            (&["Liberation Serif", "Tinos", "Times", "Nimbus Roman", "Nimbus Roman No9 L", "DejaVu Serif", "FreeSerif", "Noto Serif"], Family::Serif),
        "courier new" | "courier" | "consolas" =>
            (&["Liberation Mono", "Cousine", "Nimbus Mono PS", "DejaVu Sans Mono", "FreeMono", "Noto Sans Mono"], Family::Monospace),
        _ => (&[], Family::SansSerif),
    }
}

/// The faces found, by name, bold, italic
pub struct Fonts {
    db: Database,
    system: bool,
    faces: HashMap<(String, bool, bool), Option<Rc<Font>>>,
    data: HashMap<fontdb::ID, &'static [u8]>,
}

impl Fonts {
    /// the own fonts, and the system's (`system`: the tests go without theirs)
    pub fn new(system: bool) -> Fonts {
        let mut db = Database::new();
        for f in OWN { db.load_font_data(f.to_vec()) }
        Fonts { db, system, faces: HashMap::new(), data: HashMap::new() }
    }
    /// the own fonts and these (a font file's data each), none of the system's: drawn the same on any system
    pub fn only(extra: &[&[u8]]) -> Fonts {
        let mut f = Fonts::new(false);
        for d in extra { f.db.load_font_data(d.to_vec()) }
        f
    }
    fn load_system(&mut self) {
        if std::mem::take(&mut self.system) {
            self.db.load_system_fonts();
            for (f, names) in [(Family::SansSerif, ["Liberation Sans", "DejaVu Sans", "Noto Sans"]), (Family::Serif, ["Liberation Serif", "DejaVu Serif", "Noto Serif"])] {
                if let Some(n) = names.iter().find(|n| self.db.faces().any(|i| i.families.iter().any(|(x, _)| x == *n))) {
                    match f { Family::Serif => self.db.set_serif_family(*n), _ => self.db.set_sans_serif_family(*n) }
                }
            }
        }
    }
    /// the face drawn for `face` (`_` for spaces, as the drawing lists name them); None: there's no font at all
    pub fn get(&mut self, face: &str, bold: bool, italic: bool) -> Option<Rc<Font>> {
        let key = (face.replace('_', " "), bold, italic);
        if let Some(f) = self.faces.get(&key) { return f.clone() }
        let own = self.find(&key.0, bold, italic, false);
        let font = own.or_else(|| { self.load_system(); self.find(&key.0, bold, italic, true) });
        self.faces.insert(key, font.clone());
        font
    }
    fn find(&mut self, face: &str, bold: bool, italic: bool, stand_in: bool) -> Option<Rc<Font>> {
        let (others, generic) = standing_in(face);
        let mut families = vec![Family::Name(face)];
        if stand_in {
            families.extend(others.iter().map(|n| Family::Name(n)));
            families.push(generic);
        }
        let q = Query { families: &families, weight: if bold { Weight::BOLD } else { Weight::NORMAL }, stretch: Stretch::Normal,
                        style: if italic { Style::Italic } else { Style::Normal } };
        let id = self.db.query(&q)?;
        let index = self.db.face(id)?.index;
        let data = match self.data.get(&id) {
            Some(d) => *d,
            None => {
                let d: &'static [u8] = Box::leak(self.db.with_face_data(id, |d, _| d.to_vec())?.into_boxed_slice());
                self.data.insert(id, d);
                d
            }
        };
        Font::new(data, index).map(Rc::new)
    }
    /// a text's width as drawn (`px`: its cell's size, as the "T" op's), in px's units
    pub fn measure(&mut self, face: &str, px: f64, bold: bool, italic: bool, s: &str) -> Option<f64> {
        let f = self.get(face, bold, italic)?;
        Some(f.width(s) as f64 * px / f.cell as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_own_fonts_measured() {
        let mut f = Fonts::new(false);
        let leland = f.get("Leland", false, false).expect("Leland is inside");
        assert!(leland.outline(leland.glyphs("\u{E050}")[0].0).is_some(), "the G clef has an outline");
        assert!(f.get("Leland_Text", false, false).is_some() && f.get("lucide", false, false).is_some());
        let w = f.measure("Leland Text", 20.0, false, false, "ff").unwrap();
        assert!(w > 5.0 && w < 40.0, "{w}");
        assert_eq!(f.measure("Leland Text", 20.0, false, false, ""), Some(0.0));
        assert!(f.get("Arial", false, false).is_none(), "no system's fonts: none stands in");
    }
}
