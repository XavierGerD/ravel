//! A page's lines drawn for the native view, as the script's gfx renderer drew them (render_gfx.lua's
//! R.draw, gone) at a fixed scale, so with that renderer's pixel grid, culling and colours; a line's
//! names, its header, the paper over what's before and after it, a page's number and credits. Out as
//! text: "C r g b a", "R x y w h", "L x1 y1 x2 y2 w", "G n x y ...", "E face em 0 0 x y hex" (a glyph
//! at its em, on its baseline), "T face size bold italic x y hex", "K x y w h", "U"; in mm from the
//! line's (or page's) corner.

use std::fmt::Write;

use crate::glyphs::{self as gl, glyph};
use crate::layout::{self, Layout, Prim, K};
use crate::pages::{Pages, System, NAME_GAP, NAME_SIZE};

/// the recording's scale: pixels per mm (4 per point, as the export)
pub const NV_K: f64 = 4.0 * 72.0 / 25.4;

// (faces as the recorder writes them, their spaces as _; Fonts are given them with spaces)
pub(crate) const MUSIC_FONT: &str = "Leland";
pub(crate) const DYN_FONT: &str = "Leland_Text";
const METRO_FONT: &str = "Leland";
/// the score's words (MuseScore's text font, bundled: export.rs's EDWIN), upright, italic and bold alike
pub const TEXT_FONT: &str = "Edwin";
/// its cell (Windows ascent plus descent, a text's size as the views take it) per em: a text asked for at px is
/// drawn at an em of px (its x-height then about Arial's at that size, which it was drawn in)
pub const TEXT_CELL: f64 = 1.418;
fn face_name(f: &str) -> &str { f }

const PAPER: [f64; 3] = [1.0, 1.0, 1.0];
const INK: [f64; 3] = [0.0, 0.0, 0.0];
const SEL: [f64; 3] = [121.0 / 255.0, 108.0 / 255.0, 191.0 / 255.0]; // (the theme's accent_600)
const DIFF: [f64; 3] = [0.86, 0.12, 0.10];
const TEXT: [f64; 3] = [0.25, 0.25, 0.25];
const HIDDEN: [f64; 3] = [0.62, 0.62, 0.62];

/// a text's width and height in pixels, in a face at a size (REAPER's gfx.measurestr)
pub trait Fonts {
    fn measure(&self, face: &str, px: f64, bold: bool, italic: bool, s: &str) -> (f64, f64);
    /// whether a face is installed (one that isn't: measured as the fake REAPER does)
    fn has(&self, _face: &str) -> bool { true }
}
/// the fake REAPER's: half the size per byte, the size high
pub struct MockFonts;
/// widths measured beforehand (a page's names, by text: what a line measures), the size high: for
/// lines drawn on other threads than the one the fonts can be used on
pub struct Measured(pub std::collections::HashMap<String, f64>);
impl Fonts for Measured {
    fn measure(&self, face: &str, px: f64, _bold: bool, _italic: bool, s: &str) -> (f64, f64) {
        (self.0.get(s).copied().unwrap_or(s.len() as f64 * em(face, px) * 0.5), px)
    }
}
/// what a page's lines measure (their names, as `names` draws them), with fonts: for Measured
pub fn names_measured(pg: &Pages, fonts: &dyn Fonts) -> Measured {
    let px = 6f64.max((NAME_SIZE * pg.space * NV_K + 0.5).floor());
    let mut m = std::collections::HashMap::new();
    for n in &pg.names {
        for t in [&n.full, &n.short] {
            if !m.contains_key(t.as_str()) { m.insert(t.clone(), fonts.measure(face_name(TEXT_FONT), px * TEXT_CELL, false, false, t).0); }
        }
    }
    Measured(m)
}

/// f(0..n) worked out on the machine's cores (up to 8), in order
pub fn par_map<T: Send>(n: usize, f: &(dyn Fn(usize) -> T + Sync)) -> Vec<T> {
    let threads = std::thread::available_parallelism().map_or(1, |c| c.get()).min(8).min(n.max(1));
    if threads <= 1 || n < 4 { return (0..n).map(f).collect() }
    let chunk = n.div_ceil(threads);
    let mut out: Vec<Vec<T>> = Vec::new();
    std::thread::scope(|sc| {
        let hs: Vec<_> = (0..threads).map(|t| sc.spawn(move || ((t * chunk).min(n)..((t + 1) * chunk).min(n)).map(f).collect::<Vec<T>>())).collect();
        out = hs.into_iter().map(|h| h.join().unwrap_or_default()).collect();
    });
    out.into_iter().flatten().collect()
}
/// a text's em at a size (px: its cell), for the stand-ins' widths: the score's text font's cell is TEXT_CELL ems,
/// the others' taken as one
fn em(face: &str, px: f64) -> f64 { if face == TEXT_FONT { px / TEXT_CELL } else { px } }
impl Fonts for MockFonts {
    fn measure(&self, face: &str, px: f64, _bold: bool, _italic: bool, s: &str) -> (f64, f64) { (s.len() as f64 * em(face, px) * 0.5, px) }
}

fn rnd(v: f64) -> f64 { (v + 0.5).floor() }

/// the recorder: ops in pixels, moved by an offset and divided by the scale, as text
pub struct Rec {
    k: f64,
    ox: f64,
    oy: f64,
    color: [f64; 4],
    last: String,
    last_c: Option<[f64; 4]>,
    /// at the window's pixels, as gfx fills them (paint.rs)
    pub px: bool,
    pub out: String,
}

/// a number to 3 decimals as the Lua's recording writes it (vector.lua's q): nudged a hair first, so
/// a value on a boundary (x.xxx5) comes out the same from both, whatever the last bit of each one's
/// arithmetic
fn q(v: f64) -> f64 { v + 1e-7 }

impl Rec {
    pub fn new(k: f64) -> Rec { Rec { k, ox: 0.0, oy: 0.0, color: [0.0, 0.0, 0.0, 1.0], last: String::new(), last_c: None, px: false, out: String::with_capacity(1 << 16) } }
    /// for the editor's own window (editor_window.rs): its pixels as gfx fills them, a line or an outline
    /// covering its pixels, a shape's points its pixels' centres
    pub fn pixels() -> Rec { Rec { px: true, ..Rec::new(1.0) } }
    fn x(&self, x: f64) -> f64 { (x + self.ox) / self.k }
    fn y(&self, y: f64) -> f64 { (y + self.oy) / self.k }
    pub fn set(&mut self, c: [f64; 3], a: f64) { self.color = [c[0], c[1], c[2], a] }
    // (an op's colour written before it when it isn't the last one written)
    fn col(&mut self) {
        let c = self.color;
        if Some(c) == self.last_c { return }
        let cs = format!("C {:.3} {:.3} {:.3} {:.3}", c[0], c[1], c[2], c[3]);
        if cs != self.last {
            self.out.push_str(&cs);
            self.out.push('\n');
            self.last = cs;
        }
        self.last_c = Some(c);
    }
    pub fn offset(&mut self, x: f64, y: f64) { self.ox = x; self.oy = y }
    pub fn clip(&mut self, x: f64, y: f64, w: f64, h: f64) {
        let (x, y, w, h) = (q(self.x(x)), q(self.y(y)), q(w / self.k), q(h / self.k));
        let _ = writeln!(self.out, "K {x:.3} {y:.3} {w:.3} {h:.3}");
    }
    pub fn unclip(&mut self) {
        self.out.push_str("U\n");
        self.last.clear();
        self.last_c = None;
    }
    pub fn rect(&mut self, x: f64, y: f64, w: f64, h: f64) {
        self.col();
        let (x, y, w, h) = (q(self.x(x)), q(self.y(y)), q(w / self.k), q(h / self.k));
        let _ = writeln!(self.out, "R {x:.3} {y:.3} {w:.3} {h:.3}");
    }
    pub fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64) {
        self.col();
        let (x1, y1, x2, y2, w) = (q(self.x(x1)), q(self.y(y1)), q(self.x(x2)), q(self.y(y2)), q(1.0 / self.k));
        let _ = writeln!(self.out, "L {x1:.3} {y1:.3} {x2:.3} {y2:.3} {w:.3}");
    }
    pub fn line_w(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, w: f64) {
        self.col();
        let (x1, y1, x2, y2, w) = (q(self.x(x1)), q(self.y(y1)), q(self.x(x2)), q(self.y(y2)), q(w / self.k));
        let _ = writeln!(self.out, "L {x1:.3} {y1:.3} {x2:.3} {y2:.3} {w:.3}");
    }
    pub fn poly(&mut self, pts: &[f64]) {
        self.col();
        let _ = write!(self.out, "G {}", pts.len() / 2);
        for (i, &v) in pts.iter().enumerate() {
            let v = q(if i % 2 == 0 { self.x(v) } else { self.y(v) });
            let _ = write!(self.out, " {v:.3}");
        }
        self.out.push('\n');
    }
    /// a music font's glyph at its em (pixels), its baseline at y (face: its spaces as _)
    pub fn glyph(&mut self, face: &str, em: f64, x: f64, y: f64, s: &str) {
        if s.is_empty() { return }
        self.col();
        let (em, x, y) = (q(em / self.k), q(self.x(x)), q(self.y(y)));
        let _ = write!(self.out, "E {face} {em:.3} 0 0 {x:.3} {y:.3} ");
        hex(&mut self.out, s);
        self.out.push('\n');
    }
    /// a text, its cell's top at y (gfx.drawstr's; face: its spaces as _)
    pub fn text(&mut self, face: &str, px: f64, bold: bool, italic: bool, x: f64, y: f64, s: &str) {
        if s.is_empty() { return }
        self.col();
        let (size, x, y) = (q(px / self.k), q(self.x(x)), q(self.y(y)));
        let _ = write!(self.out, "T {face} {size:.3} {} {} {x:.3} {y:.3} ", bold as u8, italic as u8);
        hex(&mut self.out, s);
        self.out.push('\n');
    }
}

