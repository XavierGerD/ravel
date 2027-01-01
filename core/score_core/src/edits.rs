//! The edits (score/edit.lua's, ported one by one), on the core's stage
//! of the notes (notes.rs) and what the takes keep for the score. So far the notes' first group:
//! delete, transpose, move by steps of the key, accidentals, respell, voice, cross-staff and add an
//! interval (E.delete, E.transpose, E.move_steps, E.set_accidental, E.respell, E.set_voice,
//! E.cross, E.add_interval); then the lengths and ties: a note value, a tied note's piece's value
//! or deletion, tie, untie (E.set_duration, E.set_piece_duration, E.delete_piece, E.tie, E.untie);
//! then inserting notes: a rest over a span (clear_span: E.insert_rest, and a typed note's or a
//! paste's), a note typed or clicked in, a grace note, grace notes before the selected notes, a
//! tuplet (E.insert_note, E.insert_grace, E.add_grace, E.make_tuplet); then a copied staff pasted
//! (copy, a reader, outside any edit; paste); then the rest of the group: the
//! chords' notation flags (E.flip_articulations, E.set_look, E.set_beam_stems), a deleted rest's
//! gap closed (E.close_gap: its CCs moved too) and an earlier project's voice lists moved onto
//! channel 2 (E.voices_to_channels). The item a new note goes in is chosen here too (take_for).
//!
//! A longer value may need its item longer (edit.lua's fit_item, and a tie into the next item):
//! those extensions come back with the writes too, made after them, and the edit reads its items'
//! ends as they leave them.
//!
//! An edit runs inside an undo step (desk.rs's undo: its notes staged, written back when it ends, with the slurs, ornaments and let rings timed again). It reads the selection itself (as
//! E.selected does), changes the staged notes through an `Env` (the stage, and what edit.lua's
//! `reaper` table does beside it: the notation lanes' view touched when a take is first staged, the
//! take sorted, its notes unselected), and reads and writes the takes' stored values through the
//! host it's given: a `score_host::Staged` one, whose writes are then made where the undo and what
//! the editor keeps of REAPER's data see them. What an edit means a note to be written as
//! (edit.lua's intend) comes back too, for the layer written when the edit ends.
//!
//! The Lua's step for step, its patterns read as `string.gmatch` reads them (take.rs's readers),
//! keys and numbers written as its `..` and `%d` write them.

use std::collections::{HashMap, HashSet};

use score_host::{Clip, Host, Track};

use crate::layer;
use crate::notes::{self, Rec, Stage};
use crate::project::key as lua_key;
use crate::take;
use crate::theory::{self, STEP_FIFTHS, STEP_PC};
use crate::track::{tonumber, Num};
use crate::util::{idiv, imod, lua_sort};

pub(crate) mod cc;
pub(crate) mod dynamics;
pub mod humanize;
pub mod import;
pub(crate) mod push;
pub mod quantize;
pub(crate) mod tempo;
pub mod split;
pub mod tracks;
pub(crate) mod retime;

pub const VOICE_KEY: &str = "ScoreEditor.voice";
pub const CROSS_KEY: &str = "ScoreEditor.cross";
pub const SPELL_KEY: &str = "ScoreEditor.spell";

/// what an edit works on beside the host: the notes' stages, and what edit.lua's `reaper` table
/// does with them
pub trait Env {
    /// a take's stage, made the first time (its notation lanes' view touched first: LN.touch)
    fn stage(&mut self, clip: Clip) -> &mut Stage;
    /// a take's stage, if the edit has one yet
    fn staged(&self, clip: Clip) -> Option<&Stage>;
    /// MIDI_Sort: the stage, the notation lanes' view, the take
    fn sort(&mut self, clip: Clip);
    /// MIDI_SelectAll: the stage's notes, then the take's own (its CCs too)
    fn select_all(&mut self, clip: Clip, sel: bool);
    /// MIDI_InsertNote (the stage's)
    #[allow(clippy::too_many_arguments)]
    fn insert(&mut self, clip: Clip, sel: bool, muted: bool, s: f64, e: f64, chan: i32, pitch: i32, vel: i32, nosort: bool);
    /// whether the take's CCs are the notation lanes' view (LN.of: on), else its MIDI's
    fn lanes_on(&self, clip: Clip) -> bool;
    /// one controller's events on one side of a take's view (LN.lane, the lanes on): (index, ppq,
    /// value), in time order
    fn view_lane(&mut self, clip: Clip, cc: i32, chan2: bool) -> Vec<(usize, f64, i32)>;
    /// the take's instrument's Shorten rule (the staccato lane's value -> the share played:
    /// the profile's Shorten rules); None before the editor gives the profiles' folders
    fn shorten(&mut self, clip: Clip) -> Option<Vec<(i64, f64)>>;
    /// the tremolos the take's instrument plays as repeated notes: strokes, how far apart (QN; 0: unmeasured;
    /// link.rs's repeat_rates); none with the lanes off
    fn repeats(&mut self, _clip: Clip) -> Vec<(i64, f64)> { Vec::new() }
    /// the take's CC-type events' places (ppq), in their order: the notation lanes' view's when
    /// they're on (LN.count, LN.get), else its MIDI's
    fn cc_places(&mut self, clip: Clip) -> Vec<f64>;
    /// the CC-type event at `index` moved to `ppq`, not sorted (MIDI_SetCC: the view's when the
    /// lanes are on, else the take's)
    fn cc_move(&mut self, clip: Clip, index: usize, ppq: f64);
    /// the take's own CC-type events, in their order (the notation lanes off: MIDI_GetCC and
    /// MIDI_GetCCShape)
    fn midi_ccs(&mut self, clip: Clip) -> Vec<score_host::Cc>;
    /// a controller's event added at ppq, not sorted (MIDI_InsertCC: the notation lanes' view when
    /// they're on, else the take's)
    fn cc_insert(&mut self, clip: Clip, ppq: f64, chan: i32, cc: i32, value: i32);
    /// the CC-type event at `index` taken out (MIDI_DeleteCC, as cc_insert)
    fn cc_delete(&mut self, clip: Clip, index: usize);
    /// the shape of the CC-type event at `index` (MIDI_GetCCShape, as cc_insert); 0 when there's none
    fn cc_shape(&mut self, clip: Clip, index: usize) -> i32;
    /// the shape of the CC-type event at `index` set, its tension 0, not sorted (MIDI_SetCCShape)
    fn cc_set_shape(&mut self, clip: Clip, index: usize, shape: i32);
    /// whether the markings' note playback is written for a take (LN.notes_played: the notation
    /// lanes off, or its instrument's profile says so: note_timing)
    fn notes_played(&mut self, clip: Clip) -> bool;
    /// a take the edit found or made itself (not given): its notation lanes (LN.of's list; None:
    /// off), as a take given has them
    fn give(&mut self, _clip: Clip, _lanes: Option<Vec<u8>>) {}
    /// a take's notation lanes' view written to its MIDI now, during the edit (its MIDI about to be
    /// read whole: edit.lua's MIDI_GetAllEvts, LN.commit); nothing with the lanes off
    fn lanes_commit(&mut self, _clip: Clip) {}
    /// a take's MIDI about to be replaced whole (edit.lua's MIDI_SetAllEvts, LN.replaced): its
    /// notation lanes made from the new MIDI when the edit ends; nothing with the lanes off
    fn lanes_replaced(&mut self, _clip: Clip) {}
}

/// what an edit means a note to be written as (edit.lua's intend: any of its record's start,
/// written pitch, written length, velocity, tie cuts), by its take (in the takes given), "ppq:pitch"
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Intend { pub t: usize, pub key: String, pub s: Option<f64>, pub p: Option<f64>, pub len: Option<f64>, pub vel: Option<f64>, pub cuts: Option<Vec<f64>> }
impl Intend {
    /// a written length alone
    fn len(t: usize, key: String, len: f64) -> Intend { Intend { t, key, len: Some(len), ..Intend::default() } }
}

/// an item made longer (edit.lua's set_item_end): its take's (in the takes given) to end at QN
/// `stop`; unloop: B_LOOPSRC off first (fit_item's)
#[derive(Clone, Debug, PartialEq)]
pub struct Fit { pub t: usize, pub stop: f64, pub unloop: bool }

/// a selected note (E.selected's): its take (in the takes given), index, ticks, pitch, channel,
/// velocity, and where it starts and ends in QN
#[derive(Clone, Debug)]
pub struct Sel { pub t: usize, pub index: usize, pub s: f64, pub e: f64, pub pitch: i64, pub chan: i64, pub vel: i64, pub qs: f64, pub qe: f64 }

/// a value given for each selected note (a function of the Lua's: the key at each note), by
/// (take, index)
pub type PerNote = HashMap<(usize, usize), Option<f64>>;

fn round(x: f64) -> i64 { (x + 0.5).floor() as i64 }
/// "ppq:pitch" of a note in the written maps (its start rounded, its key pitch: LY.kp)
fn note_key(s: f64, pitch: i64, chan: i64) -> String { format!("{}:{}", round(s), layer::kp(pitch, chan)) }
fn get(h: &dyn Host, clip: Clip, key: &str) -> Vec<u8> { h.clip_get_bytes(clip, key).unwrap_or_default() }
/// Lua's `%d` of math.floor(x + 0.5): an error where it has no integer
fn int(x: f64) -> Result<i64, String> {
    let r = (x + 0.5).floor();
    if r.is_finite() && (-9.2e18..9.2e18).contains(&r) { Ok(r as i64) } else { Err(format!("edits: {x} has no integer representation")) }
}
fn spell_as(pitch: i64, step: i64) -> Result<Option<(i64, i64)>, String> {
    if !(0..7).contains(&step) { return Err(format!("edits: no step {step}")) }
    Ok(theory::spell_as(pitch, step))
}
fn clamp_pitch(p: i64) -> i64 { p.clamp(0, 127) }

// ---- the selection (E.selected) ----

/// the selected notes of the takes, in time order (then by pitch, Lua's sort: equal ones as it
/// leaves them), read from their stages where the edit has them, else from the takes
pub fn selected(h: &dyn Host, env: &dyn Env, takes: &[Clip]) -> Vec<Sel> {
    let mut out = Vec::new();
    for (t, &clip) in takes.iter().enumerate() {
        let notes: Vec<(bool, f64, f64, i64, i64, i64)> = match env.staged(clip) {
            Some(st) => st.notes.iter().map(|n| (n.sel, n.s, n.e, n.chan as i64, n.pitch as i64, n.vel as i64)).collect(),
            None => h.notes(clip).iter().map(|n| (n.selected, n.start, n.end, n.chan as i64, n.pitch as i64, n.vel as i64)).collect(),
        };
        for (index, &(sel, s, e, chan, pitch, vel)) in notes.iter().enumerate() {
            if !sel { continue }
            let qs = h.clip_qn(clip, s).unwrap_or(0.0);
            let qe = h.clip_qn(clip, e).unwrap_or(0.0);
            out.push(Sel { t, index, s, e, pitch, chan, vel, qs, qe });
        }
    }
    lua_sort(&mut out, |a, b| if a.qs != b.qs { a.qs < b.qs } else { a.pitch < b.pitch });
    out
}

/// each take once, in the notes' order, sorted (edit.lua's sort_takes)
fn sort_takes(env: &mut dyn Env, takes: &[Clip], notes: &[Sel]) {
    let mut seen = Vec::new();
    for n in notes {
        if !seen.contains(&n.t) { seen.push(n.t); env.sort(takes[n.t]); }
    }
}

// ---- written lengths (edit.lua's staccato_map, written_map, written_save) ----

/// a take's written lengths ("ppq:pitch" -> (written, played)), and with a written layer its
/// notes' records by "ppq:pitch" (layer_of)
struct WMap { map: HashMap<String, (f64, f64)>, lay: Option<HashMap<String, Rec>> }

fn staccato_map(h: &dyn Host, clip: Clip) -> HashMap<String, (f64, f64)> {
    take::written(&get(h, clip, notes::WRITTEN_KEY)).into_iter()
        .map(|(k, (w, p))| (String::from_utf8_lossy(&k).into_owned(), (w.map_or(0.0, Num::f), p.map_or(0.0, Num::f))))
        .collect()
}
fn written_map(h: &dyn Host, env: &mut dyn Env, clip: Clip) -> WMap {
    layered(h, clip, || env.stage(clip).notes.iter().map(|n| (n.s, n.pitch as i64, n.chan as i64)).collect())
}
/// a take's written map, its notes (start, pitch, channel) read only where it has a written layer
fn layered(h: &dyn Host, clip: Clip, notes: impl FnOnce() -> Vec<(f64, i64, i64)>) -> WMap {
    let map = staccato_map(h, clip);
    let mut lay = None;
    if let Some(recs) = notes::read_layer(h, clip).filter(|r| !r.is_empty()) {
        let all = notes();
        let ns: Vec<(f64, i64)> = all.iter().map(|&(s, p, c)| (s, layer::kp(p, c))).collect();
        let keys: Vec<String> = all.iter().map(|&(s, p, c)| note_key(s, p, c)).collect();
        let rk: Vec<(f64, i64)> = recs.iter().map(|r| (r.s, r.p)).collect();
        let m = layer::match_records(&rk, &ns, notes::reach(h, clip));
        let mut l = HashMap::new();
        for (i, k) in keys.into_iter().enumerate() {
            if let Some(ri) = m[i] { l.insert(k, recs[ri].clone()); }
        }
        lay = Some(l);
    }
    WMap { map, lay }
}
/// written back: the entries of notes that still play as kept, and are shorter than written
fn written_save(h: &dyn Host, env: &mut dyn Env, clip: Clip, m: &WMap) -> Result<(), String> {
    let mut live: HashMap<String, f64> = HashMap::new();
    for n in &env.stage(clip).notes { live.insert(note_key(n.s, n.pitch as i64, n.chan as i64), n.e - n.s); }
    let mut parts = Vec::new();
    for (k, &(w, p)) in &m.map {
        if let Some(&l) = live.get(k) {
            if (l - p).abs() < 1.0 && (w - p).abs() >= 1.0 { parts.push(format!("{k}:{}:{}", int(w)?, int(p)?)); }
        }
    }
    parts.sort();
    h.clip_set(clip, notes::WRITTEN_KEY, &parts.join(" "));
    Ok(())
}
/// the written maps an edit loads (edit.lua's written_maps: get loads a take's once, save writes
/// them all back)
#[derive(Default)]
struct WMaps(Vec<(Clip, WMap)>);
impl WMaps {
    fn get(&mut self, h: &dyn Host, env: &mut dyn Env, clip: Clip) -> &mut WMap {
        let i = match self.0.iter().position(|(c, _)| *c == clip) {
            Some(i) => i,
            None => { let m = written_map(h, env, clip); self.0.push((clip, m)); self.0.len() - 1 }
        };
        &mut self.0[i].1
    }
    fn save(&self, h: &dyn Host, env: &mut dyn Env) -> Result<(), String> {
        for (clip, m) in &self.0 { written_save(h, env, *clip, m)?; }
        Ok(())
    }
}
/// a note's written length: a staccato note's from the map, else its own
fn staccato_written(m: &WMap, s: f64, e: f64, pitch: i64, chan: i64) -> f64 {
    match m.map.get(&note_key(s, pitch, chan)) { Some(&(w, p)) if ((e - s) - p).abs() < 1.0 => w, _ => e - s }
}
/// a selected note's written length (with a written layer: its record's)
fn written_of(m: &WMap, n: &Sel) -> f64 {
    match m.lay.as_ref().and_then(|l| l.get(&note_key(n.s, n.pitch, n.chan))) {
        Some(r) => r.len,
        None => staccato_written(m, n.s, n.e, n.pitch, n.chan),
    }
}
/// where a note of a take ends as written (ppq): its written layer's record's length,
/// else a staccato note's kept one, else its own; `notes`, the take's (start, pitch, channel), read
/// only where it has a written layer
pub(crate) fn written_end(h: &dyn Host, clip: Clip, notes: impl FnOnce() -> Vec<(f64, i64, i64)>, s: f64, e: f64, pitch: i64, chan: i64) -> f64 {
    let m = layered(h, clip, notes);
    s + written_of(&m, &Sel { t: 0, index: 0, s, e, pitch, chan, vel: 0, qs: 0.0, qe: 0.0 })
}
/// where a selected note is written (ppq): its record's start, else its own
fn written_start(h: &dyn Host, env: &mut dyn Env, clip: Clip, n: &Sel) -> f64 {
    let m = written_map(h, env, clip);
    m.lay.as_ref().and_then(|l| l.get(&note_key(n.s, n.pitch, n.chan))).map_or(n.s, |r| r.s)
}

