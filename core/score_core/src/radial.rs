//! The radial note menu (hold the right button on a note: score/radial.lua and
//! score/radial_icons.lua), stage 3's phase 5.1 (docs/HOSTS.md): its arrangement (which group on
//! which page, each group's default, the choices brought near their group), what the mouse is over,
//! and the drawing as shapes (paint.rs's), its icons included. radial_view.rs holds it while it's open.
//!
//! The drawing follows the Lua's (gone since 2026-12-11) call by call, its arithmetic in the same order; but
//! where a notehead's ink is (for the note values' stems) comes from the font's metrics, the native view
//! drawing it as large as it is (gfx's fonts, hinted, were measured by the script).

use std::f64::consts::PI;

use serde_json::{json, Value};

use crate::glyphs::{dyn_adv, glyph};
use crate::layout::{BEAM_GAP, FLAG_SCALE};
use crate::render::Fonts;

const TAU: f64 = PI * 2.0;

/// the most of the outer ring a choice takes: the choices are a fan around their group's direction
/// instead of the whole circle, so none is far from it
const STEP: f64 = 24.0 * PI / 180.0;
/// how much of a move has to be away from the centre to count as heading for the choices (towards)
const OUTWARD: f64 = 0.25;

/// a choice: its id and label (the label's shortcut, after a tab, already taken off)
#[derive(Debug, Clone, PartialEq)]
pub struct Entry { pub id: Option<String>, pub label: String }

/// a group of the menu: a choice of its own (no children) or a group of choices
#[derive(Debug, Clone, PartialEq)]
pub struct Group { pub id: Option<String>, pub label: String, pub children: Option<Vec<Entry>> }

/// what the mouse is over: the group itself (a group without choices), or a choice (by its place
/// in the group's arranged choices, from 1)
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hover { Group, Choice(usize) }

/// the page a group goes on: 1 (no modifier) the usual ones, 3 (Shift) the note's structure and
/// engraving, 2 (Ctrl) the rest: expression, text and playback (RAD's FIRST and THIRD)
fn page_of(g: &Group) -> usize {
    const FIRST: &[&str] = &["Articulation", "Technique", "Clef from here", "Dynamic", "Stem", "Alterations", "Note value", "Drum", "Notehead"];
    const THIRD: &[&str] = &["Beam", "Voice", "8va / 8vb", "Respell (enharmonic)", "Tie to the next note", "Untie", "Delete",
                             "Cross to the other staff"];
    if g.id.as_deref().is_some_and(|id| FIRST.contains(&id)) { 1 } else if THIRD.contains(&g.label.as_str()) { 3 } else { 2 }
}

/// a group's default choice by its id (RAD's DEFAULT)
fn default_of(id: Option<&str>) -> Option<&'static str> {
    match id? {
        "Articulation" => Some("Staccato"),
        "Technique" => Some("pizz."),
        "Dynamic" => Some("ff"),
        "Stem" => Some("Automatic"),
        "Alterations" => Some("Natural"),
        "Note value" => Some("Quarter"),
        _ => None,
    }
}

/// the choices put in the middle of their group's fan, in this order (RAD's NEAR)
fn near_of(id: Option<&str>) -> Option<&'static [&'static str]> {
    match id? { "Clef from here" => Some(&["Treble", "Bass"]), _ => None }
}

/// Lua 5.4's float a % b
fn lua_mod(a: f64, b: f64) -> f64 {
    let m = a % b;
    if m != 0.0 && ((m > 0.0) != (b > 0.0)) { m + b } else { m }
}

/// the sector of count (from 1) an angle is in, the first centred straight up (RAD's sector); None
/// where the Lua's index is no entry
fn sector(angle: f64, count: usize) -> Option<usize> {
    if count == 0 { return None }
    let c = count as f64;
    let k = (lua_mod(angle + PI / 2.0 + PI / c, TAU) / TAU * c).floor();
    if k.is_finite() && k >= 0.0 && (k as usize) < count { Some(k as usize + 1) } else { None }
}

/// the menu where it opened: its groups as given, where it is, its rings, its pages (groups by
/// index), each group's choices in their arranged order (their indices as given) and its default
/// (its place in that order, from 1)
#[derive(Debug, Clone)]
pub struct Menu {
    pub groups: Vec<Group>,
    pub x: f64,
    pub y: f64,
    pub scale: f64,
    pub inner: f64,
    pub middle: f64,
    pub outer: f64,
    /// the caption's middle: the menu's, or as near as the window lets it be
    pub caption_x: f64,
    pub pages: [Vec<usize>; 3],
    pub order: Vec<Vec<usize>>,
    pub default: Vec<Option<usize>>,
}

/// the drawing area the menu fits in
#[derive(Debug, Clone, Copy)]
pub struct Bounds { pub left: f64, pub top: f64, pub right: f64, pub bottom: f64 }

/// half the caption's width
const CAPTION: f64 = 144.0;

/// Lua's math.min / math.max over several numbers (the first kept on ties and NaNs)
fn lmin(v: &[f64]) -> f64 { v[1..].iter().fold(v[0], |m, &x| if x < m { x } else { m }) }
fn lmax(a: f64, b: f64) -> f64 { if b > a { b } else { a } }

