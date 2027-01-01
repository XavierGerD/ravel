//! The note palette (the left edge's buttons, like Sibelius's keypad: Score Editor.lua's PALETTE,
//! PV.draw_palette and PV.palette_click): its items, layout,
//! drawing and what a click hits, as the ribbon's (ribbon.rs). The palette keeps no state of its
//! own: it's drawn from note input's, the editor's (editor.rs), with the window's drawing (above.rs),
//! and a press is decided there (press: what of it changes only note input's state made in the editor,
//! the rest an act the script runs: select_acts.rs's palette_press).

use std::sync::OnceLock;

use serde_json::{json, Value};

use crate::editor::{Editor, Field::{Bool, Nil, Num}};
use crate::glyphs::{dyn_width, glyph};
use crate::layout::{Layout, BEAM_GAP, FLAG_SCALE};
use crate::model::{value_of, Staff};
use crate::paint::recorded;
use crate::render::Fonts;
use crate::theory::TPQ;

/// what a button does (its fields as the Lua's PALETTE entries have them)
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// a note value, in ticks
    Value(i64),
    /// a rest (its glyph: restQuarter)
    Rest,
    Dot,
    DoubleDot,
    Triplet,
    Voice(i64),
    /// an accidental: the alteration and its glyph
    Acc(i64, &'static str),
    Respell,
    Dyn(&'static str),
    /// a hairpin: 1 crescendo, -1 diminuendo
    Hairpin(i64),
    /// beams: "together", "b" (broken before), "rests" (over the rests), "n" (flags), "auto"
    Beam(&'static str),
}

/// a button: what it does, its group (1 values, 2 accidentals, 3 dynamics, 4 beams), its row in
/// the group and its column (1, 2)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Item { pub kind: Kind, pub group: usize, pub row: i64, pub col: i64 }

/// the dynamics the palette has, in order (np.lua's N.DYNAMIC_CHOICES)
pub const DYNAMICS: &[&str] = &["ppp", "pp", "p", "mp", "mf", "f", "ff", "fff", "fp", "sfz"];

/// the palette's buttons, in the Lua's order (PALETTE)
pub fn items() -> &'static [Item] {
    static ITEMS: OnceLock<Vec<Item>> = OnceLock::new();
    ITEMS.get_or_init(|| {
        use Kind::*;
        let it = |kind, group, row, col| Item { kind, group, row, col };
        let mut v = vec![
            it(Value(4 * TPQ), 1, 1, 1), it(Value(2 * TPQ), 1, 1, 2),
            it(Value(TPQ), 1, 2, 1), it(Value(TPQ / 2), 1, 2, 2),
            it(Value(TPQ / 4), 1, 3, 1), it(Value(TPQ / 8), 1, 3, 2),
            it(Value(TPQ / 16), 1, 4, 1), it(Rest, 1, 4, 2),
            it(Dot, 1, 5, 1), it(Triplet, 1, 5, 2),
            it(Voice(1), 1, 6, 1), it(Voice(2), 1, 6, 2),
            it(DoubleDot, 1, 7, 1),
            it(Acc(1, "sharp"), 2, 1, 1), it(Acc(-1, "flat"), 2, 1, 2),
            it(Acc(2, "doubleSharp"), 2, 2, 1),
            it(Acc(-2, "doubleFlat"), 2, 2, 2),
            it(Acc(0, "natural"), 2, 3, 1), it(Respell, 2, 3, 2),
        ];
        let n = DYNAMICS.len() as i64;
        for (i, name) in DYNAMICS.iter().enumerate() {        // (the Lua's i from 1: row (i + 1) // 2, col 2 - i % 2)
            let i = i as i64 + 1;
            v.push(it(Dyn(name), 3, (i + 1) / 2, 2 - i % 2));
        }
        v.push(it(Hairpin(1), 3, (n + 1) / 2 + 1, 1));
        v.push(it(Hairpin(-1), 3, (n + 1) / 2 + 1, 2));
        for (mode, row, col) in [("together", 1, 1), ("b", 1, 2), ("rests", 2, 1), ("n", 2, 2), ("auto", 3, 1)] {
            v.push(it(Beam(mode), 4, row, col));
        }
        v
    })
}

/// the rows before each group (PALETTE.rows: index 0 is group 1's)
fn rows_before() -> Vec<i64> {
    let mut rows: Vec<i64> = Vec::new();
    for i in items() {
        if rows.len() < i.group { rows.resize(i.group, 0) }
        rows[i.group - 1] = rows[i.group - 1].max(i.row);
    }
    let mut n = 0;
    rows.iter().map(|r| { let at = n; n += r; at }).collect()
}

// ---- a frame ----

/// What the palette is drawn from: the window's pixels per point, the toolbar's height (the palette's
/// top), the window's height, the mouse over it (-1, -1: elsewhere), the note input's state
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub scale: f64,
    pub top: f64,
    pub h: f64,
    pub mx: f64,
    pub my: f64,
    pub input: bool,
    pub dur: i64,
    pub dots: i64,
    pub tuplet: i64,
    pub voice: i64,
    /// rests entered (note input on)
    pub rest: bool,
    /// what's selected, as the buttons show it (Picked)
    pub picked: Picked,
}

