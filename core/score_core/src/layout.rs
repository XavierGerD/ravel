//! The layout: the model placed as drawing primitives in staff spaces (x right, y down; a glyph's
//! y its baseline), one continuous system; the clickable noteheads and markings; the bars' places
//! and the time map (hosts/reaper/scripts/ScoreEditor/score/layout.lua). Laid out from scratch each time (no parts
//! kept from the last layout), the parts put together in the Lua's order.

use std::collections::{HashMap, HashSet};

use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::drums::{glyph_of, stem_from};
use crate::glyphs::{self as gl, glyph};
use crate::model::{Event, EvRef, Measure, Note, Staff};
use crate::repeats::{self, Repeats};
use crate::theory::{self as t, TPQ};
use crate::time_symbols::Sym;
use crate::util::{idiv, imod, lua_sort};

pub const BAR_PAD: f64 = 4.0;
pub const STAFF_LINE: f64 = 0.11;
pub const STEM: f64 = 0.12;
pub const LEDGER: f64 = STAFF_LINE;   // (the staff lines' weight: drawn on the same pixels, B55)
pub const BARLINE: f64 = 0.16;
/// a repeat's thick line, and the room its lines and dots take past an ordinary barline's
const THICK: f64 = 0.5;
const REPEAT_START_W: f64 = 1.5;
const REPEAT_END_W: f64 = 1.0;
/// the repeats' endings and signs: their foot over the bar numbers', over a tempo mark there, how high
const SIGN_ROW: f64 = 1.4;
const SIGN_OVER_TEMPO: f64 = 4.5;
const SIGN_H: f64 = 2.1;
pub const BEAM: f64 = 0.5;
pub const BEAM_GAP: f64 = 0.75;
pub const STEM_LEN: f64 = 2.5;
/// a beam going on past a page line's start or end: how far it reaches past its stem there
const STUB: f64 = 1.5;
pub const FLAG_SCALE: f64 = 0.75;
const PAREN_W: f64 = 0.56;
/// a MIDI lane under a staff (spaces): how tall, how far below what the staff reaches, its values' room inside it,
/// its rules' weight
pub const LANE_H: f64 = 6.0;
const LANE_PAD: f64 = 1.2;
pub const LANE_IN: f64 = 0.6;
pub const LANE_RULE: f64 = 0.08;
pub const GRACE_SCALE: f64 = 0.62;
pub const GRACE_W: f64 = 1.25;
/// a cue's notes, to the staff's, unless Page setup says otherwise (cues.rs)
pub const CUE_SCALE: f64 = 0.5;
pub const FOLDER_GAP: f64 = 3.0;
/// between the two staves of a grand staff (spaces, from the upper's bottom line to the lower's top line): at
/// least this far apart, further where what sticks out of them needs it
pub const GRAND_GAP: f64 = 5.0;
pub const CLEF_CHANGE_SCALE: f64 = 0.75;
pub const CLEF_CHANGE_W: f64 = 2.9;
pub const BRACKET_W: f64 = 0.5;
pub const BRACKET_GAP: f64 = 0.35;

pub(crate) fn head_glyph(base: i64) -> &'static str {
    match base {
        3840 => "noteheadWhole",
        1920 => "noteheadHalf",
        b if b > 4 * TPQ => "noteheadBreve",
        _ => "noteheadBlack",
    }
}
/// a rest's glyph, of its value (none: a value with none)
pub(crate) fn rest_glyph(base: i64) -> Option<&'static str> {
    Some(match base {
        3840 => "restWhole", 1920 => "restHalf", 960 => "restQuarter", 480 => "rest8", 240 => "rest16",
        120 => "rest32", 60 => "rest64", _ => return None,
    })
}
fn width(name: &str) -> f64 { glyph(name).x1 }
fn flag_y(name: &str, tip: f64, up: bool, rank: i64, scale: f64) -> f64 {
    let g = glyph(name);
    let edge = if up { g.y1 } else { g.y0 };
    let offset = (rank - 1) as f64 * BEAM_GAP;
    let offset = if up { offset } else { -offset };
    tip + offset + edge * scale
}
/// Lua's `a or b` on booleans that may be nil: a when it's true, else b
fn lua_or(a: Option<bool>, b: Option<bool>) -> Option<bool> { if a == Some(true) { a } else { b } }
fn staff_y(top: f64, pos: i64) -> f64 { top + (8 - pos) as f64 * 0.5 }

/// horizontal space after an event lasting `ticks`
pub fn spacing(ticks: i64) -> f64 {
    let q = ticks.max(TPQ / 8) as f64 / TPQ as f64;
    1.6 + 0.9 * ((q / 0.25).ln() / 2f64.ln())
}

// ---- options ----

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Tempo {
    pub tick: f64,
    /// the beat it counts, set by hand (quarter notes: 1.5 a dotted quarter; F52)
    pub beat: Option<f64>,
    pub qpm: Option<f64>,
    pub kind: Option<String>,
    pub qn: Option<f64>,
    pub t2: Option<f64>,
    pub q2: Option<f64>,
    pub cont: Option<bool>,
}

#[derive(Clone, Debug, Default)]
pub struct Opts {
    pub tempos: Vec<Tempo>,
    pub spacing: f64,
    pub bar_stretch: HashMap<usize, f64>, // (by bar, 1-based)
    pub bar_extra: HashMap<usize, f64>,
    /// the room by hand before the notes at a tick (spaces: less, at most what the notes before need
    /// of theirs); the rest of the bar moves with them
    pub note_space: HashMap<i64, f64>,
    pub multirest: bool,
    /// the repeats, endings and signs (repeats.rs)
    pub repeats: Repeats,
    /// the bars (1-based) a multi-bar rest doesn't go past: a line or page is made to end after them, or
    /// something is written there
    pub breaks: HashSet<usize>,
    /// the bars without a time signature (0-based): theirs isn't shown, the one after them is again
    pub unmeasured: Vec<usize>,
    /// each bar's time signature drawn as C or ¢ (0-based; time_symbols.rs; none past the end: numbers)
    pub time_syms: Vec<Option<Sym>>,
    pub staff_gap: HashMap<String, f64>, // (by track)
    pub default_staff_gap: Option<f64>,
    pub folder_gap: Option<f64>,
    pub widths_only: bool,
    pub segments: Option<Vec<(usize, usize)>>,
    pub number_first: bool,
    /// bar numbers (F67): "all" (by default), "system" (a page line's first bar only) or "none"; every
    /// one moved down by bar_numbers_dy spaces
    pub bar_numbers: String,
    pub bar_numbers_dy: f64,
    /// the staves each page line hides, by bar (1-based): its barlines the shown staves' (pages.rs)
    pub hidden_bars: HashMap<usize, Vec<bool>>,
    /// the room above and below a staff its staves were spaced by before, by extent_key: taken
    /// again instead of its notes' own, so that an edit moves the notes and not the staves (the
    /// Lua's opts.staff_extents)
    pub staff_extents: HashMap<String, (f64, f64)>,
    /// a cue's notes, to the staff's (none: CUE_SCALE)
    pub cue_scale: Option<f64>,
    /// a stem's beam or flag, how far from its notehead by default (spaces; none: STEM_LEN)
    pub stem_len: Option<f64>,
    /// the tracks whose staves show a MIDI lane (their notes' velocities), by track
    pub lanes: HashSet<String>,
    /// ...those whose lane is a controller's, not the velocities: its number and its points, by track
    pub lane_cc: HashMap<String, LaneCc>,
}

/// a MIDI lane's controller (rebuild_opts.rs reads it from the MIDI): its number, its points in time order
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LaneCc { pub cc: i64, pub pts: Vec<CcPt> }
/// a controller's point: when (ticks), its value, its shape (REAPER's: 0 square, else towards the next), and the
/// MIDI event it is (its clip, its place there)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CcPt { pub t: f64, pub v: i64, pub shape: i64, pub clip: usize, pub index: i32 }
/// ...as laid out: across (spaces)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LanePt { pub x: f64, pub pt: CcPt }

/// a controller's line through its points (across, value; shape) to `end` across: each piece (x1, v1, x2, v2), a
/// square point's held then stepped at the next, the others' straight to it, the last held to the end
pub fn cc_pieces(pts: &[(f64, i64, i64)], end: f64) -> Vec<(f64, f64, f64, f64)> {
    let mut out = Vec::new();
    for (k, &(x, v, shape)) in pts.iter().enumerate() {
        let (v, next) = (v as f64, pts.get(k + 1));
        match next {
            Some(&(x2, v2, _)) if shape != 0 => out.push((x, v, x2, v2 as f64)),
            Some(&(x2, v2, _)) => { out.push((x, v, x2, v)); if v2 as f64 != v { out.push((x2, v, x2, v2 as f64)) } }
            None => if end > x { out.push((x, v, end, v)) },
        }
    }
    out
}
/// a controller's point's dot (spaces across)
pub const LANE_DOT: f64 = 0.5;
/// its line's weight (spaces)
pub const LANE_LINE: f64 = 0.12;

/// a staff's key in Opts::staff_extents: its track and grand-staff part (the Lua's L.extent_key)
pub fn extent_key(track: &str, part: Option<i64>) -> String { format!("{}:{}", track, part.unwrap_or(0)) }

/// a line hiding staves (true for each): the first and last staff of first..=last it shows, or none
pub fn visible_span(first: usize, last: usize, hidden: Option<&[bool]>) -> Option<(usize, usize)> {
    let Some(h) = hidden else { return Some((first, last)) };
    let shown: Vec<usize> = (first..=last).filter(|&i| !h.get(i).copied().unwrap_or(false)).collect();
    Some((*shown.first()?, *shown.last()?))
}
/// the hidden set as a key (the Lua's L.hidden_key: 1-based)
fn hidden_key(hidden: Option<&[bool]>) -> String {
    hidden.map_or(String::new(), |h| h.iter().enumerate().filter(|(_, &x)| x).map(|(i, _)| (i + 1).to_string()).collect::<Vec<_>>().join(","))
}

/// a table of numbers by index or key, as golden.lua writes one: a list (1-based) or an object
fn num_table(v: &Value) -> Vec<(String, f64)> {
    match v {
        Value::Array(a) => a.iter().enumerate().filter_map(|(i, x)| x.as_f64().map(|f| ((i + 1).to_string(), f))).collect(),
        Value::Object(m) => m.iter().filter_map(|(k, x)| x.as_f64().map(|f| (k.clone(), f))).collect(),
        _ => Vec::new(),
    }
}

impl Opts {
    /// from the Lua's options (layout_opts.json's, $refs resolved; a scenario's layout_opts)
    pub fn from_value(v: &Value) -> Opts {
        let mut o = Opts { spacing: v.get("spacing").and_then(Value::as_f64).unwrap_or(1.0), ..Default::default() };
        if let Some(tp) = v.get("tempos") { o.tempos = serde_json::from_value(tp.clone()).unwrap_or_default() }
        let get = |k: &str| v.get(k).map(num_table).unwrap_or_default();
        o.bar_stretch = get("bar_stretch").into_iter().filter_map(|(k, f)| k.parse().ok().map(|i| (i, f))).collect();
        o.bar_extra = get("bar_extra").into_iter().filter_map(|(k, f)| k.parse().ok().map(|i| (i, f))).collect();
        o.note_space = get("note_space").into_iter().filter_map(|(k, f)| k.parse().ok().map(|t| (t, f))).collect();
        o.staff_gap = get("staff_gap").into_iter().collect();
        o.default_staff_gap = v.get("default_staff_gap").and_then(Value::as_f64);
        o.folder_gap = v.get("folder_gap").and_then(Value::as_f64);
        o.multirest = v.get("multirest").and_then(Value::as_bool).unwrap_or(false);
        o.widths_only = v.get("widths_only").and_then(Value::as_bool).unwrap_or(false);
        o.number_first = v.get("number_first").and_then(Value::as_bool).unwrap_or(false);
        o.bar_numbers = v.get("bar_numbers").and_then(Value::as_str).unwrap_or("all").to_string();
        o.bar_numbers_dy = v.get("bar_numbers_dy").and_then(Value::as_f64).unwrap_or(0.0);
        o.cue_scale = v.get("cue_scale").and_then(Value::as_f64);
        o.stem_len = v.get("stem_len").and_then(Value::as_f64);
        if let Some(Value::Object(m)) = v.get("staff_extents") {
            o.staff_extents = m.iter().filter_map(|(k, e)| {
                Some((k.clone(), (e.get(0)?.as_f64()?, e.get(1)?.as_f64()?)))
            }).collect();
        }
        if let Some(Value::Array(sg)) = v.get("segments") {
            o.segments = Some(sg.iter().map(|p| (p[0].as_u64().unwrap() as usize, p[1].as_u64().unwrap() as usize)).collect());
        }
        o
    }
}

fn staff_gap(opts: &Opts, track: Option<&str>) -> f64 {
    track.and_then(|id| opts.staff_gap.get(id)).copied()
        .or(opts.default_staff_gap).unwrap_or(0.0)
}

fn folder_gap(opts: &Opts) -> f64 {
    opts.folder_gap.unwrap_or(FOLDER_GAP)
}

/// a JSON value with golden.lua's { "$ref": path } replaced by what they point at
pub fn resolve_refs(root: &Value) -> Value {
    fn get<'a>(root: &'a Value, path: &str) -> &'a Value {
        let mut node = root;
        for part in path.split('/').skip(1) {
            node = match node {
                Value::Array(a) => &a[part.parse::<usize>().unwrap() - 1],
                Value::Object(m) => &m[part],
                _ => panic!("bad $ref {path}"),
            };
        }
        node
    }
    fn walk(root: &Value, v: &Value) -> Value {
        match v {
            Value::Object(m) if m.len() == 1 && m.contains_key("$ref") => walk(root, get(root, m["$ref"].as_str().unwrap())),
            Value::Object(m) => Value::Object(m.iter().map(|(k, x)| (k.clone(), walk(root, x))).collect()),
            Value::Array(a) => Value::Array(a.iter().map(|x| walk(root, x)).collect()),
            x => x.clone(),
        }
    }
    walk(root, root)
}

// ---- what it makes ----

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum K {
    #[default]
    Glyph,
    Rect,
    Text,
    Metro,
    Dyn,
    Line,
    Poly,
    Tie,
    Slur,
    Strip,
    Paren,
}

/// what a prim's colour follows: a note (its own, a grace note's), a chord, a beam group
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Sel {
    #[default]
    None,
    Note(usize, EvRef, usize),
    Grace(usize, EvRef, usize),
    Chord(usize, EvRef),
    Beam(usize, std::sync::Arc<Vec<EvRef>>),
}

#[derive(Clone, Debug, Default)]
pub struct Prim {
    pub k: K,
    pub g: &'static str,
    pub s: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    pub size: f64,
    pub italic: bool,
    pub bold: bool,
    pub pts: Vec<f64>,
    pub a: Vec<f64>,
    pub b: Vec<f64>,
    pub yc: f64,
    pub open: bool,
    pub dir: i64,
    pub scale: Option<f64>,
    pub sel: Option<bool>,
    pub sel_ref: Sel,
    pub diff: Option<bool>,
    pub only_diff: bool,
    pub alpha: Option<f64>,
    pub fo: Option<f64>,
    pub ax: Option<f64>,
    pub ax1: Option<f64>,
    pub ax2: Option<f64>,
    pub bar: Option<usize>,
    pub flush_right: bool,
    pub hidden: bool, // (a hidden marking's: drawn greyed out; R.flag_hidden's, set by the editor)
    pub skip: bool,   // (a marking being reshaped: left out of the drawing, R.skip_mark's)
    /// a marking whose MIDI differs from the score (its notation lanes' rendering not in the
    /// MIDI as rendered): drawn as a differing note is
    pub mdiff: bool,
    /// drawn on another staff: how many down (a cross-staff chord; a beam across staves: the
    /// upper's). A page line with bands moves each prim with its staff; a stem from a note on the
    /// lower staff up to such a beam (span) stretched between the two (render::Fold)
    pub oc: i64,
    pub span: bool,
    /// a slur across the staves: its curve made again on a page line with bands (render::fold_slur)
    pub slur_fold: Option<SlurFold>,
    /// (a prim of no staff's that goes with one on a page line with bands: that staff's band, at fy)
    pub fy: Option<f64>,
    /// "(8)" of an 8va / 8vb line going on through the bar: not drawn there, only in the header of a page
    /// line starting at it (margin)
    pub cont: bool,
    /// a beam across staves: its ends' middles (its stems: the beams' middle at them), where the
    /// room between the staves puts them (render::Fold)
    pub bm: Vec<f64>,
}

/// a marking's key among those moved up or down by hand (L.mark_key): its kind, tick, name (or label)
pub fn mark_key(m: &MarkRec) -> String {
    format!("{}:{}:{}", m.kind, m.tick.map_or(0, |t| (t + 0.5).floor() as i64), m.name.as_deref().or(m.label.as_deref()).unwrap_or(""))
}
/// ...its key among those moved sideways by hand (kept with the heights: "tempo.x:1920:metro"), how far its start is
/// from its tick's place
pub fn x_key(m: &MarkRec) -> String {
    let k = mark_key(m);
    format!("{}.x{}", m.kind, &k[m.kind.len()..])
}
/// whether a marking goes anywhere across when it's dragged sideways: the tempo marks' row (a tempo mark, a tempo text)
pub fn free_x(m: &MarkRec) -> bool {
    m.kind == "tempo" || m.kind == "text" && m.label.as_deref().is_some_and(|l| l.starts_with("tempo:"))
}
/// a prim moved down dy spaces (L.shift_y)
fn shift_y(p: &mut Prim, dy: f64) {
    p.y += dy;
    p.y1 += dy;
    p.y2 += dy;
    p.yc += dy;
    for v in [&mut p.pts, &mut p.a, &mut p.b] { for j in (1..v.len()).step_by(2) { v[j] += dy } }
}

/// a sign of the repeats, to be clicked: the bar it's kept by, which one (repeats.rs's take_off), what it's called
fn repeat_mark(bar: usize, start: i64, name: &str, label: &str) -> MarkRec {
    let label = match name { "start" => "repeat start", "end" => "repeat end", _ => label };
    MarkRec { kind: "repeat", name: Some(name.into()), label: Some(label.into()), bar: Some(bar as i64), tick: Some(start as f64), ..Default::default() }
}

fn glyph_p(g: &'static str, x: f64, y: f64) -> Prim { Prim { k: K::Glyph, g, x, y, ..Default::default() } }
fn rect_p(x: f64, y: f64, w: f64, h: f64) -> Prim { Prim { k: K::Rect, x, y, w, h, ..Default::default() } }
fn line_p(x1: f64, y1: f64, x2: f64, y2: f64, w: f64) -> Prim { Prim { k: K::Line, x1, y1, x2, y2, w, ..Default::default() } }
fn text_p(s: String, x: f64, y: f64, size: f64, italic: bool) -> Prim { Prim { k: K::Text, s, x, y, size, italic, ..Default::default() } }

/// a beam's thickness and how far one beam is from the next, its notes this size (a cue's: never thinner than
/// two stems, so that it reads as a beam)
fn beam_size(k: f64) -> (f64, f64) {
    if k >= 1.0 { return (BEAM, BEAM_GAP) }
    let t = (BEAM * k).max(2.0 * STEM);
    (t, t + (BEAM_GAP - BEAM) * k)
}

/// a clickable notehead: its box, its note (an event's, or a grace note's), its staff (1-based)
#[derive(Clone, Debug)]
pub struct Hit {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    pub staff: usize,
    pub note: Sel,
    pub ev: (usize, EvRef),
}

#[derive(Clone, Debug, Default)]
pub struct Curve {
    pub pts: Vec<f64>,
    pub base: Vec<f64>,
    pub off: Option<Vec<f64>>,
    pub fold: Option<SlurFold>,
}

/// a slur across the staves, as a page line with bands makes its curve again (L.fold_slur): dir
/// (-1 over the notes, 1 under), q: (x, y, staff down from its own, room: at a beam across the
/// staves the beams' middle there, moved as it is, else 0) for each end, then each chord it goes
/// over; off: its shape's offsets
#[derive(Clone, Debug, Default)]
pub struct SlurFold {
    pub dir: f64,
    pub q: Vec<f64>,
    pub off: Option<Vec<f64>>,
}
pub fn slur_fold_value(f: &SlurFold) -> Value {
    let mut m = Map::new();
    m.insert("dir".into(), json!(f.dir));
    m.insert("q".into(), json!(f.q));
    if let Some(o) = &f.off { m.insert("off".into(), json!(o)); }
    Value::Object(m)
}

/// the y of Bezier q (8 numbers, x rising along it) at x
fn bezier_y_at(q: &[f64], x: f64) -> f64 {
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    for _ in 0..30 {
        let t = (lo + hi) / 2.0;
        let u = 1.0 - t;
        if u * u * u * q[0] + 3.0 * u * u * t * q[2] + 3.0 * u * t * t * q[4] + t * t * t * q[6] < x { lo = t } else { hi = t }
    }
    let t = (lo + hi) / 2.0;
    let u = 1.0 - t;
    u * u * u * q[1] + 3.0 * u * u * t * q[3] + 3.0 * u * t * t * q[5] + t * t * t * q[7]
}
/// a slur's curve (L.slur_base, B54): a cubic Bezier from (x1, y1) to (x2, y2) clearing obs (x, the
/// y to stay beyond; dir -1 over, 1 under): its handles a third along, raised from the line between
/// its ends, when that clears them gently (2 spaces at most) and its ends are 2 spaces apart in
/// height at most; else (a climb or fall over notes) an arch, both handles at one height, each from a
/// quarter in to right over its end, the lowest arch of those that clears every one
pub fn slur_base(x1: f64, y1: f64, x2: f64, y2: f64, dir: f64, obs: &[(f64, f64)]) -> Vec<f64> {
    let w = x2 - x1;
    let h0 = (0.5 + 0.05 * w).min(2.0);
    let mut h = h0;
    if w > 0.0 {
        for &(ox, oy) in obs {
            let tt = (ox - x1) / w;
            let s = (std::f64::consts::PI * 0.05f64.max(0.95f64.min(tt))).sin();
            let line = y1 + (y2 - y1) * tt;
            h = h.max(if dir < 0.0 { (line - oy) / s } else { (oy - line) / s });
        }
    }
    let inside = obs.iter().any(|o| o.0 > x1 && o.0 < x2);
    if w <= 0.0 || !inside || (h <= 2.0 && (y2 - y1).abs() <= 2.0) {
        let c = dir * h * 4.0 / 3.0;
        return vec![x1, y1, x1 + w / 3.0, y1 + (y2 - y1) / 3.0 + c, x1 + w * 2.0 / 3.0, y1 + (y2 - y1) * 2.0 / 3.0 + c, x2, y2];
    }
    let y0 = (if dir < 0.0 { y1.min(y2) } else { y1.max(y2) }) + dir * h0 * 4.0 / 3.0;
    let clears = |q: &[f64]| obs.iter().filter(|o| o.0 > x1 && o.0 < x2).all(|&(ox, oy)| {
        let y = bezier_y_at(q, ox);
        !((dir < 0.0 && y > oy) || (dir > 0.0 && y < oy))
    });
    let mut best: Option<(Vec<f64>, f64)> = None;
    for a in [0.25, 0.15, 0.08, 0.02] {
        for b in [0.25, 0.15, 0.08, 0.02] {
            let shape = |r: f64| vec![x1, y1, x1 + w * a, y0 + dir * r, x2 - w * b, y0 + dir * r, x2, y2];
            if !clears(&shape(20.0)) { continue }
            let (mut lo, mut hi) = (0.0f64, 20.0f64);       // (the least raise that clears, by halves)
            if clears(&shape(0.0)) { hi = 0.0 }
            for _ in 0..14 {
                if hi - lo < 0.05 { break }
                let mid = (lo + hi) / 2.0;
                if clears(&shape(mid)) { hi = mid } else { lo = mid }
            }
            if best.as_ref().map_or(true, |b| hi < b.1 - 1e-9) { best = Some((shape(hi), hi)) }
        }
    }
    best.map(|b| b.0).unwrap_or_else(|| vec![x1, y1, x1 + w / 4.0, y0 + dir * 20.0, x2 - w / 4.0, y0 + dir * 20.0, x2, y2])
}

/// a clickable marking
#[derive(Clone, Debug, Default)]
pub struct MarkRec {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    pub kind: &'static str,
    pub staff: Option<usize>,
    pub tick: Option<f64>,
    pub t2: Option<f64>,
    pub label: Option<String>,
    pub name: Option<String>,
    pub bar: Option<i64>,
    pub q1: Option<f64>,
    pub q2: Option<f64>,
    pub ev: Option<(usize, EvRef)>,
    pub curve: Option<Curve>,
    pub ccs: Option<Vec<i64>>,
    pub custom_marks: Option<Vec<crate::model::CustomMark>>,
    pub voice: Option<i64>,
    pub hx: Option<f64>,
    pub hy: Option<f64>,
    pub bar_end: Option<i64>,
    /// a beam's ends, a flag's stem tip: dragged up or down (x, y each); a beam's line to be near
    /// to click it (x1, y1, x2, y2, how near)
    pub anchors: Option<Vec<f64>>,
    pub hit: Option<Vec<f64>>,
    /// a beam across the staves: its ends' middles, where a page line's room puts it (as drawn, B56)
    pub bm: Option<Vec<f64>>,
}

#[derive(Clone, Debug, Default)]
pub struct Header {
    pub clef_x: Option<f64>,
    pub key_x: Option<f64>,
    pub time_x: Option<f64>,
    pub time_w: Option<f64>,
    /// the time signature drawn as C or ¢
    pub time_sym: Option<Sym>,
    pub clef_change_x: Option<f64>,
    pub key_change: bool,
    pub repeat_x: Option<f64>, // (a repeat starting)
}

#[derive(Clone, Debug, Default)]
pub struct Slice {
    pub t: i64,
    pub lead: f64,
    pub minw: f64,
    pub x: f64,
}

#[derive(Clone, Debug, Default)]
pub struct BarPlace {
    pub x: f64,
    pub w: f64,
    pub header: Header,
    pub slices: Vec<Slice>,
    pub all_whole: bool,
    pub first_x: f64,
    pub folded: bool,
    pub multi: Option<usize>,
    pub num: i64,
    pub den: i64,
}
impl BarPlace {
    fn by_t(&self, t: i64) -> Option<&Slice> { self.slices.iter().find(|s| s.t == t) }
}

#[derive(Clone, Debug, Default)]
pub struct StaffInfo {
    pub top: f64,
    pub name: String,
    pub short: Option<String>,
    pub brace: Option<i64>,
    pub clef: String,
    pub key: i64,
    pub minor: Option<bool>,
    pub track: Option<String>,
    pub part: i64,
    pub shift: i64,
    pub group: Option<String>,
    pub grand_part: Option<i64>,
    pub folder: Option<String>,
    pub trans: Option<t::Trans>,
    pub octave_mark: Option<String>,
    pub perc_pitch: Option<i64>,
    /// a drum set's drum map (drums.rs)
    pub drums: crate::drums::DrumMap,
    pub clef_changes: Vec<crate::model::ClefChange>,
    pub bar_clefs: Vec<String>,
    pub keys: Vec<i64>,
}

#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub prims: Vec<Prim>,
    pub owners: Vec<(usize, usize, usize)>, // (each staff's prims: first, end, the staff; 0-based)
    pub by_bar: Vec<Vec<usize>>, // (each bar's prims as ranges: first, last, first, last..., 0-based)
    pub long: Vec<usize>,
    pub conts: Vec<(usize, usize)>, // (the prims a page line's header takes, Prim's cont: its bar, 1-based, the prim)
    pub width: f64,
    pub height: f64,
    pub staves: Vec<StaffInfo>,
    pub measures: Vec<BarPlace>,
    pub timemap: Vec<(f64, f64)>,
    pub mticks: Vec<(i64, i64)>,
    pub hits: Vec<Hit>,
    pub marks: Vec<MarkRec>,
    pub left: f64,
    pub extents: std::sync::OnceLock<Vec<[f64; 4]>>, // (its prims': render.rs's, worked out when it first draws)
    pub place: Option<Place>,
    pub parts: Option<Parts>,
    /// a marking left out of its drawing (R.skip_mark): its parts not taken again
    pub skipped: bool,
    /// each staff's room above and below, as its staves were spaced (Opts::staff_extents)
    pub staff_extents: Vec<(f64, f64)>,
    /// each staff's reach above and below: its extent, and below it the dynamics' and pedals' rows
    /// (what a line hiding the staff under it keeps from the fold: pages::hide_bands)
    pub staff_reach: Vec<(f64, f64)>,
    /// each staff's MIDI lane: where its top is below the staff's top line (spaces); none: it has none
    pub lanes: Vec<Option<f64>>,
    /// ...a controller's lane: its number (none: the velocities'), and its points as laid out
    pub lane_ccs: Vec<Option<i64>>,
    pub lane_pts: Vec<Vec<LanePt>>,
}

/// What a layout's parts are drawn from besides the staves (the Lua's place): the staves' places
/// and sections, the bars' count, the tempo marks... The same, the next layout takes its parts
/// again where their bars are placed the same.
#[derive(Clone, Debug, Default)]
pub struct Place {
    pub tops: Vec<f64>,
    pub tempos: Vec<Tempo>,
    pub height: f64,
    pub above1: f64,
    pub number_first: bool,
    pub repeats: Repeats,
    pub numbers: String,
    pub sections: String,
    pub bars: usize,
}

/// a part of the drawing: its prims (a range of the layout's), their runs in one bar (bar, first,
/// last), its hits' and markings' ranges; the staff it was drawn from (its version), as far as it
/// reaches (a bar, 1-based), the slurs' shapes it was drawn with
#[derive(Clone, Debug, Default)]
pub struct Part {
    pub prims: (usize, usize),
    pub runs: Vec<(Option<usize>, usize, usize)>,
    pub hits: (usize, usize),
    pub marks: (usize, usize),
    pub staff: u64,
    pub reach: Option<usize>,
    pub shapes: String,
}
#[derive(Clone, Debug, Default)]
pub struct StaffParts {
    pub lines: HashMap<(usize, usize), Part>,
    pub marks: Part,
}
/// the parts by line (bars m1, m2, 1-based): each line's barlines, each staff's line, its
/// markings; how many were drawn and taken again
#[derive(Clone, Debug, Default)]
pub struct Parts {
    pub lines: HashMap<(usize, usize), Part>,
    pub staves: Vec<StaffParts>,
    pub drawn: usize,
    pub kept: usize,
}

/// the same frame (L.layout's same_frame: not the score's width, only its own part goes by it)
fn same_frame(a: &Place, b: &Place) -> bool {
    a.height == b.height && a.above1 == b.above1 && a.number_first == b.number_first && a.repeats == b.repeats && a.numbers == b.numbers && a.sections == b.sections
        && a.bars == b.bars && a.tops == b.tops && a.tempos == b.tempos
}
/// a bar placed the same (with its slices and header)
fn same_bar(a: &BarPlace, b: &BarPlace) -> bool {
    let (ha, hb) = (&a.header, &b.header);
    a.x == b.x && a.w == b.w && a.first_x == b.first_x && a.folded == b.folded && a.multi == b.multi && a.all_whole == b.all_whole
        && ha.clef_x == hb.clef_x && ha.key_x == hb.key_x && ha.time_x == hb.time_x && ha.time_w == hb.time_w && ha.time_sym == hb.time_sym
        && ha.clef_change_x == hb.clef_change_x && ha.repeat_x == hb.repeat_x && ha.key_change == hb.key_change
        && a.slices.len() == b.slices.len()
        && a.slices.iter().zip(&b.slices).all(|(s, t)| s.t == t.t && s.x == t.x && s.lead == t.lead && s.minw == t.minw)
}
/// a staff's slurs as reshaped and flipped by hand, as a string
fn slur_key(st: &Staff) -> String {
    let mut parts: Vec<String> = st.slur_shapes.iter().map(|(t, off)| format!("{t}={}", off.iter().map(|v| format!("{v:?}")).collect::<Vec<_>>().join(","))).collect();
    parts.extend(st.slur_flips.keys().map(|t| format!("x{t}")));
    parts.sort();
    parts.join(";")
}

