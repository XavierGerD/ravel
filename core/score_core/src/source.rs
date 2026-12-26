//! A track's notes as the score reads them (score/source.lua's S.notes, ported: docs/HOSTS.md,
//! phase 3), through the host: each MIDI clip's notes (not muted clips', not an ornament's played
//! notes, not keyswitches), each placed as its written record says (the written layer, matched to
//! the MIDI), with what the take keeps for it (spelling, staccato length, cross-staff, stem and
//! beam, grace, ornament, voice) and whether its MIDI differs.
//!
//! The take's stored values are read as the Lua's patterns read them (`string.gmatch` in the C
//! locale), keys kept as written: what the editor wrote before reads the same.
//! tests/test_source_core.py compares the two.

use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use score_host::{Clip, Host, Track};

use crate::layer;
use crate::notes::{self, Rec};
use crate::theory::TPQ;

const EXT: &str = "ScoreEditor.";

// ---- Lua patterns, the few the readers use ----

fn digits(b: &[u8], i: usize) -> usize { b[i..].iter().take_while(|c| c.is_ascii_digit()).count() }
/// "%-?%d+" at i: its end
fn int_at(b: &[u8], i: usize) -> Option<usize> {
    let j = i + usize::from(b.get(i) == Some(&b'-'));
    let n = digits(b, j);
    (n > 0).then_some(j + n)
}
fn letters(b: &[u8], i: usize) -> usize { b[i..].iter().take_while(|c| c.is_ascii_alphabetic()).count() }
fn at(b: &[u8], i: usize, c: u8) -> bool { b.get(i) == Some(&c) }
fn s(b: &[u8]) -> String { String::from_utf8_lossy(b).into_owned() }
/// gmatch: `m` tried at each place, from the end of a match on, else one byte further
fn gmatch<T>(b: &[u8], mut m: impl FnMut(usize) -> Option<(usize, T)>) -> Vec<T> {
    let (mut i, mut out) = (0, Vec::new());
    while i <= b.len() {
        match m(i) {
            Some((end, v)) => { out.push(v); i = if end > i { end } else { i + 1 } }
            None => i += 1,
        }
    }
    out
}
/// Lua's tonumber of an integer's text (one past i64: a float, never a key here)
fn num(b: &[u8]) -> Option<i64> { std::str::from_utf8(b).ok()?.parse().ok() }
/// math.floor(x + 0.5)
fn round(x: f64) -> i64 { (x + 0.5).floor() as i64 }

// ---- what a take keeps (S.spellings, S.written, S.crossed, S.looks, S.graces, S.voices, S.ornaments) ----