/// What's selected (the notes, a rest), as the palette's buttons show it: outside note input, the dots and the
/// voice in place of the next notes' (-1: not all the same; none: nothing selected); the accidental the selected
/// notes are written with, in or out of note input (none: not all the same one, or some with none)
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Picked { pub dots: Option<i64>, pub voice: Option<i64>, pub acc: Option<i64> }

impl Frame {
    /// in an editor's window (op: the window, view, and the mouse in it, mx, my)
    pub fn of(op: &Value, ed: &Editor) -> Frame {
        let view = |k: &str| op["view"][k].as_f64().unwrap_or(0.0);
        let mut f = Frame {
            scale: Some(view("ui")).filter(|s| *s > 0.0).unwrap_or(1.0),
            top: view("toolbar"),
            h: view("h"),
            mx: op["mx"].as_f64().unwrap_or(-1.0),
            my: op["my"].as_f64().unwrap_or(-1.0),
            input: ed.input,
            dur: ed.dur as i64,
            dots: ed.dots as i64,
            tuplet: ed.tuplet.unwrap_or(0.0) as i64,
            voice: ed.voice.unwrap_or(1.0) as i64,
            rest: ed.input && ed.rest_next,
            picked: Picked::default(),
        };
        if !(f.mx >= 0.0 && f.mx < f.width() && f.my >= f.top) { (f.mx, f.my) = (-1.0, -1.0) }
        f
    }
    /// Lua's px(): points to whole pixels
    fn px(&self, v: f64) -> f64 { (v * self.scale + 0.5).floor() }
    /// the palette's width (PALETTE_W)
    pub fn width(&self) -> f64 { self.px(80.0) }
    /// a button row's height (PAL_BTN_H)
    fn btn_h(&self) -> f64 { self.px(30.0) }
    /// between groups (PALETTE.gap)
    fn gap(&self) -> f64 { self.px(13.0) }
    /// a group's top (PALETTE.group_y)
    fn group_y(&self, rows: &[i64], g: usize) -> f64 {
        self.top + self.px(6.0) + rows[g - 1] as f64 * self.btn_h() + (g - 1) as f64 * self.gap()
    }
    /// a button's box: x, y, w, h (PV.palette_box)
    pub fn boxed(&self, rows: &[i64], i: &Item) -> (f64, f64, f64, f64) {
        let y = self.group_y(rows, i.group) + (i.row - 1) as f64 * self.btn_h();
        let h = self.btn_h() - self.px(3.0);
        let full = self.width() - self.px(7.0);
        let w = (full / 2.0).floor() - self.px(1.0);
        (if i.col == 1 { self.px(3.0) } else { self.px(3.0) + full - w }, y, w, h)
    }
    /// whether a button shows as on: the value typed, the dots, triplets, the voice, rests entered, the
    /// selected notes' accidental
    fn active(&self, i: &Item) -> bool {
        match i.kind {
            Kind::Value(d) => self.input && self.dur == d,
            Kind::Dot => self.picked.dots.unwrap_or(self.dots) == 1,
            Kind::DoubleDot => self.picked.dots.unwrap_or(self.dots) == 2,
            Kind::Triplet => self.tuplet == 3,
            Kind::Voice(v) => self.picked.voice.unwrap_or(self.voice) == v,
            Kind::Rest => self.rest,
            Kind::Acc(alter, _) => self.picked.acc == Some(alter),
            _ => false,
        }
    }
}

// ---- drawing ----

/// the shapes, as paint.rs takes them ("divider_bg": the palette's dividers, on its ground)
struct Pen<'a> { out: Vec<Value>, fonts: &'a dyn Fonts }

impl Pen<'_> {
    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, c: &str) { self.out.push(json!(["rect", x, y, w, h, c])) }
    fn rrect(&mut self, x: f64, y: f64, w: f64, h: f64, r: f64, c: &str, fill: bool) {
        self.out.push(json!(["rrect", x, y, w, h, r, c, fill]))
    }
    fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, c: &str) { self.out.push(json!(["line", x1, y1, x2, y2, c])) }
    fn text(&mut self, x: f64, y: f64, s: &str, size: f64, c: &str) { self.out.push(json!(["text", x, y, s, size, c])) }
    /// a glyph with its origin at x, y
    fn origin_glyph(&mut self, g: &str, x: f64, y: f64, isp: f64, ink: &str) { self.out.push(json!(["glyph", x, y, g, isp, ink])) }
    /// a glyph centred on cx, cy (PV.palette_music_glyph)
    fn music_glyph(&mut self, g: &str, cx: f64, cy: f64, isp: f64, ink: &str) {
        let gl = glyph(g);
        self.origin_glyph(g, cx - (gl.x0 + gl.x1) / 2.0 * isp, cy + (gl.y0 + gl.y1) / 2.0 * isp, isp, ink)
    }
    /// a glyph fitted to a box, at most max_sp pixels per space (PV.palette_fit_glyph)
    fn fit_glyph(&mut self, f: &Frame, g: &str, cx: f64, cy: f64, ink: &str, box_w: f64, box_h: f64, max_sp: f64) {
        let gl = glyph(g);
        let (gw, gh) = ((gl.x1 - gl.x0).max(0.1), (gl.y1 - gl.y0).max(0.1));
        let isp = ((box_w - f.px(8.0)) / gw).min((box_h - f.px(6.0)) / gh).min(max_sp);
        self.music_glyph(g, cx, cy, isp, ink)
    }
    /// text centred on cx, cy, on whole pixels (PV.palette_text)
    fn centred_text(&mut self, label: &str, cx: f64, cy: f64, ink: &str, size: f64) {
        let (w, h) = self.fonts.measure("Arial", size, false, false, label);
        self.text((cx - w / 2.0 + 0.5).floor(), (cy - h / 2.0 + 0.5).floor(), label, size, ink)
    }
}