// ---- the time map ----

fn tm_find(tm: &[(f64, f64)], f: usize, v: f64) -> Option<usize> {
    let key = |e: &(f64, f64)| if f == 0 { e.0 } else { e.1 };
    if v > key(&tm[tm.len() - 1]) { return None }
    let (mut lo, mut hi) = (1, tm.len() - 1);
    while lo < hi {
        let mid = (lo + hi) / 2;
        if key(&tm[mid]) < v { lo = mid + 1 } else { hi = mid }
    }
    Some(lo)
}
/// x for a tick (piecewise linear over the time map)
pub fn x_at(tm: &[(f64, f64)], tick: f64) -> f64 {
    if tm.is_empty() { return 0.0 }
    if tick <= tm[0].0 { return tm[0].1 }
    let Some(i) = tm_find(tm, 0, tick) else { return tm[tm.len() - 1].1 };
    let (a, b) = (tm[i - 1], tm[i]);
    if b.0 == a.0 { return b.1 }
    a.1 + (b.1 - a.1) * (tick - a.0) / (b.0 - a.0)
}
/// the tick at an x
pub fn tick_at(tm: &[(f64, f64)], x: f64) -> f64 {
    if tm.is_empty() { return 0.0 }
    if x <= tm[0].1 { return tm[0].0 }
    let Some(i) = tm_find(tm, 1, x) else { return tm[tm.len() - 1].0 };
    let (a, b) = (tm[i - 1], tm[i]);
    if b.1 == a.1 { return b.0 }
    a.0 + (b.0 - a.0) * (x - a.1) / (b.1 - a.1)
}

// ---- shapes ----

/// a key change on one staff: naturals for the old key's accidentals the new one drops, then the new
fn key_change_glyphs(old: i64, new: i64, clef: &str) -> Vec<(&'static str, i64)> {
    let keep: Vec<(&str, i64)> = t::key_signature(new, clef);
    let mut out = Vec::new();
    for a in t::key_signature(old, clef) {
        if !keep.iter().any(|k| k.0 == a.0 && k.1 == a.1) { out.push(("natural", a.1)) }
    }
    out.extend(t::key_signature(new, clef));
    out
}

/// a round bracket of height h centred on yc: its strip's two edges
pub fn paren(x: f64, yc: f64, h: f64, open: bool) -> (Vec<f64>, Vec<f64>) {
    let (mut a, mut b) = (Vec::new(), Vec::new());
    let steps = 14;
    for i in 0..=steps {
        let tt = i as f64 / steps as f64;
        let bulge = (std::f64::consts::PI * tt).sin();
        let cx = if open { x + 0.4 - 0.34 * bulge } else { x + 0.34 * bulge };
        let th = 0.035 + 0.11 * bulge;
        let y = yc - h / 2.0 + h * tt;
        a.push(cx - th / 2.0); a.push(y);
        b.push(cx + th / 2.0); b.push(y);
    }
    (a, b)
}

fn brace_shape(x: f64, y1: f64, y2: f64) -> (Vec<f64>, Vec<f64>, f64) {
    let h = y2 - y1;
    let (ym, hh) = ((y1 + y2) / 2.0, h / 2.0);
    let w = 1.6f64.min(1.0f64.max(h * 0.085));
    let (tmax, tmin) = (0.62f64.min(0.36f64.max(h * 0.042)), 0.04);
    let px = [x, x - 0.85 * w, x - 0.30 * w, x - w];
    let py = [y1, y1 + 0.22 * hh, ym - 0.16 * hh, ym];
    let at = |tt: f64| {
        let u = 1.0 - tt;
        let (a, b, c, d) = (u * u * u, 3.0 * u * u * tt, 3.0 * u * tt * tt, tt * tt * tt);
        let (da, db, dc) = (3.0 * u * u, 6.0 * u * tt, 3.0 * tt * tt);
        (a * px[0] + b * px[1] + c * px[2] + d * px[3], a * py[0] + b * py[1] + c * py[2] + d * py[3],
         da * (px[1] - px[0]) + db * (px[2] - px[1]) + dc * (px[3] - px[2]),
         da * (py[1] - py[0]) + db * (py[2] - py[1]) + dc * (py[3] - py[2]))
    };
    let (mut outer, mut inner) = (Vec::new(), Vec::new());
    let n = 48;
    for half in 0..2 {
        for i in 0..=n {
            let tt = if half == 0 { i as f64 / n as f64 } else { 1.0 - i as f64 / n as f64 };
            let (cx, mut cy, dx, mut dy) = at(tt);
            if half == 1 { cy = 2.0 * ym - cy; dy = -dy }
            let len = (dx * dx + dy * dy).sqrt();
            let (mut nx, mut ny) = (dy / len, -dx / len);
            if half == 1 { nx = -nx; ny = -ny }
            let th = (tmin + (tmax - tmin) * (std::f64::consts::PI * tt.powf(0.8)).sin().powf(0.75) * (1.0 - 0.2 * tt)) / 2.0;
            outer.push(cx + nx * th); outer.push(cy + ny * th);
            inner.push(cx - nx * th); inner.push(cy - ny * th);
        }
    }
    let mut left = x;
    for i in (0..outer.len()).step_by(2) { left = left.min(outer[i]).min(inner[i]) }
    (outer, inner, left)
}

/// a curly brace from y1 to y2, its tips at x: its edges, its left edge
pub fn brace(x: f64, y1: f64, y2: f64) -> (Vec<f64>, Vec<f64>, f64) {
    let (a, b, left) = brace_shape(x, 0.0, y2 - y1);
    let shift = |v: &Vec<f64>| v.iter().enumerate().map(|(i, &c)| if i % 2 == 1 { c + y1 } else { c }).collect::<Vec<_>>();
    (shift(&a), shift(&b), left)
}

/// what braces and section brackets are worked out from: a model's staff, or a layout's
pub trait Braced {
    fn brace(&self) -> Option<i64>;
    fn folder(&self) -> Option<&str>;
}
impl Braced for Staff {
    fn brace(&self) -> Option<i64> { self.brace }
    fn folder(&self) -> Option<&str> { self.folder.as_deref() }
}
impl StaffInfo {
    /// its name abbreviated (page mode, after the first page): as set, else the usual one
    pub fn short_name(&self) -> String { self.short.clone().unwrap_or_else(|| t::abbreviation(&self.name)) }
}
impl Braced for StaffInfo {
    fn brace(&self) -> Option<i64> { self.brace }
    fn folder(&self) -> Option<&str> { self.folder.as_deref() }
}

/// sections: runs of two or more instruments in one folder, as (first, last) staff indices (0-based)
pub fn sections<S: Braced>(staves: &[S]) -> Vec<(usize, usize)> {
    let (mut out, mut i) = (Vec::new(), 0);
    while i < staves.len() {
        let f = staves[i].folder();
        let (mut j, mut n, mut k) = (i, 0, i);
        while f.is_some() && k < staves.len() && staves[k].folder() == f {
            n += 1;
            j = k + staves[k].brace().unwrap_or(1) as usize - 1;
            k = j + 1;
        }
        if n >= 2 { out.push((i, j)); i = j + 1 } else { i += staves[i].brace().unwrap_or(1) as usize }
    }
    out
}

/// the staves each barline runs through: (first, last)
pub fn bar_spans<S: Braced>(staves: &[S]) -> Vec<(usize, usize)> {
    let (mut out, mut i, secs, mut si) = (Vec::new(), 0, sections(staves), 0);
    while i < staves.len() {
        while si < secs.len() && secs[si].1 < i { si += 1 }
        let last = if si < secs.len() && secs[si].0 == i { secs[si].1 } else { i + staves[i].brace().unwrap_or(1) as usize - 1 };
        out.push((i, last));
        i = last + 1;
    }
    out
}

/// a section's square bracket with its horns
fn bracket(add: &mut dyn FnMut(Prim), xr: f64, y1: f64, y2: f64) -> f64 {
    let xl = xr - BRACKET_W;
    // (filled as its horns are, not a rect snapped to the pixels apart from them)
    add(Prim { k: K::Strip, a: vec![xl, y1 - 0.1, xl, y2 + 0.1], b: vec![xr, y1 - 0.1, xr, y2 + 0.1], x: xl, ..Default::default() });   // (into the horns: no seam)
    let (tx, ty) = (xr + 1.75, 1.05);
    let outer = [xl, 0.0, xl, 1.0, xr + 0.35, 1.2, tx, ty];
    let inner = [xr, 0.0, xr, 0.55, xr + 0.5, 0.85, tx, ty];
    let cubic = |q: &[f64; 8], tt: f64| {
        let u = 1.0 - tt;
        let (a, b, c, d) = (u * u * u, 3.0 * u * u * tt, 3.0 * u * tt * tt, tt * tt * tt);
        (a * q[0] + b * q[2] + c * q[4] + d * q[6], a * q[1] + b * q[3] + c * q[5] + d * q[7])
    };
    let (mut h1, mut h2) = (Vec::new(), Vec::new());
    for i in 0..=24 {
        let (ax, ay) = cubic(&outer, i as f64 / 24.0);
        let (bx, by) = cubic(&inner, i as f64 / 24.0);
        h1.push(ax); h1.push(ay);
        h2.push(bx); h2.push(by);
    }
    for dir in [-1.0, 1.0] {
        let y0 = if dir < 0.0 { y1 } else { y2 };
        let (mut a, mut b) = (Vec::new(), Vec::new());
        for i in (0..h1.len()).step_by(2) {
            a.push(h1[i]); a.push(y0 + dir * h1[i + 1]);
            b.push(h2[i]); b.push(y0 + dir * h2[i + 1]);
        }
        add(Prim { k: K::Strip, a, b, x: xl, ..Default::default() });
    }
    xl
}

/// the braces and section brackets left of the system's barline; the room they take
pub fn system_marks<S: Braced>(staves: &[S], top: &dyn Fn(usize) -> f64, add: &mut dyn FnMut(Prim), hidden: Option<&[bool]>) -> f64 {
    let mut bracket_left: HashMap<usize, f64> = HashMap::new();
    let mut left: f64 = 0.0;
    for sec in sections(staves) {
        let Some((a, b)) = visible_span(sec.0, sec.1, hidden) else { continue };
        let edge = bracket(add, -BRACKET_GAP, top(a), top(b) + 4.0);
        for i in sec.0..=sec.1 { bracket_left.insert(i, edge); }
        left = left.min(edge);
    }
    for (i, st) in staves.iter().enumerate() {
        if let Some(b) = st.brace() {
            let last = i + b as usize - 1;
            if last < staves.len() && !hidden.map_or(false, |h| h.get(i).copied().unwrap_or(false)) {
                let x = bracket_left.get(&i).map_or(-0.45, |edge| edge - 0.2);
                let (outer, inner, l) = brace(x, top(i), top(last) + 4.0);
                add(Prim { k: K::Strip, a: outer, b: inner, x: l, ..Default::default() });
                left = left.min(l);
            }
        }
    }
    2.5f64.max(-left + 0.5)
}

/// a page line's header at bar mi (1-based): each staff's lines, its clef and key in force there
/// (no time signature), the system's barline, braces and brackets (L.margin's, no_time); its prims
/// and its width
pub fn margin(lay: &Layout, mi: usize, hidden: Option<&[bool]>) -> (Vec<Prim>, f64) {
    let mut p = Vec::new();
    let staves = &lay.staves;
    let key_of = |s: &StaffInfo| s.keys.get(mi - 1).copied().unwrap_or(s.key);
    let maxkeys = staves.iter().map(|s| key_of(s).abs()).max().unwrap_or(0);
    let (clef_x, key_x) = (0.8, 4.2);
    let time_x = key_x + maxkeys as f64 * 1.0 + if maxkeys > 0 { 0.6 } else { 0.0 };
    let width = time_x + 0.4;
    for (si, s) in staves.iter().enumerate() {
        if hidden.map_or(false, |h| h.get(si).copied().unwrap_or(false)) { continue }   // (a staff the line hides: none of it)
        let top = s.top;
        let name = s.bar_clefs.get(mi - 1).filter(|c| !c.is_empty()).unwrap_or(&s.clef);
        let clef = t::clef(name);
        for line in 0..5 {
            if line == 2 || !clef.one_line { p.push(rect_p(0.0, top + line as f64 - STAFF_LINE / 2.0, width, STAFF_LINE)) }
        }
        p.push(glyph_p(clef.glyph, clef_x, staff_y(top, clef.anchor)));
        if s.octave_mark.as_deref() == Some("8vb") {
            p.push(text_p("8".into(), clef_x + 1.15, staff_y(top, clef.anchor) + 3.6, 1.4, false));
        }
        let mut kx = key_x;
        for (g, pos) in t::key_signature(key_of(s), &s.clef) {
            p.push(glyph_p(g, kx, staff_y(top, pos)));
            kx += 1.0;
        }
    }
    // (an 8va / 8vb line going on from the line before: "(8)" up to where its dashes start again)
    for &(_, i) in lay.conts.iter().filter(|c| c.0 == mi) {
        let si = lay.owners.iter().find(|o| (o.0..o.1).contains(&i)).map(|o| o.2);
        if si.is_some_and(|s| hidden.is_some_and(|h| h.get(s).copied().unwrap_or(false))) { continue }
        p.push(Prim { cont: false, bar: None, x: width - 1.9, ..lay.prims[i].clone() });
    }
    if let Some((a, b)) = if staves.is_empty() { None } else { visible_span(0, staves.len() - 1, hidden) } {
        p.push(rect_p(0.0, staves[a].top, BARLINE, staves[b].top + 4.0 - staves[a].top));
    }
    system_marks(staves, &|i| staves[i].top, &mut |q| p.push(q), hidden);
    (p, width)
}

// ---- a staff's own: its content's extent, its bars' slices ----

/// a verse of lyrics under the one before it (spaces)
const VERSE_ROW: f64 = 1.9;

/// a staff's content above its top line and below its bottom line (spaces): its notes' (and
/// lyrics'). Markings take no room (placed in rows from the notes' extent, drawn where they go: one
/// added or taken away never moves a staff, a line or a page); its rows set
fn staff_extent(st: &mut Staff) -> (f64, f64) {
    let (mut hi, mut lo) = (8i64, 0i64);
    let (mut ink_hi, mut ink_lo) = (8i64, 0i64);       // (the rows': the noteheads' edges too)
    for m in &st.measures {
        for ev in &m.events {
            if ev.chord && ev.cross.is_none() {
                let (mut top, mut bot) = (ev.notes[ev.notes.len() - 1].pos, ev.notes[0].pos);
                ink_hi = ink_hi.max(top + 1);
                ink_lo = ink_lo.min(bot - 1);
                let stem = ev.layout_stem.or(ev.stem);
                // (the stem's reach in steps: 6 at the default 2.5 spaces, 8 at 3.5)
                let reach = (st.stem_len * 2.0).ceil() as i64 + 1;
                if stem == Some("up") { top += reach } else if stem == Some("down") { bot -= reach }
                hi = hi.max(top);
                lo = lo.min(bot);
            }
        }
    }
    let (ink_hi, ink_lo) = (ink_hi.max(hi), ink_lo.min(lo));
    let (above, mut below) = (0f64.max((hi - 8) as f64 / 2.0), 0f64.max(-lo as f64 / 2.0));
    // (their default distance from the notes, 60% of what it was)
    st.text_row = 1.3f64.max((ink_hi - 8) as f64 / 2.0 + 0.8);
    st.dyn_row = 2.2f64.max(-ink_lo as f64 / 2.0 + 1.7);
    st.lyric_row = None;
    if !st.lyrics.is_empty() {                          // lyrics (F27): under the notes, the dynamics under them
        let lr = 3.0f64.max(below + 2.4);
        st.lyric_row = Some(lr);
        let last = lr + VERSE_ROW * st.lyrics.iter().map(|l| l.row()).max().unwrap_or(0) as f64;
        st.dyn_row = last + 2.4;
        below = below.max(last + 0.9);
    }
    if st.dynamics2.is_some() {
        st.dyn_up_row = st.text_row + 0.6;
        st.text_row = st.dyn_up_row + 2.6;
    }
    let has_dyn = st.dynamics2.is_some() || !st.dynamics.is_empty() || !st.hairpins.is_empty();
    st.ped_row = None;
    if !st.pedals.is_empty() {
        st.ped_row = Some(if has_dyn { st.dyn_row + 3.0 } else { st.dyn_row + 1.0 });
    }
    (above, below)
}

/// a rest's key among the markings moved up or down by hand: its tick (a bar's rest: the bar's start), its voice
pub fn rest_key(tick: i64, voice: i64) -> String { format!("rest:{tick}:{voice}") }
/// how many staff positions a rest is moved up by hand (its height kept in spaces down, by halves: a line or a space)
fn rest_moved(dys: &HashMap<String, f64>, tick: i64, voice: i64) -> i64 {
    dys.get(&rest_key(tick, voice)).map_or(0, |dy| -(dy * 2.0).round() as i64)
}
/// a whole or a half rest off the staff (at staff position p, x its left): the ledger lines a note
/// there would have, the one it hangs from or sits on among them (a shorter rest takes none)
fn rest_ledgers(d: &mut Draw, g: &str, x: f64, top: f64, p: i64) {
    if !matches!(g, "restWhole" | "restHalf") { return }
    let (xl, w) = (x - 0.4, width(g) + 0.8);
    let mut at = |q: i64| d.add(Prim { ax: Some(x), ..rect_p(xl, staff_y(top, q) - LEDGER / 2.0, w, LEDGER) });
    let mut q = 10;
    while q <= p { at(q); q += 2 }
    let mut q = -2;
    while q >= p { at(q); q -= 2 }
}

/// a rest's staff position: the middle line (a whole rest hanging from the fourth line); two voices'
/// higher / lower, clear of the other voice's notes
pub fn rest_pos(ev: &Event, g: &str) -> i64 {
    let mut pos = ev.rest_pos.unwrap_or(if g == "restWhole" { 6 } else { 4 });
    let gg = glyph(g);
    if let Some(cb) = ev.clear_below {
        let top = cb as f64 - 2.0 - 2.0 * gg.y1;
        if pos as f64 > top { pos = (top / 2.0).floor() as i64 * 2 }
    } else if let Some(ca) = ev.clear_above {
        let bottom = ca as f64 + 2.0 - 2.0 * gg.y0;
        if (pos as f64) < bottom { pos = (bottom / 2.0).ceil() as i64 * 2 }
    }
    pos
}

/// accidental columns for a chord: each note's x offset, and the room they take
fn place_accidentals(notes: &mut [crate::model::Note], head_left: f64) -> f64 {
    let mut cols: Vec<(f64, Vec<i64>)> = Vec::new();
    for i in (0..notes.len()).rev() {
        let n = &mut notes[i];
        if let Some(acc) = n.acc {
            let w = width(acc) + if n.courtesy { 2.0 * PAREN_W } else { 0.0 };
            let mut c = 0;
            loop {
                if c == cols.len() { cols.push((w, vec![n.pos])); break }
                if cols[c].1.iter().all(|&p| (p - n.pos).abs() >= 6) {
                    cols[c].1.push(n.pos);
                    cols[c].0 = cols[c].0.max(w);
                    break;
                }
                c += 1;
            }
            n.acc_col = c;
        }
    }
    let mut x = -head_left - 0.2;
    let mut col_x = Vec::new();
    for col in &cols {
        x -= col.0;
        col_x.push(x);
        x -= 0.15;
    }
    for n in notes.iter_mut() { if n.acc.is_some() { n.acc_x = Some(col_x[n.acc_col]) } else { n.acc_x = None } }
    if cols.is_empty() { if notes.iter().any(|n| n.ghost) { head_left + PAREN_W + 0.1 } else { 0.0 } } else { -x }
}

/// noteheads a step apart go on the stem's other side (two notes on one line or space too: one pitch, or two
/// with their accidentals, G and G sharp; two drums there only by their heads)
pub(crate) fn displace(ev: &mut Event, hw: f64) -> f64 {
    let close = |lo: &Note, hi: &Note| hi.pos - lo.pos == 1
        || hi.pos == lo.pos && (hi.head != lo.head || hi.pitch == lo.pitch || hi.alter != lo.alter);
    for n in ev.notes.iter_mut() { n.dx = 0.0 }
    let mut left = 0.0;
    let ns = &mut ev.notes;
    if ev.stem == Some("down") {
        for i in (0..ns.len().saturating_sub(1)).rev() {
            if close(&ns[i], &ns[i + 1]) && ns[i + 1].dx == 0.0 { ns[i].dx = -hw; left = hw }
        }
    } else {
        for i in 1..ns.len() {
            if close(&ns[i - 1], &ns[i]) && ns[i - 1].dx == 0.0 { ns[i].dx = hw }
        }
    }
    left
}

/// a staff's part of bar mi's slices: (t, lead, minw, starts a slice) each event; its clef changes'
/// times; whether it's a whole rest only. Its chords' heads, displaced notes and accidentals set.
fn staff_bar(st: &mut Staff, mi: usize) -> (Vec<(i64, f64, f64, bool)>, Vec<i64>, bool) {
    let mut out = Vec::new();
    let mut whole = true;
    let cue = st.cue_scale;
    let mm = &mut st.measures[mi];
    for ev in mm.events.iter_mut() {
        if !ev.whole_rest { whole = false }
        let (mut lead, minw);
        if ev.chord {
            ev.head = head_glyph(ev.written_base());
            let hw = width(ev.head) * if ev.cue { cue } else { 1.0 };
            ev.hw = hw;
            let left = displace(ev, hw);
            let mut ld = place_accidentals(&mut ev.notes, left);
            if ev.cue {                         // (a cue's accidentals as small as its heads, as near them)
                for n in ev.notes.iter_mut() { n.acc_x = n.acc_x.map(|ax| ax * cue) }
                ld *= cue;
            }
            if let Some(gs) = &ev.graces { ld += gs.len() as f64 * GRACE_W + 0.3 }
            lead = ld + left;                   // (an arpeggio's line: none, a marking, drawn in the room before it)
            let mut right = hw;
            for n in &ev.notes { if n.dx > 0.0 { right = 2.0 * hw } }
            // (a whole note's fingered tremolo: room for its strokes between the heads)
            let strokes = if ev.fingered == 1 && ev.stem.is_none() { 2.5 } else { 0.0 };
            minw = right + ev.dots as f64 * 0.9 + 0.5 + strokes;          // (each dot 0.9: two for a double-dotted note)
        } else {
            lead = 0.0;
            let rg = rest_glyph(ev.base);
            minw = 1.6f64.max(rg.map_or(1.2, width) + 0.5) + ev.dots as f64 * 0.9;
        }
        let _ = &mut lead;
        out.push((ev.t, lead, minw, !ev.whole_rest));
    }
    let clefs = mm.clefs.iter().map(|c| c.0).collect();
    (out, clefs, whole)
}

// ---- the prims, drawn into one list in the order the Lua puts its parts together ----

struct Draw<'a> {
    prims: Vec<Prim>,
    runs: Vec<(Option<usize>, usize, usize)>, // (a run of prims in one bar: bar, first, last)
    hits: Vec<Hit>,
    marks: Vec<MarkRec>,
    part_start: usize,
    cur_bar: Option<usize>, // (0-based)
    mlayout: &'a [BarPlace],
    measures: &'a [Measure],
    reach: Option<usize>,   // (the part's: 1-based)
    oc: i64,                // (the prims added now: Prim's oc; a stem to a beam across staves: its bm)
    stem_bm: Option<f64>,
}

impl<'a> Draw<'a> {
    /// a new part from here (the Lua's: its runs its own)
    fn part(&mut self) { self.part_start = self.prims.len() }
    /// a part begun: where its prims, runs, hits and marks start
    fn open(&mut self) -> [usize; 4] {
        self.part();
        self.reach = None;
        [self.prims.len(), self.runs.len(), self.hits.len(), self.marks.len()]
    }
    /// the part begun at s, as drawn (from staff version `staff`, with slurs `shapes`)
    fn close(&self, s: [usize; 4], staff: u64, shapes: String) -> Part {
        Part { prims: (s[0], self.prims.len()), runs: self.runs[s[1]..].to_vec(), hits: (s[2], self.hits.len()),
               marks: (s[3], self.marks.len()), staff, reach: self.reach, shapes }
    }
    /// the last layout's part p taken again: its prims moved over (as they are now: a selection
    /// shown again in place too), its hits and marks
    fn take(&mut self, prev: &mut Layout, p: &Part) -> Part {
        let s = self.open();
        let off = s[0] as isize - p.prims.0 as isize;
        for i in p.prims.0..p.prims.1 { self.prims.push(std::mem::take(&mut prev.prims[i])) }
        for &(b, a, z) in &p.runs { self.runs.push((b, (a as isize + off) as usize, (z as isize + off) as usize)) }
        self.hits.extend(prev.hits[p.hits.0..p.hits.1].iter().cloned());
        self.marks.extend(prev.marks[p.marks.0..p.marks.1].iter().cloned());
        self.reach = p.reach;
        self.close(s, p.staff, p.shapes.clone())
    }
    /// the part drawing something as far as tick (a trill line, where a note plays): the bar there
    fn reach(&mut self, tick: i64) {
        let (mut lo, mut hi) = (1, self.measures.len());
        while lo < hi {
            let mid = (lo + hi + 1) / 2;
            if self.measures[mid - 1].start <= tick { lo = mid } else { hi = mid - 1 }
        }
        self.reach = Some(self.reach.map_or(lo, |r| r.max(lo)));
    }
    fn add(&mut self, p: Prim) {
        let (x1, x2) = match p.k {
            K::Glyph | K::Paren => (Some(p.x), Some(p.x)),
            K::Rect => (Some(p.x), Some(p.x + p.w)),
            K::Poly => (Some(p.pts[0]), Some(p.pts[2])),
            _ => (None, None),
        };
        let bar = match (x1, x2, self.cur_bar) {
            (Some(a), Some(b), Some(mi)) => {
                let ml = &self.mlayout[mi];
                if a >= ml.x - BAR_PAD && b <= ml.x + ml.w + BAR_PAD { Some(mi) } else { None }
            }
            _ => None,
        };
        let n = self.prims.len();
        let mut p = p;
        if self.oc != 0 { p.oc = self.oc }
        self.prims.push(p);
        match self.runs.last_mut() {
            Some(r) if r.0 == bar && r.1 >= self.part_start => r.2 = n,
            _ => self.runs.push((bar, n, n)),
        }
    }
    fn hit(&mut self, h: Hit) { self.hits.push(h) }
    fn mark(&mut self, m: MarkRec) { self.marks.push(m) }
    /// a marking moved up or down by hand (a staff's mark_dy, by mark_key): the prims drawn for it
    /// since n0 and its box, recorded
    fn mark_by_hand(&mut self, dys: &HashMap<String, f64>, n0: usize, mut m: MarkRec) {
        if let Some(&dy) = dys.get(&mark_key(&m)).filter(|&&v| v != 0.0) {
            for p in &mut self.prims[n0..] { shift_y(p, dy) }
            m.y1 += dy;
            m.y2 += dy;
            if let Some(h) = m.hy.as_mut() { *h += dy }
            if let Some(a) = m.anchors.as_mut() {
                for j in (1..a.len()).step_by(2) { a[j] += dy }
            }
        }
        self.marks.push(m)
    }
}

/// how far across by hand a marking of the tempo marks' row was moved (dys: its staff's markings moved by hand, x_key's)
fn by_hand_x(dys: &HashMap<String, f64>, kind: &'static str, tick: f64, name: &Option<String>) -> Option<f64> {
    let m = MarkRec { kind, tick: Some(tick), name: name.clone().filter(|_| kind != "text"), label: name.clone(), ..Default::default() };
    dys.get(&x_key(&m)).copied().filter(|v| *v != 0.0)
}

/// a tie being drawn: where it starts, its side (1 under the notes, -1 over), the chord it starts
/// from (its tick, voice)
#[derive(Clone, Copy)]
struct Tie {
    x: f64,
    y: f64,
    dir: i64,
    tick: i64,
    voice: i64,
}
/// the tie from note k of chord ev (x: the chord's, ny: the note's height), on the side the score
/// puts it, or the other where it was flipped by hand (dys: its staff's markings moved by hand)
fn tie_from(ev: &Event, k: usize, x: f64, ny: f64, dys: &HashMap<String, f64>) -> Tie {
    let (n, voice) = (&ev.notes[k], ev.voice.unwrap_or(1));
    let own = tie_dir(ev, k);
    let dir = if dys.get(&tie_key(ev.tick, n.pitch, voice)).is_some_and(|&v| v != 0.0) { -own } else { own };
    Tie { x: x + n.dx + ev.hw * 0.8, y: ny + dir as f64 * 0.55, dir, tick: ev.tick, voice }
}
/// the key a tie flipped by hand is kept under with its staff's markings moved by hand (marks_dy):
/// the tick of the chord it starts from, its note's pitch and voice (the tie marking's mark_key)
pub fn tie_key(tick: i64, pitch: i64, voice: i64) -> String { format!("tie:{tick}:{pitch}.{voice}") }
/// how high a tie's arc is, drawn len spaces long
pub(crate) fn tie_height(len: f64) -> f64 { (0.45 + 0.06 * len).min(1.2) }
fn tie_dir(ev: &Event, k: usize) -> i64 {
    let n = &ev.notes[k];
    if ev.notes.len() == 1 {
        if ev.stem == Some("up") { 1 } else if ev.stem == Some("down") { -1 } else if n.pos >= 4 { -1 } else { 1 }
    } else if k == ev.notes.len() - 1 { -1 } else if k == 0 { 1 } else if n.pos >= 4 { -1 } else { 1 }
}

/// a staff's tempo texts (Allegro: its texts of the class "tempo")
fn tempo_words(st: &Staff) -> impl Iterator<Item = &crate::model::Text> {
    st.texts.iter().filter(|tx| tx.class.as_deref().or(tx.custom_mark.as_ref().and_then(|m| m.class.as_deref())) == Some("tempo"))
}

pub(crate) const TEMPO_TEXT: [(&str, &str); 5] = [("rit", "rit."), ("accel", "accel."), ("atempo", "a tempo"), ("rubato", "rubato"),
                                       ("recorded", "rubato (as played)")];

fn digits_w(n: i64) -> f64 { n.to_string().chars().map(|d| glyph(&format!("time{d}")).adv).sum() }
fn time_glyph(d: char) -> &'static str {
    ["time0", "time1", "time2", "time3", "time4", "time5", "time6", "time7", "time8", "time9"][d.to_digit(10).unwrap() as usize]
}

