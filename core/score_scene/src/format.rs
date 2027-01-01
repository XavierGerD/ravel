//! What the Score Editor sends to draw (the core's drawing lists, the scene, the overlays),
//! as text, one item per line, in the page's unit (mm from the Score Editor; y down).
//!
//! A drawing: `C r g b a` colour, `R x y w h` filled rectangle, `L x1 y1 x2 y2 width` line, `G n x1 y1 ...`
//! filled polygon, `T face size bold italic x y hex` text (its cell's top at y, size: ascent + descent),
//! `E face em bold italic x y hex` a music font's glyphs (their baseline at y), `K x y w h` clip, `U` clip
//! off. In a face, spaces are `_`; the string is UTF-8 as hex.
//!
//! The scene: `G count page_w page_h gap pad space sp_min sp_max` (gap and pad: the view's pixels; space: mm
//! per staff space; sp, the zoom: pixels per staff space), `B r g b` the ground, `W r g b` the paper, `S r g b
//! a` the pages' shadow, `P page` then that page's own drawing, `I page x y id` a line placed on a page.
//!
//! The overlays: `P page` then drawing on that page, `W` then drawing in the window's pixels.
//!
//! The export's list (PDF, PNG and video): `P w h` (the page's size in points) then that page's drawing, in points.

/// One drawing operation (the colour applies to what follows it).
#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Color([f32; 4]),
    Rect { x: f32, y: f32, w: f32, h: f32 },
    Line { x1: f32, y1: f32, x2: f32, y2: f32, w: f32 },
    Poly(Vec<(f32, f32)>),
    /// `size`: the font's ascent plus descent (as REAPER's gfx sizes fonts), `y`: the text's cell top
    Text { face: String, size: f32, bold: bool, italic: bool, x: f32, y: f32, s: String },
    /// a music font's glyph(s): `em`, the font's em size; `y`, the baseline
    Glyph { face: String, em: f32, bold: bool, italic: bool, x: f32, y: f32, s: String },
    Clip { x: f32, y: f32, w: f32, h: f32 },
    Unclip,
}

/// The extent of a drawing list (min x, min y, max x, max y), or None when it draws nothing.
pub fn bounds(ops: &[Op]) -> Option<[f32; 4]> {
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    let mut any = false;
    let mut grow = |x: f32, y: f32| {
        b[0] = b[0].min(x);
        b[1] = b[1].min(y);
        b[2] = b[2].max(x);
        b[3] = b[3].max(y);
        any = true;
    };
    for op in ops {
        match op {
            Op::Rect { x, y, w, h } => {
                grow(*x, *y);
                grow(x + w, y + h);
            }
            Op::Line { x1, y1, x2, y2, w } => {
                grow(x1.min(*x2) - w, y1.min(*y2) - w);
                grow(x1.max(*x2) + w, y1.max(*y2) + w);
            }
            Op::Poly(pts) => pts.iter().for_each(|&(x, y)| grow(x, y)),
            // (a text: its cell, as wide as it could be: a glyph is at most about 2 ems wide)
            Op::Text { size, x, y, s, .. } => {
                grow(*x, *y);
                grow(x + size * 2.0 * s.chars().count().max(1) as f32, y + size);
            }
            // (a music glyph: a clef reaches 1.25 em above its baseline, 0.65 below)
            Op::Glyph { em, x, y, s, .. } => {
                grow(x - em * 0.25, y - em * 2.0);
                grow(x + em * 1.5 * s.chars().count().max(1) as f32, y + em * 1.5);
            }
            _ => {}
        }
    }
    any.then_some(b)
}

fn nums<'a>(it: impl Iterator<Item = &'a str>) -> Vec<f32> {
    it.filter_map(|v| v.parse::<f32>().ok()).collect()
}

fn unhex(s: &str) -> String {
    let bytes: Vec<u8> = (0..s.len() / 2).filter_map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()).collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// One line of a drawing list (C, R, L, G, T, E, K, U), or None when it isn't one.