/// the note-value icons' stem in spaces, longer with more flags (PV.palette_icon_stem)
fn icon_stem(n: i64) -> f64 { 2.6 + 0.75 * (n - 1).max(0) as f64 }

/// a value's flags (PV.PALETTE_FLAGS)
fn flags_of(dur: i64) -> i64 {
    if dur == TPQ / 2 { 1 } else if dur == TPQ / 4 { 2 } else if dur == TPQ / 8 { 3 } else if dur == TPQ / 16 { 4 } else { 0 }
}

/// the dynamics all at ppp's size
fn draw_dynamic(pen: &mut Pen, f: &Frame, name: &str, cx: f64, cy: f64, ink: &str, box_w: f64) {
    let isp = (5.5 * f.scale).min((box_w - f.px(6.0)) / dyn_width("ppp"));
    let w = dyn_width(name) * isp;
    pen.out.push(json!(["dyn", (cx - w / 2.0 + 0.5).floor(), cy + 0.6 * isp, name, isp, ink]))
}

/// sharp, arrow, flat
fn draw_respell(pen: &mut Pen, f: &Frame, cx: f64, cy: f64, ink: &str, box_w: f64, box_h: f64) {
    let isp = (5.7 * f.scale).min((box_h - f.px(7.0)) / 2.7).min((box_w - f.px(12.0)) / 4.0);
    let (sx, fx) = (cx - 0.9 * isp, cx + 1.0 * isp);
    pen.music_glyph("sharp", sx, cy, isp, ink);
    pen.music_glyph("flat", fx, cy, isp, ink);
    let (ax1, ax2) = ((cx - 0.15 * isp + 0.5).floor(), (cx + 0.45 * isp + 0.5).floor());
    pen.line(ax1, cy, ax2, cy, ink);
    pen.line(ax2, cy, ax2 - f.px(3.0), cy - f.px(3.0), ink);
    pen.line(ax2, cy, ax2 - f.px(3.0), cy + f.px(3.0), ink);
}

/// a button's icon centred on cx, cy
fn draw_icon(pen: &mut Pen, f: &Frame, i: &Item, cx: f64, cy: f64, ink: &str, box_w: f64, box_h: f64) {
    let ui = f.scale;
    match i.kind {
        Kind::Value(dur) => {
            let isp = (5.0 * ui).min((box_h - f.px(5.0)) / (icon_stem(4) + 0.52));   // (pixels per staff space in the icons)
            let head = if dur >= 4 * TPQ { "noteheadWhole" } else if dur >= 2 * TPQ { "noteheadHalf" } else { "noteheadBlack" };
            let n = flags_of(dur);
            if dur >= 4 * TPQ {
                pen.music_glyph(head, (cx + 0.5).floor(), (cy + 0.5).floor(), isp, ink);
                return;
            }
            let stem = icon_stem(n) * isp;
            let tip = (cy - (stem + 0.52 * isp) / 2.0 + 0.5).floor();      // (the icon centred on its height)
            let hy = (tip + stem + 0.5).floor();
            let hx = (cx - 0.25 * isp + 0.5).floor();
            pen.music_glyph(head, hx, hy, isp, ink);
            let sw = (0.12 * isp + 0.5).floor().max(1.0);
            let gl = glyph(head);
            let ox = hx - (gl.x0 + gl.x1) / 2.0 * isp;
            let sx = (ox + 0.5).floor() + (gl.x1 * isp + 0.5).floor() - sw;   // (the stem's right edge the head's, drawn at a whole pixel)
            pen.rect(sx, tip, sw, hy - tip, ink);
            let flag_sp = isp * FLAG_SCALE;
            if n == 1 {                                              // (flags: at the stem's left edge)
                pen.origin_glyph("flag8Up", sx, tip + glyph("flag8Up").y1 * flag_sp, flag_sp, ink);
            } else if n > 1 {
                for k in 1..=n - 2 {
                    pen.origin_glyph("flag8Up", sx, tip + (k - 1) as f64 * BEAM_GAP * isp + glyph("flag8Up").y1 * flag_sp, flag_sp, ink);
                }
                pen.origin_glyph("flag16Up", sx, tip + (n - 2) as f64 * BEAM_GAP * isp + glyph("flag16Up").y1 * flag_sp, flag_sp, ink);
            }
        }
        Kind::Dyn(name) => draw_dynamic(pen, f, name, cx, cy, ink, box_w),
        Kind::Hairpin(dir) => {                                      // < / >
            let (hw, hh) = (f.px(9.0), f.px(4.0));
            let (open, closed) = (cx + dir as f64 * hw, cx - dir as f64 * hw);
            pen.line(closed, cy, open, cy - hh, ink);
            pen.line(closed, cy, open, cy + hh, ink);
        }
        Kind::Beam(mode) => {                                        // two little notes: beamed, broken, over a rest, flagged
            if mode == "auto" {
                let size = f.px(11.0);
                let (w, h) = pen.fonts.measure("Arial", size, false, false, "auto");
                pen.text(cx - w / 2.0, cy - h / 2.0, "auto", size, ink);
                return;
            }
            let isp = 3.2 * ui;
            let (x1, x2, by) = ((cx - 1.9 * isp).floor(), (cx + 1.3 * isp).floor(), (cy + 1.0 * isp).floor());
            for hx in [x1, x2] {
                pen.music_glyph("noteheadBlack", hx, by, isp, ink);
                pen.rect(hx + (0.64 * isp).floor(), (by - 3.2 * isp).floor(), f.px(1.0).max(1.0), (3.2 * isp).floor(), ink);
            }
            let (top, sx1, sx2) = ((by - 3.2 * isp).floor(), x1 + (0.64 * isp).floor(), x2 + (0.64 * isp).floor());
            let bh = (0.45 * isp).floor().max(2.0);
            match mode {
                "together" | "rests" => {
                    pen.rect(sx1, top, sx2 - sx1 + f.px(1.0), bh, ink);
                    if mode == "rests" { pen.music_glyph("rest8", ((sx1 + x2) / 2.0).floor(), (cy + 0.2 * isp).floor(), isp, ink) }
                }
                "b" => {
                    pen.rect(sx1, top, (0.9 * isp).floor(), bh, ink);
                    pen.rect(sx2 - (0.9 * isp).floor() + f.px(1.0), top, (0.9 * isp).floor(), bh, ink);
                }
                _ => {
                    let flag_sp = isp * FLAG_SCALE;
                    for sx in [sx1, sx2] { pen.origin_glyph("flag8Up", sx, top + glyph("flag8Up").y1 * flag_sp, flag_sp, ink) }
                }
            }
        }
        Kind::Triplet => pen.fit_glyph(f, "time3", cx, cy, ink, box_w, box_h, 7.5 * ui),
        Kind::Respell => draw_respell(pen, f, cx, cy, ink, box_w, box_h),
        Kind::Voice(v) => pen.centred_text(&format!("V{v}"), cx, cy, ink, 13.0 * ui),
        Kind::Dot | Kind::DoubleDot => {
            let isp = 9.0 * ui;
            let gl = glyph("augDot");
            let count = if i.kind == Kind::DoubleDot { 2 } else { 1 };
            let total = gl.adv + (count - 1) as f64 * 0.9;
            for dot in 1..=count {
                pen.music_glyph("augDot", cx - total * isp / 2.0 + (dot - 1) as f64 * 0.9 * isp + gl.adv * isp / 2.0, cy, isp, ink);
            }
        }
        Kind::Rest => pen.fit_glyph(f, "restQuarter", cx, cy, ink, box_w, box_h, 6.0 * ui),
        Kind::Acc(_, g) => pen.fit_glyph(f, g, cx, cy, ink, box_w, box_h, 7.0 * ui),
    }
}