/// staves (from model::build, laid out into: their events' places), bars: the layout
///
/// prev: the last layout, its parts taken again (moved over) where what they're drawn from is the same
pub fn layout(staves: &mut [Staff], measures: &[Measure], opts: &Opts, prev: Option<&mut Layout>) -> Layout {
    for st in staves.iter_mut() { st.cue_scale = opts.cue_scale.unwrap_or(CUE_SCALE); st.stem_len = opts.stem_len.unwrap_or(STEM_LEN) }
    let ns = staves.len();
    // vertical placement
    let mut extents: Vec<(f64, f64)> = staves.iter_mut().map(|st| {
        let own = staff_extent(st);
        let Some(&(a, b)) = st.track.as_deref().and_then(|t| opts.staff_extents.get(&extent_key(t, st.grand_part))) else { return own };
        // (a verse under the first makes its room at once: it would be drawn over the next staff)
        let verses = st.lyrics.iter().map(|l| l.row()).max().unwrap_or(0);
        (a, if verses > 0 { b.max(st.lyric_row.unwrap_or(0.0) + VERSE_ROW * verses as f64 + 0.9) } else { b })
    }).collect();
    let above1 = if ns > 0 { extents[0].0 } else { 0.0 };
    let mut reach: Vec<(f64, f64)> = staves.iter().zip(&extents).map(|(st, &(a, b))| {
        let has_dyn = st.dynamics2.is_some() || !st.dynamics.is_empty() || !st.hairpins.is_empty();
        let b = if has_dyn { b.max(st.dyn_row + 1.2) } else { b };
        (a, st.ped_row.map_or(b, |r| b.max(r + 1.5)))
    }).collect();
    // the MIDI lanes: under all the staff reaches (its dynamics, its pedals), which then reaches to the lane's foot;
    // the room below a staff its lane's too
    let lanes: Vec<Option<f64>> = (0..ns).map(|i| lane_under(staves, &opts.lanes, i).then(|| 4.0 + reach[i].1 + LANE_PAD)).collect();
    let (mut lane_ccs, mut lane_pts): (Vec<Option<i64>>, Vec<Vec<LanePt>>) = (vec![None; ns], vec![Vec::new(); ns]);
    for (r, l) in reach.iter_mut().zip(&lanes) { if let Some(l) = l { r.1 = l - 4.0 + LANE_H } }
    let below = |i: usize| lanes[i].map_or(extents[i].1, |l| extents[i].1.max(l - 4.0 + LANE_H));
    let tempos = &opts.tempos;
    // (what's written of the repeats, over the tempo marks where there are any)
    let bar_ticks = |m: usize| measures.get(m).map(|m| (m.start as f64, (m.start + m.len) as f64));
    let word_ticks: Vec<f64> = staves.iter().flat_map(|st| tempo_words(st).map(|tx| tx.tick as f64)).collect();
    let tempo_at = |m: usize| bar_ticks(m).is_some_and(|(a, b)| tempos.iter().map(|t| t.tick).chain(word_ticks.iter().copied()).any(|t| t >= a && t < b));
    let sign_h = |m: usize| if tempo_at(m) { SIGN_OVER_TEMPO } else { SIGN_ROW };
    let signs = opts.repeats.iter().filter(|e| e.1.over()).map(|(&m, s)| (m..m + s.ending.as_ref().map_or(1, |e| e.bars)).map(sign_h).fold(0.0, f64::max)).fold(0.0, f64::max);
    let mut y = 4f64.max(above1 + 2.5).max(if signs > 0.0 { 1.3f64.max(above1 + 1.0) + signs + SIGN_H + 0.6 } else { 0.0 });                 // (tempo marks, fermatas: no room of their own either)
    let mut tops = vec![0.0; ns];
    let mut span_end = 0;
    for i in 0..ns {
        tops[i] = y;
        if let Some(b) = staves[i].brace { span_end = span_end.max(i + 1 + b as usize - 1) }
        if i + 1 < ns {
            let gap = below(i) + extents[i + 1].0 + 1.5;      // (as close as what sticks out of them lets them)
            let grand = staves[i].grand_part == Some(1) && staves[i + 1].grand_part == Some(2);
            let gap = if grand { gap.max(GRAND_GAP) } else { gap };
            let hand = staff_gap(opts, staves[i].track.as_deref());
            y += 4.0 + f64::max(1.0, gap + hand);              // (+ room by hand; a space at least)
            if i + 1 >= span_end && staves[i + 1].folder != staves[i].folder {
                y += folder_gap(opts);
            }
        }

    }
    let height = y + 4.0 + 4f64.max(if ns > 0 { below(ns - 1) } else { 0.0 } + 2.0);
    let _ = &mut extents;

    // horizontal placement
    let stretch = opts.spacing;
    let mut mx = 0.0;
    let mut timemap: Vec<(f64, f64)> = Vec::new();
    let mut mlayout: Vec<BarPlace> = Vec::new();
    let (mut prev_num, mut prev_den, mut prev_sym) = (None, None, None);
    let sym = |mi: usize| opts.time_syms.get(mi).copied().flatten();
    let mut multi: HashMap<usize, usize> = HashMap::new();
    let mut folded: HashMap<usize, usize> = HashMap::new();
    let mut run = (0.0, 0.0, 0usize); // (x0, x1, n)
    if opts.multirest {
        let empty = |mi: usize, staves: &[Staff]| staves.iter().all(|st| {
            st.measures.get(mi).map_or(false, |mm| mm.events.len() == 1 && mm.events[0].whole_rest && !mm.key_change
                                                    && !mm.clef_change && mm.clefs.is_empty())
        });
        let tempo_in = |m: &Measure| opts.tempos.iter().any(|tp| tp.tick >= m.start as f64 && tp.tick < (m.start + m.len) as f64);
        let mut mi = 0;
        while mi < measures.len() {
            let mut j = mi;
            if empty(mi, staves) {
                while j + 1 < measures.len() && !opts.breaks.contains(&(j + 1)) && !opts.unmeasured.iter().any(|&u| u == mi || u == j + 1) && empty(j + 1, staves) && measures[j + 1].num == measures[mi].num
                      && measures[j + 1].den == measures[mi].den && sym(j + 1) == sym(mi) && !tempo_in(&measures[j + 1]) { j += 1 }
                if j > mi {
                    multi.insert(mi, j - mi + 1);
                    for k in mi + 1..=j { folded.insert(k, k - mi); }
                }
            }
            mi = j + 1;
        }
    }
    for (mi, m) in measures.iter().enumerate() {
        if let Some(&f) = folded.get(&mi) {
            mlayout.push(BarPlace { x: mx, w: 0.0, all_whole: true, first_x: mx, folded: true, num: m.num, den: m.den, ..Default::default() });
            timemap.push((m.start as f64, run.0 + (run.1 - run.0) * f as f64 / run.2 as f64));
            prev_num = Some(m.num);
            prev_den = Some(m.den);
            prev_sym = sym(mi);
            continue;
        }
        let mut header = Header::default();
        let mut x = 0.8;
        if mi == 0 {
            header.clef_x = Some(x);
            x += 3.4;
            let maxkeys = staves.iter().map(|st| st.key.abs()).max().unwrap_or(0);
            header.key_x = Some(x);
            x += maxkeys as f64 * 1.0 + if maxkeys > 0 { 0.6 } else { 0.0 };
        } else {
            for st in staves.iter() { if st.measures.get(mi).map_or(false, |b| b.clef_change) { header.clef_change_x = Some(x + 0.2) } }
            if header.clef_change_x.is_some() { x += 0.2 + CLEF_CHANGE_W }
            let mut n = 0;
            for st in staves.iter() {
                if let Some(mm) = st.measures.get(mi) {
                    if mm.key_change {
                        let clef = if mm.clef.is_empty() { st.clef.as_str() } else { mm.clef.as_str() };
                        n = n.max(key_change_glyphs(st.measures[mi - 1].key, mm.key, clef).len());
                    }
                }
            }
            if n > 0 { header.key_x = Some(x + 0.3); header.key_change = true; x += 0.3 + n as f64 * 1.0 + 0.6 }
        }
        let measured = !opts.unmeasured.contains(&mi);
        let own_sym = if measured { sym(mi) } else { None };
        if measured && (Some(m.num) != prev_num || Some(m.den) != prev_den || own_sym != prev_sym) {
            header.time_x = Some(x);
            let tw = own_sym.map_or_else(|| digits_w(m.num).max(digits_w(m.den)), |s| glyph(s.glyph()).adv);
            header.time_w = Some(tw);
            header.time_sym = own_sym;
            x += tw + 1.2;
        }
        (prev_num, prev_den, prev_sym) = if measured { (Some(m.num), Some(m.den), own_sym) } else { (None, None, None) };
        // (a repeat's start: after them)
        if opts.repeats.get(&mi).is_some_and(|s| s.start) {
            header.repeat_x = Some(if x > 0.8 { x } else { 0.0 });
            x += REPEAT_START_W;
        }
        // the slices
        let mut starts: Vec<i64> = Vec::new();
        let mut clef_at_t: Vec<i64> = Vec::new();
        let mut own = Vec::new();
        let mut all_whole = true;
        for st in staves.iter_mut() {
            let c = staff_bar(st, mi);
            if !c.2 { all_whole = false }
            for e in &c.0 { if e.3 && !starts.contains(&e.0) { starts.push(e.0) } }
            for &tt in &c.1 {
                if !starts.contains(&tt) { starts.push(tt) }
                if !clef_at_t.contains(&tt) { clef_at_t.push(tt) }
            }
            own.push(c);
        }
        starts.sort();
        let mut slices: Vec<Slice> = starts.iter().map(|&tt| Slice { t: tt, lead: 0.0, minw: 1.8, x: 0.0 }).collect();
        for c in &own {
            for e in &c.0 {
                if let Some(s) = slices.iter_mut().find(|s| s.t == e.0) {
                    if e.1 > s.lead { s.lead = e.1 }
                    if e.2 > s.minw { s.minw = e.2 }
                }
            }
        }
        for tt in &clef_at_t { if let Some(s) = slices.iter_mut().find(|s| s.t == *tt) { s.lead += CLEF_CHANGE_W } }
        // placed from the bar's start
        let hx = |v: Option<f64>| v.map(|v| v + mx);
        let header = Header { clef_x: hx(header.clef_x), key_x: hx(header.key_x), time_x: hx(header.time_x),
                              clef_change_x: hx(header.clef_change_x), repeat_x: hx(header.repeat_x), ..header };
        let mut x = mx + x;
        let x0 = x + if slices.is_empty() { 0.0 } else { 0.6 };
        x = x0;
        let bar_stretch = stretch * opts.bar_stretch.get(&(mi + 1)).copied().unwrap_or(1.0);
        let mut adv = Vec::new();
        let mut total = 0.0;
        for i in 0..slices.len() {
            let nxt = if i + 1 < slices.len() { slices[i + 1].t } else { m.len };
            let a = (spacing(nxt - slices[i].t) * bar_stretch).max(slices[i].minw);
            adv.push(a);
            total += a;
        }
        let mut extra = opts.bar_extra.get(&(mi + 1)).copied().unwrap_or(0.0);
        if extra < 0.0 && total > 0.0 {
            // less (a line of bars kept together that doesn't fit: Make into system): the room past
            // each slice's own width first, in proportion to it; beyond that, out of the slices' own
            // widths alike (the notes then overlap, but every bar stays on its line)
            let mut free = 0.0;
            for i in 0..slices.len() { free += adv[i] - slices[i].minw }
            let cut = (-extra).min(free);
            let rest = ((-extra - cut) / (total - free)).min(1.0);
            for i in 0..slices.len() {
                let a = adv[i] - if free > 0.0 { cut * (adv[i] - slices[i].minw) / free } else { 0.0 };
                adv[i] = (a - rest * slices[i].minw).max(0.0);
            }
            extra = 0.0;
        }
        let mut free = 0.0;                           // (what the slice before can give of its room)
        for i in 0..slices.len() {
            let a = adv[i] + if total > 0.0 { extra * adv[i] / total } else { 0.0 };
            let by = opts.note_space.get(&(m.start + slices[i].t)).copied().filter(|s| s.is_finite()).unwrap_or(0.0);
            x += slices[i].lead + by.max(-free);
            slices[i].x = x;
            x += a;
            free = (a - slices[i].minw).max(0.0);
            timemap.push(((m.start + slices[i].t) as f64, slices[i].x));
        }
        let multi_n = multi.get(&mi).copied();
        if all_whole {                                // (made narrower: down to its rest's own width)
            let r = if multi_n.is_some() { 7f64.max(11.0 * bar_stretch) } else { 3f64.max(7.0 * bar_stretch) };
            x += (r + extra).max(r.min(1.5));
        }
        let w = x - mx + 0.4 + if opts.repeats.get(&mi).is_some_and(|s| s.end > 0) { REPEAT_END_W } else { 0.0 };
        mlayout.push(BarPlace { x: mx, w, header, slices, all_whole, first_x: x0, folded: false, multi: multi_n, num: m.num, den: m.den });
        if all_whole { timemap.push((m.start as f64, x0)) }
        if let Some(n) = multi_n { run = (x0, mx + w - 0.6, n) }
        mx += w;
    }
    let last = &measures[measures.len() - 1];
    timemap.push(((last.start + last.len) as f64, mx));
    let total_w = mx;
    let staff_info: Vec<StaffInfo> = staves.iter().enumerate().map(|(i, st)| StaffInfo {
        top: tops[i], name: st.name.clone(), short: st.short.clone(), brace: st.brace, clef: st.clef.clone(), key: st.key, minor: st.minor,
        track: st.track.clone(), part: st.part, shift: st.shift, group: st.group.clone(), grand_part: st.grand_part,
        folder: st.folder.clone(), trans: st.trans.clone(), octave_mark: st.octave_mark.clone(), perc_pitch: st.perc_pitch, drums: st.drums.clone(),
        clef_changes: st.clef_changes.clone(), bar_clefs: st.measures.iter().map(|b| b.clef.clone()).collect(),
        keys: st.measures.iter().map(|b| b.key).collect(),
    }).collect();
    let mticks: Vec<(i64, i64)> = measures.iter().map(|m| (m.start, m.len)).collect();
    if opts.widths_only {
        let left = system_marks(staves, &|i| tops[i], &mut |_| {}, None);
        return Layout { width: total_w, height, staves: staff_info, measures: mlayout, timemap, mticks, left, staff_extents: extents, staff_reach: reach, lanes, ..Default::default() };
    }

    let segs: Vec<(usize, usize)> = match &opts.segments {
        Some(s) => s.clone(),
        None => {
            // (8 bars each, but for a beam across a barline: its bars drawn in one, as they're shown, on one line)
            let across = |mi: usize| staves.iter().any(|st| st.measures.get(mi).is_some_and(|b| b.events.iter().any(|e| e.beam_next.is_some())));
            let (mut out, mut m1) = (Vec::new(), 1);
            while m1 <= measures.len() {
                let mut m2 = (m1 + 7).min(measures.len());
                while m2 < measures.len() && across(m2 - 1) { m2 += 1 }
                out.push((m1, m2));
                m1 = m2 + 1;
            }
            out
        }
    };
    let events: usize = staves.iter().map(|st| st.measures.iter().map(|b| b.events.len()).sum::<usize>()).sum();
    let mut d = Draw { prims: Vec::with_capacity(4 * events + 1024), runs: Vec::new(), hits: Vec::new(), marks: Vec::new(), part_start: 0,
                       cur_bar: None, mlayout: &mlayout, measures, reach: None, oc: 0, stem_bm: None };
    // what the parts are drawn from besides the staves: the same as the last layout's, its parts
    // are taken again where their bars are placed the same (and the bars around them: a tie into a
    // line's first chord comes from the bar before), a staff's where it's the same staff, its
    // markings where its slurs are shaped the same and every bar is placed the same
    let sections = staves.iter().map(|s| format!("{}:{}:{}", s.folder.as_deref().unwrap_or("nil"), s.brace.unwrap_or(1), s.clef))
        .collect::<Vec<_>>().join("|");
    let numbers = format!("{}:{}", if opts.bar_numbers.is_empty() { "all" } else { &opts.bar_numbers }, opts.bar_numbers_dy);
    let sections = format!("{sections}|cue {}|stem {}", opts.cue_scale.unwrap_or(CUE_SCALE), opts.stem_len.unwrap_or(STEM_LEN));   // (another cue size, stem length: drawn again)
    let place = Place { tops: tops.clone(), tempos: tempos.to_vec(), height, above1, number_first: opts.number_first, repeats: opts.repeats.clone(), numbers, sections,
                        bars: measures.len() };
    let mut prev = prev.filter(|p| p.parts.is_some() && !p.skipped && p.place.as_ref().map_or(false, |q| same_frame(q, &place))
                                   && p.measures.len() == mlayout.len());
    let same: Vec<bool> = match &prev { Some(p) => p.measures.iter().zip(&mlayout).map(|(a, b)| same_bar(a, b)).collect(), None => Vec::new() };
    let nm = measures.len() as isize;
    let same_bars = |m1: isize, m2: isize| !same.is_empty() && (m1.max(1)..=m2.min(nm)).all(|mi| same[mi as usize - 1]);
    let mut old_parts = prev.as_mut().and_then(|p| p.parts.take()).unwrap_or_default();
    let mut parts = Parts::default();
    // the score's own: staff lines, the system's barline and braces, the tempo marks
    d.part();
    for (i, st) in staves.iter().enumerate() {
        for line in 0..5 {
            if line == 2 || !t::clef(&st.clef).one_line {
                d.add(rect_p(0.0, tops[i] + line as f64 - STAFF_LINE / 2.0, total_w, STAFF_LINE));
            }
        }
    }
    // (the first line's start: a line hiding staves, its system barline, braces and brackets the
    // shown ones', as a later line's header; the room for them all, so it's the same either way)
    let hid1 = opts.hidden_bars.get(&1).map(|v| v.as_slice());
    if let Some((a, b)) = if ns > 0 { visible_span(0, ns - 1, hid1) } else { None } {
        d.add(rect_p(0.0, tops[a], BARLINE, tops[b] + 4.0 - tops[a]))
    }
    let left_room = system_marks(staves, &|i| tops[i], &mut |_| {}, None);
    { let mut add = |p: Prim| d.add(p); system_marks(staves, &|i| tops[i], &mut add, hid1); }
    // tempo marks: a metronome-note glyph plus plain text for "= 120"; rit. / accel. etc. also use text.
    let mut tempo_end: HashMap<u64, f64> = HashMap::new();
    const TEMPO_TEXT_SIZE: f64 = 1.5;
    const TEMPO_TEXT_ADV: f64 = 0.8;
    let tempo_dy = staves.first().map(|s| &s.mark_dy);
    // tempo texts (Allegro): the staves' texts of the class "tempo", in this row, in time with the tempo marks: each
    // after what's before it, a tempo mark at their beat after them (Allegro q = 120). Drawn only: the tempo is the project's
    let words: Vec<(usize, &crate::model::Text)> = staves.iter().enumerate().flat_map(|(si, st)| tempo_words(st).map(move |tx| (si, tx))).collect();
    let mut order: Vec<(f64, bool, usize)> = words.iter().enumerate().map(|(k, w)| (w.1.tick as f64, false, k))
        .chain(tempos.iter().enumerate().map(|(k, tp)| (tp.tick, true, k))).collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let (mut row_end, mut words_end) = (f64::NEG_INFINITY, f64::NEG_INFINITY);   // (the last drawn's end, the last tempo text's)
    for (_, is_mark, k) in order {
        if !is_mark {
            let (si, tx) = words[k];
            const SIZE: f64 = 1.6;
            let tick = tx.tick as f64;
            let label = Some(format!("tempo:{}", tx.text));
            // (moved across by hand: that far from its tick's place, pushed by nothing)
            let x = match by_hand_x(&staves[si].mark_dy, "text", tick, &label) {
                Some(dx) => x_at(&timemap, tick) + dx,
                None => x_at(&timemap, tick).max(row_end + 0.8),
            };
            let yb = tops[0] - 1.3f64.max(above1 + 1.0) - 1.9;
            let w = (tx.text.chars().count() as f64 * SIZE * 0.5).max(0.8);
            let n0 = d.prims.len();
            d.add(Prim { bold: true, ..text_p(tx.text.clone(), x, yb, SIZE, false) });
            d.mark_by_hand(&staves[si].mark_dy, n0, MarkRec { x1: x - 0.2, y1: yb - 1.6, x2: x + w + 0.2, y2: yb + 0.5, kind: "text",
                           tick: Some(tick), custom_marks: tx.custom_mark.clone().map(|m| vec![m]), label,
                           voice: tx.voice, staff: Some(si + 1), ..Default::default() });
            (words_end, row_end) = (x + w, x + w);
            tempo_end.insert(tick.to_bits(), words_end);
            continue
        }
        let tp = &tempos[k];
        let kind = tp.kind.as_deref().unwrap_or("metro");
        let mut x = x_at(&timemap, tp.tick);
        let name = Some(kind.to_string());
        match tempo_dy.and_then(|dys| by_hand_x(dys, "tempo", tp.tick, &name)) {
            Some(dx) => x += dx,
            None => {
                if let Some(&e) = tempo_end.get(&tp.tick.to_bits()) { x = e + 0.8 }
                x = x.max(words_end + 0.8);
            }
        }
        let x0 = x;
        let yb = tops[0] - 1.3f64.max(above1 + 1.0) - 1.9;
        let n0 = d.prims.len();
        if kind == "metro" {
            let mut comp = false;
            for m in measures {
                if (m.start as f64) <= tp.tick && tp.tick < (m.start + m.len) as f64 { comp = (m.den == 8 || m.den == 16) && imod(m.num, 3) == 0 }
            }
            let qpm = tp.qpm.unwrap_or(120.0);
            let beat = tp.beat.unwrap_or(if comp { 1.5 } else { 1.0 });
            let dotted = [0.75, 1.5, 3.0].iter().any(|b| (beat - b).abs() < 1e-6);
            let note = if beat < 0.9 { "e" } else if beat < 1.9 { "q" } else { "h" };
            let q = qpm / beat;
            let num = if (q - (q + 0.5).floor()).abs() < 0.05 { format!("{}", (q + 0.5).floor() as i64) } else { format!("{q:.1}") };
            d.add(Prim { k: K::Metro, s: note.into(), x, y: yb, ..Default::default() });
            x += gl::metro_width(note) + 0.15;
            if dotted {
                d.add(Prim { k: K::Metro, s: ".".into(), x: x - 0.05, y: yb, ..Default::default() });
                x += 0.45;
            }
            let tail = format!("= {num}");
            d.add(Prim { bold: true, ..text_p(tail.clone(), x, yb, TEMPO_TEXT_SIZE, false) });
            x += tail.len() as f64 * TEMPO_TEXT_ADV;
            let m = MarkRec { x1: x0 - 0.2, y1: yb - 2.4, x2: x, y2: yb + 0.6, kind: "tempo", name: Some("metro".into()),
                              tick: Some(tp.tick), q1: tp.qn, staff: Some(1), label: Some("tempo change".into()), ..Default::default() };
            if let Some(dys) = tempo_dy { d.mark_by_hand(dys, n0, m) } else { d.mark(m) }
            tempo_end.insert(tp.tick.to_bits(), x);
            row_end = x;
        } else if let Some(&(_, s)) = TEMPO_TEXT.iter().find(|p| p.0 == kind) {
            if tp.cont != Some(true) {
                d.add(text_p(s.into(), x, yb, TEMPO_TEXT_SIZE, true));
                x += s.len() as f64 * TEMPO_TEXT_ADV;
            }
            if let Some(t2) = tp.t2 {
                let x2 = x_at(&timemap, t2);
                let mut dx = x + 1.0;
                while dx + 0.6 <= x2 {
                    d.add(rect_p(dx, yb - 0.55, 0.6, 0.12));
                    dx += 1.1;
                }
            }
            let m = MarkRec { x1: x0 - 0.2, y1: yb - 1.6, x2: x.max(x0 + 1.2), y2: yb + 0.5, kind: "tempo", name: Some(kind.into()),
                              tick: Some(tp.tick), t2: tp.t2, q1: tp.qn, q2: tp.q2, staff: Some(1), label: Some(s.into()), ..Default::default() };
            if let Some(dys) = tempo_dy { d.mark_by_hand(dys, n0, m) } else { d.mark(m) }
            tempo_end.insert(tp.tick.to_bits(), x);
            row_end = x;
        }
    }

    const SIGN_SCALE: f64 = 0.7;
    let spans = bar_spans(staves);
    // each line's bar numbers and barlines
    for &(m1, m2) in &segs {
        let hid_v = opts.hidden_bars.get(&m1).cloned();   // (a line hiding staves: drawn for the ones it shows)
        let hid = hidden_key(hid_v.as_deref());
        if let Some(o) = old_parts.lines.get(&(m1, m2)).filter(|o| o.shapes == hid && same_bars(m1 as isize, m2 as isize + 1)) {
            let p = d.take(prev.as_mut().unwrap(), o);   // (+ 1: a double barline before a key change)
            parts.lines.insert((m1, m2), p);
            parts.kept += 1;
            continue;
        }
        let s = d.open();
        for mi in m1 - 1..m2 {
            d.cur_bar = Some(mi);
            let ml = &mlayout[mi];
            // (bar numbers: all, a page line's first only, none; moved all together: F67)
            let nmode = if opts.bar_numbers.is_empty() { "all" } else { opts.bar_numbers.as_str() };
            if (mi > 0 || opts.number_first) && !ml.folded && nmode != "none"
                && (nmode != "system" || opts.segments.is_none() || mi + 1 == m1) {
                // (over the line's first shown staff, the same distance on every line, moved with that staff: fy, B58)
                let top_i = if ns > 0 { visible_span(0, ns - 1, opts.hidden_bars.get(&(mi + 1)).map(|v| v.as_slice())).map_or(0, |v| v.0) } else { 0 };
                let (ny, s) = (tops[top_i] - 1.3f64.max(above1 + 1.0) + opts.bar_numbers_dy, (mi + 1).to_string());
                d.add(Prim { fy: Some(tops[top_i] + 2.0), ..text_p(s.clone(), ml.x + 0.3, ny, 1.3, false) });
                d.mark(MarkRec { x1: ml.x + 0.1, y1: ny - 1.2, x2: ml.x + 0.5 + 0.75 * s.len() as f64, y2: ny + 0.3, kind: "barnum",
                                 name: Some(s), tick: Some(measures[mi].start as f64), staff: Some(top_i + 1), label: Some("bar number".into()),
                                 ..Default::default() });
            }
            // (a repeat's barlines, clicked from the first staff shown to the last: of no staff)
            if ns > 0 {
                let (a, b) = visible_span(0, ns - 1, opts.hidden_bars.get(&(mi + 1)).map(|v| v.as_slice())).unwrap_or((0, ns - 1));
                let sign = |x1: f64, x2: f64, name: &str| MarkRec { x1: x1 - 0.1, y1: tops[a], x2: x2 + 0.1, y2: tops[b] + 4.0, ..repeat_mark(mi, measures[mi].start, name, "") };
                if let Some(x) = ml.header.repeat_x { d.mark(sign(x, x + THICK + 0.24 + BARLINE + 0.24 + width("augDot"), "start")) }
                if opts.repeats.get(&mi).is_some_and(|s| s.end > 0) { d.mark(sign(ml.x + ml.w - 0.9 - 0.24 - width("augDot"), ml.x + ml.w, "end")) }
            }
            for &(i0, l0) in &spans {
                let Some((i, l)) = visible_span(i0, l0, opts.hidden_bars.get(&(mi + 1)).map(|v| v.as_slice())) else { continue };
                let span = l - i + 1;
                let (mut yt, mut yb) = (tops[i], tops[i + span - 1] + 4.0);
                if span == 1 && t::clef(&staves[i].clef).one_line { yt = tops[i] + 1.0; yb = tops[i] + 3.0 }
                let rep = opts.repeats.get(&mi);
                let ends = rep.is_some_and(|s| s.end > 0);
                // (the dots of a repeat's barline, on each staff it goes through)
                let hides = opts.hidden_bars.get(&(mi + 1));
                let dots = |d: &mut Draw, x: f64| for k in i..=l {
                    if hides.is_some_and(|h| h.get(k) == Some(&true)) { continue }
                    for pos in [1.5, 2.5] { d.add(glyph_p("augDot", x, tops[k] + pos)) }
                };
                if let Some(x) = ml.header.repeat_x {
                    // (right after one's end: the same thick line)
                    let joined = x == ml.x && mi + 1 != m1 && opts.repeats.get(&(mi.wrapping_sub(1))).is_some_and(|s| s.end > 0);
                    if !joined { d.add(rect_p(x, yt, THICK, yb - yt)) }
                    d.add(rect_p(x + THICK + 0.24, yt, BARLINE, yb - yt));
                    dots(&mut d, x + THICK + 0.24 + BARLINE + 0.24);
                }
                if ends { dots(&mut d, ml.x + ml.w - 0.9 - 0.24 - width("augDot")) }
                if mi == measures.len() - 1 || ends {
                    d.add(Prim { bar: Some(mi + 1), ..rect_p(ml.x + ml.w - 0.9, yt, BARLINE, yb - yt) });
                    d.add(Prim { bar: Some(mi + 1), flush_right: true, ..rect_p(ml.x + ml.w - 0.5, yt, 0.5, yb - yt) });
                } else {
                    d.add(Prim { bar: Some(mi + 1), ..rect_p(ml.x + ml.w - BARLINE, yt, BARLINE, yb - yt) });
                    if staves[i].measures.get(mi + 1).map_or(false, |b| b.key_change) {
                        d.add(Prim { bar: Some(mi + 1), ..rect_p(ml.x + ml.w - BARLINE - 0.55, yt, BARLINE, yb - yt) });
                    }
                }
            }
        }
        // (the repeats' endings and signs, over the line's first shown staff as the bar numbers are)
        for mi in if opts.repeats.is_empty() || ns == 0 { m1 - 1..m1 - 1 } else { m1 - 1..m2 } {
            d.cur_bar = Some(mi);
            let ml = &mlayout[mi];
            let top_i = visible_span(0, ns - 1, opts.hidden_bars.get(&(mi + 1)).map(|v| v.as_slice())).map_or(0, |v| v.0);
            let fy = Some(tops[top_i] + 2.0);
            let base = tops[top_i] - 1.3f64.max(above1 + 1.0);
            let own = opts.repeats.get(&mi);
            let sign = |x1: f64, y1: f64, x2: f64, y2: f64, bar: usize, name: &str, label: &str|
                MarkRec { x1, y1, x2, y2, staff: Some(top_i + 1), tick: Some(measures[mi].start as f64), ..repeat_mark(bar, measures[mi].start, name, label) };
            let mut x = ml.x;
            let mut foot = base - sign_h(mi);
            if let Some((b, e)) = repeats::ending_at(&opts.repeats, mi) {
                foot = base - (b..b + e.bars).map(sign_h).fold(0.0, f64::max);     // (level all along)
                let (x1, x2) = (if b == mi { ml.x + 0.2 } else { ml.x }, ml.x + ml.w - if b + e.bars == mi + 1 { 0.3 } else { 0.0 });
                let y = foot - SIGN_H;
                d.mark(sign(x1, y - 0.2, x2, foot, b, "ending", &e.label()));
                d.add(Prim { fy, ..rect_p(x1, y, x2 - x1, 0.13) });
                if b == mi {
                    d.add(Prim { fy, ..rect_p(x1, y, 0.13, SIGN_H) });
                    let n = e.passes.iter().map(|p| format!("{p}.")).collect::<Vec<_>>().join(" ");
                    x += 0.7 + n.len() as f64 * 0.7 + 0.5;
                    d.add(Prim { fy, ..text_p(n, x1 + 0.5, foot - 0.4, 1.4, false) });
                }
                if b + e.bars == mi + 1 && own.is_some_and(|s| s.end > 0) { d.add(Prim { fy, ..rect_p(x2 - 0.13, y, 0.13, SIGN_H) }) }
            }
            let Some(own) = own else { continue };
            for (on, name) in [(own.segno, "segno"), (own.coda, "coda")] {
                if on {
                    let (g, k) = (glyph(name), SIGN_SCALE);
                    d.add(Prim { fy, scale: Some(k), ..glyph_p(name, x - g.x0 * k, foot + g.y0 * k) });
                    d.mark(sign(x - 0.1, foot - (g.y1 - g.y0) * k - 0.1, x + (g.x1 - g.x0) * k + 0.1, foot + 0.1, mi, name, name));
                    x += (g.x1 - g.x0) * k + 0.5;
                }
            }
            let text = own.after();
            if !text.is_empty() {
                let w = text.chars().count() as f64 * TEMPO_TEXT_ADV;
                let mut x = (ml.x + ml.w - 0.9 - w).max(x);
                d.add(Prim { fy, ..text_p(text, x, foot - 0.4, TEMPO_TEXT_SIZE, true) });
                for (name, label) in own.after_each() {
                    let w = label.chars().count() as f64 * TEMPO_TEXT_ADV;
                    d.mark(sign(x - 0.1, foot - 1.9, x + w, foot + 0.1, mi, name, &label));
                    x += w + 2.0 * TEMPO_TEXT_ADV;
                }
            }
        }
        d.cur_bar = None;
        parts.lines.insert((m1, m2), d.close(s, 0, hid));
        parts.drawn += 1;
    }
    // each staff: its bars line by line, then its markings
    let all_same = same_bars(1, nm);
    let seg_same: Vec<bool> = segs.iter().map(|&(m1, m2)| same_bars(m1 as isize - 1, m2 as isize + 1)).collect();
    let mut owners = Vec::with_capacity(ns);
    for si in 0..ns {
        let first = d.prims.len();
        let ver = staves[si].version;
        let old = old_parts.staves.get_mut(si).map(std::mem::take);
        let mut sp = StaffParts::default();
        for (k, &(m1, m2)) in segs.iter().enumerate() {
            let o = old.as_ref().and_then(|o| o.lines.get(&(m1, m2))).filter(|o| {
                ver != 0 && o.staff == ver && seg_same[k] && o.reach.map_or(true, |r| r <= m2 || same_bars(m2 as isize, r as isize + 1))
            });
            let p = match o {
                Some(o) => { parts.kept += 1; d.take(prev.as_mut().unwrap(), o) }
                None => {
                    parts.drawn += 1;
                    let s = d.open();
                    draw_bars(&mut d, staves, si, m1 - 1, m2 - 1, &tops, measures, &mlayout, &timemap);
                    d.close(s, ver, String::new())
                }
            };
            sp.lines.insert((m1, m2), p);
        }
        let shapes = slur_key(&staves[si]);
        let o = old.as_ref().map(|o| &o.marks).filter(|o| all_same && ver != 0 && o.staff == ver && o.shapes == shapes);
        sp.marks = match o {
            Some(o) => { parts.kept += 1; d.take(prev.as_mut().unwrap(), o) }
            None => {
                parts.drawn += 1;
                let s = d.open();
                draw_marks(&mut d, staves, si, &tops, measures, tempos, &timemap);
                d.close(s, ver, shapes)
            }
        };
        parts.staves.push(sp);
        if let Some(at) = lanes[si] {
            let cc = staves[si].track.as_deref().and_then(|t| opts.lane_cc.get(t));
            let pts = draw_lane(&mut d, staves, si, tops[si] + at, cc, &timemap);
            lane_ccs[si] = cc.map(|c| c.cc);
            lane_pts[si] = pts;
        }
        owners.push((first, d.prims.len(), si));
    }

    // each bar's prims as ranges in the list, the others (long ones) by themselves
    let mut out = Layout { width: total_w, height, staves: staff_info, timemap, mticks, left: left_room, staff_extents: extents.clone(), staff_reach: reach, lanes,
                           lane_ccs, lane_pts, ..Default::default() };
    out.by_bar = vec![Vec::new(); measures.len()];
    for &(bar, a, b) in &d.runs {
        match bar {
            Some(mi) => { out.by_bar[mi].push(a); out.by_bar[mi].push(b) }
            None => out.long.extend(a..=b),
        }
    }
    out.prims = d.prims;
    out.owners = owners;
    out.conts = out.prims.iter().enumerate().filter(|(_, p)| p.cont).filter_map(|(i, p)| Some((p.bar?, i))).collect();
    out.hits = d.hits;
    out.marks = d.marks;
    out.measures = mlayout;
    out.place = Some(place);
    out.parts = Some(parts);
    out
}