/// the selected notes' written lengths follow them to new pitches, and a voice-2 note stays in
/// voice 2 (edit.lua's carry_written)
fn carry_written(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], notes: &[Sel], new_pitch: &[i64], homes: &[Rehomed]) -> Result<(), String> {
    let mut maps = WMaps::default();
    let mut moved = Vec::with_capacity(notes.len());
    for n in notes {
        let k = note_key(n.s, n.pitch, n.chan);
        moved.push(maps.get(h, env, takes[n.t]).map.remove(&k));
    }
    // (...and those of notes put on another channel, their pitch the same)
    let alone: Vec<Option<(f64, f64)>> = homes.iter().map(|x| {
        if x.moved.is_some() { None } else { maps.get(h, env, takes[x.t]).map.remove(&note_key(x.s, x.pitch, x.from)) }
    }).collect();
    for (x, v) in homes.iter().zip(alone) { if let Some(v) = v { maps.get(h, env, takes[x.t]).map.insert(note_key(x.s, x.pitch, x.to), v); } }
    let chan = |i: usize| homes.iter().find(|x| x.moved == Some(i)).map_or(notes[i].chan, |x| x.to);
    for (i, n) in notes.iter().enumerate() {
        if let Some(v) = moved[i] { maps.get(h, env, takes[n.t]).map.insert(note_key(n.s, new_pitch[i], chan(i)), v); }
    }
    maps.save(h, env)?;
    // (the voice-2 list of earlier projects, "ppq:pitch": "+" marks one added after every removal,
    // as notes may swap pitches)
    let mut sets: Vec<(usize, HashSet<Vec<u8>>)> = Vec::new();
    let mut changed: Vec<usize> = Vec::new();
    for (i, n) in notes.iter().enumerate() {
        let k = match sets.iter().position(|(t, _)| *t == n.t) {
            Some(k) => k,
            None => { sets.push((n.t, voice_read(h, takes[n.t]))); sets.len() - 1 }
        };
        let s0 = round(n.s);
        let (old, new) = (format!("{s0}:{}", n.pitch).into_bytes(), format!("{s0}:{}", new_pitch[i]).into_bytes());
        let set = &mut sets[k].1;
        if set.contains(&old) && old != new {
            set.remove(&old);
            set.insert([b"+".as_slice(), new.as_slice()].concat());
            if !changed.contains(&n.t) { changed.push(n.t) }
        }
    }
    for t in changed {
        let set = &sets.iter().find(|(x, _)| *x == t).expect("read above").1;
        let mut parts: Vec<Vec<u8>> = set.iter().map(|k| k.strip_prefix(b"+").unwrap_or(k).to_vec()).collect();
        parts.sort();
        h.clip_set(takes[t], VOICE_KEY, &String::from_utf8_lossy(&parts.join(&b' ')));
    }
    Ok(())
}

// ---- cross-staff chords (edit.lua's cross_map, cross_save) ----

type CrossMap = Vec<(take::Key, Num)>;
fn cross_map(h: &dyn Host, clip: Clip) -> CrossMap { take::crossed(&get(h, clip, CROSS_KEY)) }
fn cross_set(map: &mut CrossMap, k: i64, v: Num) {
    let key = take::Key(Num::I(k));
    match map.iter_mut().find(|(o, _)| *o == key) { Some(e) => e.1 = v, None => map.push((key, v)) }
}
fn tostring(n: Num) -> String {
    let mut s = String::new();
    n.lua(&mut s);
    s
}
/// written back where it changed: the crossings of chords still there
fn cross_save(h: &dyn Host, env: &mut dyn Env, clip: Clip, map: &CrossMap) {
    let starts: HashSet<i64> = env.stage(clip).notes.iter().map(|n| round(n.s)).collect();
    let mut parts = Vec::new();
    for (k, d) in map {
        if let Num::I(kv) = k.0 {
            if d.f() != 0.0 && starts.contains(&kv) { parts.push(format!("{kv}:{}", tostring(*d))); }
        }
    }
    parts.sort();
    let now = parts.join(" ");
    if now.as_bytes() != get(h, clip, CROSS_KEY).as_slice() { h.clip_set(clip, CROSS_KEY, &now); }
}

// ---- voices (edit.lua's voice_read, voice_save) ----

fn voice_read(h: &dyn Host, clip: Clip) -> HashSet<Vec<u8>> { take::voices(&get(h, clip, VOICE_KEY)).into_iter().collect() }
fn voice_save(h: &dyn Host, env: &mut dyn Env, clip: Clip, set: &HashSet<Vec<u8>>) {
    let alive: HashSet<Vec<u8>> = env.stage(clip).notes.iter().map(|n| format!("{}:{}", round(n.s), n.pitch).into_bytes()).collect();
    let mut parts: Vec<&Vec<u8>> = set.iter().filter(|k| alive.contains(*k)).collect();
    parts.sort();
    let v: Vec<u8> = parts.iter().map(|k| k.as_slice()).collect::<Vec<_>>().join(&b' ');
    h.clip_set(clip, VOICE_KEY, &String::from_utf8_lossy(&v));
}

// ---- spellings (edit.lua's spell_map, spell_save; LY.near) ----

/// a take's respellings, "ppq:pitch" -> step, in the order read (a Lua table's keys)
type SpellMap = Vec<(Vec<u8>, i64)>;
fn spell_map(h: &dyn Host, clip: Clip) -> SpellMap {
    take::spellings(&get(h, clip, SPELL_KEY)).into_iter().map(|(k, v)| (k, match v { Num::I(i) => i, Num::F(f) => f as i64 })).collect()
}
fn spell_set(map: &mut SpellMap, k: Vec<u8>, v: i64) {
    match map.iter_mut().find(|(o, _)| *o == k) { Some(e) => e.1 = v, None => map.push((k, v)) }
}
/// "^(%-?%d+):(%d+)$": the key's start and pitch, as numbers
fn key_parts(k: &[u8]) -> Option<(f64, f64)> {
    let c = k.iter().position(|&b| b == b':')?;
    let (a, b) = (&k[..c], &k[c + 1..]);
    let digits = |d: &[u8]| !d.is_empty() && d.iter().all(u8::is_ascii_digit);
    if !digits(a.strip_prefix(b"-").unwrap_or(a)) || !digits(b) { return None }
    Some((tonumber(a)?.f(), tonumber(b)?.f()))
}
/// LY.near: the step kept for a note at ppq s with pitch p: its own entry, else the nearest of its
/// pitch within tol (equally near ones: the first read, where the Lua's are in no given order)
fn near(map: &SpellMap, s: f64, p: i64, tol: f64) -> (Option<i64>, Option<Vec<u8>>) {
    let own = format!("{}:{p}", round(s)).into_bytes();
    if let Some((_, v)) = map.iter().find(|(k, _)| *k == own) { return (Some(*v), Some(own)) }
    let mut best: Option<(i64, &Vec<u8>, f64)> = None;
    for (k, v) in map {
        let Some((ks, kp)) = key_parts(k) else { continue };
        if kp == p as f64 {
            let d = (ks - s).abs();
            if d <= tol && best.map_or(true, |b| d < b.2) { best = Some((*v, k, d)) }
        }
    }
    match best { Some((v, k, _)) => (Some(v), Some(k.clone())), None => (None, None) }
}
fn spell_tolerance(h: &dyn Host, clip: Clip) -> f64 { notes::tolerance(h, clip) / 2.0 }
/// whether the take's note at ppq s with pitch p is a ghost note (a drum set's, in brackets)
fn ghosts(h: &dyn Host, clip: Clip) -> impl Fn(f64, i64) -> bool {
    let (map, tol) = (spell_map(h, clip), spell_tolerance(h, clip));
    move |s, p| !map.is_empty() && near(&map, s, p, tol).0 == Some(crate::drums::GHOST)
}
/// written back: the spellings a note is still near (as it plays or as written)
fn spell_save(h: &dyn Host, env: &mut dyn Env, clip: Clip, map: &SpellMap) {
    let mut near: HashMap<i64, Vec<f64>> = HashMap::new();
    for n in &env.stage(clip).notes { near.entry(n.pitch as i64).or_default().push(n.s); }
    for r in notes::read_layer(h, clip).unwrap_or_default() { near.entry(imod(r.p, 128)).or_default().push(r.s); }
    let tol = spell_tolerance(h, clip);
    let mut parts = Vec::new();
    for (k, st) in map {
        let Some((ks, kp)) = key_parts(k) else { continue };
        let keep = kp.fract() == 0.0 && kp.abs() < 9.0e15 && near.get(&(kp as i64)).is_some_and(|v| v.iter().any(|&s| (s - ks).abs() <= tol));
        if keep { parts.push([k.as_slice(), format!(":{st}").as_bytes()].concat()) }
    }
    parts.sort();
    h.clip_set(clip, SPELL_KEY, &String::from_utf8_lossy(&parts.join(&b' ')));
}
/// the letter a selected note is written on (its respelling, else the key's) and that respelling's
/// key in the map (edit.lua's written_step)
fn written_step(h: &dyn Host, env: &mut dyn Env, clip: Clip, map: &SpellMap, n: &Sel, fifths: i64) -> Result<(i64, Option<Vec<u8>>), String> {
    let ws = written_start(h, env, clip, n);
    let (st, key) = near(map, ws, n.pitch, spell_tolerance(h, clip));
    if let Some(st) = st {
        if (0..7).contains(&st) && spell_as(n.pitch, st)?.is_some() { return Ok((st, key)) }
    }
    Ok((theory::spell(n.pitch, fifths, false).0, key))
}

// ---- the edits ----

/// what an edit gives back beside its writes: what it means notes to be written as, the items it
/// makes longer (in order), how many notes run into the next item (pushed to the MIDI: how many
/// changed), where a tuplet ends (ticks), whether a toggle took away what was there
#[derive(Default, Debug)]
pub struct Out { pub intends: Vec<Intend>, pub fits: Vec<Fit>, pub cut: i64, pub end: Option<f64>, pub off: bool }

/// E.delete: the selected notes deleted; their crossings and written lengths with them
pub fn delete(h: &dyn Host, env: &mut dyn Env, takes: &[Clip]) -> Result<Out, String> {
    let mut notes = selected(h, env, takes);
    notes.sort_by(|a, b| a.t.cmp(&b.t).then(b.index.cmp(&a.index)));
    for n in &notes { env.stage(takes[n.t]).delete(n.index); }
    sort_takes(env, takes, &notes);
    let mut maps = WMaps::default();
    let mut seen = Vec::new();
    for n in &notes {
        maps.get(h, env, takes[n.t]);
        if !seen.contains(&n.t) {
            seen.push(n.t);
            let m = cross_map(h, takes[n.t]);
            cross_save(h, env, takes[n.t], &m);           // (no crossing left behind)
        }
    }
    maps.save(h, env)?;
    Ok(Out::default())
}

/// the selected notes given new pitches (in their order), sorted, their written lengths and
/// voices following them
fn repitch(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], notes: &[Sel], pitch: impl Fn(&Sel) -> Result<i64, String>) -> Result<(), String> {
    let mut pitches = Vec::with_capacity(notes.len());
    for n in notes {
        let p = pitch(n)?;
        env.stage(takes[n.t]).set(n.index, None, None, None, None, None, Some(p as i32), None, true);
        pitches.push(p);
    }
    let rest = settle_twins(h, env, takes, notes);
    sort_takes(env, takes, notes);
    carry_written(h, env, takes, notes, &pitches, &rest)
}

/// a note put on another channel of its voice by settle_twins: its place in the notes moved (none: another
/// note), its take, start, pitch, and the channels
struct Rehomed { moved: Option<usize>, t: usize, s: f64, pitch: i64, from: i64, to: i64 }

/// Two notes of one pitch in one voice both kept: a note just moved (`moved`, by its place in the take, before
/// it's sorted) onto one of its voice that sounds then goes on the channel beside it (layer::beside), and a
/// note there with no such neighbour left comes back to its voice's own.
fn settle_twins(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], moved: &[Sel]) -> Vec<Rehomed> {
    let mut out = Vec::new();
    let mut done: Vec<usize> = Vec::new();
    for t in moved.iter().map(|n| n.t) {
        if done.contains(&t) { continue }
        done.push(t);
        let clip = takes[t];
        // (played over each other by less than a 32nd: one after the other, cut short as ever)
        let tol = notes::tolerance(h, clip);
        let v2 = voice2_of(h, clip);
        let st = env.stage(clip);
        let mut ns: Vec<(f64, f64, i64, i64, bool)> = st.notes.iter()
            .map(|n| (n.s, n.e, n.pitch as i64, n.chan as i64, v2(n.s, n.chan as i64, n.pitch as i64))).collect();
        // each voice's own channel: the one most of its notes are on
        let home = [false, true].map(|two| {
            let mut count: std::collections::BTreeMap<i64, usize> = Default::default();
            for n in ns.iter().filter(|n| n.4 == two) { *count.entry(n.3).or_default() += 1 }
            count.into_iter().rev().max_by_key(|c| c.1).map_or(two as i64, |c| c.0)
        });
        let mine: HashMap<usize, usize> = moved.iter().enumerate().filter(|(_, n)| n.t == t).map(|(k, n)| (n.index, k)).collect();
        let mut order: Vec<usize> = (0..ns.len()).filter(|i| mine.contains_key(i)).collect();
        let mut settled: Vec<bool> = (0..ns.len()).map(|i| !mine.contains_key(&i)).collect();
        // (those on their own channel first; then what's left alone beside)
        order.sort_by_key(|&i| ns[i].3 == layer::beside(home[ns[i].4 as usize]));
        order.extend((0..ns.len()).filter(|i| !mine.contains_key(i) && ns[*i].3 == layer::beside(home[ns[*i].4 as usize])));
        for i in order {
            let (s, e, p, was, two) = ns[i];
            let (own, side) = (home[two as usize], layer::beside(home[two as usize]));
            let free = |c: i64| !(0..ns.len()).any(|k| {
                let o = &ns[k];
                k != i && settled[k] && o.2 == p && o.3 == c && ((o.0 - s).abs() < 1.0 || o.1.min(e) - o.0.max(s) >= tol)
            });
            let to = if was != own && was != side { was } else if free(own) { own } else if free(side) { side } else { was };
            // (a note alone on a channel of the MIDI's own: moved only where it would be lost)
            let to = if to == was && !free(was) && free(side) { side } else { to };
            settled[i] = true;
            if to == was { continue }
            ns[i].3 = to;
            st.set(i, None, None, None, None, Some(to as i32), None, None, true);
            out.push(Rehomed { moved: mine.get(&i).copied(), t, s, pitch: p, from: was, to });
        }
    }
    out
}