impl Menu {
    /// RAD.open: the menu opened at x, y (scale: the UI's; nil 1), fitted in bounds
    pub fn open(groups: Vec<Group>, x: f64, y: f64, scale: Option<f64>, b: Bounds) -> Menu {
        let s = lmin(&[scale.unwrap_or(1.0), (b.right - b.left) / 288.0, (b.bottom - b.top) / 268.0]);
        let radius = 120.0 * s;
        let mx = lmax(b.left + radius, lmin(&[b.right - radius, x]));
        let my = lmax(b.top + radius, lmin(&[b.bottom - radius - 28.0 * s, y]));
        let caption_x = lmax(b.left + CAPTION * s, lmin(&[b.right - CAPTION * s, mx]));
        let mut pages: [Vec<usize>; 3] = Default::default();
        let mut order = Vec::new();
        let mut default = Vec::new();
        for (gi, g) in groups.iter().enumerate() {
            pages[page_of(g) - 1].push(gi);
            let n = g.children.as_ref().map_or(0, Vec::len);
            order.push((0..n).collect::<Vec<_>>());
            // (always the group's own default, its first choice when it has none; the last match kept)
            let mut d = if n > 0 { Some(0) } else { None };
            if let Some(ch) = &g.children {
                let want = default_of(g.id.as_deref());
                for (ci, e) in ch.iter().enumerate() {
                    if e.id.as_deref() == want { d = Some(ci) }
                }
            }
            default.push(d);
        }
        let mut m = Menu { groups, x: mx, y: my, scale: s, inner: 22.0 * s, middle: 68.0 * s, outer: radius, caption_x,
                           pages, order, default: Vec::new() };
        for gi in 0..m.groups.len() {
            if let (Some(_), Some(near)) = (m.children(gi), near_of(m.groups[gi].id.as_deref())) { m.order[gi] = m.bring_near(gi, near) }
        }
        // (the default as a place in the arranged order)
        m.default = default.iter().enumerate()
            .map(|(gi, d)| d.and_then(|ci| m.order[gi].iter().position(|&c| c == ci).map(|p| p + 1)))
            .collect();
        m
    }

    /// RAD's bring_near: the group's choices with the named ones in the places nearest its fan's middle
    fn bring_near(&self, gi: usize, near: &[&str]) -> Vec<usize> {
        let ch = self.groups[gi].children.as_ref().unwrap();
        let n = ch.len();
        let mut slots: Vec<(usize, f64)> = (1..=n).map(|j| (j, (j as f64 - (n + 1) as f64 / 2.0).abs())).collect();
        slots.sort_by(|p, q| if p.1 != q.1 { p.1.partial_cmp(&q.1).unwrap_or(std::cmp::Ordering::Equal) } else { p.0.cmp(&q.0) });
        let mut out: Vec<Option<usize>> = vec![None; n + 1];
        let mut placed = vec![false; n];
        let mut k = 0;
        for label in near {
            if let Some(ci) = (0..n).find(|&ci| ch[ci].label == *label && !placed[ci]) {
                out[slots[k].0] = Some(ci);
                placed[ci] = true;
                k += 1;
            }
        }
        let mut j = 1;
        for ci in 0..n {
            if !placed[ci] {
                while out[j].is_some() { j += 1 }
                out[j] = Some(ci);
            }
        }
        out.into_iter().skip(1).flatten().collect()
    }

    fn children(&self, gi: usize) -> Option<&Vec<Entry>> { self.groups[gi].children.as_ref() }

    /// a group's direction: the middle of its sector on its page
    pub fn group_angle(&self, gi: usize) -> f64 {
        let page = &self.pages[page_of(&self.groups[gi]) - 1];
        let i = page.iter().position(|&g| g == gi).unwrap_or(0);
        -PI / 2.0 + i as f64 * TAU / page.len().max(1) as f64
    }

    /// a group's fan: its middle's direction, the angle each choice takes and which way they go: clockwise,
    /// but the other way in the lower half (they read from left to right in both)
    fn fan(&self, gi: usize) -> (f64, f64, f64) {
        let mid = self.group_angle(gi);
        let n = self.children(gi).map_or(0, Vec::len).max(1);
        (mid, STEP.min(TAU / n as f64), if mid.sin() > 1e-9 { -1.0 } else { 1.0 })
    }

    /// the direction of a group's choice at a place in its arranged order (from 1)
    pub fn choice_angle(&self, gi: usize, pos: usize) -> f64 {
        let (mid, step, way) = self.fan(gi);
        let n = self.children(gi).map_or(0, Vec::len);
        mid + way * (pos as f64 - (n + 1) as f64 / 2.0) * step
    }

    /// the place of a group's choice in a direction; None beside its fan
    fn choice_at(&self, gi: usize, angle: f64) -> Option<usize> {
        let (mid, step, way) = self.fan(gi);
        let n = self.children(gi)?.len();
        let k = ((lua_mod(angle - mid + PI, TAU) - PI) * way / step + n as f64 / 2.0).floor();
        // (a full circle's two ends meet)
        let k = if k == n as f64 && n as f64 * step > TAU - 1e-9 { 0.0 } else { k };
        if k >= 0.0 && (k as usize) < n { Some(k as usize + 1) } else { None }
    }

    /// whether the mouse, going from one place to another, is heading for the choices of a group: away from
    /// the centre, out of the groups' ring's innermost third, to somewhere in its fan
    pub fn towards(&self, gi: usize, from: (f64, f64), to: (f64, f64)) -> bool {
        let (px, py) = (to.0 - self.x, to.1 - self.y);
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let (r, d) = (px.hypot(py), dx.hypot(dy));
        if d == 0.0 || r < self.inner + (self.middle - self.inner) / 3.0 { return false }
        let (dx, dy) = (dx / d, dy / d);
        let out = px * dx + py * dy;
        if out < OUTWARD * r { return false }
        let ring = (self.middle + self.outer) / 2.0;
        let t = -out + (out * out - r * r + ring * ring).max(0.0).sqrt();
        self.choice_at(gi, (py + t * dy).atan2(px + t * dx)).is_some()
    }

    /// a group's choice at a place in its arranged order (from 1)
    fn choice(&self, gi: usize, pos: usize) -> Option<&Entry> {
        let ci = *self.order[gi].get(pos.checked_sub(1)?)?;
        self.children(gi)?.get(ci)
    }
}

/// what the menu shows: its page (1 to 3), the group the mouse chose (an index into the groups) and
/// what it is over
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct State { pub page: usize, pub group: Option<usize>, pub hover: Option<Hover> }