/// whether staff i shows a MIDI lane: its track's on, and it's the track's last staff (a grand staff's lower)
fn lane_under(staves: &[Staff], lanes: &HashSet<String>, i: usize) -> bool {
    staves[i].track.as_deref().is_some_and(|t| lanes.contains(t)) && lane_staff(staves, i)
}
/// whether staff i (0-based) is where its track's MIDI lane goes: its track's last staff (a grand staff's lower one)
pub fn lane_staff(staves: &[Staff], i: usize) -> bool {
    let Some(track) = staves.get(i).and_then(|s| s.track.as_deref()) else { return false };
    staves.get(i + 1).is_none_or(|next| next.track.as_deref() != Some(track))
}

/// a velocity's bar in a lane: where across (under its head; a chord's notes side by side), its hit (its place
/// in the layout's hits), its note's velocity and whether it's selected
#[derive(Clone, Debug, PartialEq)]
pub struct LaneBar { pub x: f64, pub hit: usize, pub vel: i64, pub sel: Option<bool> }

/// the velocities' bars of the lane under staff si (0-based), by x: each note that has a velocity, of every staff of
/// its track (a grand staff's two)
pub fn lane_bars(hits: &[Hit], staves: &[Staff], si: usize) -> Vec<LaneBar> {
    let track = staves.get(si).and_then(|s| s.track.as_deref());
    let of = |s: usize| s == si || track.is_some() && staves.get(s).and_then(|x| x.track.as_deref()) == track;
    let mut bars: Vec<LaneBar> = hits.iter().enumerate().filter_map(|(hit, h)| match &h.note {
        Sel::Note(s, r, k) if of(*s) => {
            let n = &staves.get(*s)?.ev(*r).notes.get(*k)?;
            Some(LaneBar { x: (h.x1 + h.x2) / 2.0, hit, vel: n.vel?, sel: n.sel })
        }
        _ => None,
    }).collect();
    bars.sort_by(|a, b| a.x.total_cmp(&b.x));
    let mut last = f64::NEG_INFINITY;
    for b in &mut bars {
        if b.x - last < 0.6 { b.x = last + 0.6 }
        last = b.x;
    }
    bars
}
/// a velocity's height in a lane whose top is at y: where its bar's top is, and its foot (0's line)
/// a lane's velocity at a height in it (y: the lane's top), not kept to 0..127: lane_y's other way
pub fn lane_vel(y: f64, at: f64) -> f64 { let (top, foot) = (y + LANE_IN, y + LANE_H - LANE_IN); (foot - at) / (foot - top) * 127.0 }
/// a velocity's head in a lane: a dot this wide (spaces), on its bar's top
pub const LANE_HEAD: f64 = 0.7;
pub fn lane_y(y: f64, vel: i64) -> (f64, f64) {
    let (top, foot) = (y + LANE_IN, y + LANE_H - LANE_IN);
    (foot - (foot - top) * vel.clamp(0, 127) as f64 / 127.0, foot)
}

/// staff si's MIDI lane, its top at y: a band a bar, faintly shaded, with rules at 127, 64 and 0, and a bar
/// for each of the staff's notes up to its velocity, where its head is (a selected note's in the selection's
/// colour, as its head; a chord's side by side). The bars' prims each in its bar, so a page line draws its own.
/// staff si's MIDI lane at y: its ground bar by bar, then its notes' velocities, or a controller's line and points
/// (cc); those points as laid out
fn draw_lane(d: &mut Draw, staves: &[Staff], si: usize, y: f64, cc: Option<&LaneCc>, timemap: &[(f64, f64)]) -> Vec<LanePt> {
    let (top, foot) = (y + LANE_IN, y + LANE_H - LANE_IN);       // (127's line, 0's)
    let heads = if cc.is_some() { Vec::new() } else { lane_bars(&d.hits, staves, si) };
    let mut k = 0;
    for mi in 0..d.mlayout.len() {
        let m = &d.mlayout[mi];                                // (the first bar's from where its music starts, past the score's clef and time,
        let x1 = if mi == 0 { m.x.max(m.first_x - 1.0) } else { m.x };   //  as later lines' lanes start past their margins)
        let x2 = m.x + m.w;
        let bar = Some(mi + 1);                                // (drawn on its own page line only)
        if x2 <= x1 { continue }
        d.cur_bar = Some(mi);
        d.add(Prim { alpha: Some(0.04), bar, ..rect_p(x1, y, x2 - x1, LANE_H) });
        for (ry, a) in [(top, 0.12), ((top + foot) / 2.0, 0.12), (foot, 0.4)] {
            d.add(Prim { alpha: Some(a), bar, ..rect_p(x1, ry - LANE_RULE / 2.0, x2 - x1, LANE_RULE) });
        }
        while k < heads.len() && heads[k].x < x2 {
            let LaneBar { x, hit, vel, sel } = heads[k].clone();
            k += 1;
            let sel_ref = d.hits[hit].note.clone();
            let (vy, _) = lane_y(y, vel);
            d.add(Prim { alpha: Some(0.6), sel, sel_ref: sel_ref.clone(), bar, ..rect_p(x - 0.2, vy, 0.4, foot - vy) });
            let k = LANE_HEAD / glyph("augDot").adv;               // (the augmentation dot, as wide as a head: round)
            d.add(Prim { sel, sel_ref, bar, scale: Some(k), ..glyph_p("augDot", x - LANE_HEAD / 2.0, vy) });
        }
    }
    d.cur_bar = None;
    let Some(cc) = cc else { return Vec::new() };
    // a controller's: its line, a piece in each bar it goes through, and its points
    let bars: Vec<(f64, f64)> = d.mlayout.iter().enumerate().map(|(mi, m)| (if mi == 0 { m.x.max(m.first_x - 1.0) } else { m.x }, m.x + m.w)).collect();
    let (start, end) = (bars.first().map_or(0.0, |b| b.0), bars.last().map_or(0.0, |b| b.1));
    let pts: Vec<LanePt> = cc.pts.iter().map(|p| LanePt { x: x_at(timemap, p.t), pt: p.clone() }).filter(|p| p.x >= start && p.x <= end).collect();
    let line: Vec<(f64, i64, i64)> = pts.iter().map(|p| (p.x, p.pt.v, p.pt.shape)).collect();
    let vy = |v: f64| foot - (foot - top) * v.clamp(0.0, 127.0) / 127.0;
    for (x1, v1, x2, v2) in cc_pieces(&line, end) {
        for (mi, &(b1, b2)) in bars.iter().enumerate() {
            let (a, b) = (x1.max(b1), x2.min(b2));
            if b < a || (b == a && x1 != x2) || (x1 == x2 && !(x1 >= b1 && x1 < b2)) { continue }
            let at = |x: f64| if x2 > x1 { v1 + (v2 - v1) * (x - x1) / (x2 - x1) } else { v1 };
            d.cur_bar = Some(mi);
            let (ya, yb) = if x1 == x2 { (vy(v1), vy(v2)) } else { (vy(at(a)), vy(at(b))) };
            d.add(Prim { alpha: Some(0.7), bar: Some(mi + 1), ..line_p(a, ya, b, yb, LANE_LINE) });
        }
    }
    for p in &pts {
        let Some(mi) = bars.iter().position(|&(b1, b2)| p.x >= b1 && p.x < b2).or((!bars.is_empty()).then(|| bars.len() - 1)) else { continue };
        d.cur_bar = Some(mi);
        let k = LANE_DOT / glyph("augDot").adv;
        d.add(Prim { bar: Some(mi + 1), scale: Some(k), ..glyph_p("augDot", p.x - LANE_DOT / 2.0, vy(p.pt.v as f64)) });
    }
    d.cur_bar = None;
    pts
}

/// a staff's bars m1 to m2 (0-based): headers, clef / key / time changes, rests, then its chords
/// (heads, accidentals, ledger lines, dots, stems, flags, beams) and tuplets
#[allow(clippy::too_many_arguments)]
fn draw_bars(d: &mut Draw, staves: &mut [Staff], si: usize, m1: usize, m2: usize, tops: &[f64], measures: &[Measure],
             mlayout: &[BarPlace], timemap: &[(f64, f64)]) {
    let top = tops[si];
    for mi in m1..=m2 {
        d.cur_bar = Some(mi);
        let m = &measures[mi];
        let ml = &mlayout[mi];
        let h = &ml.header;
        let st = &staves[si];
        let clef = t::clef(&st.clef);
        if let Some(cx) = h.clef_x {
            d.add(glyph_p(clef.glyph, cx, staff_y(top, clef.anchor)));
            if st.octave_mark.as_deref() == Some("8vb") {
                d.add(text_p("8".into(), cx + 1.15, staff_y(top, clef.anchor) + 3.6, 1.4, false));
            }
            let mut kx = h.key_x.unwrap();
            for (g, pos) in t::key_signature(st.key, &st.clef) {
                d.add(glyph_p(g, kx, staff_y(top, pos)));
                kx += 1.0;
            }
        }
        let clef_change = |d: &mut Draw, name: &str, x: f64, tick: i64| {
            let (c, sc) = (t::clef(name), CLEF_CHANGE_SCALE);
            let y = staff_y(top, c.anchor);
            let g = glyph(c.glyph);
            d.add(Prim { scale: Some(sc), ..glyph_p(c.glyph, x, y) });
            d.mark(MarkRec { x1: x - 0.1, y1: y - g.y1 * sc, x2: x + g.x1 * sc + 0.1, y2: y - g.y0 * sc, kind: "clef",
                             staff: Some(si + 1), tick: Some(tick as f64), label: Some("clef change".into()), ..Default::default() });
        };
        let bar = &st.measures[mi];
        if let (Some(cx), true) = (h.clef_change_x, bar.clef_change) { clef_change(d, &bar.clef, cx, m.start) }
        for c in &bar.clefs {
            if let Some(s) = ml.by_t(c.0) { clef_change(d, &c.2, s.x - s.lead + 0.15, c.1) }
        }
        if h.key_change && bar.key_change {
            let kx0 = h.key_x.unwrap();
            let mut kx = kx0;
            let clef_name = if bar.clef.is_empty() { st.clef.as_str() } else { bar.clef.as_str() };
            for (g, pos) in key_change_glyphs(st.measures[mi - 1].key, bar.key, clef_name) {
                d.add(glyph_p(g, kx, staff_y(top, pos)));
                kx += 1.0;
            }
            d.mark(MarkRec { x1: kx0 - 0.2, y1: top - 1.0, x2: kx.max(kx0 + 1.0) + 0.2, y2: top + 5.0, kind: "keysig", staff: Some(si + 1),
                             tick: Some(m.start as f64), bar: Some(mi as i64), label: Some("key signature".into()), ..Default::default() });
        }
        if let Some(tx) = h.time_x {
            let tw = h.time_w.unwrap();
            if let Some(s) = h.time_sym { d.add(glyph_p(s.glyph(), tx, staff_y(top, 4))) }
            for (n, pos) in [(m.num, 6), (m.den, 2)].into_iter().filter(|_| h.time_sym.is_none()) {
                let s = n.to_string();
                let w: f64 = s.chars().map(|c| glyph(time_glyph(c)).adv).sum();
                let mut x = tx + (tw - w) / 2.0;
                for c in s.chars() {
                    d.add(glyph_p(time_glyph(c), x, staff_y(top, pos)));
                    x += glyph(time_glyph(c)).adv;
                }
            }
            d.mark(MarkRec { x1: tx - 0.2, y1: top - 0.2, x2: tx + tw + 0.2, y2: top + 4.2, kind: "timesig", staff: Some(si + 1),
                             tick: Some(m.start as f64), bar: Some(mi as i64), label: Some("time signature".into()), ..Default::default() });
        }
        let nev = staves[si].measures[mi].events.len();
        for ei in 0..nev {
            let ev = &staves[si].measures[mi].events[ei];
            if ev.hidden {
                if !ev.chord && !ev.whole_rest {
                    let x = ml.by_t(ev.t).unwrap().x;
                    staves[si].measures[mi].events[ei].x = Some(x);
                }
            } else if ev.whole_rest && ml.folded {
            } else if ev.whole_rest && ml.multi.is_some() {
                let (x1, x2, yc) = (ml.first_x + 0.6, ml.x + ml.w - 1.4, staff_y(top, 4));
                d.add(rect_p(x1, yc - 0.32, x2 - x1, 0.64));
                d.add(rect_p(x1, staff_y(top, 6), BARLINE, 2.0));
                d.add(rect_p(x2 - BARLINE, staff_y(top, 6), BARLINE, 2.0));
                let digits = ml.multi.unwrap().to_string();
                let w: f64 = digits.chars().map(|c| glyph(time_glyph(c)).adv).sum();
                let mut nx = (x1 + x2 - w) / 2.0;
                for c in digits.chars() {
                    d.add(glyph_p(time_glyph(c), nx, staff_y(top, 11)));
                    nx += glyph(time_glyph(c)).adv;
                }
            } else if ev.whole_rest {
                let (g, voice, (start, end)) = ("restWhole", ev.voice.unwrap_or(1), (m.start, m.start + m.len));
                let (rw, gg) = (width(g), glyph(g));
                // (a bar of rests: 3.5 spaces in, or in the middle of one made narrower, its barline dragged)
                let cx = if !ml.slices.is_empty() { ml.x + ml.w / 2.0 } else { (ml.first_x + 3.5).min((ml.first_x + ml.x + ml.w - 0.4) / 2.0) };
                let (sx, rp) = (cx - rw / 2.0, rest_pos(ev, g) + rest_moved(&staves[si].mark_dy, start, voice));
                let ry = staff_y(top, rp);
                d.add(glyph_p(g, sx, ry));
                rest_ledgers(d, g, sx, top, rp);
                d.mark(MarkRec { x1: sx + gg.x0 - 0.2, y1: ry - gg.y1 - 0.2, x2: sx + gg.x1 + 0.2, y2: ry - gg.y0 + 0.2, kind: "rest",
                                 staff: Some(si + 1), label: Some("rest".into()), tick: Some(start as f64), t2: Some(end as f64),
                                 bar_end: Some(end), voice: Some(voice), ..Default::default() });
            } else if !ev.chord {
                let s = ml.by_t(ev.t).unwrap();
                let g = rest_glyph(ev.base).unwrap_or("restQuarter");
                let sx = s.x;
                let (voice, moved) = (ev.voice.unwrap_or(1), rest_moved(&staves[si].mark_dy, ev.tick, ev.voice.unwrap_or(1)));
                let rp = rest_pos(ev, g) + moved;
                d.add(glyph_p(g, sx, staff_y(top, rp)));
                rest_ledgers(d, g, sx, top, rp);
                // (its dots in the space they were in, moved with it)
                let dp = 5 + moved + if moved & 1 == 0 { 0 } else if moved > 0 { 1 } else { -1 };
                for dot in 0..ev.dots { d.add(glyph_p("augDot", sx + width(g) + 0.35 + dot as f64 * 0.9, staff_y(top, dp))) }
                let (gg, ry) = (glyph(g), staff_y(top, rp));
                let t2 = ev.tick + match ev.tuplet { Some(tp) => crate::util::round((ev.dur * tp.normal) as f64 / tp.num as f64) as i64, None => ev.dur };
                d.mark(MarkRec { x1: sx + gg.x0 - 0.2, y1: ry - gg.y1 - 0.2, x2: sx + gg.x1 + ev.dots as f64 * 0.9 + 0.2,
                                 y2: ry - gg.y0 + 0.2, kind: "rest", staff: Some(si + 1), label: Some("rest".into()), tick: Some(ev.tick as f64),
                                 t2: Some(t2 as f64), bar_end: Some(measures[mi].start + measures[mi].len), voice: Some(voice), ..Default::default() });
                staves[si].measures[mi].events[ei].x = Some(sx);
            } else {
                let x = ml.by_t(ev.t).unwrap().x + ev.xoff.unwrap_or(0.0);
                let cross_top = ev.cross.map(|c| tops[(si as i64 + c) as usize]);
                let e = &mut staves[si].measures[mi].events[ei];
                e.x = Some(x);
                e.top = Some(top);
                e.cross_top = cross_top;
            }
        }
    }
    // ties into the first bar: from the bar before
    let mut ties: HashMap<(i64, bool), Tie> = HashMap::new();
    if m1 > 0 {
        for ev in &staves[si].measures[m1 - 1].events {
            if ev.chord {
                if let Some(x) = ev.x {
                    let ctop = ev.cross_top.unwrap_or(top);
                    for (k, n) in ev.notes.iter().enumerate() {
                        if n.tie_end { ties.remove(&(n.pitch, n.twin)); }
                        if n.tie_start { ties.insert((n.pitch, n.twin), tie_from(ev, k, x, staff_y(ctop, n.pos), &staves[si].mark_dy)); }
                    }
                }
            }
        }
    }
    for mi in m1..=m2 {
        d.cur_bar = Some(mi);
        let nev = staves[si].measures[mi].events.len();
        let mut done = vec![false; nev];
        let mut i = 0;
        while i < nev {
            if done[i] { i += 1; continue }
            let ev = &staves[si].measures[mi].events[i];
            if ev.chord && ev.beam_group.is_some() {
                let gid = ev.beam_group;
                let group: Vec<usize> = (i..nev).filter(|&j| staves[si].measures[mi].events[j].beam_group == gid).collect();
                for &j in &group { done[j] = true }
                i += 1;
                let first = EvRef { mi, ei: group[0] };
                // (a beam across barlines: whole where it starts on this line, else from the line's start)
                let (refs, left, right) = if ev.beam_prev.is_some() || ev.beam_next.is_some() {
                    match beam_piece(&staves[si], first, m1, m2) { Some(p) => p, None => continue }
                } else {
                    (group.iter().map(|&ei| EvRef { mi, ei }).collect(), None, None)
                };
                if refs.len() == 1 && left.is_none() && right.is_none() {
                    // (a chord left alone, its bar beamed to one not shown with it: a cue's)
                    d.oc = staves[si].ev(first).cross.unwrap_or(0);
                    draw_chord(d, staves, si, first, None, top, &mut ties, timemap);
                    d.oc = 0;
                    continue
                }
                draw_beam_group(d, staves, si, &refs, top, &mut ties, timemap, left, right);
                d.cur_bar = Some(mi);
            } else {
                if ev.chord {
                    d.oc = ev.cross.unwrap_or(0);
                    draw_chord(d, staves, si, EvRef { mi, ei: i }, None, top, &mut ties, timemap);
                    d.oc = 0;
                }
                i += 1;
            }
        }
    }
    // tuplets
    for mi in m1..=m2 {
        d.cur_bar = Some(mi);
        let events = &staves[si].measures[mi].events;
        let mut i = 0;
        while i < events.len() {
            let Some(tp) = events[i].tuplet else { i += 1; continue };
            let mut j = i;
            while j + 1 < events.len() && events[j + 1].tuplet == Some(tp) { j += 1 }
            let (mut x1, mut x2, mut votes, mut hi, mut lo) = (f64::INFINITY, f64::NEG_INFINITY, 0, top - 1.0, top + 5.0);
            let (mut one_beam, mut gid) = (true, None);
            for ev in &events[i..=j] {
                if let Some(x) = ev.x { x1 = x1.min(x); x2 = x2.max(x + if ev.chord { ev.hw } else { 1.2 }) }
                if ev.chord {
                    votes += if ev.stem == Some("down") { -1 } else { 1 };
                    let (mut yt, mut yb) = (staff_y(top, ev.notes[ev.notes.len() - 1].pos) - 0.6, staff_y(top, ev.notes[0].pos) + 0.6);
                    if let Some(tip) = ev.tip { yt = yt.min(tip); yb = yb.max(tip) }
                    hi = hi.min(yt);
                    lo = lo.max(yb);
                    if ev.beam_group.is_none() || (gid.is_some() && ev.beam_group != gid) { one_beam = false }
                    gid = ev.beam_group;
                } else {
                    one_beam = false;
                }
            }
            if x1 < x2 {
                let above = votes >= 0;
                let y = if above { hi - 0.8 } else { lo + 1.7 };
                let cx = (x1 + x2) / 2.0;
                d.add(text_p(tp.num.to_string(), cx - 0.35, y, 1.4, true));
                if !one_beam {
                    let (yb, hook) = (y - 0.55, if above { 0.55 } else { -0.55 });
                    d.add(line_p(x1, yb, cx - 0.8, yb, 0.1));
                    d.add(line_p(cx + 0.8, yb, x2, yb, 0.1));
                    d.add(line_p(x1, yb - 0.05, x1, yb + hook, 0.1));
                    d.add(line_p(x2, yb - 0.05, x2, yb + hook, 0.1));
                }
            }
            i = j + 1;
        }
    }
    // 8va / 8vb lines (F29): "8va" over the passage's first note (8vb under it), dashes to its last
    // note's end and a hook down (up), clear of its notes; drawn bar by bar (each a page line's own)
    for o in staves[si].ottavas.clone() {
        let (mut x1, mut x2, mut b1, mut b2): (Option<f64>, f64, usize, usize) = (None, 0.0, 0, 0);
        let (mut hi, mut lo): (Option<f64>, Option<f64>) = (None, None);
        for (mi, mm) in staves[si].measures.iter().enumerate() {
            for ev in &mm.events {
                let Some(x) = ev.x else { continue };
                if ev.tick < o.t1 || ev.tick >= o.t2 { continue }
                if x1.is_none() { x1 = Some(x); b1 = mi }
                x2 = x + if ev.chord { ev.hw } else { 1.2 };
                b2 = mi;
                if ev.chord {
                    let (mut yt, mut yb) = (staff_y(top, ev.notes[ev.notes.len() - 1].pos) - 0.6, staff_y(top, ev.notes[0].pos) + 0.6);
                    if let Some(tip) = ev.tip { yt = yt.min(tip); yb = yb.max(tip) }
                    hi = Some(hi.map_or(yt, |h| h.min(yt)));
                    lo = Some(lo.map_or(yb, |l| l.max(yb)));
                }
            }
        }
        let Some(x1) = x1 else { continue };
        let up = o.dir > 0;
        let y = if up { (top - 2.2).min(hi.unwrap_or(top) - 1.0) } else { (top + 6.6).max(lo.unwrap_or(top + 4.0) + 1.6) };
        let yl = y - 0.55;
        for mi in m1.max(b1)..=m2.min(b2) {
            d.cur_bar = Some(mi);
            let ml = &mlayout[mi];
            let two = o.dir.abs() > 1;
            let xa = if mi == b1 { x1 + if two { 3.4 } else { 2.4 } } else { ml.x };
            let xb = if mi == b2 { x2 } else { ml.x + ml.w };
            if mi == b1 { d.add(text_p(match o.dir { 2.. => "15ma", 1 => "8va", -1 | 0 => "8vb", _ => "15mb" }.into(), x1, y, 1.4, true)) }
            else { d.add(Prim { cont: true, bar: Some(mi + 1), fy: Some(top + 2.0), ..text_p(if two { "(15)" } else { "(8)" }.into(), ml.x, y, 1.4, true) }) }
            let mut dx = xa;
            while dx + 0.6 <= xb {
                d.add(rect_p(dx, yl - 0.05, 0.6, 0.1));
                dx += 1.1;
            }
            if mi == b2 { d.add(rect_p(x2 - 0.1, if up { yl } else { yl - 1.0 }, 0.1, 1.0)) }
        }
    }
    // lyrics (F27): each syllable centred under the chord at its tick, on its verse's row (its
    // width estimated: 0.62 of its size a character, as the Lua); a hyphen midway to the next
    // syllable of its word, an extender to the end of the last note before the next syllable
    if let Some(row) = staves[si].lyric_row {
        let size = 1.5;
        let mut at: HashMap<i64, (f64, f64, usize)> = HashMap::new();
        let mut chords: Vec<(i64, f64, f64)> = Vec::new();
        for (mi, mm) in staves[si].measures.iter().enumerate() {
            for ev in &mm.events {
                let Some(x) = ev.x else { continue };
                if ev.chord && !at.contains_key(&ev.tick) {
                    at.insert(ev.tick, (x, ev.hw, mi));
                    chords.push((ev.tick, x, ev.hw));
                }
            }
        }
        let width = |s: &str| 0.62 * size * s.chars().count() as f64;
        let lyrics = staves[si].lyrics.clone();
        for (i, ly) in lyrics.iter().enumerate() {
            let Some(&(cx, chw, cmi)) = at.get(&ly.tick) else { continue };
            if cmi < m1 || cmi > m2 { continue }
            d.cur_bar = Some(cmi);
            let y = top + 4.0 + row + VERSE_ROW * ly.row() as f64;
            let w = width(&ly.text);
            let x = cx + chw / 2.0 - w / 2.0;
            d.add(text_p(ly.text.clone(), x, y, size, false));
            let nxt = lyrics[i + 1..].iter().find(|n| n.row() == ly.row());
            let cn = nxt.and_then(|n| at.get(&n.tick));
            if let (true, Some(n), Some(&(nx, nhw, _))) = (ly.hyphen, nxt, cn) {
                let (a, b) = (x + w, nx + nhw / 2.0 - width(&n.text) / 2.0);
                if b - a > 0.8 { d.add(rect_p((a + b) / 2.0 - 0.3, y - 0.5, 0.6, 0.1)) }
            } else if ly.extend {
                let mut xe = None;
                for &(t, chx, chhw) in &chords {
                    if t > ly.tick && nxt.map_or(true, |n| t < n.tick) { xe = Some(chx + chhw) }
                }
                let xe = xe.unwrap_or(cx + chw);
                if xe - (x + w + 0.2) > 0.3 { d.add(rect_p(x + w + 0.2, y + 0.05, xe - (x + w + 0.2), 0.1)) }
            }
        }
    }
    d.cur_bar = None;
}