/// E.transpose: the selected notes by semitones
pub fn transpose(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], semitones: i64) -> Result<Out, String> {
    let notes = selected(h, env, takes);
    repitch(h, env, takes, &notes, |n| Ok(clamp_pitch(n.pitch + semitones)))?;
    Ok(Out::default())
}

/// the pitch given for a note (a drum's: note_acts.rs's drum_steps)
fn given(to: &PerNote, n: &Sel) -> Option<i64> { to.get(&(n.t, n.index)).copied().flatten().map(|p| p as i64) }
/// the selected notes each to the pitch given for it (none: as it is)
pub fn to_pitches(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], to: &PerNote) -> Result<Out, String> {
    let notes = selected(h, env, takes);
    repitch(h, env, takes, &notes, |n| Ok(clamp_pitch(given(to, n).unwrap_or(n.pitch))))?;
    Ok(Out::default())
}

/// the key a note is in: the one given, or each note's own (a function of the Lua's)
fn key_of(fifths: Option<i64>, keys: &PerNote, n: &Sel) -> Result<i64, String> {
    if let Some(k) = fifths { return Ok(k) }
    match keys.get(&(n.t, n.index)) {
        Some(Some(k)) => Ok(*k as i64),
        _ => Err(format!("edits: no key for note {} of take {}", n.index, n.t + 1)),
    }
}

/// E.pitch_after_steps: the pitch a note lands on moved by `steps` staff positions in a key
pub fn pitch_after_steps(pitch: i64, steps: i64, fifths: i64) -> i64 {
    let (step, _, octave) = theory::spell(pitch, fifths, false);
    let dn = theory::diatonic(step, octave) + steps;
    let s = imod(dn, 7) as usize;
    clamp_pitch((idiv(dn, 7) + 1) * 12 + STEP_PC[s] + theory::key_alters(fifths)[s])
}

/// E.move_steps: the selected notes by staff positions, onto the notes of the key (each note's own
/// where keys are given; a drum set's to the drums `to`)
pub fn move_steps(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], steps: i64, fifths: Option<i64>, keys: &PerNote, to: &PerNote) -> Result<Out, String> {
    let notes = selected(h, env, takes);
    repitch(h, env, takes, &notes, |n| match given(to, n) { Some(p) => Ok(p), None => Ok(pitch_after_steps(n.pitch, steps, key_of(fifths, keys, n)?)) })?;
    Ok(Out::default())
}

/// E.set_accidental: the selected notes sharp, flat, natural... (alter) on the letter they're written
/// on, kept as their spelling; tr: a transposing instrument shown at written pitch (semis, steps)
pub fn set_accidental(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], alter: i64, fifths: i64, tr: Option<(i64, i64)>) -> Result<Out, String> {
    let notes = selected(h, env, takes);
    let mut maps: Vec<(usize, SpellMap)> = Vec::new();
    let mut pitches = Vec::with_capacity(notes.len());
    for n in &notes {
        let clip = takes[n.t];
        let mi = match maps.iter().position(|(t, _)| *t == n.t) {
            Some(i) => i,
            None => { maps.push((n.t, spell_map(h, clip))); maps.len() - 1 }
        };
        let (step, old) = written_step(h, env, clip, &maps[mi].1, n, fifths)?;
        let p = match tr {
            Some((semis, steps)) => {
                let ws = imod(step + steps, 7);
                let (_, wo) = spell_as(n.pitch + semis, ws)?.ok_or("edits: no written octave")?;
                clamp_pitch((wo + 1) * 12 + STEP_PC[ws as usize] + alter - semis)
            }
            None => {
                let (_, octave) = spell_as(n.pitch, step)?.ok_or("edits: no octave")?;
                clamp_pitch((octave + 1) * 12 + STEP_PC[step as usize] + alter)
            }
        };
        let ws = written_start(h, env, clip, n);
        env.stage(clip).set(n.index, None, None, None, None, None, Some(p as i32), None, true);
        let map = &mut maps[mi].1;
        if let Some(old) = old { map.retain(|(k, _)| *k != old); }
        spell_set(map, format!("{}:{p}", round(ws)).into_bytes(), step);
        pitches.push(p);
    }
    let homes = settle_twins(h, env, takes, &notes);
    sort_takes(env, takes, &notes);
    for (t, map) in &maps { spell_save(h, env, takes[*t], map); }
    carry_written(h, env, takes, &notes, &pitches, &homes)?;
    Ok(Out::default())
}

/// E.respell: the selected notes' next spelling along the line of fifths
pub fn respell(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], fifths: i64) -> Result<Out, String> {
    let notes = selected(h, env, takes);
    let mut maps: Vec<(usize, SpellMap)> = Vec::new();
    for n in &notes {
        let clip = takes[n.t];
        let mi = match maps.iter().position(|(t, _)| *t == n.t) {
            Some(i) => i,
            None => { maps.push((n.t, spell_map(h, clip))); maps.len() - 1 }
        };
        let (cur, old) = written_step(h, env, clip, &maps[mi].1, n, fifths)?;
        let mut options: Vec<(i64, i64)> = Vec::new();
        for st in 0..7 {
            if let Some((a, _)) = theory::spell_as(n.pitch, st) { options.push((st, STEP_FIFTHS[st as usize] + 7 * a)) }
        }
        lua_sort(&mut options, |x, y| x.1 < y.1);
        let mut nxt = options[0];
        for (i, o) in options.iter().enumerate() {
            if o.0 == cur { nxt = options[(i + 1) % options.len()] }
        }
        let ws = written_start(h, env, clip, n);
        let map = &mut maps[mi].1;
        if let Some(old) = old { map.retain(|(k, _)| *k != old); }
        spell_set(map, format!("{}:{}", round(ws), n.pitch).into_bytes(), nxt.0);
    }
    for (t, map) in &maps { spell_save(h, env, takes[*t], map); }
    Ok(Out::default())
}

/// a drum set's selected notes ghost notes (all of them already: not any more; drums.rs's GHOST), played
/// at GHOST_SHARE of their velocity (and back to it)
pub fn ghost(h: &dyn Host, env: &mut dyn Env, takes: &[Clip]) -> Result<Out, String> {
    let mut maps: Vec<(usize, SpellMap)> = Vec::new();
    let mut list = Vec::new();
    for n in selected(h, env, takes) {
        let clip = takes[n.t];
        let mi = maps.iter().position(|(t, _)| *t == n.t).unwrap_or_else(|| { maps.push((n.t, spell_map(h, clip))); maps.len() - 1 });
        let ws = written_start(h, env, clip, &n);
        let (was, key) = near(&maps[mi].1, ws, n.pitch, spell_tolerance(h, clip));
        list.push((mi, key, format!("{}:{}", round(ws), n.pitch).into_bytes(), was == Some(crate::drums::GHOST), (n.t, n.index, n.vel)));
    }
    let off = list.iter().all(|l| l.3);
    for (mi, was, key, ghost, (t, i, vel)) in list {
        let map = &mut maps[mi].1;
        if let Some(k) = was { map.retain(|(o, _)| *o != k) }
        if !off { spell_set(map, key, crate::drums::GHOST) }
        // (only those it changes: a ghost note among them stays as soft as it was)
        let vel = match (ghost, off) { (false, false) => Some(crate::drums::ghost_vel(vel)), (true, true) => Some(crate::drums::unghost_vel(vel)), _ => None };
        if let Some(v) = vel { env.stage(takes[t]).set(i, None, None, None, None, None, None, Some(v as i32), true); }
    }
    for (t, map) in &maps { spell_save(h, env, takes[*t], map); }
    Ok(Out::default())
}

/// the selected notes' velocities up or down by `by` (a velocity dragged in a MIDI lane), kept from 1 to 127
pub fn nudge_velocity(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], by: i64) -> Result<Out, String> {
    for n in selected(h, env, takes) {
        env.stage(takes[n.t]).set(n.index, None, None, None, None, None, None, Some((n.vel + by).clamp(1, 127) as i32), true);
    }
    Ok(Out::default())
}

/// notes' velocities set (a curve drawn across a MIDI lane): each its take, its index there, its velocity (kept
/// from 1 to 127)
pub fn set_velocities(env: &mut dyn Env, notes: &[(Clip, usize, i64)]) -> Result<Out, String> {
    for &(clip, i, v) in notes { env.stage(clip).set(i, None, None, None, None, None, None, Some(v.clamp(1, 127) as i32), true); }
    Ok(Out::default())
}

/// a take's controller cc on channel chan from ppq a to b written as these points (ppq, value, shape), the ones there
/// before taken out: the MIDI itself, as a MIDI editor writes it (a MIDI lane's), not its notation lanes
pub fn write_cc_points(h: &dyn Host, clip: Clip, cc: i32, chan: i32, a: f64, b: f64, pts: &[(f64, i32, i32)]) {
    let ours = |c: &score_host::Cc| c.chanmsg == 0xB0 && c.msg2 == cc && c.chan == chan;
    let old: Vec<i32> = h.ccs(clip).iter().filter(|c| ours(c) && c.ppq >= a - 0.5 && c.ppq <= b + 0.5).map(|c| c.index).collect();
    for i in old.into_iter().rev() { h.cc_delete(clip, i); }
    for &(ppq, v, _) in pts {
        h.cc_insert(clip, &score_host::Cc { index: 0, selected: false, muted: false, ppq, chanmsg: 0xB0, chan, msg2: cc, msg3: v.clamp(0, 127), shape: 0, tension: 0.0 });
    }
    h.cc_sort(clip);
    // (their shapes: the host puts each in square)
    for &(ppq, _, shape) in pts.iter().filter(|p| p.2 != 0) {
        if let Some(c) = h.ccs(clip).into_iter().find(|c| ours(c) && (c.ppq - ppq).abs() < 0.5) { h.cc_set_shape(clip, c.index, shape, 0.0); }
    }
    h.cc_sort(clip);
}

/// E.set_voice: the selected notes into voice v (2: MIDI channel 2; else 1)
pub fn set_voice(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], v: i64) -> Result<Out, String> {
    let notes = selected(h, env, takes);
    let mut sets: Vec<(usize, HashSet<Vec<u8>>)> = Vec::new();
    for n in &notes {
        let k = match sets.iter().position(|(t, _)| *t == n.t) {
            Some(k) => k,
            None => { sets.push((n.t, voice_read(h, takes[n.t]))); sets.len() - 1 }
        };
        sets[k].1.remove(format!("{}:{}", round(n.s), n.pitch).as_bytes());
        env.stage(takes[n.t]).set(n.index, None, None, None, None, Some(if v == 2 { 1 } else { 0 }), None, None, true);
    }
    for (t, set) in &sets { voice_save(h, env, takes[*t], set); }
    let pitches: Vec<i64> = notes.iter().map(|n| n.pitch).collect();
    let homes = settle_twins(h, env, takes, &notes);
    carry_written(h, env, takes, &notes, &pitches, &homes)?;
    Ok(Out::default())
}

/// these notes (take, place in it) into voices 1 and 2: a drum set's hands and feet
pub fn into_voices(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], notes: &[(usize, usize, i64)]) -> Result<Out, String> {
    for (t, &clip) in takes.iter().enumerate() {
        let mut set = voice_read(h, clip);
        for &(_, i, v) in notes.iter().filter(|n| n.0 == t) {
            let key = env.stage(clip).notes.get(i).map(|n| format!("{}:{}", round(n.s), n.pitch)).ok_or("edits: no such note")?;
            set.remove(key.as_bytes());
            env.stage(clip).set(i, None, None, None, None, Some(if v == 2 { 1 } else { 0 }), None, None, true);
        }
        voice_save(h, env, clip, &set);
    }
    Ok(Out::default())
}

/// E.cross: the selected notes' chords a staff down (dir 1) or up (-1) from where they're written,
/// or (dirs: a function of the Lua's) to each chord's value from its first note
pub fn cross(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], dir: Option<i64>, dirs: &PerNote) -> Result<Out, String> {
    let notes = selected(h, env, takes);
    let mut maps: Vec<(usize, CrossMap)> = Vec::new();
    let mut done: Vec<(usize, i64)> = Vec::new();
    for n in &notes {
        let mi = match maps.iter().position(|(t, _)| *t == n.t) {
            Some(i) => i,
            None => { maps.push((n.t, cross_map(h, takes[n.t]))); maps.len() - 1 }
        };
        let k = round(n.s);
        if done.contains(&(n.t, k)) { continue }
        done.push((n.t, k));
        let map = &mut maps[mi].1;
        let now = map.iter().find(|(o, _)| *o == take::Key(Num::I(k))).map_or(0.0, |e| e.1.f());
        let to = match dir {
            Some(d) => now + d as f64,
            None => match dirs.get(&(n.t, n.index)) { Some(v) => v.unwrap_or(0.0), None => return Err("edits: no crossing for a note".into()) },
        };
        let v = to.clamp(-1.0, 1.0);
        cross_set(map, k, if v.fract() == 0.0 { Num::I(v as i64) } else { Num::F(v) });
    }
    for (t, map) in &maps { cross_save(h, env, takes[*t], map); }
    Ok(Out::default())
}

