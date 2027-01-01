//! Drawing lists drawn in software (tiny-skia), as score_win's render.rs draws them with Direct2D and score_mac.m
//! with CoreGraphics: onto a pixmap, through a transform (page units to pixels), within the clips the list sets.

use score_scene::format::Op;
use score_scene::pixel;
use tiny_skia::{FillRule, LineCap, Mask, Paint, PathBuilder, PixmapMut, Rect, Stroke, Transform};

use crate::fonts::Fonts;

/// a colour (0 to 1) as tiny-skia paints it
pub fn paint(c: [f32; 4]) -> Paint<'static> {
    let mut p = Paint::default();
    let f = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    p.set_color(tiny_skia::Color::from_rgba(f(c[0]), f(c[1]), f(c[2]), f(c[3])).unwrap_or(tiny_skia::Color::BLACK));
    p.anti_alias = true;
    p
}

/// a rectangle filled (nothing when it's empty or not a number)
pub fn fill_rect(px: &mut PixmapMut, x: f32, y: f32, w: f32, h: f32, c: [f32; 4], t: Transform, mask: Option<&Mask>) {
    if let Some(r) = Rect::from_xywh(x, y, w, h) { px.fill_rect(r, &paint(c), t, mask) }
}

/// the clips a list sets, one within the other
struct Clips { stack: Vec<Option<Mask>> }
impl Clips {
    fn now(&self) -> Option<&Mask> { self.stack.last().and_then(|m| m.as_ref()) }
}

/// a clip's rectangle in pixels, its edges moved in to whole ones: each pixel wholly in or out (as score_win's clips,
/// Direct2D's aliased ones). What's drawn over what it cuts (the paper over the staff lines before a line's start, at
/// its edge) then covers all of it there; cut in part, a pixel kept some of the line and got only as much paper, a
/// grey dot each staff line. None: a transform that turns it, or no whole pixel in it
fn whole_pixels(t: Transform, x: f32, y: f32, w: f32, h: f32) -> Option<Rect> {
    if t.kx != 0.0 || t.ky != 0.0 { return None }
    let (x1, x2) = (t.tx + x * t.sx, t.tx + (x + w) * t.sx);
    let (y1, y2) = (t.ty + y * t.sy, t.ty + (y + h) * t.sy);
    // (an edge a hair off a pixel's is on it)
    const HAIR: f32 = 0.001;
    Rect::from_ltrb((x1.min(x2) - HAIR).ceil(), (y1.min(y2) - HAIR).ceil(), (x1.max(x2) + HAIR).floor(), (y1.max(y2) + HAIR).floor())
}