/// "(%-?%d+):(%d+):(%d)" -> { ["ppq:pitch"] = step }
pub fn spellings(text: &[u8]) -> HashMap<String, i64> {
    gmatch(text, |i| {
        let a = int_at(text, i)?;
        if !at(text, a, b':') { return None }
        let n = digits(text, a + 1);
        if n == 0 || !at(text, a + 1 + n, b':') { return None }
        let d = a + 2 + n;
        text.get(d).filter(|c| c.is_ascii_digit())?;
        Some((d + 1, (s(&text[i..a + 1 + n]), (text[d] - b'0') as i64)))
    }).into_iter().collect()
}
/// "(%-?%d+):(%d+):(%d+):(%d+)" -> { ["ppq:pitch"] = (written, played) }
pub fn written(text: &[u8]) -> HashMap<String, (i64, i64)> {
    gmatch(text, |i| {
        let a = int_at(text, i)?;
        let mut parts = Vec::new();
        let mut j = a;
        for _ in 0..3 {
            if !at(text, j, b':') { return None }
            let n = digits(text, j + 1);
            if n == 0 { return None }
            parts.push((j + 1, j + 1 + n));
            j += 1 + n;
        }
        let key = s(&text[i..parts[0].1]);
        Some((j, (key, (num(&text[parts[1].0..parts[1].1])?, num(&text[parts[2].0..parts[2].1])?))))
    }).into_iter().collect()
}
/// "(%-?%d+):(%-?%d)" -> { [ppq] = dir }
pub fn crossed(text: &[u8]) -> HashMap<i64, i64> {
    gmatch(text, |i| {
        let a = int_at(text, i)?;
        if !at(text, a, b':') { return None }
        let j = a + 1 + usize::from(at(text, a + 1, b'-'));
        text.get(j).filter(|c| c.is_ascii_digit())?;
        Some((j + 1, (num(&text[i..a])?, num(&text[a + 1..j + 1])?)))
    }).into_iter().collect()
}
/// "(%-?%d+)(/?2?):(%a+)" -> { ["ppq" or "ppq/2"...] = flags }
pub fn looks(text: &[u8]) -> HashMap<String, String> {
    gmatch(text, |i| {
        let mut j = int_at(text, i)?;
        if at(text, j, b'/') { j += 1 }
        if at(text, j, b'2') { j += 1 }
        if !at(text, j, b':') { return None }
        let n = letters(text, j + 1);
        if n == 0 { return None }
        Some((j + 1 + n, (s(&text[i..j]), s(&text[j + 1..j + 1 + n]))))
    }).into_iter().collect()
}
/// "(%-?%d+):(%a)" -> { [ppq] = kind }
pub fn graces(text: &[u8]) -> HashMap<i64, String> {
    gmatch(text, |i| {
        let a = int_at(text, i)?;
        if !at(text, a, b':') { return None }
        text.get(a + 1).filter(|c| c.is_ascii_alphabetic())?;
        Some((a + 2, (num(&text[i..a])?, s(&text[a + 1..a + 2]))))
    }).into_iter().collect()
}
/// C's white space, Lua's %s
fn space(c: u8) -> bool { matches!(c, b' ' | 9..=13) }
fn tokens(text: &[u8]) -> impl Iterator<Item = &[u8]> { text.split(|&c| space(c)).filter(|t| !t.is_empty()) }
/// "%S+" -> { [token] = true }
pub fn token_set(text: &[u8]) -> HashSet<String> { tokens(text).map(s).collect() }
/// "^(%-?%d+):(%a+):[%-%d]+:[%-%d]+:?(%-?%d*)" of each token -> { [ppq] = kind }, { [ppq] = end }
pub fn ornaments(text: &[u8]) -> (HashMap<i64, String>, HashMap<i64, i64>) {
    let (mut marks, mut ends) = (HashMap::new(), HashMap::new());
    let class = |t: &[u8], j: usize| t[j..].iter().take_while(|c| c.is_ascii_digit() || **c == b'-').count();
    for t in tokens(text) {
        let Some(a) = int_at(t, 0) else { continue };
        if !at(t, a, b':') { continue }
        let n = letters(t, a + 1);
        if n == 0 { continue }
        let mut j = a + 1 + n;
        let mut ok = true;
        for _ in 0..2 {
            if !at(t, j, b':') { ok = false; break }
            let m = class(t, j + 1);
            if m == 0 { ok = false; break }
            j += 1 + m;
        }
        if !ok { continue }
        if at(t, j, b':') { j += 1 }
        let e0 = j;
        if at(t, j, b'-') { j += 1 }
        j += digits(t, j);
        let Some(ppq) = num(&t[..a]) else { continue };
        marks.insert(ppq, s(&t[a + 1..a + 1 + n]));
        if j > e0 { if let Some(e) = num(&t[e0..j]) { ends.insert(ppq, e); } }
    }
    (marks, ends)
}

/// LY.index's keys: "ppq:pitch" by pitch, with their ppq
fn index(map: &HashMap<String, i64>) -> HashMap<i64, Vec<(String, i64)>> {
    let mut by: HashMap<i64, Vec<(String, i64)>> = HashMap::new();
    let mut keys: Vec<&String> = map.keys().collect();
    keys.sort();
    for k in keys {
        let b = k.as_bytes();
        let Some(a) = int_at(b, 0) else { continue };
        if !at(b, a, b':') || digits(b, a + 1) != b.len() - a - 1 || a + 1 == b.len() { continue }
        if let (Some(ks), Some(kp)) = (num(&b[..a]), num(&b[a + 1..])) { by.entry(kp).or_default().push((k.clone(), ks)); }
    }
    by
}
/// LY.near: the value kept for a note at s with pitch p: its own entry, else the nearest of its
/// pitch within tol that isn't another note's own
fn near(map: &HashMap<String, i64>, idx: &HashMap<i64, Vec<(String, i64)>>, s: f64, p: i64, tol: f64, taken: &HashSet<String>) -> Option<i64> {
    if let Some(v) = map.get(&format!("{}:{p}", round(s))) { return Some(*v) }
    let mut best: Option<(i64, f64)> = None;
    for (k, ks) in idx.get(&p).into_iter().flatten() {
        if taken.contains(k) { continue }
        let d = (*ks as f64 - s).abs();
        if d <= tol && best.is_none_or(|(_, bd)| d < bd) { best = Some((map[k], d)) }
    }
    best.map(|b| b.0)
}