/// E.add_interval: the note `interval` (2 a second... 8 an octave, in the key) above the highest
/// (dir 1) or below the lowest (-1) selected note of each chord, timed as it; the new notes (or
/// those already there) the selection
pub fn add_interval(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], interval: i64, dir: i64, fifths: Option<i64>, keys: &PerNote, to: &PerNote) -> Result<Out, String> {
    let notes = selected(h, env, takes);
    let mut out = Out::default();
    let mut chords: Vec<((usize, i64), Sel)> = Vec::new();
    for n in &notes {
        let k = (n.t, round(n.s));
        match chords.iter_mut().find(|(o, _)| *o == k) {
            None => chords.push((k, n.clone())),
            Some(c) => if (n.pitch - c.1.pitch) * dir > 0 { c.1 = n.clone() },
        }
    }
    for &take in takes { env.select_all(take, false); }
    let mut maps = WMaps::default();
    let mut touched = Vec::new();
    for (_, n) in &chords {
        let clip = takes[n.t];
        let p = match given(to, n) { Some(p) => p, None => pitch_after_steps(n.pitch, (interval - 1) * dir, key_of(fifths, keys, n)?) };
        let mut exists = false;
        let st = env.stage(clip);
        for i in 0..st.notes.len() {
            if st.notes[i].pitch as i64 == p && (st.notes[i].s - n.s).abs() < 0.5 {
                exists = true;
                st.set(i, Some(true), None, None, None, None, None, None, true);
            }
        }
        if !exists && p != n.pitch {
            env.insert(clip, true, false, n.s, n.e, n.chan as i32, p as i32, n.vel as i32, true);
            let m = maps.get(h, env, clip);
            if let Some(&wr) = m.map.get(&note_key(n.s, n.pitch, n.chan)) { m.map.insert(note_key(n.s, p, n.chan), wr); }
            // (written with the value and start the score shows for the note it's added to, played as it plays)
            let rec = m.lay.as_ref().and_then(|l| l.get(&note_key(n.s, n.pitch, n.chan))).cloned();
            out.intends.push(Intend {
                t: n.t, key: note_key(n.s, p, n.chan), s: Some(rec.as_ref().map_or(n.s, |r| r.s)), len: Some(written_of(m, n)),
                p: None, vel: Some(rec.and_then(|r| r.vel).unwrap_or(n.vel as f64)), cuts: None,
            });
        }
        touched.push(n.clone());
    }
    sort_takes(env, takes, &touched);
    maps.save(h, env)?;
    Ok(out)
}

// ---- lengths and ties (E.set_duration, E.set_piece_duration, E.delete_piece, E.tie, E.untie) ----

const TPQ: f64 = theory::TPQ as f64;
fn ppq_of(h: &dyn Host, clip: Clip, qn: f64) -> Result<f64, String> { h.clip_ppq(clip, qn).ok_or_else(|| "edits: no ppq".to_string()) }
fn qn_of(h: &dyn Host, clip: Clip, ppq: f64) -> Result<f64, String> { h.clip_qn(clip, ppq).ok_or_else(|| "edits: no QN".to_string()) }

/// one controller's events on one side of a take (voice 2's channel or the others): (index, ppq,
/// value) in time order (edit.lua's lane(): the notation lanes' view when they're on, else the
/// MIDI's, the take then staged as the Lua's MIDI_CountEvts stages it)
fn lane(h: &dyn Host, env: &mut dyn Env, clip: Clip, cc: i32, chan2: bool) -> Vec<(usize, f64, i32)> {
    let _ = h;
    if env.lanes_on(clip) { return env.view_lane(clip, cc, chan2) }
    env.stage(clip);
    let ccs = env.midi_ccs(clip);
    midi_lane_of(&ccs, cc, chan2).into_iter().map(|(i, ppq, v, _)| (i, ppq, v)).collect()
}
/// a controller's events on one side of a take, with their shapes: (index, ppq, value, shape)
pub type Shaped = Vec<(usize, f64, i32, i32)>;
/// lane()'s events of the take's MIDI (the notation lanes off), with their shapes (MIDI_GetCCShape)
fn midi_lane(h: &dyn Host, clip: Clip, cc: i32, chan2: bool) -> Shaped { midi_lane_of(&h.ccs(clip), cc, chan2) }
fn midi_lane_of(ccs: &[score_host::Cc], cc: i32, chan2: bool) -> Shaped {
    let mut out: Shaped = ccs.iter()
        .filter(|c| c.chanmsg == 0xB0 && c.msg2 == cc && (c.chan == 1) == chan2)
        .map(|c| (c.index.max(0) as usize, c.ppq, c.msg3, c.shape)).collect();
    lua_sort(&mut out, |a, b| a.1 < b.1);
    out
}
/// a lane's value at ppq (lane_value: its last event there or before; 0 before the first)
fn lane_value(events: &[(usize, f64, i32)], ppq: f64) -> i32 {
    let mut v = 0;
    for e in events {
        if e.1 > ppq { break }
        v = e.2;
    }
    v
}
/// the share of its written length a take's note at ppq plays (edit.lua's length_factor: the
/// staccato lane's value there through LN.length_factor, the instrument's Shorten rule with the
/// notation lanes on, else 50% and 25%); None: as written
fn length_factor(h: &dyn Host, env: &mut dyn Env, clip: Clip, ppq: f64, chan2: bool) -> Option<f64> { Lengths::of(h, env, clip, chan2).at(ppq) }
/// ...for many of a take's notes: its staccato lane and its instrument's rule, read once
struct Lengths { events: Vec<(usize, f64, i32)>, rule: Option<Vec<(i64, f64)>> }
impl Lengths {
    fn of(h: &dyn Host, env: &mut dyn Env, clip: Clip, chan2: bool) -> Lengths {
        let events = lane(h, env, clip, crate::codes::CC_LENGTH as i32, chan2);
        Lengths { events, rule: if env.lanes_on(clip) { env.shorten(clip) } else { None } }
    }
    fn at(&self, ppq: f64) -> Option<f64> {
        let v = lane_value(&self.events, ppq + 2.0) as i64;
        if let Some(f) = &self.rule { return f.iter().find(|(k, _)| *k == v).map(|(_, f)| *f) }
        match v { 3 => Some(0.5), 4 => Some(0.25), _ => None }
    }
}

/// a note `written` ppq long as written, played `factor` of it (edit.lua's set_played): the
/// played length on the stage, the written one kept in the map while shorter
fn set_played(env: &mut dyn Env, m: &mut WMap, clip: Clip, n: &Sel, written: f64, factor: Option<f64>) {
    let written = (written + 0.5).floor();
    let played = (written * factor.unwrap_or(1.0) + 0.5).floor().max(1.0);
    env.stage(clip).set(n.index, None, None, None, Some(n.s + played), None, None, None, true);
    let k = note_key(n.s, n.pitch, n.chan);
    if played < written { m.map.insert(k, (written, played)); } else { m.map.remove(&k); }
}
/// set_played with the take's written map (loaded first)
fn played(h: &dyn Host, env: &mut dyn Env, maps: &mut WMaps, clip: Clip, n: &Sel, written: f64, factor: Option<f64>) {
    let m = maps.get(h, env, clip);
    set_played(env, m, clip, n, written, factor);
}
/// the tie cuts of a selected note's record (written_cuts)
fn written_cuts(m: &WMap, n: &Sel) -> Option<Vec<f64>> {
    m.lay.as_ref().and_then(|l| l.get(&note_key(n.s, n.pitch, n.chan))).and_then(|r| r.cuts.clone())
}
/// is a note of the take (start s, channel c, pitch p) in voice 2? (edit.lua's voice2_of)
fn voice2_of(h: &dyn Host, clip: Clip) -> impl Fn(f64, i64, i64) -> bool {
    let list = [b" ".as_slice(), &get(h, clip, VOICE_KEY), b" "].concat();
    move |s, c, p| {
        let k = format!(" {}:{p} ", round(s)).into_bytes();
        layer::second(c) || list.windows(k.len()).any(|w| w == k.as_slice())
    }
}

/// a take's item's start and end (QN) as the edit leaves it: its last extension, else the item's
fn item_span(h: &dyn Host, takes: &[Clip], out: &Out, clip: Clip) -> Result<(f64, f64), String> {
    let (qs, qe) = h.clip_span(clip).ok_or("edits: no item")?;
    Ok((qs, out.fits.iter().rev().find(|f| takes[f.t] == clip).map_or(qe, |f| f.stop)))
}
/// The item holding a take long enough for a note ending at ppq e (edit.lua's fit_item): to the end
/// of that bar, but not into the next item on the track; unlooped. Whether it reaches e now. (What
/// the take keeps past the item's end, trimmed off in the DAW, is no bar to it: it goes when the
/// item is made longer, uncover_fits.)
fn fit_item(h: &dyn Host, takes: &[Clip], out: &mut Out, t: usize, e: f64) -> Result<bool, String> {
    let clip = takes[t];
    let (qs, qe) = item_span(h, takes, out, clip)?;
    let q = qn_of(h, clip, e)?;
    if q <= qe + 1e-6 { return Ok(true) }
    let bar_e = h.qn_measure(q - 1e-6).map(|m| m.2);
    let mut limit = f64::INFINITY;
    if let Some(track) = h.clip_track(clip) {
        for it in h.items(track).unwrap_or_default() {
            if it.take.map(|(c, _)| c) == Some(clip) { continue }
            let s2 = h.time_qn(it.pos).ok_or("edits: no QN")?;
            if s2 > qs + 1e-6 && s2 < limit { limit = s2 }
        }
    }
    let stop = q.max(bar_e.unwrap_or(q)).min(limit);
    if stop > qe + 1e-6 { out.fits.push(Fit { t, stop, unloop: true }) }
    Ok(q <= stop + 1e-6)
}

/// a note found on a stage (its take's place in those given; chan: as the Lua's table has it)
fn found(t: usize, index: usize, n: &notes::Note, chan: i64) -> Sel {
    Sel { t, index, s: n.s, e: n.e, pitch: n.pitch as i64, chan, vel: n.vel as i64, qs: 0.0, qe: 0.0 }
}

/// a note a longer value takes over (taken_over's): where it ends as written, where the value ends
struct Over { n: Sel, stop: f64, at: f64 }
/// The notes a longer value takes over (F54): of each selected note (in time order, not itself taken
/// over), those of its take and voice starting after it and before its new value ends
fn taken_over(h: &dyn Host, env: &mut dyn Env, maps: &mut WMaps, takes: &[Clip], notes: &[Sel], ticks: f64)
              -> Result<(Vec<Over>, HashSet<(usize, usize)>), String> {
    let mut out = Vec::new();
    let mut gone: HashSet<(usize, usize)> = HashSet::new();
    for n in notes {
        if gone.contains(&(n.t, n.index)) { continue }
        let clip = takes[n.t];
        maps.get(h, env, clip);
        let at = ppq_of(h, clip, n.qs + ticks / TPQ)?;
        let (voice2, tol) = (voice2_of(h, clip), notes::tolerance(h, clip) / 2.0);
        let mine = voice2(n.s, n.chan, n.pitch);
        let list: Vec<notes::Note> = env.stage(clip).notes.clone();
        for (i, x) in list.iter().enumerate() {
            if !x.muted && !gone.contains(&(n.t, i)) && x.s > n.s + 0.5 && x.s < at - tol && voice2(x.s, x.chan as i64, x.pitch as i64) == mine {
                let m = found(n.t, i, x, x.chan as i64);
                let stop = x.s + written_of(maps.get(h, env, clip), &m);
                gone.insert((n.t, i));
                out.push(Over { n: m, stop, at });
            }
        }
    }
    Ok((out, gone))
}

/// the notes a longer value takes over (taken_over's): gone, a longer one again from where the new value
/// ends (deleted last, highest index first)
fn take_over(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], out: &mut Out, over: &mut [Over]) {
    over.sort_by(|a, b| a.n.t.cmp(&b.n.t).then(b.n.index.cmp(&a.n.index)));
    for o in over.iter() { env.stage(takes[o.n.t]).delete(o.n.index); }
    for o in over.iter() {
        let clip = takes[o.n.t];
        if o.stop > o.at + notes::tolerance(h, clip) / 2.0 {
            env.insert(clip, false, false, o.at, o.stop, o.n.chan as i32, o.n.pitch as i32, o.n.vel as i32, true);
            out.intends.push(Intend::len(o.n.t, note_key(o.at, o.n.pitch, o.n.chan), (o.stop - o.at + 0.5).floor()));
        }
    }
}

/// a written length and where its ties are (ppq from the note's start: cuts as a record keeps them,
/// whole, none at either end)
fn tied_len(t: usize, key: String, len: f64, cuts: &[f64]) -> Intend {
    let len = (len + 0.5).floor();
    let mut keep: Vec<f64> = cuts.iter().map(|c| (c + 0.5).floor()).filter(|&c| c > 0.0 && c < len - 0.5).collect();
    keep.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    keep.dedup();
    Intend { cuts: (!keep.is_empty()).then_some(keep), ..Intend::len(t, key, len) }
}

/// E.set_duration: the selected notes `ticks` long (a quarter: TPQ); a longer value takes over the
/// notes after it (taken_over): one ending within it goes, a longer one starts where it ends. A note
/// playing longer or shorter than written keeps doing so, in proportion. `cut`: how many run into
/// the next item on their track.
pub fn set_duration(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], ticks: f64, chan2: bool) -> Result<Out, String> {
    let notes = selected(h, env, takes);
    let mut out = Out::default();
    let mut maps = WMaps::default();
    let (mut over, gone) = taken_over(h, env, &mut maps, takes, &notes, ticks)?;
    for n in &notes {
        if gone.contains(&(n.t, n.index)) { continue }
        let clip = takes[n.t];
        maps.get(h, env, clip);
        let factor = length_factor(h, env, clip, n.s, chan2);
        let m = maps.get(h, env, clip);
        let expected = written_of(m, n) * factor.unwrap_or(1.0);
        let mut ratio = if expected > 0.0 { (n.e - n.s) / expected } else { 1.0 };
        if !(0.25..=4.0).contains(&ratio) || (ratio - 1.0).abs() < 0.01 { ratio = 1.0 }
        let key = note_key(n.s, n.pitch, n.chan);
        if let Some(&(_, p)) = m.map.get(&key) {             // (played as the editor times it: a slur's overlap, a staccato)
            if ((n.e - n.s) - p).abs() < 1.0 { ratio = 1.0 }
        }
        let written = ppq_of(h, clip, n.qs + ticks / TPQ)? - n.s;
        if ratio == 1.0 {
            set_played(env, m, clip, n, written, factor);
        } else {
            let played = (written * factor.unwrap_or(1.0) * ratio + 0.5).floor().max(1.0);
            env.stage(clip).set(n.index, None, None, None, Some(n.s + played), None, None, None, true);
            m.map.remove(&key);
        }
        out.intends.push(Intend::len(n.t, key, (written + 0.5).floor()));
        let e = env.stage(clip).notes.get(n.index).map_or(0.0, |x| x.e);
        if !fit_item(h, takes, &mut out, n.t, (n.s + written).max(e))? { out.cut += 1 }
    }
    take_over(h, env, takes, &mut out, &mut over);
    sort_takes(env, takes, &notes);
    maps.save(h, env)?;
    Ok(out)
}

/// the note a selected note ties to (edit.lua's tie_target): one of its pitch starting where it
/// ends as written (QN stop_qn), within a 32nd, in any MIDI take of its track; blocked: other notes
/// start there, but none of its pitch. (Every take of the track staged, as the Lua's reading does:
/// each must be among those given.)
fn tie_target(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], n: &Sel, stop_qn: f64) -> Result<(Option<Sel>, bool), String> {
    let own = takes[n.t];
    let track = h.clip_track(own).ok_or("edits: no track")?;
    let (mut best, mut bd, mut blocked): (Option<Sel>, Option<f64>, bool) = (None, None, false);
    for (_, clip) in h.track_items(track) {
        let t = takes.iter().position(|c| *c == clip).ok_or("edits: a take of the track not given")?;
        let (stop, tol) = (ppq_of(h, clip, stop_qn)?, notes::tolerance(h, clip));
        let list: Vec<notes::Note> = env.stage(clip).notes.clone();
        for (k, x) in list.iter().enumerate() {
            if x.muted || (clip == own && k == n.index) || (x.s - stop).abs() > tol { continue }
            if x.pitch as i64 == n.pitch {
                let d = (x.s - stop).abs();
                if bd.is_none_or(|b| d < b) { best = Some(found(t, k, x, 0)); bd = Some(d) }   // (no channel: the Lua's has none)
            } else {
                blocked = true;
            }
        }
    }
    Ok((best, blocked))
}