/// a beam group: its geometry, its chords, its beams. refs: its chords, in order (a beam across a barline:
/// those of the bars it goes over on this page line); left, right: how many of its beams go on past the
/// line's start, its end, to its chords on the line before, after (as far as a stub there)
#[allow(clippy::too_many_arguments)]
fn draw_beam_group(d: &mut Draw, staves: &mut [Staff], si: usize, refs: &[EvRef], top: f64,
                   ties: &mut HashMap<(i64, bool), Tie>, timemap: &[(f64, f64)], left: Option<i64>, right: Option<i64>) {
    let n = refs.len();
    let bar = d.cur_bar;
    let ev0 = staves[si].ev(refs[0]);
    let fingered = ev0.fingered > 0;
    let ck = if ev0.cue { staves[si].cue_scale } else { 1.0 };         // (a cue's: small)
    let (bt, bg) = beam_size(ck);
    let stem_len = staves[si].stem_len;
    if fingered && ev0.stem.is_none() { return draw_whole_tremolo(d, staves, si, refs, top, ties, timemap) }
    // (a quarter's strokes clear of its stems and under their ends: to the stems, they'd be an 8th's beams)
    let floating = fingered && ev0.written_base() < 2 * TPQ;

    let maxb = refs.iter().map(|&r| staves[si].ev(r).beams.unwrap_or(0)).max().unwrap_or(0);
    let gtops: Vec<f64> = refs.iter().map(|&r| staves[si].ev(r).cross_top.unwrap_or(top)).collect();
    let mixed = gtops.iter().any(|&g| g != gtops[0]);
    let mut xs = vec![0.0; n];
    let mut up = true;
    let tips: Vec<f64>;
    let beam_line: Box<dyn Fn(f64) -> f64>;
    let mut forced = None;
    let mut different = false;
    for &r in refs {
        let look = staves[si].ev(r).look.as_deref().unwrap_or("");
        let dir = if look.contains('u') { Some("up") } else if look.contains('d') { Some("down") } else { None };
        if let Some(dir) = dir {
            different |= forced.is_some() && forced != Some(dir);
            forced = Some(dir);
        }
    }
    if mixed && (forced.is_none() || different) {
        let (mut upper, mut lower) = (f64::INFINITY, f64::NEG_INFINITY);
        for &g in &gtops { upper = upper.min(g); lower = lower.max(g) }
        let depth = BEAM + (maxb - 1) as f64 * BEAM_GAP;
        let mut y = (upper + 4.0 + lower) / 2.0 - depth / 2.0;
        for k in 0..n {
            let ev = staves[si].ev_mut(refs[k]);
            let look = ev.look.as_deref().unwrap_or("");
            ev.stem = Some(if look.contains('u') { "up" } else if look.contains('d') { "down" }
                else if gtops[k] == upper { "down" } else { "up" });
            let x = ev.x.unwrap();
            xs[k] = if ev.stem == Some("up") { x + ev.hw - STEM } else { x };
        }
        // Fit staff-relative pitch contour, so crossing staves is not a melodic leap.
        let mx = xs.iter().sum::<f64>() / n as f64;
        let rel: Vec<f64> = refs.iter().map(|&r| {
            let ev = staves[si].ev(r);
            -(ev.notes[0].pos + ev.notes[ev.notes.len() - 1].pos) as f64 / 4.0
        }).collect();
        let my = rel.iter().sum::<f64>() / n as f64;
        let cov: f64 = (0..n).map(|k| (xs[k] - mx) * (rel[k] - my)).sum();
        let variance: f64 = xs.iter().map(|x| (x - mx).powi(2)).sum();
        let mut slope = if variance > 0.0 { cov / variance } else { 0.0 };
        let width = xs[n - 1] - xs[0];
        let limit = if n == 2 { 0.5 } else { 1.0 };
        if width > 0.0 { slope = slope.clamp(-limit / width, limit / width) }
        let (mut below_upper, mut above_lower) = (f64::NEG_INFINITY, f64::INFINITY);
        for k in 0..n {
            let ev = staves[si].ev(refs[k]);
            let rise = slope * (xs[k] - mx);
            if ev.stem == Some("down") {
                below_upper = below_upper.max(staff_y(gtops[k], ev.notes[0].pos) + 2.0 - rise);
            } else {
                above_lower = above_lower.min(staff_y(gtops[k], ev.notes[ev.notes.len() - 1].pos) - 2.0 - depth - rise);
            }
        }
        y = y.min(above_lower).max(below_upper);
        tips = (0..n).map(|k| {
            let ev = staves[si].ev(refs[k]);
            let tip = y + slope * (xs[k] - mx);
            if ev.stem == Some("down") { tip + BEAM + (ev.beams.unwrap_or(0) - 1) as f64 * BEAM_GAP } else { tip }
        }).collect();
        beam_line = Box::new(move |xx| y + slope * (xx - mx));
    } else {
        up = forced.or(staves[si].ev(refs[0]).stem) == Some("up");
        let extra = if ck < 1.0 { bg } else { 0.75 } * (maxb - 1) as f64;
        let mut nat = vec![0.0; n];
        for k in 0..n {
            let gtop = gtops[k];
            let ev = staves[si].ev_mut(refs[k]);
            ev.stem = Some(if up { "up" } else { "down" });
            let x = ev.x.unwrap();
            xs[k] = if up { x + ev.hw - STEM } else { x };
            nat[k] = if up {
                (staff_y(gtop, ev.notes[ev.notes.len() - 1].pos) - stem_len * ck - extra).min(staff_y(gtop, 4))
            } else {
                (staff_y(gtop, ev.notes[0].pos) + stem_len * ck + extra).max(staff_y(gtop, 4))
            };
        }
        let dx = xs[n - 1] - xs[0];
        let limit = if n == 2 { 0.5 } else { 1.0 };
        let rise = (nat[n - 1] - nat[0]).min(limit).max(-limit);
        let slope = if dx > 0.0 { rise / dx } else { 0.0 };
        let (x0, n0) = (xs[0], nat[0]);
        let line = move |xx: f64| n0 + slope * (xx - x0);
        let mut shift: f64 = 0.0;
        for k in 0..n {
            let dd = line(xs[k]) - nat[k];
            shift = if up { shift.max(dd) } else { shift.min(dd) };
        }
        tips = (0..n).map(|k| line(xs[k]) - shift).collect();
        beam_line = Box::new(move |xx| line(xx) - shift);
    }
    // (going on past the line's start or end: a stub before its first stem, after its last, inside the bar)
    let xl = left.map(|_| { let ml = &d.mlayout[refs[0].mi]; (xs[0] - STUB).max(ml.x + 0.4).min(xs[0] - 0.6) });
    let xr = right.map(|_| { let ml = &d.mlayout[refs[n - 1].mi]; (xs[n - 1] + STEM + STUB).min(ml.x + ml.w - 0.4).max(xs[n - 1] + STEM + 0.6) });
    let (ex1, ex2) = (xl.unwrap_or(xs[0]), xr.unwrap_or(xs[n - 1] + STEM));   // (where it's drawn from and to)
    // its ends moved up or down by hand (each turning it about the other): the stems in between to it
    // (its ends: its first and last stems; a chord's alone, its stem and the stub's end)
    let (bx1, bx2) = if n > 1 { (xs[0], xs[n - 1]) } else { (xl.unwrap_or(xs[0]), xr.map_or(xs[0], |x| x - STEM)) };
    let (t0, bv) = { let e = staves[si].ev(refs[0]); (e.tick, e.voice.unwrap_or(1)) };
    let oa = staves[si].mark_dy.get(&format!("beam:{}:{}.1", t0, bv)).copied().unwrap_or(0.0);
    let ob = staves[si].mark_dy.get(&format!("beam:{}:{}.2", t0, bv)).copied().unwrap_or(0.0);
    let shift = move |xx: f64| oa + (ob - oa) * if bx2 > bx1 { (xx - bx1) / (bx2 - bx1) } else { 0.0 };
    let tips: Vec<f64> = (0..n).map(|k| tips[k] + shift(xs[k])).collect();
    let beam_line: Box<dyn Fn(f64) -> f64> = Box::new(move |xx| beam_line(xx) + shift(xx));
    let upper_top = gtops.iter().copied().fold(f64::INFINITY, f64::min);   // (each chord with its staff, the beams with the upper)
    let bdepth = BEAM + (maxb - 1) as f64 * BEAM_GAP;          // (across the staves: the beams' middle)
    let bmid = |xx: f64| beam_line(xx) + if up { 1.0 } else { -1.0 } * bdepth / 2.0;
    let mut upper_oc = 0;
    for k in 0..n {
        let cross = staves[si].ev(refs[k]).cross.unwrap_or(0);
        staves[si].ev_mut(refs[k]).beam_across = mixed;
        staves[si].ev_mut(refs[k]).beam_mid = if mixed { bmid(xs[k]) } else { 0.0 };
        d.oc = cross;
        d.stem_bm = if mixed { Some(bmid(xs[k])) } else { None };
        d.cur_bar = Some(refs[k].mi);
        if gtops[k] == upper_top { upper_oc = cross }
        draw_chord(d, staves, si, refs[k], Some(tips[k]), top, ties, timemap);
    }
    d.cur_bar = Some(refs[0].mi);
    d.oc = upper_oc;
    d.stem_bm = None;
    let mut sel: Option<bool> = Some(false);
    for &r in refs { for nn in &staves[si].ev(r).notes { sel = lua_or(sel, nn.sel) } }
    let shared = std::sync::Arc::new(refs.to_vec());
    let gx: Vec<f64> = refs.iter().map(|&r| staves[si].ev(r).x.unwrap()).collect();
    let beams: Vec<i64> = refs.iter().map(|&r| staves[si].ev(r).beams.unwrap_or(0)).collect();
    let beam = |d: &mut Draw, xa: f64, xb: f64, level: i64, a1: f64, a2: f64| {
        let off = ((level - 1) as f64 * bg + if floating { 0.4 } else { 0.0 }) * if up { 1.0 } else { -1.0 };
        let (ya, yb) = (beam_line(xa) + off, beam_line(xb) + off);
        let th = if up { bt } else { -bt };
        d.add(Prim { k: K::Poly, pts: vec![xa, ya, xb, yb, xb, yb + th, xa, ya + th], sel,
                     sel_ref: Sel::Beam(si, shared.clone()), ax1: Some(a1), ax2: Some(a2),
                     bm: if mixed { vec![bmid(xa), bmid(xb)] } else { Vec::new() }, ..Default::default() });
    };
    if fingered {
        let n0 = d.prims.len();
        let (xa, xb) = if floating { (xs[0] + STEM + 0.45, xs[n - 1] - 0.45) } else { (xs[0], xs[n - 1] + STEM) };
        for level in 1..=maxb { beam(d, xa, xb, level, gx[0], gx[n - 1]) }
        d.oc = 0;
        tremolo_mark(d, &staves[si], si, refs[0], n0);
        d.cur_bar = bar;
        return
    }
    beam(d, ex1, ex2, 1, gx[0], gx[n - 1]);
    for level in 2..=maxb {
        let mut k = 0;
        while k < n {
            if beams[k] >= level {
                let mut j = k;
                while j + 1 < n && beams[j + 1] >= level { j += 1 }
                // (a beam going on past the line's start or end: to the stub's end there)
                let from = xl.filter(|_| k == 0 && left.is_some_and(|b| b >= level));
                let to = xr.filter(|_| j == n - 1 && right.is_some_and(|b| b >= level));
                if j > k || from.is_some() || to.is_some() { beam(d, from.unwrap_or(xs[k]), to.unwrap_or(xs[j] + STEM), level, gx[k], gx[j]) }
                else if k == 0 { beam(d, xs[k], xs[k] + 1.1, level, gx[k], gx[k]) }
                else { beam(d, xs[k] + STEM - 1.1, xs[k] + STEM, level, gx[k], gx[k]) }
                k = j + 1;
            } else {
                k += 1;
            }
        }
    }
    d.oc = 0;
    d.cur_bar = bar;
    if ck < 1.0 { return }
    // clickable: the primary beam's ends its anchors (dragged: that end, turning about the other);
    // near its line (from its stub's end); a beam across a barline: the tick of its last chord here too
    let depth = BEAM + (maxb - 1) as f64 * BEAM_GAP;
    let (ya, yb) = (beam_line(bx1), beam_line(bx2));
    let (ea, eb) = (xl.map_or(ya, |x| beam_line(x)), xr.map_or(yb, |x| beam_line(x)));
    let dir = if up { 1.0 } else { -1.0 };
    let (h, mid) = (dir * BEAM / 2.0, dir * depth / 2.0);
    let (lo, hi) = (ya.min(yb).min(ea).min(eb), ya.max(yb).max(ea).max(eb));
    let across = left.is_some() || right.is_some() || refs[0].mi != refs[n - 1].mi;
    d.mark(MarkRec { x1: ex1 - 0.2, y1: if up { lo - 0.3 } else { lo - depth - 0.3 }, x2: ex2 + 0.2,
                     y2: if up { hi + depth + 0.3 } else { hi + 0.3 }, kind: "beam", staff: Some(si + 1), tick: Some(t0 as f64),
                     t2: across.then(|| staves[si].ev(refs[n - 1]).tick as f64),
                     voice: Some(bv), label: Some("beam".into()), name: Some(bv.to_string()),
                     anchors: Some(vec![bx1 + STEM / 2.0, ya + h, bx2 + STEM / 2.0, yb + h]),
                     hit: Some(vec![ex1, ea + mid, ex2, eb + mid, depth / 2.0 + 0.35]),
                     bm: if mixed { Some(vec![bmid(ex1), bmid(ex2)]) } else { None }, ..Default::default() });
}

/// a beam across barlines on a page line of bars m1 to m2 (0-based), r its first chord in its bar there:
/// its chords on the line, and how many of its beams go on past the line's start and its end (a line
/// in the middle of it: from its first bar there); none: drawn with its bars before, on this line
fn beam_piece(st: &Staff, r: EvRef, m1: usize, m2: usize) -> Option<(Vec<EvRef>, Option<i64>, Option<i64>)> {
    let chain = st.beam_of(r);
    let a = chain.iter().position(|c| c.mi >= m1)?;
    if chain[a].mi < r.mi { return None }
    let b = chain.iter().rposition(|c| c.mi <= m2)?;
    let beams = |k: usize| st.ev(chain[k]).beams.unwrap_or(0);
    let left = (a > 0).then(|| beams(a - 1).min(beams(a)));
    let right = (b + 1 < chain.len()).then(|| beams(b + 1).min(beams(b)));
    Some((chain[a..=b].to_vec(), left, right))
}

/// a fingered tremolo of a whole note: its two chords, its strokes between their heads
#[allow(clippy::too_many_arguments)]
fn draw_whole_tremolo(d: &mut Draw, staves: &mut [Staff], si: usize, refs: &[EvRef], top: f64,
                      ties: &mut HashMap<(i64, bool), Tie>, timemap: &[(f64, f64)]) {
    for &r in refs {
        d.oc = staves[si].ev(r).cross.unwrap_or(0);
        draw_chord(d, staves, si, r, None, top, ties, timemap);
    }
    d.oc = 0;
    let (a, b) = (staves[si].ev(refs[0]), staves[si].ev(refs[1]));
    let mid = |e: &Event| staff_y(e.cross_top.unwrap_or(top), 0) - (e.notes[0].pos + e.notes[e.notes.len() - 1].pos) as f64 / 4.0;
    let (ya, yb) = (mid(a), mid(b));
    let yc = (ya + yb) / 2.0;
    let right = a.notes.iter().map(|n| n.dx).fold(0.0, f64::max) + a.hw + a.dots as f64 * 0.9;
    let left = b.notes.iter().flat_map(|n| [Some(n.dx), n.acc_x]).flatten().fold(0.0, f64::min)
        - b.graces.as_ref().map_or(0.0, |g| g.len() as f64 * GRACE_W + 0.3);
    let (gx, gb) = (a.x.unwrap(), b.x.unwrap());
    let (mut x1, mut x2) = (gx + right + 0.5, gb + left - 0.5);
    if x2 - x1 < 1.0 { let c = (x1 + x2) / 2.0; x1 = c - 0.5; x2 = c + 0.5 }
    let steep = 0.25 * (x2 - x1);
    let rise = (yb - ya).clamp(-steep, steep);
    let mut sel: Option<bool> = Some(false);
    for n in a.notes.iter().chain(&b.notes) { sel = lua_or(sel, n.sel) }
    let shared = std::sync::Arc::new(refs.to_vec());
    let strokes = a.beams.unwrap_or(1);
    let depth = BEAM + (strokes - 1) as f64 * BEAM_GAP;
    let n0 = d.prims.len();
    for k in 0..strokes {
        let y = yc - depth / 2.0 + k as f64 * BEAM_GAP;
        let (y1, y2) = (y - rise / 2.0, y + rise / 2.0);
        d.add(Prim { k: K::Poly, pts: vec![x1, y1, x2, y2, x2, y2 + BEAM, x1, y1 + BEAM], sel, sel_ref: Sel::Beam(si, shared.clone()),
                     ax1: Some(gx), ax2: Some(gb), ..Default::default() });
    }
    tremolo_mark(d, &staves[si], si, refs[0], n0);
}

/// a fingered tremolo's strokes (the prims from n0 on) made clickable, as its first chord's tremolo
fn tremolo_mark(d: &mut Draw, st: &Staff, si: usize, r: EvRef, n0: usize) {
    let pts = |k: usize| d.prims[n0..].iter().flat_map(move |p| p.pts.iter().skip(k).step_by(2).copied());
    let span = |k: usize| pts(k).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
    let ((x1, x2), (y1, y2)) = (span(0), span(1));
    let ev = st.ev(r);
    d.mark_by_hand(&st.mark_dy, n0, MarkRec { x1: x1 - 0.1, y1: y1 - 0.2, x2: x2 + 0.1, y2: y2 + 0.2, kind: "artic", name: Some("tremolo".into()),
                     ev: Some((si, r)), tick: Some(ev.tick as f64), staff: Some(si + 1), voice: ev.voice, label: Some("tremolo".into()), ..Default::default() });
}

/// a chord: noteheads, accidentals, grace notes, ornaments, ledger lines, dots, stem, flags,
/// tremolo, articulations, ties
#[allow(clippy::too_many_arguments)]
fn draw_chord(d: &mut Draw, staves: &mut [Staff], si: usize, r: EvRef, beam_tip: Option<f64>, staff_top: f64,
              ties: &mut HashMap<(i64, bool), Tie>, timemap: &[(f64, f64)]) {
    let (stem_x, tip_v, art_top, art_bot) = draw_chord_of(d, &staves[si], si, r, beam_tip, staff_top, ties, timemap);
    let e = staves[si].ev_mut(r);
    e.stem_x = stem_x;
    e.tip = tip_v;
    e.art_top = art_top;
    e.art_bot = art_bot;
}