/// the palette at this frame: its shapes
pub fn draw(f: &Frame, fonts: &dyn Fonts) -> Vec<Value> {
    let mut pen = Pen { out: Vec::new(), fonts };
    let w = f.width();
    let rows = rows_before();
    pen.rect(0.0, f.top, w, f.h - f.top, "bg");
    pen.line(w - 1.0, f.top, w - 1.0, f.h, "divider_bg");
    for g in 2..=rows.len() {                                        // (a rule between the groups)
        let y = f.group_y(&rows, g) - (f.gap() / 2.0).floor() - f.px(2.0);
        pen.line(f.px(8.0), y, w - f.px(9.0), y, "divider_bg");
    }
    for i in items() {
        let (x, y, bw, bh) = f.boxed(&rows, i);
        let active = f.active(i);
        let hover = f.mx >= x && f.mx < x + bw && f.my >= y && f.my < y + bh;
        if active || hover {                                         // (chrome_button's; else just the icon)
            let r = f.px(4.0);
            pen.rrect(x, y, bw, bh, r, if active { "accent_900" } else { "neutral_900" }, true);
            pen.rrect(x, y, bw, bh, r, if active { "accent" } else { "divider_bg" }, false);
        }
        draw_icon(&mut pen, f, i, x + bw / 2.0, y + bh / 2.0, if active { "accent" } else { "neutral_300" }, bw, bh);
    }
    pen.out
}

/// the button a press at the mouse hits (PV.palette_click's: a little past each box, the last one found)
pub fn hit(f: &Frame) -> Option<&'static Item> {
    let rows = rows_before();
    let mut found = None;
    for i in items() {
        let (bx, by, bw, bh) = f.boxed(&rows, i);
        if f.mx >= bx && f.mx < bx + bw + f.px(2.0) && f.my >= by && f.my < by + bh + f.px(3.0) { found = Some(i) }
    }
    found
}