fn hex(out: &mut String, s: &str) {
    for b in s.bytes() { let _ = write!(out, "{b:02x}"); }
}

fn glyph_str<'a>(name: &str, buf: &'a mut [u8; 4]) -> &'a str { char::from_u32(glyph(name).cp).map_or("", |c| c.encode_utf8(buf)) }

// ---- extents ----

/// a prim's extent, layout units: x1, x2, y1, y2
pub fn extent_of(p: &Prim) -> (f64, f64, f64, f64) { extent(p) }
fn extent(p: &Prim) -> (f64, f64, f64, f64) {
    match p.k {
        K::Glyph => {
            let (g, c) = (glyph(p.g), p.scale.unwrap_or(1.0));
            (p.x + g.x0 * c, p.x + g.x1 * c, p.y - g.y1 * c, p.y - g.y0 * c)
        }
        K::Rect => (p.x, p.x + p.w, p.y, p.y + p.h),
        K::Poly => {
            let q = &p.pts;
            (q[0].min(q[6]), q[2].max(q[4]), q[1].min(q[3]).min(q[5]).min(q[7]), q[1].max(q[3]).max(q[5]).max(q[7]))
        }
        K::Tie => (p.x1, p.x2, p.y - 1.5, p.y + 1.5),
        K::Slur => {
            let q = &p.pts;
            (q[0].min(q[2]).min(q[4]).min(q[6]), q[0].max(q[2]).max(q[4]).max(q[6]),
             q[1].min(q[3]).min(q[5]).min(q[7]) - 0.3, q[1].max(q[3]).max(q[5]).max(q[7]) + 0.3)
        }
        K::Line => (p.x1.min(p.x2), p.x1.max(p.x2), p.y1.min(p.y2) - 0.5, p.y1.max(p.y2) + 0.5),
        K::Strip => {
            let (mut lo, mut hi, mut ylo, mut yhi) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
            for i in (0..p.a.len()).step_by(2) {
                lo = lo.min(p.a[i]).min(p.b[i]);
                hi = hi.max(p.a[i]).max(p.b[i]);
                ylo = ylo.min(p.a[i + 1]);
                yhi = yhi.max(p.a[i + 1]);
            }
            (lo, hi, ylo, yhi)
        }
        K::Paren => (p.x, p.x + 0.45, p.yc - p.h / 2.0, p.yc + p.h / 2.0),
        K::Text => (p.x, p.x + p.s.len() as f64 * p.size, p.y - 3.5, p.y + 1.5),
        K::Dyn => (p.x, p.x + gl::dyn_width(&p.s), p.y - 3.5, p.y + 1.5),
        K::Metro => (p.x, p.x + gl::metro_width(&p.s), p.y - 3.5, p.y + 1.5),
    }
}

/// the prims meeting [l, r] x [t, b], in drawing order: a score's from its bars there (as far as
/// their prims stand out) and its long ones, anything else's from all of them
fn visible(prims: &[Prim], scored: Option<&Layout>, l: f64, r: f64, t: f64, b: f64) -> Vec<usize> {
    let mut list = Vec::new();
    match scored {
        Some(lay) => {
            let ext = lay.extents.get_or_init(|| prims.iter().map(|p| { let (a, b, c, d) = extent(p); [a, b, c, d] }).collect());
            let meets = |i: usize| { let e = &ext[i]; e[1] >= l && e[0] <= r && e[3] >= t && e[2] <= b };
            let (ms, by_bar, long) = (&lay.measures[..], &lay.by_bar[..], &lay.long[..]);
            let pad = 4.0;
            let (mut lo, mut hi) = (0, ms.len().saturating_sub(1));
            while lo < hi {
                let mid = (lo + hi) / 2;
                if ms[mid].x + ms[mid].w < l - pad { lo = mid + 1 } else { hi = mid }
            }
            for mi in lo..ms.len() {
                if ms[mi].x > r + pad { break }
                let runs = &by_bar[mi];
                for j in (0..runs.len()).step_by(2) {
                    for i in runs[j]..=runs[j + 1] { if meets(i) { list.push(i) } }
                }
            }
            for &i in long { if meets(i) { list.push(i) } }
            list.sort_unstable();
        }
        None => list.extend((0..prims.len()).filter(|&i| { let (x1, x2, y1, y2) = extent(&prims[i]); x2 >= l && x1 <= r && y2 >= t && y1 <= b })),
    }
    list
}

// ---- shapes (pixel point lists) ----

/// a filled shape between two point lists, as one outline
fn fill_strip(rec: &mut Rec, a: &[f64], b: &[f64]) {
    rec.poly(&outline(a, b));
}
fn outline(a: &[f64], b: &[f64]) -> Vec<f64> {
    let mut pts = Vec::with_capacity(a.len() + b.len());
    pts.extend_from_slice(a);
    for i in (0..b.len()).step_by(2).rev() { pts.push(b[i]); pts.push(b[i + 1]) }
    pts
}
/// the same, kept to lft <= x <= rgt (pixels): a slur or a tie across a page's lines cut off where
/// the line's bars start and end, not drawn over its names and header (the paper over them covers
/// only the staves) nor past its end
fn fill_strip_in(rec: &mut Rec, a: &[f64], b: &[f64], lft: f64, rgt: f64) {
    let pts = outline(a, b);
    if pts.iter().step_by(2).all(|&x| x >= lft && x <= rgt) { return rec.poly(&pts) }
    let pts = clip_x(&clip_x(&pts, lft, true), rgt, false);
    if pts.len() >= 6 { rec.poly(&pts) }
}
/// a polygon's part on one side of x = edge (Sutherland-Hodgman): right of it (keep_right), else left
fn clip_x(pts: &[f64], edge: f64, keep_right: bool) -> Vec<f64> {
    let n = pts.len() / 2;
    let inside = |x: f64| if keep_right { x >= edge } else { x <= edge };
    let mut out = Vec::with_capacity(pts.len() + 4);
    for i in 0..n {
        let j = (i + 1) % n;
        let (x1, y1, x2, y2) = (pts[2 * i], pts[2 * i + 1], pts[2 * j], pts[2 * j + 1]);
        if inside(x1) { out.push(x1); out.push(y1) }
        if inside(x1) != inside(x2) {
            out.push(edge);
            out.push(y1 + (y2 - y1) * (edge - x1) / (x2 - x1));
        }
    }
    out
}

