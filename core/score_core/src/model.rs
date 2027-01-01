//! The notation model: timed MIDI notes into bars of notated events (chords and rests with note
//! values, dots, ties, accidentals, stems, beam groups, tuplets, two voices, grace notes and the
//! markings the notation lanes carry). hosts/reaper/scripts/ScoreEditor/score/model.lua, built from scratch each
//! time (no staves kept between builds: what the Lua keeps, it hands out the same).

use std::collections::{HashMap, HashSet};

use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::drums::DrumMap;
use crate::codes::{self, Cc, Mark, Pin, Region};
use crate::theory::{self as t, Info, Trans, TPQ};
use crate::util::{idiv, imod, lua_sort, round, SmallMap};

// ---- inputs (as S.collect reads them, or as a test scenario gives them) ----

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Hash)]
pub struct NoteId {
    pub take: std::rc::Rc<str>,
    pub index: i64,
}

fn truthy(v: &Option<Value>) -> bool {
    !matches!(v, None | Some(Value::Null) | Some(Value::Bool(false)))
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct InNote {
    pub s: i64,
    pub e: i64,
    pub p: i64,
    pub sel: Option<bool>,
    pub id: Option<NoteId>,
    pub spell: Option<i64>,
    pub cross: Option<i64>,
    pub diff: Option<bool>,
    pub look: Option<String>,
    pub orn: Option<String>,
    pub orn_end: Option<i64>,
    pub voice: Option<i64>,
    /// the second of two notes of a pitch in its voice
    #[serde(default)]
    pub twin: bool,
    pub play_s: Option<i64>,
    pub play_e: Option<i64>,
    /// its MIDI note's velocity (the MIDI lane's)
    pub vel: Option<i64>,
    #[serde(default)]
    pub cuts: Vec<i64>,
    pub grace: Option<Value>,
}

/// a cue (cues.rs): another instrument's notes from t1 to t2, written small in a part, labelled with
/// that instrument's abbreviation
#[derive(Clone, Debug, Default, Deserialize)]
pub struct InCue {
    pub t1: i64,
    pub t2: i64,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub notes: Vec<InNote>,
}

/// CC lanes by number; voice 2's of their own
#[derive(Clone, Debug, Default)]
pub struct Lanes {
    pub by_cc: HashMap<i64, Vec<Cc>>,
    pub v2: Option<Box<Lanes>>,
}
impl Lanes {
    pub fn from_value(v: &Value) -> Lanes {
        let mut out = Lanes::default();
        if let Value::Object(m) = v {
            for (k, lane) in m {
                if k == "v2" {
                    out.v2 = Some(Box::new(Lanes::from_value(lane)));
                } else if let Ok(n) = k.parse::<i64>() {
                    let list: Vec<Cc> = serde_json::from_value(lane.clone()).unwrap_or_default();
                    out.by_cc.insert(n, list);
                }
            }
        }
        out
    }
    fn get(&self, cc: i64) -> Option<&[Cc]> { self.by_cc.get(&cc).map(|v| v.as_slice()) }
}

fn de_lanes<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Lanes, D::Error> {
    Ok(Lanes::from_value(&Value::deserialize(d)?))
}

/// a syllable of lyrics under the note at tick (F27): a hyphen after it, an extender after it, its verse
/// (from 2 on; 0: the first)
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Lyric {
    pub tick: i64,
    pub text: String,
    #[serde(default)]
    pub hyphen: bool,
    #[serde(default)]
    pub extend: bool,
    #[serde(default)]
    pub verse: i64,
}
impl Lyric {
    /// how many rows of lyrics are over its own
    pub fn row(&self) -> usize { (self.verse - 1).max(0) as usize }
}

/// an 8va (dir 1) / 8vb (-1), 15ma (2) / 15mb (-2) line from tick t1 to t2 (F29)
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Ottava {
    pub t1: i64,
    pub t2: i64,
    pub dir: i64,
}
fn ottava_at(list: &[Ottava], tick: i64) -> i64 {
    list.iter().find(|o| tick >= o.t1 && tick < o.t2).map_or(0, |o| o.dir)
}

#[derive(Clone, Debug, Deserialize)]
pub struct ClefChange {
    pub tick: i64,
    pub clef: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct InInfo {
    pub clef: Option<String>,
    #[serde(default)]
    pub shift: i64,
    #[serde(default)]
    pub grand: bool,
    pub octave_mark: Option<String>,
    pub perc: Option<i64>,
    pub upper_clef: Option<String>,
    pub lower_clef: Option<String>,
    pub clef_changes: Option<Vec<ClefChange>>,
    pub upper_changes: Option<Vec<ClefChange>>,
    pub lower_changes: Option<Vec<ClefChange>>,
    pub ottavas: Option<Vec<Ottava>>,
    pub upper_ottavas: Option<Vec<Ottava>>,
    pub lower_ottavas: Option<Vec<Ottava>>,
    pub lyrics: Option<Vec<Lyric>>,
    // (markings moved up or down by hand: L.mark_key -> spaces)
    pub mark_dy: Option<HashMap<String, f64>>,
    pub upper_mark_dy: Option<HashMap<String, f64>>,
    pub lower_mark_dy: Option<HashMap<String, f64>>,
}
impl From<Info> for InInfo {
    fn from(i: Info) -> Self {
        InInfo { clef: i.clef, shift: i.shift, grand: i.grand, octave_mark: i.octave_mark, perc: i.perc,
                 upper_clef: i.upper_clef, lower_clef: i.lower_clef, ..Default::default() }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Input {
    #[serde(default)]
    pub name: String,
    /// its abbreviation as set (Instrument setup), else none: the usual one (t::abbreviation)
    pub short: Option<String>,
    #[serde(default)]
    pub notes: Vec<InNote>,
    pub key: Option<i64>,
    pub minor: Option<bool>,
    pub transposition: Option<Trans>,
    pub info: Option<InInfo>,
    #[serde(default, deserialize_with = "de_lanes")]
    pub cc: Lanes,
    pub dyn_cc: Option<i64>,
    pub track: Option<String>,
    pub guid: Option<String>, // (its track's GUID: the staves' ids, S.staff_id)
    pub folder: Option<String>,
    pub group: Option<String>,
    pub perc_pitch: Option<i64>,
    /// a drum set's own drum map, as it's kept (drums.rs)
    pub drums: Option<String>,
    /// ...its MIDI profile's, under it
    pub kit: Option<String>,
    pub dynamics: Option<bool>,
    pub pedals: Option<bool>,
    pub dynamics_staff: Option<HashMap<i64, i64>>,
    pub hand_index: Option<i64>,
    #[serde(default)]
    pub custom_marks: Vec<CustomMark>,
    /// the hairpins written as text (cresc. / decresc.), by where they start (S.text_pins)
    #[serde(default)]
    pub pin_text: Vec<i64>,
    /// its cues (notation only: never its notes)
    #[serde(default)]
    pub cues: Vec<InCue>,
}
impl Input {
    /// a drum set's drum map: its own over its profile's kit
    pub fn drum_map(&self) -> DrumMap { DrumMap::parse(self.drums.as_deref().unwrap_or("")).with_kit(self.kit.as_deref().unwrap_or("")) }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Measure {
    pub start: i64,
    pub len: i64,
    pub num: i64,
    pub den: i64,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct KeyChange {
    pub bar: i64,
    pub fifths: i64,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Piece {
    pub take: String,
    pub index: i64,
    pub tick: i64,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Opts {
    #[serde(default)]
    pub grid: i64,
    pub keys: Option<Vec<KeyChange>>,
    pub piece: Option<Piece>,
    pub key: Option<i64>,
    pub minor: Option<bool>,
    #[serde(default)]
    pub written: bool,
    /// the cues written (a part shown)
    #[serde(default)]
    pub cues: bool,
    /// their notes' size, to a note's (none: layout::CUE_SCALE): the staff's rests kept clear of their stems
    #[serde(default)]
    pub cue_scale: Option<f64>,
}

// ---- the model ----

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuplet {
    pub s: i64,
    pub e: i64,
    pub num: i64,
    pub normal: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Note {
    pub pitch: i64,
    /// the second of two notes of a pitch in its voice (InNote's)
    pub twin: bool,
    pub step: i64,
    pub alter: i64,
    pub octave: i64,
    pub dn: i64,
    pub pos: i64,
    pub tie_end: bool,
    pub tie_start: bool,
    pub sel: Option<bool>,
    pub id: Option<NoteId>,
    pub diff: Option<bool>,
    pub play_s: Option<i64>,
    pub play_e: Option<i64>,
    /// its MIDI note's velocity; none on a tied note's later pieces (the MIDI lane's)
    pub vel: Option<i64>,
    pub acc: Option<&'static str>,
    pub courtesy: bool,
    pub head: Option<&'static str>,
    /// a drum a foot plays: its stem down; the sign over it (open, closed: its glyph)
    pub foot: bool,
    pub sign: Option<&'static str>,
    /// a drum's ghost note: in brackets
    pub ghost: bool,
    /// its head one with the other voice's note of its pitch (put_beside): the upper voice's (true), picked by a
    /// click on the head's top half; the lower's, its bottom half
    pub shared: Option<bool>,
    // (the layout's)
    pub dx: f64,
    pub acc_col: usize,
    pub acc_x: Option<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct Grace {
    pub pitch: i64,
    pub step: i64,
    pub alter: i64,
    pub octave: i64,
    pub dn: i64,
    pub pos: i64,
    pub acc: Option<&'static str>,
    pub id: Option<NoteId>,
    pub sel: Option<bool>,
    pub grace: Option<Value>,
    pub head: Option<&'static str>,
}

#[derive(Clone, Debug, Default)]
pub struct Event {
    pub chord: bool,
    pub t: i64,
    pub tick: i64,
    pub dur: i64,
    pub dots: i64,
    pub base: i64,
    pub tuplet: Option<Tuplet>,
    pub notes: Vec<Note>,
    pub whole_rest: bool,
    pub cross: Option<i64>,
    pub look: Option<String>,
    pub orn: Option<String>,
    pub orn_end: Option<i64>,
    pub artic: Option<Vec<String>>,
    /// its strokes: 1 to 3; 4 to 6: fingered, 1 to 3 between it and the next chord
    pub tremolo: Option<i64>,
    /// a fingered tremolo's first chord (1) or second (2): each written twice as long as it lasts; 0: neither
    pub fingered: u8,
    pub stem: Option<&'static str>,
    pub layout_stem: Option<&'static str>,
    pub beams: Option<i64>,
    pub beam_group: Option<i64>,
    /// a beam across the barline: the group of the next bar it goes on as (beam_next), of the bar before it
    /// comes from (beam_prev); its chords' stems one way across it (Staff::beam_of)
    pub beam_next: Option<i64>,
    pub beam_prev: Option<i64>,
    pub graces: Option<Vec<Grace>>,
    pub voice: Option<i64>,
    pub two_voices: bool,
    pub rest_pos: Option<i64>,
    pub clear_above: Option<i64>,
    pub clear_below: Option<i64>,
    pub xoff: Option<f64>,
    pub hidden: bool,
    /// a cue's note (or rest: hidden), drawn small; its first chord has its label
    pub cue: bool,
    pub cue_label: Option<String>,
    // (the layout's)
    pub head: &'static str,
    pub hw: f64,
    pub x: Option<f64>,
    pub top: Option<f64>,
    pub cross_top: Option<f64>,
    pub stem_x: Option<f64>,
    pub tip: Option<f64>,
    pub art_top: Option<f64>,
    pub art_bot: Option<f64>,
    pub beam_across: bool, // (its stem to a beam across the staves: layout::SlurFold's room)
    pub beam_mid: f64,     // (the beams' middle at its stem there)
}

#[derive(Clone, Debug, Default)]
pub struct Bar {
    pub events: Vec<Event>,
    pub key: i64,
    pub key_change: bool,
    pub clef: String,
    pub clef_change: bool,
    pub clefs: Vec<(i64, i64, String)>, // (t, tick, clef)
}

impl Event {
    /// the undotted value it's written as (a fingered tremolo's chords: the whole tremolo's)
    pub fn written_base(&self) -> i64 { if self.fingered > 0 { self.base * 2 } else { self.base } }
}

/// the chord a fingered tremolo from chord i of a bar goes to: the next one of its voice, just as long,
/// neither tied nor in a tuplet, an 8th to a half note each (none: no such chord)
pub fn fingered_to(events: &[Event], i: usize) -> Option<usize> {
    let (a, b) = (events.get(i)?, events.get(i + 1)?);
    let fits = |e: &Event| e.chord && e.tuplet.is_none() && !e.notes.iter().any(|n| n.tie_start || n.tie_end);
    (fits(a) && fits(b) && a.voice == b.voice && a.t + a.dur == b.t && (a.dur, a.base, a.dots) == (b.dur, b.base, b.dots)
        && (TPQ / 2..=2 * TPQ).contains(&a.base)).then_some(i + 1)
}

/// an event of a staff: (bar index, event index)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EvRef {
    pub mi: usize,
    pub ei: usize,
}

#[derive(Clone, Debug)]
pub struct Text {
    pub tick: i64,
    pub text: String,
    pub class: Option<String>,
    pub ev: EvRef,
    pub cc: i64,
    pub value: i64,
    pub voice: Option<i64>,
    pub custom_mark: Option<CustomMark>,
}

#[derive(Clone, Debug, Default, Deserialize, serde::Serialize)]
pub struct CustomMark {
    pub tick: i64,
    pub ppq: f64,
    pub pitch: i64,
    pub text: String,
    pub class: Option<String>,
    pub effect: Option<String>,
    pub effect_cc: Option<i64>,
    pub effect_value: Option<i64>,
    /// a staccato text: the tick its span ends at (its notes drawn without dots up to there)
    #[serde(default)]
    pub upto: Option<i64>,
    /// a staccato text: the ticks of the notes in its span with a dot written on them
    #[serde(default)]
    pub keep: Vec<i64>,
}

#[derive(Clone, Debug)]
pub struct Slur {
    pub first: EvRef,
    pub last: EvRef,
    pub long: bool,
    pub t1: i64,
    pub t2: Option<i64>,
}

#[derive(Clone, Debug, Default)]
pub struct Staff {
    /// which staff this is, as the core hands staves out again (0: none): a new one when it's built
    /// again, the layout's parts drawn from it taken again while it's the same (the Lua's table identity)
    pub version: u64,
    pub name: String,
    pub short: Option<String>,
    pub clef: String,
    pub key: i64,
    pub minor: Option<bool>,
    pub group: Option<String>,
    pub folder: Option<String>,
    pub octave_mark: Option<String>,
    pub track: Option<String>,
    pub part: i64,
    pub shift: i64,
    pub perc_pitch: Option<i64>,
    /// a drum set's drum map
    pub drums: DrumMap,
    pub clef_changes: Vec<ClefChange>,
    /// 8va / 8vb lines over it (F29)
    pub ottavas: Vec<Ottava>,
    /// lyrics under it (F27), and their first verse's row (spaces under the staff: the layout's)
    pub lyrics: Vec<Lyric>,
    pub lyric_row: Option<f64>,
    pub measures: Vec<Bar>,
    pub trans: Option<Trans>,
    pub texts: Vec<Text>,
    pub slurs: Vec<Slur>,
    pub dynamics: Vec<Mark>,
    pub hairpins: Vec<Pin>,
    pub dynamics2: Option<Vec<Mark>>,
    pub hairpins2: Option<Vec<Pin>>,
    pub pedals: Vec<Region>,
    pub brace: Option<i64>,
    pub grand_part: Option<i64>,
    // (the editor's: slurs reshaped and flipped by hand, by tick)
    pub slur_shapes: HashMap<i64, Vec<f64>>,
    pub slur_flips: HashMap<i64, bool>,
    /// its markings moved up or down by hand (layout::mark_key -> spaces)
    pub mark_dy: HashMap<String, f64>,
    /// its hairpins written as text, by where they start
    pub pin_text: HashSet<i64>,
    // (the layout's)
    pub text_row: f64,
    pub dyn_row: f64,
    pub dyn_up_row: f64,
    pub ped_row: Option<f64>,
    /// its cues' size, to a note's (layout::Opts's cue_scale)
    pub cue_scale: f64,
    /// a stem's beam or flag, how far from its notehead by default (spaces; layout::Opts's stem_len)
    pub stem_len: f64,
}

impl Staff {
    pub fn ev(&self, r: EvRef) -> &Event { &self.measures[r.mi].events[r.ei] }
    pub fn ev_mut(&mut self, r: EvRef) -> &mut Event { &mut self.measures[r.mi].events[r.ei] }
    /// the chords under event r's beam, in order, across the barlines it goes over (none: r isn't beamed)
    pub fn beam_of(&self, r: EvRef) -> Vec<EvRef> {
        let Some(mut g) = self.ev(r).beam_group else { return Vec::new() };
        let mut mi = r.mi;
        let link = |mi: usize, g: i64, next: bool| -> Option<i64> {
            self.measures[mi].events.iter().filter(|e| e.beam_group == Some(g)).find_map(|e| if next { e.beam_next } else { e.beam_prev })
        };
        // (a link only where both bars have it: a cue's bar may be without the next one's)
        let linked = |mi: usize, g: i64, h: i64| self.measures.get(mi + 1).is_some_and(|b| b.events.iter().any(|e| e.beam_group == Some(h) && e.beam_prev == Some(g)))
            && link(mi, g, true) == Some(h);
        while let Some(p) = link(mi, g, false).filter(|&p| mi > 0 && linked(mi - 1, p, g)) { mi -= 1; g = p }
        let mut out = Vec::new();
        loop {
            out.extend(self.measures[mi].events.iter().enumerate().filter(|(_, e)| e.chord && e.beam_group == Some(g)).map(|(ei, _)| EvRef { mi, ei }));
            match link(mi, g, true).filter(|&h| linked(mi, g, h)) { Some(h) => { mi += 1; g = h } None => break }
        }
        out
    }
    /// its name abbreviated (page mode, after the first page): as set, else the usual one
    pub fn short_name(&self) -> String { self.short.clone().unwrap_or_else(|| t::abbreviation(&self.name)) }
}

// ---- building ----

// (with the double-dotted values, as model.lua's: they were left out here, a double-dotted note
// drawn dotted and tied, 2026-12-13; no dotted 64th, it would need 128ths)
const VALUES: [(i64, i64); 17] = [
    (4 * TPQ, 0), (7 * TPQ / 2, 2), (3 * TPQ, 1), (2 * TPQ, 0), (7 * TPQ / 4, 2), (3 * TPQ / 2, 1), (TPQ, 0),
    (7 * TPQ / 8, 2), (3 * TPQ / 4, 1), (TPQ / 2, 0), (7 * TPQ / 16, 2), (3 * TPQ / 8, 1), (TPQ / 4, 0),
    (7 * TPQ / 32, 2), (3 * TPQ / 16, 1), (TPQ / 8, 0), (TPQ / 16, 0),
];
/// a length that is one value: its undotted base and its dots (none: it isn't one)
pub(crate) fn value_of(len: i64) -> Option<(i64, i64)> {
    VALUES.iter().find(|v| v.0 == len).map(|&(d, dots)| (base_duration(d, dots), dots))
}
/// the key a rest given a value by hand is kept under with its staff's markings moved by hand (marks_dy), its
/// length in ticks its number: where it starts, its voice
pub fn rest_value_key(tick: i64, voice: i64) -> String { format!("restv:{tick}:{voice}") }
/// ...read back: its tick and voice
pub(crate) fn rest_value_of(key: &str) -> Option<(i64, i64)> {
    let mut f = key.strip_prefix("restv:")?.split(':');
    let (t, v) = (f.next()?.parse().ok()?, f.next()?.parse().ok()?);
    f.next().is_none().then_some((t, v))
}
/// a voice's rests given a value by hand: where each starts and its length (ticks), in time order
fn rest_values(mark_dy: &HashMap<String, f64>, voice: i64) -> Vec<(i64, i64)> {
    if voice == 0 { return vec![] }
    let mut v: Vec<(i64, i64)> = mark_dy.iter()
        .filter_map(|(k, &len)| rest_value_of(k).filter(|r| r.1 == voice).map(|r| (r.0, round(len) as i64)))
        .filter(|r| r.1 > 0).collect();
    v.sort();
    v
}
/// a value's undotted base (model.lua's base_duration)
fn base_duration(d: i64, dots: i64) -> i64 {
    match dots { 1 => idiv(d * 2, 3), 2 => idiv(d * 4, 7), _ => d }
}

pub fn compound(num: i64, den: i64) -> bool { (den == 8 || den == 16) && imod(num, 3) == 0 }
pub fn beat_ticks(num: i64, den: i64) -> i64 {
    let unit = idiv(4 * TPQ, den);
    if compound(num, den) { unit * 3 } else { unit }
}

#[derive(Clone, Copy, Debug)]
struct PieceOut {
    t: i64,
    dur: i64,
    dots: i64,
    base: i64,
    tuplet: Option<Tuplet>,
}

/// a span at offset o of length len cut into notatable pieces that show the beat
// (sub: a beat's subdivision, its own grid inside it: compound time's 8th, so 6/8 is two beats of
// three, not 3/4: B50)
fn pieces(mut o: i64, mut len: i64, beat: i64, bar: i64, is_rest: bool, sub: Option<i64>) -> Vec<PieceOut> {
    let mut out = Vec::new();
    while len > 0 {
        // (a note that is one value: that value, wherever it starts, as it was entered: B49)
        let mut chosen = if is_rest { None } else { VALUES.iter().copied().find(|&(d, _)| d == len) };
        for &(d, dots) in if chosen.is_some() { &VALUES[..0] } else { &VALUES[..] } {
            let base = base_duration(d, dots);
            let mut ok = d <= len;
            if ok && d == 4 * TPQ { ok = o == 0 && bar == 4 * TPQ }
            if ok {
                let on_beat = imod(o, beat) == 0;
                if d >= beat {
                    ok = on_beat && (imod(o + d, beat) == 0
                        || ((dots == 1 && d * 2 == beat * 3) || (dots == 2 && d * 4 == beat * 7)) && !is_rest);
                    if ok && is_rest { ok = (dots == 0 && imod(o, d) == 0) || (dots == 1 && d == beat) }
                } else if is_rest {
                    ok = dots == 0 && imod(imod(o, beat), d) == 0 && o + d <= (idiv(o, beat) + 1) * beat;
                } else {
                    ok = imod(imod(o, beat), sub.map_or(base, |s| base.min(s))) == 0 && (on_beat || o + d <= (idiv(o, beat) + 1) * beat);
                }
            }
            if ok { chosen = Some((d, dots)); break }
        }
        let (d, dots) = chosen.unwrap_or((len, 0));
        out.push(PieceOut { t: o, dur: d, dots, base: base_duration(d, dots), tuplet: None });
        o += d;
        len -= d;
    }
    out
}

const AUTO_GRIDS: [i64; 7] = [TPQ, TPQ / 2, TPQ / 4, TPQ / 3, TPQ / 6, TPQ / 8, TPQ / 16];

pub fn snap_auto(t: i64, len: i64) -> i64 {
    for g in [TPQ as f64 / 5.0, TPQ as f64 / 7.0] {
        let r = (t as f64 / g + 0.5).floor() * g;
        if (t as f64 - r).abs() <= 1.0 { return round(r) as i64 }
    }
    for g in AUTO_GRIDS {
        let r = idiv(t + idiv(g, 2), g) * g;
        if (t - r).abs() <= idiv(g, 4).min(idiv(len, 4)) { return r }
    }
    let g = TPQ / 16;
    idiv(t + idiv(g, 2), g) * g
}

#[derive(Clone, Debug)]
struct QNote<'a> {
    s: i64,
    e: i64,
    p: i64,
    cuts: Vec<i64>,
    src: &'a InNote,
}

/// whether n ticks is a / m: exactly when that's a whole number of ticks, to a tick when it isn't (TPQ / 7's)
fn ticks_of(n: i64, a: i64, m: i64) -> bool { if a % m == 0 { n * m == a } else { (n * m - a).abs() <= m } }
/// a place a value can start at: a 64th's, or a tuplet's. (A tick off one that's a whole number of ticks is a
/// note as it was played: every beat is a septuplet's place too.)
fn on_a_value(t: i64) -> bool {
    [16, 12, 10, 14, 6, 5, 7].iter().any(|&k| ticks_of(t, (t as f64 * k as f64 / TPQ as f64).round() as i64 * TPQ, k))
}
/// a length that is one value: a value of VALUES, or one of a tuplet's (to a tick only where it isn't whole)
fn one_value(d: i64) -> bool {
    VALUES.iter().any(|&(v, _)| [(1, 1), (2, 3), (4, 6), (4, 5), (4, 7)].iter().any(|&(n, m)| ticks_of(d, v * n, m)))
}
/// a note's start, its ties (the cuts inside it, in order) and its end
fn bounds(n: &InNote) -> Vec<i64> {
    let mut b: Vec<i64> = n.cuts.iter().copied().filter(|&c| c > n.s && c < n.e).collect();
    b.sort();
    b.dedup();
    b.insert(0, n.s);
    b.push(n.e);
    b
}
/// whether each of a note's pieces, from tie to tie, is one value
fn pieces_are_values(b: &[i64]) -> bool { b.windows(2).all(|w| one_value(w[1] - w[0])) }
/// a note as it was entered (each of its pieces one value, from a place a value starts at): it stays as it is,
/// however it's engraved (a quarter a 16th off the beat; a quarter tied to a 16th, not a dotted quarter). The
/// grid (snap_auto) is for notes a little off those places, as they're played.
fn as_entered(n: &InNote, b: &[i64]) -> bool { n.e > n.s && on_a_value(n.s) && pieces_are_values(b) }

fn quantize<'a>(notes: &[&'a InNote], grid: i64, shift: i64) -> Vec<QNote<'a>> {
    let mut out: Vec<QNote> = notes.iter().map(|n| {
        if grid <= 0 {
            let b = bounds(n);
            // (as entered: as it is. Tied, its pieces values, a little off the grid (its ties go with its start):
            // its start onto the grid, the pieces with it as they are, none made another value)
            let d = if as_entered(n, &b) { Some(0) } else if b.len() > 2 && pieces_are_values(&b) { Some(snap_auto(n.s, n.e - n.s) - n.s) } else { None };
            if let (Some(d), [s, cuts @ .., e]) = (d, &b[..]) {
                return QNote { s: s + d, e: e + d, p: n.p + shift, cuts: cuts.iter().map(|c| c + d).collect(), src: n };
            }
        }
        let (s, mut e) = if grid > 0 {
            (idiv(n.s + idiv(grid, 2), grid) * grid, idiv(n.e + idiv(grid, 2), grid) * grid)
        } else {
            let len = (n.e - n.s).max(1);
            let s = snap_auto(n.s, len);
            // (a double-dotted value exactly: an 8th's, as entered, isn't a quarter played short)
            (s, if s == n.s && [7, 14, 28].iter().any(|&k| len * 16 == k * TPQ) { n.e } else { snap_auto(n.e, len) })
        };
        let step = if grid > 0 { grid } else { TPQ / 16 };
        if e <= s { e = s + step }
        let mut cuts = Vec::new();
        let len = (n.e - n.s).max(1);
        for &c in &n.cuts {
            let t = if grid > 0 { idiv(c + idiv(grid, 2), grid) * grid } else { snap_auto(c, len) };
            if t > s && t < e { cuts.push(t) }
        }
        QNote { s, e, p: n.p + shift, cuts, src: n }
    }).collect();
    lua_sort(&mut out, |a, b| if a.s != b.s { a.s < b.s } else { a.p < b.p });
    out
}

/// a voice's drums (in time order): those hit together as long as the longest of them, none past the next
/// hit (a drum isn't written tied on under the others)
fn to_next_hit(notes: &mut [QNote<'_>]) {
    let mut i = 0;
    while i < notes.len() {
        let j = i + notes[i..].iter().take_while(|n| n.s == notes[i].s).count();
        let end = notes[i..j].iter().map(|n| n.e).fold(i64::MIN, i64::max).min(notes.get(j).map_or(i64::MAX, |n| n.s));
        for n in &mut notes[i..j] { n.e = end; n.cuts.retain(|&c| c < end) }
        i = j;
    }
}

struct Seg {
    chord: bool,
    s: i64,
    e: i64,
    notes: Vec<usize>,
}

/// contiguous chord / rest segments covering [first, last) in one voice
fn segments(notes: &mut [QNote<'_>], first: i64, last: i64) -> Vec<Seg> {
    let mut by_pitch: HashMap<(i64, bool), Vec<usize>> = HashMap::new();
    for (i, n) in notes.iter().enumerate() { by_pitch.entry((n.p, n.src.twin)).or_default().push(i) }
    for l in by_pitch.values_mut() {
        lua_sort(l, |&a, &b| notes[a].s < notes[b].s);
        for k in 0..l.len().saturating_sub(1) {
            let (a, b) = (l[k], l[k + 1]);
            if notes[b].s > notes[a].s && notes[a].e > notes[b].s { notes[a].e = notes[b].s }
        }
    }
    let (mut list, mut bounds, mut seen) = (Vec::new(), Vec::new(), std::collections::HashSet::new());
    let mut bound = |t: i64, bounds: &mut Vec<i64>| {
        if t > first && t < last && seen.insert(t) { bounds.push(t) }
    };
    for (i, n) in notes.iter().enumerate() {
        if n.e > first && n.s < last {
            list.push(i);
            bound(n.s, &mut bounds);
            bound(n.e, &mut bounds);
            for &c in &n.cuts { bound(c, &mut bounds) }
        }
    }
    lua_sort(&mut list, |&a, &b| notes[a].s < notes[b].s);
    bounds.sort();
    bounds.insert(0, first);
    bounds.push(last);
    let (mut segs, mut active, mut nxt): (Vec<Seg>, Vec<usize>, usize) = (Vec::new(), Vec::new(), 0);
    for i in 0..bounds.len() - 1 {
        let (a, b) = (bounds[i], bounds[i + 1]);
        let mut still: Vec<usize> = active.iter().copied().filter(|&n| notes[n].e > a).collect();
        while nxt < list.len() && notes[list[nxt]].s <= a {
            if notes[list[nxt]].e > a { still.push(list[nxt]) }
            nxt += 1;
        }
        active = still;
        if active.is_empty() {
            match segs.last_mut() {
                Some(prev) if !prev.chord => prev.e = b,
                _ => segs.push(Seg { chord: false, s: a, e: b, notes: Vec::new() }),
            }
        } else {
            let mut here = active.clone();
            lua_sort(&mut here, |&x, &y| (notes[x].p, notes[x].src.twin) < (notes[y].p, notes[y].src.twin));
            segs.push(Seg { chord: true, s: a, e: b, notes: here });
        }
    }
    segs
}

/// a bar's tuplet spans from the note edges in it (offsets from its start)
pub fn tuplet_spans(bounds: &[i64], beat: i64, len: i64) -> Vec<Tuplet> {
    let mut spans = Vec::new();
    if (beat != TPQ && beat != 2 * TPQ) || bounds.is_empty() { return spans }   // (no edges inside: no tuplet)
    let inside = |a: i64, b: i64| -> Vec<i64> { bounds.iter().copied().filter(|&o| o > a && o < b).collect() };
    let on = |o: i64, a: i64, span: i64, n: i64| {
        let u = span as f64 / n as f64;
        let d = (o - a) as f64;
        (d - (d / u + 0.5).floor() * u).abs() <= 1.0
    };
    let holds = |ins: &[i64], a: i64, span: i64, n: i64| {
        let (mut ok, mut odd) = (!ins.is_empty(), false);
        for &o in ins {
            if !on(o, a, span, n) { ok = false }
            if imod(o - a, idiv(beat, 8)) != 0 { odd = true }
        }
        ok && odd
    };
    let mut b = 0;
    while b + beat <= len {
        let mut found = false;
        if b + 2 * beat <= len {
            let (ins, third) = (inside(b, b + 2 * beat), idiv(2 * beat, 3));
            let (mut ok, mut odd, mut middle) = (!ins.is_empty(), false, false);
            for &o in &ins {
                if imod(o - b, third) != 0 { ok = false }
                if imod(o - b, idiv(beat, 2)) != 0 { odd = true }
                if (o - b - beat).abs() <= 1 { middle = true }
            }
            if ok && odd {
                spans.push(Tuplet { s: b, e: b + 2 * beat, num: 3, normal: 2 });
                b += 2 * beat;
                found = true;
            } else if !middle {
                for n in [5, 7] {
                    if holds(&ins, b, 2 * beat, 2 * n) {
                        spans.push(Tuplet { s: b, e: b + 2 * beat, num: n, normal: 4 });
                        b += 2 * beat;
                        found = true;
                        break;
                    }
                }
            }
        }
        if !found {
            let ins = inside(b, b + beat);
            let (mut ok, mut odd, mut six) = (!ins.is_empty(), false, false);
            for &o in &ins {
                if imod(o - b, idiv(beat, 6)) != 0 { ok = false }
                if imod(o - b, idiv(beat, 8)) != 0 { odd = true }
                if imod(o - b, idiv(beat, 3)) != 0 { six = true }
            }
            if ok && odd {
                spans.push(Tuplet { s: b, e: b + beat, num: if six { 6 } else { 3 }, normal: if six { 4 } else { 2 } });
            } else {
                for n in [5, 7] {
                    if holds(&ins, b, beat, n) {
                        spans.push(Tuplet { s: b, e: b + beat, num: n, normal: 4 });
                        break;
                    }
                }
            }
            b += beat;
        }
    }
    spans
}

fn stem_dir(minpos: i64, maxpos: i64) -> &'static str {
    if (maxpos - 4) >= (4 - minpos) { "down" } else { "up" }
}

/// drums' stems in one voice: up, but for the feet's alone
fn drum_stem_dir(events: &[Event], idxs: &[usize]) -> &'static str {
    if idxs.iter().flat_map(|&i| &events[i].notes).all(|n| n.foot) { "down" } else { "up" }
}

/// the way a beam group's stems go (the last of its chords' flags that says one, else the layout's),
/// and the way the layout would put them: its chords, those across the barlines before it first
fn beam_dir(evs: &[&Event], voice_stem: Option<&'static str>, one_line: bool, drum: bool) -> (&'static str, &'static str) {
    let (mut lo, mut hi) = (i64::MAX, i64::MIN);
    for e in evs { lo = lo.min(e.notes[0].pos); hi = hi.max(e.notes[e.notes.len() - 1].pos) }
    let feet = || evs.iter().flat_map(|e| &e.notes).all(|n| n.foot);
    let layout_stem = voice_stem.unwrap_or(if one_line { "up" } else if drum { if feet() { "down" } else { "up" } } else { stem_dir(lo, hi) });
    let mut dir = layout_stem;
    for e in evs {
        let look = e.look.as_deref().unwrap_or("");
        if look.contains('u') { dir = "up" } else if look.contains('d') { dir = "down" }
    }
    (dir, layout_stem)
}

fn acc_name(alter: i64) -> &'static str {
    match alter { -2 => "doubleFlat", -1 => "flat", 0 => "natural", 1 => "sharp", _ => "doubleSharp" }
}

/// what one voice of a staff is built from
#[derive(Clone, Default)]
struct VoiceIn<'a> {
    name: String,
    short: Option<String>,
    notes: Vec<&'a InNote>,
    clef: String,
    key: i64,
    minor: Option<bool>,
    shift: i64,
    pedals: Option<bool>,
    dynamics: Option<bool>,
    clef_changes: Vec<ClefChange>,
    ottavas: Vec<Ottava>,
    lyrics: Vec<Lyric>,
    mark_dy: HashMap<String, f64>,
    track: Option<String>,
    part: i64,
    cc: Option<&'a Lanes>,
    dyn_cc: Option<i64>,
    dynamics_staff: Option<&'a HashMap<i64, i64>>,
    hand_index: Option<i64>,
    custom_marks: Option<&'a [CustomMark]>,
    pin_text: Option<&'a [i64]>,
    keys: Vec<KeyChange>,
    folder: Option<String>,
    group: Option<String>,
    perc_pitch: Option<i64>,
    drums: DrumMap,
    octave_mark: Option<String>,
    trans: Option<Trans>,
    voice_stem: Option<&'static str>,
    /// which of the staff's voices it is (1, 2), for the rests given a value by hand (0: none, a cue's)
    voice: i64,
    gid_base: i64,
    cues: &'a [InCue],
    cue_scale: f64,
}

#[derive(PartialEq, Clone, Copy)]
enum BeatKey {
    Tuplet(i64),
    Beat(i64),
}

struct Group {
    evs: Vec<usize>,
    beat: BeatKey,
    rest: bool,
    /// its first chord the bar's first, joined to the beam before the barline ("j")
    back: bool,
}

fn build_voice(input: &VoiceIn<'_>, measures: &[Measure], grid: i64, piece_sel: Option<&Piece>) -> Staff {
    let mut in_clef = input.clef.clone();
    let mut clef = t::clef(&in_clef);
    let first_tick = measures[0].start;
    let mut clef_changes: Vec<ClefChange> = Vec::new();
    if !clef.one_line {
        for c in &input.clef_changes {
            if c.tick <= first_tick {
                in_clef = c.clef.clone();
                clef = t::clef(&in_clef);
            } else if c.clef != clef_changes.last().map_or(in_clef.as_str(), |x| x.clef.as_str()) {
                clef_changes.push(c.clone());
            }
        }
    }
    fn clef_in<'b>(first: &'b str, changes: &'b [ClefChange], tick: i64) -> &'b str {
        let mut name = first;
        for c in changes { if c.tick <= tick { name = &c.clef } else { break } }
        name
    }
    let clef_at = |tick: i64| -> &str { clef_in(&in_clef, &clef_changes, tick) };
    let empty = Lanes::default();
    let lanes = input.cc.unwrap_or(&empty);
    let (plain, mut graces): (Vec<&InNote>, Vec<&InNote>) = input.notes.iter().copied().partition(|n| !truthy(&n.grace));
    let mut notes = quantize(&plain, grid, input.shift);
    if clef.drum { to_next_hit(&mut notes) }
    let first = measures[0].start;
    let last = measures[measures.len() - 1].start + measures[measures.len() - 1].len;
    let segs = segments(&mut notes, first, last);
    // the key in each bar
    let mut changes: HashMap<usize, i64> = HashMap::new();
    for kc in &input.keys {
        changes.insert((kc.bar + 1) as usize, t::move_key(kc.fifths, input.trans.as_ref().map_or(0, |t| t.fifths)));
    }
    let (mut cur, mut changed) = (input.key, false);
    let (mut keyof, mut minorof) = (vec![0; measures.len() + 1], vec![false; measures.len() + 1]);
    for mi in 1..=measures.len() {
        if let Some(&k) = changes.get(&mi) { cur = k; changed = true }
        keyof[mi] = if clef.one_line || clef.drum { 0 } else { cur };
        minorof[mi] = !changed && input.minor.unwrap_or(false);
    }
    let mut staff = Staff {
        name: input.name.clone(), short: input.short.clone(), clef: in_clef.clone(), key: keyof[1], minor: input.minor, group: input.group.clone(),
        folder: input.folder.clone(), octave_mark: input.octave_mark.clone(), track: input.track.clone(), part: input.part,
        shift: input.shift, perc_pitch: input.perc_pitch, drums: input.drums.clone(), clef_changes: clef_changes.clone(), trans: input.trans.clone(),
        ottavas: input.ottavas.clone(), lyrics: input.lyrics.clone(), mark_dy: input.mark_dy.clone(),
        pin_text: input.pin_text.map(|l| l.iter().copied().collect()).unwrap_or_default(), ..Default::default()
    };

    let mut si = 0usize;
    let mut prev_caution = SmallMap::default();
    let mut carry: Vec<EvRef> = Vec::new();   // (the chords beamed on at the end of the bar before, from as far back as they go)
    let mut tremolos = codes::Cursor::new(lanes.get(codes::CC_TREMOLO));
    let fixed = rest_values(&input.mark_dy, input.voice);
    let trem_tol = lane_tol(grid);
    for (mi0, m) in measures.iter().enumerate() {
        let mi = mi0 + 1;
        let (ms, me) = (m.start, m.start + m.len);
        let beat = beat_ticks(m.num, m.den);
        let mut events: Vec<Event> = Vec::with_capacity(8);
        let mut has_chord = false;
        while si < segs.len() && segs[si].e <= ms { si += 1 }
        let mut bounds = Vec::new();
        let mut k2 = si;
        while k2 < segs.len() && segs[k2].s < me {
            let sg = &segs[k2];
            if sg.s > ms { bounds.push(sg.s - ms) }
            if sg.e < me { bounds.push(sg.e - ms) }
            k2 += 1;
        }
        let spans = if grid > 0 { Vec::new() } else { tuplet_spans(&bounds, beat, m.len) };
        let cut = |o: i64, len: i64, is_rest: bool| -> Vec<PieceOut> {
            let (mut out, mut a, stop) = (Vec::new(), o, o + len);
            while a < stop {
                if let Some(sp) = spans.iter().find(|s| a >= s.s && a < s.e).copied() {
                    let b = stop.min(sp.e);
                    let w = idiv((sp.e - sp.s) * sp.num, sp.normal);
                    let unit = idiv(w, if sp.num == 6 { 3 } else { sp.num });
                    let q = idiv(unit, 8).max(1);
                    let written = |x: i64| -> i64 {
                        ((((x - sp.s) * sp.num) as f64 / sp.normal as f64 / q as f64 + 0.5).floor() as i64) * q
                    };
                    let wa = written(a);
                    for p in pieces(wa, written(b) - wa, unit, w, is_rest, None) {
                        let pt = sp.s + round((p.t * sp.normal) as f64 / sp.num as f64) as i64;
                        out.push(PieceOut { t: pt, tuplet: Some(sp), ..p });
                    }
                    a = b;
                } else {
                    let mut b = stop;
                    for s in &spans { if s.s > a && s.s < b { b = s.s } }
                    out.extend(pieces(a, b - a, beat, m.len, is_rest, if compound(m.num, m.den) { Some(idiv(beat, 3)) } else { None }));
                    a = b;
                }
            }
            out
        };
        // (a rest given a value by hand, where it fits in its rest and no tuplet: that value, the rest around it
        // cut as ever; one the whole bar long leaves the bar's rest)
        let mut own_rests = false;
        let rest_cut = |ps: i64, pe: i64, own: &mut bool| -> Vec<PieceOut> {
            let (mut out, mut a) = (Vec::new(), ps);
            for &(t, len) in fixed.iter().filter(|&&(t, len)| t >= ps && t + len <= pe && !(t == ms && len == m.len)) {
                let Some((base, dots)) = value_of(len).filter(|_| t >= a) else { continue };
                if spans.iter().any(|s| t - ms < s.e && t + len - ms > s.s) { continue }
                if t > a { out.extend(cut(a - ms, t - a, true)) }
                out.push(PieceOut { t: t - ms, dur: len, dots, base, tuplet: None });
                (a, *own) = (t + len, true);
            }
            if pe > a { out.extend(cut(a - ms, pe - a, true)) }
            out
        };
        let mut k = si;
        while k < segs.len() && segs[k].s < me {
            let seg = &segs[k];
            let (ps, pe) = (seg.s.max(ms), seg.e.min(me));
            if pe > ps {
                let parts = if seg.chord { cut(ps - ms, pe - ps, false) } else { rest_cut(ps, pe, &mut own_rests) };
                let np = parts.len();
                for (pi, p) in parts.into_iter().enumerate() {
                    let mut ev = Event { chord: seg.chord, t: p.t, tick: ms + p.t, dur: p.dur, dots: p.dots, base: p.base,
                                         tuplet: p.tuplet, ..Default::default() };
                    let ev_clef = t::clef(clef_at(ev.tick));
                    if seg.chord {
                        has_chord = true;
                        for &ni in &seg.notes {
                            let n = &notes[ni];
                            let tie_in = pi > 0 || n.s < ps;
                            let tie_out = pi + 1 < np || n.e > pe;
                            let (mut step, mut alter, mut octave) = (0, None, 0);
                            let (mut head, mut foot, mut sign, mut ghost) = (None, false, None, false);
                            if clef.drum {
                                let d = input.drums.at(n.p - input.shift);
                                let dn = ev_clef.bottom + d.pos;
                                step = imod(dn, 7);
                                alter = Some(0);
                                octave = (dn - step) / 7;
                                head = d.head;
                                foot = d.foot;
                                sign = d.sign.filter(|_| !tie_in);
                                ghost = n.src.spell == Some(crate::drums::GHOST) && !tie_in;
                            } else if clef.one_line {
                                if !ev.notes.is_empty() { continue }
                                step = 6; alter = Some(0); octave = 4;
                            } else if let Some(sp) = n.src.spell.filter(|s| (0..7).contains(s)) {
                                step = match &input.trans { Some(tr) => imod(sp + tr.steps, 7), None => sp };
                                if let Some((a, o)) = t::spell_as(n.p, step) { alter = Some(a); octave = o }
                            }
                            if alter.is_none() {
                                let (s, a, o) = t::spell(n.p, keyof[mi], minorof[mi]);
                                step = s; alter = Some(a); octave = o;
                            }
                            let alter = alter.unwrap();
                            if !clef.one_line && !clef.drum { octave -= ottava_at(&input.ottavas, n.s) }   // (under an 8va / 8vb line)
                            let dn = t::diatonic(step, octave);
                            let mut sel = n.src.sel;
                            if let (Some(true), Some(pc), Some(id)) = (sel, piece_sel, n.src.id.as_ref()) {
                                if *id.take == *pc.take && id.index == pc.index && !(pc.tick >= ev.tick && pc.tick < ev.tick + ev.dur) {
                                    sel = Some(false);
                                }
                            }
                            ev.notes.push(Note {
                                pitch: n.p, twin: n.src.twin, step, alter, octave, dn, pos: dn - ev_clef.bottom, tie_end: tie_in, tie_start: tie_out,
                                sel, id: n.src.id.clone(), diff: n.src.diff,
                                play_s: if !tie_in { n.src.play_s } else { None }, play_e: n.src.play_e,
                                vel: if !tie_in { n.src.vel } else { None }, head, foot, sign, ghost, ..Default::default()
                            });
                            if let Some(c) = n.src.cross { if c != 0 { ev.cross = Some(c) } }
                            if let Some(l) = &n.src.look { if !tie_in { ev.look = Some(ev.look.take().unwrap_or_default() + l) } }
                            if n.src.orn.is_some() && !tie_in { ev.orn = n.src.orn.clone(); ev.orn_end = n.src.orn_end }
                        }
                        lua_sort(&mut ev.notes, |a, b| (a.pos, a.twin) < (b.pos, b.twin));
                    }
                    events.push(ev);
                }
            }
            if seg.e <= me { k += 1 } else { break }
        }
        si = k;
        if !has_chord && !own_rests {
            events = vec![Event { chord: false, t: 0, dur: m.len, dots: 0, base: m.len, whole_rest: true, ..Default::default() }];
        }
        // accidentals
        let alters = t::key_alters(keyof[mi]);
        let mut state = SmallMap::default();
        let mut caution = std::mem::take(&mut prev_caution);
        for ev in events.iter_mut().filter(|e| e.chord) {
            for n in ev.notes.iter_mut() {
                let ka = alters[n.step as usize];
                if n.tie_end {
                    if !state.contains_key(&n.dn) && n.alter != ka { caution.insert(n.dn, n.alter); }
                } else if !clef.drum {
                    let current = *state.get(&n.dn).unwrap_or(&ka);
                    if n.alter != current {
                        n.acc = Some(acc_name(n.alter));
                        state.insert(n.dn, n.alter);
                    } else if !state.contains_key(&n.dn) && caution.get(&n.dn).map_or(false, |&c| c != n.alter) {
                        n.acc = Some(acc_name(n.alter));
                        n.courtesy = true;
                        state.insert(n.dn, n.alter);
                    }
                }
            }
        }
        prev_caution = SmallMap::default();
        for &(dn, a) in &state.0 {
            if a != alters[imod(dn, 7) as usize] { prev_caution.insert(dn, a); }
        }
        // stems and beams (a group's first chord the bar's first, "j": joined to the beam open at the end
        // of the bar before, `carry`, across the barline; the stems one way under the whole beam)
        let mut gid = 0;
        let mut group: Option<Group> = None;
        let voice_stem = input.voice_stem;
        let one_line = clef.one_line;
        let gid_base = input.gid_base;
        let close = |group: &mut Option<Group>, events: &mut Vec<Event>, gid: &mut i64, bars: &mut [Bar], carry: &[EvRef]| {
            let Some(g) = group.take() else { return };
            let back = g.back && !carry.is_empty();
            if g.evs.len() < 2 && !back { return }
            *gid += 1;
            let id = *gid + gid_base;
            let (dir, layout_stem) = {
                let chain: Vec<&Event> = carry.iter().filter(|_| back).map(|r| &bars[r.mi].events[r.ei]).chain(g.evs.iter().map(|&e| &events[e])).collect();
                beam_dir(&chain, voice_stem, one_line, clef.drum)
            };
            for &e in &g.evs {
                events[e].beam_group = Some(id);
                events[e].stem = Some(dir);
                events[e].layout_stem = Some(layout_stem);
            }
            if !back { return }
            // (the bar before's chords of it: a group of their own there, even one chord, beamed on into this one)
            let last = carry[carry.len() - 1].mi;
            let own = carry.iter().filter(|r| r.mi == last).find_map(|r| bars[last].events[r.ei].beam_group);
            let prev = own.unwrap_or_else(|| bars[last].events.iter().filter_map(|e| e.beam_group).max().unwrap_or(gid_base) + 1);
            for r in carry {
                let ev = &mut bars[r.mi].events[r.ei];
                ev.stem = Some(dir);
                ev.layout_stem = Some(layout_stem);
                if r.mi == last { ev.beam_group = Some(prev); ev.beam_next = Some(id) }
            }
            for &e in &g.evs { events[e].beam_prev = Some(prev) }
        };
        let strokes: Vec<i64> = events.iter().map(|e| if e.chord { tremolos.at(e.tick, trem_tol) } else { 0 }).collect();
        let mut seen = false;   // (a chord before this one in the bar)
        for i in 0..events.len() {
            let first = !seen;
            if events[i].chord { seen = true }
            // a fingered tremolo: its two chords beamed together by its strokes
            if events[i].fingered > 0 { continue }
            if let Some(j) = fingered_to(&events, i).filter(|&j| (4..=6).contains(&strokes[i]) && !(1..=3).contains(&strokes[j])) {
                close(&mut group, &mut events, &mut gid, &mut staff.measures, &carry);
                group = Some(Group { evs: vec![i, j], beat: BeatKey::Beat(-1), rest: false, back: false });
                close(&mut group, &mut events, &mut gid, &mut staff.measures, &carry);
                for (e, part) in [(i, 1), (j, 2)] {
                    let ev = &mut events[e];
                    ev.fingered = part;
                    ev.beams = Some(strokes[i] - 3);
                    if ev.written_base() >= 4 * TPQ { ev.stem = None; ev.layout_stem = None }
                }
                continue
            }
            if events[i].chord {
                let look = events[i].look.clone().unwrap_or_default();
                let default_stem = if one_line { "up" } else if clef.drum {
                    drum_stem_dir(&events, &[i])
                } else {
                    stem_dir(events[i].notes[0].pos, events[i].notes[events[i].notes.len() - 1].pos)
                };
                let ev = &mut events[i];
                ev.stem = if ev.base < 4 * TPQ {
                    Some(voice_stem.unwrap_or(default_stem))
                } else { None };
                ev.layout_stem = ev.stem;
                if ev.stem.is_some() && look.contains('u') { ev.stem = Some("up") } else if ev.stem.is_some() && look.contains('d') { ev.stem = Some("down") }
                ev.beams = Some(0);
                if ev.base <= TPQ / 2 {
                    ev.beams = Some(match ev.base { 480 => 1, 240 => 2, 120 => 3, 60 => 4, _ => 4 });
                    let b = match ev.tuplet { Some(tp) => BeatKey::Tuplet(tp.s), None => BeatKey::Beat(idiv(ev.t, beat)) };
                    if look.contains('n') {
                        close(&mut group, &mut events, &mut gid, &mut staff.measures, &carry);
                    } else if group.is_some() && look.contains('j') {
                        let g = group.as_mut().unwrap();
                        g.evs.push(i);
                        g.beat = b;
                    } else if group.as_ref().map_or(false, |g| g.beat == b && !look.contains('b') && !g.rest) {
                        group.as_mut().unwrap().evs.push(i);
                    } else {
                        close(&mut group, &mut events, &mut gid, &mut staff.measures, &carry);
                        group = Some(Group { evs: vec![i], beat: b, rest: false, back: first && look.contains('j') });
                    }
                    if let Some(g) = group.as_mut() { g.rest = false }
                } else {
                    close(&mut group, &mut events, &mut gid, &mut staff.measures, &carry);
                }
            } else if let Some(g) = group.as_mut() {
                g.rest = true;
            }
        }
        // (the group open at the bar's end: beamed on into the next bar if its first chord is joined to it)
        let open: Vec<usize> = group.as_ref().map_or(Vec::new(), |g| g.evs.clone());
        let chained = group.as_ref().is_some_and(|g| g.back) && !carry.is_empty();
        close(&mut group, &mut events, &mut gid, &mut staff.measures, &carry);
        if !chained { carry.clear() }
        if open.is_empty() { carry.clear() }
        let here = staff.measures.len();
        carry.extend(open.into_iter().map(|ei| EvRef { mi: here, ei }));
        // the clef at the bar's start, the changes inside it
        let bar_clef = clef_at(ms).to_string();
        let inside: Vec<(i64, i64, String)> = clef_changes.iter().filter(|c| c.tick > ms && c.tick < me)
            .map(|c| (c.tick - ms, c.tick, c.clef.clone())).collect();
        staff.measures.push(Bar {
            events, key: keyof[mi], key_change: mi > 1 && keyof[mi] != keyof[mi - 1],
            clef_change: mi > 1 && bar_clef != clef_at(ms - 1), clef: bar_clef, clefs: inside,
        });
    }
    // grace notes: on the first chord at or after each (within a half note)
    if !graces.is_empty() && !clef.one_line {
        lua_sort(&mut graces, |a, b| a.s < b.s);
        for g in &graces {
            let mut target: Option<EvRef> = None;
            'bars: for (mi, mm) in staff.measures.iter().enumerate() {
                for (ei, ev) in mm.events.iter().enumerate() {
                    if ev.chord && ev.tick >= g.s - 1 && ev.tick - g.s <= 2 * TPQ { target = Some(EvRef { mi, ei }); break 'bars }
                }
            }
            if let Some(r) = target {
                let p = g.p + input.shift;
                let tick = staff.ev(r).tick;
                let gclef = t::clef(clef_at(tick));
                let drum = clef.drum.then(|| input.drums.at(g.p));
                let (step, alter, octave) = match drum {
                    Some(d) => { let dn = gclef.bottom + d.pos; (imod(dn, 7), 0, idiv(dn, 7)) }
                    None => {
                        let (step, alter, octave) = t::spell(p, keyof[r.mi + 1], minorof[r.mi + 1]);
                        (step, alter, octave - ottava_at(&input.ottavas, g.s))
                    }
                };
                let dn = t::diatonic(step, octave);
                let acc = if alter != t::key_alters(keyof[r.mi + 1])[step as usize] { Some(acc_name(alter)) } else { None };
                staff.ev_mut(r).graces.get_or_insert_with(Vec::new).push(Grace {
                    pitch: p, step, alter, octave, dn, pos: dn - gclef.bottom, acc, id: g.id.clone(), sel: g.sel, grace: g.grace.clone(), head: drum.and_then(|d| d.head),
                });
            }
        }
    }
    attach_notation(&mut staff, lanes, input.dyn_cc, input.dynamics != Some(false), grid,
                    input.dynamics_staff, input.hand_index, input.custom_marks);
    staff.pedals = if input.pedals != Some(false) { codes::pedal_regions(lanes.get(codes::CC_PEDAL)) } else { Vec::new() };
    staff
}

/// a staff, with a second voice when some of its notes are in voice 2, and its cues
fn build_staff(input: VoiceIn<'_>, measures: &[Measure], grid: i64, piece_sel: Option<&Piece>) -> Staff {
    let cues = input.cues;
    let mut staff = build_voices(VoiceIn { cues: &[], ..input.clone() }, measures, grid, piece_sel);
    for (k, cue) in cues.iter().enumerate() { add_cue(&mut staff, &input, cue, k, measures, grid) }
    staff
}

/// the lowest (above: highest) place of the chords of `others` that sound with ev
fn clear_of(ev: &Event, others: &[Event], above: bool) -> Option<i64> {
    let span = |ev: &Event| (ev.t, ev.t + ev.dur.max(1));
    let (mut a, mut b) = span(ev);
    if ev.whole_rest { a = i64::MIN; b = i64::MAX }
    others.iter().filter(|o| o.chord && { let (c, d) = span(o); c < b && a < d })
        .map(|o| if above { o.notes[o.notes.len() - 1].pos } else { o.notes[0].pos })
        .reduce(|l, p| if above { l.max(p) } else { l.min(p) })
}

/// a chord of the lower voice and the upper's that sounds with it. Meeting on one pitch they can write as one
/// notehead (one_head): those two notes share it. Else, with its highest note a step or less under the upper's
/// lowest (or over it), one goes to the right of the other: the lower one (its stem down then by the other's up);
/// the upper one where only it is dotted, its dot clear of the other's head
fn put_beside(upper: &mut [Event], lower: &mut Event) {
    let k = lower.notes.len() - 1;
    for u in upper.iter_mut().filter(|u| u.chord && u.t == lower.t) {
        let (a, b) = (u.notes[0].pos, lower.notes[k].pos);
        if a == b && one_head(u, lower) {
            u.notes[0].shared = Some(true);
            lower.notes[k].shared = Some(false);
        } else if a - b <= 1 {
            if u.dots > 0 && lower.dots == 0 { u.xoff = Some(1.3) } else { lower.xoff = Some(1.3) }
        }
    }
}

/// the upper voice's lowest note and the lower's highest, one pitch, written as one notehead with a stem each
/// way: their stems opposite, their heads alike (a half note's and a quarter's aren't: one would read as the
/// other; nor two drums'), their dots too (one dotted, one not: whose is the dot?), and neither head put on its
/// stem's other side (by a note a step from it in its own chord)
fn one_head(upper: &Event, lower: &Event) -> bool {
    let k = lower.notes.len() - 1;
    let (a, b) = (&upper.notes[0], &lower.notes[k]);
    let moved = |ev: &Event, k: usize| { let mut ev = ev.clone(); crate::layout::displace(&mut ev, 1.0); ev.notes[k].dx != 0.0 };
    let head = |ev: &Event| crate::layout::head_glyph(ev.written_base());
    matches!((upper.stem, lower.stem), (Some(x), Some(y)) if x != y)
        && a.pitch == b.pitch && a.head == b.head && head(upper) == head(lower) && upper.dots == lower.dots
        && !moved(upper, 0) && !moved(lower, k)
}

/// a cue put on the staff: its notes a voice of their own, stems up (two when the cued notes are: the lower
/// one's stems down), in the bars of its span where it has some (and the staff one voice), the staff's own
/// rests there below them and its stems down; its rests not drawn. Where the staff has notes of its own, only
/// the cue's upper voice.
fn add_cue(staff: &mut Staff, input: &VoiceIn<'_>, cue: &InCue, k: usize, measures: &[Measure], grid: i64) {
    if cue.notes.is_empty() { return }
    let (low, high): (Vec<&InNote>, Vec<&InNote>) = cue.notes.iter().partition(|n| n.voice == Some(2));
    let voice = |notes: Vec<&InNote>, stem: &'static str, base: i64| {
        build_voice(&VoiceIn { notes, voice_stem: Some(stem), gid_base: base, cc: None, pedals: Some(false), dynamics: Some(false),
                               custom_marks: None, pin_text: None, lyrics: Vec::new(), cues: &[], ..input.clone() }, measures, grid, None)
    };
    let base = 20000 + 1000 * k as i64;
    // (one voice: stems up, whichever it is)
    let (upper, lower) = match (high.is_empty(), low.is_empty()) {
        (true, true) => return,
        (false, true) => (voice(high, "up", base), None),
        (true, false) => (voice(low, "up", base), None),
        (false, false) => (voice(high, "up", base), Some(voice(low, "down", base + 500))),
    };
    let stem = (7.0 * input.cue_scale).ceil() as i64;      // (a small stem, in staff steps)
    let mut label = Some(cue.label.clone()).filter(|l| !l.is_empty());
    for (mi, om) in upper.measures.iter().enumerate() {
        let m = &measures[mi];
        if m.start + m.len <= cue.t1 || m.start >= cue.t2 { continue }
        let mm = &mut staff.measures[mi];
        if mm.events.iter().any(|e| e.voice == Some(2) || e.cue) { continue }
        let own = mm.events.iter().any(|e| e.chord);
        let ol = lower.as_ref().map(|l| &l.measures[mi]).filter(|l| !own && l.events.iter().any(|e| e.chord));
        if !om.events.iter().any(|e| e.chord) && ol.is_none() { continue }
        for i in 0..mm.events.len() {
            if mm.events[i].chord {
                let ev = &mut mm.events[i];
                if ev.stem.is_some() { ev.stem = Some("down") }
            } else {
                let mut c = clear_of(&mm.events[i], &om.events, false);
                if let Some(l) = ol.and_then(|ol| clear_of(&mm.events[i], &ol.events, false)) { c = Some(c.map_or(l - stem, |c| c.min(l - stem))) }
                let ev = &mut mm.events[i];
                ev.rest_pos = Some(0);
                ev.clear_below = c;
            }
            mm.events[i].two_voices = true;
        }
        let mut evs: Vec<Event> = om.events.iter().map(|e| { let mut e = e.clone(); e.voice = Some(3); e }).collect();
        if let Some(ol) = ol {
            let upper = evs.len();
            for e0 in &ol.events {
                let mut e = e0.clone();
                e.voice = Some(4);
                if e.chord { put_beside(&mut evs[..upper], &mut e) }
                evs.push(e);
            }
        }
        // (the label over the cue's first struck chord)
        let first = evs.iter().enumerate().filter(|(_, e)| e.chord && e.notes.iter().any(|n| !n.tie_end)).min_by_key(|(i, e)| (e.t, *i)).map(|(i, _)| i);
        for (i, mut ev) in evs.into_iter().enumerate() {
            ev.cue = true;
            ev.two_voices = true;
            if !ev.chord { ev.hidden = true } else if Some(i) == first { ev.cue_label = label.take() }
            mm.events.push(ev);
        }
    }
}

/// a staff, with a second voice when some of its notes are in voice 2, or of its rests (entered there, given a
/// value: a voice 2 of rests alone in a bar with none of its notes)
fn build_voices(input: VoiceIn<'_>, measures: &[Measure], grid: i64, piece_sel: Option<&Piece>) -> Staff {
    let (v2, v1): (Vec<&InNote>, Vec<&InNote>) = input.notes.iter().copied().partition(|n| n.voice == Some(2) && !truthy(&n.grace));
    let rests2 = rest_values(&input.mark_dy, 2);
    if v2.is_empty() && rests2.is_empty() { return build_voice(&VoiceIn { voice: 1, ..input }, measures, grid, piece_sel) }
    let mut staff = build_voice(&VoiceIn { notes: v1, voice_stem: Some("up"), voice: 1, ..input.clone() }, measures, grid, piece_sel);
    let v2_cc = input.cc.and_then(|c| c.v2.as_deref());
    let other = build_voice(&VoiceIn { notes: v2, voice_stem: Some("down"), voice: 2, gid_base: 10000, cc: v2_cc, pedals: Some(false), ..input.clone() },
                            measures, grid, piece_sel);
    let base_len: Vec<usize> = staff.measures.iter().map(|m| m.events.len()).collect();
    for tx in &other.texts {
        let mut tx = tx.clone();
        tx.voice = Some(2);
        tx.ev = EvRef { mi: tx.ev.mi, ei: base_len[tx.ev.mi] + tx.ev.ei };
        staff.texts.push(tx);
    }
    lua_sort(&mut staff.texts, |a, b| a.tick < b.tick);
    if !other.dynamics.is_empty() || !other.hairpins.is_empty() {
        staff.dynamics2 = Some(other.dynamics.clone());
        staff.hairpins2 = Some(other.hairpins.clone());
    }
    let span = |ev: &Event| (ev.t, ev.t + ev.dur.max(1));
    let clear = |ev: &Event, others: &[Event], above: bool| -> Option<i64> {
        let (mut a, mut b) = span(ev);
        if ev.whole_rest { a = i64::MIN; b = i64::MAX }
        let mut lim: Option<i64> = None;
        for o in others.iter().filter(|o| o.chord) {
            let (c, d) = span(o);
            if c < b && a < d {
                let p = if above { o.notes[o.notes.len() - 1].pos } else { o.notes[0].pos };
                lim = Some(match lim { Some(l) => if above { l.max(p) } else { l.min(p) }, None => p });
            }
        }
        lim
    };
    for (mi, om) in other.measures.iter().enumerate() {
        let m = &measures[mi];
        let rested = rests2.iter().any(|&(t, _)| t >= m.start && t < m.start + m.len);
        if !rested && !om.events.iter().any(|e| e.chord) { continue }
        let mm = &mut staff.measures[mi];
        for i in 0..mm.events.len() {
            if !mm.events[i].chord {
                let c = clear(&mm.events[i], &om.events, true);
                let ev = &mut mm.events[i];
                ev.rest_pos = Some(8);
                ev.clear_above = c;
            }
            mm.events[i].two_voices = true;
        }
        for ev0 in &om.events {
            let mut ev = ev0.clone();
            ev.voice = Some(2);
            ev.two_voices = true;
            if !ev.chord {
                ev.rest_pos = Some(0);
                ev.clear_below = clear(&ev, &mm.events, false);
            } else {
                put_beside(&mut mm.events, &mut ev);
            }
            mm.events.push(ev);
        }
    }
    staff
}

/// how far after a note a lane's switch still is its own (ticks)
fn lane_tol(grid: i64) -> i64 { if grid > 0 { idiv(grid, 2).max(1) } else { TPQ / 16 } }

/// notation the lanes carry: articulations, technique texts, slurs, dynamics
fn attach_notation(
    staff: &mut Staff,
    cc: &Lanes,
    dyn_cc: Option<i64>,
    with_dynamics: bool,
    grid: i64,
    dynamics_staff: Option<&HashMap<i64, i64>>,
    hand_index: Option<i64>,
    custom_marks: Option<&[CustomMark]>,
) {
    let tol = lane_tol(grid);
    let mut chords: Vec<EvRef> = Vec::new();
    for (mi, m) in staff.measures.iter().enumerate() {
        for (ei, ev) in m.events.iter().enumerate() { if ev.chord { chords.push(EvRef { mi, ei }) } }
    }
    staff.texts = Vec::new();
    let mut lanes: HashMap<i64, codes::Cursor> = HashMap::new();
    for c in [15, 24, 25, 18, 16, 20, 111, codes::CC_TREMOLO, codes::CC_RING] { lanes.insert(c, codes::Cursor::new(cc.get(c))); }
    let mut prev: HashMap<i64, i64> = [(18, 0), (16, 0), (20, 0), (111, 0), (codes::CC_RING, 0)].into_iter().collect();
    let mut state_of: HashMap<EvRef, [i64; 3]> = HashMap::new();   // (each struck chord's CC15, 24 and 25: the articulation texts)
    for &r in &chords {
        let struck = staff.ev(r).notes.iter().any(|n| !n.tie_end);
        if !struck { continue }
        let tick = staff.ev(r).tick;
        let mut st = |c: i64| lanes.get_mut(&c).unwrap().at(tick, tol);
        let (len, ten, acc) = (st(15), st(24), st(25));
        state_of.insert(r, [len, ten, acc]);
        let trem = st(codes::CC_TREMOLO);
        let mut texts = Vec::new();
        for c in [18, 16, 20, 111, codes::CC_RING] {
            let v = st(c);
            // (a technique written again on purpose: shown though it doesn't change, model.lua's repeated_at)
            let repeated = cc.get(c).unwrap_or(&[]).iter().any(|p| p.repeated && (p.t - tick).abs() <= tol);
            if let Some(text) = codes::technique_text(c, prev[&c], v, repeated) {
                texts.push(Text { tick, text: text.into(), class: None, ev: r, cc: c, value: v, voice: None, custom_mark: None });
            }
            prev.insert(c, v);
        }
        let ev = staff.ev_mut(r);
        ev.artic = Some(codes::articulations(len, ten, acc));
        ev.tremolo = if (1..=6).contains(&trem) && ev.fingered != 2 { Some(trem) } else { None };
        staff.texts.extend(texts);
    }
    staff.slurs = Vec::new();
    for rg in codes::legato_regions(cc.get(codes::CC_LEGATO)) {
        let inside: Vec<EvRef> = chords.iter().copied().filter(|&r| {
            let tk = staff.ev(r).tick;
            tk >= rg.t1 - tol && rg.t2.map_or(true, |t2| tk < t2)
        }).collect();
        if inside.len() >= 2 {
            let (first, last) = (inside[0], inside[inside.len() - 1]);
            let long = inside.len() > 48 || (staff.ev(last).tick - staff.ev(first).tick) > 8 * 4 * TPQ;
            staff.slurs.push(Slur { first, last, long, t1: rg.t1, t2: rg.t2 });
        }
    }
    staff.dynamics = Vec::new();
    staff.hairpins = Vec::new();
    if with_dynamics {
        if let Some(lane) = dyn_cc.and_then(|d| cc.get(d)) {
            let (m, p) = codes::dynamics(lane, TPQ);
            staff.dynamics = m;
            staff.hairpins = p;
            if let Some(hand) = hand_index {
                let belongs = |tick: i64| dynamics_staff.and_then(|owners| owners.get(&tick)).map_or(hand == 1, |owner| *owner == hand);
                staff.dynamics.retain(|m| belongs(m.t));
                staff.hairpins.retain(|p| belongs(p.t1));
            }
        }
    }
    for custom in custom_marks.unwrap_or_default() {
        let target_pitch = custom.pitch + staff.shift;
        let event = chords.iter().copied().find(|&r| {
            (staff.ev(r).tick - custom.tick).abs() <= tol
                && staff.ev(r).notes.iter().any(|n| n.pitch == target_pitch)
        });
        if let Some(ev) = event {
            if custom.effect.as_deref() == Some("sfz") {
                if let Some(artic) = &mut staff.ev_mut(ev).artic {
                    artic.retain(|name| name != "accent");
                }
            }
            // an articulation's text: the notes it makes staccato (accented...) are drawn without the
            // sign, from its note to where it ends (upto, see input.rs), but one written by hand (keep)
            let sets = match custom.effect.as_deref().unwrap_or("") {
                "staccato" => Some((0, 3)), "staccatissimo" => Some((0, 4)), "tenuto" => Some((1, 1)),
                "accent" => Some((2, 8)), "marcato" => Some((2, 9)), _ => None,
            };
            if let (Some(upto), Some((lane, value)), Some(name)) = (custom.upto, sets, custom.effect.as_deref()) {
                for &r in &chords {
                    let tick = staff.ev(r).tick;
                    if tick >= custom.tick - tol && tick < upto - tol && state_of.get(&r).is_some_and(|s| s[lane] == value)
                        && !custom.keep.iter().any(|&t| (t - tick).abs() <= tol) {
                        if let Some(artic) = &mut staff.ev_mut(r).artic { artic.retain(|a| a != name); }
                    }
                }
            }
            if let (Some(cc), Some(value)) = (custom.effect_cc, custom.effect_value) {
                let replace_state_text = custom.effect.as_deref().map_or(false, |effect| {
                    matches!(
                        effect,
                        "pizzicato" | "arco" | "snap_pizz" | "col_legno" | "harmonics" | "flutter"
                            | "sul_tasto" | "sul_pont" | "con_sord" | "straight_mute" | "cup_mute"
                            | "bucket_mute" | "harmon_mute" | "plunger" | "vibrato" | "senza_vib"
                            | "molto_vib"
                    )
                });
                staff.texts.retain(|tx| {
                    !(tx.tick == custom.tick && tx.cc == cc && (replace_state_text || tx.value == value))
                });
                if dyn_cc == Some(cc) {
                    let last_tick = if custom.effect.as_deref() == Some("fp") {
                        custom.tick + TPQ / 2
                    } else {
                        custom.tick
                    };
                    staff.dynamics.retain(|m| m.t < custom.tick - tol || m.t > last_tick + tol);
                }
            }
            staff.texts.push(Text {
                tick: custom.tick,
                text: custom.text.clone(),
                class: custom.class.clone(),
                ev,
                cc: custom.effect_cc.unwrap_or(-1),
                value: custom.effect_value.unwrap_or(0),
                voice: None,
                custom_mark: Some(custom.clone()),
            });
        }
    }
}

/// the staves of one instrument: one, or two for a grand staff (the first has brace = 2)
fn build_part(inp: &Input, part: i64, mut key: i64, minor: Option<bool>, measures: &[Measure], grid: i64, opts: &Opts) -> Vec<Staff> {
    let mut info: InInfo = match &inp.info {
        Some(i) => i.clone(),
        None => t::instrument(&inp.name, &inp.notes.iter().map(|n| n.p).collect::<Vec<_>>()).into(),
    };
    let trans = if opts.written { inp.transposition.clone().or_else(|| if !info.grand { t::transposition(&inp.name) } else { None }) } else { None };
    if let Some(tr) = &trans {
        info.shift += tr.semis;
        key = t::move_key(key, tr.fifths);
    }
    let cc = &inp.cc;
    let keys = opts.keys.clone().unwrap_or_default();
    let piece = opts.piece.as_ref();
    let base = VoiceIn {
        name: inp.name.clone(), short: inp.short.clone(), key, minor, shift: info.shift, track: inp.track.clone(), part, cc: Some(cc), dyn_cc: inp.dyn_cc,
        dynamics_staff: inp.dynamics_staff.as_ref(), hand_index: inp.hand_index,
        custom_marks: Some(&inp.custom_marks), pin_text: Some(&inp.pin_text), trans: trans.clone(),
        keys, folder: inp.folder.clone(), cues: if opts.cues { &inp.cues } else { &[] },
        cue_scale: opts.cue_scale.unwrap_or(crate::layout::CUE_SCALE), ..Default::default()
    };
    if info.grand {
        let (upper, lower): (Vec<&InNote>, Vec<&InNote>) = inp.notes.iter().partition(|n| n.p + info.shift - trans.as_ref().map_or(0, |tr| tr.semis) >= 60);
        let mut s1 = build_staff(VoiceIn {
            notes: upper, clef: info.upper_clef.clone().unwrap_or("treble".into()), pedals: Some(false),
            clef_changes: info.upper_changes.clone().unwrap_or_default(), ottavas: info.upper_ottavas.clone().unwrap_or_default(),
            lyrics: info.lyrics.clone().unwrap_or_default(), mark_dy: info.upper_mark_dy.clone().unwrap_or_default(),
            hand_index: Some(1), ..base.clone()
        }, measures, grid, piece);
        let mut s2 = build_staff(VoiceIn {
            name: String::new(), short: None, notes: lower, clef: info.lower_clef.clone().unwrap_or("bass".into()),
            clef_changes: info.lower_changes.clone().unwrap_or_default(), ottavas: info.lower_ottavas.clone().unwrap_or_default(),
            mark_dy: info.lower_mark_dy.clone().unwrap_or_default(), hand_index: Some(2), cues: &[], ..base
        }, measures, grid, piece);
        s1.brace = Some(2);
        s1.grand_part = Some(1);
        s2.grand_part = Some(2);
        return vec![s1, s2];
    }
    vec![build_staff(VoiceIn {
        notes: inp.notes.iter().collect(), clef: info.clef.clone().unwrap_or("treble".into()), perc_pitch: inp.perc_pitch,
        drums: inp.drum_map(),
        dynamics: inp.dynamics, pedals: inp.pedals, clef_changes: info.clef_changes.clone().unwrap_or_default(),
        ottavas: info.ottavas.clone().unwrap_or_default(), lyrics: info.lyrics.clone().unwrap_or_default(),
        mark_dy: info.mark_dy.clone().unwrap_or_default(), octave_mark: info.octave_mark.clone(), trans, group: inp.group.clone(), ..base
    }, measures, grid, piece)]
}

/// the score's key (where an instrument has none of its own): the options', else the notes'
pub fn score_key<'a>(inputs: impl Iterator<Item = &'a Input> + Clone, opts: &Opts) -> (i64, Option<bool>) {
    match opts.key {
        Some(k) => (k, opts.minor),
        None => {
            let all = inputs.filter(|i| i.key.is_none()).flat_map(|i| i.notes.iter().map(|n| (n.s, n.e, n.p)));
            let (k, m) = t::detect_key(all);
            (k, Some(m))
        }
    }
}

/// instrument `part` (1-based) of the score: its staves (a grand staff's two), its key and minor
/// its own or the score's
pub fn part_staves(inp: &Input, part: i64, score: (i64, Option<bool>), measures: &[Measure], opts: &Opts) -> Vec<Staff> {
    let (key, minor) = match inp.key { Some(k) => (k, inp.minor), None => score };
    build_part(inp, part, key, minor, measures, opts.grid, opts)
}

/// inputs and bars to staves (a grand staff's instrument two)
pub fn build(inputs: &[Input], measures: &[Measure], opts: &Opts) -> Vec<Staff> {
    let score = score_key(inputs.iter(), opts);
    let mut staves = Vec::new();
    for (i, inp) in inputs.iter().enumerate() {
        staves.extend(part_staves(inp, (i + 1) as i64, score, measures, opts));
    }
    join(&mut staves);
    staves
}

/// the staves of the score's instruments put together: neighbouring tracks grouped by the user
/// braced (under the first's name), cross-staff chords
pub fn join(staves: &mut [Staff]) {
    let mut i = 0;
    while i < staves.len() {
        let g = staves[i].group.clone();
        if g.is_some() && staves[i].brace.is_none() {
            let mut j = i;
            while j + 1 < staves.len() && staves[j + 1].group == g && staves[j + 1].brace.is_none() { j += 1 }
            if j > i {
                staves[i].brace = Some((j - i + 1) as i64);
                for k in i + 1..=j { staves[k].name = String::new() }
            }
            i = j + 1;
        } else {
            i += staves[i].brace.unwrap_or(1) as usize;
        }
    }
    cross_staves(staves);
}

fn staff_clef_at(st: &Staff, tick: i64) -> String {
    let mut name = st.clef.clone();
    for c in &st.clef_changes { if c.tick <= tick { name = c.clef.clone() } else { break } }
    name
}

/// a chord crossed to another staff, as that staff's rests see it: its ticks, its lowest and highest step there
#[derive(Clone, Copy)]
struct Visit { s: i64, e: i64, lo: i64, hi: i64 }

/// the rests of a staff's bar under chords crossed to it from the staff above (or below). Where the staff's own
/// notes sound with them, it holds two voices there: its rests stay, under them (or over them), as a second
/// voice's would. Else the chords take the rests' place in its line, and those are hidden; a bar's whole rest
/// too, as is a bar with two voices of its own.
fn visited(m: &mut Bar, visits: &[Visit], from_above: bool) {
    let under = |s: i64, e: i64| visits.iter().filter(move |v| s < v.e && e > v.s);
    let span = |ev: &Event| (ev.tick, ev.tick + ev.dur.max(1));
    let own = |ev: &Event| ev.chord && !ev.cue && ev.cross.is_none();
    let shared = !m.events.iter().any(|e| e.voice.is_some())
        && m.events.iter().any(|e| own(e) && { let (s, e) = span(e); under(s, e).next().is_some() });
    for r in m.events.iter_mut().filter(|r| !r.chord) {
        if r.whole_rest { r.hidden = true; continue }
        let (s, e) = (r.tick, r.tick + r.dur);
        if under(s, e).next().is_none() { continue }
        if !shared { r.hidden = true; continue }
        if from_above {
            r.rest_pos = Some(0);
            r.clear_below = under(s, e).map(|v| v.lo).min();
        } else {
            r.rest_pos = Some(8);
            r.clear_above = under(s, e).map(|v| v.hi).max();
        }
    }
}

/// cross-staff chords: placed by the other staff's clef, its rests under them hidden (or, its notes with them,
/// kept clear of them), stems there
pub fn cross_staves(staves: &mut [Staff]) {
    for i in 0..staves.len() {
        for mi in 0..staves[i].measures.len() {
            let mut visits: Vec<(usize, Visit)> = Vec::new();
            for ei in 0..staves[i].measures[mi].events.len() {
                let Some(cross) = staves[i].measures[mi].events[ei].cross else { continue };
                let oi = i as i64 + cross;
                let same = oi >= 0 && (oi as usize) < staves.len() && {
                    let (st, other) = (&staves[i], &staves[oi as usize]);
                    (st.track.is_some() && other.track == st.track && st.grand_part.is_some() && other.grand_part.is_some())
                        || (st.group.is_some() && other.group == st.group)
                };
                if !same {
                    staves[i].measures[mi].events[ei].cross = None;
                    continue;
                }
                let oi = oi as usize;
                let (tick, dur) = { let ev = &staves[i].measures[mi].events[ei]; (ev.tick, ev.dur) };
                let bottom = t::clef(&staff_clef_at(&staves[oi], tick)).bottom;
                let ev = &mut staves[i].measures[mi].events[ei];
                for n in ev.notes.iter_mut() { n.pos = n.dn - bottom }
                lua_sort(&mut ev.notes, |a, b| (a.pos, a.twin) < (b.pos, b.twin));
                let (lo, hi) = (ev.notes.first().map_or(4, |n| n.pos), ev.notes.last().map_or(4, |n| n.pos));
                visits.push((oi, Visit { s: tick, e: tick + dur.max(1), lo, hi }));
            }
            let mut to: Vec<usize> = visits.iter().map(|v| v.0).collect();
            to.sort_unstable();
            to.dedup();
            for oi in to {
                let here: Vec<Visit> = visits.iter().filter(|v| v.0 == oi).map(|v| v.1).collect();
                if let Some(om) = staves[oi].measures.get_mut(mi) { visited(om, &here, oi > i) }
            }
        }
        // stems: a chord, or a beam group (across the barlines it goes over), all on the other staff
        let mut done: HashSet<(usize, i64)> = HashSet::new();
        for mi in 0..staves[i].measures.len() {
            for ei in 0..staves[i].measures[mi].events.len() {
                let st = &mut staves[i];
                let ev = &st.measures[mi].events[ei];
                if !ev.chord || ev.stem.is_none() { continue }
                if let Some(g) = ev.beam_group {
                    if done.contains(&(mi, g)) { continue }
                    let chain = st.beam_of(EvRef { mi, ei });
                    for r in &chain { done.insert((r.mi, g_of(st, *r))); }
                    let c0 = st.ev(chain[0]).cross;
                    if chain.iter().all(|&r| st.ev(r).cross.is_some() && st.ev(r).cross == c0) {
                        let (mut lo, mut hi) = (i64::MAX, i64::MIN);
                        for &r in &chain { let ns = &st.ev(r).notes; lo = lo.min(ns[0].pos); hi = hi.max(ns[ns.len() - 1].pos) }
                        let mut dir = stem_dir(lo, hi);
                        for &r in &chain {
                            let look = st.ev(r).look.as_deref().unwrap_or("");
                            if look.contains('u') { dir = "up" } else if look.contains('d') { dir = "down" }
                        }
                        for &r in &chain { st.ev_mut(r).stem = Some(dir) }
                    }
                } else if ev.cross.is_some() {
                    let look = ev.look.as_deref().unwrap_or("");
                    let d = if look.contains('u') { "up" } else if look.contains('d') { "down" }
                        else { stem_dir(ev.notes[0].pos, ev.notes[ev.notes.len() - 1].pos) };
                    st.measures[mi].events[ei].stem = Some(d);
                }
            }
        }
    }
}
fn g_of(st: &Staff, r: EvRef) -> i64 { st.ev(r).beam_group.unwrap_or(0) }

// ---- as the golden dumps have it (tools/golden.lua's keys) ----

fn put<T: serde::Serialize>(m: &mut Map<String, Value>, k: &str, v: T) { m.insert(k.into(), json!(v)); }
fn opt<T: serde::Serialize>(m: &mut Map<String, Value>, k: &str, v: &Option<T>) {
    if let Some(x) = v { m.insert(k.into(), json!(x)); }
}
fn flag(m: &mut Map<String, Value>, k: &str, v: bool) { if v { m.insert(k.into(), json!(true)); } }

fn id_value(id: &Option<NoteId>) -> Option<Value> { id.as_ref().map(|i| json!({ "take": i.take, "index": i.index })) }

pub fn note_value(n: &Note) -> Value {
    let mut m = Map::new();
    for (k, v) in [("pitch", n.pitch), ("step", n.step), ("alter", n.alter), ("octave", n.octave), ("dn", n.dn), ("pos", n.pos)] { put(&mut m, k, v) }
    put(&mut m, "tie_end", n.tie_end);
    put(&mut m, "tie_start", n.tie_start);
    opt(&mut m, "sel", &n.sel);
    opt(&mut m, "id", &id_value(&n.id));
    opt(&mut m, "diff", &n.diff);
    opt(&mut m, "play_s", &n.play_s);
    opt(&mut m, "play_e", &n.play_e);
    opt(&mut m, "acc", &n.acc);
    flag(&mut m, "courtesy", n.courtesy);
    opt(&mut m, "head", &n.head);
    opt(&mut m, "sign", &n.sign);
    Value::Object(m)
}

pub fn event_value(ev: &Event) -> Value {
    let mut m = Map::new();
    put(&mut m, "kind", if ev.chord { "chord" } else { "rest" });
    for (k, v) in [("t", ev.t), ("dur", ev.dur), ("dots", ev.dots), ("base", ev.base)] { put(&mut m, k, v) }
    if !ev.whole_rest { put(&mut m, "tick", ev.tick) }   // (a whole bar's rest has no tick of its own)
    if let Some(tp) = ev.tuplet { put(&mut m, "tuplet", json!({ "s": tp.s, "e": tp.e, "num": tp.num, "normal": tp.normal })) }
    if ev.chord { put(&mut m, "notes", ev.notes.iter().map(note_value).collect::<Vec<_>>()) }
    flag(&mut m, "whole_rest", ev.whole_rest);
    opt(&mut m, "cross", &ev.cross);
    opt(&mut m, "look", &ev.look);
    opt(&mut m, "orn", &ev.orn);
    opt(&mut m, "orn_end", &ev.orn_end);
    opt(&mut m, "artic", &ev.artic);
    opt(&mut m, "tremolo", &ev.tremolo);
    if ev.fingered > 0 { put(&mut m, "fingered", ev.fingered) }
    opt(&mut m, "stem", &ev.stem);
    opt(&mut m, "beams", &ev.beams);
    opt(&mut m, "beam_group", &ev.beam_group);
    opt(&mut m, "beam_next", &ev.beam_next);
    opt(&mut m, "beam_prev", &ev.beam_prev);
    if let Some(gs) = &ev.graces {
        put(&mut m, "graces", gs.iter().map(|g| {
            let mut gm = Map::new();
            for (k, v) in [("pitch", g.pitch), ("step", g.step), ("alter", g.alter), ("octave", g.octave), ("dn", g.dn), ("pos", g.pos)] { put(&mut gm, k, v) }
            opt(&mut gm, "acc", &g.acc);
            opt(&mut gm, "id", &id_value(&g.id));
            opt(&mut gm, "sel", &g.sel);
            opt(&mut gm, "grace", &g.grace);
            Value::Object(gm)
        }).collect::<Vec<_>>());
    }
    opt(&mut m, "voice", &ev.voice);
    flag(&mut m, "two_voices", ev.two_voices);
    opt(&mut m, "rest_pos", &ev.rest_pos);
    opt(&mut m, "clear_above", &ev.clear_above);
    opt(&mut m, "clear_below", &ev.clear_below);
    opt(&mut m, "xoff", &ev.xoff);
    flag(&mut m, "hidden", ev.hidden);
    flag(&mut m, "cue", ev.cue);
    opt(&mut m, "cue_label", &ev.cue_label);
    Value::Object(m)
}

pub fn staff_value(st: &Staff) -> Value {
    let mut m = Map::new();
    put(&mut m, "name", &st.name);
    put(&mut m, "clef", &st.clef);
    put(&mut m, "key", st.key);
    opt(&mut m, "minor", &st.minor);
    opt(&mut m, "group", &st.group);
    opt(&mut m, "folder", &st.folder);
    opt(&mut m, "octave_mark", &st.octave_mark);
    opt(&mut m, "track", &st.track);
    put(&mut m, "part", st.part);
    put(&mut m, "shift", st.shift);
    opt(&mut m, "perc_pitch", &st.perc_pitch);
    put(&mut m, "clef_changes", st.clef_changes.iter().map(|c| json!({ "tick": c.tick, "clef": c.clef })).collect::<Vec<_>>());
    put(&mut m, "measures", st.measures.iter().map(|b| {
        let mut bm = Map::new();
        put(&mut bm, "events", b.events.iter().map(event_value).collect::<Vec<_>>());
        put(&mut bm, "key", b.key);
        flag(&mut bm, "key_change", b.key_change);
        put(&mut bm, "clef", &b.clef);
        flag(&mut bm, "clef_change", b.clef_change);
        put(&mut bm, "clefs", b.clefs.iter().map(|(t, tk, c)| json!({ "t": t, "tick": tk, "clef": c })).collect::<Vec<_>>());
        Value::Object(bm)
    }).collect::<Vec<_>>());
    opt(&mut m, "trans", &st.trans);
    put(&mut m, "texts", st.texts.iter().map(|tx| {
        let mut tm = Map::new();
        put(&mut tm, "tick", tx.tick);
        put(&mut tm, "text", &tx.text);
        put(&mut tm, "ev", event_value(st.ev(tx.ev)));
        put(&mut tm, "cc", tx.cc);
        put(&mut tm, "value", tx.value);
        opt(&mut tm, "voice", &tx.voice);
        opt(&mut tm, "custom_mark", &tx.custom_mark);
        Value::Object(tm)
    }).collect::<Vec<_>>());
    put(&mut m, "slurs", st.slurs.iter().map(|s| {
        let mut sm = Map::new();
        put(&mut sm, "first", event_value(st.ev(s.first)));
        put(&mut sm, "last", event_value(st.ev(s.last)));
        put(&mut sm, "long", s.long);
        put(&mut sm, "t1", s.t1);
        opt(&mut sm, "t2", &s.t2);
        Value::Object(sm)
    }).collect::<Vec<_>>());
    put(&mut m, "dynamics", &st.dynamics);
    put(&mut m, "hairpins", &st.hairpins);
    opt(&mut m, "dynamics2", &st.dynamics2);
    opt(&mut m, "hairpins2", &st.hairpins2);
    put(&mut m, "pedals", &st.pedals);
    opt(&mut m, "brace", &st.brace);
    opt(&mut m, "grand_part", &st.grand_part);
    Value::Object(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abbreviation_as_set_else_the_usual_one() {
        let measures = vec![Measure { start: 0, len: 4 * TPQ, num: 4, den: 4 }];
        let mut input = Input {
            name: "Piano".into(), key: Some(0),
            notes: vec![InNote { s: 0, e: TPQ, p: 72, ..Default::default() }, InNote { s: 0, e: TPQ, p: 36, ..Default::default() }],
            ..Default::default()
        };
        assert_eq!(build(&[input.clone()], &measures, &Opts::default())[0].short_name(), "Pno.");
        input.short = Some("Pf.".into());
        let staves = build(&[input], &measures, &Opts::default());
        assert_eq!((staves[0].short_name(), staves[1].short.clone()), ("Pf.".to_string(), None));
    }

    #[test]
    fn explicit_transposition_overrides_name_and_preserves_keyboard_hands() {
        let measures = vec![Measure { start: 0, len: 4 * TPQ, num: 4, den: 4 }];
        let mut input = Input {
            name: "Clarinet".into(), key: Some(0),
            notes: vec![InNote { s: 0, e: TPQ, p: 60, ..Default::default() }],
            transposition: Some(Trans { semis: 3, steps: 2, fifths: -3 }), ..Default::default()
        };
        let written = Opts { written: true, ..Default::default() };
        let staves = build(&[input.clone()], &measures, &written);
        assert_eq!(staves[0].shift, 3);
        assert_eq!(staves[0].key, -3);
        assert_eq!(input.notes[0].p, 60);
        assert_eq!(build(&[input.clone()], &measures, &Opts::default())[0].shift, 0);
        input.transposition = Some(Trans { semis: 0, steps: 0, fifths: 0 });
        assert_eq!(build(&[input.clone()], &measures, &written)[0].shift, 0);
        input.transposition = None;
        assert_eq!(build(&[input.clone()], &measures, &written)[0].shift, 2);
        input.name = "Piano".into();
        input.notes.push(InNote { s: 0, e: TPQ, p: 48, ..Default::default() });
        input.transposition = Some(Trans { semis: 12, steps: 7, fifths: 0 });
        let staves = build(&[input], &measures, &written);
        assert_eq!(staves.len(), 2);
        for staff in &staves {
            assert_eq!(staff.shift, 12);
            assert_eq!(staff.trans.as_ref().unwrap().semis, 12);
            assert_eq!(staff.measures[0].events.iter().filter(|e| e.chord).count(), 1);
        }
    }

    #[test]
    fn rests_given_a_value_by_hand() {
        let measures = vec![Measure { start: 0, len: 4 * TPQ, num: 4, den: 4 }, Measure { start: 4 * TPQ, len: 4 * TPQ, num: 4, den: 4 }];
        // (a quarter, then three beats' rest; the second bar empty)
        let input = |dy: &[(&str, f64)]| Input {
            name: "Violin".into(), notes: vec![InNote { s: 0, e: TPQ, p: 67, ..Default::default() }],
            info: Some(InInfo { mark_dy: Some(dy.iter().map(|(k, v)| (k.to_string(), *v)).collect()), ..Default::default() }), ..Default::default()
        };
        let voice_rests = |dy: &[(&str, f64)], mi: usize, v2: bool| -> Vec<(i64, i64, i64, bool)> {
            build(&[input(dy)], &measures, &Opts::default())[0].measures[mi].events.iter().filter(|e| !e.chord && (e.voice == Some(2)) == v2)
                .map(|e| (e.tick, e.dur, e.dots, e.whole_rest)).collect()
        };
        let rests = |dy: &[(&str, f64)], mi: usize| voice_rests(dy, mi, false);
        assert_eq!(rests(&[], 0), [(960, 960, 0, false), (1920, 1920, 0, false)], "as ever: a quarter, a half");
        assert_eq!(rests(&[("restv:1920:1", 960.0)], 0), [(960, 960, 0, false), (1920, 960, 0, false), (2880, 960, 0, false)],
                   "the half given a quarter: two quarters");
        assert_eq!(rests(&[("restv:960:1", 1440.0)], 0), [(960, 1440, 1, false), (2400, 480, 0, false), (2880, 960, 0, false)],
                   "a dotted quarter from the second beat, the rest cut as ever after it");
        assert_eq!(rests(&[("restv:960:2", 1440.0), ("restv:960:1", 7.0), ("restv:2880:1", 1920.0)], 0), [(960, 960, 0, false), (1920, 1920, 0, false)],
                   "another voice's, no value's, one past the rest: as ever");
        assert_eq!(voice_rests(&[("restv:960:2", 1440.0)], 0, true), [(0, 960, 0, false), (960, 1440, 1, false), (2400, 480, 0, false), (2880, 960, 0, false)],
                   "voice 2's, with no notes of its own: voice 2 there, of rests alone");
        assert_eq!(voice_rests(&[("restv:960:2", 1440.0)], 1, true), [], "...in that bar alone");
        assert_eq!(rests(&[("restv:3840:1", 1920.0)], 1), [(3840, 1920, 0, false), (5760, 1920, 0, false)], "a bar's rest given a half: two");
        assert_eq!(rests(&[("restv:3840:1", 3840.0)], 1), [(0, 3840, 0, true)], "given the bar: its rest");
        assert_eq!(rest_value_of(&rest_value_key(960, 2)), Some((960, 2)));
        assert_eq!(rest_value_of("rest:960:2"), None);
    }

    #[test]
    fn tied_note_keeps_written_piece_values() {
        let measures = vec![Measure { start: 0, len: 4 * TPQ, num: 4, den: 4 }];
        let input = Input {
            name: "Violin".into(),
            notes: vec![InNote { s: 0, e: 2 * TPQ, p: 67, cuts: vec![TPQ / 2], ..Default::default() }],
            ..Default::default()
        };
        let staves = build(&[input], &measures, &Opts::default());
        let chords: Vec<_> = staves[0].measures[0].events.iter().filter(|e| e.chord).collect();
        assert_eq!(chords.len(), 2);
        assert_eq!(chords[0].dur, TPQ / 2);
        assert_eq!(chords[0].dots, 0);
        assert!(chords[0].notes[0].tie_start);
        assert_eq!(chords[1].dur, 3 * TPQ / 2);
        assert_eq!(chords[1].dots, 1);
        assert!(chords[1].notes[0].tie_end);
    }

    /// a voice's chords as written: (tick, length of the head with its dots)
    fn chords_of(notes: Vec<InNote>) -> Vec<(i64, i64)> {
        let measures = vec![Measure { start: 0, len: 4 * TPQ, num: 4, den: 4 }, Measure { start: 4 * TPQ, len: 4 * TPQ, num: 4, den: 4 }];
        let staves = build(&[Input { name: "Violin".into(), notes, ..Default::default() }], &measures, &Opts::default());
        staves[0].measures.iter().flat_map(|m| m.events.iter().filter(|e| e.chord).map(|e| (e.tick, e.dur))).collect()
    }

    #[test]
    fn a_value_exactly_or_a_septuplets_to_a_tick() {
        // (a tick off a beat, or off any place a whole number of ticks: played, not entered)
        assert_eq!([2 * TPQ, 2 * TPQ - 1, 2 * TPQ + 1, TPQ / 4, TPQ / 4 + 1, 80, 96, 60].map(on_a_value), [true, false, false, true, false, true, true, true]);
        // (a septuplet's places aren't whole: to a tick)
        assert_eq!([137, 274, 411, 548, 549].map(on_a_value), [true, true, true, true, true]);
        assert_eq!([TPQ / 2, TPQ / 2 - 1, TPQ / 2 + 1, 320, 137, 138, 7 * TPQ / 8].map(one_value), [true, false, false, true, true, true, true]);
    }

    #[test]
    fn a_note_entered_stays_as_it_is_a_note_played_goes_on_the_grid() {
        // (a quarter a 16th off the beat, as entered: there, however it's engraved)
        let c = chords_of(vec![InNote { s: TPQ / 4, e: 5 * TPQ / 4, p: 67, ..Default::default() }]);
        assert_eq!((c[0].0, c.iter().map(|c| c.1).sum::<i64>()), (TPQ / 4, TPQ), "{c:?}");
        // (an 8th played a tick early, its written length a whole 8th: on the beat, as ever)
        assert_eq!(chords_of(vec![InNote { s: TPQ - 1, e: 3 * TPQ / 2 - 1, p: 67, ..Default::default() }]), [(TPQ, TPQ / 2)]);
        // (...next to an 8th played on the one before: the two 8ths, no sliver between them)
        let c = chords_of(vec![InNote { s: TPQ / 2 + 17, e: TPQ + 17, p: 68, ..Default::default() }, InNote { s: TPQ - 1, e: 3 * TPQ / 2 - 1, p: 56, ..Default::default() }]);
        assert_eq!(c, [(TPQ / 2, TPQ / 2), (TPQ, TPQ / 2)]);
    }

    #[test]
    fn a_tied_note_played_keeps_its_pieces() {
        // (a quarter from the and of 1 tied to a 16th, each a little late: the 16th isn't made an 8th)
        let c = chords_of(vec![InNote { s: TPQ / 2 + 2, e: 7 * TPQ / 4 + 2, p: 67, cuts: vec![3 * TPQ / 2 + 2], ..Default::default() }]);
        assert_eq!(c, [(TPQ / 2, TPQ), (3 * TPQ / 2, TPQ / 4)]);
        // (...as entered: the same)
        assert_eq!(chords_of(vec![InNote { s: TPQ / 2, e: 7 * TPQ / 4, p: 67, cuts: vec![3 * TPQ / 2], ..Default::default() }]), c);
        // (three pieces a tick off, the middle one a 64th: each kept, none taken into the next; written as the same
        // note entered is)
        let c = chords_of(vec![InNote { s: 1, e: 2 * TPQ + 61, p: 67, cuts: vec![TPQ + 1, TPQ + 61], ..Default::default() }]);
        assert_eq!(c, chords_of(vec![InNote { s: 0, e: 2 * TPQ + 60, p: 67, cuts: vec![TPQ, TPQ + 60], ..Default::default() }]));
        assert_eq!(c[..2], [(0, TPQ), (TPQ, TPQ / 16)]);
        assert_eq!((c[2].0, c[2..].iter().map(|c| c.1).sum::<i64>()), (TPQ + TPQ / 16, TPQ), "{c:?}");
    }

    #[test]
    fn split_hand_dynamics_follow_their_explicit_owner() {
        let lanes = Lanes {
            by_cc: HashMap::from([(codes::CC_DYNAMICS, vec![Cc { t: 0, v: 96, shape: 0, repeated: false }])]),
            v2: None,
        };
        let owners = HashMap::from([(0, 2)]);
        let mut upper = Staff::default();
        let mut lower = Staff::default();

        attach_notation(&mut upper, &lanes, Some(codes::CC_DYNAMICS), true, 0, Some(&owners), Some(1), None);
        attach_notation(&mut lower, &lanes, Some(codes::CC_DYNAMICS), true, 0, Some(&owners), Some(2), None);

        assert!(upper.dynamics.is_empty());
        assert_eq!(lower.dynamics, vec![Mark { t: 0, text: "f".into() }]);

        let owners = HashMap::new();
        attach_notation(&mut upper, &lanes, Some(codes::CC_DYNAMICS), true, 0, Some(&owners), Some(1), None);
        attach_notation(&mut lower, &lanes, Some(codes::CC_DYNAMICS), true, 0, Some(&owners), Some(2), None);

        assert_eq!(upper.dynamics, vec![Mark { t: 0, text: "f".into() }]);
        assert!(lower.dynamics.is_empty());

        attach_notation(&mut upper, &lanes, Some(codes::CC_DYNAMICS), true, 0, None, Some(1), None);
        attach_notation(&mut lower, &lanes, Some(codes::CC_DYNAMICS), true, 0, None, Some(2), None);

        assert_eq!(upper.dynamics, vec![Mark { t: 0, text: "f".into() }]);
        assert!(lower.dynamics.is_empty());
    }

    #[test]
    fn custom_text_mark_replaces_mapped_playback_text() {
        let input = Input {
            name: "Violin".into(),
            notes: vec![InNote { s: 0, e: TPQ, p: 67, ..Default::default() }],
            cc: Lanes {
                by_cc: HashMap::from([(18, vec![Cc { t: 0, v: 12, shape: 0, repeated: false }])]),
                v2: None,
            },
            custom_marks: vec![CustomMark {
                tick: 0, ppq: 0.0, pitch: 67, text: "sempre staccato e leggiero".into(),
                effect: Some("pizzicato".into()), effect_cc: Some(18), effect_value: Some(12), ..Default::default()
            }],
            ..Default::default()
        };
        let staves = build(&[input], &[Measure { start: 0, len: 4 * TPQ, num: 4, den: 4 }], &Opts::default());
        assert_eq!(staves[0].texts.len(), 1);
        assert_eq!(staves[0].texts[0].text, "sempre staccato e leggiero");
        assert!(staves[0].texts[0].custom_mark.is_some());
    }

    #[test]
    fn sfz_text_replaces_only_its_accent_symbol() {
        let input = Input {
            name: "Violin".into(),
            notes: vec![
                InNote { s: 0, e: TPQ, p: 67, ..Default::default() },
                InNote { s: TPQ, e: 2 * TPQ, p: 69, ..Default::default() },
            ],
            cc: Lanes {
                by_cc: HashMap::from([(25, vec![Cc { t: 0, v: 8, shape: 0, repeated: false }])]),
                v2: None,
            },
            custom_marks: vec![CustomMark {
                tick: 0, ppq: 0.0, pitch: 67, text: "sfz".into(),
                effect: Some("sfz".into()), effect_cc: Some(25), effect_value: Some(8), ..Default::default()
            }],
            ..Default::default()
        };
        let staves = build(&[input], &[Measure { start: 0, len: 4 * TPQ, num: 4, den: 4 }], &Opts::default());
        let chords: Vec<_> = staves[0].measures[0].events.iter().filter(|e| e.chord).collect();
        assert!(!chords[0].artic.as_ref().unwrap().iter().any(|a| a == "accent"));
        assert!(chords[1].artic.as_ref().unwrap().iter().any(|a| a == "accent"));
        assert_eq!(staves[0].texts[0].text, "sfz");
    }

    #[test]
    fn two_notes_of_one_pitch_in_a_voice() {
        let n = |s: i64, e: i64, twin| InNote { s, e, p: 73, twin, ..Default::default() };
        let notes = vec![n(0, TPQ, true), n(0, TPQ, false), n(2 * TPQ, 4 * TPQ, false), n(3 * TPQ, 4 * TPQ, true)];
        let staves = build(&[Input { name: "Flute".into(), notes, ..Default::default() }], &[Measure { start: 0, len: 4 * TPQ, num: 4, den: 4 }], &Opts::default());
        let ev: Vec<&Event> = staves[0].measures[0].events.iter().filter(|e| e.chord).collect();
        assert_eq!(ev.iter().map(|e| (e.t / TPQ, e.dur / TPQ, e.notes.len())).collect::<Vec<_>>(), [(0, 1, 2), (2, 1, 1), (3, 1, 2)]);
        assert!(ev[0].notes.iter().filter(|n| n.acc.is_some()).count() < 2, "no accidental twice");
        assert_eq!(ev[2].notes.iter().map(|n| (n.twin, n.tie_end)).collect::<Vec<_>>(), [(false, true), (true, false)], "the held one tied, not cut");
    }

    #[test]
    fn a_double_dotted_value_alone() {
        let bar = 4 * TPQ;
        let lens = [7 * TPQ / 16, 7 * TPQ / 8, 7 * TPQ / 4, 7 * TPQ / 2, 7 * TPQ / 8 - 20];
        let notes = lens.iter().enumerate().map(|(i, &l)| InNote { s: i as i64 * bar, e: i as i64 * bar + l, p: 72, ..Default::default() }).collect();
        let bars: Vec<Measure> = (0..5).map(|i| Measure { start: i * bar, len: bar, num: 4, den: 4 }).collect();
        let staves = build(&[Input { name: "Flute".into(), notes, ..Default::default() }], &bars, &Opts::default());
        let first: Vec<(i64, i64)> = staves[0].measures.iter().map(|m| (m.events[0].dur, m.events[0].dots)).collect();
        assert_eq!(first[..4], [(lens[0], 2), (lens[1], 2), (lens[2], 2), (lens[3], 2)]);
        assert_eq!(first[4], (TPQ, 0), "a quarter played short: a quarter");
    }

    #[test]
    fn staccato_text_hides_the_dots_it_implies() {
        let notes = (0..4).map(|i| InNote { s: i * TPQ, e: i * TPQ + TPQ / 2, p: 67 + i, ..Default::default() }).collect();
        let input = Input {
            name: "Violin".into(),
            notes,
            cc: Lanes { by_cc: HashMap::from([(15, vec![Cc { t: 0, v: 3, shape: 0, repeated: false }])]), v2: None },
            custom_marks: vec![CustomMark {
                tick: 0, ppq: 0.0, pitch: 67, text: "sempre stacc.".into(),
                effect: Some("staccato".into()), effect_cc: Some(15), effect_value: Some(3),
                upto: Some(3 * TPQ), keep: vec![TPQ - 1], ..Default::default()
            }],
            ..Default::default()
        };
        let staves = build(&[input], &[Measure { start: 0, len: 4 * TPQ, num: 4, den: 4 }], &Opts::default());
        let dotted: Vec<bool> = staves[0].measures[0].events.iter().filter(|e| e.chord)
            .map(|e| e.artic.as_ref().unwrap().iter().any(|a| a == "staccato")).collect();
        // the text's note and the next without, the one with a written dot (keep) and the one past
        // where the text ends (upto) with
        assert_eq!(dotted, vec![false, true, false, true]);
        assert_eq!(staves[0].texts[0].text, "sempre stacc.");
    }

    #[test]
    fn custom_text_mark_is_attached_to_a_grand_staff_lower_hand() {
        let input = Input {
            name: "Piano".into(),
            notes: vec![InNote { s: 0, e: TPQ, p: 36, ..Default::default() }],
            custom_marks: vec![CustomMark {
                tick: 0, ppq: 0.0, pitch: 36, text: "sempre piano".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let staves = build(&[input], &[Measure { start: 0, len: 4 * TPQ, num: 4, den: 4 }], &Opts::default());
        assert_eq!(staves.len(), 2);
        assert!(staves[0].texts.is_empty());
        assert_eq!(staves[1].texts[0].text, "sempre piano");
    }

    #[test]
    fn custom_fp_hides_generated_dynamic_marks() {
        let input = Input {
            name: "Violin".into(),
            notes: vec![InNote { s: TPQ, e: 2 * TPQ, p: 67, ..Default::default() }],
            cc: Lanes {
                by_cc: HashMap::from([(codes::CC_DYNAMICS, vec![
                    Cc { t: TPQ - 1, v: 127, shape: 0, repeated: false },
                    Cc { t: TPQ + 19, v: 127, shape: 1, repeated: false },
                    Cc { t: TPQ + TPQ / 2 - 1, v: 49, shape: 0, repeated: false },
                ])]),
                v2: None,
            },
            dyn_cc: Some(codes::CC_DYNAMICS),
            custom_marks: vec![CustomMark {
                tick: TPQ, ppq: TPQ as f64, pitch: 67, text: "sempre fp".into(),
                effect: Some("fp".into()), effect_cc: Some(codes::CC_DYNAMICS), effect_value: Some(127), ..Default::default()
            }],
            ..Default::default()
        };
        let staves = build(&[input], &[Measure { start: 0, len: 4 * TPQ, num: 4, den: 4 }], &Opts::default());
        assert!(staves[0].dynamics.is_empty());
        assert_eq!(staves[0].texts.len(), 1);
        assert_eq!(staves[0].texts[0].text, "sempre fp");
    }

    #[test]
    fn drum_kit_uses_five_line_percussion_mapping() {
        let input = Input {
            name: "Drum Kit".into(),
            notes: vec![
                InNote { s: 0, e: TPQ, p: 36, ..Default::default() },
                InNote { s: 0, e: TPQ, p: 38, ..Default::default() },
                InNote { s: 0, e: TPQ, p: 42, ..Default::default() },
                InNote { s: TPQ, e: 2 * TPQ, p: 53, ..Default::default() },
            ],
            ..Default::default()
        };
        let staves = build(&[input], &[Measure { start: 0, len: 4 * TPQ, num: 4, den: 4 }], &Opts::default());
        assert_eq!(staves[0].clef, "drumset");
        let chords: Vec<_> = staves[0].measures[0].events.iter().filter(|e| e.chord).collect();
        assert_eq!(chords[0].notes.iter().map(|n| n.pos).collect::<Vec<_>>(), vec![1, 5, 9]);
        assert_eq!(chords[0].notes[2].head, Some("drumX"));
        assert_eq!(chords[1].notes[0].head, Some("drumDiamond"));
    }

    #[test]
    fn drums_go_on_to_the_next_hit() {
        // (a quarter's kick under two 8ths; a half note's cymbal over nothing, into the next bar)
        let n = |s: i64, e: i64, p: i64| InNote { s, e, p, ..Default::default() };
        let q = TPQ;
        let input = |foot: Option<i64>| Input { name: "Drum Kit".into(), notes: vec![InNote { voice: foot, ..n(0, q, 36) }, n(0, q / 2, 42), n(q / 2, q, 42), n(3 * q, 5 * q, 49)], ..Default::default() };
        let bars = [Measure { start: 0, len: 4 * q, num: 4, den: 4 }, Measure { start: 4 * q, len: 4 * q, num: 4, den: 4 }];
        let hits = |i: Input| build(&[i], &bars, &Opts::default())[0].measures.iter().flat_map(|m| &m.events).filter(|e| e.chord)
            .map(|e| (e.tick, e.dur, e.notes.len(), e.notes[0].tie_start, e.stem.unwrap())).collect::<Vec<_>>();
        assert_eq!(hits(input(None)), [(0, q / 2, 2, false, "up"), (q / 2, q / 2, 1, false, "up"), (3 * q, q, 1, true, "up"), (4 * q, q, 1, false, "up")]);
        // (in the second voice: its own length, its stem down)
        assert!(hits(input(Some(2))).contains(&(0, q, 1, false, "down")));
    }

    #[test]
    fn a_drum_map_and_a_flam() {
        let input = Input {
            name: "Drums".into(), drums: Some("24:1:o:f:-:36;46:9:c:h:c:46".into()),
            notes: vec![InNote { s: 0, e: TPQ, p: 24, ..Default::default() }, InNote { s: TPQ, e: 2 * TPQ, p: 46, ..Default::default() },
                        InNote { s: 2 * TPQ - 120, e: 2 * TPQ, p: 38, grace: Some(json!("a")), ..Default::default() }, InNote { s: 2 * TPQ, e: 3 * TPQ, p: 38, ..Default::default() }],
            ..Default::default()
        };
        let staves = build(&[input], &[Measure { start: 0, len: 4 * TPQ, num: 4, den: 4 }], &Opts::default());
        let chords: Vec<_> = staves[0].measures[0].events.iter().filter(|e| e.chord).collect();
        assert_eq!((chords[0].notes[0].pos, chords[0].stem), (1, Some("down")));
        assert_eq!((chords[1].notes[0].head, chords[1].notes[0].sign), (Some("drumCircleX"), Some("brassMuteClosed")));
        assert_eq!((chords[2].graces.as_ref().unwrap()[0].pos, chords[2].graces.as_ref().unwrap()[0].acc), (5, None));
    }
    /// a piano's bar of 6/8 (Concerto Test, bar 92): three 8ths of the right hand crossed down to the left's staff,
    /// the left's own chord with the first
    fn crossed_down(lh: Vec<InNote>) -> Vec<Staff> {
        let n = |s: i64, p: i64| InNote { s, e: s + TPQ / 2, p, ..Default::default() };
        let x = |s: i64, p: i64| InNote { cross: Some(1), look: Some("u".into()), ..n(s, p) };
        let rh = Input { name: "R.H.".into(), group: Some("Piano".into()), key: Some(4),
                         notes: vec![x(0, 52), x(480, 56), x(960, 59), n(1440, 64), n(1440, 71), n(1920, 59), n(2400, 56)], ..Default::default() };
        let lh = Input { name: "L.H.".into(), group: Some("Piano".into()), key: Some(4), notes: lh, ..Default::default() };
        build(&[rh, lh], &[Measure { start: 0, len: 3 * TPQ, num: 6, den: 8 }], &Opts::default())
    }
    fn rests(st: &Staff) -> Vec<(i64, bool, Option<i64>, Option<i64>)> {
        st.measures[0].events.iter().filter(|e| !e.chord).map(|e| (e.t, e.hidden, e.rest_pos, e.clear_below)).collect()
    }

    #[test]
    fn a_hands_rests_kept_under_notes_crossed_to_it_while_it_plays() {
        let chord = |p: i64| InNote { s: 0, e: TPQ / 2, p, look: Some("d".into()), ..Default::default() };
        let st = crossed_down(vec![chord(40), chord(47)]);
        // (its two 8th rests under the G sharp and B crossed down, the dotted quarter's where it always is)
        assert_eq!(rests(&st[1]), [(480, false, Some(0), Some(7)), (960, false, Some(0), Some(9)), (1440, false, None, None)]);
    }

    #[test]
    fn a_hands_rests_hidden_where_notes_crossed_to_it_take_their_place() {
        // (its chord on the second beat: the three 8ths crossed down fill the first)
        let st = crossed_down(vec![InNote { s: 1440, e: 1920, p: 40, ..Default::default() }]);
        assert!(rests(&st[1]).iter().filter(|r| r.0 < 1440).all(|r| r.1), "{:?}", rests(&st[1]));
        // (and with no note of its own in the bar, its whole rest)
        let st = crossed_down(vec![]);
        assert!(st[1].measures[0].events.iter().filter(|e| !e.chord).all(|e| e.hidden));
    }
}