/// E.tie: each selected note tied to what follows: a note of its pitch starting where it ends (in
/// the next item too, its own item then made to hold it) merged into it, also when tied already;
/// with nothing starting there, held for its value again (hold: that many ticks instead). The
/// takes from `sel` on are its tracks' others (tie_target's), not the selection's.
pub fn tie(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], sel: usize, hold: Option<f64>) -> Result<Out, String> {
    let notes = selected(h, env, &takes[..sel]);
    let mut out = Out::default();
    let mut maps = WMaps::default();
    let mut gone: Vec<Sel> = Vec::new();
    let mut merged: HashSet<(Clip, usize)> = HashSet::new();
    for n in &notes {
        let clip = takes[n.t];
        if merged.contains(&(clip, n.index)) { continue }
        let m = maps.get(h, env, clip);
        let written = written_of(m, n);
        let mut cuts: Vec<f64> = written_cuts(m, n).unwrap_or_default().into_iter().filter(|&c| c > 0.0 && c < written).collect();
        let start = m.lay.as_ref().and_then(|l| l.get(&note_key(n.s, n.pitch, n.chan))).map_or(n.s, |r| r.s);
        let stop_qn = qn_of(h, clip, start + written)?;
        let (target, blocked) = tie_target(h, env, takes, n, stop_qn)?;
        let mut total = written;
        let mut changed = false;
        if let Some(tg) = target {
            let tclip = takes[tg.t];
            let tm = maps.get(h, env, tclip);
            let (target_written, tcuts) = (written_of(tm, &tg), written_cuts(tm, &tg));
            let end_qn = qn_of(h, tclip, tg.s + target_written)?;
            if tclip != clip {                                 // (the next item: this note's own item holds it)
                let (_, e_qn) = item_span(h, takes, &out, clip)?;
                if end_qn > e_qn { out.fits.push(Fit { t: n.t, stop: end_qn, unloop: false }) }
            }
            total = ppq_of(h, clip, end_qn)? - n.s;
            cuts.push(written);
            for c in tcuts.unwrap_or_default() {
                if c > 0.0 && c < target_written { cuts.push(written + c) }
            }
            played(h, env, &mut maps, clip, n, total, None);
            merged.insert((tclip, tg.index));
            gone.push(tg);
            changed = true;
        } else if !blocked {
            let more = match hold {
                Some(hd) => ppq_of(h, clip, stop_qn + hd / TPQ)? - ppq_of(h, clip, stop_qn)?,
                None => written,
            };
            total = written + more;
            cuts.push(written);
            played(h, env, &mut maps, clip, n, total, None);
            changed = true;
        }
        if changed {
            cuts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let (mut keep, mut last) = (Vec::new(), None);
            for c in cuts {
                let c = (c + 0.5).floor();
                if c > 0.0 && c < total - 0.5 && last != Some(c) { keep.push(c); last = Some(c) }
            }
            out.intends.push(Intend { cuts: (!keep.is_empty()).then_some(keep), ..Intend::len(n.t, note_key(n.s, n.pitch, n.chan), (total + 0.5).floor()) });
        }
    }
    gone.sort_by(|a, b| a.t.cmp(&b.t).then(b.index.cmp(&a.index)));
    for g in &gone { env.stage(takes[g.t]).delete(g.index); }
    sort_takes(env, takes, &notes);
    sort_takes(env, takes, &gone);
    maps.save(h, env)?;
    Ok(out)
}

/// E.untie: notes split in two at a tie ((take, index, QN, and where each of its pieces starts, QN)
/// each); the first part keeps the selection. Both keep the other ties where they were: each piece
/// the value it was.
pub fn untie(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], splits: &[(usize, usize, f64, Vec<f64>)]) -> Result<Out, String> {
    let mut out = Out::default();
    let mut maps = WMaps::default();
    let mut touched = Vec::new();
    for (t, index, at_qn, heads) in splits {
        let (t, index, at_qn) = (*t, *index, *at_qn);
        let clip = *takes.get(t).ok_or("edits: no take to untie in")?;
        let x = env.stage(clip).notes.get(index).cloned().ok_or("edits: no note to untie")?;
        let n = found(t, index, &x, 0);                        // (no channel: the Lua's has none)
        let stop = x.s + written_of(maps.get(h, env, clip), &n);
        let at = ppq_of(h, clip, at_qn)?;
        if at > x.s + 0.5 && at < stop - 0.5 {
            let mut cuts = Vec::new();
            for &q in heads { cuts.push(ppq_of(h, clip, q)?) }
            let (before, after): (Vec<f64>, Vec<f64>) = cuts.into_iter().partition(|&c| c < at);
            played(h, env, &mut maps, clip, &n, at - x.s, None);
            out.intends.push(tied_len(t, note_key(x.s, n.pitch, x.chan as i64), at - x.s, &before.iter().map(|c| c - x.s).collect::<Vec<_>>()));
            env.insert(clip, false, false, at, stop, x.chan, x.pitch, x.vel, true);
            out.intends.push(tied_len(t, note_key(at, n.pitch, x.chan as i64), stop - at, &after.iter().map(|c| c - at).collect::<Vec<_>>()));
            touched.push(n);
        }
    }
    sort_takes(env, takes, &touched);
    maps.save(h, env)?;
    Ok(out)
}

/// a tied note's notehead (edit.lua's piece_note): the note (the edit's one take, at `index`) and
/// where it starts (QN), from which a piece's score ticks are measured
fn piece_note(h: &dyn Host, env: &mut dyn Env, clip: Clip, index: usize) -> Result<(Sel, f64), String> {
    let x = env.stage(clip).notes.get(index).cloned().ok_or("edits: no note for the piece")?;
    let q0 = qn_of(h, clip, x.s)?;
    Ok((found(0, index, &x, x.chan as i64), q0))
}

/// a tied note's pieces as they're drawn (`heads`: where each starts, score ticks, the first the note's),
/// those starting after tick `a` and before `b`, as cuts of a part of it starting at ppq `s`
fn heads_as_cuts(heads: &[f64], a: f64, b: f64, s: f64, ppq_at: &dyn Fn(f64) -> Result<f64, String>) -> Result<Vec<f64>, String> {
    let mut out = Vec::new();
    for &t in heads.iter().filter(|&&t| t > a + 0.5 && t < b - 0.5) { out.push(ppq_at(t)? - s) }
    Ok(out)
}

/// E.set_piece_duration: a piece of a tied note (from `from` to `to`, score ticks; `heads`, where
/// each of its pieces starts) gets the value `ticks`, and the note's other pieces keep theirs: never
/// a value the note's new length is written as by itself. The last one ends the note there; an
/// earlier one made shorter unties the note after it (a rest, then the rest of the tie where it
/// was); made longer, it takes over the pieces after it as a longer value takes over the notes after
/// it (one ending within it goes, a longer one starts where it ends), and past the note's end the
/// notes after it.
#[allow(clippy::too_many_arguments)]
pub fn piece_duration(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], index: usize, heads: &[f64], from: f64, to: f64, ticks: f64, chan2: bool) -> Result<Out, String> {
    let clip = *takes.first().ok_or("edits: no take")?;
    let first = *heads.first().ok_or("edits: no piece")?;
    let mut out = Out::default();
    let mut maps = WMaps::default();
    maps.get(h, env, clip);
    let (mut n, q0) = piece_note(h, env, clip, index)?;
    let ppq_at = |tick: f64| ppq_of(h, clip, q0 + (tick - first) / TPQ);
    let stop = n.s + written_of(maps.get(h, env, clip), &n);
    let (split, end) = (ppq_at(to)?, ppq_at(from + ticks)?);
    let mut cuts = heads_as_cuts(heads, first, from + 1.0, n.s, &ppq_at)?;   // (the pieces before it, and its own start)
    let mut rest = None;
    let new_end = if split < stop - 0.5 && end < split - 0.5 {
        rest = Some((split, heads_as_cuts(heads, to, f64::INFINITY, split, &ppq_at)?));
        end
    } else {
        let new_end = if split < stop - 0.5 { end.max(stop) } else { end };
        if end < new_end - 0.5 { cuts.push(end - n.s) }
        for &t in heads.iter().filter(|&&t| t > from + 0.5) {
            let c = ppq_at(t)?;
            if c > end + 0.5 { cuts.push(c - n.s) }
        }
        new_end
    };
    let mut over = Vec::new();
    if new_end > stop + notes::tolerance(h, clip) / 2.0 {
        n.qs = q0;
        over = taken_over(h, env, &mut maps, takes, std::slice::from_ref(&n), from + ticks - first)?.0;
    }
    let factor = length_factor(h, env, clip, n.s, chan2);
    played(h, env, &mut maps, clip, &n, new_end - n.s, factor);
    out.intends.push(tied_len(0, note_key(n.s, n.pitch, n.chan), new_end - n.s, &cuts));
    take_over(h, env, takes, &mut out, &mut over);
    if let Some((at, rest)) = rest {
        env.insert(clip, false, false, at, stop, n.chan as i32, n.pitch as i32, n.vel as i32, true);
        out.intends.push(tied_len(0, note_key(at, n.pitch, n.chan), stop - at, &rest));
    }
    if !fit_item(h, takes, &mut out, 0, new_end)? { out.cut = 1 }
    env.sort(clip);
    maps.save(h, env)?;
    Ok(out)
}

/// E.delete_piece: a piece of a tied note deleted (a rest in its place): the note ends where it
/// starts, the rest of the tie after it stays where it was, as a note of its own; the other pieces
/// keep their values
#[allow(clippy::too_many_arguments)]
pub fn delete_piece(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], index: usize, heads: &[f64], from: f64, to: f64, chan2: bool) -> Result<Out, String> {
    let clip = *takes.first().ok_or("edits: no take")?;
    let first = *heads.first().ok_or("edits: no piece")?;
    let mut out = Out::default();
    let mut maps = WMaps::default();
    maps.get(h, env, clip);
    let (n, q0) = piece_note(h, env, clip, index)?;
    let ppq_at = |tick: f64| ppq_of(h, clip, q0 + (tick - first) / TPQ);
    let (stop, split) = (n.s + written_of(maps.get(h, env, clip), &n), ppq_at(to)?);
    if from <= first {
        env.stage(clip).delete(n.index);
    } else {
        let end = ppq_at(from)?;
        let factor = length_factor(h, env, clip, n.s, chan2);
        played(h, env, &mut maps, clip, &n, end - n.s, factor);
        out.intends.push(tied_len(0, note_key(n.s, n.pitch, n.chan), end - n.s, &heads_as_cuts(heads, first, from, n.s, &ppq_at)?));
        env.stage(clip).set(n.index, Some(false), None, None, None, None, None, None, true);
    }
    if split < stop - 0.5 {
        env.insert(clip, false, false, split, stop, n.chan as i32, n.pitch as i32, n.vel as i32, true);
        out.intends.push(tied_len(0, note_key(split, n.pitch, n.chan), stop - split, &heads_as_cuts(heads, to, f64::INFINITY, split, &ppq_at)?));
    }
    env.sort(clip);
    maps.save(h, env)?;
    Ok(out)
}

// ---- inserting notes (E.insert_note, E.insert_rest, E.insert_grace, E.add_grace, E.make_tuplet) ----

/// a filter of the notes an edit may take (the Lua's keep(pitch, chan), given as data): b'1' at
/// chan * 128 + pitch where it keeps the note; None: every note
pub type Keep = Option<Vec<u8>>;
fn keeps(keep: &Keep, pitch: i64, chan: i64) -> bool {
    match keep {
        None => true,
        Some(k) => (0..16).contains(&chan) && (0..128).contains(&pitch) && k.get((chan * 128 + pitch) as usize) == Some(&b'1'),
    }
}

/// where a note from QN qn to qn_end goes on a track (edit.lua's take_for, its choice): an item
/// there (made to end at `stop` when shorter), else the latest one ending within 16 QN before it
/// (made to reach the end of that bar), else a new item over that bar (`Make`)
#[derive(Clone, Debug, PartialEq)]
pub enum Where { Item { index: i32, stop: Option<f64> }, Make { start: f64, stop: f64 } }

/// edit.lua's take_for, its choice: the track's items in order, their active MIDI takes'
pub fn take_for(h: &dyn Host, track: Track, qn: f64, qn_end: f64) -> Result<Where, String> {
    let mut best: Option<(i32, f64)> = None;
    for (i, clip) in h.track_items(track) {
        let (s, e) = h.clip_span(clip).ok_or("edits: no item")?;
        if qn >= s - 1e-9 && qn < e { return Ok(Where::Item { index: i, stop: (qn_end > e).then_some(qn_end) }) }
        if e <= qn + 1e-9 && qn - e <= 16.0 && best.is_none_or(|b| e > b.1) { best = Some((i, e)) }
    }
    let bar = h.qn_measure(qn);
    let stop = qn_end.max(bar.map_or(qn_end, |m| m.2));
    if let Some((i, _)) = best { return Ok(Where::Item { index: i, stop: Some(stop) }) }
    Ok(Where::Make { start: bar.map_or(qn, |m| m.1), stop })
}
/// take_for's choice made: the item chosen
/// made longer to its stop, or a MIDI item made (not looped: made longer, it would repeat its
/// notes). The item's index on the track, and what it was made longer over (QN, from its old end
/// to its new one): for uncover, before anything goes in it.
pub fn take_make(h: &dyn Host, track: Track, qn: f64, qn_end: f64) -> Result<(i32, Option<(f64, f64)>), String> {
    match take_for(h, track, qn, qn_end)? {
        Where::Item { index, stop } => {
            let mut longer = None;
            if let Some(q) = stop {
                let it = h.items(track).and_then(|v| v.into_iter().nth(index as usize)).ok_or("edits: no item")?;
                let midi = it.take.filter(|&(_, m)| m).map(|(c, _)| c);
                let was = midi.and_then(|c| h.clip_span(c)).map(|s| s.1);
                tracks::set_item_end(h, it.id, it.take, q)?;
                if let (Some(c), Some(was)) = (midi, was) {
                    longer = h.clip_span(c).map(|s| s.1).filter(|&now| now > was + 1e-6).map(|now| (was, now));
                }
            }
            Ok((index, longer))
        }
        Where::Make { start, stop } => {
            let (t1, t2) = (h.qn_time(start).ok_or("edits: no time map")?, h.qn_time(stop).ok_or("edits: no time map")?);
            let (item, clip) = h.midi_item_new(track, t1, t2).ok_or("edits: no item made")?;
            h.item_set(item, "B_LOOPSRC", 0.0);
            let index = h.track_items(track).into_iter().find(|&(_, c)| c == clip).map(|(i, _)| i).ok_or("edits: the item made not found")?;
            Ok((index, None))
        }
    }
}