/// What a press on button `item` does (was the script's PV.palette_click), on the editor's state:
/// what of it changes only note input's state is made in `ed` (the value, dots, the triplet, the
/// voice of what's entered next), the rest is the act the script runs (its op), or null:
/// - a value: the selected notes take it (outside note input: `value`, the dots cleared), else
///   note input starts with it (`input`), or goes on with it;
/// - a dot, two: the selected notes' (`value`, dots "single-dot", "double-dot", toggle: off if they
///   have it already), else the next notes' (pressed again: off);
/// - the triplet: on or off for the next notes, the selected notes' value again (`value`);
/// - a rest: in note input, rests entered at the mouse and by a click, or notes again (the note just
///   entered is selected; 0 puts one at the caret); else the selected notes made rests (`delete_notes`),
///   none: note input started with rests (`input`, rest);
/// - a voice: the next notes', and the selected notes into it (`voice`, v);
/// - the rest need notes selected (a dynamic and a hairpin: or a place in the dynamics row,
///   `dyn_target`): `dynamic` name, `hairpin` dir, `look` kind "beam" (value: its mode, null: automatic),
///   `respell`, `accidental` alter.
pub fn press(item: &Item, selection: bool, dyn_target: bool, ed: &mut Editor) -> Result<Value, String> {
    let editing = !ed.input && selection;           // (the selected notes take it: not in note input)
    let value = || json!({ "act": "value" });
    let dots = |ed: &mut Editor, n: f64, name: &str| -> Result<Value, String> {
        if editing { return Ok(json!({ "act": "value", "dots": name, "toggle": true })) }
        ed.change("dots", Num(if ed.dots == n { 0.0 } else { n }))?;
        Ok(Value::Null)
    };
    Ok(match item.kind {
        Kind::Value(d) => {
            ed.change("dur", Num(d as f64))?;
            if editing { ed.change("dots", Num(0.0))?; value() }
            else if !ed.input { json!({ "act": "input" }) }
            else { Value::Null }
        }
        Kind::Dot => dots(ed, 1.0, "single-dot")?,
        Kind::DoubleDot => dots(ed, 2.0, "double-dot")?,
        Kind::Triplet => {
            ed.change("tuplet", if ed.tuplet == Some(3.0) { Nil } else { Num(3.0) })?;
            if editing { value() } else { Value::Null }
        }
        Kind::Rest if ed.input => { ed.change("rest_next", Bool(!ed.rest_next))?; Value::Null }
        Kind::Rest if selection => json!({ "act": "delete_notes" }),
        Kind::Rest => json!({ "act": "input", "rest": true }),
        Kind::Voice(v) => {
            ed.change("voice", Num(v as f64))?;
            if editing { json!({ "act": "voice", "v": v }) } else { Value::Null }
        }
        Kind::Dyn(_) | Kind::Hairpin(_) if !selection && !dyn_target => Value::Null,
        Kind::Beam(_) | Kind::Respell | Kind::Acc(..) if !selection => Value::Null,
        Kind::Dyn(name) => json!({ "act": "dynamic", "name": name }),
        Kind::Hairpin(dir) => json!({ "act": "hairpin", "dir": dir }),
        Kind::Beam("auto") => json!({ "act": "look", "kind": "beam" }),
        Kind::Beam(mode) => json!({ "act": "look", "kind": "beam", "value": mode }),
        Kind::Respell => json!({ "act": "respell" }),
        Kind::Acc(alter, _) => json!({ "act": "accidental", "alter": alter }),
    })
}

/// all the same: it (some); not: some none; none: nothing
fn same(mut of: impl Iterator<Item = i64>) -> Option<Option<i64>> {
    let first = of.next()?;
    Some(of.all(|v| v == first).then_some(first))
}

/// what's selected, as the buttons show it (Picked), in the staves drawn: the selected notes' dots (a note tied
/// across pieces: each piece's) and voice, and the accidental they're written with (a tied note's: its first
/// piece's); no notes selected, the rest picked's dots and voice
pub fn picked(ed: &Editor, lay: &Layout, staves: &[Staff]) -> Picked {
    let chords = || staves.iter().flat_map(|s| &s.measures).flat_map(|m| &m.events)
        .filter(|e| e.chord && !e.cue && e.notes.iter().any(|n| n.sel == Some(true)));
    if chords().next().is_none() {
        let rest = ed.mark.as_ref().and_then(|m| Some((m, lay.marks.get(m.i.checked_sub(1)?)?))).filter(|(_, r)| r.kind == "rest");
        return rest.map_or(Picked::default(), |(m, r)| Picked {
            dots: r.t2.zip(r.tick).map(|(t2, t)| value_of((t2 - t).round() as i64).map_or(0, |v| v.1)),
            voice: Some(m.voice.unwrap_or(1)),
            acc: None,
        });
    }
    let struck = || chords().flat_map(|e| &e.notes).filter(|n| n.sel == Some(true) && !n.tie_end);
    Picked {
        dots: same(chords().map(|e| e.dots)).map(|d| d.unwrap_or(-1)),
        voice: same(chords().map(|e| e.voice.unwrap_or(1))).map(|v| v.unwrap_or(-1)),
        acc: if struck().all(|n| n.acc.is_some()) { same(struck().map(|n| n.alter)).flatten() } else { None },
    }
}

