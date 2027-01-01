//! What the window shows, read back from what its view was sent: the pages, their lines in their places, and what's
//! over them, in the window's pixels.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind { Rect, Frame, Line, Text, Tri, Circle }
/// something drawn. A rect (Frame: its outline): x, y, w, h. A line: x, y to x2, y2. A text: its cell's top left, its
/// size. A Tri: pts. A Circle: its middle, w its radius
#[derive(Clone, Debug)]
pub struct Op {
    pub kind: Kind, pub x: f64, pub y: f64, pub w: f64, pub h: f64, pub x2: f64, pub y2: f64, pub s: String, pub face: String, pub size: f64, pub italic: bool,
    pub pts: Vec<f64>, pub c: [f64; 4],
    /// drawn over the score (the ribbon, the palette, what's selected), not a part of it
    pub over: bool,
}
/// Leland's glyphs the tests look for
pub mod glyph {
    pub const BLACK: &str = "\u{E0A4}";
    pub const HALF: &str = "\u{E0A3}";
    pub const WHOLE: &str = "\u{E0A2}";
    pub const DOT: &str = "\u{E1E7}";
    pub const SHARP: &str = "\u{E262}";
    pub const FLAT: &str = "\u{E260}";
    pub const NATURAL: &str = "\u{E261}";
    pub const DOUBLE_SHARP: &str = "\u{E263}";
    pub const DOUBLE_FLAT: &str = "\u{E264}";
    pub const CLEF_G: &str = "\u{E050}";
    pub const CLEF_F: &str = "\u{E062}";
    pub const CLEF_C: &str = "\u{E05C}";
    pub const REST_WHOLE: &str = "\u{E4E3}";
    pub const REST_HALF: &str = "\u{E4E4}";
    pub const REST_QUARTER: &str = "\u{E4E5}";
    pub const REST_8TH: &str = "\u{E4E6}";
    pub const REST_16TH: &str = "\u{E4E7}";
    pub const FLAG8_UP: &str = "\u{E240}";
    pub const FLAG8_DOWN: &str = "\u{E241}";
    pub const PED: &str = "\u{E650}";
    pub const PED_UP: &str = "\u{E655}";
    pub const TRILL: &str = "\u{E566}";
    pub const FERMATA: &str = "\u{E4C0}";
}
impl Op {
    fn new(kind: Kind, c: [f64; 4], over: bool) -> Op {
        Op { kind, x: 0.0, y: 0.0, w: 0.0, h: 0.0, x2: 0.0, y2: 0.0, s: String::new(), face: String::new(), size: 0.0, italic: false, pts: vec![], c, over }
    }
    pub fn is(&self, k: Kind) -> bool { self.kind == k }
    pub fn text(&self, s: &str) -> bool { self.kind == Kind::Text && self.s == s }
    /// a notehead of the score's
    pub fn is_head(&self) -> bool { !self.over && self.is_music() && [glyph::BLACK, glyph::HALF, glyph::WHOLE].contains(&self.s.as_str()) }
    pub fn is_music(&self) -> bool { self.kind == Kind::Text && self.face == "Leland" }
    /// a glyph's baseline (its ascent under its cell's top)
    pub fn base(&self) -> f64 { self.y + metrics(&self.face).0 * self.size }
    /// the middle of a black notehead drawn there
    pub fn center(&self) -> P { (self.x + 1.18 / 2.0 * self.size / 4.0, self.base()) }
}
/// a font's ascent and descent, as parts of its size
fn metrics(face: &str) -> (f64, f64) {
    match face { "Leland" => (2.012, 2.012), "Leland Text" => (0.8, 0.381), "Arial" => (0.9053, 0.2119), "Times New Roman" => (0.8911, 0.2163), "Edwin" => (0.787, 0.213), _ => (0.9, 0.22) }
}

impl Session {
    /// what's drawn, the score afresh; the last drawn last
    pub fn ops(&self) -> Vec<Op> {
        self.win(|w| w.h += 1.0);
        self.frame();
        self.shown()
    }
    /// ...as it is, no frame run
    pub fn shown(&self) -> Vec<Op> { self.win(|w| if w.attached { read(w) } else { vec![] }) }
    pub fn texts(&self) -> Vec<Op> { self.ops().into_iter().filter(|o| o.is(Kind::Text)).collect() }
    /// how many of a glyph the score has
    pub fn count_glyph(&self, g: &str) -> usize { self.ops().iter().filter(|o| !o.over && o.is_music() && o.s == g).count() }
}