/// a crescent between two curves (ties)
#[allow(clippy::too_many_arguments)]
fn crescent(x_: &dyn Fn(f64) -> f64, y_: &dyn Fn(f64) -> f64, x1: f64, y1: f64, x2: f64, y2: f64, h: f64, dir: f64, thick: f64) -> (Vec<f64>, Vec<f64>) {
    let steps = 6f64.max(40f64.min(((x_(x2) - x_(x1)) / 4.0).floor())) as usize;
    let (mut a, mut b) = (Vec::new(), Vec::new());
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let xx = x_(x1 + (x2 - x1) * t);
        let base = y1 + (y2 - y1) * t;
        let bulge = (std::f64::consts::PI * t).sin();
        a.push(xx); a.push(y_(base + dir * h * bulge));
        b.push(xx); b.push(y_(base + dir * (h * bulge - thick * bulge)));
    }
    (a, b)
}

const SLUR_MID: f64 = 0.22;
const SLUR_END: f64 = 0.03;
fn bezier(q: &[f64], t: f64) -> (f64, f64) {
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    (a * q[0] + b * q[2] + c * q[4] + d * q[6], a * q[1] + b * q[3] + c * q[5] + d * q[7])
}
fn bezier_d(q: &[f64], t: f64) -> (f64, f64) {
    let u = 1.0 - t;
    let (a, b, c) = (3.0 * u * u, 6.0 * u * t, 3.0 * t * t);
    (a * (q[2] - q[0]) + b * (q[4] - q[2]) + c * (q[6] - q[4]), a * (q[3] - q[1]) + b * (q[5] - q[3]) + c * (q[7] - q[5]))
}
/// a slur's outline from its control points q (layout units), its origin at (ox, oy), sp pixels a space
pub(crate) fn slur_outline(q: &[f64], ox: f64, oy: f64, sp: f64) -> Vec<f64> {
    let (a, b) = slur_edges(&|x| ox + x * sp, &|y| oy + y * sp, q, sp);
    outline(&a, &b)
}
/// a slur's band: its two edges, in steps of about 3 pixels along the curve
fn slur_edges(x_: &dyn Fn(f64) -> f64, y_: &dyn Fn(f64) -> f64, q: &[f64], sp: f64) -> (Vec<f64>, Vec<f64>) {
    let (mut len, mut px, mut py) = (0.0, q[0], q[1]);
    for i in 1..=8 {
        let (x, y) = bezier(q, i as f64 / 8.0);
        len += ((x - px).powf(2.0) + (y - py).powf(2.0)).sqrt();
        px = x;
        py = y;
    }
    let steps = 12f64.max(96f64.min((len * sp / 3.0).floor())) as usize;
    let (mut a, mut b) = (Vec::new(), Vec::new());
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let (x, y) = bezier(q, t);
        let (dx, dy) = bezier_d(q, t);
        let mut n = (dx * dx + dy * dy).sqrt();
        if n < 1e-9 { n = 1.0 }
        let w = (SLUR_END + (SLUR_MID - SLUR_END) * (std::f64::consts::PI * t).sin().powf(0.7)) / 2.0;
        let (nx, ny) = (-dy / n * w, dx / n * w);
        a.push(x_(x + nx)); a.push(y_(y + ny));
        b.push(x_(x - nx)); b.push(y_(y - ny));
    }
    (a, b)
}

/// a round bracket of height h centred on yc, in [x, x + 0.4]: "(" when open
fn paren(x_: &dyn Fn(f64) -> f64, y_: &dyn Fn(f64) -> f64, x: f64, yc: f64, h: f64, open: bool) -> (Vec<f64>, Vec<f64>) {
    let (mut a, mut b) = (Vec::new(), Vec::new());
    for i in 0..=14 {
        let t = i as f64 / 14.0;
        let bulge = (std::f64::consts::PI * t).sin();
        let cx = if open { x + 0.4 - 0.34 * bulge } else { x + 0.34 * bulge };
        let th = 0.035 + 0.11 * bulge;
        let y = y_(yc - h / 2.0 + h * t);
        a.push(x_(cx - th / 2.0)); a.push(y);
        b.push(x_(cx + th / 2.0)); b.push(y);
    }
    (a, b)
}

// ---- R.draw ----

/// where and what to draw: the score's origin (pixels), pixels per space, the pixels to fill; a
/// page's line: its bars (1-based, the others' barlines left out); diff: notes whose MIDI differs
/// in red; export: as printed (hidden markings left out, the selection and everything in ink)
pub struct View {
    pub x0: f64,
    pub y0: f64,
    pub sp: f64,
    pub left: f64,
    pub right: f64,
    /// a page's line: its end, its last barline's right edge (pixels), where its staff lines, ties,
    /// slurs and lines going on to the next line stop
    pub line_right: Option<f64>,
    pub top: f64,
    pub bottom: f64,
    pub bars: Option<(usize, usize)>,
    pub diff: bool,
    pub export: bool,
}

/// the prims a view draws, in order: those meeting it (a page's line: of its bars), but those
/// shown only with Differences
fn shown(prims: &[Prim], scored: Option<&Layout>, height: f64, v: &View) -> Vec<usize> {
    let (sp, ox, oy) = (v.sp, v.x0, v.y0);
    // (a page's line: from where its bars start, nothing of the line before's. What ended a space
    // short of it showed in the header, over or under the staves the paper covers there: a ledger
    // line or a flag of its last notes)
    let l = (v.left - ox) / sp - if v.bars.is_some() { 0.0 } else { 1.0 };
    let r = (v.right - ox) / sp + 1.0;
    let t = ((v.top - oy) / sp - 1.0).max(-20.0);
    let b = ((v.bottom - oy) / sp + 1.0).min(height + 20.0);
    let mut list = visible(prims, scored, l, r, t, b);
    list.retain(|&i| {
        let p = &prims[i];
        !p.skip && !p.cont && !(p.only_diff && !v.diff) && !(v.export && p.hidden) && !matches!((p.bar, v.bars), (Some(bar), Some((b1, b2))) if bar < b1 || bar > b2)
    });
    list
}