impl Editor {
    /// the palette at this frame, recorded at the window's pixels (the same as the last one: its text again);
    /// picked: what's selected (picked), its dots and voice shown outside note input only
    pub fn draw_palette(&mut self, op: &Value, fonts: &dyn Fonts, picked: Picked) -> Result<&str, String> {
        let picked = if self.input { Picked { acc: picked.acc, ..Picked::default() } } else { picked };
        let f = Frame { picked, ..Frame::of(op, self) };
        if self.palette_drawn.as_ref().is_none_or(|d| d.0 != f) {
            let text = recorded(&draw(&f, fonts), 0.0, f.top, f.width(), f.h - f.top)?;
            self.palette_drawn = Some((f, text));
        }
        Ok(self.palette_drawn.as_ref().map_or("", |d| &d.1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::MockFonts;

    /// the palette of a window 1000 high, its toolbar 94, the mouse at x, y
    fn at(ed: &Editor, mx: f64, my: f64) -> Frame { Frame::of(&json!({ "mx": mx, "my": my, "view": { "ui": 1, "toolbar": 94, "h": 1000 } }), ed) }

    #[test]
    fn the_lua_layout() {
        assert_eq!(items().len(), 13 + 6 + 12 + 5);
        assert_eq!(rows_before(), [0, 7, 10, 16]);
        let f = at(&Editor::default(), -1.0, -1.0);
        // (the Lua's: centres at 20.5 / 58.5, rows 30 apart, groups 13 apart)
        let rows = rows_before();
        let sharp = items().iter().find(|i| i.kind == Kind::Acc(1, "sharp")).unwrap();
        let (x, y, w, h) = f.boxed(&rows, sharp);
        assert_eq!((x, y, w, h), (3.0, 94.0 + 6.0 + 7.0 * 30.0 + 13.0, 35.0, 27.0));
        let flat = items().iter().find(|i| i.kind == Kind::Acc(-1, "flat")).unwrap();
        assert_eq!(f.boxed(&rows, flat).0 + 35.0 / 2.0, 58.5);
        assert_eq!(f.width(), 80.0);
        assert_eq!(Frame { scale: 2.0, ..f }.width(), 160.0);
    }

    #[test]
    fn a_press_decided_on_the_editors_state() {
        let item = |k: Kind| items().iter().find(|i| i.kind == k).unwrap();
        let mut ed = Editor::default();
        // a value, nothing selected, not in note input: note input started with it
        assert_eq!(press(item(Kind::Value(TPQ / 2)), false, false, &mut ed).unwrap(), json!({ "act": "input" }));
        assert_eq!(ed.dur, 480.0);
        // notes selected: they take it, the dots cleared
        ed.dots = 1.0;
        assert_eq!(press(item(Kind::Value(TPQ)), true, false, &mut ed).unwrap(), json!({ "act": "value" }));
        assert_eq!((ed.dur, ed.dots), (960.0, 0.0));
        assert_eq!(press(item(Kind::Dot), true, false, &mut ed).unwrap(), json!({ "act": "value", "dots": "single-dot", "toggle": true }));
        assert_eq!(ed.dots, 0.0);                                  // (the selected notes', not the next)
        // in note input: the next notes' value and dots, nothing to run
        ed.input = true;
        assert_eq!(press(item(Kind::Value(TPQ * 2)), true, false, &mut ed).unwrap(), Value::Null);
        assert_eq!(press(item(Kind::DoubleDot), true, false, &mut ed).unwrap(), Value::Null);
        assert_eq!((ed.dur, ed.dots), (1920.0, 2.0));
        // pressed again: off; the other one instead
        press(item(Kind::DoubleDot), true, false, &mut ed).unwrap();
        assert_eq!(ed.dots, 0.0);
        press(item(Kind::Dot), true, false, &mut ed).unwrap();
        press(item(Kind::DoubleDot), true, false, &mut ed).unwrap();
        assert_eq!(ed.dots, 2.0);
        // the rest: rests entered at the mouse, a note selected or not, and notes again
        assert_eq!(press(item(Kind::Rest), true, false, &mut ed).unwrap(), Value::Null);
        assert!(ed.rest_next && Frame::of(&json!({}), &ed).active(item(Kind::Rest)));
        press(item(Kind::Rest), false, false, &mut ed).unwrap();
        assert!(!ed.rest_next);
        // the triplet: on, off
        assert_eq!(press(item(Kind::Triplet), false, false, &mut ed).unwrap(), Value::Null);
        assert_eq!(ed.tuplet, Some(3.0));
        press(item(Kind::Triplet), false, false, &mut ed).unwrap();
        assert_eq!(ed.tuplet, None);
        // a voice: the next notes'; outside note input the selected notes into it too
        ed.input = false;
        let v = ed.version;
        assert_eq!(press(item(Kind::Voice(2)), true, false, &mut ed).unwrap(), json!({ "act": "voice", "v": 2 }));
        assert_eq!((ed.voice, ed.version > v), (Some(2.0), true));
        assert_eq!(press(item(Kind::Rest), true, false, &mut ed).unwrap(), json!({ "act": "delete_notes" }));
        assert_eq!(press(item(Kind::Rest), false, false, &mut ed).unwrap(), json!({ "act": "input", "rest": true }), "nothing selected: note input with rests");
        // the rest need notes selected; a dynamic or a hairpin a place in the dynamics row too
        assert_eq!(press(item(Kind::Acc(-1, "flat")), false, true, &mut ed).unwrap(), Value::Null);
        assert_eq!(press(item(Kind::Acc(-1, "flat")), true, false, &mut ed).unwrap(), json!({ "act": "accidental", "alter": -1 }));
        assert_eq!(press(item(Kind::Dyn("mf")), false, true, &mut ed).unwrap(), json!({ "act": "dynamic", "name": "mf" }));
        assert_eq!(press(item(Kind::Dyn("mf")), false, false, &mut ed).unwrap(), Value::Null);
        assert_eq!(press(item(Kind::Hairpin(-1)), false, true, &mut ed).unwrap(), json!({ "act": "hairpin", "dir": -1 }));
        assert_eq!(press(item(Kind::Beam("auto")), true, false, &mut ed).unwrap(), json!({ "act": "look", "kind": "beam" }));
        assert_eq!(press(item(Kind::Beam("b")), true, false, &mut ed).unwrap(), json!({ "act": "look", "kind": "beam", "value": "b" }));
        assert_eq!(press(item(Kind::Respell), true, false, &mut ed).unwrap(), json!({ "act": "respell" }));
        // nothing changed but the act: the editor's version kept (the script takes nothing again)
        let v = ed.version;
        press(item(Kind::Respell), true, false, &mut ed).unwrap();
        assert_eq!(ed.version, v);
    }

    #[test]
    fn drawn_again_when_it_shows_something_else() {
        let mut ed = Editor { input: true, dur: 480.0, ..Editor::default() };
        let op = |mx: f64, my: f64| json!({ "mx": mx, "my": my, "view": { "ui": 1, "toolbar": 94, "h": 1000 } });
        let first = ed.draw_palette(&op(-1.0, -1.0), &MockFonts, Picked::default()).unwrap().to_string();
        assert!(first.starts_with("K 0.000 94.000 80.000 906.000\n") && first.ends_with("U\n"), "kept to its place: {first}");
        let kept = ed.palette_drawn.clone();
        assert_eq!(ed.draw_palette(&op(300.0, 200.0), &MockFonts, Picked::default()).unwrap(), first, "the mouse elsewhere: the same");
        assert_eq!(ed.palette_drawn, kept);
        assert_ne!(ed.draw_palette(&op(20.0, 110.0), &MockFonts, Picked::default()).unwrap(), first, "the button under the mouse");
        ed.dur = 960.0;
        assert_ne!(ed.draw_palette(&op(-1.0, -1.0), &MockFonts, Picked::default()).unwrap(), first, "another value typed next");
    }

    #[test]
    fn dynamics_and_hairpins_rows() {
        let dyns: Vec<_> = items().iter().filter(|i| i.group == 3).map(|i| (i.row, i.col)).collect();
        assert_eq!(dyns, [(1, 1), (1, 2), (2, 1), (2, 2), (3, 1), (3, 2), (4, 1), (4, 2), (5, 1), (5, 2), (6, 1), (6, 2)]);
    }

    #[test]
    fn drawn_with_the_music_fonts() {
        let d = draw(&at(&Editor::default(), -1.0, -1.0), &MockFonts);
        assert_eq!(d.iter().filter(|o| o[0] == "dyn").count(), DYNAMICS.len());
        // each value's stem on its head's right edge, at the font's metrics (the values' group, drawn first)
        let heads: Vec<_> = d.iter().filter(|o| o[0] == "glyph" && (o[3] == "noteheadBlack" || o[3] == "noteheadHalf")).take(6).collect();
        assert_eq!(heads.len(), 6);
        for h in heads {
            let right = (h[1].as_f64().unwrap() + 0.5).floor() + (glyph(h[3].as_str().unwrap()).x1 * h[4].as_f64().unwrap() + 0.5).floor();
            assert!(d.iter().any(|o| o[0] == "rect" && o[1].as_f64().unwrap() + o[3].as_f64().unwrap() == right), "{h:?}");
        }
    }

    #[test]
    fn active_and_hovered_buttons() {
        let ed = Editor { input: true, dur: 480.0, dots: 2.0, voice: Some(2.0), ..Editor::default() };
        let f = at(&ed, -1.0, -1.0);
        let d = draw(&f, &MockFonts);
        // (the 8th, the double dot, voice 2: each its accent ground and outline)
        assert_eq!(d.iter().filter(|o| o[0] == "rrect" && o[6] == "accent_900").count(), 3);
        let rows = rows_before();
        let (x, y, _, _) = f.boxed(&rows, &items()[0]);
        let g = at(&Editor { voice: None, ..Editor::default() }, x + 1.0, y + 1.0);
        assert_eq!(draw(&g, &MockFonts).iter().filter(|o| o[0] == "rrect" && o[6] == "neutral_900").count(), 1);
    }

    #[test]
    fn the_dots_of_what_is_selected() {
        use crate::layout::MarkRec;
        use crate::model::{Bar, Event, Note};
        use crate::sel_mark::Mark;
        let chord = |dots: i64, sel: bool| Event { chord: true, dots, notes: vec![Note { sel: Some(sel), ..Note::default() }], ..Event::default() };
        let staff = |evs: Vec<Event>| vec![Staff { measures: vec![Bar { events: evs, ..Bar::default() }], ..Staff::default() }];
        let dots = |ed: &Editor, lay: &Layout, evs: Vec<Event>| picked(ed, lay, &staff(evs)).dots;
        let mut ed = Editor::default();
        let mut lay = Layout::default();
        assert_eq!(dots(&ed, &lay, vec![chord(1, false)]), None, "nothing selected");
        assert_eq!(dots(&ed, &lay, vec![chord(1, true), chord(0, false)]), Some(1), "a dotted note");
        assert_eq!(dots(&ed, &lay, vec![chord(2, true), chord(2, true)]), Some(2));
        assert_eq!(dots(&ed, &lay, vec![chord(1, true), chord(0, true)]), Some(-1), "not all the same");
        // (a dotted quarter rest picked, in voice 2)
        lay.marks = vec![MarkRec { kind: "rest".into(), tick: Some(960.0), t2: Some(2400.0), ..MarkRec::default() }];
        ed.mark = Some(Mark { i: 1, kind: "rest".into(), staff: Some(1), tick: Some(960.0), label: None, voice: Some(2) });
        assert_eq!(picked(&ed, &lay, &staff(vec![])), Picked { dots: Some(1), voice: Some(2), acc: None }, "a dotted rest");
        // the dot lit for the selected note's, not the next notes' (outside note input only)
        let dot = items().iter().find(|i| i.kind == Kind::Dot).unwrap();
        let double = items().iter().find(|i| i.kind == Kind::DoubleDot).unwrap();
        let f = Frame { picked: Picked { dots: Some(1), ..Picked::default() }, ..at(&Editor { dots: 2.0, ..Editor::default() }, -1.0, -1.0) };
        assert!(f.active(dot) && !f.active(double));
        assert!(!Frame { picked: Picked { dots: Some(-1), ..Picked::default() }, ..f.clone() }.active(dot));
        let mut ed = Editor { dots: 2.0, ..Editor::default() };
        let op = json!({ "mx": -1, "my": -1, "view": { "ui": 1, "toolbar": 94, "h": 1000 } });
        let all = Picked { dots: Some(1), voice: Some(2), acc: Some(1) };
        ed.draw_palette(&op, &MockFonts, all).unwrap();
        assert_eq!(ed.palette_drawn.as_ref().unwrap().0.picked, all);
        ed.input = true;
        ed.draw_palette(&op, &MockFonts, all).unwrap();
        assert_eq!(ed.palette_drawn.as_ref().unwrap().0.picked, Picked { acc: Some(1), ..Picked::default() },
                   "in note input: the next notes' dots and voice, the selected notes' accidental still");
    }

    #[test]
    fn the_accidental_and_voice_of_what_is_selected() {
        use crate::model::{Bar, Event, Note};
        let note = |alter: i64, acc: Option<&'static str>, sel: bool| Note { alter, acc, sel: Some(sel), ..Note::default() };
        let chord = |voice: Option<i64>, notes: Vec<Note>| Event { chord: true, voice, notes, ..Event::default() };
        let of = |evs: Vec<Event>| picked(&Editor::default(), &Layout::default(),
                                          &[Staff { measures: vec![Bar { events: evs, ..Bar::default() }], ..Staff::default() }]);
        let sharp = || note(1, Some("sharp"), true);
        assert_eq!(of(vec![chord(None, vec![sharp()])]).acc, Some(1), "a sharp written");
        assert_eq!(of(vec![chord(None, vec![note(-1, Some("flat"), true), note(-1, Some("flat"), true)])]).acc, Some(-1), "flats");
        assert_eq!(of(vec![chord(None, vec![note(0, Some("natural"), true)])]).acc, Some(0), "a natural");
        assert_eq!(of(vec![chord(None, vec![note(1, None, true)])]).acc, None, "sharp in the key: none written");
        assert_eq!(of(vec![chord(None, vec![sharp(), note(0, None, true)])]).acc, None, "one with none");
        assert_eq!(of(vec![chord(None, vec![sharp(), note(-1, Some("flat"), true)])]).acc, None, "not the same one");
        assert_eq!(of(vec![chord(None, vec![sharp(), note(-1, Some("flat"), false)])]).acc, Some(1), "the selected notes' only");
        assert_eq!(of(vec![chord(None, vec![sharp()]), chord(None, vec![Note { alter: 1, tie_end: true, sel: Some(true), ..Note::default() }])]).acc,
                   Some(1), "a tied note: its first piece's");
        assert_eq!(of(vec![chord(None, vec![sharp()])]).voice, Some(1));
        assert_eq!(of(vec![chord(Some(2), vec![sharp()])]).voice, Some(2));
        assert_eq!(of(vec![chord(None, vec![sharp()]), chord(Some(2), vec![sharp()])]).voice, Some(-1), "both voices");
        let item = |k: Kind| items().iter().find(|i| i.kind == k).unwrap();
        let f = Frame { picked: Picked { voice: Some(2), acc: Some(-1), ..Picked::default() }, ..at(&Editor::default(), -1.0, -1.0) };
        assert!(f.active(item(Kind::Voice(2))) && !f.active(item(Kind::Voice(1))), "the selected notes' voice, not the next notes'");
        assert!(f.active(item(Kind::Acc(-1, "flat"))) && !f.active(item(Kind::Acc(1, "sharp"))));
        assert!(!Frame { picked: Picked { voice: Some(-1), ..Picked::default() }, ..f.clone() }.active(item(Kind::Voice(1))));
    }

    #[test]
    fn clicks_hit_a_little_past_each_box() {
        let ed = Editor::default();
        let f = at(&ed, -1.0, -1.0);
        let rows = rows_before();
        for i in items() {
            let (x, y, w, h) = f.boxed(&rows, i);
            assert_eq!(hit(&at(&ed, x + w / 2.0, y + h / 2.0)), Some(i));
            assert_eq!(hit(&at(&ed, x + w + 1.0, y + h + 2.0)), Some(i));
        }
        assert_eq!(hit(&at(&ed, 1.0, 95.0)), None);
        assert_eq!(hit(&at(&ed, 58.5, 94.0 + 6.0 + 7.0 * 30.0 + 13.0 + 13.0)).unwrap().kind, Kind::Acc(-1, "flat"));
    }
}