/// RAD.update: the mouse at x, y, Ctrl and Shift held; heading: for the choices of the group chosen
/// (towards), which stays while the mouse crosses another on its way, nothing under it there
pub fn update(m: &Menu, st: State, x: f64, y: f64, ctrl: bool, shift: bool, heading: bool) -> State {
    let page = if shift { 3 } else if ctrl { 2 } else { 1 };
    let mut s = st;
    if page != s.page { s = State { page, group: None, hover: None } }
    let (dx, dy) = (x - m.x, y - m.y);
    let (distance, angle) = ((dx * dx + dy * dy).sqrt(), dy.atan2(dx));
    let groups = &m.pages[s.page - 1];
    s.hover = None;
    if distance < m.inner { s.group = None; return s }
    if groups.is_empty() { return s }
    if distance <= m.middle {
        let over = sector(angle, groups.len()).map(|k| groups[k - 1]);
        if heading && s.group.is_some() && over != s.group { return s }
        s.group = over;
        s.hover = s.group.map(|gi| m.default[gi].map_or(Hover::Group, Hover::Choice));
    } else if distance <= m.outer {
        // (the group kept while crossing into its choices' ring, whatever the angle)
        if let Some(gi) = s.group { s.hover = m.choice_at(gi, angle).map(Hover::Choice) }
    }
    s
}

// ---- drawing ----

/// the shapes (paint.rs's): ["tri", x1, y1, x2, y2, x3, y3, colour]; ["poly",
/// colour, x1, y1, ...] (gfx.triangle with more points); ["line", x1, y1, x2, y2, colour, aa];
/// ["circle", x, y, r, colour, fill, aa]; ["rect", x, y, w, h, colour]; ["text", x, y, s, size,
/// colour, face, flags]; ["glyph", x, y, name, pixels per space, colour]; ["dyn", x, y, name, pixels
/// per space, colour, true] (y: the baseline)
struct Pen<'a> {
    out: Vec<Value>,
    fonts: &'a dyn Fonts,
    /// the colour set (gfx.set's): each shape carries it
    c: &'static str,
}

impl Pen<'_> {
    fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64) { self.out.push(json!(["line", x1, y1, x2, y2, self.c, 1])) }
    fn tri(&mut self, p: [f64; 6]) { self.out.push(json!(["tri", p[0], p[1], p[2], p[3], p[4], p[5], self.c])) }
    fn circle(&mut self, x: f64, y: f64, r: f64, fill: i64, aa: Option<i64>) {
        self.out.push(json!(["circle", x, y, r, self.c, fill, aa]))
    }
    fn glyph(&mut self, name: &str, x: f64, y: f64, sp: f64) { self.out.push(json!(["glyph", x, y, name, sp, self.c])) }
    /// the columns a glyph covers at sp, the first and the last, in pixels from its place
    fn ink_x(&self, name: &str, sp: f64) -> (f64, f64) {
        let (g, round) = (glyph(name), |v: f64| (v * sp + 0.5).floor());
        (round(g.x0), round(g.x0).max(round(g.x1) - 1.0))
    }
}

/// RAD's wedge: a ring's sector from angle a to b, low to high, with a gap a constant number of
/// pixels wide along its sides
fn wedge(pen: &mut Pen, m: &Menu, a: f64, b: f64, low: f64, high: f64) {
    let gap = 1.5 * m.scale;
    let (low_a, low_b) = (a + gap / low, b - gap / low);
    let (high_a, high_b) = (a + gap / high, b - gap / high);
    let steps = 2f64.max(((b - a) * high / 3.0).ceil()) as i64;
    let sf = steps as f64;
    for i in 0..steps {
        let (i0, i1) = (i as f64, (i + 1) as f64);
        let (l1, l2) = (low_a + (low_b - low_a) * i0 / sf, low_a + (low_b - low_a) * i1 / sf);
        let (h1, h2) = (high_a + (high_b - high_a) * i0 / sf, high_a + (high_b - high_a) * i1 / sf);
        let (x1, y1) = (m.x + low * l1.cos(), m.y + low * l1.sin());
        let (x2, y2) = (m.x + high * h1.cos(), m.y + high * h1.sin());
        let (x3, y3) = (m.x + high * h2.cos(), m.y + high * h2.sin());
        let (x4, y4) = (m.x + low * l2.cos(), m.y + low * l2.sin());
        pen.tri([x1, y1, x2, y2, x3, y3]);
        pen.tri([x1, y1, x3, y3, x4, y4]);
        pen.line(x2, y2, x3, y3);
        pen.line(x1, y1, x4, y4);
    }
    pen.line(m.x + low * low_a.cos(), m.y + low * low_a.sin(), m.x + high * high_a.cos(), m.y + high * high_a.sin());
    pen.line(m.x + low * low_b.cos(), m.y + low * low_b.sin(), m.x + high * high_b.cos(), m.y + high * high_b.sin());
}

/// RAD's label: text centred on x, y in Arial at size, shortened to width with ".."
fn label(pen: &mut Pen, text: &str, x: f64, y: f64, width: f64, size: f64) {
    let measure = |s: &str| pen.fonts.measure("Arial", size, false, false, s);
    let mut shown = text.to_string();
    while !shown.is_empty() && measure(&shown).0 > width { shown.pop(); }
    if shown != text {
        shown.pop();
        shown.pop();
        shown.push_str("..");
    }
    let (w, h) = measure(&shown);
    pen.out.push(json!(["text", x - w / 2.0, y - h / 2.0, shown, size, pen.c, "Arial"]));
}

/// the techniques' short names (radial_icons' TECHNIQUES)
fn technique(name: &str) -> &str {
    match name {
        "arco / ord." => "arco", "col legno" => "c.l.", "sul tasto" => "s.t.", "sul ponticello" => "s.p.",
        "flutter-tongue" => "flz.", "let ring" => "l.v.", "let ring off (ord.)" => "ord.", "con sord. / stopped" => "+",
        "open / senza sord." => "○", "straight mute" => "str.", "cup mute" => "cup", "bucket mute" => "bkt.",
        "harmon mute" => "harm.", "plunger" => "plg.", "senza vib." => "s.v.", "molto vib." => "m.v.",
        _ => name,
    }
}

/// a choice drawn as a music glyph (radial_icons' GLYPHS)
fn glyph_of(name: &str) -> Option<&'static str> {
    Some(match name {
        "Staccato" => "augDot", "Staccatissimo" => "staccatissimoAbove", "Tenuto" => "tenuto", "Accent" => "accent",
        "Marcato" => "marcatoUp", "Treble" => "clefG", "Bass" => "clefF", "Alto" | "Tenor" => "clefC",
        "Trill" => "ornamentTrill", "Turn" => "ornamentTurn", "Sharp" => "sharp", "Flat" => "flat", "Natural" => "natural",
        "Double sharp" => "doubleSharp", "Double flat" => "doubleFlat", "Mordent (upper)" => "ornamentMordent",
        "Mordent (lower)" => "ornamentMordentLower",
        _ => return None,
    })
}