/// prims drawn as R.draw records them (its pixel grid, no smoothing): a score's (by_bar: from its
/// bars) or a header's
/// a page line's bands as its drawing takes them (PG.line_fold), drawn whole (nothing cut off at
/// a band's edge: what comes close or collides shows): dy[i], how far up staff i's prims go (None:
/// a hidden staff's); band_dy(y), the band's at y (the others' when small: staff lines, a
/// bracket's horns); smooth(y), theirs when tall (barlines, brackets, braces), from one shown
/// staff's to the next's in between (what's above the first staff staying); hidden_at(y): y on a
/// hidden staff's part of the line (left out)
#[derive(Clone, Debug)]
pub struct Fold {
    bands: Vec<crate::pages::Band>,
    dy: Vec<Option<f64>>,
    ax: Vec<f64>,
    ad: Vec<f64>,
    gone: Vec<(f64, f64)>,
}
impl Fold {
    pub fn of(sy: &System, lay: &Layout) -> Option<Fold> {
        Some(Fold::from_bands(sy.bands.as_ref()?, sy.hidden.as_deref(), lay))
    }
    /// a line's fold from its bands and the staves it hides (PG.line_fold's arguments)
    pub fn from_bands(bands: &[crate::pages::Band], hidden: Option<&[bool]>, lay: &Layout) -> Fold {
        let tops: Vec<f64> = lay.staves.iter().map(|s| s.top).collect();
        let n = tops.len();
        let band_dy = |y: f64| bands.iter().find(|b| y < b.y2).unwrap_or(bands.last().unwrap()).dy;
        let edge = |j: usize| if j + 1 < n { (tops[j] + 4.0 + tops[j + 1]) / 2.0 } else { lay.height };
        let (mut dy, mut ax, mut ad, mut gone) = (vec![None; n], vec![tops.first().copied().unwrap_or(0.0) - 0.25], vec![0.0], Vec::new());
        for i in 0..n {
            if hidden.map_or(false, |h| h.get(i).copied().unwrap_or(false)) {
                gone.push((if i > 0 { edge(i - 1) } else { tops[0] - 1.0 }, edge(i)));
            } else {
                let d = band_dy(tops[i] + 2.0);
                dy[i] = Some(d);
                ax.push(tops[i] - 0.25);                         // (its lines' weight in it)
                ad.push(d);
                ax.push(tops[i] + 4.25);
                ad.push(d);
            }
        }
        Fold { bands: bands.to_vec(), dy, ax, ad, gone }
    }
    /// how far up staff i's prims go (None: a hidden staff's)
    pub fn staff_dy(&self, i: usize) -> Option<f64> { self.dy.get(i).copied().flatten() }
    /// how far up what's between the staves goes at y (a beam across them, by its ends' middles)
    pub fn smooth(&self, y: f64) -> f64 {
        let (ax, ad, na) = (&self.ax, &self.ad, self.ax.len());
        if y <= ax[0] { return ad[0] }
        if y >= ax[na - 1] { return ad[na - 1] }
        let (mut lo, mut hi) = (0, na - 1);
        while hi - lo > 1 {
            let mid = (lo + hi) / 2;
            if ax[mid] <= y { lo = mid } else { hi = mid }
        }
        let span = ax[hi] - ax[lo];
        if span > 0.0 { ad[lo] + (ad[hi] - ad[lo]) * (y - ax[lo]) / span } else { ad[hi] }
    }
    /// the y drawn at y on the line: y - smooth(y) turned back (not a band's, clipped at its edges)
    pub fn unsmooth(&self, y: f64) -> f64 {
        let (ax, ad, na) = (&self.ax, &self.ad, self.ax.len());
        if y <= ax[0] - ad[0] { return y + ad[0] }
        if y >= ax[na - 1] - ad[na - 1] { return y + ad[na - 1] }
        let (mut lo, mut hi) = (0, na - 1);
        while hi - lo > 1 {
            let mid = (lo + hi) / 2;
            if ax[mid] - ad[mid] <= y { lo = mid } else { hi = mid }
        }
        let (first, last) = (ax[lo] - ad[lo], ax[hi] - ad[hi]);
        if last > first { ax[lo] + (ax[hi] - ax[lo]) * (y - first) / (last - first) } else { ax[hi] }
    }
    fn hidden_at(&self, y: f64) -> bool { self.gone.iter().any(|&(a, b)| y >= a && y <= b) }
    /// a slur across the staves (staff o's) on this line: its curve made again from its ends and the
    /// chords it goes over as drawn here (L.fold_slur), in the line's y; None: an end on a hidden staff
    pub fn slur(&self, f: &layout::SlurFold, o: usize) -> Option<Vec<f64>> {
        let q = &f.q;
        let y_of = |k: usize| -> Option<f64> {
            let (y, oc, room) = (q[4 * k + 1], q[4 * k + 2], q[4 * k + 3]);
            if room != 0.0 { return Some(y - self.smooth(room)) }
            self.dy.get((o as i64 + oc as i64) as usize).copied().flatten().map(|d| y - d)
        };
        let (y1, y2) = (y_of(0)?, y_of(1)?);
        let obs: Vec<(f64, f64)> = (2..q.len() / 4).filter_map(|k| y_of(k).map(|y| (q[4 * k], y))).collect();
        let mut pts = layout::slur_base(q[0], y1, q[4], y2, f.dir, &obs);
        if let Some(off) = &f.off { for i in 0..8 { pts[i] += off.get(i).copied().unwrap_or(0.0) } }
        Some(pts)
    }
    fn band_dy(&self, y: f64) -> f64 { self.bands.iter().find(|b| y < b.y2).unwrap_or(self.bands.last().unwrap()).dy }
}

pub fn draw(prims: &[Prim], scored: Option<&Layout>, height: f64, v: &View, rec: &mut Rec, fonts: &dyn Fonts) {
    draw_folded(prims, scored, height, v, rec, fonts, None)
}