/// a colour of the editor's, by its name
pub fn colour(name: &str) -> [f64; 3] { score_core::paint::colour(name).unwrap() }
impl Op {
    pub fn colour(&self) -> [f64; 3] { [self.c[0], self.c[1], self.c[2]] }
    /// (to what the drawing's text keeps of it)
    pub fn coloured(&self, c: [f64; 3]) -> bool { self.colour().iter().zip(c).all(|(a, b)| (a - b).abs() < 0.0051) }
}
/// a line of the score as the view was sent it: its page, its place on it (mm), its drawing
#[derive(Clone, Debug, PartialEq)]
pub struct Sent { pub page: i64, pub x: f64, pub y: f64, pub id: i32, pub text: String }
impl Sent {
    /// its records, split: ["R", x, y, w, h]...
    pub fn records(&self) -> Vec<Vec<&str>> { self.text.lines().map(|l| l.split_whitespace().collect()).collect() }
    /// the numbers of the records that start so ("R", "E Leland")
    pub fn numbers(&self, what: &str) -> Vec<Vec<f64>> {
        let n = what.split(' ').count();
        self.records().iter().filter(|r| r.join(" ").starts_with(&format!("{what} "))).map(|r| r[n..].iter().filter_map(|v| v.parse().ok()).collect()).collect()
    }
    /// its texts, in a face ("Arial"; "": any)
    pub fn texts(&self, face: &str) -> Vec<String> { self.records().iter().filter(|r| (r[0] == "T" || r[0] == "E") && r[1].starts_with(face)).map(|r| unhex(r[r.len() - 1])).collect() }
    /// its staff lines' heights, from the top: the long thin rects
    pub fn staff_lines(&self) -> Vec<f64> {
        let mut ys: Vec<f64> = self.numbers("R").iter().filter(|r| r[2] > 50.0 && r[3] < 0.5).map(|r| r[1]).collect();
        ys.sort_by(f64::total_cmp);
        ys.dedup();
        ys
    }
}
pub fn unhex(h: &str) -> String { String::from_utf8_lossy(&(0..h.len()).step_by(2).filter_map(|i| u8::from_str_radix(h.get(i..i + 2)?, 16).ok()).collect::<Vec<_>>()).into_owned() }
impl Session {
    /// the lines placed on the pages, in the scene's order
    pub fn sent(&self) -> Vec<Sent> {
        self.win(|w| w.scene.lines().filter(|l| l.starts_with("I ")).map(|l| {
            let v: Vec<f64> = l.split_whitespace().skip(1).map(|v| v.parse().unwrap()).collect();
            Sent { page: v[0] as i64, x: v[1], y: v[2], id: v[3] as i32, text: w.lines.get(&(v[3] as i32)).cloned().unwrap_or_else(|| panic!("line {} never sent", v[3])) }
        }).collect())
    }
    /// what the view would draw now, as windows/score_win's offscreen::parse_dump reads it: the scene, its lines, the
    /// overlay, the view (the score's size: the view's rect) and where the score is in the window
    pub fn dump(&self) -> String {
        self.win(|w| {
            let mut out = vec!["@scene".to_string(), w.scene.clone()];
            for l in w.scene.lines().filter(|l| l.starts_with("I ")) {
                let Some(id) = l.split_whitespace().nth(4).and_then(|v| v.parse::<i32>().ok()) else { continue };
                out.push(format!("@line {id}"));
                out.push(w.lines.get(&id).cloned().unwrap_or_default());
            }
            out.push("@overlay".into());
            out.push(w.overlay.clone());
            let r = if w.rect[2] > 0 && w.rect[3] > 0 { w.rect } else { [0, 0, w.w as i32, w.h as i32] };
            out.push(format!("@view {} {} {} {} {}", w.view[0], w.view[1], w.view[2], r[2], r[3]));
            out.push(format!("@window {} {} {} {}", r[0], r[1], w.w as i32, w.h as i32));
            out.join("\n") + "\n"
        })
    }
}