pub fn parse_op(line: &str) -> Option<Op> {
    let mut it = line.split_ascii_whitespace();
    let tag = it.next()?;
    Some(match tag {
        "C" => {
            let v = nums(it);
            Op::Color([*v.first()?, *v.get(1)?, *v.get(2)?, *v.get(3).unwrap_or(&1.0)])
        }
        "R" => {
            let v = nums(it);
            Op::Rect { x: *v.first()?, y: *v.get(1)?, w: *v.get(2)?, h: *v.get(3)? }
        }
        "L" => {
            let v = nums(it);
            Op::Line { x1: *v.first()?, y1: *v.get(1)?, x2: *v.get(2)?, y2: *v.get(3)?, w: *v.get(4).unwrap_or(&0.1) }
        }
        "G" => {
            let v = nums(it);
            let n = (*v.first()? as usize).min((v.len() - 1) / 2);
            Op::Poly((0..n).map(|i| (v[1 + 2 * i], v[2 + 2 * i])).collect())
        }
        "T" | "E" => {
            let face = it.next()?.replace('_', " ");
            let size = it.next()?.parse().ok()?;
            let bold = it.next()? == "1";
            let italic = it.next()? == "1";
            let x = it.next()?.parse().ok()?;
            let y = it.next()?.parse().ok()?;
            let s = unhex(it.next().unwrap_or(""));
            if tag == "E" {
                Op::Glyph { face, em: size, bold, italic, x, y, s }
            } else {
                Op::Text { face, size, bold, italic, x, y, s }
            }
        }
        "K" => {
            let v = nums(it);
            Op::Clip { x: *v.first()?, y: *v.get(1)?, w: *v.get(2)?, h: *v.get(3)? }
        }
        "U" => Op::Unclip,
        _ => return None,
    })
}

/// A whole drawing list.
pub fn parse_ops(text: &str) -> Vec<Op> {
    text.lines().filter_map(parse_op).collect()
}

/// A page of the export's drawing list: its size (points) and its drawing.
#[derive(Clone, Debug, PartialEq)]
pub struct ListPage { pub w: f32, pub h: f32, pub ops: Vec<Op> }

/// The export's drawing list read (score_core's export.rs list): each page after its `P w h` (points). Its music
/// text ("T Leland ...", a glyph written as text: export.rs's glyphs_as_text) is put back on its baseline at its
/// em, by the metrics it was written with (`metrics`: a face's ascent and descent per em, export.rs's), as macOS's
/// CoreText draws it
pub fn parse_list(text: &str, metrics: impl Fn(&str) -> (f64, f64)) -> Vec<ListPage> {
    let mut out: Vec<ListPage> = vec![];
    for line in text.lines() {
        if let Some(size) = line.strip_prefix("P ") {
            let v = nums(size.split_ascii_whitespace());
            out.push(ListPage { w: v.first().copied().unwrap_or(0.0), h: v.get(1).copied().unwrap_or(0.0), ops: vec![] });
            continue
        }
        let (Some(page), Some(op)) = (out.last_mut(), parse_op(line)) else { continue };
        page.ops.push(match op {
            Op::Text { face, size, bold, italic, x, y, s } if face == "Leland" || face == "Leland Text" => {
                let (a, d) = metrics(&face);
                let em = size as f64 / (a + d);
                Op::Glyph { face, em: em as f32, bold, italic, x, y: (y as f64 + em * a) as f32, s }
            }
            op => op,
        });
    }
    out
}

/// A line of music placed on a page (its drawing kept by id).
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub page: usize,
    pub x: f32,
    pub y: f32,
    pub id: i32,
}

/// The pages: how many, their size, how they're set out (the page view's rules), what's on them.
#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub count: usize,
    pub page_w: f32,
    pub page_h: f32,
    /// between pages, around them (view pixels)
    pub gap: f32,
    pub pad: f32,
    /// page units (mm) per staff space (the zoom, sp, is pixels per staff space)
    pub space: f32,
    pub sp_min: f32,
    pub sp_max: f32,
    pub ground: [f32; 4],
    pub paper: [f32; 4],
    pub shadow: [f32; 4],
    /// each page's own drawing (page number, title...), by page (0-based)
    pub decor: Vec<Vec<Op>>,
    pub lines: Vec<Placed>,
}