const ITALIC: i64 = b'i' as i64;

/// radial_icons' I.draw: a choice's icon centred on x, y, size pixels across, in the text's colour
fn icon(pen: &mut Pen, group: Option<&str>, name: &str, x: f64, y: f64, size: f64) {
    let half = size / 2.0;
    let group = group.unwrap_or("\u{0}");
    let line = |pen: &mut Pen, x1: f64, y1: f64, x2: f64, y2: f64| pen.line(x + x1 * half, y + y1 * half, x + x2 * half, y + y2 * half);
    let text = |pen: &mut Pen, s: &str, face: Option<&str>, flags: i64| {
        let face = face.unwrap_or("Arial");
        let italic = flags == ITALIC;
        let mut px = lmax(7.0, size * 0.65);
        let (mut w, mut h) = pen.fonts.measure(face, px, false, italic, s);
        if w > size * 1.7 {
            px = lmax(6.0, size * 0.65 * size * 1.7 / w);
            (w, h) = pen.fonts.measure(face, px, false, italic, s);
        }
        pen.out.push(json!(["text", x - w / 2.0, y - h / 2.0, s, px, pen.c, face, flags]));
    };
    let fit = |pen: &mut Pen, g: &str, width: Option<f64>, height: Option<f64>| {
        let m = glyph(g);
        let sp = lmin(&[width.unwrap_or(size) / (m.x1 - m.x0), height.unwrap_or(size) / (m.y1 - m.y0), size / 2.0]);
        pen.glyph(g, x - (m.x0 + m.x1) * sp / 2.0, y + (m.y0 + m.y1) * sp / 2.0, sp);
    };
    let cross = |pen: &mut Pen| { line(pen, -0.55, -0.55, 0.55, 0.55); line(pen, -0.55, 0.55, 0.55, -0.55) };
    let arrow = |pen: &mut Pen, dir: f64| {
        line(pen, 0.0, -0.8, 0.0, 0.8);
        line(pen, 0.0, dir * 0.8, -0.4, dir * 0.35);
        line(pen, 0.0, dir * 0.8, 0.4, dir * 0.35);
    };
    let note = |pen: &mut Pen, dx: f64, down: bool| {
        let (hx, hy) = (x + dx * half, y + (if down { -0.4 } else { 0.6 }) * half);
        let sp = size / 5.0;
        pen.glyph("noteheadBlack", hx - 0.65 * sp, hy, sp);
        let sx = hx + (if down { -0.65 } else { 0.65 }) * sp;
        pen.line(sx, hy, sx, hy + (if down { 1.0 } else { -1.0 }) * size * 0.75);
    };
    let has = |s: &str| name.contains(s);
    if let Some(g) = glyph_of(name) {
        let k = if name == "Treble" { 1.4 } else { 1.0 };       // (GROW: the tall, narrow treble clef)
        fit(pen, g, Some(size * k), Some(size * k));
        if name == "Tenor" { line(pen, -0.8, -0.45, 0.8, -0.45) }   // (its staff line: tenor, not alto)
    } else if group == "Note value" {
        if name == "Dotted" || name == "Double dotted" {
            let count = if name == "Double dotted" { 2 } else { 1 };
            let (sp, dot) = (size / 2.0, glyph("augDot"));
            for i in 1..=count {
                pen.glyph("augDot", x + (i as f64 - (count + 1) as f64 / 2.0) * 0.65 * sp - (dot.x0 + dot.x1) * sp / 2.0,
                          y + (dot.y0 + dot.y1) * sp / 2.0, sp);
            }
        } else if name == "Whole" {
            fit(pen, "noteheadWhole", None, None)
        } else {
            let flags: i64 = match name { "Eighth" => 1, "Sixteenth" => 2, "Thirty-second" => 3, "Sixty-fourth" => 4, _ => 0 };
            let sp = size / (2.6 + 0.75 * 3.0 + 0.52);
            let head = if name == "Half" { "noteheadHalf" } else { "noteheadBlack" };
            let (left, right) = pen.ink_x(head, sp);
            let stem = (2.6 + 0.75 * (flags - 1).max(0) as f64) * sp;
            let tip = (y - (stem + 0.52 * sp) / 2.0 + 0.5).floor();
            let hy = (tip + stem + 0.5).floor();
            let hx = (x - (left + right + 1.0) / 2.0 + 0.5).floor();
            let sw = lmax(1.0, (0.12 * sp + 0.5).floor());
            let sx = hx + right + 1.0 - sw;
            pen.glyph(head, hx, hy, sp);
            pen.out.push(json!(["rect", sx, tip, sw, hy - tip, pen.c]));
            let flag_sp = sp * FLAG_SCALE;
            let flag_y = |g: &str, n: i64| tip + (n - 1) as f64 * BEAM_GAP * sp + glyph(g).y1 * flag_sp;
            if flags == 1 {
                pen.glyph("flag8Up", sx, flag_y("flag8Up", 1), flag_sp);
            } else if flags > 1 {
                for n in 1..=flags - 2 { pen.glyph("flag8Up", sx, flag_y("flag8Up", n), flag_sp) }
                pen.glyph("flag16Up", sx, flag_y("flag16Up", flags - 1), flag_sp);
            }
        }
    } else if group == "Dynamic" {
        let mut sp = size * 0.33;
        let mut w = 0.0;
        for b in name.bytes() {                                       // (the Lua's gmatch("."): byte by byte)
            let adv = if b < 128 { dyn_adv(b as char) } else { None };
            w += adv.unwrap_or(1.0) * sp;
        }
        if w > size * 1.6 { sp = sp * size * 1.6 / w; w = size * 1.6 }
        pen.out.push(json!(["dyn", x - w / 2.0, y + 0.6 * sp, name, sp, pen.c, true]));
    } else if has("Clear") || name.starts_with("Remove") || name.starts_with("None") || name == "Delete" {
        cross(pen)                                                   // (8va / 8vb's "None (remove the line)" too)
    } else if has("Flip") {
        line(pen, -0.35, -0.8, -0.35, 0.8); line(pen, 0.35, -0.8, 0.35, 0.8);
        line(pen, -0.35, -0.8, -0.7, -0.4); line(pen, 0.35, 0.8, 0.7, 0.4);
    } else if group == "Notehead" {
        let head = crate::drums::HEADS.iter().find(|h| h.2 == name).and_then(|h| h.1).unwrap_or("");
        fit(pen, crate::drums::glyph_of(head, crate::theory::TPQ), Some(size * 0.8), None)
    } else if group == "Stem" {
        if name == "Automatic" { note(pen, -0.5, false); note(pen, 0.5, true) } else { note(pen, 0.0, name == "Down") }
    } else if name == "harmonics" {
        line(pen, 0.0, -0.65, 0.45, 0.0); line(pen, 0.45, 0.0, 0.0, 0.65);
        line(pen, 0.0, 0.65, -0.45, 0.0); line(pen, -0.45, 0.0, 0.0, -0.65);
    } else if name == "snap pizz." {
        pen.circle(x, y, size * 0.25, 0, None);
        line(pen, 0.0, -0.9, 0.0, 0.0);
    } else if group == "Technique" || group == "Mute" || group == "Vibrato" {
        text(pen, technique(name), Some("Times New Roman"), ITALIC)
    } else if name == "cresc. (text)" || name == "decresc. (text)" {    // (a hairpin written as text)
        text(pen, name.split(' ').next().unwrap_or(""), Some("Times New Roman"), ITALIC)
    } else if has("Crescendo") || has("Diminuendo") {
        let d = if has("Crescendo") { 1.0 } else { -1.0 };
        line(pen, -d * 0.8, 0.0, d * 0.8, -0.45);
        line(pen, -d * 0.8, 0.0, d * 0.8, 0.45);
    } else if has("Pedal") {
        fit(pen, "pedalPed", Some(size * 1.5), None)
    } else if has("Slur") || has("Tie") || name == "Untie" {
        for i in 0..16 {
            let (a, b) = (PI + i as f64 * PI / 16.0, PI + (i + 1) as f64 * PI / 16.0);
            line(pen, a.cos() * 0.85, a.sin() * 0.55, b.cos() * 0.85, b.sin() * 0.55);
        }
    } else if name == "Cross to the other staff" {
        arrow(pen, 1.0); arrow(pen, -1.0)                            // (either way: 205)
    } else if has("Respell") {
        fit(pen, "sharp", None, None)
    } else if group == "Tremolo" && has("Fingered") {
        // (two notes' heads and stems, the strokes between the stems)
        let count = name.chars().find(char::is_ascii_digit).map_or(1, |c| c as i64 - '0' as i64);
        for dx in [-0.62, 0.62] {
            pen.glyph("noteheadBlack", x + (dx + 0.1) * half - 1.3 * size / 7.0, y + 0.62 * half, size / 7.0);
            line(pen, dx + 0.1, 0.62, dx + 0.1, -0.75);
        }
        let (t, step) = (0.2 * half, 0.34 * half);
        for n in 0..count {
            let cy = y - 0.5 * half + n as f64 * step;
            let (x1, x2) = (x - 0.32 * half, x + 0.52 * half);
            pen.out.push(json!(["poly", pen.c, x1, cy - t / 2.0, x2, cy - t / 2.0, x2, cy + t / 2.0, x1, cy + t / 2.0]));
        }
    } else if group == "Tremolo" {
        note(pen, 0.0, false);
        // (strokes as filled slanted bars, as thick as a beam, across the stem above the head)
        let count = name.bytes().next().filter(u8::is_ascii_digit).map_or(1, |b| (b - b'0') as i64);
        let (t, step, cx) = (0.2 * half, 0.38 * half, x + 0.26 * half);
        for n in 1..=count {
            let cy = y - 0.35 * half + (n as f64 - (count + 1) as f64 / 2.0) * step;
            let (x1, x2, rise) = (cx - 0.5 * half, cx + 0.5 * half, 0.17 * half);
            pen.out.push(json!(["poly", pen.c, x1, cy + rise - t / 2.0, x2, cy - rise - t / 2.0, x2, cy - rise + t / 2.0,
                                x1, cy + rise + t / 2.0]));
        }
    } else if group == "Ornament" {
        if has("Trill") { fit(pen, "ornamentTrill", None, None) }
        else if name == "Arpeggio" { text(pen, "≋", None, 0) }
        else { line(pen, -0.7, 0.7, 0.7, -0.7) }
    } else if group == "Voice" {
        let d = name.chars().find(char::is_ascii_digit).map(String::from).unwrap_or_else(|| "1".into());
        text(pen, &d, None, 0)
    } else if group == "8va / 8vb" {
        text(pen, ottava_text(name), Some("Times New Roman"), ITALIC)
    } else if group == "Tempo" {
        if has("Fermata") { fit(pen, "fermataAbove", None, None) }
        else if has("Record") { pen.circle(x, y, size * 0.3, 1, None) }
        else { note(pen, 0.0, false) }
    } else if group == "Beam" {
        beam_icon(pen, name, x, y, size)
    } else {
        // (custom text has no glyph of its own: a pen; the hover caption gives its name)
        line(pen, -0.65, 0.65, 0.5, -0.65);
        line(pen, -0.45, 0.75, 0.7, -0.55);
        line(pen, -0.65, 0.65, -0.45, 0.75);
    }
}