#[derive(Clone, Copy)]
struct To { x: f64, y: f64, k: f64 }
fn read(w: &Window) -> Vec<Op> {
    let mut out: Vec<Op> = vec![];
    let rect = w.rect.map(f64::from);
    let scene = if rect[2] > 0.0 && rect[3] > 0.0 { w.scene.as_str() } else { "" };
    let nums = |l: &str| -> Vec<f64> { l.split_whitespace().skip(1).filter_map(|v| v.parse().ok()).collect() };
    let g = scene.lines().next().filter(|l| l.starts_with("G ")).map_or(vec![0.0, 210.0, 297.0, 24.0, 20.0, 1.0], nums);
    let (count, pw, ph, gap, pad, k) = (g[0], g[1], g[2], g[3], g[4], w.view[2] / g[5]);
    let page = pw * k;
    let row = count * page + (count - 1.0).max(0.0) * gap;
    let (left, top) = (rect[0] + pad.max((rect[2] - row) / 2.0) - w.view[0], rect[1] + pad - w.view[1]);
    let page_at = |i: f64| left + (i - 1.0) * (page + gap);
    let clip = [rect[0], rect[1], rect[0] + rect[2], rect[1] + rect[3]];
    let paper = scene.lines().find(|l| l.starts_with("W ")).map_or(vec![1.0; 3], nums);
    for i in 1..=count as usize {
        let o = Op::new(Kind::Rect, [paper[0], paper[1], paper[2], 1.0], false);
        out.push(Op { x: page_at(i as f64), y: top, w: page, h: ph * k, ..o });
    }
    let mut color = [0.0, 0.0, 0.0, 1.0];
    // (each page's own drawing: P i, then its ops)
    let (mut decor, mut within, mut n) = (String::new(), false, 1.0);
    for l in scene.lines() {
        match l.split(' ').next().unwrap_or("") {
            "P" => { emit(&mut out, &decor, To { x: page_at(n), y: top, k }, Some(clip), &mut color, false); decor.clear(); (within, n) = (true, nums(l)[0]) }
            "I" | "G" if nums(l).len() >= 4 && !(l.starts_with('G') && within && nums(l).len() > 6) => within = l.starts_with('G') && within,
            "B" | "W" | "S" if !within => {}
            _ if within => { decor += l; decor.push('\n') }
            _ => {}
        }
    }
    emit(&mut out, &decor, To { x: page_at(n), y: top, k }, Some(clip), &mut color, false);
    for l in scene.lines().filter(|l| l.starts_with("I ")) {
        let v = nums(l);
        if let Some(t) = w.lines.get(&(v[3] as i32)) { emit(&mut out, t, To { x: page_at(v[0]) + v[1] * k, y: top + v[2] * k, k }, Some(clip), &mut color, false) }
    }
    // (P i: on that page; W: in the window's pixels)
    let mut to = To { x: 0.0, y: 0.0, k: 1.0 };
    for part in w.overlay.split_inclusive('\n').collect::<Vec<_>>().chunk_by(|_, b| !b.starts_with("P ") && !b.starts_with("W\n")) {
        if part[0].starts_with("P ") { to = To { x: page_at(nums(part[0])[0]), y: top, k } }
        emit(&mut out, &part.concat(), to, None, &mut color, true);
    }
    outlines(out)
}
fn emit(out: &mut Vec<Op>, text: &str, to: To, first: Option<[f64; 4]>, color: &mut [f64; 4], over: bool) {
    let mut to = to;
    let mut clips: Vec<[f64; 4]> = first.into_iter().collect();
    for l in text.lines() {
        let t: Vec<&str> = l.split_whitespace().collect();
        let f = |i: usize| t[i].parse::<f64>().unwrap_or_else(|_| panic!("drawn: {l}"));
        let (x, y) = (|v: f64| to.x + v * to.k, |v: f64| to.y + v * to.k);
        let inside = |px: f64, py: f64| clips.last().is_none_or(|c| px >= c[0] - 0.5 && px <= c[2] + 0.5 && py >= c[1] - 0.5 && py <= c[3] + 0.5);
        let new = |k: Kind| Op::new(k, *color, over);
        match t.first().copied().unwrap_or("") {
            "C" => *color = [f(1), f(2), f(3), f(4)],
            "W" => { to = To { x: 0.0, y: 0.0, k: 1.0 }; clips.clear() }
            "P" => {}
            "K" => {
                let mut r = [x(f(1)), y(f(2)), x(f(1)) + f(3) * to.k, y(f(2)) + f(4) * to.k];
                if let Some(c) = clips.last() { r = [r[0].max(c[0]), r[1].max(c[1]), r[2].min(c[2]), r[3].min(c[3])] }
                clips.push(r);
            }
            "U" => if clips.len() > first.is_some() as usize { clips.pop(); },
            "R" => {
                let mut r = [x(f(1)), y(f(2)), x(f(1)) + f(3) * to.k, y(f(2)) + f(4) * to.k];
                if let Some(c) = clips.last() { r = [r[0].max(c[0]), r[1].max(c[1]), r[2].min(c[2]), r[3].min(c[3])] }
                if clips.is_empty() || (r[2] > r[0] && r[3] > r[1]) { out.push(Op { x: r[0], y: r[1], w: r[2] - r[0], h: r[3] - r[1], ..new(Kind::Rect) }) }
            }
            "L" => {
                let o = Op { x: x(f(1)), y: y(f(2)), x2: x(f(3)), y2: y(f(4)), ..new(Kind::Line) };
                if inside((o.x + o.x2) / 2.0, (o.y + o.y2) / 2.0) { out.push(o) }
            }
            "E" | "T" => {
                let face = t[1].replace('_', " ");
                let hex = t.get(7).copied().unwrap_or("");
                let s = unhex(hex);
                let size = f(2) * to.k;
                let up = if t[0] == "E" { size * metrics(&face).0 } else { 0.0 };
                let o = Op { x: x(f(5)), y: y(f(6)) - up, s, size, italic: t[4] == "1", ..new(Kind::Text) };
                let mid = o.y + size * if face == "Leland" { 2.012 } else { 0.5 };
                if inside(o.x + size * 0.25, mid) { out.push(Op { face, ..o }) }
            }
            "G" => {
                let pts: Vec<f64> = (2..t.len()).map(|i| if i % 2 == 0 { x(f(i)) } else { y(f(i)) }).collect();
                shape(out, pts, &new, &inside);
            }
            _ => {}
        }
    }
}
/// a filled outline as what it is: a stroke (thin, four corners), a circle, a curve's strip in its pieces, else itself
fn shape(out: &mut Vec<Op>, p: Vec<f64>, new: &dyn Fn(Kind) -> Op, inside: &dyn Fn(f64, f64) -> bool) {
    let d = |a: usize, b: usize| (p[a] - p[b]).hypot(p[a + 1] - p[b + 1]);
    let n = p.len();
    if n == 8 && d(0, 6) < 3.0 && d(2, 4) < 3.0 {
        let o = Op { x: (p[0] + p[6]) / 2.0, y: (p[1] + p[7]) / 2.0, x2: (p[2] + p[4]) / 2.0, y2: (p[3] + p[5]) / 2.0, ..new(Kind::Line) };
        if inside((o.x + o.x2) / 2.0, (o.y + o.y2) / 2.0) { out.push(o) }
        return
    }
    if n >= 24 {
        let (cx, cy) = p.chunks(2).fold((0.0, 0.0), |a, q| (a.0 + q[0] / (n / 2) as f64, a.1 + q[1] / (n / 2) as f64));
        let r = (p[0] - cx).hypot(p[1] - cy);
        if p.chunks(2).all(|q| ((q[0] - cx).hypot(q[1] - cy) - r).abs() <= 0.6) {
            if inside(cx, cy) { out.push(Op { x: cx, y: cy, w: r, ..new(Kind::Circle) }) }
            return
        }
    }
    let mut tri = |pts: Vec<f64>| if inside(pts[0], pts[1]) { out.push(Op { x: pts[0], y: pts[1], pts, ..new(Kind::Tri) }) };
    if n >= 12 && n % 4 == 0 {
        for j in (0..n / 2 - 2).step_by(2) {
            let (b1, b2) = (n - j - 2, n - j - 4);
            tri(vec![p[j], p[j + 1], p[j + 2], p[j + 3], p[b2], p[b2 + 1], p[b1], p[b1 + 1]]);
        }
    } else { tri(p) }
}
/// four edges of a pixel, or four lines, closing a rectangle one after another: a box's outline
fn outlines(ops: Vec<Op>) -> Vec<Op> {
    let (mut out, mut i) = (Vec::with_capacity(ops.len()), 0);
    while i < ops.len() {
        if let [a, b, c, d, ..] = &ops[i..] {
            let same = |k: Kind| [a, b, c, d].iter().all(|o| o.kind == k && o.c == a.c);
            if same(Kind::Rect) && a.h == 1.0 && b.h == 1.0 && c.w == 1.0 && d.w == 1.0 && a.x == b.x && a.w == b.w && a.x == c.x && a.y == c.y && c.y == d.y && c.h == d.h
                && (d.x + 1.0 - a.x - a.w).abs() < 0.01 && (b.y + 1.0 - a.y - c.h).abs() < 0.01 {
                out.push(Op { kind: Kind::Frame, h: c.h, ..a.clone() });
                i += 4;
                continue
            }
            if same(Kind::Line) {
                let (xs, ys) = ([a, b, c, d].map(|o| [o.x, o.x2]).concat(), [a, b, c, d].map(|o| [o.y, o.y2]).concat());
                let (min, max) = (|v: &[f64]| v.iter().copied().fold(f64::MAX, f64::min), |v: &[f64]| v.iter().copied().fold(f64::MIN, f64::max));
                let (x0, x1, y0, y1) = (min(&xs), max(&xs), min(&ys), max(&ys));
                let edge = |o: &&Op| (o.x == o.x2 && (o.x == x0 || o.x == x1)) || (o.y == o.y2 && (o.y == y0 || o.y == y1));
                if x1 > x0 && y1 > y0 && [a, b, c, d].iter().all(edge) {
                    out.push(Op { kind: Kind::Frame, x: x0, y: y0, w: x1 - x0, h: y1 - y0, ..a.clone() });
                    i += 4;
                    continue
                }
            }
        }
        out.push(ops[i].clone());
        i += 1;
    }
    out
}