// ---- the notes ----

/// a note as S.notes gives it (its take: the clip of item `item`; `index`: its MIDI note's)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SNote {
    pub item: i32, pub index: usize,
    pub s: i64, pub e: i64, pub p: i64, pub sel: bool,
    pub spell: Option<i64>, pub diff: Option<bool>, pub cross: Option<i64>, pub look: Option<String>,
    pub grace: Option<String>, pub orn: Option<String>, pub orn_end: Option<i64>, pub voice: Option<i64>,
    pub play_s: Option<i64>, pub play_e: Option<i64>, pub cuts: Option<Vec<i64>>,
    /// the second of two notes of a pitch in its voice (layer::TWIN)
    pub twin: bool,
    /// its MIDI note's velocity, as it plays (the MIDI lane's)
    pub vel: Option<i64>,
}

/// the notes a take leaves out as keyswitches (S.keyswitch_out): on these pitches, or these "ppq:pitch"
pub struct Keyswitches { pub pitches: HashSet<i64>, pub notes: HashSet<String> }

/// S.qn_of: a take's ticks to QN, as a line when REAPER's is one (no tempo change inside the
/// take's source), else asked of the host
fn qn_of<'a>(h: &'a dyn Host, clip: Clip) -> Box<dyn Fn(f64) -> f64 + 'a> {
    let q = |ppq: f64| h.clip_qn(clip, ppq).unwrap_or(0.0);
    let (q0, q1) = (q(0.0), q(3840000.0));
    let per = if q1 > q0 { 3840000.0 / (q1 - q0) } else { 0.0 };
    let whole = (per + 0.5).floor();
    let mid = q(1234567.0);
    if whole > 0.0 && (per - whole).abs() < 1e-6 && (q0 + 1234567.0 / whole - mid).abs() < 1e-9 {
        return Box::new(move |ppq| q0 + ppq / whole)
    }
    Box::new(move |ppq| h.clip_qn(clip, ppq).unwrap_or(0.0))
}

struct Raw { index: usize, sel: bool, muted: bool, s: f64, e: f64, pitch: i64, vel: i64, chan: i64, kp: i64 }