/// (fold: a page line's bands, each prim moved up with its staff, or what's across staves between theirs)
#[allow(clippy::too_many_arguments)]
pub fn draw_folded(prims: &[Prim], scored: Option<&Layout>, height: f64, v: &View, rec: &mut Rec, fonts: &dyn Fonts, fold: Option<&Fold>) {
    let (sp, ox, oy) = (v.sp, v.x0, v.y0);
    // (this prim's: how far up; 1: smooth, 2: a stem across staves: above its middle / below)
    let shift = std::cell::Cell::new((0.0f64, 0u8, 0.0f64, 0.0f64));
    let beam_d = std::cell::Cell::new(None::<(f64, f64)>);   // (a beam across staves: each end's, where the room puts its middle)
    let x_ = |x: f64| ox + x * sp;
    let y_ = |y: f64| {
        let (d, mode, pv, dn) = shift.get();
        oy + (y - match mode { 1 => fold.map_or(0.0, |f| f.smooth(y)), 2 => if y <= pv { d } else { dn }, _ => d }) * sp
    };
    let owners = scored.map_or(&[][..], |l| &l.owners[..]);
    let owner_of = |i: usize| owners.binary_search_by(|&(a, b, _)| if i < a { std::cmp::Ordering::Greater } else if i >= b { std::cmp::Ordering::Less } else { std::cmp::Ordering::Equal })
        .ok().map(|k| owners[k].2);
    // recorded for the native view: exact, on no pixel grid of its own (the view puts it on the
    // pixels of the zoom it's drawn at, B55; put on the recording's grid first, at a few pixels per
    // mm, it moved a notehead or a staff line by up to two of the view's pixels)
    let exact = true;
    let rnd = |v: f64| if exact { v } else { rnd(v) };
    let clip_line = |mut px1: f64, mut py1: f64, mut px2: f64, mut py2: f64| -> Option<(f64, f64, f64, f64)> {
        let (lft, rgt) = (v.left, v.line_right.unwrap_or(v.right));
        if px1 < px2 {
            if px2 < lft || px1 > rgt { return None }
            if px1 < lft {
                let u = (lft - px1) / (px2 - px1);
                px1 = lft;
                py1 += (py2 - py1) * u;
            }
            if px2 > rgt {
                let u = (rgt - px1) / (px2 - px1);
                px2 = rgt;
                py2 = py1 + (py2 - py1) * u;
            }
        } else if px2 < px1 {
            if px1 < lft || px2 > rgt { return None }
            if px1 > rgt {
                let u = (rgt - px1) / (px2 - px1);
                px1 = rgt;
                py1 += (py2 - py1) * u;
            }
            if px2 < lft {
                let u = (lft - px1) / (px2 - px1);
                px2 = lft;
                py2 = py1 + (py2 - py1) * u;
            }
        } else if px1 < lft || px1 > rgt {
            return None;
        }
        Some((px1, py1, px2, py2))
    };
    // the pixel grid: staff lines line_w pixels wide; PY(y): where such a line's centre falls (glyph
    // baselines too); AX: x of a point belonging to the notehead at ax
    let line_w = if exact { 0.11 * sp } else { 1f64.max(rnd(0.11 * sp)) };
    let odd = line_w % 2.0 == 1.0;
    let py = |y: f64| { let v = y_(y); if odd { v.floor() + 0.5 } else { rnd(v) } };
    let ax_ = |ax: f64, x: f64| rnd(x_(ax)) + rnd((x - ax) * sp);
    for i in shown(prims, scored, height, v) {
        let p = &prims[i];
        let mut slur_q: Option<Vec<f64>> = None;            // (a slur across staves: its curve made again on the line)
        if let Some(f) = fold {
            beam_d.set(None);
            match owner_of(i) {
                Some(o) if p.span => {                         // (a stem to a beam across staves: its note's end with
                    let s = (o as i64 + p.oc) as usize;        //  its staff, its beam's where the room puts the beam)
                    let Some(hd) = f.dy.get(s).copied().flatten() else { continue };
                    let bm = p.bm.first().copied().unwrap_or(p.y);
                    let bd = f.smooth(bm);
                    let mid = p.y + p.h / 2.0;
                    if mid < bm { shift.set((hd, 2, mid, bd)) } else { shift.set((bd, 2, mid, hd)) }
                }
                Some(o) if p.slur_fold.is_some() => {           // (a slur across staves: made again from its notes as drawn)
                    let Some(q) = f.slur(p.slur_fold.as_ref().unwrap(), o) else { continue };
                    slur_q = Some(q);
                    shift.set((0.0, 0, 0.0, 0.0));
                }
                Some(o) if p.bm.len() == 2 => {                // (a beam across staves: in its place in the room)
                    if f.dy.get((o as i64 + p.oc) as usize).copied().flatten().is_none() { continue }
                    shift.set((0.0, 0, 0.0, 0.0));
                    beam_d.set(Some((f.smooth(p.bm[0]), f.smooth(p.bm[1]))));
                }
                Some(o) => match f.dy.get((o as i64 + p.oc) as usize).copied().flatten() {
                    Some(d) => shift.set((d, 0, 0.0, 0.0)),
                    None => continue,                         // (a hidden staff's)
                },
                None if p.fy.is_some() => shift.set((f.band_dy(p.fy.unwrap()), 0, 0.0, 0.0)),   // (with its staff: its band, at fy)
                None => {
                    let y = match p.k {
                        K::Line => p.y1,
                        K::Paren => p.yc,
                        K::Poly | K::Slur => p.pts.get(1).copied().unwrap_or(0.0),
                        K::Strip => p.a.get(1).copied().unwrap_or(0.0),
                        _ => p.y,
                    };
                    if f.hidden_at(y) { continue }
                    let span = |q: &[&Vec<f64>]| {                // (how tall: small, moved whole with its band)
                        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
                        for v in q { for j in (1..v.len()).step_by(2) { lo = lo.min(v[j]); hi = hi.max(v[j]) } }
                        hi - lo
                    };
                    let h = match p.k {
                        K::Rect | K::Paren => p.h,
                        K::Line => (p.y2 - p.y1).abs(),
                        K::Poly | K::Slur => span(&[&p.pts]),
                        K::Strip => span(&[&p.a, &p.b]),
                        _ => 0.0,
                    };
                    if h <= 3.0 {
                        let r = match p.k { K::Rect => p.y + p.h / 2.0, K::Line => (p.y1 + p.y2) / 2.0, _ => y };
                        shift.set((f.band_dy(r), 0, 0.0, 0.0));
                    } else {
                        shift.set((0.0, 1, 0.0, 0.0));
                    }
                }
            }
        }
        let color = if v.export { INK } else if p.sel == Some(true) { SEL } else if p.hidden { HIDDEN } else if (p.diff == Some(true) || p.mdiff) && v.diff { DIFF } else { INK };
        rec.set(color, p.alpha.unwrap_or(1.0));
        match p.k {
            K::Glyph => {
                let gx = match p.ax { Some(ax) => ax_(ax, p.x), None => rnd(x_(p.x)) };
                let mut buf = [0u8; 4];
                rec.glyph(MUSIC_FONT, gl::EM * sp * p.scale.unwrap_or(1.0), gx, py(p.y), glyph_str(p.g, &mut buf));
            }
            K::Rect => {
                let (mut x1, mut x2) = (x_(p.x), x_(p.x + p.w));
                if let Some(ax) = p.ax { x1 = ax_(ax, p.x); x2 = ax_(ax, p.x + p.w) }
                // (a staff line running on past the line's last barline: stopped there; what the
                // paper after it leaves showing, on a line short of the page's width)
                if let Some(r) = v.line_right.filter(|&r| p.h < 0.5 && p.w > 4.0 * p.h && x1 < r) { x2 = x2.min(r) }
                let (y1, y2) = (y_(p.y), y_(p.y + p.h));
                let (wpx, hpx) = (x2 - x1, y2 - y1);
                if exact {
                    if p.flush_right && wpx <= 3.5 { rec.line_w(x2 - wpx / 2.0, y1, x2 - wpx / 2.0, y2, wpx) } else { rec.rect(x1, y1, wpx, hpx) }
                } else if hpx <= 3.5 && wpx > hpx {
                    // a horizontal line (staff and ledger lines): an even weight on the grid
                    let th = 1f64.max(rnd(hpx));
                    let cy = if th == line_w { py(p.y + p.h / 2.0) } else { (y1 + y2) / 2.0 };
                    let ix1 = rnd(x1);
                    rec.rect(ix1, rnd(cy - th / 2.0), 1f64.max(rnd(x2) - ix1), th);
                } else if wpx <= 3.5 {
                    // a vertical line (stems, barlines): an even weight, attached to its notehead
                    let tw = 1f64.max(rnd(wpx));
                    let ix = if p.ax.is_some() { x1 } else if p.flush_right { rnd(x2) - tw } else { rnd((x1 + x2) / 2.0 - tw / 2.0) };
                    let iy1 = rnd(y1);
                    rec.rect(ix, iy1, tw, 1f64.max(rnd(y2) - iy1));
                } else {
                    let (ix1, iy1) = (rnd(x1), rnd(y1));
                    rec.rect(ix1, iy1, 1f64.max(rnd(x2) - ix1), 1f64.max(rnd(y2) - iy1));
                }
            }
            K::Poly => {
                let q = &p.pts; // (beams: xa, ya, xb, yb, xb, yb2, xa, ya2)
                let xa = match p.ax1 { Some(a) => ax_(a, q[0]), None => x_(q[0]) };
                let xb = match p.ax2 { Some(a) => ax_(a, q[2]), None => x_(q[2]) };
                let (ya, yb, yb2, ya2) = match beam_d.get() {   // (across staves: each end as the room puts its middle)
                    Some((da, db)) => (oy + (q[1] - da) * sp, oy + (q[3] - db) * sp, oy + (q[5] - db) * sp, oy + (q[7] - da) * sp),
                    None => (y_(q[1]), y_(q[3]), y_(q[5]), y_(q[7])),
                };
                if (ya - yb).abs() < 0.5 {
                    let (top, bot) = (rnd(ya.min(ya2)), rnd(ya.max(ya2)));
                    rec.rect(rnd(xa), top, 1f64.max(rnd(xb) - rnd(xa)), 1f64.max(bot - top));
                } else {
                    rec.poly(&[xa, ya, xb, yb, xb, yb2, xa, ya2]);
                }
            }
            K::Tie => {
                let h = crate::layout::tie_height(p.x2 - p.x1);
                let (a, bb) = crescent(&x_, &y_, p.x1, p.y, p.x2, p.y, h, p.dir as f64, 0.18);
                fill_strip_in(rec, &a, &bb, v.left, v.line_right.unwrap_or(v.right));
            }
            K::Slur => {
                let (a, bb) = slur_edges(&x_, &y_, slur_q.as_deref().unwrap_or(&p.pts), sp);
                fill_strip_in(rec, &a, &bb, v.left, v.line_right.unwrap_or(v.right));
            }
            K::Line => {
                let Some((px1, py1, px2, py2)) = clip_line(x_(p.x1), y_(p.y1), x_(p.x2), y_(p.y2)) else { continue };
                let wpx = p.w * sp;
                if (py1 - py2).abs() < 0.01 {
                    let th = 1f64.max(rnd(wpx));
                    rec.rect(rnd(px1.min(px2)), rnd(py1 - th / 2.0), 1f64.max(rnd((px2 - px1).abs())), th);
                } else if (px1 - px2).abs() < 0.01 {
                    let tw = 1f64.max(rnd(wpx));
                    rec.rect(rnd(px1 - tw / 2.0), rnd(py1.min(py2)), tw, 1f64.max(rnd((py2 - py1).abs())));
                } else if wpx <= 1.6 {
                    rec.line(px1, py1, px2, py2);
                } else {
                    let (dx, dy) = (p.x2 - p.x1, p.y2 - p.y1);
                    let len = (dx * dx + dy * dy).sqrt();
                    let (nx, ny) = (-dy / len * p.w / 2.0, dx / len * p.w / 2.0);
                    fill_strip(rec, &[x_(p.x1 + nx), y_(p.y1 + ny), x_(p.x2 + nx), y_(p.y2 + ny)],
                               &[x_(p.x1 - nx), y_(p.y1 - ny), x_(p.x2 - nx), y_(p.y2 - ny)]);
                }
            }
            K::Strip => {
                let a: Vec<f64> = p.a.iter().enumerate().map(|(j, &c)| if j % 2 == 0 { x_(c) } else { y_(c) }).collect();
                let bb: Vec<f64> = p.b.iter().enumerate().map(|(j, &c)| if j % 2 == 0 { x_(c) } else { y_(c) }).collect();
                fill_strip(rec, &a, &bb);
            }
            K::Paren => {
                let (a, bb) = paren(&x_, &y_, p.x, p.yc, p.h, p.open);
                fill_strip(rec, &a, &bb);
            }
            K::Dyn => rec.glyph(DYN_FONT, gl::DYN_EM * sp, rnd(x_(p.x)), py(p.y), &gl::dyn_text(&p.s)),
            K::Metro => rec.glyph(METRO_FONT, gl::METRO_EM * sp, rnd(x_(p.x)), py(p.y), &gl::metro_text(&p.s)),
            K::Text => {
                let px = p.size * sp * 1.35;
                if px < 4.5 { continue } // (too small to read)
                let px = if sp >= 4.0 { 7f64.max(rnd(px)) } else { rnd(px) };
                rec.set(if p.italic || p.bold { INK } else { TEXT }, 1.0);
                let (_, th) = fonts.measure(face_name(TEXT_FONT), px * TEXT_CELL, p.bold, p.italic, "8");
                rec.text(TEXT_FONT, px * TEXT_CELL, p.bold, p.italic, rnd(x_(p.x)), rnd(y_(p.y) - th * 0.8), &p.s);
            }
        }
    }
}