/// a beam choice's icon (207), up to 1.5 times as wide as the others: small notes with their stems up,
/// under the beams the choice makes
fn beam_icon(pen: &mut Pen, name: &str, x: f64, y: f64, size: f64) {
    let half = size / 2.0;
    let sp = size / 6.0;                                             // (a head: 1.3 of these wide)
    let (tip, foot, thick) = (y - 0.75 * half, y + 0.6 * half, lmax(2.0, 0.24 * half));
    // (a note by its stem's place)
    let stem = |dx: f64| x + dx * half;
    let note = |pen: &mut Pen, dx: f64| {
        pen.glyph("noteheadBlack", stem(dx) - 1.3 * sp, foot, sp);
        pen.line(stem(dx), foot, stem(dx), tip);
    };
    let beam = |pen: &mut Pen, a: f64, b: f64| pen.out.push(json!(["rect", stem(a), tip, stem(b) - stem(a) + 1.0, thick, pen.c]));
    if name.starts_with("Break") {
        // (two pairs, cut apart)
        for dx in [-1.0, -0.3, 0.8, 1.5] { note(pen, dx) }
        beam(pen, -1.0, -0.3);
        beam(pen, 0.8, 1.5);
        // (a slash at the beams: a line down to the heads would be a barline)
        pen.line(stem(0.0), tip + 0.7 * half, stem(0.5), tip - 0.4 * half);
    } else if name.starts_with("Join") {
        // (a note, an arrow from it back to the one before along their beam)
        for dx in [-0.6, 1.0] { note(pen, dx) }
        beam(pen, -0.6, 1.0);
        let ay = y - 0.1 * half;
        pen.line(stem(-0.3), ay, stem(0.75), ay);
        pen.line(stem(-0.3), ay, stem(0.0), ay - 0.3 * half);
        pen.line(stem(-0.3), ay, stem(0.0), ay + 0.3 * half);
    } else if name.starts_with("The selected") {
        for dx in [-1.0, -0.2, 0.6, 1.4] { note(pen, dx) }
        beam(pen, -1.0, 1.4);
    } else if name.starts_with("Over the rests") {
        for dx in [-0.9, 1.3] { note(pen, dx) }
        beam(pen, -0.9, 1.3);
        let (r, k) = (glyph("rest8"), 1.5 * sp);
        pen.glyph("rest8", stem(0.05) - (r.x0 + r.x1) * k / 2.0, y + 0.2 * half, k);
    } else if name.starts_with("No beam") {
        for dx in [-0.6, 0.8] {
            note(pen, dx);
            let k = 0.8 * sp;
            pen.glyph("flag8Up", stem(dx), tip + glyph("flag8Up").y1 * k, k);
        }
    } else {
        // (automatic: a beamed pair, an A in it)
        for dx in [-0.8, 1.2] { note(pen, dx) }
        beam(pen, -0.8, 1.2);
        let px = lmax(7.0, size * 0.5);
        let (w, h) = pen.fonts.measure("Arial", px, false, false, "A");
        pen.out.push(json!(["text", stem(0.2) - w / 2.0, y - h / 2.0, "A", px, pen.c, "Arial", 0]));
    }
}