/// a track's notes (S.notes): each MIDI clip's in turn. `keyswitches`: a clip's keyswitch notes,
/// when it has any.
pub fn track_notes(h: &dyn Host, track: Track, keyswitches: &mut dyn FnMut(Clip) -> Option<Keyswitches>) -> Vec<SNote> {
    let mut out = Vec::new();
    for (item, clip) in h.track_items(track) {
        if h.clip_muted(clip) { continue }
        let Some((item_s, item_e)) = h.clip_span(clip) else { continue };
        let get = |k: &str| h.clip_get_bytes(clip, &format!("{EXT}{k}")).unwrap_or_default();
        let spelled = spellings(&get("spell"));
        let wmap = written(&get("written"));
        let cross = crossed(&get("cross"));
        let look = looks(&get("notation"));
        let grace = graces(&get("grace"));
        let (orns, orn_ends) = ornaments(&get("ornament"));
        let orn_notes = token_set(&get("ornnotes"));
        let ks = keyswitches(clip);
        let voices = token_set(&get("voice"));
        let qn = qn_of(h, clip);

        let mut raw: Vec<Raw> = Vec::new();
        let mut one: HashSet<i64> = HashSet::new();
        for (n, note) in h.notes(clip).into_iter().enumerate() {
            let (pitch, chan) = (note.pitch as i64, note.chan as i64);
            let at_key = format!("{}:{pitch}", round(note.start));
            let ks_out = ks.as_ref().is_some_and(|k| k.pitches.contains(&pitch) || k.notes.contains(&at_key));
            if orn_notes.contains(&at_key) || ks_out { continue }
            raw.push(Raw { index: n, sel: note.selected, muted: note.muted, s: note.start, e: note.end, pitch, vel: note.vel as i64, chan,
                           kp: layer::kp(pitch, chan) });
            if !layer::second(chan) { one.insert(round(note.start)); }
        }
        let look_at = |ppq: f64, chan: i64| -> Option<String> {
            let k = round(ppq);
            if !layer::second(chan) { return look.get(&k.to_string()).cloned() }
            look.get(&format!("{k}/2")).cloned().or_else(|| if one.contains(&k) { None } else { look.get(&k.to_string()).cloned() })
        };
        let tick = |x: f64| round(x * TPQ as f64);
        let add = |out: &mut Vec<SNote>, sppq: f64, eppq: f64, mut n: SNote| {
            let s0 = qn(sppq);
            let e0 = qn(eppq).min(item_e);
            if s0 >= item_s - 1e-9 && s0 < item_e && s0 >= 0.0 {
                n.item = item;
                n.s = tick(s0);
                n.e = tick(e0);
                n.orn_end = n.orn_end.map(|e| tick(qn(e as f64)));
                out.push(n);
            }
        };
        let cuts_at = |rec: &Rec| -> Option<Vec<i64>> {
            let (s0, e0) = (tick(qn(rec.s)), tick(qn(rec.s + rec.len)));
            let c: Vec<i64> = rec.cuts.iter().flatten().map(|&c| tick(qn(rec.s + c))).filter(|&t| t > s0 && t < e0).collect();
            (!c.is_empty()).then_some(c)
        };
        let stol = notes::tolerance(h, clip) / 2.0;
        let sidx = index(&spelled);
        let mut taken: HashSet<String> = HashSet::new();
        let recs = notes::read_layer(h, clip);
        match &recs {
            Some(recs) => for r in recs { taken.insert(format!("{}:{}", round(r.s), r.p)); },
            None => for r in &raw { taken.insert(format!("{}:{}", round(r.s), r.kp)); },
        }
        let spelling = |s: f64, p: i64| near(&spelled, &sidx, s, p, stol, &taken);
        let wr_of = |r: &Raw| wmap.get(&format!("{}:{}", round(r.s), r.kp)).copied();
        let voice_of = |r: &Raw| if layer::second(r.chan) { Some(2) } else if voices.contains(&format!("{}:{}", round(r.s), r.pitch)) { Some(2) } else { None };
        // (a note in the score as the MIDI has it: a staccato note the editor shortened, its written length)
        let as_it_is = |out: &mut Vec<SNote>, r: &Raw| {
            let mut eppq = r.e;
            if let Some((w, p)) = wr_of(r) { if ((eppq - r.s) - p as f64).abs() < 1.0 { eppq = r.s + w as f64 } }
            let key = round(r.s);
            add(out, r.s, eppq, SNote {
                index: r.index, p: r.pitch, sel: r.sel, spell: spelling(r.s, r.pitch), cross: cross.get(&key).copied(),
                look: look_at(r.s, r.chan), grace: grace.get(&key).cloned(), orn: orns.get(&key).cloned(),
                orn_end: orn_ends.get(&key).copied(), voice: voice_of(r), twin: layer::twin(r.chan), vel: Some(r.vel), ..Default::default()
            });
        };
        let Some(recs) = recs else {
            for r in raw.iter().filter(|r| !r.muted) { as_it_is(&mut out, r) }
            continue;
        };
        let rec_keys: Vec<(f64, i64)> = recs.iter().map(|r| (r.s, r.p)).collect();
        let raw_keys: Vec<(f64, i64)> = raw.iter().map(|r| (r.s, r.kp)).collect();
        let matched = layer::match_records(&rec_keys, &raw_keys, notes::tolerance(h, clip));
        let mut midi_of: HashMap<usize, usize> = HashMap::new();
        for (k, m) in matched.iter().enumerate() { if let Some(ri) = m { midi_of.insert(*ri, k); } }
        // (a played note stops at the next one of its pitch at the latest)
        let mut next_of: HashMap<usize, usize> = HashMap::new();
        let mut by_pitch: HashMap<i64, Vec<usize>> = HashMap::new();
        for (i, r) in recs.iter().enumerate() { by_pitch.entry(r.p).or_default().push(i) }
        for list in by_pitch.values_mut() {
            list.sort_by(|&a, &b| recs[a].s.total_cmp(&recs[b].s));
            for w in list.windows(2) { next_of.insert(w[0], w[1]); }
        }
        for (i, rec) in recs.iter().enumerate() {
            let Some(&k) = midi_of.get(&i) else { continue };   // (a record whose note was deleted in the MIDI: gone)
            let r = &raw[k];
            let mut expect = match wr_of(r) { Some((w, p)) if (w as f64 - rec.len).abs() < 1.0 => p as f64, _ => rec.len };
            if let Some(&nx) = next_of.get(&i) { expect = expect.min(recs[nx].s - rec.s) }
            let diff = r.muted || (r.s - rec.s).abs() >= 1.0 || ((r.e - r.s) - expect).abs() >= 1.0
                       || rec.vel.is_some_and(|v| r.vel as f64 != v);
            let (play_s, play_e) = if diff && !r.muted { (Some(tick(qn(r.s))), Some(tick(qn(r.e)))) } else { (None, None) };
            let (ks, kr) = (round(rec.s), round(r.s));
            add(&mut out, rec.s, rec.s + rec.len, SNote {
                index: r.index, p: r.pitch, sel: r.sel, spell: spelling(rec.s, r.pitch), diff: Some(diff),
                cross: cross.get(&ks).or_else(|| cross.get(&kr)).copied(),
                look: look_at(rec.s, r.chan).or_else(|| look_at(r.s, r.chan)),
                grace: grace.get(&kr).cloned(),
                orn: orns.get(&ks).or_else(|| orns.get(&kr)).cloned(),
                orn_end: orn_ends.get(&ks).or_else(|| orn_ends.get(&kr)).copied(),
                voice: voice_of(r), play_s, play_e, cuts: cuts_at(rec), twin: layer::twin(r.chan), vel: Some(r.vel), ..Default::default()
            });
        }
        for (k, r) in raw.iter().enumerate() {                  // (a note added in the MIDI: in the score as it is)
            if matched[k].is_none() && !r.muted { as_it_is(&mut out, r) }
        }
    }
    out
}