// ---- a page's line, a page ----

/// where a page line's parts go (pixels at NV_K): its header (prims, width), the names' column,
/// the content's start (names and header), the image's size, the score's origin, the line's end (its
/// last barline's right edge) and where the paper after it starts
struct Geo {
    sp: f64,
    header: Option<(Vec<Prim>, f64)>,
    nw: f64,
    content: f64,
    iw: f64,
    ih: f64,
    ox: f64,
    end: f64,
    xe: f64,
}
fn geo(lay: &Layout, pg: &Pages, sy: &System) -> Geo {
    let k = NV_K;
    let sp = pg.space * k;
    let indent = lay.left;
    let header = if sy.m1 > 1 { Some(layout::margin(lay, sy.m1, sy.hidden.as_deref())) } else { None };
    let hw = header.as_ref().map(|h| h.1);
    let nw = (sy.names_w * sp).floor();
    let content = match hw { Some(w) => ((sy.names_w + indent + w) * sp).floor(), None => nw };
    let (iw, ih) = ((pg.paper.inside().0 * k).ceil(), (lay.height * sp).ceil());
    let ox = (sy.names_w + indent + hw.unwrap_or(0.0)) * sp - sy.xa * sp;
    let end_x = lay.measures.get(sy.m2.saturating_sub(1)).map_or(sy.xb, |m| sy.xb.max(m.x + m.w));
    let end = ox + end_x * sp;
    let xe = end.floor() + 8.0;
    Geo { sp, header, nw, content, iw, ih, ox, end, xe }
}
/// spaces a line's drawing reaches past its own box, above and below (PG.BLEED): markings take no
/// room (layout::staff_extent), so what sticks out of the line is drawn over the room around it
pub(crate) const BLEED: f64 = 12.0;
impl Geo {
    /// the line's height as drawn (taller with room added) and its bleed (pixels)
    fn drawn_h(&self, sy: &System) -> (f64, f64) {
        (self.ih.max((sy.h.unwrap_or(0.0) * self.sp).ceil()), (BLEED * self.sp).ceil())
    }
    /// the line's score as it's drawn (into its bleed), and its header
    fn score(&self, sy: &System, diff: bool, export: bool) -> View {
        let (lh, bleed) = self.drawn_h(sy);
        // (room by hand after the line: what's past its end, the next line's, cut off where the room starts)
        let right = self.iw - (sy.after * self.sp).floor();
        View { x0: self.ox, y0: 0.0, sp: self.sp, left: self.content, right, line_right: Some(self.end.min(self.iw)), top: -bleed, bottom: lh + bleed, bars: Some((sy.m1, sy.m2)), diff: diff && !export, export }
    }
    /// (ending where the paper over what's before the bars does, its staff lines meeting theirs)
    fn header_view(&self, export: bool) -> View {
        let hw = self.header.as_ref().map_or(0.0, |h| h.1);
        View { x0: self.content - hw * self.sp, y0: 0.0, sp: self.sp, left: self.nw, right: self.content, line_right: None, top: 0.0, bottom: self.ih, bars: None, diff: false, export }
    }
}

fn paper_bands(lay: &Layout, sy: &System, fold: Option<&Fold>, rec: &mut Rec, x: f64, w: f64, sp: f64, ph: f64) {
    if w <= 0.0 {
        return;
    }
    let mut any = false;
    for (i, st) in lay.staves.iter().enumerate() {
        if sy.hidden.as_ref().map_or(false, |h| h.get(i).copied().unwrap_or(false)) {
            continue;
        }
        let dy = fold.and_then(|f| f.dy.get(i).copied().flatten()).unwrap_or(0.0);
        let y1 = ((st.top - 1.0 - dy) * sp).floor().max(0.0);
        let y2 = ((st.top + 5.0 - dy) * sp).ceil().min(ph);
        if y2 > y1 {
            rec.rect(x, y1, w, y2 - y1);
            any = true;
        }
    }
    if !any {
        rec.rect(x, 0.0, w, ph);
    }
}

/// line sy's drawing (PV.nv_line): its score, the paper over what's before its start and after
/// its end, its header, its names; each band of it (a line hiding staves) in its place
pub fn line(lay: &Layout, pg: &Pages, sy: &System, diff: bool, fonts: &dyn Fonts) -> String {
    let mut rec = Rec::new(NV_K);
    line_into(&mut rec, lay, pg, sy, diff, false, fonts);
    rec.out
}

/// line sy drawn into rec at its offset (export: as printed, View's)
fn line_into(rec: &mut Rec, lay: &Layout, pg: &Pages, sy: &System, diff: bool, export: bool, fonts: &dyn Fonts) {
    let g = geo(lay, pg, sy);
    let sp = g.sp;
    // (a line hiding staves or spaced by hand: drawn whole, each prim with its staff, nothing cut
    // off at a band's edge: Fold)
    let fold = Fold::of(sy, lay);
    // (kept to the line's own rect, the staff lines running the score's length; taller with room
    // added, and its bleed above and below)
    let (lh, bleed) = g.drawn_h(sy);
    rec.clip(0.0, -bleed, g.iw - (sy.after * sp).floor(), lh + 2.0 * bleed);    // (short of the room by hand after it)
    draw_folded(&lay.prims, Some(lay), lay.height, &g.score(sy, diff, export), rec, fonts, fold.as_ref());
    rec.set(PAPER, 1.0);
    let ph = sy.h.map_or(g.ih, |h| (h * sp).ceil());   // (as tall as the line is drawn, not the score: B47)
    if g.content > 0.0 { paper_bands(lay, sy, fold.as_ref(), rec, 0.0, g.content, sp, ph) }
    if g.xe < g.iw { paper_bands(lay, sy, fold.as_ref(), rec, g.xe, g.iw - g.xe, sp, ph) }
    if let Some((prims, _)) = &g.header {
        draw_folded(prims, None, lay.height, &g.header_view(export), rec, fonts, fold.as_ref());
    }
    names(lay, pg, sy, sp, rec, fonts, fold.as_ref());
    rec.unclip();
}