impl Default for Scene {
    fn default() -> Self {
        Scene {
            count: 0,
            page_w: 595.0,
            page_h: 842.0,
            gap: 24.0,
            pad: 20.0,
            space: 5.0,
            sp_min: 1.5,
            sp_max: 30.0,
            ground: [0.2, 0.2, 0.2, 1.0],
            paper: [1.0, 1.0, 1.0, 1.0],
            shadow: [0.0, 0.0, 0.0, 0.35],
            decor: Vec::new(),
            lines: Vec::new(),
        }
    }
}

fn rgba(v: &[f32], a: f32) -> Option<[f32; 4]> {
    Some([*v.first()?, *v.get(1)?, *v.get(2)?, *v.get(3).unwrap_or(&a)])
}

pub fn parse_scene(text: &str) -> Scene {
    let mut sc = Scene::default();
    let mut page: Option<usize> = None;
    for line in text.lines() {
        let mut it = line.split_ascii_whitespace();
        match it.next() {
            Some("G") => {
                let v = nums(it);
                if v.len() >= 8 {
                    sc.count = v[0] as usize;
                    sc.page_w = v[1];
                    sc.page_h = v[2];
                    sc.gap = v[3];
                    sc.pad = v[4];
                    sc.space = v[5];
                    sc.sp_min = v[6];
                    sc.sp_max = v[7];
                    sc.decor = vec![Vec::new(); sc.count];
                }
                page = None;
            }
            Some("B") => sc.ground = rgba(&nums(it), 1.0).unwrap_or(sc.ground),
            Some("W") => sc.paper = rgba(&nums(it), 1.0).unwrap_or(sc.paper),
            Some("S") => sc.shadow = rgba(&nums(it), 0.35).unwrap_or(sc.shadow),
            Some("P") => page = nums(it).first().map(|&p| (p as usize).saturating_sub(1)),
            Some("I") => {
                let v = nums(it);
                if v.len() >= 4 {
                    sc.lines.push(Placed { page: (v[0] as usize).saturating_sub(1), x: v[1], y: v[2], id: v[3] as i32 });
                }
                page = None;
            }
            _ => {
                if let (Some(p), Some(op)) = (page, parse_op(line)) {
                    if let Some(d) = sc.decor.get_mut(p) {
                        d.push(op);
                    }
                }
            }
        }
    }
    sc
}

/// What's drawn over the score: on pages (P n: page units); then (W) in the window's pixels, over
/// everything: what the window shows around the score and over it (the toolbar, the palette, the notices,
/// the dialogs...), clipped to nothing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overlay {
    pub pages: Vec<(usize, Vec<Op>)>,
    pub window: Vec<Op>,
}