/// the 8va / 8vb icon's text: the name's "8va"/"8vb", else its "15ma"/"15mb", else "8va"
fn ottava_text(name: &str) -> &str {
    let find = |pre: &str| -> Option<&str> {
        let b = name.as_bytes();
        (0..b.len()).find(|&i| b[i..].starts_with(pre.as_bytes()) && matches!(b.get(i + pre.len()), Some(b'a' | b'b')))
            .map(|i| &name[i..i + pre.len() + 1])
    };
    find("8v").or_else(|| find("15m")).unwrap_or("8va")
}

/// the menu's shapes
pub fn draw(m: &Menu, st: State, fonts: &dyn Fonts) -> Vec<Value> {
    let mut pen = Pen { out: Vec::new(), fonts, c: "bg" };
    let group = st.group.filter(|&gi| gi < m.groups.len());
    if let Some((gi, n)) = group.and_then(|gi| Some((gi, m.children(gi)?.len()))).filter(|&(_, n)| n > 0) {
        // (behind the choices, a little past them)
        let (mid, step, _) = m.fan(gi);
        let half = n as f64 * step / 2.0 + 3.0 * m.scale / m.middle;
        wedge(&mut pen, m, mid - half, mid + half, m.middle, m.outer + m.scale);
    }
    pen.circle(m.x, m.y, m.middle + m.scale, 1, Some(1));
    // (step: the angle each takes)
    let ring = |pen: &mut Pen, entries: Vec<(Option<&str>, &str, bool, f64)>, step: f64, low: f64, high: f64| {
        for (gid, name, selected, angle) in entries {
            pen.c = if selected { "accent_700" } else { "surface" };
            wedge(pen, m, angle - step / 2.0, angle + step / 2.0, low, high);
            pen.c = "text";
            let radius = (low + high) / 2.0;
            let width = lmin(&[(high - low) * 1.5, radius * step * 0.85]);
            icon(pen, gid, name, m.x + radius * angle.cos(), m.y + radius * angle.sin(), lmin(&[22.0 * m.scale, width * 0.8]));
        }
    };
    // the groups' ring: each with its default's icon (its own without choices)
    let groups: Vec<_> = m.pages[st.page - 1].iter().map(|&gi| {
        let g = &m.groups[gi];
        let name = m.default[gi].and_then(|p| m.choice(gi, p)).map_or(g.label.as_str(), |e| e.label.as_str());
        (g.id.as_deref(), name, group == Some(gi), m.group_angle(gi))
    }).collect();
    let step = TAU / groups.len().max(1) as f64;
    ring(&mut pen, groups, step, m.inner, m.middle);
    if let Some(gi) = group {
        if m.children(gi).is_some() {
            let gid = m.groups[gi].id.as_deref();
            let entries: Vec<_> = (1..=m.order[gi].len()).filter_map(|p| m.choice(gi, p).map(|e| (gid, e.label.as_str(),
                st.hover == Some(Hover::Choice(p)), m.choice_angle(gi, p)))).collect();
            ring(&mut pen, entries, m.fan(gi).1, m.middle + 3.0 * m.scale, m.outer);
        }
    }
    pen.c = "bg";
    pen.circle(m.x, m.y, m.inner - 2.0 * m.scale, 1, None);
    pen.c = "text";
    let size = |k: f64| lmax(8.0, (k * m.scale).floor());
    label(&mut pen, ["1", "Ctrl", "Shift"][st.page - 1], m.x, m.y, m.inner * 1.8, size(10.0));
    let caption = group.and_then(|gi| {
        let g = &m.groups[gi];
        let name = match st.hover? { Hover::Group => g.label.clone(), Hover::Choice(p) => m.choice(gi, p)?.label.clone() };
        Some(if g.children.is_some() { format!("{}: {}", g.label, name) } else { name })
    });
    if let Some(text) = caption {
        pen.c = "bg";
        pen.out.push(json!(["rect", m.caption_x - CAPTION * m.scale, m.y + m.outer + 3.0 * m.scale, CAPTION * 2.0 * m.scale, 23.0 * m.scale, "bg"]));
        pen.c = "text";
        label(&mut pen, &text, m.caption_x, m.y + m.outer + 14.0 * m.scale, (CAPTION * 2.0 - 8.0) * m.scale, size(11.0));
    }
    pen.out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::MockFonts;

    fn g(id: &str, children: &[&str]) -> Group {
        Group { id: Some(id.into()), label: id.into(),
                children: if children.is_empty() { None } else { Some(children.iter().map(|c| Entry { id: Some((*c).into()), label: (*c).into() }).collect()) } }
    }
    fn bounds() -> Bounds { Bounds { left: 0.0, top: 30.0, right: 1400.0, bottom: 1000.0 } }

    #[test]
    fn pages_and_defaults() {
        let m = Menu::open(vec![g("Dynamic", &["pp", "ff", "mf"]), g("Delete", &[]), g("Tempo", &["Fermata"]),
                                g("Note value", &["Half", "Eighth"])], 500.0, 500.0, Some(1.0), bounds());
        assert_eq!(m.pages, [vec![0, 3], vec![2], vec![1]]);
        assert_eq!(m.default, vec![Some(2), None, Some(1), Some(1)]);   // (ff; none; the first; no Quarter: the first)
        assert_eq!((m.inner, m.middle, m.outer), (22.0, 68.0, 120.0));
    }

    #[test]
    fn fitted_in_bounds() {
        let m = Menu::open(vec![g("Dynamic", &["pp"])], 5.0, 990.0, Some(2.0), Bounds { left: 0.0, top: 0.0, right: 400.0, bottom: 400.0 });
        assert!((m.scale - 400.0 / 288.0).abs() < 1e-12);
        assert!((m.x - m.outer).abs() < 1e-9 && (m.y - (400.0 - m.outer - 28.0 * m.scale)).abs() < 1e-9);
    }

    #[test]
    fn clefs_brought_near() {
        let m = Menu::open(vec![g("Clef from here", &["Alto", "Tenor", "Bass", "Treble", "Percussion"])], 500.0, 500.0, None, bounds());
        // (Treble in the fan's middle, Bass next to it)
        let labels: Vec<_> = m.order[0].iter().map(|&c| m.groups[0].children.as_ref().unwrap()[c].label.as_str()).collect();
        assert_eq!(labels, ["Alto", "Bass", "Treble", "Tenor", "Percussion"]);
    }

    #[test]
    fn hover_rings() {
        let m = Menu::open(vec![g("Dynamic", &["pp", "ff"]), g("Stem", &["Up", "Down", "Automatic"])], 500.0, 500.0, Some(1.0), bounds());
        let st = State { page: 1, group: None, hover: None };
        let s = update(&m, st, 500.0, 500.0 - 40.0, false, false, false);              // (straight up, middle ring: Dynamic)
        assert_eq!(s, State { page: 1, group: Some(0), hover: Some(Hover::Choice(2)) });
        let s = update(&m, s, 510.0, 500.0 - 95.0, false, false, false);        // (out to the right: its second choice)
        assert_eq!(s.hover, Some(Hover::Choice(2)));
        let s = update(&m, s, 500.0, 500.0 + 95.0, false, false, false);        // (down, beside its fan: nothing)
        assert_eq!((s.group, s.hover), (Some(0), None));
        let s = update(&m, s, 500.0, 500.0, false, false, false);                      // (the centre: nothing)
        assert_eq!(s, State { page: 1, group: None, hover: None });
        let s = update(&m, State { page: 1, group: Some(0), hover: None }, 500.0, 460.0, true, false, false);
        assert_eq!(s.page, 2);
        assert_eq!(s.group, None);                                               // (an empty page)
    }

    /// page 1 as it is: seven groups
    fn full() -> Menu {
        let n = |k: usize| (0..k).map(|i| format!("c{i}")).collect::<Vec<_>>();
        let of = |id: &str, k: usize| { let c = n(k); g(id, &c.iter().map(String::as_str).collect::<Vec<_>>()) };
        Menu::open(vec![of("Alterations", 5), of("Note value", 9), of("Articulation", 7), of("Technique", 10), of("Dynamic", 10),
                        of("Clef from here", 4), of("Stem", 3), of("Written marking", 20)], 500.0, 500.0, Some(1.0), bounds())
    }
    fn at(m: &Menu, r: f64, a: f64) -> (f64, f64) { (m.x + r * a.cos(), m.y + r * a.sin()) }

    #[test]
    fn choices_in_a_fan_by_their_group() {
        let m = full();
        for (gi, g) in m.groups.iter().enumerate() {
            let (n, mid) = (g.children.as_ref().unwrap().len(), m.group_angle(gi));
            let angles: Vec<f64> = (1..=n).map(|p| m.choice_angle(gi, p)).collect();
            for (k, a) in angles.iter().enumerate() { assert_eq!(m.choice_at(gi, *a), Some(k + 1), "{} {k}", g.label) }
            assert!((angles.iter().sum::<f64>() / n as f64 - mid).abs() < 1e-9, "{}: centred on its group", g.label);
            let step = (angles[1] - angles[0]).abs();
            assert!(step <= STEP + 1e-9 && (n > 15 || (step - STEP).abs() < 1e-9), "{}: {step}", g.label);
            // (from left to right, above and below)
            let k = n / 2;
            if n < 15 && mid.sin().abs() > 0.3 { assert!(angles[k].cos() > angles[k - 1].cos(), "{}", g.label) }
        }
        assert_eq!(m.choice_at(6, m.group_angle(6) + PI), None, "nothing across from three choices");
        assert!((0..360).all(|d| m.choice_at(7, (d as f64).to_radians()).is_some()), "more than fit: the whole circle");
    }

    #[test]
    fn heading_for_a_choice() {
        let m = full();
        let step = |from: (f64, f64), to: (f64, f64), k: f64| (from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k);
        // (straight from a group to each of its seven choices: the group kept on the way)
        for p in 1..=7 {
            let (from, to) = (at(&m, 45.0, m.group_angle(2)), at(&m, 94.0, m.choice_angle(2, p)));
            let (mut st, mut was) = (State { page: 1, group: Some(2), hover: None }, from);
            for k in 1..=20 {
                let now = step(from, to, k as f64 / 20.0);
                st = update(&m, st, now.0, now.1, false, false, m.towards(2, was, now));
                assert_eq!(st.group, Some(2), "choice {p}, at {k}");
                was = now;
            }
            assert_eq!(st.hover, Some(Hover::Choice(p)));
        }
        // (around the ring, or back in: not for a choice)
        let a = m.group_angle(2);
        assert!(!m.towards(2, at(&m, 45.0, a), at(&m, 45.0, a + 0.1)) && !m.towards(2, at(&m, 60.0, a), at(&m, 50.0, a + 0.1)));
        // (kept over another group, nothing under the mouse: let go there, nothing done)
        let (x, y) = at(&m, 60.0, m.group_angle(3));
        let st = State { page: 1, group: Some(2), hover: None };
        assert_eq!(update(&m, st, x, y, false, false, true), st);
        assert_eq!(update(&m, st, x, y, false, false, false).group, Some(3));
    }

    #[test]
    fn draws_its_rings_and_caption() {
        let m = Menu::open(vec![g("Note value", &["Quarter", "Eighth"]), g("Dynamic", &["pp"])], 500.0, 500.0, Some(1.0), bounds());
        let st = State { page: 1, group: Some(0), hover: Some(Hover::Choice(1)) };
        let d = draw(&m, st, &MockFonts);
        assert!(d.iter().any(|o| o[0] == "text" && o[3] == "Note value: Quarter"));
    }

    #[test]
    fn labels_shortened() {
        let mut pen = Pen { out: Vec::new(), fonts: &MockFonts, c: "text" };
        label(&mut pen, "Articulation: Staccatissimo", 0.0, 0.0, 60.0, 10.0);   // (5 px a byte: 12 fit)
        assert_eq!(pen.out[0][3], "Articulati..");
    }

    // (the icons' checks tests/test_radial.py made of score/radial_icons.lua, moved here with it gone:
    // docs/HOSTS.md phase 6 step 4)
    fn icon_of(group: &str, name: &str) -> Vec<Value> {
        let mut pen = Pen { out: Vec::new(), fonts: &MockFonts, c: "text" };
        icon(&mut pen, Some(group), name, 100.0, 100.0, 22.0);
        pen.out
    }

    #[test]
    fn treble_clef_icon_larger() {
        // (202: the treble clef 40 % larger than fitted to its box, the bass clef as fitted)
        for (name, g, k) in [("Treble", "clefG", 1.4), ("Bass", "clefF", 1.0)] {
            let out = icon_of("Clef from here", name);
            let m = glyph(g);
            let fit = lmin(&[22.0 * k / (m.x1 - m.x0), 22.0 * k / (m.y1 - m.y0), 11.0]);
            let sp = out.iter().find(|o| o[0] == "glyph" && o[3] == g).and_then(|o| o[4].as_f64()).unwrap();
            let plain = lmin(&[22.0 / (m.x1 - m.x0), 22.0 / (m.y1 - m.y0), 11.0]);
            assert!((sp - fit).abs() < 1e-9, "{name}: {sp} against {fit}");
            if name == "Treble" { assert!((sp - 1.4 * plain).abs() < 1e-9, "{sp} against 1.4 x {plain}") }
        }
    }

    #[test]
    fn tremolo_strokes_filled_bars_apart() {
        // (203: the strokes filled bars a beam thick, apart from each other)
        let bars: Vec<Vec<f64>> = icon_of("Tremolo", "3 strokes (unmeasured)").iter().filter(|o| o[0] == "poly")
            .map(|o| o.as_array().unwrap()[2..].iter().map(|v| v.as_f64().unwrap()).collect()).collect();
        assert_eq!(bars.len(), 3);
        assert!(bars.iter().all(|b| b.len() == 8));
        let thick: Vec<f64> = bars.iter().map(|b| b[7] - b[1]).collect();     // (left edge: bottom y - top y)
        assert!(thick.iter().all(|&t| t >= 2.0), "{thick:?}");
        for i in 0..2 { assert!(bars[i + 1][1] - bars[i][1] > thick[i] + 1.0, "strokes run together: {bars:?}") }
    }

    #[test]
    fn beam_icons_each_their_own() {
        // (207: no two alike)
        let names = ["Break the beam before this note", "Join the beam to the note before", "The selected notes under one beam",
                     "Over the rests among the selected notes", "No beam (flags)", "Automatic"];
        let all: Vec<_> = names.iter().map(|n| icon_of("Beam", n)).collect();
        for i in 0..all.len() { for j in 0..i { assert_ne!(all[i], all[j], "{} as {}", names[i], names[j]) } }
        let beams = |k: usize| all[k].iter().filter(|o| o[0] == "rect").count();
        assert_eq!((0..6).map(beams).collect::<Vec<_>>(), [2, 1, 1, 1, 0, 1]);
        let has = |k: usize, g: &str| all[k].iter().any(|o| o[0] == "glyph" && o[3] == g);
        assert!(has(3, "rest8") && has(4, "flag8Up"));
    }

    #[test]
    fn ottava_none_is_a_cross() {
        let none = icon_of("8va / 8vb", "None (remove the line)");
        assert_eq!(none.iter().filter(|o| o[0] == "line").count(), 2);
        assert!(!none.iter().any(|o| o[0] == "text"));
        let low = icon_of("8va / 8vb", "8vb (written an octave higher)");
        assert!(low.iter().any(|o| o[0] == "text" && o[3] == "8vb") && !low.iter().any(|o| o[0] == "line"));
    }

    #[test]
    fn ottava_texts() {
        assert_eq!(ottava_text("8vb (octave lower)"), "8vb");
        assert_eq!(ottava_text("15ma"), "15ma");
        assert_eq!(ottava_text("None (remove the line)"), "8va");
    }
}