/// the notes as a Lua chunk: "return { { item =, index =, s =, e =, p =, sel =, ... }, ... }"
pub fn notes_lua(notes: &[SNote]) -> String {
    let mut out = String::from("return {");
    for n in notes {
        let _ = write!(out, "{{item={},index={},s={},e={},p={},sel={}", n.item, n.index, n.s, n.e, n.p, n.sel);
        let mut int = |k: &str, v: Option<i64>| if let Some(v) = v { let _ = write!(out, ",{k}={v}"); };
        int("spell", n.spell); int("cross", n.cross); int("orn_end", n.orn_end); int("voice", n.voice);
        int("play_s", n.play_s); int("play_e", n.play_e); int("vel", n.vel);
        for (k, v) in [("look", &n.look), ("grace", &n.grace), ("orn", &n.orn)] {
            if let Some(v) = v { let _ = write!(out, ",{k}=\"{v}\""); }       // (letters only)
        }
        if let Some(d) = n.diff { let _ = write!(out, ",diff={d}"); }
        if n.twin { out.push_str(",twin=true"); }
        if let Some(c) = &n.cuts {
            out.push_str(",cuts={");
            for (i, t) in c.iter().enumerate() { if i > 0 { out.push(',') } let _ = write!(out, "{t}"); }
            out.push('}');
        }
        out.push_str("},");
    }
    out.push('}');
    out
}

// ---- a track's CC lanes (S.ccs) ----

/// the articulation lanes (np.lua's CC_LENGTH, CC_TENUTO, CC_ACCENT, CC_TREMOLO): each item starts
/// them at 0, before its own events there (an articulation left on at an item's end isn't the next's)
const ARTIC_LANES: [i64; 4] = [15, 24, 25, 102];
/// np.lua's CC_LEGATO: on channel 2 too it is everyone's (a slur isn't voice 2's own)
const CC_LEGATO: i64 = 19;