/// What an item made longer, from QN `from` to `to`, would bring back of its take: the MIDI its end
/// hid (trimmed off in the DAW, which keeps it in the take) goes first, so the item shows only what
/// the editor puts there, as the score did. The notes starting there and the controller events there
/// go (those past `to` stay hidden), and a note held past `from` ends there as it did. `edited`:
/// such a note the edit itself changed (a value made longer, a tie) keeps its length. Whether
/// anything went.
pub fn uncover(h: &dyn Host, env: &mut dyn Env, clip: Clip, from: f64, to: f64, edited: bool) -> Result<bool, String> {
    let (a, b) = (ppq_of(h, clip, from)?, ppq_of(h, clip, to)?);
    let hidden = |p: f64| p >= a - 1e-6 && p < b - 1e-6;
    let ccs: Vec<usize> = env.cc_places(clip).into_iter().enumerate().filter(|&(_, p)| hidden(p)).map(|(k, _)| k).collect();
    let st = env.stage(clip);
    let unchanged = |n: &notes::Note| n.orig.and_then(|k| st.orig.get(k)).is_some_and(|o| o.s == n.s && o.e == n.e);
    let gone: Vec<usize> = (0..st.notes.len()).filter(|&k| hidden(st.notes[k].s)).collect();
    let held: Vec<usize> = (0..st.notes.len()).filter(|&k| {
        let n = &st.notes[k];
        n.s < a - 1e-6 && (!edited || unchanged(n))
    }).collect();
    let mut map = written_map(h, env, clip);
    let mut cut = false;
    for &k in &held {
        let Some(x) = env.stage(clip).notes.get(k).cloned() else { continue };
        let n = found(0, k, &x, x.chan as i64);
        let written = written_of(&map, &n);
        if x.s + written > a + 0.5 {
            set_played(env, &mut map, clip, &n, a - x.s, (written > x.e - x.s).then(|| (x.e - x.s) / written));
            cut = true;
        }
    }
    for &k in gone.iter().rev() { env.stage(clip).delete(k); }
    for &k in ccs.iter().rev() { env.cc_delete(clip, k); }
    if gone.is_empty() && !cut && ccs.is_empty() { return Ok(false) }
    env.sort(clip);
    written_save(h, env, clip, &map)?;
    Ok(true)
}

/// uncover for an edit's fits (Out's), before the items are made longer (fit_items): each take's
/// item from where it ends now to its last fit's stop
pub fn uncover_fits(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], fits: &[Fit]) -> Result<(), String> {
    for (t, &clip) in takes.iter().enumerate() {
        let Some(stop) = fits.iter().filter(|f| f.t == t).map(|f| f.stop).reduce(f64::max) else { continue };
        let (_, e) = h.clip_span(clip).ok_or("edits: no item")?;
        if stop > e + 1e-6 { uncover(h, env, clip, e, stop, true)?; }
    }
    Ok(())
}

/// the items an edit's takes must reach further made longer (Out's fits, in order: each to its
/// stop, not looped first where it says so), as edit.lua's take_out did
pub fn fit_items(h: &dyn Host, takes: &[Clip], fits: &[Fit]) -> Result<(), String> {
    for f in fits {
        let clip = *takes.get(f.t).ok_or("edits: a fit's take not given")?;
        let track = h.clip_track(clip).ok_or("edits: no track")?;
        let it = h.items(track).ok_or("edits: no items")?.into_iter().find(|it| it.take.is_some_and(|(c, _)| c == clip))
            .ok_or("edits: no item for a take")?;
        if f.unloop { h.item_set(it.id, "B_LOOPSRC", 0.0); }
        tracks::set_item_end(h, it.id, it.take, f.stop)?;
    }
    Ok(())
}

/// E.insert_rest (edit.lua's clear_span): a rest from QN qs to qe on the takes given (a track's MIDI
/// takes, in its items' order): the notes starting inside it go, and a note sounding into it is
/// cut where it starts (a staccato note keeps its share of the shorter value); keep: the notes it
/// may take. A note is where the score has it: its written start, snapped as the score snaps it, so
/// one played a little early or late (humanized) goes or stays with the beat it's written on
pub fn clear_span(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], qs: f64, qe: f64, keep: &Keep) -> Result<Out, String> {
    clear_voice_span(h, env, takes, qs, qe, keep, None)
}
/// ...of one voice's notes only (voice2: voice 2's, else voice 1's; none: every voice's)
pub fn clear_voice_span(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], qs: f64, qe: f64, keep: &Keep, voice2: Option<bool>) -> Result<Out, String> {
    let tick = |q: f64| round(q * theory::TPQ as f64);
    let (t1, t2) = (tick(qs), tick(qe));
    let mut out = Out::default();
    for (t, &clip) in takes.iter().enumerate() {
        let rs = ppq_of(h, clip, qs)?;
        let mut map = written_map(h, env, clip);
        let in_voice2 = voice2_of(h, clip);
        let count = env.stage(clip).notes.len();
        for k in (0..count).rev() {
            let Some(x) = env.stage(clip).notes.get(k).cloned() else { continue };
            let (s, e, c, p) = (x.s, x.e, x.chan as i64, x.pitch as i64);
            if !keeps(keep, p, c) || voice2.is_some_and(|v| in_voice2(s, c, p) != v) { continue }
            let n = found(t, k, &x, c);
            let written = written_of(&map, &n);
            let ws = map.lay.as_ref().and_then(|l| l.get(&note_key(s, p, c))).map_or(s, |r| r.s);
            let (a, b) = (tick(qn_of(h, clip, ws)?), tick(qn_of(h, clip, ws + written)?));
            let at = crate::model::snap_auto(a, (b - a).max(1));
            let (held, w) = (at < t1 && ws + written > rs + 0.5, (rs - ws + 0.5).floor());
            if (at >= t1 && at < t2) || (held && w < 1.0) {
                env.stage(clip).delete(k);
            } else if held {
                // (written to end where the span starts; played no further, a note played late too)
                let share = if written > e - s { (e - s) / written } else { 1.0 };
                set_played(env, &mut map, clip, &n, w, Some(share.min((rs - s) / w)));
                if map.lay.is_some() { out.intends.push(Intend::len(t, note_key(s, p, c), w)) }
            }
        }
        env.sort(clip);
        written_save(h, env, clip, &map)?;
    }
    Ok(out)
}

/// E.insert_note's note: the takes given unselected (the editor's, then the one it goes in: the
/// last, take_for's), and a note from QN qs to qe put in that one, selected (sorted in: MIDI's)
#[allow(clippy::too_many_arguments)]
pub fn insert_note(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], qs: f64, qe: f64, pitch: i64, vel: i64, chan: i64) -> Result<Out, String> {
    let clip = *takes.last().ok_or("edits: no take")?;
    for &t in takes { env.select_all(t, false) }
    let (s, e) = (ppq_of(h, clip, qs)?, ppq_of(h, clip, qe)?);
    env.insert(clip, true, false, s, e, chan as i32, pitch as i32, vel as i32, false);
    Ok(Out::default())
}

pub const GRACE_KEY: &str = "ScoreEditor.grace";
/// a grace note's length: a 32nd, just before its main note
pub(crate) const GRACE_QN: f64 = 1.0 / 8.0;

/// a grace note's flag kept at ppq ("a" acciaccatura, "p" appoggiatura: edit.lua's grace_mark), the
/// flags of notes no longer there dropped
fn grace_mark(h: &dyn Host, env: &mut dyn Env, clip: Clip, ppq: f64, kind: &[u8]) -> Result<(), String> {
    let mut map = take::graces(&get(h, clip, GRACE_KEY));
    let k = take::Key(Num::I(int(ppq)?));
    match map.iter_mut().find(|e| e.0 == k) {
        Some(e) => e.1 = kind.to_vec(),
        None => map.push((k, kind.to_vec())),
    }
    graces_save(h, env, clip, &map);
    Ok(())
}
/// a take's grace flags written back: those of notes still there
fn graces_save(h: &dyn Host, env: &mut dyn Env, clip: Clip, map: &[(take::Key, Vec<u8>)]) {
    let alive: HashSet<i64> = env.stage(clip).notes.iter().map(|n| round(n.s)).collect();
    let mut parts: Vec<Vec<u8>> = Vec::new();
    for (k, f) in map {
        let at = match k.0 { Num::I(i) => Some(i), Num::F(x) if x.fract() == 0.0 && x.abs() < 9.0e15 => Some(x as i64), _ => None };
        if at.is_some_and(|i| alive.contains(&i)) { parts.push([tostring(k.0).as_bytes(), b":", f].concat()) }
    }
    parts.sort();
    h.clip_set(clip, GRACE_KEY, &String::from_utf8_lossy(&parts.join(&b' ')));
}

/// E.insert_grace's note: a grace note of `pitch` in the take given (take_for's), a 32nd before QN q,
/// selected, flagged `kind`
pub fn insert_grace(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], q: f64, pitch: i64, kind: &[u8]) -> Result<Out, String> {
    let clip = *takes.first().ok_or("edits: no take")?;
    let (s, e) = (ppq_of(h, clip, q - GRACE_QN)?, ppq_of(h, clip, q)?);
    env.insert(clip, true, false, s, e, 0, pitch as i32, 90, true);
    env.sort(clip);
    grace_mark(h, env, clip, s, kind)?;
    Ok(Out::default())
}

/// E.add_grace: a grace note before each selected note's chord (its first note's), a step of the
/// key above it (the key given, or each note's own: keys; none, C major), or the drum given (a flam)
pub fn add_grace(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], keys: &PerNote, to: &PerNote, kind: &[u8]) -> Result<Out, String> {
    let notes = selected(h, env, takes);
    let mut done: HashSet<(Clip, i64)> = HashSet::new();
    for n in &notes {
        let clip = takes[n.t];
        if !done.insert((clip, round(n.s))) { continue }
        let f = keys.get(&(n.t, n.index)).copied().flatten().map_or(0, |v| v as i64);
        let (step, _, octave) = theory::spell(n.pitch, f, false);
        let up = imod(step + 1, 7) as usize;
        let oct = octave + if step == 6 { 1 } else { 0 };
        let p = given(to, n).unwrap_or((oct + 1) * 12 + STEP_PC[up] + theory::key_alters(f)[up]);
        let s = ppq_of(h, clip, n.qs - GRACE_QN)?;
        env.insert(clip, false, false, s, n.s, n.chan as i32, p as i32, n.vel as i32, true);
        env.sort(clip);
        grace_mark(h, env, clip, s, kind)?;
    }
    Ok(Out::default())
}

/// E.make_tuplet: the selected notes made a tuplet of n (3 in the time of 2; 5, 6, 7 in the time of
/// 4; more in the time of 8), in each take from where they start, their rhythm compressed; the
/// group holds n of the first note's value, the rest of it, and the time the notes took beyond it,
/// rests over what was there (in every MIDI take of the track: keep, the notes they may take). The
/// takes from `sel` on are the tracks' others. Answers the tick where the first group ends.
pub fn tuplet(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], sel: usize, n: i64, keep: &Keep) -> Result<Out, String> {
    let notes = selected(h, env, &takes[..sel]);
    let mut out = Out::default();
    if notes.is_empty() || n == 0 { return Ok(out) }
    let normal = if n < 4 { 2.0 } else if n < 8 { 4.0 } else { 8.0 };
    let r = normal / n as f64;
    let mut groups: Vec<(usize, Vec<Sel>)> = Vec::new();
    for nt in &notes {
        match groups.iter_mut().find(|g| takes[g.0] == takes[nt.t]) {
            Some(g) => g.1.push(nt.clone()),
            None => groups.push((nt.t, vec![nt.clone()])),
        }
    }
    let mut maps = WMaps::default();
    for (t, list) in &groups {
        let clip = takes[*t];
        maps.get(h, env, clip);
        let (q0, mut q_end) = (list[0].qs, list[0].qs);
        let mut first_w = None;
        let mut wqs = Vec::with_capacity(list.len());
        for nt in list {
            let w = written_of(maps.get(h, env, clip), nt);
            let wq = qn_of(h, clip, nt.s + w)? - nt.qs;
            first_w.get_or_insert(wq);
            q_end = q_end.max(nt.qs + wq);
            wqs.push(wq);
        }
        let first_w = first_w.unwrap_or(0.0);
        let mut moved: HashSet<String> = HashSet::new();
        for (nt, &wq) in list.iter().zip(&wqs) {
            let s2 = (ppq_of(h, clip, q0 + (nt.qs - q0) * r)? + 0.5).floor();
            let e2 = (ppq_of(h, clip, q0 + (nt.qs - q0 + wq) * r)? + 0.5).floor();
            env.stage(clip).set(nt.index, None, None, Some(s2), Some((s2 + 1.0).max(e2)), None, None, None, true);
            maps.get(h, env, clip).map.remove(&note_key(nt.s, nt.pitch, nt.chan));
            out.intends.push(Intend::len(*t, note_key(s2, nt.pitch, nt.chan), e2 - s2));
            moved.insert(note_key(s2, nt.pitch, nt.chan));
        }
        env.sort(clip);
        maps.save(h, env)?;
        // rests: the rest of the group, and what the notes no longer take (the other notes starting
        // there go)
        let c1 = q0 + (q_end - q0) * r;
        let c2 = q_end.max(q0 + first_w * normal);
        if c2 > c1 + 1e-9 {
            let track = h.clip_track(clip).ok_or("edits: no track")?;
            for (_, tk) in h.track_items(track) {
                if !takes.contains(&tk) { return Err("edits: a take of the track not given".into()) }
                let (a, b) = (ppq_of(h, tk, c1)?, ppq_of(h, tk, c2)?);
                let count = env.stage(tk).notes.len();
                for k in (0..count).rev() {
                    let Some(x) = env.stage(tk).notes.get(k).cloned() else { continue };
                    let (p, c) = (x.pitch as i64, x.chan as i64);
                    if x.s >= a - 0.5 && x.s < b - 0.5 && keeps(keep, p, c) && !(tk == clip && moved.contains(&note_key(x.s, p, c))) {
                        env.stage(tk).delete(k);
                    }
                }
                env.sort(tk);
            }
        }
        if out.end.is_none() { out.end = Some((c1.max(q0 + first_w * normal) * TPQ + 0.5).floor()) }
    }
    Ok(out)
}

// ---- copied notes and markings, and their pasting in a take ----

pub const LOOK_KEY: &str = "ScoreEditor.notation";
pub const ORN_KEY: &str = "ScoreEditor.ornament";
pub const MARKS_KEY: &str = "ScoreEditor.custom_marks";