/// What line sy shows, as a number: the same number, the same drawing (its prims' fields, places
/// from the line's start; its header's; its names, bands, staves' places; its size). Much quicker
/// than drawing it: an edit draws again only the lines whose key it changed.
pub fn line_key(lay: &Layout, pg: &Pages, sy: &System, diff: bool) -> u64 {
    let g = geo(lay, pg, sy);
    let mut h = Key::new();
    for v in [pg.space, lay.left, lay.height, sy.names_w, sy.after, sy.xb - sy.xa, g.content, g.iw, g.ih, g.xe - g.ox, g.end - g.ox] { h.f(v) }
    h.u(sy.m1 as u64);
    h.u(sy.m2 as u64);
    h.u(sy.full as u64 | (diff as u64) << 1);
    for b in sy.bands.as_deref().unwrap_or(&[]) { h.f(b.y1); h.f(b.y2); h.f(b.dy) }
    for st in &lay.staves { h.f(st.top) }
    for n in &pg.names { h.u(n.first as u64); h.u(n.last as u64); h.s(if sy.full { &n.full } else { &n.short }) }
    if let Some((prims, w)) = &g.header {
        h.f(*w);
        for i in shown(prims, None, lay.height, &g.header_view(false)) { h.prim(&prims[i], 0.0) }
    }
    h.u(u64::MAX);
    for i in shown(&lay.prims, Some(lay), lay.height, &g.score(sy, diff, false)) { h.prim(&lay.prims[i], sy.xa) }
    h.0
}

/// a quick hash of 64-bit words (a multiply-and-fold mix, wyhash's); numbers to a millionth (a line
/// moved along by a bar that got wider before it keeps its key)
struct Key(u64);
impl Key {
    fn new() -> Key { Key(0x243f_6a88_85a3_08d3) }
    fn u(&mut self, w: u64) {
        let r = ((self.0 ^ w ^ 0xa076_1d64_78bd_642f) as u128) * ((w ^ 0xe703_7ed1_a0b4_28db) as u128);
        self.0 = (r as u64) ^ ((r >> 64) as u64) ^ self.0.rotate_left(29);
    }
    fn f(&mut self, v: f64) { self.u((v * 1048576.0).round() as i64 as u64) }
    fn o(&mut self, v: Option<f64>) { match v { Some(v) => self.f(v), None => self.u(0x7ff8_dead_beef_0001) } }
    fn s(&mut self, s: &str) {
        self.u(s.len() as u64);
        for c in s.as_bytes().chunks(8) {
            let mut w = [0u8; 8];
            w[..c.len()].copy_from_slice(c);
            self.u(u64::from_le_bytes(w));
        }
    }
    fn xs(&mut self, v: &[f64], dx: f64) {
        self.u(v.len() as u64);
        for (i, &c) in v.iter().enumerate() { self.f(if i % 2 == 0 { c - dx } else { c }) }
    }
    /// a prim's every field that draws (x from dx)
    fn prim(&mut self, p: &Prim, dx: f64) {
        self.u(p.k as u64 | (p.italic as u64) << 8 | (p.open as u64) << 9 | (p.only_diff as u64) << 10 | (p.flush_right as u64) << 11
               | (p.hidden as u64) << 12 | ((p.sel == Some(true)) as u64) << 13 | ((p.diff == Some(true)) as u64) << 14
               | (p.span as u64) << 15 | (p.slur_fold.is_some() as u64) << 16 | (p.mdiff as u64) << 17);
        self.o(p.fy);
        if let Some(f) = &p.slur_fold {
            self.f(f.dir);
            for (i, &v) in f.q.iter().enumerate() { self.f(if i % 4 == 0 { v - dx } else { v }) }
        }
        self.u(p.oc as u64);
        for &v in &p.bm { self.f(v) }
        match p.k {
            K::Glyph => { self.s(p.g); self.f(p.x - dx); self.f(p.y); self.o(p.scale); self.o(p.ax.map(|a| a - dx)) }
            K::Rect => { self.f(p.x - dx); self.f(p.y); self.f(p.w); self.f(p.h); self.o(p.ax.map(|a| a - dx)) }
            K::Poly => { self.xs(&p.pts, dx); self.o(p.ax1.map(|a| a - dx)); self.o(p.ax2.map(|a| a - dx)) }
            K::Tie => { self.f(p.x1 - dx); self.f(p.x2 - dx); self.f(p.y); self.u(p.dir as u64) }
            K::Slur => self.xs(&p.pts, dx),
            K::Line => { self.f(p.x1 - dx); self.f(p.y1); self.f(p.x2 - dx); self.f(p.y2); self.f(p.w) }
            K::Strip => { self.xs(&p.a, dx); self.xs(&p.b, dx) }
            K::Paren => { self.f(p.x - dx); self.f(p.yc); self.f(p.h) }
            K::Text | K::Dyn | K::Metro => { self.s(&p.s); self.f(p.x - dx); self.f(p.y); self.f(p.size); self.u(p.italic as u64 | (p.bold as u64) << 1) }
        }
        self.o(p.alpha);
    }
}

/// a line's instrument names (PV.names: in full on the first page, abbreviated after),
/// right-aligned before its staves, each centred on its staff (a braced instrument's on its staves)
/// (fold: the line's bands, each name with its staves, a hidden instrument's left out)
fn names(lay: &Layout, pg: &Pages, sy: &System, sp: f64, rec: &mut Rec, fonts: &dyn Fonts, fold: Option<&Fold>) {
    if sy.names_w <= 0.0 { return }
    let px = 6f64.max((NAME_SIZE * sp + 0.5).floor());
    rec.set(INK, 1.0);
    let right = (sy.names_w - NAME_GAP / 2.0) * sp;
    for n in &pg.names {
        let (Some(a), Some(b)) = (lay.staves.get(n.first - 1), lay.staves.get(n.last - 1)) else { continue };
        let (da, db) = match fold {
            Some(f) => match (f.dy.get(n.first - 1).copied().flatten(), f.dy.get(n.last - 1).copied().flatten()) {
                (Some(da), Some(db)) => (da, db),
                _ => continue,
            },
            None => (0.0, 0.0),
        };
        let text = if sy.full { &n.full } else { &n.short };
        let (w, h) = fonts.measure(face_name(TEXT_FONT), px * TEXT_CELL, false, false, text);
        rec.text(TEXT_FONT, px * TEXT_CELL, false, false, (right - w).floor(), ((a.top - da + b.top - db + 4.0) / 2.0 * sp - h / 2.0).floor(), text);
    }
}

/// page i's own drawing (PV.nv_decor, 1-based): the credits at the head of page 1, its number at its foot
pub fn decor(pg: &Pages, i: usize, fonts: &dyn Fonts) -> String {
    let k = NV_K;
    let mut rec = Rec::new(k);
    if i == 1 { credits(pg, &mut rec, fonts) }
    let px = 10.0 * 4.0; // (10 points)
    rec.set([0.45, 0.45, 0.45], 1.0);
    let s = i.to_string();
    let (w, _) = fonts.measure(face_name(TEXT_FONT), px * TEXT_CELL, false, false, &s);
    rec.text(TEXT_FONT, px * TEXT_CELL, false, false, (pg.paper.w * k - w) / 2.0, (pg.paper.h - pg.paper.margin / 2.0) * k, &s);
    rec.out
}