/// a notation event of a clip's view, as ScoreCore_LanesView gives them (lanes::Stage's: notation,
/// not muted, a controller)
pub struct ViewEv { pub index: usize, pub ppq: f64, pub chan: i32, pub cc: i32, pub v: i32, pub shape: i32, pub differs: bool }

/// a CC event in ticks: an item's reset (v 0, no id), or an event with its clip (by its item's
/// index) and its index there (the view's with the notation lanes, else the MIDI's)
#[derive(Clone, Copy)]
pub struct CcEv { pub t: i64, pub v: i64, pub shape: i64, pub reset: bool, pub repeated: bool, pub item: i32, pub index: usize }

/// what S.ccs reads of a track: its lanes (by CC), channel 2's apart (voice 2's own markings), and
/// what it found on the way: whether a take has markings and no MIDI profile to play them, the
/// notation events whose MIDI differs (Core::lane_diffs: their CC and tick)
#[derive(Default)]
pub struct TrackCcs {
    pub main: std::collections::BTreeMap<i64, Vec<CcEv>>,
    pub v2: std::collections::BTreeMap<i64, Vec<CcEv>>,
    pub no_profile: bool,
    pub diffs: Vec<(i64, i64)>,
}

/// S.cc_order: by time; at one time an item's reset before its events
pub(crate) fn cc_order(a: &CcEv, b: &CcEv) -> bool { if a.t != b.t { a.t < b.t } else { a.reset && !b.reset } }

/// a track's CC events (S.ccs) for the CCs in `wanted`: each MIDI clip's (not a muted item's)
/// inside its item. With the notation lanes on (`lanes`: those its takes keep; None: off, the
/// MIDI's CCs read), `view` gives a clip's notation events and whether its instrument has no MIDI
/// profile. An error where the Lua's fails (a marking's repeat whose place isn't a number, met
/// before one that matches).
pub fn track_ccs(h: &dyn Host, track: Track, wanted: &[i64], lanes: Option<&[i64]>,
                 view: &mut dyn FnMut(Clip, &[i64]) -> (Vec<ViewEv>, bool)) -> Result<TrackCcs, String> {
    let mut out = TrackCcs::default();
    let tick = |q: f64| round(q * TPQ as f64);
    for (item, clip) in h.track_items(track) {
        if h.clip_muted(clip) { continue }
        let Some((item_s, item_e)) = h.clip_span(clip) else { continue };
        let repeats = crate::codes::mark_repeats(&h.clip_get(clip, &format!("{EXT}mark_repeats")).unwrap_or_default());
        // (N.mark_repeat_at: the first of its CC within half a tick; a place that isn't a number
        // there fails, as the Lua's arithmetic on nil does)
        let repeat_at = |cc: i64, ppq: f64| -> Result<bool, String> {
            for r in &repeats {
                if r.cc != cc as f64 { continue }
                match r.ppq {
                    None => return Err(format!("source: a mark repeat of CC {cc} without a place")),
                    Some(p) if (p - ppq).abs() < 0.5 => return Ok(true),
                    Some(_) => {}
                }
            }
            Ok(false)
        };
        let t0 = tick(item_s);
        for num in ARTIC_LANES {
            if wanted.contains(&num) {
                for lanes in [&mut out.main, &mut out.v2] {
                    lanes.entry(num).or_default().push(CcEv { t: t0, v: 0, shape: 0, reset: true, repeated: false, item: -1, index: 0 });
                }
            }
        }
        let add = |out: &mut TrackCcs, num: i64, chan: i32, ppq: f64, v: i64, shape: i64, index: usize| -> Result<(), String> {
            let q = h.clip_qn(clip, ppq).unwrap_or(0.0);
            if q >= item_s - 1e-9 && q < item_e {
                let repeated = repeat_at(num, ppq)?;
                let lanes = if chan == 1 && num != CC_LEGATO { &mut out.v2 } else { &mut out.main };
                lanes.entry(num).or_default().push(CcEv { t: tick(q), v, shape, reset: false, repeated, item, index });
            }
            Ok(())
        };
        match lanes.map(|l| view(clip, l)) {
            Some((events, none)) => {
                if !events.is_empty() && none { out.no_profile = true }
                for e in events {
                    let num = e.cc as i64;
                    if !wanted.contains(&num) { continue }
                    add(&mut out, num, e.chan, e.ppq, e.v as i64, e.shape as i64, e.index)?;
                    if e.differs { out.diffs.push((num, tick(h.clip_qn(clip, e.ppq).unwrap_or(0.0)))) }
                }
            }
            None => for c in h.ccs(clip) {
                let num = c.msg2 as i64;
                if c.muted || c.chanmsg != 0xB0 || !wanted.contains(&num) { continue }
                add(&mut out, num, c.chan, c.ppq, c.msg3 as i64, c.shape as i64, c.index as usize)?;
            },
        }
    }
    for lanes in [&mut out.main, &mut out.v2] {
        for list in lanes.values_mut() { crate::util::lua_sort(list, cc_order) }
    }
    Ok(out)
}