/// E.look_key: a chord's key in its take's notation flags ("ppq"; voice 2's, MIDI channel 2: "ppq/2")
pub(crate) fn look_key(ppq: f64, chan: i64) -> Vec<u8> { format!("{}{}", round(ppq), if layer::second(chan) { "/2" } else { "" }).into_bytes() }
type Looks = Vec<(Vec<u8>, Vec<u8>)>;
/// where the take's voices' notes start, by look key
fn looks_alive(env: &mut dyn Env, clip: Clip) -> HashMap<Vec<u8>, i64> {
    env.stage(clip).notes.iter().map(|n| (look_key(n.s, n.chan as i64), round(n.s))).collect()
}
/// edit.lua's looks_read: a take's notation flags (a voice-2 chord's kept as "ppq", before voices
/// had their own, its own where no voice-1 note starts there), and where its notes start
fn looks_read(h: &dyn Host, env: &mut dyn Env, clip: Clip) -> (Looks, HashMap<Vec<u8>, i64>) {
    let alive = looks_alive(env, clip);
    (looks_of(h, clip, &alive), alive)
}
/// looks_read's flags, the take's notes starting where `alive` says
fn looks_of(h: &dyn Host, clip: Clip, alive: &HashMap<Vec<u8>, i64>) -> Looks {
    let mut map = take::looks(&get(h, clip, LOOK_KEY));
    let has = |m: &Looks, k: &[u8]| m.iter().any(|(o, _)| o == k);
    for (k, ppq) in alive {
        let one = ppq.to_string().into_bytes();
        if *k != one && has(&map, &one) && !alive.contains_key(&one) && !has(&map, k) {
            let f = map.iter().position(|(o, _)| *o == one).map(|i| map.remove(i).1);
            take::put(&mut map, k.clone(), f);
        }
    }
    map
}
/// written back: the flags of chords still there
fn looks_save(h: &dyn Host, clip: Clip, map: &Looks, alive: &HashMap<Vec<u8>, i64>) {
    let mut parts: Vec<Vec<u8>> = map.iter().filter(|(k, _)| alive.contains_key(k)).map(|(k, f)| [k.as_slice(), b":", f].concat()).collect();
    parts.sort();
    h.clip_set(clip, LOOK_KEY, &String::from_utf8_lossy(&parts.join(&b' ')));
}

/// Lua's `%d` of a number: an error where it has no integer
fn dfmt(n: Num) -> Result<i64, String> {
    match lua_key(n) { Num::I(i) => Ok(i), Num::F(x) => Err(format!("edits: {x} has no integer representation")) }
}
/// edit.lua's orn_write: "ppq:kind:up:down[:end[:key]]" sorted
fn orn_write(h: &dyn Host, clip: Clip, map: &[(take::Key, take::Orn)]) -> Result<(), String> {
    let mut parts = Vec::new();
    for (k, o) in map {
        let mut p = format!("{}:", dfmt(k.0)?).into_bytes();
        p.extend(&o.kind);
        p.extend(format!(":{}:{}", dfmt(o.up)?, dfmt(o.down)?).as_bytes());
        if let Some(e) = o.e {
            p.extend(format!(":{}", int(e.f())?).as_bytes());
            if let Some(key) = o.k { p.push(b':'); p.extend(tostring(key).as_bytes()) }
        }
        parts.push(p);
    }
    parts.sort();
    h.clip_set(clip, ORN_KEY, &String::from_utf8_lossy(&parts.join(&b' ')));
    Ok(())
}

/// a number as the copy carries it: a whole one an integer
fn whole(n: Num) -> Num {
    match n { Num::F(x) if x.fract() == 0.0 && x.abs() < 9007199254740992.0 => Num::I(x as i64), n => n }
}

/// a copied note, by its distance (QN) from the copy's start: as written (where, how long, what
/// pitch, how loud where that's known) and as played (its start from the written one, how long, what
/// pitch, how loud), whether it plays a staccato's share of what's written, and what its take keeps
/// of it: crossed to the other staff, its chord's look, its spelling, grace flag and ornament (with a
/// trill line's end, from the copy's start)
#[derive(Clone, Debug, PartialEq)]
pub struct CopiedNote {
    pub dq: f64, pub len: f64, pub off: f64, pub played: f64, pub pitch: i64, pub ppitch: i64, pub vel: i64, pub wvel: Option<f64>,
    pub chan: i64, pub muted: bool, pub staccato: bool, pub cross: Option<Num>, pub look: Option<Vec<u8>>, pub spell: Option<i64>,
    pub grace: Option<Vec<u8>>, pub ornament: Option<(take::Orn, Option<f64>)>,
}
/// a copied custom marking
#[derive(Clone, Debug, PartialEq)]
pub struct CopiedMark { pub dq: f64, pub pitch: Num, pub effect: Option<Vec<u8>>, pub text: Vec<u8>, pub class: Option<Vec<u8>> }
/// a copied CC lane: whether it's the dynamics', the value in force where the copy starts (none:
/// none), its points ({ QN, value, shape, a marking repeated there })
#[derive(Clone, Debug, PartialEq)]
pub struct CopiedLane { pub cc: i64, /** voice 2's */ pub chan2: bool, pub dynamics: bool, pub start: Option<i32>, pub pts: Vec<(f64, i32, i32, bool)> }
/// what a copy takes of one staff: the lanes and custom text markings are notation, so a pasted
/// passage plays and reads like the copied one
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Copied { pub notes: Vec<CopiedNote>, pub marks: Vec<CopiedMark>, pub lanes: Vec<CopiedLane> }

/// A copied staff pasted in a take (take_make's: its span, QN q1 to q2, cleared before), the takes'
/// notes unselected: its lanes (cc::paste_lanes; the dynamics' to the track's own CC, dyn_cc); the
/// custom markings in the span replaced by the copy's (those of notes `keep` keeps in either voice: a
/// grand staff's one staff, its pitches'); and its notes, selected: the MIDI as the copy played, the score as it
/// was written (intends: where, what pitch, how long, how loud), with their looks, spellings, grace
/// flags, ornaments and crossings, and the staccato notes' shares.
#[allow(clippy::too_many_arguments)]
pub fn paste(h: &dyn Host, env: &mut dyn Env, clip: Clip, q1: f64, q2: f64, part: &Copied, dyn_cc: Option<i64>, keep: &Keep) -> Result<Out, String> {
    env.select_all(clip, false);
    cc::paste_lanes(h, env, clip, q1, q2, &part.lanes, dyn_cc)?;
    let at = |q: f64| -> Result<f64, String> { Ok((ppq_of(h, clip, q)? + 0.5).floor()) };
    let mut kept = Vec::new();
    for m in take::custom_marks(&get(h, clip, MARKS_KEY)) {
        let q = qn_of(h, clip, m.ppq.f())?;
        if q < q1 - 1e-9 || q >= q2 - 1e-9 { kept.push(m) }
    }
    for m in part.marks.iter().filter(|m| [0, 1].iter().any(|&chan| keeps(keep, m.pitch.f() as i64, chan))) {
        kept.push(take::Mark { ppq: Num::F(ppq_of(h, clip, q1 + m.dq)?), pitch: m.pitch, effect: m.effect.clone(), text: m.text.clone(),
                               class: m.class.clone() });
    }
    h.clip_set(clip, MARKS_KEY, &String::from_utf8_lossy(&take::custom_marks_text(&kept)?));
    let mut cmap = cross_map(h, clip);
    let (mut looks, _) = looks_read(h, env, clip);
    let mut spellings = spell_map(h, clip);
    let mut orns = take::orn_entries(&get(h, clip, ORN_KEY));
    let mut graces = take::graces(&get(h, clip, GRACE_KEY));
    let mut out = Out::default();
    let mut shares: Vec<(String, f64, f64)> = Vec::new();             // (the staccato notes' shares: written, played)
    for n in &part.notes {
        let ws = at(q1 + n.dq)?;
        let s = at(q1 + n.dq + n.off)?;
        let e = (s + 1.0).max(at(q1 + n.dq + n.off + n.played)?);
        let w = at(q1 + n.dq + n.len)? - ws;
        env.insert(clip, true, n.muted, s, e, n.chan as i32, n.ppitch as i32, n.vel as i32, true);
        let key = note_key(s, n.ppitch, n.chan);
        if n.staccato { shares.push((key.clone(), w, e - s)) }
        out.intends.push(Intend { t: 0, key: key.clone(), s: Some(ws), p: Some(n.pitch as f64), len: Some(w), vel: n.wvel.or(Some(n.vel as f64)), cuts: None });
        take::put(&mut looks, look_key(s, n.chan), n.look.clone());
        take::put(&mut spellings, key.into_bytes(), n.spell);
        let at_s = take::Key(Num::I(s as i64));
        take::put(&mut graces, at_s, n.grace.clone());
        let orn = match &n.ornament {
            Some((o, end)) => Some(take::Orn { e: match end { Some(d) => Some(Num::F(at(q1 + d)?)), None => None }, ..o.clone() }),
            None => None,
        };
        take::put(&mut orns, at_s, orn);
        cross_set(&mut cmap, s as i64, n.cross.unwrap_or(Num::I(0)));   // (none: not one left from a note that was there)
    }
    env.sort(clip);
    cross_save(h, env, clip, &cmap);
    let alive = looks_alive(env, clip);
    looks_save(h, clip, &looks, &alive);
    spell_save(h, env, clip, &spellings);
    orn_write(h, clip, &orns)?;
    graces_save(h, env, clip, &graces);
    if !shares.is_empty() {                                         // (kept with the take's written lengths)
        let mut m = WMap { map: staccato_map(h, clip), lay: None };
        for (k, w, p) in shares { m.map.insert(k, (w, p)); }
        written_save(h, env, clip, &m)?;
    }
    Ok(out)
}

// ---- copying: one staff's part of what a copy takes ----

pub const MARK_REPEAT_KEY: &str = "ScoreEditor.mark_repeats";

/// N.mark_repeats: "(%d+):([%d%.%-]+)" -> { cc, ppq } (the place None where tonumber reads none)
fn mark_repeats(v: &[u8]) -> Vec<(Num, Option<Num>)> {
    use crate::track::{at, gmatch, run};
    gmatch(v, |i| {
        let a = run(v, i, |c| c.is_ascii_digit())?;
        if !at(v, a, b':') { return None }
        let b = run(v, a + 1, |c| c.is_ascii_digit() || c == b'.' || c == b'-')?;
        Some((b, (tonumber(&v[i..a])?, tonumber(&v[a + 1..b]))))
    })
}
/// N.mark_repeat_at: whether controller cc has a repeated marking at ppq (an error where the Lua's
/// arithmetic meets one of cc it couldn't place)
fn mark_repeat_at(repeats: &[(Num, Option<Num>)], cc: i64, ppq: f64) -> Result<bool, String> {
    for &(c, p) in repeats {
        if !crate::project::num_eq(c, Num::I(cc)) { continue }
        let p = p.ok_or("edits: a repeated marking without its place")?;
        if (p.f() - ppq).abs() < 0.5 { return Ok(true) }
    }
    Ok(false)
}
/// edit.lua's take_at: of a track's MIDI takes (in its items' order), the first whose item holds QN q
fn take_at(h: &dyn Host, items: &[(i32, Clip)], q: f64) -> Result<Option<Clip>, String> {
    for &(_, clip) in items {
        let (s, e) = h.clip_span(clip).ok_or("edits: no item")?;
        if q >= s - 1e-9 && q < e { return Ok(Some(clip)) }
    }
    Ok(None)
}
/// the value of an integer key (a take's map read by Lua: crossings, grace flags, ornaments)
fn at_key<V: Clone>(map: &[(take::Key, V)], k: i64) -> Option<V> {
    let k = take::Key(Num::I(k));
    map.iter().find(|(o, _)| *o == k).map(|(_, v)| v.clone())
}

/// what a copy reads of a take its notes are in (its maps, crossings and metadata), its notes as
/// they are (a copy is no edit: nothing staged)
struct Read { clip: Clip, notes: Vec<score_host::Note>, map: WMap, cross: CrossMap, looks: Looks, spell: SpellMap,
              graces: Vec<(take::Key, Vec<u8>)>, orns: Vec<(take::Key, take::Orn)> }
fn read_take(h: &dyn Host, clip: Clip) -> Read {
    let notes = h.notes(clip);
    let map = layered(h, clip, || notes.iter().map(|n| (n.start, n.pitch as i64, n.chan as i64)).collect());
    let alive: HashMap<Vec<u8>, i64> = notes.iter().map(|n| (look_key(n.start, n.chan as i64), round(n.start))).collect();
    let looks = looks_of(h, clip, &alive);
    Read { clip, map, cross: cross_map(h, clip), looks, spell: spell_map(h, clip), graces: take::graces(&get(h, clip, GRACE_KEY)),
           orns: take::orn_entries(&get(h, clip, ORN_KEY)), notes }
}

/// a take's notation lane as it is, with its events' shapes (a controller's on one side); None: the
/// lanes are off, the MIDI has them
pub type LaneView<'v> = dyn FnMut(Clip, i32, bool) -> Option<Shaped> + 'v;