/// Draw `ops` (`t`: page units to pixels; `mask`: what of the pixmap can be drawn). Snap: a line's, drawn at `k`
/// pixels a page unit, its rectangles and glyphs put on whole pixels (score_scene's pixel.rs)
pub fn draw_ops(px: &mut PixmapMut, fonts: &mut Fonts, ops: &[Op], t: Transform, mask: Option<&Mask>, snap: Option<f32>) {
    // (snapped: the staff and ledger lines, for putting glyphs on their pixels: snap_glyph_y)
    let mut staff: Vec<(f32, f32)> = Vec::new();
    if snap.is_some() {
        for op in ops {
            if let Op::Rect { y, w, h, .. } = op {
                if *w > 4.0 * *h && *h < 0.5 { staff.push((y + h / 2.0, *h)) }
            }
        }
        staff.sort_by(|a, b| a.0.total_cmp(&b.0));
    }
    let (w, h) = (px.width(), px.height());
    let mut clips = Clips { stack: vec![mask.cloned()] };
    let mut color = [0.0, 0.0, 0.0, 1.0];
    for op in ops {
        match op {
            Op::Color(c) => color = *c,
            Op::Rect { x, y, w, h } => {
                let (x, y, w, h) = snap.map_or((*x, *y, *w, *h), |k| pixel::snap_rect(*x, *y, *w, *h, k, color[0] > 0.9 && color[1] > 0.9 && color[2] > 0.9));
                fill_rect(px, x, y, w, h, color, t, clips.now());
            }
            Op::Line { x1, y1, x2, y2, w } => {
                let mut b = PathBuilder::new();
                b.move_to(*x1, *y1);
                b.line_to(*x2, *y2);
                if let Some(path) = b.finish() {
                    let s = Stroke { width: w.max(0.0), line_cap: LineCap::Butt, ..Stroke::default() };
                    px.stroke_path(&path, &paint(color), &s, t, clips.now());
                }
            }
            Op::Poly(pts) => {
                let mut b = PathBuilder::new();
                for (i, &(x, y)) in pts.iter().enumerate() { if i == 0 { b.move_to(x, y) } else { b.line_to(x, y) } }
                b.close();
                if let Some(path) = b.finish() { px.fill_path(&path, &paint(color), FillRule::Winding, t, clips.now()) }
            }
            Op::Text { face, size, bold, italic, x, y, s } | Op::Glyph { face, em: size, bold, italic, x, y, s } => {
                let glyph = matches!(op, Op::Glyph { .. });
                let Some(font) = fonts.get(face, *bold, *italic) else { continue };
                // (a text's size is its cell's: its em, its baseline under the cell's top)
                let (em, mut x, y) = if glyph {
                    let y = snap.map_or(*y, |k| pixel::snap_glyph_y(*y, *size / 4.0, &staff, k));
                    (*size, snap.map_or(*x, |k| (*x * k).round() / k), y)
                } else {
                    (*size / font.cell, *x, *y + *size * font.ascent / font.cell)
                };
                let p = paint(color);
                for (g, advance) in font.glyphs(s) {
                    if let Some(path) = font.outline(g) {
                        let at = t.pre_translate(x, y).pre_scale(em, -em);
                        px.fill_path(&path, &p, FillRule::Winding, at, clips.now());
                    }
                    x += advance * em;
                }
            }
            Op::Clip { x, y, w: cw, h: ch } => {
                let mut m = clips.now().cloned().or_else(|| { let mut m = Mask::new(w, h)?; m.fill_path(&PathBuilder::from_rect(Rect::from_xywh(0.0, 0.0, w as f32, h as f32)?), FillRule::Winding, false, Transform::identity()); Some(m) });
                if let Some(m) = m.as_mut() {
                    match whole_pixels(t, *x, *y, *cw, *ch) {
                        Some(r) => m.intersect_path(&PathBuilder::from_rect(r), FillRule::Winding, false, Transform::identity()),
                        None => if let Some(r) = Rect::from_xywh(*x, *y, *cw, *ch) { m.intersect_path(&PathBuilder::from_rect(r), FillRule::Winding, true, t) },
                    }
                }
                clips.stack.push(m);
            }
            Op::Unclip => if clips.stack.len() > 1 { clips.stack.pop(); },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use score_scene::format::parse_ops;
    use tiny_skia::Pixmap;

    fn at(p: &Pixmap, x: u32, y: u32) -> [u8; 4] {
        let c = p.pixel(x, y).unwrap();
        [c.red(), c.green(), c.blue(), c.alpha()]
    }

    #[test]
    fn a_list_drawn() {
        let mut p = Pixmap::new(100, 60).unwrap();
        let mut f = Fonts::new(false);
        let ops = parse_ops("C 1 0 0 1\nR 1 1 4 4\nK 10 0 5 10\nC 0 0 1 1\nR 0 0 40 10\nU\nC 0 1 0 1\nL 0 8 20 8 1\nE Leland 4 0 0 30 10 ee8190");
        draw_ops(&mut p.as_mut(), &mut f, &ops, Transform::from_scale(2.0, 2.0), None, None);
        assert_eq!(at(&p, 4, 4), [255, 0, 0, 255], "the rectangle, at twice its size");
        assert_eq!(at(&p, 25, 5), [0, 0, 255, 255], "inside the clip");
        assert_eq!(at(&p, 5, 2), [255, 0, 0, 255], "outside it: nothing drawn over");
        assert_eq!(at(&p, 90, 5)[3], 0);
        assert_eq!(at(&p, 10, 16), [0, 255, 0, 255], "the line");
        let inked = (0..p.width()).flat_map(|x| (0..p.height()).map(move |y| (x, y))).filter(|&(x, y)| x >= 60 && at(&p, x, y)[3] > 0).count();
        assert!(inked > 20, "the glyph, {inked} pixels");
    }

    #[test]
    fn a_clip_on_whole_pixels() {
        // (a staff line cut by a clip whose edges are half a pixel in, the paper drawn over its start from the
        // clip's edge, as a line of the score is drawn: render.rs's line_into)
        let mut p = Pixmap::new(40, 10).unwrap();
        p.fill(tiny_skia::Color::WHITE);
        let ops = parse_ops("K 10.5 0 20 10\nC 0 0 0 1\nR 0 2 40 1\nC 1 1 1 1\nR 10.5 0 5.5 10\nU");
        draw_ops(&mut p.as_mut(), &mut Fonts::new(false), &ops, Transform::identity(), None, None);
        let row: Vec<u8> = (0..40).map(|x| at(&p, x, 2)[0]).collect();
        assert_eq!(row[10..16], [255; 6], "the clip's edge, under the paper: white, no grey");
        assert_eq!(row[16..30], [0; 14], "the line, after the paper");
        assert_eq!((row[9], row[30]), (255, 255), "outside the clip, and its last pixel but half in it: nothing");
    }
}