/// draw_chord's drawing: the chord as it is; what's worked out (stem's x, its tip, how far the
/// articulations reach above and below) for draw_chord to keep on it
#[allow(clippy::too_many_arguments)]
fn draw_chord_of(d: &mut Draw, st: &Staff, si: usize, r: EvRef, beam_tip: Option<f64>, staff_top: f64,
                 ties: &mut HashMap<(i64, bool), Tie>, timemap: &[(f64, f64)]) -> (Option<f64>, Option<f64>, Option<f64>, Option<f64>) {
    let ev = st.ev(r);
    let top = ev.cross_top.unwrap_or(staff_top);
    let hw = ev.hw;
    let x = ev.x.unwrap();
    // (a cue's: small, and not to be picked)
    let cs = if ev.cue { st.cue_scale } else { 1.0 };
    let small = ev.cue.then_some(cs);
    let mut sel_any: Option<bool> = Some(false);
    for (k, n) in ev.notes.iter().enumerate() {
        let ny = staff_y(top, n.pos);
        if n.diff == Some(true) {
            if let (Some(ps), Some(pe)) = (n.play_s, n.play_e) {
                d.reach(pe);
                let bx1 = x_at(timemap, ps as f64);
                let bx2 = (bx1 + 0.4).max(x_at(timemap, pe as f64));
                d.add(Prim { diff: Some(true), only_diff: true, alpha: Some(0.3), ..rect_p(bx1, ny - 0.22, bx2 - bx1, 0.44) });
            }
        }
        let sref = Sel::Note(si, r, k);
        let head = n.head.map_or(ev.head, |h| glyph_of(h, ev.written_base()));
        // (a drum's head, wider or narrower than the usual one: its side to the stem; with none, in the middle)
        let w = width(head) * cs;
        let side = if ev.stem.is_none() { (hw - w) / 2.0 } else if (ev.stem == Some("up")) == (n.dx == 0.0) { hw - w } else { 0.0 };
        d.add(Prim { sel: n.sel, sel_ref: sref.clone(), diff: n.diff, scale: small,
                     fo: if ev.stem == Some("up") && n.dx == 0.0 { Some(w - STEM) } else { None },
                     ..glyph_p(head, x + n.dx + side, ny) });
        // (a head shared with the other voice's note: the upper voice's picked by its top half, the lower's its bottom)
        let (y1, y2) = match n.shared { Some(true) => (ny - 0.6, ny), Some(false) => (ny, ny + 0.6), None => (ny - 0.6, ny + 0.6) };
        if !ev.cue { d.hit(Hit { x1: x + n.dx - 0.2, y1, x2: x + n.dx + hw + 0.2, y2, staff: si + 1, note: sref.clone(), ev: (si, r) }) }
        if n.ghost {
            for (px, open) in [(x + n.dx + side - PAREN_W + 0.02, true), (x + n.dx + side + w + 0.1, false)] {
                d.add(Prim { k: K::Paren, x: px, yc: ny, h: 1.5, open, sel: n.sel, sel_ref: sref.clone(), ..Default::default() });
            }
        }
        if let Some(acc) = n.acc {
            if n.courtesy {
                let g = glyph(acc);
                let ax = x + n.acc_x.unwrap();
                let (yc, h) = (ny - (g.y0 + g.y1) / 2.0, 2.2f64.max(g.y1 - g.y0 + 0.3));
                d.add(Prim { k: K::Paren, x: ax, yc, h, open: true, sel: n.sel, sel_ref: sref.clone(), ..Default::default() });
                d.add(Prim { sel: n.sel, sel_ref: sref.clone(), ..glyph_p(acc, ax + PAREN_W, ny) });
                d.add(Prim { k: K::Paren, x: ax + PAREN_W + width(acc) + 0.16, yc, h, open: false, sel: n.sel, sel_ref: sref.clone(), ..Default::default() });
            } else {
                d.add(Prim { sel: n.sel, sel_ref: sref.clone(), scale: small, ..glyph_p(acc, x + n.acc_x.unwrap(), ny) });
            }
        }
        sel_any = lua_or(sel_any, n.sel);
    }
    // grace notes
    if let Some(gs) = &ev.graces {
        let mut first: f64 = 0.0;
        for n in &ev.notes { if let Some(ax) = n.acc_x { first = first.min(ax) } }
        let (gsc, ghw) = (GRACE_SCALE, hw * GRACE_SCALE);
        for (k, g) in gs.iter().enumerate() {
            let gx = x + first - 0.3 - (gs.len() - k) as f64 * GRACE_W;
            let gy = staff_y(top, g.pos);
            let sref = Sel::Grace(si, r, k);
            d.add(Prim { scale: Some(gsc), sel: g.sel, sel_ref: sref.clone(), ..glyph_p(g.head.map_or("noteheadBlack", |h| glyph_of(h, TPQ)), gx, gy) });
            if let Some(acc) = g.acc {
                d.add(Prim { scale: Some(gsc), sel: g.sel, sel_ref: sref.clone(), ..glyph_p(acc, gx - width(acc) * gsc - 0.15, gy) });
            }
            let sx = gx + ghw - STEM;
            d.add(Prim { sel: g.sel, sel_ref: sref.clone(), ..rect_p(sx, gy - 2.3, STEM, 2.2) });
            d.add(Prim { scale: Some(gsc * FLAG_SCALE), sel: g.sel, sel_ref: sref.clone(),
                         ..glyph_p("flag8Up", sx, flag_y("flag8Up", gy - 2.3, true, 1, gsc * FLAG_SCALE)) });
            if g.grace.as_ref().and_then(Value::as_str) != Some("p") {
                d.add(Prim { sel: g.sel, sel_ref: sref.clone(), ..line_p(sx - 0.45, gy - 0.9, sx + 0.75, gy - 1.9, 0.1) });
            }
            let mut p = -2;
            while p >= g.pos { d.add(rect_p(gx - 0.25, staff_y(top, p) - LEDGER / 2.0, ghw + 0.5, LEDGER)); p -= 2 }
            let mut p = 10;
            while p <= g.pos { d.add(rect_p(gx - 0.25, staff_y(top, p) - LEDGER / 2.0, ghw + 0.5, LEDGER)); p += 2 }
            d.hit(Hit { x1: gx - 0.15, y1: gy - 0.45, x2: gx + ghw + 0.15, y2: gy + 0.45, staff: si + 1, ev: (si, r), note: sref });
        }
    }
    // an ornament
    let lo = ev.notes[0].pos;
    let hi = ev.notes[ev.notes.len() - 1].pos;
    if let Some(orn) = ev.orn.as_deref().filter(|o| *o != "gl") {
        let hy = staff_y(top, hi);
        let oy = (top - 0.85).min(hy - 1.15).min(if ev.stem == Some("up") { hy - 4.0 } else { f64::INFINITY });
        let g = match orn { "tr" | "tl" => Some("ornamentTrill"), "mo" => Some("ornamentMordent"), "ml" => Some("ornamentMordentLower"),
                            "tu" => Some("ornamentTurn"), _ => None };
        let n0 = d.prims.len();
        if let (Some(g), "tl") = (g, orn) {
            d.add(glyph_p(g, x, oy));
            let end = ev.orn_end.unwrap_or(ev.tick + ev.dur);
            d.reach(end);
            let mut xe = x_at(timemap, end as f64) - 0.6;
            let mut dx = x + width(g) + 0.4;
            while dx + 0.2 <= xe {
                d.add(rect_p(dx, oy - 0.62, 0.22, 0.22));
                dx += 0.6;
            }
            xe = xe.max(x + width(g) + 0.4);
            d.mark_by_hand(&st.mark_dy, n0, MarkRec { x1: x - 0.2, y1: oy - 1.6, x2: xe + 0.2, y2: oy + 0.5, kind: "orn", staff: Some(si + 1), tick: Some(ev.tick as f64),
                             t2: ev.orn_end.map(|v| v as f64), label: Some("trill line".into()), name: Some("tl".into()), hx: Some(xe), hy: Some(oy - 0.5),
                             ..Default::default() });
        } else if let Some(g) = g {
            let gx = if orn == "tr" { x } else { x + hw / 2.0 - width(g) / 2.0 };
            d.add(glyph_p(g, gx, oy));
            let mut x2 = gx + width(g);
            if orn == "tr" {
                let xe = x_at(timemap, (ev.tick + ev.dur) as f64) - 0.6;
                let mut wx = gx + width(g) + 0.25;
                let wa = glyph("wiggleTrill").adv;
                while wx + wa <= xe {
                    d.add(glyph_p("wiggleTrill", wx, oy - 0.25));
                    wx += wa;
                }
                x2 = x2.max(wx);
            }
            d.mark_by_hand(&st.mark_dy, n0, MarkRec { x1: gx - 0.2, y1: oy - 1.6, x2: x2 + 0.2, y2: oy + 0.5, kind: "orn", staff: Some(si + 1), tick: Some(ev.tick as f64),
                             label: Some(orn.into()), name: Some(orn.into()), ..Default::default() });
        } else if orn == "ar" {
            let mut first: f64 = 0.0;
            for n in &ev.notes { if let Some(ax) = n.acc_x { first = first.min(ax) } }
            let ax = x + first - 0.75;
            let (y1, y2) = (staff_y(top, hi) - 0.7, staff_y(top, lo) + 0.7);
            let (mut yy, mut side) = (y1, 1.0);
            while yy < y2 {
                let ny = y2.min(yy + 0.35);
                d.add(line_p(ax + side * 0.18, yy, ax - side * 0.18, ny, 0.13));
                yy = ny;
                side = -side;
            }
            d.mark_by_hand(&st.mark_dy, n0, MarkRec { x1: ax - 0.4, y1, x2: ax + 0.4, y2, kind: "orn", staff: Some(si + 1), tick: Some(ev.tick as f64),
                             label: Some("ar".into()), name: Some("ar".into()), ..Default::default() });
        }
    }
    // ledger lines: each as wide as the notes on it or beyond it
    let ly = top + 4.0 - LEDGER / 2.0;
    let ledger = |d: &mut Draw, p: i64, below: bool| {
        let (mut xl, mut xr) = (f64::INFINITY, f64::NEG_INFINITY);
        for n in &ev.notes {
            if (below && n.pos <= p) || (!below && n.pos >= p) {
                xl = xl.min(x + n.dx - 0.4);
                xr = xr.max(x + n.dx + hw + 0.4);
            }
        }
        if xl.is_finite() { d.add(Prim { ax: Some(x), ..rect_p(xl, ly - p as f64 * 0.5, xr - xl, LEDGER) }) }
    };
    let mut p = -2;
    while p >= lo { ledger(d, p, true); p -= 2 }
    let mut p = 10;
    while p <= hi { ledger(d, p, false); p += 2 }
    // dots
    if ev.dots > 0 {
        let mut dx = x + hw + 0.35;
        for n in &ev.notes { if n.dx > 0.0 { dx = x + 2.0 * hw + 0.35 } }
        let mut done = Vec::new();
        for n in &ev.notes {
            let p = if imod(n.pos, 2) == 0 { n.pos + 1 } else { n.pos };
            if !done.contains(&p) {
                done.push(p);
                for dot in 0..ev.dots { d.add(Prim { scale: small, ..glyph_p("augDot", dx + dot as f64 * 0.9 * cs, staff_y(top, p) - 0.05) }) }
            }
        }
    }
    // stem
    let mut stem_x = None;
    let mut tip_v = None;
    if let Some(stem) = ev.stem {
        let up = stem == "up";
        let sx = if up { x + hw - STEM } else { x };
        let (y_lo, y_hi) = (staff_y(top, lo), staff_y(top, hi));
        let beams = ev.beams.unwrap_or(0);
        let tip = match beam_tip {
            Some(bt) => bt,
            None => {
                let natural = if ev.cross.is_some() { if hi - 4 >= 4 - lo { "down" } else { "up" } }
                    else { ev.layout_stem.unwrap_or(stem) };
                let extra = if beams >= 2 { 0.75 * cs * (beams - 1) as f64 } else { 0.0 };
                let tp = if natural == "up" { (y_hi - st.stem_len * cs).min(staff_y(top, 4)) - extra }
                    else { (y_lo + st.stem_len * cs).max(staff_y(top, 4)) + extra };
                if stem == natural { tp } else { y_lo + y_hi - tp }
            }
        };
        // (a beamed one ends half a beam inside its outermost beam, not on its edge: each snapped to
        // the pixels on its own, a stem ending on the edge showed past it)
        let inset = if beam_tip.is_some() { beam_size(cs).0 / 2.0 } else { 0.0 };
        // (a flag's stem lengthened or shortened by hand)
        let tip = if beam_tip.is_none() && beams > 0 {
            tip + st.mark_dy.get(&format!("stem:{}:{}", ev.tick, ev.voice.unwrap_or(1))).copied().unwrap_or(0.0)
        } else { tip };
        let cref = Sel::Chord(si, r);
        let from = |n: &Note| n.head.map_or(0.1, |h| stem_from(glyph_of(h, ev.written_base()), up)) * cs;
        if up {
            d.add(Prim { sel: sel_any, sel_ref: cref.clone(), ax: Some(x), span: d.stem_bm.is_some(), bm: d.stem_bm.into_iter().collect(),
                         ..rect_p(sx, tip + inset, STEM, y_lo - tip - inset - from(&ev.notes[0])) });
        } else {
            let y1 = y_hi + from(&ev.notes[ev.notes.len() - 1]);
            d.add(Prim { sel: sel_any, sel_ref: cref.clone(), ax: Some(x), span: d.stem_bm.is_some(), bm: d.stem_bm.into_iter().collect(),
                         ..rect_p(sx, y1, STEM, tip - inset - y1) });
        }
        stem_x = Some(sx);
        tip_v = Some(tip);
        if beam_tip.is_none() && beams > 0 {
            let (flag8, flag16) = if up { ("flag8Up", "flag16Up") } else { ("flag8Down", "flag16Down") };
            let fs = FLAG_SCALE * cs;
            let at = |g: &str, k: i64| flag_y(g, tip, up, k, fs);
            if beams == 1 {
                d.add(Prim { scale: Some(fs), sel: sel_any, sel_ref: cref.clone(), ax: Some(x), ..glyph_p(flag8, sx, at(flag8, 1)) });
            } else {
                for k in 1..=beams - 2 {
                    d.add(Prim { scale: Some(fs), sel: sel_any, sel_ref: cref.clone(), ax: Some(x), ..glyph_p(flag8, sx, at(flag8, k)) })
                }
                d.add(Prim { scale: Some(fs), sel: sel_any, sel_ref: cref.clone(), ax: Some(x), ..glyph_p(flag16, sx, at(flag16, beams - 1)) });
            }
            // clickable: its anchor the stem's tip (dragged: the stem's length)
            let reach = (beams - 1) as f64 * 0.75 + 3.2;
            let v = ev.voice.unwrap_or(1);
            if !ev.cue { d.mark(MarkRec { x1: sx - 0.1, y1: if up { tip - 0.3 } else { tip - reach }, x2: sx + 1.3, y2: if up { tip + reach } else { tip + 0.3 },
                             kind: "flag", staff: Some(si + 1), tick: Some(ev.tick as f64), voice: Some(v), label: Some("flag".into()),
                             name: Some(v.to_string()), anchors: Some(vec![sx + STEM / 2.0, tip]), ..Default::default() }) }
        }
    }
    // a cue's label: its instrument, over its first note
    if let Some(l) = &ev.cue_label {
        let over = tip_v.filter(|_| ev.stem == Some("up")).unwrap_or(f64::INFINITY).min(staff_y(top, hi) - 1.0);
        d.add(text_p(l.clone(), x, over.min(top - 0.8) - 0.6, 1.2, false));
    }
    // tremolo strokes (a fingered one's between its chords: draw_beam_group; with no chord to go to, here)
    if let Some(n) = ev.tremolo.filter(|_| ev.fingered == 0).map(|n| if n > 3 { n - 3 } else { n }) {
        let (w, th, gap) = (1.2, 0.36, 0.75);
        let (y_lo, y_hi) = (staff_y(top, lo), staff_y(top, hi));
        let (cx, yc);
        if let (Some(sx), Some(tip)) = (stem_x, tip_v) {
            cx = sx + STEM / 2.0;
            let room = if ev.stem == Some("up") { y_hi - 0.6 - tip } else { tip - y_lo - 0.6 };
            let off = 0.6 + room.min(3.2) / 2.0;
            yc = if ev.stem == Some("up") { y_hi - off } else { y_lo + off };
        } else {
            cx = x + hw / 2.0;
            yc = y_hi - 1.6 - (n - 1) as f64 * gap / 2.0;
        }
        let y0 = yc - (n - 1) as f64 * gap / 2.0;
        let n0 = d.prims.len();
        for k in 0..n {
            let yk = y0 + k as f64 * gap;
            d.add(Prim { k: K::Poly, pts: vec![cx - w / 2.0, yk + 0.22, cx + w / 2.0, yk - 0.22, cx + w / 2.0, yk - 0.22 + th, cx - w / 2.0, yk + 0.22 + th],
                         sel: sel_any, sel_ref: Sel::Chord(si, r), ..Default::default() });
        }
        d.mark_by_hand(&st.mark_dy, n0, MarkRec { x1: cx - w / 2.0 - 0.1, y1: y0 - 0.4, x2: cx + w / 2.0 + 0.1, y2: y0 + (n - 1) as f64 * gap + 0.7, kind: "artic",
                         name: Some("tremolo".into()), ev: Some((si, r)), tick: Some(ev.tick as f64), staff: Some(si + 1),
                         label: Some("tremolo".into()), ..Default::default() });
    }
    // articulations
    let (mut art_top, mut art_bot): (Option<f64>, Option<f64>) = (None, None);
    // (a drum's sign, an open hi-hat's o: nearest the notes; no marking of its own)
    let mut artics: Vec<(&str, Option<&'static str>)> = Vec::new();
    if let Some(g) = ev.notes.iter().rev().find_map(|n| n.sign) { artics.push((g, Some(g))) }
    artics.extend(ev.artic.iter().flatten().map(|a| (a.as_str(), None)));
    if !artics.is_empty() {
        let cx = x + hw / 2.0;
        let tip_pos = tip_v.map(|tp| 8.0 - (tp - top) * 2.0);
        let (mut pa, mut pb) = ((hi + 2) as f64, (lo - 2) as f64);
        // (a chord all above the staff on ledger lines, its stem up: its articulations over it, not
        // down among its ledger lines; all below, its stem down: under it. Past its stem's end, as
        // on that side always, but for a stem over to the other staff (crossed, or to a beam across
        // the staves): its end far off, by the other staff's notes; by its own notes, then (B39))
        let (over, under) = (lo >= 10 && ev.stem == Some("up"), hi <= -2 && ev.stem == Some("down"));
        let far = ev.cross.is_some() || ev.beam_across;
        // (flipped by hand, 'a' in its notation flags: on the stem's side, past its end; marcato above)
        let flip = ev.look.as_deref().unwrap_or("").contains('a') && !over && !under;
        if ev.stem == Some("up") && !(over && far) { if let Some(tpp) = tip_pos { pa = pa.max(tpp + 2.0) } }
        if ev.stem == Some("down") && !(under && far) { if let Some(tpp) = tip_pos { pb = pb.min(tpp - 2.0) } }
        let in_space = |p: f64, step: f64| if p >= 0.0 && p <= 8.0 && p.rem_euclid(2.0) == 0.0 { p + step } else { p };
        for (a, sign) in artics {
            let above = if sign.is_some() { ev.voice != Some(2) } else if over { true } else if under { false } else {
                // (a bar of two voices: on the stem's side, out of the other voice's way: B52)
                let b = if ev.two_voices { ev.stem == Some("up") } else { a == "marcato" || ev.stem != Some("up") };
                if flip && (a != "marcato" || ev.two_voices) { !b } else { b }
            };
            let g = if let Some(g) = sign { g } else { match a {
                "staccato" => "augDot",
                "staccatissimo" => if above { "staccatissimoAbove" } else { "staccatissimoBelow" },
                "tenuto" => "tenuto",
                "accent" => "accent",
                _ => if above { "marcatoUp" } else { "marcatoDown" },
            } };
            let gg = glyph(g);
            let steps = 2f64.max(((gg.y1 - gg.y0) * 2.0).ceil() + 1.0);
            let p;
            if above { p = in_space(pa, 1.0); pa = p + steps } else { p = in_space(pb, -1.0); pb = p - steps }
            let base = top + (8.0 - p) * 0.5 + (gg.y0 + gg.y1) / 2.0;
            let gx = cx - (gg.x0 + gg.x1) / 2.0;
            let n0 = d.prims.len();
            d.add(Prim { sel: sel_any, sel_ref: Sel::Chord(si, r), ..glyph_p(g, gx, base) });
            if above { art_top = Some(art_top.unwrap_or(f64::INFINITY).min(base - gg.y1)) }
            else { art_bot = Some(art_bot.unwrap_or(f64::NEG_INFINITY).max(base - gg.y0)) }
            if sign.is_some() { continue }
            let (mx, my) = (gx + (gg.x0 + gg.x1) / 2.0, base - (gg.y0 + gg.y1) / 2.0);
            let (hw2, hh2) = (0.45f64.max((gg.x1 - gg.x0) / 2.0 + 0.2), 0.4f64.max((gg.y1 - gg.y0) / 2.0 + 0.2));
            d.mark_by_hand(&st.mark_dy, n0, MarkRec { x1: mx - hw2, y1: my - hh2, x2: mx + hw2, y2: my + hh2, kind: "artic", name: Some(a.to_string()), ev: Some((si, r)),
                             tick: Some(ev.tick as f64), staff: Some(si + 1), label: Some(a.to_string()), ..Default::default() });
        }
    }
    // ties
    for (k, n) in ev.notes.iter().enumerate() {
        let ny = staff_y(top, n.pos);
        if n.tie_end {
            if let Some(tt) = ties.remove(&(n.pitch, n.twin)) {
                let x2 = x + n.dx + hw * 0.2;
                d.add(Prim { k: K::Tie, x1: tt.x, x2, y: tt.y, dir: tt.dir, ..Default::default() });
                // (to be picked, and flipped: near its arc; a cue's isn't)
                if !ev.cue {
                    let (ya, yb) = (tt.y, tt.y + tt.dir as f64 * tie_height(x2 - tt.x));
                    let ym = (ya + yb) / 2.0;
                    d.mark(MarkRec { x1: tt.x - 0.1, y1: ya.min(yb) - 0.3, x2: x2 + 0.1, y2: ya.max(yb) + 0.3, kind: "tie", staff: Some(si + 1),
                                     tick: Some(tt.tick as f64), name: Some(format!("{}.{}", n.pitch, tt.voice)), label: Some(format!("tie {}", n.pitch)),
                                     voice: Some(tt.voice), hit: Some(vec![tt.x, ym, x2, ym, (yb - ya).abs() / 2.0 + 0.25]), ..Default::default() });
                }
            }
        }
        if n.tie_start { ties.insert((n.pitch, n.twin), tie_from(ev, k, x, ny, &st.mark_dy)); }
    }
    (stem_x, tip_v, art_top, art_bot)
}

/// a staff's markings: glissandi, fermatas, slurs, techniques, dynamics, hairpins, pedal
fn draw_marks(d: &mut Draw, staves: &mut [Staff], si: usize, tops: &[f64], measures: &[Measure], tempos: &[Tempo], timemap: &[(f64, f64)]) {
    let top = tops[si];
    let st = &staves[si];
    let mut pending: Option<EvRef> = None;
    for mi in 0..measures.len() {
        for (ei, ev) in st.measures[mi].events.iter().enumerate() {
            if ev.chord && ev.x.is_some() {
                if let Some(pr) = pending.take() {
                    let a = st.ev(pr);
                    let y1 = staff_y(top, a.notes[a.notes.len() - 1].pos);
                    let y2 = staff_y(top, ev.notes[ev.notes.len() - 1].pos);
                    let ahw = a.hw;
                    let n0 = d.prims.len();
                    d.add(line_p(a.x.unwrap() + ahw + 0.35, y1, ev.x.unwrap() - 0.35, y2, 0.12));
                    d.mark_by_hand(&st.mark_dy, n0, MarkRec { x1: a.x.unwrap() + ahw, y1: y1.min(y2) - 0.5, x2: ev.x.unwrap(), y2: y1.max(y2) + 0.5, kind: "orn",
                                     staff: Some(si + 1), tick: Some(a.tick as f64), label: Some("gl".into()), name: Some("gl".into()), ..Default::default() });
                }
                if ev.orn.as_deref() == Some("gl") { pending = Some(EvRef { mi, ei }) }
            }
        }
    }
    // fermatas
    for tp in tempos {
        if tp.kind.as_deref() != Some("fermata") { continue }
        for m in &st.measures {
            for ev in &m.events {
                if !ev.whole_rest && ev.tick as f64 == tp.tick && ev.x.is_some() {
                    let g = glyph("fermataAbove");
                    let mut y = top - 0.8;
                    for n in &ev.notes { y = y.min(staff_y(top, n.pos) - 1.0) }
                    if ev.stem == Some("up") { if let Some(tip) = ev.tip { y = y.min(tip - 0.6) } }
                    if let Some(at) = ev.art_top { y = y.min(at - 0.4) }
                    let ehw = if ev.chord { ev.hw } else { 1.2 };
                    let gx = ev.x.unwrap() + ehw / 2.0 - (g.x0 + g.x1) / 2.0;
                    d.add(glyph_p("fermataAbove", gx, y));
                    d.mark(MarkRec { x1: gx - 0.1, y1: y - g.y1 - 0.1, x2: gx + g.x1 + 0.1, y2: y + 0.2, kind: "tempo", name: Some("fermata".into()),
                                     tick: Some(tp.tick), t2: tp.t2, q1: tp.qn, q2: tp.q2, staff: Some(si + 1), label: Some("fermata".into()),
                                     ..Default::default() });
                }
            }
        }
    }
    draw_markings(d, &staves[si], si, top, timemap);
}

/// slurs, technique text, dynamics and hairpins, pedal of one staff (after its chords are placed)
fn draw_markings(d: &mut Draw, st: &Staff, si: usize, top: f64, timemap: &[(f64, f64)]) {
    let mut chords: Vec<EvRef> = Vec::new();
    for (mi, m) in st.measures.iter().enumerate() {
        let (from, mut sorted) = (chords.len(), true);
        for (ei, ev) in m.events.iter().enumerate() {
            if ev.chord && ev.x.is_some() {
                if chords.len() > from && st.ev(chords[chords.len() - 1]).tick > ev.tick { sorted = false }
                chords.push(EvRef { mi, ei });
            }
        }
        if !sorted {
            for i in from + 1..chords.len() {
                let (evr, mut j) = (chords[i], i as i64 - 1);
                while j >= from as i64 && st.ev(chords[j as usize]).tick > st.ev(evr).tick {
                    chords[(j + 1) as usize] = chords[j as usize];
                    j -= 1;
                }
                chords[(j + 1) as usize] = evr;
            }
        }
    }
    let x_of = |tick: f64| x_at(timemap, tick);
    let chord_near = |tick: f64| -> Option<EvRef> {
        if chords.is_empty() { return None }
        let (mut lo, mut hi) = (0usize, chords.len() - 1);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if (st.ev(chords[mid]).tick as f64) < tick { lo = mid + 1 } else { hi = mid }
        }
        let mut best: Option<(EvRef, f64)> = None;
        for k in lo.saturating_sub(1)..=(lo + 1).min(chords.len() - 1) {
            let dd = (st.ev(chords[k]).tick as f64 - tick).abs();
            if dd <= (TPQ / 8) as f64 && best.map_or(true, |b| dd < b.1) { best = Some((chords[k], dd)) }
        }
        best.map(|b| b.0)
    };
    let text_y = top - st.text_row;
    let dyn_y = top + 4.0 + st.dyn_row;

    // slurs
    for sl in &st.slurs {
        let (a, b) = (st.ev(sl.first), st.ev(sl.last));
        let (Some(ax), Some(bx)) = (a.x, b.x) else { continue };
        if sl.long {
            let n0 = d.prims.len();
            d.add(text_p("legato".into(), ax, text_y, 1.5, true));
            let (xe, mut xx) = (bx + b.hw, ax + 5.2);
            while xx < xe {
                d.add(line_p(xx, text_y - 0.35, (xx + 0.7).min(xe), text_y - 0.35, 0.1));
                xx += 1.4;
            }
            d.mark_by_hand(&st.mark_dy, n0, MarkRec { x1: ax - 0.2, y1: text_y - 1.5, x2: xe.max(ax + 5.0), y2: text_y + 0.4, kind: "legato",
                             tick: Some(sl.t1 as f64), t2: sl.t2.map(|v| v as f64), label: Some("legato".into()), staff: Some(si + 1),
                             ..Default::default() });
        } else {
            let mut dir: f64 = if a.stem == Some("up") && b.stem == Some("up") { 1.0 } else { -1.0 };
            if a.two_voices || b.two_voices { dir = if a.voice == Some(2) { 1.0 } else { -1.0 } }
            let tick = sl.t1;
            if st.slur_flips.get(&tick).copied().unwrap_or(false) { dir = -dir }
            // (a chord crossed to the other staff: at its notes there, as drawn, clear of its stem and beam: B54)
            let end_y = |ev: &Event| -> f64 {
                let etop = ev.cross_top.unwrap_or(top);
                let tip = ev.tip;
                if dir < 0.0 {
                    let mut y = staff_y(etop, ev.notes[ev.notes.len() - 1].pos) - 0.9;
                    if ev.stem == Some("up") { if let Some(tip) = tip { y = y.min(tip - 0.5) } }
                    if let Some(at) = ev.art_top { y = y.min(at - 0.45) }
                    y
                } else {
                    let mut y = staff_y(etop, ev.notes[0].pos) + 0.9;
                    if ev.stem == Some("down") { if let Some(tip) = tip { y = y.max(tip + 0.5) } }
                    if let Some(ab) = ev.art_bot { y = y.max(ab + 0.45) }
                    y
                }
            };
            // (an end at its chord's stem tip: at the stem, not floating over the notehead's middle)
            let end_x = |ev: &Event, x: f64, y: f64| match (ev.stem_x, ev.tip) {
                (Some(sx), Some(t)) if (y - (t + if dir < 0.0 { -0.5 } else { 0.5 })).abs() < 1e-9 => sx + STEM / 2.0,
                _ => x + ev.hw * 0.5,
            };
            let (y1, y2) = (end_y(a), end_y(b));
            let (x1, x2) = (end_x(a, ax, y1), end_x(b, bx, y2));
            let (mut lo, mut hi) = (0usize, chords.len());
            while lo < hi {
                let mid = (lo + hi) / 2;
                if st.ev(chords[mid]).tick <= a.tick { lo = mid + 1 } else { hi = mid }
            }
            let (mut obs, mut over): (Vec<(f64, f64)>, Vec<&Event>) = (Vec::new(), Vec::new());   // (the chords it goes over, of its voice)
            for &c in &chords[lo..] {
                let ev = st.ev(c);
                if ev.tick >= b.tick { break }
                if ev.voice.unwrap_or(1) == a.voice.unwrap_or(1) {   // (both edges of its notes: clear of them on a slope)
                    let (ex, y) = (ev.x.unwrap(), end_y(ev));
                    obs.push((ex - 0.1, y));
                    over.push(ev);
                    obs.push((ex + ev.hw + 0.1, y));
                    over.push(ev);
                }
            }
            let base = slur_base(x1, y1, x2, y2, dir, &obs);
            let off = st.slur_shapes.get(&tick).cloned();
            let pts: Vec<f64> = (0..8).map(|i| base[i] + off.as_ref().map_or(0.0, |o| o.get(i).copied().unwrap_or(0.0))).collect();
            // (across the staves: on a page line with bands its curve made again from them as drawn
            // there, render::fold_slur; each with its staff, or the room at a beam across them)
            let fold = if a.cross.is_some() || b.cross.is_some() || over.iter().any(|e| e.cross.is_some()) {
                let mut q = Vec::new();
                let mut put = |ev: &Event, x: f64, y: f64| {
                    let room = ev.beam_across && ev.tip.map_or(false, |t| (y - (t + if dir < 0.0 { -0.5 } else { 0.5 })).abs() < 1e-9);
                    q.extend([x, y, ev.cross.unwrap_or(0) as f64, if room { ev.beam_mid } else { 0.0 }]);   // (moved as the beam is)
                };
                put(a, x1, y1);
                put(b, x2, y2);
                for (k, ev) in over.iter().enumerate() { put(ev, obs[k].0, obs[k].1) }
                Some(SlurFold { dir, q, off: off.clone() })
            } else { None };
            d.add(Prim { k: K::Slur, pts: pts.clone(), slur_fold: fold.clone(), ..Default::default() });
            let (lx, hx) = (pts[0].min(pts[2]).min(pts[4]).min(pts[6]), pts[0].max(pts[2]).max(pts[4]).max(pts[6]));
            let (ly, hy) = (pts[1].min(pts[3]).min(pts[5]).min(pts[7]), pts[1].max(pts[3]).max(pts[5]).max(pts[7]));
            d.mark(MarkRec { x1: lx - 0.3, y1: ly - 0.7, x2: hx + 0.3, y2: hy + 0.7, kind: "slur", tick: Some(tick as f64),
                             t2: sl.t2.map(|v| v as f64), label: Some("slur".into()), curve: Some(Curve { pts, base, off, fold }),
                             staff: Some(si + 1), ..Default::default() });
        }
    }

    let text_width = |s: &str, size: f64| (s.len() as f64 * size * 0.46).max(0.8);
    let is_special_text = |tx: &crate::model::Text| matches!(tx.class.as_deref().or(tx.custom_mark.as_ref().and_then(|m| m.class.as_deref())),
                                                              Some("fingering" | "chord" | "tempo" | "rehearsal" | "breath" | "caesura"));
    let row_for = |rows: &mut Vec<f64>, x: f64, w: f64| -> usize {
        let mut row = 0usize;
        while row < rows.len() && x < rows[row] + 0.6 { row += 1 }
        if row == rows.len() { rows.push(x + w) } else { rows[row] = x + w }
        row
    };
    let (mut chord_rows, mut rehearsal_rows, mut breath_rows, mut caesura_rows) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for tx in &st.texts {
        let Some(class) = tx.class.as_deref().or(tx.custom_mark.as_ref().and_then(|m| m.class.as_deref())) else { continue };
        if !matches!(class, "fingering" | "chord" | "rehearsal" | "breath" | "caesura") { continue }   // (a tempo text: in the tempo marks' row)
        let ev = st.ev(tx.ev);
        let x = ev.x.unwrap_or_else(|| x_of(tx.tick as f64));
        let n0 = d.prims.len();
        if class == "fingering" {
            let (size, w) = (1.15, text_width(&tx.text, 1.15));
            let pitch = tx.custom_mark.as_ref().map(|m| m.pitch + st.shift);
            let note = pitch.and_then(|p| ev.notes.iter().find(|n| n.pitch == p)).unwrap_or_else(|| &ev.notes[ev.notes.len() - 1]);
            let y = staff_y(ev.cross_top.unwrap_or(top), note.pos) - 1.0;
            d.add(text_p(tx.text.clone(), x + (ev.hw - w) / 2.0, y, size, false));
            d.mark_by_hand(&st.mark_dy, n0, MarkRec { x1: x - 0.2, y1: y - 1.1, x2: x + ev.hw.max(w) + 0.2, y2: y + 0.25, kind: "text",
                             tick: Some(tx.tick as f64), custom_marks: tx.custom_mark.clone().map(|m| vec![m]),
                             label: Some(format!("fingering:{}", tx.text)), voice: tx.voice, staff: Some(si + 1), ..Default::default() });
        } else if class == "chord" {
            let (size, w) = (1.45, text_width(&tx.text, 1.45));
            let row = row_for(&mut chord_rows, x, w);
            let y = top - 3.2 - row as f64 * 1.8;
            d.add(text_p(tx.text.clone(), x, y, size, false));
            d.mark_by_hand(&st.mark_dy, n0, MarkRec { x1: x - 0.2, y1: y - 1.35, x2: x + w + 0.2, y2: y + 0.3, kind: "text",
                             tick: Some(tx.tick as f64), custom_marks: tx.custom_mark.clone().map(|m| vec![m]),
                             label: Some(format!("chord:{}", tx.text)), voice: tx.voice, staff: Some(si + 1), ..Default::default() });
        } else if class == "rehearsal" {
            let (size, w) = (1.55, text_width(&tx.text, 1.55));
            let row = row_for(&mut rehearsal_rows, x, w + 1.0);
            let (y, bw, bh) = (top - 4.6 - row as f64 * 2.1, w + 0.7, 1.85);
            let (bx, by) = (x - 0.35, y - 1.45);
            d.add(text_p(tx.text.clone(), x, y, size, false));
            d.add(line_p(bx, by, bx + bw, by, 0.11));
            d.add(line_p(bx + bw, by, bx + bw, by + bh, 0.11));
            d.add(line_p(bx + bw, by + bh, bx, by + bh, 0.11));
            d.add(line_p(bx, by + bh, bx, by, 0.11));
            d.mark_by_hand(&st.mark_dy, n0, MarkRec { x1: bx, y1: by, x2: bx + bw, y2: by + bh, kind: "text",
                             tick: Some(tx.tick as f64), custom_marks: tx.custom_mark.clone().map(|m| vec![m]),
                             label: Some(format!("rehearsal:{}", tx.text)), voice: tx.voice, staff: Some(si + 1), ..Default::default() });
        } else {
            let s = if class == "breath" { "," } else { "//" };
            let (size, w) = (1.8, text_width(s, 1.8));
            let x0 = x + ev.hw + 0.65;
            let row = if class == "breath" { row_for(&mut breath_rows, x0, w) } else { row_for(&mut caesura_rows, x0, w) };
            let y = top - 1.2 - row as f64 * 1.5;
            d.add(text_p(s.into(), x0, y, size, class == "breath"));
            d.mark_by_hand(&st.mark_dy, n0, MarkRec { x1: x0 - 0.2, y1: y - 1.5, x2: x0 + w + 0.2, y2: y + 0.35, kind: "text",
                             tick: Some(tx.tick as f64), custom_marks: tx.custom_mark.clone().map(|m| vec![m]),
                             label: Some(format!("{class}:{s}")), voice: tx.voice, staff: Some(si + 1), ..Default::default() });
        }
    }

    // technique / mute / vibrato text above the staff
    let mut order: Vec<i64> = Vec::new();
    let mut by_tick: HashMap<i64, (Option<EvRef>, Vec<String>, Vec<i64>, Option<i64>, Vec<crate::model::CustomMark>)> = HashMap::new();
    for tx in &st.texts {
        if is_special_text(tx) { continue }
        let e = by_tick.entry(tx.tick).or_insert_with(|| { order.push(tx.tick); (Some(tx.ev), Vec::new(), Vec::new(), tx.voice, Vec::new()) });
        e.1.push(tx.text.clone());
        if let Some(custom) = &tx.custom_mark {
            if let Some(cc) = custom.effect_cc { e.2.push(cc) }
            e.4.push(custom.clone());
        } else {
            e.2.push(tx.cc);
        }
    }
    let mut row_end: Vec<f64> = Vec::new();
    for tick in order {
        let e = &by_tick[&tick];
        let s = e.1.join(", ");
        let x = e.0.and_then(|r| st.ev(r).x).unwrap_or_else(|| x_of(tick as f64));
        let w = s.len() as f64 * 0.8;
        let mut row = 0;
        while row < row_end.len() && x < row_end[row] + 0.6 { row += 1 }
        if row == row_end.len() { row_end.push(x + w) } else { row_end[row] = x + w }
        let n0 = d.prims.len();
        d.add(text_p(s.clone(), x, text_y - row as f64 * 1.9, 1.5, true));
        d.mark_by_hand(&st.mark_dy, n0, MarkRec { x1: x - 0.2, y1: text_y - row as f64 * 1.9 - 1.5, x2: x + w, y2: text_y - row as f64 * 1.9 + 0.4, kind: "text",
                         tick: Some(tick as f64), ccs: Some(e.2.clone()), custom_marks: (!e.4.is_empty()).then(|| e.4.clone()),
                         label: Some(s), voice: e.3, staff: Some(si + 1), ..Default::default() });
    }

    // dynamics and hairpins
    let dyn_lane = |d: &mut Draw, dynamics: &[crate::codes::Mark], hairpins: &[crate::codes::Pin], dyn_y: f64, voice: Option<i64>| {
        let mut placed: Vec<(i64, f64, f64)> = Vec::new();
        for dd in dynamics {
            let ev = chord_near(dd.t as f64);
            let cx = match ev { Some(r) => { let e = st.ev(r); e.x.unwrap() + e.hw / 2.0 } None => x_of(dd.t as f64) };
            let w = gl::dyn_width(&dd.text);
            let x = cx - w / 2.0;
            let n0 = d.prims.len();
            d.add(Prim { k: K::Dyn, s: dd.text.clone(), x, y: dyn_y, ..Default::default() });
            let (tall, low) = (dd.text.contains('f'), dd.text.contains('p') || dd.text.contains('f'));
            let left = match dd.text.chars().next() { Some('p') => 0.5, Some('f') => 0.75, _ => 0.15 };
            d.mark_by_hand(&st.mark_dy, n0, MarkRec { x1: x - left - 0.1, y1: dyn_y - if tall { 2.05 } else { 1.35 }, x2: x + w + 0.2, y2: dyn_y + if low { 0.95 } else { 0.2 },
                             kind: "dyn", tick: Some(dd.t as f64), label: Some(dd.text.clone()), voice, staff: Some(si + 1), ..Default::default() });
            placed.push((dd.t, x, x + w));
        }
        for hp in hairpins {
            let (ea, eb) = (chord_near(hp.t1 as f64), chord_near(hp.t2 as f64));
            let mut xa = ea.map_or_else(|| x_of(hp.t1 as f64), |r| st.ev(r).x.unwrap());
            let mut xb = eb.map_or_else(|| x_of(hp.t2 as f64), |r| { let e = st.ev(r); e.x.unwrap() + e.hw });
            let label = if hp.dir > 0 { "crescendo" } else { "diminuendo" };
            let key = mark_key(&MarkRec { kind: "pin", tick: Some(hp.t1 as f64), label: Some(label.into()), ..Default::default() });
            for p in &placed {
                if (p.0 - hp.t1).abs() <= TPQ / 8 { xa = xa.max(p.2 + 0.5) }
                if (p.0 - hp.t2).abs() <= TPQ / 8 { xb = xb.min(p.1 - 0.5) }
            }
            if st.pin_text.contains(&hp.t1) {
                // written as text: the word where it starts, after a dynamic there, on the dynamics'
                // baseline; moved up or down whole (it has no ends to drag)
                let s = if hp.dir > 0 { "cresc." } else { "decresc." };
                let w = s.len() as f64 * 0.8;
                let n0 = d.prims.len();
                d.add(text_p(s.to_string(), xa, dyn_y, 1.5, true));
                d.mark_by_hand(&st.mark_dy, n0, MarkRec { x1: xa - 0.2, y1: dyn_y - 1.5, x2: xa + w, y2: dyn_y + 0.4, kind: "pin", tick: Some(hp.t1 as f64), t2: Some(hp.t2 as f64),
                                 label: Some(label.into()), voice, staff: Some(si + 1), ..Default::default() });
            } else if xb - xa >= 1.2 {
                let (yc, o) = (dyn_y - 0.5, 0.45);
                let ya = yc + st.mark_dy.get(&(key.clone() + ".1")).copied().unwrap_or(0.0);
                let yb = yc + st.mark_dy.get(&(key + ".2")).copied().unwrap_or(0.0);
                let n0 = d.prims.len();
                if hp.dir > 0 {
                    d.add(line_p(xa, ya, xb, yb - o, 0.12));
                    d.add(line_p(xa, ya, xb, yb + o, 0.12));
                } else {
                    d.add(line_p(xa, ya - o, xb, yb, 0.12));
                    d.add(line_p(xa, ya + o, xb, yb, 0.12));
                }
                d.mark_by_hand(&st.mark_dy, n0, MarkRec { x1: xa, y1: ya.min(yb) - o - 0.4, x2: xb, y2: ya.max(yb) + o + 0.4, kind: "pin", tick: Some(hp.t1 as f64), t2: Some(hp.t2 as f64),
                                 label: Some(label.into()), voice, staff: Some(si + 1), anchors: Some(vec![xa, ya, xb, yb]), ..Default::default() });
            }
        }
    };
    if let Some(d2) = &st.dynamics2 {
        dyn_lane(d, &st.dynamics, &st.hairpins, top - st.dyn_up_row, Some(1));
        dyn_lane(d, d2, st.hairpins2.as_deref().unwrap_or(&[]), dyn_y, Some(2));
    } else {
        dyn_lane(d, &st.dynamics, &st.hairpins, dyn_y, None);
    }

    // sustain pedal
    if let Some(pr) = st.ped_row {
        let ped_y = top + 4.0 + pr;
        let ped_x = |tick: f64| chord_near(tick).map_or_else(|| x_of(tick), |r| st.ev(r).x.unwrap());
        let pedals = &st.pedals;
        for (i, pd) in pedals.iter().enumerate() {
            let xa = ped_x(pd.t1 as f64);
            let n0 = d.prims.len();
            d.add(glyph_p("pedalPed", xa, ped_y));
            let mut x2 = xa + glyph("pedalPed").x1;
            if let Some(t2) = pd.t2 {
                let mut xb = ped_x(t2 as f64);
                if let Some(nxt) = pedals.get(i + 1) {
                    if nxt.t1 - t2 <= TPQ / 4 { xb = ped_x(nxt.t1 as f64) - glyph("pedalUp").x1 - 0.3 }
                }
                xb = xb.max(x2 + 0.3);
                d.add(glyph_p("pedalUp", xb, ped_y));
                x2 = xb + glyph("pedalUp").x1;
            }
            d.mark_by_hand(&st.mark_dy, n0, MarkRec { x1: xa - 0.2, y1: ped_y - 2.4, x2: x2 + 0.2, y2: ped_y + 0.4, kind: "pedal", tick: Some(pd.t1 as f64),
                             t2: pd.t2.map(|v| v as f64), label: Some("pedal".into()), staff: Some(si + 1), ..Default::default() });
        }
    }
}

// ---- as the golden dumps have it ----

fn sel_value(sel: &Sel, staves: &[Staff]) -> Option<Value> {
    use crate::model::{event_value, note_value};
    Some(match sel {
        Sel::None => return None,
        Sel::Note(si, r, k) => note_value(&staves[*si].ev(*r).notes[*k]),
        Sel::Grace(si, r, k) => {
            let g = &staves[*si].ev(*r).graces.as_ref().unwrap()[*k];
            json!({ "pitch": g.pitch, "step": g.step, "alter": g.alter, "octave": g.octave, "pos": g.pos, "dn": g.dn })
        }
        Sel::Chord(si, r) => event_value(staves[*si].ev(*r)),
        Sel::Beam(si, refs) => Value::Array(refs.iter().map(|r| event_value(staves[*si].ev(*r))).collect()),
    })
}