/// What a copy takes of one staff, QN q1 to q2, its notes given (refs: their takes and places in them): a reader,
/// outside any edit. The notes as written (the written layer's start, pitch, length and velocity,
/// else the staccato map's length) and as played, with their crossings, looks, spellings, grace
/// flags and ornaments; the custom markings of the track's MIDI takes in the span; its lanes (ccs;
/// dyn_cc: the dynamics'; voices: whose, voice 2's or not), each one's points in the span (from a tick and a half
/// before each end; a point on q1's tick, at an item's start, a tick before it) in time order, the
/// last one square, and the value in force before it in the take holding q1 (a switch lane's 0 where
/// none).
#[allow(clippy::too_many_arguments)]
pub fn copy(h: &dyn Host, view: &mut LaneView, track: Track, refs: &[(Clip, usize)], q1: f64, q2: f64, ccs: &[i64], dyn_cc: Option<i64>, voices: &[bool])
            -> Result<Copied, String> {
    let mut o = Copied::default();
    let mut reads: Vec<Read> = Vec::new();
    for &(clip, index) in refs {
        let k = match reads.iter().position(|r| r.clip == clip) {
            Some(k) => k,
            None => { reads.push(read_take(h, clip)); reads.len() - 1 }
        };
        let r = &reads[k];
        let n = r.notes.get(index).ok_or("edits: no note to copy")?;
        let (s, e, pitch, chan) = (n.start, n.end, n.pitch as i64, n.chan as i64);
        // written (the score) and played (the MIDI) apart, so a played tweak stays one
        let key = note_key(s, pitch, chan);
        let rec = r.map.lay.as_ref().and_then(|l| l.get(&key));
        let ws = rec.map_or(s, |x| x.s);
        let w = written_of(&r.map, &Sel { t: 0, index, s, e, pitch, chan, vel: n.vel as i64, qs: 0.0, qe: 0.0 });
        let (wq, qs) = (qn_of(h, clip, ws)?, qn_of(h, clip, s)?);
        let look = look_key(s, chan);
        let ornament = match at_key(&r.orns, round(s)) {
            Some(orn) => {
                let end = match orn.e { Some(e) => Some(qn_of(h, clip, e.f())? - q1), None => None };
                Some((take::Orn { up: whole(orn.up), down: whole(orn.down), k: orn.k.map(whole), e: None, kind: orn.kind }, end))
            }
            None => None,
        };
        o.notes.push(CopiedNote {
            dq: wq - q1, len: qn_of(h, clip, ws + w)? - wq, off: qs - wq, played: qn_of(h, clip, e)? - qs,
            pitch: rec.map_or(pitch, |x| imod(x.p, 128)), ppitch: pitch, vel: n.vel as i64, wvel: rec.and_then(|x| x.vel), chan, muted: n.muted,
            staccato: r.map.map.get(&key).is_some_and(|&(_, p)| ((e - s) - p).abs() < 1.0),
            cross: at_key(&r.cross, round(s)).map(whole),
            look: r.looks.iter().find(|(k, _)| *k == look).map(|(_, f)| f.clone()),
            spell: r.spell.iter().find(|(k, _)| k.as_slice() == key.as_bytes()).map(|(_, st)| *st),
            grace: at_key(&r.graces, round(s)), ornament,
        });
    }
    // the custom markings in the span, of every MIDI take of the track
    let items = h.track_items(track);
    for &(_, clip) in &items {
        for m in take::custom_marks(&get(h, clip, MARKS_KEY)) {
            let q = qn_of(h, clip, m.ppq.f())?;
            if q < q1 - 1e-9 || q >= q2 - 1e-9 { continue }
            o.marks.push(CopiedMark { dq: q - q1, pitch: whole(m.pitch), effect: m.effect, text: m.text, class: m.class });
        }
    }
    // the lanes (the voice's; legato's on channel 1 always)
    let first = take_at(h, &items, (q1 * TPQ + 0.5).floor() / TPQ)?;
    let mut repeats: Vec<(Clip, Vec<(Num, Option<Num>)>)> = Vec::new();
    for (&cc, &chan2) in voices.iter().flat_map(|v2| ccs.iter().map(move |cc| (cc, v2))) {
        let dynamics = dyn_cc == Some(cc);
        if cc == crate::codes::CC_LEGATO && o.lanes.iter().any(|l| l.cc == cc) { continue }
        let chan2 = chan2 && cc != crate::codes::CC_LEGATO;
        let mut start = (!dynamics).then_some(0);
        let mut pts: Vec<(f64, i32, i32, bool)> = Vec::new();
        for &(_, clip) in &items {
            let from = ppq_of(h, clip, q1)?;
            let (lo, hi) = (from - 1.5, ppq_of(h, clip, q2)? - 1.5);
            let evs = match view(clip, cc as i32, chan2) { Some(v) => v, None => midi_lane(h, clip, cc as i32, chan2) };
            for (_, ppq, value, shape) in evs {
                if ppq < lo {
                    if first == Some(clip) { start = Some(value) }
                } else if ppq < hi {
                    // (on its note's own tick, at an item's start: it belongs a tick before the note)
                    let at = if (ppq - from).abs() < 0.5 { ppq - 1.0 } else { ppq };
                    let k = match repeats.iter().position(|(c, _)| *c == clip) {
                        Some(k) => k,
                        None => { repeats.push((clip, mark_repeats(&get(h, clip, MARK_REPEAT_KEY)))); repeats.len() - 1 }
                    };
                    let repeated = mark_repeat_at(&repeats[k].1, cc, ppq)?;
                    pts.push((qn_of(h, clip, at)? - q1, value, shape, repeated));
                }
            }
        }
        lua_sort(&mut pts, |a, b| a.0 < b.0);
        if let Some(p) = pts.last_mut() { p.2 = 0 }              // (a hairpin running out of the span stops there)
        o.lanes.push(CopiedLane { cc, chan2, dynamics, start, pts });
    }
    Ok(o)
}

// ---- notation flags (E.flip_articulations, E.set_look, E.set_beam_stems) ----

/// the notation flags of the takes an edit reads (looks_read once each), by their place
#[derive(Default)]
struct LookMaps(Vec<(usize, Looks, HashMap<Vec<u8>, i64>)>);
impl LookMaps {
    fn of(&mut self, h: &dyn Host, env: &mut dyn Env, takes: &[Clip], t: usize) -> usize {
        match self.0.iter().position(|e| e.0 == t) {
            Some(i) => i,
            None => {
                let (map, alive) = looks_read(h, env, takes[t]);
                self.0.push((t, map, alive));
                self.0.len() - 1
            }
        }
    }
    fn save(&self, h: &dyn Host, takes: &[Clip]) {
        for (t, map, alive) in &self.0 { looks_save(h, takes[*t], map, alive) }
    }
}
fn flags_at(map: &Looks, k: &[u8]) -> Vec<u8> { map.iter().find(|(o, _)| o == k).map(|(_, f)| f.clone()).unwrap_or_default() }
/// a take's note by its index on the stage: its start and channel
fn note_at(env: &mut dyn Env, clip: Clip, index: usize) -> Option<(f64, i64)> {
    env.stage(clip).notes.get(index).map(|n| (n.s, n.chan as i64))
}

/// E.flip_articulations: the chords of the notes `refs` (take, index) have their articulations on
/// the other side ("a" in the take's notation flags, toggled)
pub fn flip_articulations(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], refs: &[(usize, usize)]) -> Result<Out, String> {
    let mut maps = LookMaps::default();
    let mut keys: Vec<(usize, Vec<u8>)> = Vec::new();
    for &(t, index) in refs {
        let mi = maps.of(h, env, takes, t);
        let (s, chan) = note_at(env, takes[t], index).ok_or("edits: no note to flip the articulations of")?;
        let k = look_key(s, chan);
        if !keys.iter().any(|(m, o)| *m == mi && *o == k) { keys.push((mi, k)) }
    }
    for (mi, k) in keys {
        let map = &mut maps.0[mi].1;
        let f = flags_at(map, &k);
        let f: Vec<u8> = if f.contains(&b'a') { f.into_iter().filter(|&c| c != b'a').collect() } else { [f.as_slice(), b"a"].concat() };
        take::put(map, k, (!f.is_empty()).then_some(f));
    }
    maps.save(h, takes);
    Ok(Out::default())
}

/// E.set_look: the selected chords' stems (kind "stem": value "u", "d", none, or "flip": the other
/// way from how the score draws them, `up` the chords it draws up) or beams (else: "b", "j", "n",
/// none, "together": every chord but each take's first joined, "rests": a chord after a rest in the
/// selection joined over it, the others as they are)
pub fn set_look(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], kind: &[u8], value: Option<&[u8]>, up: &[(usize, Vec<u8>)]) -> Result<Out, String> {
    let notes = selected(h, env, takes);
    let mut maps = LookMaps::default();
    let mut starts: Vec<Vec<(Vec<u8>, i64)>> = Vec::new();      // (by the maps' place: look key -> its start)
    for n in &notes {
        let mi = maps.of(h, env, takes, n.t);
        if starts.len() <= mi { starts.push(Vec::new()) }
        let k = look_key(n.s, n.chan);
        let st = &mut starts[mi];
        match st.iter_mut().find(|(o, _)| *o == k) { Some(e) => e.1 = round(n.s), None => st.push((k, round(n.s))) }
    }
    // (the selection's first chord in each take; the chords after a gap, a rest, in it)
    let mut first: Vec<Option<Vec<u8>>> = Vec::new();
    let mut after_rest: Vec<HashSet<Vec<u8>>> = Vec::new();
    for (mi, st) in starts.iter().enumerate() {
        let t = maps.0[mi].0;
        let mut list = st.clone();
        list.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        first.push(list.first().map(|e| e.0.clone()));
        let m = written_map(h, env, takes[t]);
        let mut ends: HashMap<Vec<u8>, f64> = HashMap::new();
        for n in notes.iter().filter(|n| n.t == t) {
            let e = n.s + written_of(&m, n);
            let k = look_key(n.s, n.chan);
            let now = ends.get(&k).copied().unwrap_or(0.0);
            ends.insert(k, if e > now { e } else { now });
        }
        let mut after = HashSet::new();
        for i in 1..list.len() {
            if ends.get(&list[i - 1].0).copied().unwrap_or(0.0) < (list[i].1 - 1) as f64 { after.insert(list[i].0.clone()); }
        }
        after_rest.push(after);
    }
    let strip: &[u8] = if kind == b"stem" { b"ud" } else { b"bjn" };
    for (mi, st) in starts.iter().enumerate() {
        let t = maps.0[mi].0;
        let map = &mut maps.0[mi].1;
        for (k, _) in st {
            let had = flags_at(map, k);
            let mut f: Vec<u8> = had.iter().copied().filter(|c| !strip.contains(c)).collect();
            let mut v: Option<Vec<u8>> = value.map(<[u8]>::to_vec);
            if v.as_deref() == Some(b"flip") {
                v = Some(if up.iter().any(|(ut, uk)| *ut == t && uk == k) { b"d".to_vec() } else { b"u".to_vec() });
            }
            if v.as_deref() == Some(b"together") { v = (first[mi].as_ref() != Some(k)).then(|| b"j".to_vec()) }
            if v.as_deref() == Some(b"rests") {
                if after_rest[mi].contains(k) { v = Some(b"j".to_vec()) } else { v = None; f = had.clone() }
            }
            if let Some(v) = v { f.extend(v) }
            take::put(map, k.clone(), (!f.is_empty()).then_some(f));
        }
    }
    maps.save(h, takes);
    Ok(Out::default())
}

/// E.set_beam_stems: the stems of the notes `refs` (take, index, the direction chosen for it) one
/// way, by their chords' notation flags (a beam dragged across them, or flipped with them)
pub fn set_beam_stems(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], refs: &[(usize, usize, Vec<u8>)]) -> Result<Out, String> {
    let mut maps = LookMaps::default();
    for (t, index, chosen) in refs {
        let mi = maps.of(h, env, takes, *t);
        let Some((s, chan)) = note_at(env, takes[*t], *index) else { continue };
        let k = look_key(s, chan);
        let map = &mut maps.0[mi].1;
        let mut f: Vec<u8> = flags_at(map, &k).into_iter().filter(|c| *c != b'u' && *c != b'd').collect();
        f.extend(chosen);
        take::put(map, k, Some(f));
    }
    maps.save(h, takes);
    Ok(Out::default())
}

/// the beam flags of the chords of the notes `refs` (take, index, its flag: "b" broken from the chord
/// before, "j" joined to it, none: as the score beams it), each in place of the one its chord had
pub fn set_beam_looks(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], refs: &[(usize, usize, Vec<u8>)]) -> Result<Out, String> {
    let mut maps = LookMaps::default();
    for (t, index, flag) in refs {
        let mi = maps.of(h, env, takes, *t);
        let Some((s, chan)) = note_at(env, takes[*t], *index) else { continue };
        let k = look_key(s, chan);
        let map = &mut maps.0[mi].1;
        let mut f: Vec<u8> = flags_at(map, &k).into_iter().filter(|c| !b"bjn".contains(c)).collect();
        f.extend(flag);
        take::put(map, k, (!f.is_empty()).then_some(f));
    }
    maps.save(h, takes);
    Ok(Out::default())
}

// ---- a rest deleted, its gap closed (E.close_gap) ----

/// E.close_gap: the notes of the takes (a track's) from the rest's end (ticks t2) to their bar's
/// end move back by its length (from t1); keep: one staff of a grand staff (none: the whole track,
/// and its CCs move with its notes, from a little before it, where a note's come)
pub fn close_gap(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], t1: f64, t2: f64, bar_end: f64, keep: &Keep) -> Result<Out, String> {
    for &clip in takes {
        let a = ppq_of(h, clip, t2 / TPQ)?;
        let b = ppq_of(h, clip, bar_end / TPQ)?;
        let d = a - ppq_of(h, clip, t1 / TPQ)?;
        let early = a - ppq_of(h, clip, t2 / TPQ - 1.0 / 32.0)?;
        let count = env.stage(clip).notes.len();
        for k in 0..count {
            let (s, e, pitch, chan) = { let n = &env.stage(clip).notes[k]; (n.s, n.e, n.pitch as i64, n.chan as i64) };
            if s >= a - 0.5 && s < b - 0.5 && keeps(keep, pitch, chan) {
                env.stage(clip).set(k, None, None, Some(s - d), Some(e - d), None, None, None, true);
            }
        }
        if keep.is_none() {
            for (k, ppq) in env.cc_places(clip).into_iter().enumerate() {
                if ppq >= a - early && ppq < b - early { env.cc_move(clip, k, ppq - d) }
            }
        }
        env.sort(clip);
    }
    Ok(Out::default())
}

// ---- earlier projects' voice lists (E.voices_to_channels) ----

/// whether a take keeps such a list
pub fn keeps_voices(h: &dyn Host, clip: Clip) -> bool { !voice_read(h, clip).is_empty() }

/// E.voices_to_channels: the notes a take's voice list (P_EXT ScoreEditor.voice, "ppq:pitch")
/// names onto MIDI channel 2, the list emptied
pub fn voices_to_channels(h: &dyn Host, env: &mut dyn Env, takes: &[Clip]) -> Result<Out, String> {
    for &clip in takes {
        let set = voice_read(h, clip);
        let count = env.stage(clip).notes.len();
        for k in 0..count {
            let key = { let n = &env.stage(clip).notes[k]; format!("{}:{}", round(n.s), n.pitch) };
            if set.contains(key.as_bytes()) { env.stage(clip).set(k, None, None, None, None, Some(1), None, None, true); }
        }
        h.clip_set(clip, VOICE_KEY, "");
    }
    Ok(Out::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn near_as_ly_near() {
        let map: SpellMap = vec![(b"100:60".to_vec(), 1), (b"130:60".to_vec(), 2), (b"125:61".to_vec(), 3), (b"0118:60".to_vec(), 4)];
        assert_eq!(near(&map, 100.2, 60, 60.0), (Some(1), Some(b"100:60".to_vec())), "its own");
        assert_eq!(near(&map, 120.0, 60, 60.0), (Some(4), Some(b"0118:60".to_vec())), "the nearest, read as a number");
        assert_eq!(near(&map, 300.0, 60, 60.0), (None, None));
        assert_eq!(key_parts(b"-12:60"), Some((-12.0, 60.0)));
        assert_eq!(key_parts(b"12:-60"), None);
    }

    #[test]
    fn repeated_markings_as_n_reads_them() {
        let r = mark_repeats(b"15:480.000 x19:5 18:. 24:9:3 15:1-2");
        assert_eq!(r.len(), 5);
        assert_eq!((r[0].0.f(), r[0].1.map(Num::f)), (15.0, Some(480.0)));
        assert_eq!((r[1].0.f(), r[1].1.map(Num::f)), (19.0, Some(5.0)), "from inside a word");
        assert!(r[2].1.is_none(), "\".\": no place");
        assert_eq!((r[3].0.f(), r[3].1.map(Num::f)), (24.0, Some(9.0)), "\":3\" after it no match");
        assert_eq!(mark_repeat_at(&r, 15, 480.3), Ok(true), "the first of 15 matches before the unplaced one");
        assert_eq!(mark_repeat_at(&r, 19, 4.0), Ok(false));
        assert!(mark_repeat_at(&r, 18, 0.0).is_err(), "the Lua's arithmetic on nil");
        assert!(mark_repeat_at(&r, 15, 0.0).is_err());
    }

    #[test]
    fn steps_in_a_key() {
        // C4 a step up in C: D4; B3 up in G: C4; F#4 down in D: E4; E4 up a third in Eb: G4
        assert_eq!(pitch_after_steps(60, 1, 0), 62);
        assert_eq!(pitch_after_steps(59, 1, 1), 60);
        assert_eq!(pitch_after_steps(66, -1, 2), 64);
        assert_eq!(pitch_after_steps(63, 2, -3), 67);
        assert_eq!(pitch_after_steps(127, 3, 0), 127);
    }
}