/// the lanes as a Lua chunk: "return { lanes = { [cc] = { { t =, v =, shape =, repeated =, item
/// =, index = } or { t =, v = 0, shape = 0, reset = true }, ... } }, v2 = { ... } }"
pub fn ccs_lua(c: &TrackCcs) -> String {
    let mut out = String::from("return {");
    for (name, lanes) in [("lanes", &c.main), ("v2", &c.v2)] {
        let _ = write!(out, "{name}={{");
        for (num, list) in lanes {
            let _ = write!(out, "[{num}]={{");
            for e in list {
                if e.reset {
                    let _ = write!(out, "{{t={},v=0,shape=0,reset=true}},", e.t);
                } else {
                    let _ = write!(out, "{{t={},v={},shape={},repeated={},item={},index={}}},", e.t, e.v, e.shape, e.repeated, e.item, e.index);
                }
            }
            out.push_str("},");
        }
        out.push_str("},");
    }
    out.push('}');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_values_read_as_the_lua_patterns_do() {
        let sp = spellings(b"120:60:3 -0:61:45 007:62:1 x:1:2 5:6:");
        assert_eq!(sp.get("120:60"), Some(&3));
        assert_eq!(sp.get("-0:61"), Some(&4), "one digit: the rest left");
        assert_eq!(sp.get("007:62"), Some(&1), "keys as written");
        assert_eq!(sp.len(), 3);
        assert_eq!(written(b"0:60:480:240 1:2:3"), HashMap::from([("0:60".to_string(), (480, 240))]));
        assert_eq!(crossed(b"480:-1 960:1 x:1 12:-x"), HashMap::from([(480, -1), (960, 1)]));
        assert_eq!(looks(b"480/2:ud 960:b 4802:n 7/:j"),
                   HashMap::from([("480/2".into(), "ud".into()), ("960".into(), "b".into()), ("4802".into(), "n".into()), ("7/".into(), "j".into())]));
        assert_eq!(graces(b"480:ab -3:p"), HashMap::from([(480, "a".into()), (-3, "p".into())]));
        let (m, e) = ornaments(b"480:tr:60:62:960 0:mord:1:2 x:tr:1:2 5:tr:1:2:- 9:tr:1");
        assert_eq!(m, HashMap::from([(480, "tr".into()), (0, "mord".into()), (5, "tr".into())]));
        assert_eq!(e, HashMap::from([(480, 960)]), "a trill line's end; '-' alone none");
        assert_eq!(token_set(b" a\tb\n a "), HashSet::from(["a".into(), "b".into()]));
    }

    #[test]
    fn a_spelling_near_its_note() {
        let map = HashMap::from([("100:60".to_string(), 2), ("130:60".to_string(), 5), ("90:62".to_string(), 1)]);
        let idx = index(&map);
        let none = HashSet::new();
        assert_eq!(near(&map, &idx, 100.2, 60, 60.0, &none), Some(2), "its own");
        assert_eq!(near(&map, &idx, 125.0, 60, 60.0, &none), Some(5), "the nearest");
        assert_eq!(near(&map, &idx, 125.0, 60, 60.0, &HashSet::from(["130:60".to_string()])), Some(2), "not another note's own");
        assert_eq!(near(&map, &idx, 300.0, 60, 60.0, &none), None, "none within the tolerance");
    }
}