fn prim_value(p: &Prim, staves: &[Staff]) -> Value {
    let mut m = Map::new();
    let mut put = |k: &str, v: Value| { m.insert(k.into(), v); };
    let kind = match p.k { K::Glyph => "glyph", K::Rect => "rect", K::Text => "text", K::Metro => "metro", K::Dyn => "dyn", K::Line => "line",
                           K::Poly => "poly", K::Tie => "tie", K::Slur => "slur", K::Strip => "strip", K::Paren => "paren" };
    put("k", json!(kind));
    match p.k {
        K::Glyph => { put("g", json!(p.g)); put("x", json!(p.x)); put("y", json!(p.y)) }
        K::Rect => { put("x", json!(p.x)); put("y", json!(p.y)); put("w", json!(p.w)); put("h", json!(p.h)) }
        K::Text => { put("s", json!(p.s)); put("x", json!(p.x)); put("y", json!(p.y)); put("size", json!(p.size)); if p.italic { put("italic", json!(true)) }
                     if p.bold { put("bold", json!(true)) } }
        K::Metro | K::Dyn => { put("s", json!(p.s)); put("x", json!(p.x)); put("y", json!(p.y)) }
        K::Line => { put("x1", json!(p.x1)); put("y1", json!(p.y1)); put("x2", json!(p.x2)); put("y2", json!(p.y2)); put("w", json!(p.w)) }
        K::Poly | K::Slur => put("pts", json!(p.pts)),
        K::Tie => { put("x1", json!(p.x1)); put("x2", json!(p.x2)); put("y", json!(p.y)); put("dir", json!(p.dir)) }
        K::Strip => { put("a", json!(p.a)); put("b", json!(p.b)); put("x", json!(p.x)) }
        K::Paren => { put("x", json!(p.x)); put("yc", json!(p.yc)); put("h", json!(p.h)); put("open", json!(p.open)) }
    }
    if let Some(v) = p.scale { put("scale", json!(v)) }
    if let Some(v) = p.sel { put("sel", json!(v)) }
    if let Some(v) = sel_value(&p.sel_ref, staves) {
        put(match p.sel_ref { Sel::Note(..) | Sel::Grace(..) => "sel_note", Sel::Chord(..) => "sel_chord", _ => "sel_beam" }, v)
    }
    if let Some(v) = p.diff { put("diff", json!(v)) }
    if p.only_diff { put("only_diff", json!(true)) }
    if p.mdiff { put("mdiff", json!(true)) }
    if let Some(v) = p.alpha { put("alpha", json!(v)) }
    if let Some(v) = p.fo { put("fo", json!(v)) }
    if let Some(v) = p.ax { put("ax", json!(v)) }
    if let Some(v) = p.ax1 { put("ax1", json!(v)) }
    if let Some(v) = p.ax2 { put("ax2", json!(v)) }
    if let Some(v) = p.bar { put("bar", json!(v)) }
    if p.flush_right { put("flush_right", json!(true)) }
    if p.oc != 0 { put("oc", json!(p.oc)) }
    if p.span { put("span", json!(true)) }
    if let Some(f) = &p.slur_fold { put("fold", slur_fold_value(f)) }
    if let Some(v) = p.fy { put("fy", json!(v)) }
    if p.cont { put("cont", json!(true)) }
    if !p.bm.is_empty() { put("bm", if p.bm.len() == 1 { json!(p.bm[0]) } else { json!(p.bm) }) }
    Value::Object(m)
}

/// the layout as tools/golden.lua writes the Lua's (indices 1-based as Lua's)
/// the layout's staves as the Lua's (their place, clef, keys by bar, clef changes...)
pub fn staves_value(l: &Layout) -> Value {
    Value::Array(l.staves.iter().map(|s| {
        let mut sm = Map::new();
        sm.insert("top".into(), json!(s.top));
        sm.insert("name".into(), json!(s.name));
        if let Some(v) = &s.short { sm.insert("short".into(), json!(v)); }
        if let Some(v) = s.brace { sm.insert("brace".into(), json!(v)); }
        sm.insert("clef".into(), json!(s.clef));
        sm.insert("key".into(), json!(s.key));
        if let Some(v) = s.minor { sm.insert("minor".into(), json!(v)); }
        if let Some(v) = &s.track { sm.insert("track".into(), json!(v)); }
        sm.insert("part".into(), json!(s.part));
        sm.insert("shift".into(), json!(s.shift));
        if let Some(v) = &s.group { sm.insert("group".into(), json!(v)); }
        if let Some(v) = s.grand_part { sm.insert("grand_part".into(), json!(v)); }
        if let Some(v) = &s.folder { sm.insert("folder".into(), json!(v)); }
        if let Some(v) = &s.trans { sm.insert("trans".into(), json!(v)); }
        if let Some(v) = &s.octave_mark { sm.insert("octave_mark".into(), json!(v)); }
        if let Some(v) = s.perc_pitch { sm.insert("perc_pitch".into(), json!(v)); }
        sm.insert("clef_changes".into(), json!(s.clef_changes.iter().map(|c| json!({ "tick": c.tick, "clef": c.clef })).collect::<Vec<_>>()));
        sm.insert("bar_clefs".into(), json!(s.bar_clefs));
        sm.insert("keys".into(), json!(s.keys));
        Value::Object(sm)
    }).collect())
}

/// the layout's bars as the Lua's (place, width, header, slices...)
pub fn measures_value(l: &Layout) -> Value {
    Value::Array(l.measures.iter().map(|b| {
        let mut bm = Map::new();
        bm.insert("x".into(), json!(b.x));
        bm.insert("w".into(), json!(b.w));
        let mut hm = Map::new();
        for (k, v) in [("clef_x", b.header.clef_x), ("key_x", b.header.key_x), ("time_x", b.header.time_x), ("time_w", b.header.time_w),
                       ("clef_change_x", b.header.clef_change_x)] {
            if let Some(v) = v { hm.insert(k.into(), json!(v)); }
        }
        if let Some(s) = b.header.time_sym { hm.insert("time_sym".into(), json!(s.name())); }
        if b.header.key_change { hm.insert("key_change".into(), json!(true)); }
        bm.insert("header".into(), Value::Object(hm));
        let slice = |s: &Slice| json!({ "t": s.t, "lead": s.lead, "minw": s.minw, "x": s.x });
        bm.insert("slices".into(), json!(b.slices.iter().map(slice).collect::<Vec<_>>()));
        bm.insert("by_t".into(), Value::Object(b.slices.iter().map(|s| (s.t.to_string(), slice(s))).collect()));
        bm.insert("all_whole".into(), json!(b.all_whole));
        bm.insert("first_x".into(), json!(b.first_x));
        if b.folded { bm.insert("folded".into(), json!(true)); }
        if let Some(v) = b.multi { bm.insert("multi".into(), json!(v)); }
        bm.insert("num".into(), json!(b.num));
        bm.insert("den".into(), json!(b.den));
        Value::Object(bm)
    }).collect())
}

pub fn layout_value(l: &Layout, staves: &[Staff]) -> Value {
    use crate::model::event_value;
    let mut m = Map::new();
    m.insert("prims".into(), Value::Array(l.prims.iter().map(|p| prim_value(p, staves)).collect()));
    m.insert("by_bar".into(), json!(l.by_bar.iter().map(|r| r.iter().map(|i| i + 1).collect::<Vec<_>>()).collect::<Vec<_>>()));
    m.insert("long".into(), json!(l.long.iter().map(|i| i + 1).collect::<Vec<_>>()));
    m.insert("width".into(), json!(l.width));
    m.insert("height".into(), json!(l.height));
    m.insert("left".into(), json!(l.left));
    m.insert("timemap".into(), json!(l.timemap.iter().map(|e| json!([e.0, e.1])).collect::<Vec<_>>()));
    m.insert("mticks".into(), json!(l.mticks.iter().map(|e| json!({ "start": e.0, "len": e.1 })).collect::<Vec<_>>()));
    m.insert("staves".into(), staves_value(l));
    m.insert("measures".into(), measures_value(l));
    m.insert("hits".into(), Value::Array(l.hits.iter().map(|h| json!({
        "x1": h.x1, "y1": h.y1, "x2": h.x2, "y2": h.y2, "staff": h.staff,
        "note": sel_value(&h.note, staves), "ev": event_value(staves[h.ev.0].ev(h.ev.1)),
    })).collect()));
    m.insert("marks".into(), Value::Array(l.marks.iter().map(|k| {
        let mut mm = Map::new();
        for (n, v) in [("x1", k.x1), ("y1", k.y1), ("x2", k.x2), ("y2", k.y2)] { mm.insert(n.into(), json!(v)); }
        mm.insert("kind".into(), json!(k.kind));
        if let Some(v) = k.staff { mm.insert("staff".into(), json!(v)); }
        for (n, v) in [("tick", k.tick), ("t2", k.t2), ("q1", k.q1), ("q2", k.q2), ("hx", k.hx), ("hy", k.hy)] {
            if let Some(v) = v { mm.insert(n.into(), json!(v)); }
        }
        if let Some(v) = &k.label { mm.insert("label".into(), json!(v)); }
        if let Some(v) = &k.name { mm.insert("name".into(), json!(v)); }
        if let Some(v) = k.bar { mm.insert("bar".into(), json!(v)); }
        if let Some(v) = k.bar_end { mm.insert("bar_end".into(), json!(v)); }
        if let Some(v) = k.voice { mm.insert("voice".into(), json!(v)); }
        if let Some(v) = &k.ccs { mm.insert("ccs".into(), json!(v)); }
        if let Some(v) = &k.custom_marks { mm.insert("custom_marks".into(), json!(v)); }
        if let Some((si, r)) = k.ev { mm.insert("ev".into(), event_value(staves[si].ev(r))); }
        if let Some(c) = &k.curve {
            let mut cm = Map::new();
            cm.insert("pts".into(), json!(c.pts));
            cm.insert("base".into(), json!(c.base));
            if let Some(o) = &c.off { cm.insert("off".into(), json!(o)); }
            if let Some(f) = &c.fold { cm.insert("fold".into(), slur_fold_value(f)); }
            mm.insert("curve".into(), Value::Object(cm));
        }
        Value::Object(mm)
    }).collect()));
    Value::Object(m)
}

#[allow(dead_code)]
fn unused(_: &[usize]) { let _ = (idiv, lua_sort::<i64, fn(&i64, &i64) -> bool>); }

#[cfg(test)]
mod tests {
    #[test]
    fn a_controllers_line_through_its_points() {
        use super::cc_pieces;
        // held (square): across to the next, then up to it; towards the next (linear): straight to it; the last held to the end
        assert_eq!(cc_pieces(&[(0.0, 40, 0), (10.0, 100, 1), (30.0, 60, 0)], 50.0),
                   vec![(0.0, 40.0, 10.0, 40.0), (10.0, 40.0, 10.0, 100.0), (10.0, 100.0, 30.0, 60.0), (30.0, 60.0, 50.0, 60.0)]);
        // held at the value of the next: no step up to it; the last at the end: nothing after it
        assert_eq!(cc_pieces(&[(0.0, 64, 0), (10.0, 64, 0)], 10.0), vec![(0.0, 64.0, 10.0, 64.0)]);
        assert!(cc_pieces(&[], 10.0).is_empty());
    }

    use super::*;
    use serde_json::json;

    #[test]
    fn cross_staff_beams_follow_staff_relative_pitch_contour() {
        use crate::model::{self, Input, InNote, Measure};
        let measures = vec![Measure { start: 0, len: 4 * TPQ, num: 4, den: 4 }];
        for (pitches, sign) in [([72, 74, 76, 77], -1.0), ([77, 76, 74, 72], 1.0), ([72; 4], 0.0)] {
            let mut notes = vec![InNote { s: 0, e: 4 * TPQ, p: 36, ..Default::default() }];
            for (k, p) in pitches.into_iter().enumerate() {
                notes.push(InNote { s: k as i64 * TPQ / 4, e: (k as i64 + 1) * TPQ / 4,
                    p, cross: if k % 2 == 1 { Some(1) } else { None }, ..Default::default() });
            }
            let input = Input { name: "Piano".into(), key: Some(0), notes, ..Default::default() };
            let mut staves = model::build(&[input], &measures, &model::Opts::default());
            let lay = layout(&mut staves, &measures, &Opts::default(), None);
            let beam = lay.marks.iter().find(|m| m.kind == "beam").unwrap();
            let anchors = beam.anchors.as_ref().unwrap();
            let rise = anchors[3] - anchors[1];
            assert!(rise.abs() <= 1.001);
            if sign == 0.0 { assert!(rise.abs() < 1e-9) } else { assert!(rise * sign > 0.0) }
        }
    }

    /// a tie: a marking near its arc (kept by the chord it starts from, its note and voice), on the
    /// other side of its notes where it was flipped by hand
    #[test]
    fn a_tie_picked_and_flipped() {
        use crate::model::{self, Input, InInfo, InNote, Measure};
        let measures: Vec<_> = (0..2).map(|m| Measure { start: m * 4 * TPQ, len: 4 * TPQ, num: 4, den: 4 }).collect();
        let tied = |dy: &[(&str, f64)]| {
            let notes = vec![InNote { s: 0, e: 3 * TPQ, p: 72, ..Default::default() }, InNote { s: 3 * TPQ, e: 5 * TPQ, p: 77, ..Default::default() }];
            let info = InInfo { mark_dy: Some(dy.iter().map(|(k, v)| (k.to_string(), *v)).collect()), ..Default::default() };
            let mut staves = model::build(&[Input { name: "Flute".into(), key: Some(0), notes, info: Some(info), ..Default::default() }], &measures, &model::Opts::default());
            layout(&mut staves, &measures, &Opts::default(), None)
        };
        let ties = |lay: &Layout| -> Vec<(String, i64)> {
            let dirs: Vec<i64> = lay.prims.iter().filter(|p| p.k == K::Tie).map(|p| p.dir).collect();
            lay.marks.iter().filter(|m| m.kind == "tie").map(mark_key).zip(dirs).collect()
        };
        let own = tied(&[]);
        let t = ties(&own);
        assert_eq!(t.iter().map(|e| e.0.as_str()).collect::<Vec<_>>(), ["tie:2880:77.1"], "the F's, over the barline (the dotted half: none)");
        assert_eq!(tie_key(2880, 77, 1), t[0].0);
        let m = own.marks.iter().find(|m| m.kind == "tie" && m.tick == Some(2880.0)).unwrap();
        let (mx, my) = ((m.x1 + m.x2) / 2.0, m.hit.as_ref().unwrap()[1]);
        assert_eq!(crate::query::mark_at(&own, mx, my).map(|i| own.marks[i].kind), Some("tie"), "picked on its arc");
        assert_eq!(crate::query::mark_at(&own, mx, my + 3.0 * t[0].1 as f64), None, "not far off it");
        let flipped = ties(&tied(&[("tie:2880:77.1", 1.0), ("tie:2880:76.1", 1.0)]));
        assert_eq!(flipped, [(t[0].0.clone(), -t[0].1)], "on its other side (another note's: none)");
    }

    /// "(8)" at the start of a page line an 8va / 8vb line goes on through, on its own staff, at the
    /// height of its "8va"; none where it starts, after its end, or on a line hiding the staff
    #[test]
    fn ottava_said_again_at_a_lines_start() {
        use crate::model::{self, Input, InNote, Measure, Ottava};
        let bar = 4 * TPQ;
        let measures: Vec<_> = (0..6).map(|m| Measure { start: m * bar, len: bar, num: 4, den: 4 }).collect();
        for dir in [1, -1] {
            let part = |name: &str, ottavas| Input { name: name.into(), key: Some(0), info: Some(model::InInfo { ottavas, ..Default::default() }),
                notes: (0..6).map(|m| InNote { s: m * bar, e: (m + 1) * bar, p: 72, ..Default::default() }).collect(), ..Default::default() };
            let inputs = [part("Flute", None), part("Oboe", Some(vec![Ottava { t1: bar, t2: 4 * bar, dir }]))];
            let mut staves = model::build(&inputs, &measures, &model::Opts::default());
            let lay = layout(&mut staves, &measures, &Opts::default(), None);
            let first = lay.prims.iter().find(|p| p.s == if dir > 0 { "8va" } else { "8vb" }).unwrap();
            let again = |mi, hidden: Option<&[bool]>| margin(&lay, mi, hidden).0.into_iter().filter(|p| p.s == "(8)").collect::<Vec<_>>();
            assert_eq!((2..=6).map(|mi| again(mi, None).len()).collect::<Vec<_>>(), [0, 1, 1, 0, 0]);
            let p = &again(3, None)[0];
            assert!(p.y == first.y && !p.cont && p.fy == Some(lay.staves[1].top + 2.0));
            assert!(p.x > 0.0 && p.x + 1.7 <= margin(&lay, 3, None).1);
            assert_eq!((again(3, Some(&[true, false])).len(), again(3, Some(&[false, true])).len()), (1, 0));
            assert!(lay.prims.iter().filter(|p| p.s == "(8)").all(|p| p.cont), "not drawn in the bars themselves");
        }
    }

    #[test]
    fn fingered_tremolos() {
        use crate::model::{self, Input, InNote, Measure};
        let measures = [Measure { start: 0, len: 4 * TPQ, num: 4, den: 4 }];
        // notes one after the other (ticks long), the first's tremolo lane at v
        let lay = |lens: &[i64], v: i64| {
            let mut at = 0;
            let notes = lens.iter().enumerate().map(|(i, &l)| { at += l; InNote { s: at - l, e: at, p: 72 + 4 * (i as i64 % 2), ..Default::default() } }).collect();
            let cc = model::Lanes::from_value(&json!({ "102": [{ "t": 0, "v": v }, { "t": lens[0], "v": 0 }] }));
            let mut staves = model::build(&[Input { name: "Violin".into(), key: Some(0), notes, cc, ..Default::default() }], &measures, &model::Opts::default());
            let l = layout(&mut staves, &measures, &Opts::default(), None);
            (l, staves)
        };
        let polys = |l: &Layout| l.prims.iter().filter(|p| p.k == K::Poly).cloned().collect::<Vec<_>>();
        for (len, head, stems, dots) in [(TPQ / 2, "noteheadBlack", 2, 0), (TPQ, "noteheadHalf", 2, 0), (3 * TPQ / 2, "noteheadHalf", 2, 1), (2 * TPQ, "noteheadWhole", 0, 0)] {
            for strokes in 1..=3 {
                let (l, st) = lay(&[len, len], 3 + strokes);
                let evs = &st[0].measures[0].events;
                assert_eq!((evs[0].fingered, evs[1].fingered, evs[0].tremolo, evs[1].tremolo), (1, 2, Some(3 + strokes), None), "{len}");
                assert_eq!((evs[0].head, evs[1].head, evs[0].dots, evs[0].dur), (head, head, dots, len));
                assert_eq!(evs[..2].iter().filter(|e| e.stem_x.is_some()).count(), stems);
                assert_eq!(evs[0].stem, evs[1].stem);
                let bars = polys(&l);
                assert_eq!(bars.len() as i64, strokes, "{len}: only its strokes, no flags or beams");
                assert!(!l.prims.iter().any(|p| p.s.starts_with("flag")));
                let (x1, x2) = (bars[0].pts[0], bars[0].pts[2]);
                assert!(x1 < x2 && x1 >= evs[0].x.unwrap() && x2 <= evs[1].x.unwrap() + evs[1].hw + 1e-9);
                if len == TPQ / 2 { assert!(x1 > evs[0].stem_x.unwrap() + 0.4 && x2 < evs[1].stem_x.unwrap() - 0.4, "a quarter's clear of the stems") }
                let marks: Vec<_> = l.marks.iter().filter(|m| m.name.as_deref() == Some("tremolo")).collect();
                assert!(marks.len() == 1 && marks[0].tick == Some(0.0) && !l.marks.iter().any(|m| m.kind == "beam"));
            }
        }
        // no chord of its length after it (or none long enough): its strokes on it, as an ordinary one
        for lens in [&[TPQ, TPQ / 2][..], &[TPQ][..], &[TPQ / 4, TPQ / 4][..], &[4 * TPQ][..]] {
            let (l, st) = lay(lens, 5);
            assert!(st[0].measures[0].events.iter().all(|e| e.fingered == 0), "{lens:?}");
            assert_eq!(l.marks.iter().filter(|m| m.name.as_deref() == Some("tremolo")).count(), 1);
        }
        // the 8ths around a pair keep their own beam
        let (_, st) = lay(&[TPQ / 2; 8], 4);
        let g: Vec<_> = st[0].measures[0].events.iter().map(|e| e.beam_group).collect();
        assert!(g[0] == g[1] && g[2] == g[3] && g[0] != g[2] && g[2].is_some());
    }

    /// one pitch in both voices, their stems opposite: one notehead with a stem each way. Side by side where
    /// one head can't be both notes, and in one voice: one on each side of its stem
    #[test]
    fn unisons_one_head_across_voices_side_by_side_in_one() {
        use crate::model::{self, Input, InNote, Measure};
        let measures = [Measure { start: 0, len: 4 * TPQ, num: 4, den: 4 }];
        let n = |p: i64, e: i64, voice: Option<i64>| InNote { s: 0, e, p, voice, ..Default::default() };
        // the chords at the bar's start: each one's voice, x, its heads' dx
        let chords = |notes: Vec<InNote>| {
            let mut staves = model::build(&[Input { name: "Violin".into(), key: Some(0), notes, ..Default::default() }], &measures, &model::Opts::default());
            layout(&mut staves, &measures, &Opts::default(), None);
            staves[0].measures[0].events.iter().filter(|e| e.chord && e.t == 0)
                .map(|e| (e.voice, e.x.unwrap(), e.notes.iter().map(|n| n.dx).collect::<Vec<_>>())).collect::<Vec<_>>()
        };
        // how far right of voice 1's chord voice 2's is
        let apart = |notes: Vec<InNote>| {
            let c = chords(notes);
            assert_eq!((c.len(), c[0].0, c[1].0), (2, None, Some(2)));
            c[1].1 - c[0].1
        };
        let g_sharp = |e, voice| InNote { spell: Some(4), ..n(68, e, voice) };
        for (what, notes) in [
            ("quarters", vec![n(67, TPQ, None), n(67, TPQ, Some(2))]),
            ("halves", vec![n(67, 2 * TPQ, None), n(67, 2 * TPQ, Some(2))]),
            ("dotted", vec![n(67, 3 * TPQ / 2, None), n(67, 3 * TPQ / 2, Some(2))]),
            ("a second over it in voice 1", vec![n(67, TPQ, None), n(69, TPQ, None), n(67, TPQ, Some(2))]),
            ("a second under it in voice 2", vec![n(67, TPQ, None), n(65, TPQ, Some(2)), n(67, TPQ, Some(2))]),
        ] {
            assert_eq!(apart(notes), 0.0, "{what}: one head");
        }
        // a click on the shared head's top half picks voice 1's note, on its bottom half voice 2's
        let mut staves = model::build(&[Input { name: "Violin".into(), key: Some(0), notes: vec![n(67, TPQ, None), n(67, TPQ, Some(2))], ..Default::default() }],
                                      &measures, &model::Opts::default());
        let l = layout(&mut staves, &measures, &Opts::default(), None);
        let hit = |v: Option<i64>| l.hits.iter().find(|h| staves[h.ev.0].ev(h.ev.1).voice == v).map(|h| (h.y1, h.y2)).unwrap();
        let (up, down) = (hit(None), hit(Some(2)));
        assert!(up.0 < up.1 && up.1 == down.0 && down.0 < down.1, "{up:?} {down:?}");
        // (voice 1's dotted, voice 2's not: voice 1's to the right, its dot clear of the other's head)
        assert!((apart(vec![n(67, 3 * TPQ / 2, None), n(67, TPQ, Some(2))]) + 1.3).abs() < 1e-9, "one dotted: voice 1 right");
        assert!((apart(vec![n(69, 3 * TPQ / 2, None), n(67, TPQ, Some(2))]) + 1.3).abs() < 1e-9, "a second, voice 1 dotted");
        for (what, notes) in [
            ("a half note's head and a quarter's", vec![n(67, 2 * TPQ, None), n(67, TPQ, Some(2))]),
            ("voice 2's dotted", vec![n(67, TPQ, None), n(67, 3 * TPQ / 2, Some(2))]),
            ("stems one way", vec![InNote { look: Some("d".into()), ..n(67, TPQ, None) }, n(67, TPQ, Some(2))]),
            ("whole notes, no stems", vec![n(67, 4 * TPQ, None), n(67, 4 * TPQ, Some(2))]),
            ("G sharp over G", vec![g_sharp(TPQ, None), n(67, TPQ, Some(2))]),
            ("a second", vec![n(67, TPQ, None), n(65, TPQ, Some(2))]),
            ("crossed", vec![n(65, TPQ, None), n(67, TPQ, Some(2))]),
        ] {
            assert!((apart(notes) - 1.3).abs() < 1e-9, "{what}: side by side");
        }
        // apart enough: voice 2's whole chord right of the other's
        assert_eq!(apart(vec![n(67, TPQ, None), n(64, TPQ, Some(2))]), 0.0, "a third: no room taken");
        // in one voice: the higher on the stem's right (a stem up), the twin of one pitch and G sharp by G alike
        for (what, notes) in [
            ("one pitch", vec![n(67, TPQ, None), InNote { twin: true, ..n(67, TPQ, None) }]),
            ("G sharp by G", vec![n(67, TPQ, None), g_sharp(TPQ, None)]),
        ] {
            let c = chords(notes);
            assert_eq!(c.len(), 1, "{what}");
            assert!(c[0].2[0] == 0.0 && c[0].2[1] > 0.0, "{what}: {:?}", c[0].2);
        }
    }

    #[test]
    fn verses_of_lyrics_under_each_other() {
        use crate::model::{self, Input, InNote, Lyric, Measure};
        let bar = 4 * TPQ;
        let measures = [Measure { start: 0, len: bar, num: 4, den: 4 }];
        let ly = |i: i64, text: &str, verse, hyphen, extend| Lyric { tick: i * TPQ, text: text.into(), hyphen, extend, verse };
        let lay = |lyrics: Vec<Lyric>| {
            let input = Input { name: "Voice".into(), track: Some("v".into()), key: Some(0), info: Some(model::InInfo { lyrics: Some(lyrics), ..Default::default() }),
                notes: (0..4).map(|i| InNote { s: i * TPQ, e: (i + 1) * TPQ, p: 72, ..Default::default() }).collect(), ..Default::default() };
            let mut staves = model::build(&[input], &measures, &model::Opts::default());
            // (spaced before any lyrics: kept)
            let opts = Opts { staff_extents: HashMap::from([("v:0".to_string(), (0.0, 0.0))]), spacing: 3.0, ..Default::default() };
            let l = layout(&mut staves, &measures, &opts, None);
            (l, staves)
        };
        let one = vec![ly(0, "la", 0, true, false), ly(1, "lo", 0, false, false)];
        // the second verse: an extender over the first's syllables, as far as its own next one
        let two = [one.clone(), vec![ly(0, "oh", 2, false, true), ly(3, "me", 2, false, false)]].concat();
        let ((a, sa), (b, sb)) = (lay(one), lay(two));
        let y = |l: &Layout, s: &str| l.prims.iter().find(|p| p.s == s).unwrap().y;
        assert_eq!((y(&a, "la"), y(&a, "lo")), (y(&b, "la"), y(&b, "lo")), "the first verse where it was");
        assert!(y(&b, "oh") == y(&b, "me") && (y(&b, "oh") - y(&b, "la") - VERSE_ROW).abs() < 1e-9);
        assert_eq!(a.staff_extents[0].1, 0.0, "one verse: the staves where they were");
        assert!(4.0 + b.staves[0].top + b.staff_extents[0].1 > y(&b, "me") + 0.5, "room for the second");
        assert!((sb[0].dyn_row - sa[0].dyn_row - VERSE_ROW).abs() < 1e-9, "the dynamics under both");
        let x = |s: &str| b.prims.iter().find(|p| p.s == s).unwrap().x;
        let line = b.prims.iter().find(|p| p.k == K::Rect && (p.y - y(&b, "oh") - 0.05).abs() < 1e-9).unwrap();
        assert!(line.x > x("oh") && line.x + line.w > x("lo") && line.x + line.w < x("me") + 0.62 * 1.5);
        assert!(b.prims.iter().any(|p| p.k == K::Rect && (p.y - y(&b, "la") + 0.5).abs() < 1e-9 && p.x > x("la") && p.x < x("lo")), "the first's hyphen");
    }

    #[test]
    fn curly_brace_is_outside_section_bracket() {
        let staves = vec![
            Staff { brace: Some(2), folder: Some("winds".into()), ..Default::default() },
            Staff { folder: Some("winds".into()), ..Default::default() },
            Staff { folder: Some("winds".into()), ..Default::default() },
        ];
        let mut prims = Vec::new();
        let room = system_marks(&staves, &|i| i as f64 * 12.0, &mut |p| prims.push(p), None);
        let bracket_left = prims.iter().filter(|p| p.k == K::Rect).map(|p| p.x).fold(f64::INFINITY, f64::min);
        let brace = prims.iter().rev().find(|p| p.k == K::Strip).unwrap();
        let brace_right = brace.a.iter().step_by(2).copied().fold(f64::NEG_INFINITY, f64::max);
        assert!(brace_right < bracket_left);
        assert!(room >= -brace.x + 0.5);
    }

    #[test]
    fn cross_staff_stem_overrides_survive_layout() {
        use crate::model::{self, Input, InNote, Measure};
        for mixed in [false, true] {
            for flag in ["u", "d"] {
                let input = Input {
                    name: "Piano".into(),
                    track: Some("piano".into()),
                    notes: vec![
                        InNote { s: 0, e: TPQ / 2, p: 72, cross: Some(1), look: Some(flag.into()), ..Default::default() },
                        InNote { s: TPQ / 2, e: TPQ, p: 74, cross: if mixed { None } else { Some(1) }, look: Some(flag.into()), ..Default::default() },
                        InNote { s: 0, e: 4 * TPQ, p: 36, ..Default::default() },
                    ],
                    ..Default::default()
                };
                let measures = vec![Measure { start: 0, len: 4 * TPQ, num: 4, den: 4 }];
                let mut staves = model::build(&[input], &measures, &model::Opts::default());
                layout(&mut staves, &measures, &Opts::default(), None);
                for ev in staves[0].measures[0].events.iter().filter(|e| e.chord) {
                    assert_eq!(ev.stem, Some(if flag == "u" { "up" } else { "down" }));
                }
            }
        }
    }

    #[test]
    fn mixed_cross_staff_beams_keep_each_chords_explicit_stem() {
        use crate::model::{self, Input, InNote, Measure};
        for (a, b) in [("u", "d"), ("d", "u")] {
            let input = Input {
                name: "Piano".into(),
                    track: Some("piano".into()),
                notes: vec![
                    InNote { s: 0, e: TPQ / 2, p: 72, look: Some(a.into()), ..Default::default() },
                    InNote { s: TPQ / 2, e: TPQ, p: 74, cross: Some(1), look: Some(b.into()), ..Default::default() },
                    InNote { s: 0, e: 4 * TPQ, p: 36, ..Default::default() },
                ],
                ..Default::default()
            };
            let measures = vec![Measure { start: 0, len: 4 * TPQ, num: 4, den: 4 }];
            let mut staves = model::build(&[input], &measures, &model::Opts::default());
            layout(&mut staves, &measures, &Opts::default(), None);
            let chords: Vec<_> = staves[0].measures[0].events.iter().filter(|e| e.chord).collect();
            assert_eq!(chords[0].stem, Some(if a == "u" { "up" } else { "down" }));
            assert_eq!(chords[1].stem, Some(if b == "u" { "up" } else { "down" }));
        }
    }

