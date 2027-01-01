//! How what's drawn over the score's lines looks, as shapes: the edit and
//! play cursors (and recording rubato's), the note input's caret, the selected passage, the system and
//! page breaks' marks, the barline selected, the note a click would add (its head, dots, ledger lines),
//! the selected markings' boxes, a slur's and a hairpin's and a beam's handles, a trill line's, the link
//! from a marking to its note, the dynamics row's chosen span, a rubber band and a dragged note's new
//! name, each placed by over.rs. In the window's pixels. Colours: the theme's by name, "sel" the score's selection colour, or
//! [r, g, b].

use serde_json::{json, Value};

/// what's drawn so far (scale: pixels a point)
pub struct Pen { pub out: Vec<Value>, scale: f64 }
impl Pen {
    pub fn new(scale: f64) -> Pen { Pen { out: Vec::new(), scale: scale.max(0.01) } }
    fn p(&self, v: f64) -> f64 { (v * self.scale + 0.5).floor() }
    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, c: Value, a: f64) { self.out.push(json!(["rect", x, y, w, h, c, a])) }
    fn frame(&mut self, x: f64, y: f64, w: f64, h: f64, c: Value, a: f64) { self.out.push(json!(["frame", x, y, w, h, c, a])) }
    fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, c: &Value, a: f64) {
        self.out.push(json!(["line", x1, y1, x2, y2, c, Value::Null, a]))
    }
    /// an antialiased line
    fn aline(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, c: &str, a: f64) { self.out.push(json!(["line", x1, y1, x2, y2, c, 1, a])) }
    /// a handle's square at (x, y), put on the pixel grid: the accent, a white outline inside (a beam's ends,
    /// a hairpin's, a slur's)
    pub fn square(&mut self, x: f64, y: f64) {
        let (x, y, r, o) = (round(x), round(y), self.p(4.0), self.p(1.0));
        self.rect(x - r, y - r, 2.0 * r + 1.0, 2.0 * r + 1.0, json!("accent_600"), 1.0);
        self.frame(x - r + o, y - r + o, 2.0 * r + 1.0 - 2.0 * o, 2.0 * r + 1.0 - 2.0 * o, json!([1, 1, 1]), 1.0);
    }
    /// a handle's ring at (x, y), put on the pixel grid: white, outlined twice in the accent (a trill line's
    /// end, a slur's handles)
    pub fn ring(&mut self, x: f64, y: f64) {
        let (x, y, r) = (round(x), round(y), self.p(4.0));
        self.out.push(json!(["circle", x, y, r, [1, 1, 1], 1, 1]));
        self.out.push(json!(["circle", x, y, r, "accent_600", 0, 1]));
        self.out.push(json!(["circle", x, y, r - 1.0, "accent_600", 0, 1]));
    }
    /// a selected marking's box, outlined; shaded: filled too (all but a hairpin's)
    pub fn mark_box(&mut self, x: f64, y: f64, w: f64, h: f64, shaded: bool) {
        let (x, y, w, h) = (x.floor(), y.floor(), w.floor(), h.floor());
        if shaded { self.rect(x, y, w, h, json!("sel"), 0.18) }
        self.frame(x, y, w, h, json!("sel"), 0.9);
    }
    /// a selected slur: drawn over (its outline), then its pins (its 4 control points): its ends squares, its
    /// handles rings on lines to their ends
    pub fn slur(&mut self, outline: Vec<f64>, pins: [(f64, f64); 4]) {
        self.out.push(json!(["area", "sel", 0.95, outline]));
        let [a, b, c, d] = pins;
        for ((x1, y1), (x2, y2)) in [(a, b), (d, c)] { self.aline(x1, y1, x2, y2, "accent_600", 0.8) }
        self.square(a.0, a.1);
        self.ring(b.0, b.1);
        self.ring(c.0, c.1);
        self.square(d.0, d.1);
    }
    /// the link from a selected marking (x1, y1) to its note (x2, y2), an arrow stopping short of the notehead
    /// (0.6 of sp); none when they're under 6 points apart
    pub fn link(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, sp: f64) {
        let len = ((x2 - x1).powi(2) + (y2 - y1).powi(2)).sqrt();
        if len < self.p(6.0) { return }
        let (ux, uy) = ((x2 - x1) / len, (y2 - y1) / len);
        let (x2, y2) = (x2 - ux * 0.6 * sp, y2 - uy * 0.6 * sp);
        self.aline(x1, y1, x2, y2, "sel", 0.55);
        let a = self.p(5.0);
        self.out.push(json!(["tri", x2, y2, x2 - ux * a - uy * a * 0.5, y2 - uy * a + ux * a * 0.5,
                             x2 - ux * a + uy * a * 0.5, y2 - uy * a - ux * a * 0.5, "sel", 0.55]));
    }
    /// the place (x2 = x1) or the span chosen in a dynamics row, from y1 to y2, on a line's music from l to r:
    /// the span between shaded, a mark at each end in view
    pub fn dyn_span(&mut self, x1: f64, x2: f64, y1: f64, y2: f64, l: f64, r: f64, span: bool) {
        let near = self.p(4.0);
        if x2 < l - near || x1 > r + near { return }
        let (y1, h) = (y1.floor(), y2.floor() - y1.floor());
        if span {
            let (a, b) = (x1.max(l), x2.min(r));
            if b > a { self.rect(a.floor(), y1, (b - a).floor(), h, json!("sel"), 0.16) }
        }
        let edge = self.p(2.0);
        for x in if span { vec![x1, x2] } else { vec![x1] } {
            if x >= l - edge && x <= r + edge { self.rect(x.floor() - self.p(1.0), y1, 1f64.max(edge), h, json!("sel"), 0.9) }
        }
    }

    /// a cursor at x, from y1 to y2, width points wide
    pub fn cursor(&mut self, x: f64, y1: f64, y2: f64, width: f64, rgb: Value, a: f64) {
        let w = self.p(width);
        self.rect(x.floor(), y1.floor(), w, (y2 - y1).floor(), rgb, a);
    }
    /// a tempo's curve, from y1 to y2 (its fastest beat to its slowest), on a line's music from l to r: a step a beat
    /// (each its x, how fast from 0 to 1), its fastest and slowest beats' tempo beside them
    pub fn tempo_curve(&mut self, steps: &[(f64, f64)], end: f64, (y1, y2): (f64, f64), (l, r): (f64, f64), (slow, fast): (&str, &str)) {
        let (a, b) = (steps.first().map_or(end, |s| s.0).max(l), end.min(r));
        if b <= a { return }
        let (y1, y2) = (y1.floor(), y2.floor());
        self.rect(a.floor(), y1, (b - a).floor(), y2 - y1, json!([1, 1, 1]), 0.85);
        self.frame(a.floor(), y1, (b - a).floor(), y2 - y1, json!("sel"), 0.5);
        let (pad, w, size) = (self.p(3.0), self.p(2.0), self.p(11.0));
        let y = |v: f64| (y2 - pad - v * (y2 - y1 - 2.0 * pad)).floor();
        for (k, &(x, v)) in steps.iter().enumerate() {
            let to = steps.get(k + 1).map_or(end, |s| s.0);
            let (from, till) = (x.max(l), to.min(r));
            if till <= from { continue }
            self.rect(from.floor(), y(v), (till - from).ceil(), w, json!("accent_600"), 1.0);
            if let Some(n) = steps.get(k + 1).filter(|n| n.0 <= r) {
                let (p, q) = (y(v), y(n.1));
                self.rect(n.0.floor(), p.min(q), w, (p - q).abs() + w, json!("accent_600"), 1.0);
            }
        }
        for (text, at) in [(fast, y1), (slow, y2 - size - self.p(2.0))] { self.out.push(json!(["text", b.floor() + self.p(4.0), at, text, size, "accent_700"])) }
    }
    /// the note input's caret at x, from y, h tall: 3 points wide, with a glow
    pub fn caret(&mut self, x: f64, y: f64, h: f64) {
        let (x, y, h) = (x.floor() - self.p(1.0), y.floor(), h.floor());
        let w = self.p(3.0);
        for g in (1..=3).rev() {
            let g = self.p(g as f64);
            self.rect(x - g, y - g, w + 2.0 * g, h + 2.0 * g, json!("accent"), 0.09);
        }
        self.rect(x, y, w, h, json!("accent_600"), 1.0);
    }
    /// a box from (x1, y1) to (x2, y2) in the selection's colour, filled and outlined so strongly
    pub fn boxed(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, fill: f64, edge: f64) {
        self.rect(x1, y1, x2 - x1, y2 - y1, json!("sel"), fill);
        self.frame(x1, y1, x2 - x1, y2 - y1, json!("sel"), edge);
    }
    /// a rubber band, from where the button was pressed to the mouse
    pub fn band(&mut self, (x1, y1): (f64, f64), (x2, y2): (f64, f64)) {
        self.boxed(x1.min(x2), y1.min(y2), x1.max(x2), y1.max(y2), 0.12, 0.8);
    }
    /// a dragged note's new name by the mouse (x, y)
    pub fn name(&mut self, x: f64, y: f64, name: &str) {
        let size = self.p(13.0);
        self.out.push(json!(["text", x + self.p(14.0), y - self.p(18.0), name, size, "accent_700"]));
    }
    /// a break's mark in its box (x, y, side): a page's a dog-eared page, a system's a return arrow; sel:
    /// selected
    pub fn break_mark(&mut self, x: f64, y: f64, side: f64, page: bool, sel: bool) {
        let (w, h) = (side, side);
        let (c, a) = if sel { (json!("sel"), 0.95) } else { (json!([0.45, 0.45, 0.45]), 0.45) };
        if page {
            let (e, f) = (x + w * 0.75, h * 0.3);
            for (x1, y1, x2, y2) in [(x, y, e - f, y), (e - f, y, e, y + f), (e, y + f, e, y + h), (e, y + h, x, y + h), (x, y + h, x, y),
                                     (e - f, y, e - f, y + f), (e - f, y + f, e, y + f)] {
                self.line(x1, y1, x2, y2, &c, a);
            }
        } else {
            let yb = y + h * 0.7;
            for (x1, y1, x2, y2) in [(x + w, y + h * 0.1, x + w, yb), (x + w, yb, x + w * 0.15, yb),
                                     (x + w * 0.15, yb, x + w * 0.45, yb - h * 0.3), (x + w * 0.15, yb, x + w * 0.45, yb + h * 0.3)] {
                self.line(x1, y1, x2, y2, &c, a);
            }
        }
    }
    /// a MIDI lane's bar being edited, drawn again: the page over it (x to x2, y to y2), then its ground and its
    /// lines at 127, 64 and 0 (rules: their heights; t: their thickness), as the layout draws them
    pub fn lane_ground(&mut self, x: f64, x2: f64, y: f64, y2: f64, rules: [f64; 3], t: f64) {
        self.rect(x, y - 1.0, x2 - x, y2 - y + 2.0, json!([1, 1, 1]), 1.0);
        self.rect(x, y, x2 - x, y2 - y, json!("black"), 0.04);
        for (ry, a) in rules.into_iter().zip([0.12, 0.12, 0.4]) { self.rect(x, ry - t / 2.0, x2 - x, t.max(1.0), json!("black"), a) }
    }
    /// a barline through a lane being edited, over the page put there: x, its width, y to y + h
    pub fn lane_barline(&mut self, x: f64, w: f64, y: f64, h: f64, a: f64) { self.rect(x, y, w.max(1.0), h, json!("black"), a) }
    /// a velocity's bar: from its foot (y2) up to y, its round head at y, centred on x (sp: pixels a space); edited:
    /// in the accent, else in c (the ink, or the selection's colour)
    pub fn velocity(&mut self, x: f64, y: f64, y2: f64, sp: f64, edited: bool, c: &str) {
        let c = if edited { "accent" } else { c };
        self.rect(x - 0.2 * sp, y, 0.4 * sp, (y2 - y).max(0.0), json!(c), 0.6);
        self.out.push(json!(["circle", x, y, crate::layout::LANE_HEAD / 2.0 * sp, c, 1, 1]));
    }
    /// a piece of a controller's line in a lane being edited (pixels); edited: in the accent
    pub fn lane_line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, edited: bool) {
        if edited { self.aline(x1, y1, x2, y2, "accent", 1.0) } else { self.aline(x1, y1, x2, y2, "black", 0.7) }
    }
    /// a controller's point there (r: its radius, pixels); edited: in the accent
    pub fn lane_dot(&mut self, x: f64, y: f64, r: f64, edited: bool) {
        self.out.push(json!(["circle", x, y, r, if edited { "accent" } else { "black" }, 1, 1]));
    }
    /// the curve being drawn across a lane, its points in pixels
    pub fn drawn(&mut self, pts: &[(f64, f64)]) {
        for w in pts.windows(2) { self.aline(w[0].0, w[0].1, w[1].0, w[1].1, "accent_600", 0.9) }
    }
    /// a MIDI lane's picker: what it shows, right-aligned to x and centred on y, a ▾ after it (size: the text's)
    pub fn lane_picker(&mut self, x: f64, y: f64, w: f64, h: f64, size: f64, text: &str) {
        let a = (size * 0.3).max(3.0);
        self.out.push(json!(["text", (x - 1.6 * a - w).floor(), (y - h / 2.0).floor(), text, size, "accent"]));
        let (tx, ty) = (x - a, y);
        self.out.push(json!(["tri", tx - a * 0.6, ty - a * 0.3, tx + a * 0.6, ty - a * 0.3, tx, ty + a * 0.4, "accent"]));
    }
    /// an instrument's + before its name (the MIDI tab shown; open: its lane is, a −), its text's cell at x, y
    pub fn plus(&mut self, x: f64, y: f64, size: f64, open: bool) {
        self.out.push(json!(["text", x.floor(), y.floor(), if open { "\u{2212}" } else { "+" }, size, "accent"]));
    }
    /// the barline selected at x (on the pixel grid), from y, h tall (its staves' top line to their bottom one, not
    /// past): drawn over, in a box shaded as a selected bar is, a space wide (8 points at the least)
    pub fn barline(&mut self, x1: f64, x2: f64, y: f64, h: f64, sp: f64) {
        // (both centred on the line as drawn, x1 to x2: the box half a space or 4 points either side of it, the line
        // over it a point either side, the two on the same pixels either side)
        let (mid, one) = ((x1 + x2) / 2.0, self.p(1.0));
        let (line, half) = (((x2 - x1) / 2.0 + one).ceil(), ((x2 - x1) / 2.0 + (sp / 2.0).max(self.p(4.0))).ceil());
        // (down, y to y + h on whole pixels: the staff lines' own)
        let (mid, y1, y2) = (mid.round(), y.round(), (y + h).round());
        self.rect(mid - half, y1, 2.0 * half, y2 - y1, json!("sel"), 0.18);
        self.rect(mid - line, y1, 2.0 * line, y2 - y1, json!("sel"), 0.9);
    }
    /// the note a click would add (note input): its head at (x, y), sp pixels a space, its ledger lines at
    /// these ys, its dots at these points
    pub fn ghost(&mut self, x: f64, y: f64, sp: f64, head: &str, ledgers: &[f64], dots: &[(f64, f64)]) {
        let one = self.p(1.0);
        for ly in ledgers { self.rect((x - 0.3 * sp).floor(), ly.floor(), (1.6 * sp).floor(), one, json!("accent_500"), 0.75) }
        self.out.push(json!(["glyph", x, y, head, sp, "accent_500", 0.75]));
        for (dx, dy) in dots { self.out.push(json!(["glyph", dx, dy, "augDot", sp, "accent_500", 0.75])) }
    }
}