/// the credits at the head of page 1 (PV.credits), pixels at NV_K
fn credits(pg: &Pages, rec: &mut Rec, fonts: &dyn Fonts) {
    let k = NV_K;
    let sp = pg.space * k;
    let (x1, x2, y0) = (pg.paper.margin * k, (pg.paper.w - pg.paper.margin) * k, pg.paper.margin * k);
    rec.set(INK, 1.0);
    let c = &pg.credits;
    for (key, size, y, align, bold) in &pg.credit_lines {
        let text = match *key { "part" => &c.part, "title" => &c.title, "subtitle" => &c.subtitle, "lyricist" => &c.lyricist, _ => &c.composer };
        let Some(text) = text else { continue };
        let px = (size * sp + 0.5).floor();
        if px >= 5.0 {
            let (w, h) = fonts.measure(face_name(TEXT_FONT), px * TEXT_CELL, *bold, false, text);
            let x = match *align { "center" => (x1 + x2 - w) / 2.0, "right" => x2 - w, _ => x1 };
            rec.text(TEXT_FONT, px * TEXT_CELL, *bold, false, x, y0 + y * sp - h * 0.8, text);
        }
    }
}

/// the pages as printed (export.rs's): each page's ops in points from its corner, y down
/// (the recorder's text, glyphs as "E"): the credits on page 1, each line in its place as the view
/// draws it but with hidden markings left out and everything in ink, the page's number at its foot
/// when there's more than one (9 points, grey)
pub fn export_pages(lay: &Layout, pg: &Pages, fonts: &dyn Fonts) -> Vec<String> {
    let k = NV_K;                                   // (pixels per mm: 4 per point)
    (1..=pg.count).map(|page| {
        let mut rec = Rec::new(4.0);
        if page == 1 { credits(pg, &mut rec, fonts) }
        for sy in pg.systems.iter().filter(|sy| sy.page == page) { printed_line(&mut rec, lay, pg, sy, fonts) }
        rec.offset(0.0, 0.0);
        if pg.count > 1 {
            let px = 9.0 * 4.0;
            rec.set([0.3, 0.3, 0.3], 1.0);
            let s = page.to_string();
            let (w, _) = fonts.measure(face_name(TEXT_FONT), px * TEXT_CELL, false, false, &s);
            rec.text(TEXT_FONT, px * TEXT_CELL, false, false, (pg.paper.w * k - w) / 2.0, (pg.paper.h - pg.paper.margin / 2.0) * k - px * TEXT_CELL, &s);
        }
        rec.out
    }).collect()
}

/// each line alone (pages' lines in order), in its place on its page as export_pages prints it: none of the lines
/// above and below it, nor the page's number; the first with page 1's credits over it, as the page has them (a
/// video following the lines: video.rs's Film)
pub fn export_lines(lay: &Layout, pg: &Pages, fonts: &dyn Fonts) -> Vec<String> {
    pg.systems.iter().enumerate().map(|(k, sy)| {
        let mut rec = Rec::new(4.0);
        if k == 0 && sy.page == 1 { credits(pg, &mut rec, fonts) }
        printed_line(&mut rec, lay, pg, sy, fonts);
        rec.out
    }).collect()
}

/// line sy as printed, in its place on its page
fn printed_line(rec: &mut Rec, lay: &Layout, pg: &Pages, sy: &System, fonts: &dyn Fonts) {
    let k = NV_K;
    rec.offset(pg.paper.margin * k, pg.paper.margin * k + sy.y * pg.space * k);
    line_into(rec, lay, pg, sy, false, true, fonts);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::StaffInfo;
    use crate::pages::Band;

    /// what a line's fold does to a y between the staves turned back whole, through a hidden staff's
    /// room and staves drawn closer or further apart (staff 2 of 3 hidden, the room above staff 3
    /// by hand -5, 0, 7: pages.rs's hide_bands)
    #[test]
    fn folds_turned_back() {
        let lay = Layout { staves: [5.0, 17.0, 30.0].map(|top| StaffInfo { top, ..StaffInfo::default() }).into(), height: 42.0, ..Layout::default() };
        for (y2, y3, up) in [(10.647058823529, 28.147058823529, 17.5), (13.0, 25.5, 12.5), (13.0, 25.5, 5.5)] {
            let bands = [(0.0, 5.0, 0.0), (5.0, y2, 0.0), (y3, 42.0, up)].map(|(y1, y2, dy)| Band { y1, y2, dy });
            let f = Fold::from_bands(&bands, Some(&[false, true, false]), &lay);
            for y in (-80..=240).map(|n| n as f64 / 4.0) { assert!((f.unsmooth(y - f.smooth(y)) - y).abs() < 1e-8, "{y} lost") }
        }
    }

    /// a page line ending short of the page's width (its bars laid out a little narrower than the
    /// line's room), not the score's last: its staff lines and a tie on to the next line stop at its
    /// last barline, not under the paper a little past it (as on a line as wide as the page)
    #[test]
    fn a_short_line_s_staff_lines_end_at_its_barline() {
        use crate::layout::{BarPlace, BARLINE, STAFF_LINE};
        let rect = |x: f64, y: f64, w: f64, h: f64, bar: Option<usize>| Prim { k: K::Rect, x, y, w, h, bar, ..Prim::default() };
        let mut prims: Vec<Prim> = (0..5).map(|l| rect(0.0, l as f64 - STAFF_LINE / 2.0, 200.0, STAFF_LINE, None)).collect();
        prims.extend([(1, 0.0, 60.0), (2, 60.0, 140.0)].map(|(bar, x, w): (usize, f64, f64)| rect(x + w - BARLINE, 0.0, BARLINE, 4.0, Some(bar))));
        prims.push(Prim { k: K::Tie, x1: 55.0, x2: 65.0, y: 1.5, dir: -1, ..Prim::default() });   // (bar 1's last note to bar 2's first)
        let lay = Layout { staves: vec![StaffInfo::default()], height: 4.0, width: 200.0, prims, long: vec![0, 1, 2, 3, 4, 7], by_bar: vec![vec![5, 5], vec![6, 6]],
                           measures: vec![BarPlace { x: 0.0, w: 60.0, ..BarPlace::default() }, BarPlace { x: 60.0, w: 140.0, ..BarPlace::default() }], ..Layout::default() };
        let line = |m: usize, xa: f64, xb: f64| System { m1: m, m2: m, xa, xb, ..System::default() };
        let pg = Pages { space: 1.75, systems: vec![line(1, 0.0, 60.0), line(2, 60.0, 200.0)], ..Pages::default() };
        let drawn = super::line(&lay, &pg, &pg.systems[0], false, &MockFonts);
        // (its black rects, its paper: x, right edge, height, in mm)
        let (mut black, mut ink, mut paper, mut tie) = (false, Vec::new(), Vec::new(), f64::MIN);
        for r in drawn.lines().map(|l| l.split_whitespace().collect::<Vec<_>>()) {
            let v = |i: usize| r[i].parse::<f64>().unwrap();
            match r[0] {
                "C" => black = (1..4).all(|i| v(i) < 0.1),
                "R" => if black { ink.push((v(1), v(1) + v(3), v(4))) } else { paper.push(v(1)) },
                "G" => tie = (2..r.len()).step_by(2).map(v).fold(tie, f64::max),
                _ => {}
            }
        }
        let bar = ink.iter().filter(|r| r.2 > 5.0).map(|r| r.1).fold(f64::MIN, f64::max);
        let cover = paper.iter().copied().filter(|&x| x > bar - 1.0).fold(f64::MAX, f64::min);
        assert!(bar > 0.0 && bar < 180.0 && cover > bar, "its barline at {bar}, well short of the page's width; the paper after it at {cover}");
        let ends: Vec<f64> = ink.iter().filter(|r| r.2 < 0.5).map(|r| r.1.min(cover)).collect();
        assert!(ends.len() == 5 && ends.iter().all(|&e| (e - bar).abs() < 0.01), "its staff lines to {ends:?}, its barline's edge {bar}");
        assert!(tie > bar - 1.0 && tie <= bar + 0.01, "its tie on to the next line to {tie}, its barline's edge {bar}");
    }
}