    /// each staccato on staff si: (its chord, its dot's height)
    fn staccatos(lay: &Layout, si: usize) -> Vec<(EvRef, f64)> {
        lay.marks.iter().filter(|m| m.kind == "artic" && m.name.as_deref() == Some("staccato"))
            .filter_map(|m| m.ev.filter(|e| e.0 == si).map(|e| (e.1, (m.y1 + m.y2) / 2.0))).collect()
    }

    #[test]
    fn a_voice_up_on_ledger_lines_has_its_staccatos_over_its_beam() {
        // (a piano's right hand in two voices, the upper one over the staff on ledger lines, E6 D#6
        // C#6 beamed: its dots over the beam, as the notes in the staff have them, not under it by
        // the noteheads; turned over by hand ('a'), the same: under, they'd be among the ledger lines)
        use crate::model::{self, Input, InNote, Measure};
        let measures = vec![Measure { start: 0, len: 3 * TPQ, num: 6, den: 8 }];
        for flip in [None, Some("a")] {
            let mut notes = Vec::new();
            for (k, (upper, lower)) in [(88, 80), (87, 78), (85, 76)].into_iter().enumerate() {
                let (s, e) = (k as i64 * TPQ / 2, (k as i64 + 1) * TPQ / 2);
                notes.push(InNote { s, e, p: upper, look: flip.map(String::from), ..Default::default() });
                notes.push(InNote { s, e, p: lower, voice: Some(2), ..Default::default() });
            }
            let input = Input { name: "Violin".into(), track: Some("violin".into()), notes, ..Default::default() };
            let mut staves = model::build(&[input], &measures, &model::Opts::default());
            for ev in staves[0].measures[0].events.iter_mut().filter(|e| e.chord) { ev.artic = Some(vec!["staccato".into()]) }
            let lay = layout(&mut staves, &measures, &Opts::default(), None);
            let top = lay.staves[0].top;
            let dots = staccatos(&lay, 0);
            let mut upper = 0;
            for (r, y) in dots {
                let ev = staves[0].ev(r);
                if ev.voice == Some(2) { continue }
                upper += 1;
                assert_eq!(ev.stem, Some("up"));
                assert!(ev.notes[0].pos >= 10, "on ledger lines over the staff: {}", ev.notes[0].pos);
                let tip = ev.tip.unwrap();
                assert!(tip < staff_y(top, ev.notes[0].pos), "the stem up to its beam");
                assert!(y < tip, "the dot over the beam ({flip:?}): {y} at a beam at {tip}");
            }
            assert_eq!(upper, 3);
        }
    }

    #[test]
    fn a_crossed_chord_on_ledger_lines_has_its_staccato_over_its_notes() {
        // (a chord crossed down onto the lower staff, over it on ledger lines, its stem up to a beam
        // across the staves: the dot over the notes, not among their ledger lines, nor up by the beam)
        use crate::model::{self, Input, InNote, Measure};
        let input = Input {
            name: "Piano".into(),
            track: Some("piano".into()),
            notes: vec![
                InNote { s: 0, e: TPQ / 2, p: 72, ..Default::default() },
                InNote { s: TPQ / 2, e: 3 * TPQ / 4, p: 62, cross: Some(1), look: Some("u".into()), ..Default::default() },
                InNote { s: TPQ, e: 4 * TPQ, p: 48, ..Default::default() },
            ],
            ..Default::default()
        };
        let measures = vec![Measure { start: 0, len: 4 * TPQ, num: 4, den: 4 }];
        let mut staves = model::build(&[input], &measures, &model::Opts::default());
        for ev in staves[0].measures[0].events.iter_mut().filter(|e| e.chord && e.cross.is_some()) { ev.artic = Some(vec!["staccato".into()]) }
        let lay = layout(&mut staves, &measures, &Opts::default(), None);
        let dots = staccatos(&lay, 0);
        assert_eq!(dots.len(), 1);
        let (r, y) = dots[0];
        let ev = staves[0].ev(r);
        assert_eq!(ev.stem, Some("up"));
        assert!(ev.notes[0].pos >= 10, "on ledger lines over the lower staff: {}", ev.notes[0].pos);
        let head = staff_y(ev.cross_top.unwrap(), ev.notes[ev.notes.len() - 1].pos);
        let tip = ev.tip.unwrap();
        assert!(y < head - 0.5, "the dot over the notes: {y}, the top note at {head}");
        assert!(y > tip, "by the notes, not past the beam: {y}, the beam at {tip}");
    }

    #[test]
    fn stem_overrides_preserve_staff_placement_and_single_note_length() {
        use crate::model::{self, Input, InNote, Measure};
        let measures = vec![Measure { start: 0, len: 4 * TPQ, num: 4, den: 4 }];
        let mut seen = Vec::new();
        for flag in [None, Some("u"), Some("d")] {
            let input = Input {
                name: "Flute".into(), track: Some("flute".into()),
                notes: vec![InNote { s: 0, e: TPQ, p: 84, look: flag.map(String::from), ..Default::default() }],
                ..Default::default()
            };
            let mut staves = model::build(&[input], &measures, &model::Opts::default());
            let lay = layout(&mut staves, &measures, &Opts::default(), None);
            let ev = staves[0].measures[0].events.iter().find(|e| e.chord).unwrap();
            seen.push((lay.staves[0].top, lay.height, ev.tip.unwrap(), ev.notes[0].pos));
        }
        assert_eq!((seen[0].0, seen[0].1), (seen[1].0, seen[1].1));
        assert_eq!((seen[0].0, seen[0].1), (seen[2].0, seen[2].1));
        let head = staff_y(seen[0].0, seen[0].3);
        assert!((seen[1].2 + seen[2].2 - 2.0 * head).abs() < 1e-9);
    }

    #[test]
    fn a_grand_staffs_two_staves_are_further_apart_than_two_instruments() {
        use crate::model::{self, Input, InInfo, InNote};
        let measures = vec![Measure { num: 4, den: 4, start: 0, len: 4 * TPQ }];
        let note = |p| InNote { s: 0, e: TPQ, p, ..Default::default() };
        let tops = |inputs: Vec<Input>, opts: &Opts| {
            let mut staves = model::build(&inputs, &measures, &model::Opts::default());
            let lay = layout(&mut staves, &measures, opts, None);
            lay.staves.iter().map(|s| s.top).collect::<Vec<f64>>()
        };
        // (middle C's neighbours: nothing sticks out of either staff)
        let piano = || Input { info: Some(InInfo { grand: true, ..Default::default() }), notes: vec![note(67), note(50)], ..Default::default() };
        let t = tops(vec![piano()], &Opts::default());
        assert_eq!(t[1] - t[0], 4.0 + GRAND_GAP, "a staff and the gap: {t:?}");
        let t = tops(vec![Input { notes: vec![note(67)], ..Default::default() }, Input { notes: vec![note(67)], ..Default::default() }], &Opts::default());
        assert!(t[1] - t[0] < 4.0 + GRAND_GAP, "{t:?}");
        // (what sticks out under the treble needs more: further apart, as before)
        let piano = || Input { info: Some(InInfo { grand: true, ..Default::default() }), track: Some("p".into()), notes: vec![note(67), note(50)], ..Default::default() };
        let t = tops(vec![piano()], &Opts::from_value(&json!({ "staff_extents": { "p:1": [0.0, 4.0] } })));
        assert_eq!(t[1] - t[0], 4.0 + 4.0 + 1.5, "{t:?}");
        // (room by hand: on top of it)
        let t = tops(vec![piano()], &Opts::from_value(&json!({ "default_staff_gap": 2.0 })));
        assert_eq!(t[1] - t[0], 4.0 + GRAND_GAP + 2.0);
        let t = tops(vec![piano()], &Opts::from_value(&json!({ "default_staff_gap": -3.0 })));
        assert_eq!(t[1] - t[0], 4.0 + GRAND_GAP - 3.0, "and brought closer by hand");
    }

    #[test]
    fn spacing_defaults_and_track_overrides() {
        let defaults = Opts::from_value(&json!({}));
        assert_eq!(staff_gap(&defaults, None), 0.0);
        assert_eq!(folder_gap(&defaults), FOLDER_GAP);

        let configured = Opts::from_value(&json!({
            "default_staff_gap": 2.0,
            "folder_gap": 5.0,
            "staff_gap": { "track-zero": 0.0, "track-custom": 4.0 }
        }));
        assert_eq!(staff_gap(&configured, None), 2.0);
        assert_eq!(staff_gap(&configured, Some("track-zero")), 0.0);
        assert_eq!(staff_gap(&configured, Some("track-custom")), 4.0);
        assert_eq!(folder_gap(&configured), 5.0);
    }

    use crate::model::{self as lane_model, Input as LaneInput, InNote as LaneNote};

    /// two staves, a flute's (four quarter notes, velocities 40, 80, 120 and none) over a cello's (a whole
    /// note), laid out with the flute's lane on or off
    /// a flute with these velocities, a cello, in one bar (their staves numbered: parts of a layout taken again)
    fn lane_staves(vel: [Option<i64>; 4]) -> (Vec<Staff>, Vec<Measure>) {
        let measures = vec![Measure { start: 0, len: 4 * TPQ, num: 4, den: 4 }];
        let flute = LaneInput { name: "Flute".into(), track: Some("fl".into()), key: Some(0),
            notes: (0..4).map(|i| LaneNote { s: i * TPQ, e: (i + 1) * TPQ, p: 72, vel: vel[i as usize], sel: Some(i == 1),
                                             id: Some(lane_model::NoteId { take: "t1".into(), index: i }), ..Default::default() }).collect(),
            ..Default::default() };
        let cello = LaneInput { name: "Cello".into(), track: Some("vc".into()), key: Some(0),
            notes: vec![LaneNote { s: 0, e: 4 * TPQ, p: 48, vel: Some(64), ..Default::default() }], ..Default::default() };
        let mut staves = lane_model::build(&[flute, cello], &measures, &lane_model::Opts::default());
        for (i, s) in staves.iter_mut().enumerate() { s.version = i as u64 + 1 }
        (staves, measures)
    }
    fn lane_opts(on: bool) -> Opts {
        Opts { lanes: if on { HashSet::from(["fl".to_string()]) } else { HashSet::new() }, spacing: 1.0, ..Default::default() }
    }
    fn lane_layout(on: bool, vel: [Option<i64>; 4]) -> (Layout, Vec<Staff>) {
        let (mut staves, measures) = lane_staves(vel);
        (layout(&mut staves, &measures, &lane_opts(on), None), staves)
    }
    fn lane_score(on: bool) -> (Layout, Vec<Staff>) { lane_layout(on, [Some(40), Some(80), Some(120), None]) }
    /// velocities other than lane_score's: the softest and the loudest, each note's changed, out of MIDI's range
    const OTHER_VELOCITIES: [[Option<i64>; 4]; 4] = [
        [Some(0), Some(127), Some(1), Some(126)], [Some(127); 4], [Some(80), Some(40), Some(64), Some(10)], [Some(-20), Some(300), Some(64), Some(127)],
    ];
    /// a layout as layout_value has it, without its prims
    fn without_prims(l: &Layout, staves: &[Staff]) -> Value {
        let mut v = layout_value(l, staves);
        v.as_object_mut().unwrap().remove("prims");
        v
    }

    /// a lane's velocity bars: (x, top, height, selected), by x
    fn lane_bars(l: &Layout, si: usize) -> Vec<(f64, f64, f64, bool)> {
        let mut v: Vec<_> = l.prims.iter().filter(|p| p.alpha == Some(0.6) && matches!(&p.sel_ref, Sel::Note(s, ..) if *s == si))
            .map(|p| (p.x + p.w / 2.0, p.y, p.h, p.sel == Some(true))).collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        v
    }

    #[test]
    fn velocities_change_nothing_without_a_lane() {
        let (base, staves) = lane_layout(false, [Some(40), Some(80), Some(120), Some(100)]);
        for vel in OTHER_VELOCITIES {
            let (l, st) = lane_layout(false, vel);
            assert_eq!(layout_value(&l, &st), layout_value(&base, &staves), "{vel:?}: the very same layout");
        }
    }

    #[test]
    fn velocities_change_only_their_lane_bars() {
        let (base, staves) = lane_layout(true, [Some(40), Some(80), Some(120), Some(100)]);
        let lane = base.staves[0].top + base.lanes[0].unwrap();
        for vel in OTHER_VELOCITIES {
            let (l, st) = lane_layout(true, vel);
            assert_eq!(without_prims(&l, &st), without_prims(&base, &staves), "{vel:?}: the staves, bars, notes and markings where they were");
            assert_eq!((&l.lanes, &l.staff_reach, &l.staff_extents, &l.owners), (&base.lanes, &base.staff_reach, &base.staff_extents, &base.owners));
            assert_eq!(l.prims.len(), base.prims.len(), "{vel:?}: as many shapes");
            let mut changed = 0;
            for (i, (a, b)) in l.prims.iter().zip(&base.prims).enumerate() {
                if prim_value(a, &st) == prim_value(b, &staves) { continue }
                changed += 1;
                // (a velocity's bar or its round head: as wide, where it was across, up or down in the lane only)
                let head = a.k == K::Glyph && a.g == "augDot";
                assert!((a.k == K::Rect || head) && matches!(a.sel_ref, Sel::Note(0, ..)), "{vel:?}: shape {i} changed, not a velocity's: {a:?}");
                assert!(a.x == b.x && a.w == b.w && a.scale == b.scale && a.sel == b.sel && a.bar == b.bar, "{vel:?}: shape {i} moved across: {a:?}");
                let (y1, y2) = if head { (a.y - LANE_HEAD / 2.0, a.y + LANE_HEAD / 2.0) } else { (a.y, a.y + a.h) };
                assert!(y1 >= lane - 1e-9 && y2 <= lane + LANE_H + 1e-9, "{vel:?}: shape {i} out of its lane: {a:?}");
            }
            assert!(changed > 0 && changed <= 2 * 4, "{vel:?}: {changed} shapes changed: two a note at most");
        }
    }

    #[test]
    fn a_lane_moves_nothing_across() {
        let ((off, st_off), (on, st_on)) = (lane_score(false), lane_score(true));
        let across = |l: &Layout, st: &[Staff]| {
            let v = layout_value(l, st);
            let xs: Vec<(f64, f64)> = l.hits.iter().map(|h| (h.x1, h.x2)).collect();
            (v["width"].clone(), v["timemap"].clone(), v["measures"].clone(), xs)
        };
        assert_eq!(across(&on, &st_on), across(&off, &st_off), "the bars, their widths and every note where they were across");
        // (hits' staves from 1: the flute's notes where they were, the cello's moved down with its staff, all alike)
        let boxes = |l: &Layout, staff: usize| l.hits.iter().filter(|h| h.staff == staff).map(|h| (h.x1, h.y1, h.x2, h.y2)).collect::<Vec<_>>();
        assert_eq!(boxes(&on, 1), boxes(&off, 1), "the flute's notes where they were");
        let down = on.staves[1].top - off.staves[1].top;
        assert!(down >= LANE_H, "the cello under the lane");
        let moved: Vec<_> = boxes(&off, 2).into_iter().map(|(x1, y1, x2, y2)| (x1, y1 + down, x2, y2 + down)).collect();
        assert!(boxes(&on, 2).iter().zip(&moved).all(|(a, b)| a.0 == b.0 && a.2 == b.2 && (a.1 - b.1).abs() < 1e-9 && (a.3 - b.3).abs() < 1e-9)
                && boxes(&on, 2).len() == moved.len(), "the cello's notes moved down with it, all alike");
    }

    #[test]
    fn a_layout_taken_again_draws_the_new_velocities() {
        let (mut first, _) = lane_score(true);
        let vel = OTHER_VELOCITIES[0];
        let (mut staves, measures) = lane_staves(vel);
        let again = layout(&mut staves, &measures, &lane_opts(true), Some(&mut first));
        assert!(again.parts.as_ref().is_some_and(|p| p.kept > 0 && p.drawn == 0), "the staves' parts taken again");
        let (fresh, st) = lane_layout(true, vel);
        assert_eq!(layout_value(&again, &staves), layout_value(&fresh, &st), "as laid out afresh: its lane's bars the new velocities'");
        let heights: Vec<f64> = lane_bars(&again, 0).iter().map(|b| (b.2 / (LANE_H - 2.0 * LANE_IN) * 127.0).round()).collect();
        assert_eq!(heights, [0.0, 127.0, 1.0, 126.0]);
    }

    #[test]
    fn a_lane_makes_room_under_its_staff() {
        let ((off, _), (on, _)) = (lane_score(false), lane_score(true));
        assert_eq!(off.lanes, vec![None, None]);
        let at = on.lanes[0].expect("the flute's lane");
        assert_eq!(on.lanes[1], None, "the cello has none");
        assert_eq!(off.staves[0].top, on.staves[0].top, "the flute where it was");
        assert!(on.staves[1].top >= off.staves[1].top + LANE_H, "the cello moved down past the lane");
        assert!(on.staves[0].top + at > off.staves[0].top + 4.0 + off.staff_reach[0].1, "the lane under all the flute reaches");
        assert!(on.staves[0].top + at + LANE_H < on.staves[1].top - on.staff_extents[1].0, "the lane over all the cello reaches");
        assert!((on.staff_reach[0].1 - (at - 4.0 + LANE_H)).abs() < 1e-9, "a hidden staff's fold keeps it");
        assert_eq!(off.staff_extents, on.staff_extents, "the extents kept for later layouts left as they were");
        assert!(on.height > off.height);
    }

    #[test]
    fn a_lane_draws_each_notes_velocity_under_its_head() {
        let (l, staves) = lane_score(true);
        let bars = lane_bars(&l, 0);
        assert_eq!(bars.len(), 3, "a note without a velocity has no bar");
        let foot = l.staves[0].top + l.lanes[0].unwrap() + LANE_H - LANE_IN;
        let full = LANE_H - 2.0 * LANE_IN;
        for ((_, y, h, _), v) in bars.iter().zip([40.0, 80.0, 120.0]) {
            assert!((h - full * v / 127.0).abs() < 1e-9 && (y + h - foot).abs() < 1e-9, "{v}: from 0's line up to its value");
        }
        assert_eq!(bars.iter().map(|b| b.3).collect::<Vec<_>>(), vec![false, true, false], "the selected note's in the selection's colour");
        let heads: Vec<f64> = l.hits.iter().filter(|h| h.staff == 0).map(|h| (h.x1 + h.x2) / 2.0).take(3).collect();
        for (b, x) in bars.iter().zip(heads) { assert!((b.0 - x).abs() < 1e-9, "under its head") }
        assert!(lane_bars(&l, 1).is_empty(), "nothing under the cello");
        // (each bar's prims in its bar's runs: a page line draws its own)
        let lane: Vec<usize> = (0..l.prims.len()).filter(|&i| matches!(l.prims[i].sel_ref, Sel::Note(0, ..)) && l.prims[i].alpha == Some(0.6)).collect();
        for i in lane {
            assert!(l.by_bar[0].chunks(2).any(|r| i >= r[0] && i <= r[1]), "prim {i} in bar 1's runs");
            assert!(l.owners.iter().any(|&(a, b, s)| s == 0 && i >= a && i < b), "prim {i} the flute's");
        }
        let _ = staves;
    }

    #[test]
    fn a_selection_recolours_a_lanes_bars() {
        let (mut l, mut staves) = lane_score(true);
        crate::query::reselect(&mut l, &mut staves, &HashSet::from([("t1".to_string(), 0), ("t1".to_string(), 2)]), None);
        assert_eq!(lane_bars(&l, 0).iter().map(|b| b.3).collect::<Vec<_>>(), vec![true, false, true], "as the heads, without laying out again");
    }

    #[test]
    fn a_grand_staffs_lane_goes_under_its_lower_staff() {
        let measures = vec![Measure { start: 0, len: 4 * TPQ, num: 4, den: 4 }];
        let piano = LaneInput { name: "Piano".into(), track: Some("pn".into()), key: Some(0), info: Some(lane_model::InInfo { grand: true, ..Default::default() }),
            notes: vec![LaneNote { s: 0, e: 4 * TPQ, p: 76, vel: Some(90), ..Default::default() }, LaneNote { s: 0, e: 4 * TPQ, p: 40, vel: Some(50), ..Default::default() }],
            ..Default::default() };
        let mut staves = lane_model::build(&[piano], &measures, &lane_model::Opts::default());
        assert_eq!(staves.len(), 2);
        let opts = Opts { lanes: HashSet::from(["pn".to_string()]), spacing: 1.0, ..Default::default() };
        let l = layout(&mut staves, &measures, &opts, None);
        assert_eq!((l.lanes[0].is_some(), l.lanes[1].is_some()), (false, true));
        let (upper, lower) = (lane_bars(&l, 0), lane_bars(&l, 1));
        assert!(upper.len() == 1 && lower.len() == 1, "both hands' notes in the one lane");
        let top = l.staves[1].top + l.lanes[1].unwrap();
        assert!([upper[0], lower[0]].iter().all(|b| b.1 >= top && b.1 + b.2 <= top + LANE_H), "under the lower staff");
        assert!((upper[0].0 - lower[0].0).abs() >= 0.6 - 1e-9, "at one time: side by side, as a chord's");
    }

    /// bars of 2/4, 8ths (beamed by the quarter): (start in 8ths, pitch, its beam's flags); laid out with opts
    fn beamed(bars: usize, notes: &[(i64, i64, &str)], opts: &Opts) -> (Layout, Vec<Staff>, Vec<Measure>) {
        use crate::model::{self, Input, InNote};
        let measures: Vec<Measure> = (0..bars as i64).map(|i| Measure { start: i * 2 * TPQ, len: 2 * TPQ, num: 2, den: 4 }).collect();
        let notes = notes.iter().map(|&(at, p, look)| InNote { s: at * TPQ / 2, e: (at + 1) * TPQ / 2, p,
            look: (!look.is_empty()).then(|| look.to_string()), ..Default::default() }).collect();
        let mut staves = model::build(&[Input { name: "Flute".into(), key: Some(0), notes, ..Default::default() }], &measures, &model::Opts::default());
        let l = layout(&mut staves, &measures, opts, None);
        (l, staves, measures)
    }
    fn evr(mi: usize, ei: usize) -> EvRef { EvRef { mi, ei } }
    fn beam_marks(l: &Layout) -> Vec<&MarkRec> { l.marks.iter().filter(|m| m.kind == "beam").collect() }
    /// the primary beam of the beam marked m: the widest of its polys (its place among the prims)
    fn primary_at(l: &Layout, m: &MarkRec) -> usize {
        (0..l.prims.len()).filter(|&i| { let p = &l.prims[i]; p.k == K::Poly && p.pts[0] >= m.x1 - 1e-9 && p.pts[2] <= m.x2 + 1e-9 })
            .max_by(|&a, &b| { let w = |i: usize| l.prims[i].pts[2] - l.prims[i].pts[0]; w(a).total_cmp(&w(b)) }).unwrap()
    }
    fn primary<'a>(l: &'a Layout, m: &MarkRec) -> &'a Prim { &l.prims[primary_at(l, m)] }
    /// whether prim i is among bar mi's (0-based), drawn with it
    fn in_bar(l: &Layout, i: usize, mi: usize) -> bool { l.by_bar[mi].chunks(2).any(|r| i >= r[0] && i <= r[1]) }

    #[test]
    fn two_beams_joined_across_the_barline() {
        let notes = [(0, 72, ""), (1, 74, ""), (2, 76, ""), (3, 77, ""), (4, 79, "j"), (5, 77, ""), (6, 76, ""), (7, 74, "")];
        let (l, st, _) = beamed(2, &notes, &Opts::default());
        let (a, b) = (&st[0].measures[0].events, &st[0].measures[1].events);
        assert_eq!((a[2].beam_next, b[0].beam_prev), (b[0].beam_group, a[2].beam_group), "linked both ways");
        assert!(a[0].beam_next.is_none() && b[2].beam_prev.is_none() && a[0].beam_group != a[2].beam_group);
        let chain = st[0].beam_of(evr(1, 1));
        assert_eq!(chain, [evr(0, 2), evr(0, 3), evr(1, 0), evr(1, 1)]);
        assert_eq!(st[0].beam_of(evr(0, 2)), chain, "the same from either bar");
        assert!(chain.iter().all(|&r| st[0].ev(r).stem == st[0].ev(chain[0]).stem));
        // (three beams: one across the barline, drawn whole; its mark from its first chord to its last)
        let marks = beam_marks(&l);
        assert_eq!(marks.iter().map(|m| (m.tick, m.t2)).collect::<Vec<_>>(), [(Some(0.0), None), (Some(960.0), Some(2400.0)), (Some(2880.0), None)]);
        let p = primary(&l, marks[1]);
        let (x1, x2) = (st[0].ev(chain[0]).stem_x.unwrap(), st[0].ev(chain[3]).stem_x.unwrap());
        assert!((p.pts[0] - x1).abs() < 0.2 && (p.pts[2] - x2).abs() < 0.2 && x2 > l.measures[1].x, "from {x1} to {x2}: {:?}", p.pts);
        let i = primary_at(&l, marks[1]);
        assert!(l.long.contains(&i) || (in_bar(&l, i, 0) && p.pts[2] <= l.measures[0].x + l.measures[0].w + BAR_PAD), "drawn where either bar is");
    }

    #[test]
    fn a_note_beamed_on_into_the_next_bar() {
        // (the bar's last 8th broken from its group, joined to the next bar's first)
        let notes = [(0, 72, ""), (1, 74, ""), (2, 76, ""), (3, 77, "b"), (4, 79, "j"), (5, 77, ""), (6, 76, ""), (7, 74, "")];
        let (l, st, _) = beamed(2, &notes, &Opts::default());
        assert_eq!(st[0].beam_of(evr(1, 0)), [evr(0, 3), evr(1, 0), evr(1, 1)]);
        let a = &st[0].measures[0].events;
        assert!(a[2].beam_group.is_none() && a[2].beams == Some(1), "the one before it flagged");
        assert_eq!(beam_marks(&l).iter().map(|m| m.tick).collect::<Vec<_>>(), [Some(0.0), Some(1440.0), Some(2880.0)]);
        let flags: Vec<f64> = l.prims.iter().filter(|p| p.g == "flag8Up" || p.g == "flag8Down").map(|p| p.x).collect();
        assert!(flags.len() == 1 && (flags[0] - a[2].stem_x.unwrap()).abs() < 0.5, "its flag: {flags:?}");
    }

    #[test]
    fn one_way_for_the_stems_of_a_beam_across_the_barline() {
        // (low notes before the barline, high after: apart, up and down; beamed across, all one way)
        let low = [(2, 60, ""), (3, 62, "")];
        let high = [(4, 84, ""), (5, 86, "")];
        let (_, apart, _) = beamed(2, &[low, high].concat(), &Opts::default());
        let stems = |st: &[Staff]| (st[0].measures[0].events[1].stem, st[0].measures[1].events[0].stem);
        assert_eq!(stems(&apart), (Some("up"), Some("down")));
        let (_, joined, _) = beamed(2, &[&low[..], &[(4, 84, "j"), (5, 86, "")]].concat(), &Opts::default());
        let (a, b) = stems(&joined);
        assert_eq!(a, b);
        assert!(joined[0].beam_of(evr(1, 0)).len() == 4);
    }

    #[test]
    fn no_beam_across_the_barline_from_a_bar_ending_unbeamed() {
        use crate::model::{self, Input, InNote};
        // (8ths, then a quarter at the bar's end: nothing beamed there to join)
        let measures: Vec<Measure> = (0..2).map(|i| Measure { start: i * 2 * TPQ, len: 2 * TPQ, num: 2, den: 4 }).collect();
        let n = |s: i64, e: i64, look: Option<&str>| InNote { s, e, p: 72, look: look.map(str::to_string), ..Default::default() };
        let notes = vec![n(0, 480, None), n(480, 960, None), n(960, 1920, None), n(1920, 2400, Some("j")), n(2400, 2880, None)];
        let st = model::build(&[Input { name: "Flute".into(), key: Some(0), notes, ..Default::default() }], &measures, &model::Opts::default());
        assert!(st[0].measures[1].events[0].beam_prev.is_none() && st[0].measures[0].events.iter().all(|e| e.beam_next.is_none()));
        assert_eq!(st[0].beam_of(evr(1, 0)), [evr(1, 0), evr(1, 1)], "its own beam");
        // (an 8th, then rests to the bar's end: joined over them, as in a bar)
        let (_, st, _) = beamed(2, &[(0, 72, ""), (4, 79, "j"), (5, 77, "")], &Opts::default());
        assert_eq!(st[0].beam_of(evr(1, 0)), [evr(0, 0), evr(1, 0), evr(1, 1)]);
        // (no "j": the bars' beams their own)
        let (_, st, _) = beamed(2, &[(2, 72, ""), (3, 72, ""), (4, 79, ""), (5, 77, "")], &Opts::default());
        assert_eq!(st[0].beam_of(evr(1, 0)).len(), 2);
    }

    #[test]
    fn a_beam_across_a_page_lines_end_in_two_pieces() {
        let notes = [(0, 72, ""), (1, 74, ""), (2, 76, ""), (3, 77, "b"), (4, 79, "j"), (5, 77, ""), (6, 76, ""), (7, 74, "")];
        let opts = Opts { segments: Some(vec![(1, 1), (2, 2)]), ..Default::default() };
        let (l, st, _) = beamed(2, &notes, &opts);
        let marks = beam_marks(&l);
        assert_eq!(marks.iter().map(|m| (m.tick, m.t2)).collect::<Vec<_>>(), [(Some(0.0), None), (Some(1440.0), Some(1440.0)), (Some(1920.0), Some(2400.0)), (Some(2880.0), None)],
                   "the first line's piece its one chord, the next line's its two");
        let (end, start) = (primary(&l, marks[1]), primary(&l, marks[2]));
        let (b1, b2) = (&l.measures[0], &l.measures[1]);
        let stem = |r: EvRef| st[0].ev(r).stem_x.unwrap();
        assert!(end.pts[2] > stem(evr(0, 3)) + STEM + 0.5 && end.pts[2] <= b1.x + b1.w, "on to the line's end: {:?}", end.pts);
        assert!(start.pts[0] < stem(evr(1, 0)) - 0.5 && start.pts[0] >= b2.x, "from the line's start: {:?}", start.pts);
        assert!(in_bar(&l, primary_at(&l, marks[1]), 0) && in_bar(&l, primary_at(&l, marks[2]), 1), "each with its bar");
        // (one chord's piece: its ends its stem and the stub's, to be dragged)
        let a = marks[1].anchors.as_ref().unwrap();
        assert!(a[2] - a[0] > 0.5, "{a:?}");
        // (the stems one way across the line break too)
        assert_eq!(st[0].ev(evr(0, 3)).stem, st[0].ev(evr(1, 1)).stem);
    }

    #[test]
    fn a_beam_across_bars_8_and_9_drawn_whole_without_pages() {
        // (the bars drawn 8 at a time: those across which a beam goes, together)
        let notes = [(30, 72, ""), (31, 74, ""), (32, 76, "j"), (33, 77, "")];
        let (l, st, _) = beamed(9, &notes, &Opts::default());
        let marks = beam_marks(&l);
        assert_eq!(marks.iter().map(|m| (m.tick, m.t2)).collect::<Vec<_>>(), [(Some(30.0 * 480.0), Some(33.0 * 480.0))]);
        let p = primary(&l, marks[0]);
        let last = st[0].beam_of(evr(8, 0)).last().copied().unwrap();
        assert!((p.pts[2] - (st[0].ev(last).stem_x.unwrap() + STEM)).abs() < 1e-9, "no stub: {:?}", p.pts);
    }
}