fn round(v: f64) -> f64 { (v + 0.5).floor() }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursors_caret_and_boxes() {
        let mut pen = Pen::new(2.0);
        pen.cursor(100.7, 40.2, 200.9, 2.0, json!([1, 0, 0]), 0.95);
        pen.caret(50.5, 30.0, 72.0);
        pen.boxed(10.0, 20.0, 110.0, 220.0, 0.1, 0.9);
        pen.name(300.0, 300.0, "C#4");
        pen.band((4.0, 2.0), (1.0, 8.0));
        let d = pen.out;
        assert_eq!(d[0], json!(["rect", 100.0, 40.0, 4.0, 160.0, [1, 0, 0], 0.95]));
        assert_eq!(d.len(), 1 + 4 + 2 + 1 + 2);
        assert_eq!(d[8], json!(["rect", 1.0, 2.0, 3.0, 6.0, "sel", 0.12]));
        assert_eq!(d[4], json!(["rect", 48.0, 30.0, 6.0, 72.0, "accent_600", 1.0]), "the caret over its glow");
        assert_eq!(d[1], json!(["rect", 42.0, 24.0, 18.0, 84.0, "accent", 0.09]), "the glow's widest first");
        assert_eq!(d[6], json!(["frame", 10.0, 20.0, 100.0, 200.0, "sel", 0.9]));
        assert_eq!(d[7], json!(["text", 328.0, 264.0, "C#4", 26.0, "accent_700"]));
    }

    #[test]
    fn handles_links_and_the_ghost_note() {
        let mut pen = Pen::new(1.0);
        pen.slur(vec![0.0, 0.0, 40.0, 0.0, 20.0, 5.0], [(0.0, 0.0), (10.0, -10.0), (30.0, -10.0), (40.6, 0.0)]);
        pen.link(0.0, 0.0, 30.0, 40.0, 10.0);
        pen.link(0.0, 0.0, 3.0, 4.0, 10.0);
        pen.dyn_span(50.0, 150.5, 10.2, 30.9, 0.0, 100.0, true);
        pen.dyn_span(105.0, 105.0, 10.0, 30.0, 0.0, 100.0, false);
        pen.ghost(20.0, 30.0, 10.0, "noteheadHalf", &[60.0, 70.4], &[(40.0, 25.0)]);
        pen.mark_box(1.5, 2.5, 3.5, 4.5, false);
        let mut d = pen.out;
        assert_eq!(d.pop(), Some(json!(["frame", 1.0, 2.0, 3.0, 4.0, "sel", 0.9])), "an outline alone");
        assert_eq!(d.remove(0), json!(["area", "sel", 0.95, [0.0, 0.0, 40.0, 0.0, 20.0, 5.0]]));
        let kinds: Vec<&str> = d.iter().map(|o| o[0].as_str().unwrap()).collect();
        assert_eq!(kinds, ["line", "line", "rect", "frame", "circle", "circle", "circle", "circle", "circle", "circle", "rect", "frame",
                           "line", "tri", "rect", "rect", "rect", "rect", "glyph", "glyph"]);
        assert_eq!(d[10][1], json!(37.0), "the last pin's square on the pixel grid (41 - 4)");
        assert_eq!(d[12], json!(["line", 0.0, 0.0, 26.4, 35.2, "sel", 1, 0.55]), "the arrow stops 0.6 sp short");
        assert_eq!(d[14], json!(["rect", 50.0, 10.0, 50.0, 20.0, "sel", 0.16]), "the span shaded to the view's edge");
        assert_eq!(d[15][1], json!(49.0), "a mark at its start; none at its end, out of view");
        assert_eq!(d[17], json!(["rect", 17.0, 70.0, 16.0, 1.0, "accent_500", 0.75]), "a ledger line");
        assert_eq!(d[19], json!(["glyph", 40.0, 25.0, "augDot", 10.0, "accent_500", 0.75]));
    }

    #[test]
    fn the_breaks_marks() {
        let mark = |page: bool, sel: bool| { let mut pen = Pen::new(1.0); pen.break_mark(0.0, 0.0, 10.0, page, sel); pen.out };
        let lines = mark(true, true);
        assert_eq!(lines.len(), 7);
        assert_eq!(lines[0], json!(["line", 0.0, 0.0, 4.5, 0.0, "sel", null, 0.95]));
        let lines = mark(false, false);
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0][7], json!(0.45));
    }
}