pub fn parse_overlay(text: &str) -> Overlay {
    let mut ov = Overlay::default();
    enum At {
        None,
        Page,
        Window,
    }
    let mut at = At::None;
    for line in text.lines() {
        let mut it = line.split_ascii_whitespace();
        match it.next() {
            Some("P") => {
                let p = nums(it).first().map(|&p| (p as usize).saturating_sub(1)).unwrap_or(0);
                ov.pages.push((p, Vec::new()));
                at = At::Page;
            }
            Some("W") => at = At::Window,
            _ => {
                if let Some(op) = parse_op(line) {
                    match at {
                        At::Page => ov.pages.last_mut().unwrap().1.push(op),
                        At::Window => ov.window.push(op),
                        At::None => {}
                    }
                }
            }
        }
    }
    ov
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_exports_list() {
        let metrics = |face: &str| if face == "Leland" { (2.0, 2.0) } else { (0.9, 0.22) };
        let pages = parse_list("P 595.276 841.890\nR 1 2 3 4\nT Leland 40 0 0 10 20 c593\nP 100 200\nT Times_New_Roman 12 1 0 5 6 41\n", metrics);
        assert_eq!(pages.len(), 2);
        assert_eq!((pages[0].w, pages[0].h, pages[1].w, pages[1].h), (595.276, 841.89, 100.0, 200.0));
        assert_eq!(pages[0].ops[0], Op::Rect { x: 1.0, y: 2.0, w: 3.0, h: 4.0 });
        // (music text: a glyph again, its em the size over ascent plus descent, on its baseline: the cell's top plus the ascent)
        assert_eq!(pages[0].ops[1], Op::Glyph { face: "Leland".into(), em: 10.0, bold: false, italic: false, x: 10.0, y: 40.0, s: "\u{153}".into() });
        assert_eq!(pages[1].ops, [Op::Text { face: "Times New Roman".into(), size: 12.0, bold: true, italic: false, x: 5.0, y: 6.0, s: "A".into() }]);
    }

    #[test]
    fn ops() {
        let ops = parse_ops("C 0 0 0 1\nR 1 2 3 4\nL 0 0 10 0 0.5\nG 3 0 0 1 0 1 1\nT Leland 12.5 0 1 3 4 cf80\nK 0 0 5 5\nU\nX junk\nE Leland 8 0 0 2 30 c593\n");
        assert_eq!(ops[0], Op::Color([0.0, 0.0, 0.0, 1.0]));
        assert_eq!(ops[1], Op::Rect { x: 1.0, y: 2.0, w: 3.0, h: 4.0 });
        assert_eq!(ops[2], Op::Line { x1: 0.0, y1: 0.0, x2: 10.0, y2: 0.0, w: 0.5 });
        assert_eq!(ops[3], Op::Poly(vec![(0.0, 0.0), (1.0, 0.0), (1.0, 1.0)]));
        assert_eq!(ops[4], Op::Text { face: "Leland".into(), size: 12.5, bold: false, italic: true, x: 3.0, y: 4.0, s: "\u{3c0}".into() });
        assert_eq!(ops[5], Op::Clip { x: 0.0, y: 0.0, w: 5.0, h: 5.0 });
        assert_eq!(ops[6], Op::Unclip);
        assert_eq!(ops[7], Op::Glyph { face: "Leland".into(), em: 8.0, bold: false, italic: false, x: 2.0, y: 30.0, s: "\u{153}".into() });
        assert_eq!(ops.len(), 8);
        assert_eq!(bounds(&ops[1..2]), Some([1.0, 2.0, 4.0, 6.0]));
        assert_eq!(bounds(&[]), None);
    }

    #[test]
    fn scene_and_overlay() {
        let sc = parse_scene("G 2 595 842 24 20 5.6 1.5 30\nB 0.1 0.1 0.1\nP 2\nC 0 0 0 1\nT Arial 10 0 0 290 820 32\nI 1 56 56 7\nI 2 56 300 8\n");
        assert_eq!(sc.count, 2);
        assert_eq!(sc.space, 5.6);
        assert_eq!(sc.decor[0].len(), 0);
        assert_eq!(sc.decor[1].len(), 2);
        assert_eq!(sc.lines, vec![Placed { page: 0, x: 56.0, y: 56.0, id: 7 }, Placed { page: 1, x: 56.0, y: 300.0, id: 8 }]);
        let ov = parse_overlay("P 1\nC 1 0 0 1\nR 0 0 1 10\nW\nR 5 5 10 10\n");
        assert_eq!(ov.pages.len(), 1);
        assert_eq!(ov.pages[0].0, 0);
        assert_eq!(ov.pages[0].1.len(), 2);
        assert_eq!(ov.window, vec![Op::Rect { x: 5.0, y: 5.0, w: 10.0, h: 10.0 }]);
        let ov = parse_overlay("P 1\nR 0 0 1 10\nW\nC 1 1 1 1\nR 0 0 800 90\nT Arial 14 0 0 8 30 4c61796f7574\n");
        assert_eq!(ov.pages[0].1.len(), 1);
        assert_eq!(ov.window.len(), 3);
        assert_eq!(ov.window[1], Op::Rect { x: 0.0, y: 0.0, w: 800.0, h: 90.0 });
    }
}
