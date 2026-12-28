//! The notation lanes (MIDI_PROFILES.md, phase 2, step 2): the markings' CC lanes the score reads
//! (N.READ_CCS and the track's dynamics CC), in the same encoding (CC15 = 3 a
//! staccato, CC11 the dynamics...), kept in the clip's own data instead of read off its MIDI, so
//! that the score and the MIDI can differ (the Link mode). An internal format only: what reaches
//! the MIDI is decided by the instrument's profile. Switched by the user's setting
//! notation_lanes ("0": off, the MIDI read as before).
//!
//! Kept with each clip (`Host::clip_get`, REAPER: the take's P_EXT ScoreEditor.lanes) as
//! "v1 lanes=11,15,16 cc:chan:ppq:value:shape ...": the lanes it holds, then its events (unmuted
//! CC messages, as S.ccs reads them), in the clip's ticks, sorted by ppq, then CC, then channel
//! (voice 2's are on channel 2: chan 1). A clip whose markings are all gone keeps its header
//! ("v1 lanes=..."): none at all means not seeded yet. Beside it, the MIDI's hash when it was last
//! written (ScoreEditor.lanes_hash): while the store and the MIDI are kept in step (step 2: every
//! edit writes both), a MIDI changed elsewhere since (the piano roll, a script) makes the store
//! stale, and the MIDI is read as before.
//!
//! The text: the header "v1", white space, "lanes=" and the lanes (runs of digits among digits and
//! commas); then the events, split at white space, a token that isn't one skipped, as is a number
//! of more than 15 digits.

use score_host::{Cc, Clip, Host};

use crate::link::{self, Mode, Rendering};

use serde_json::Value;

/// an event of a lane
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub cc: i64,
    pub chan: i64,
    pub ppq: i64,
    pub v: i64,
    pub shape: i64,
}

/// a take's store: the lanes it holds and their events
#[derive(Clone, Debug, PartialEq)]
pub struct Store {
    pub lanes: Vec<i64>,
    pub events: Vec<Event>,
}

fn space(c: u8) -> bool { matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r') }

/// up to `max` digits, as an integer
fn int(d: &[u8], max: usize) -> Option<i64> {
    if d.is_empty() || d.len() > max || !d.iter().all(u8::is_ascii_digit) { return None; }
    std::str::from_utf8(d).ok()?.parse().ok()
}

/// "^(%d+):(%d+):(%-?%d+):(%d+):(%d+)$", each within its digits
fn event(tok: &[u8]) -> Option<Event> {
    let f: Vec<&[u8]> = tok.split(|&c| c == b':').collect();
    if f.len() != 5 { return None; }
    let ppq = match f[2].first() {
        Some(b'-') if f[2].len() <= 16 => -int(&f[2][1..], 15)?,
        _ => int(f[2], 15)?,
    };
    Some(Event { cc: int(f[0], 15)?, chan: int(f[1], 15)?, ppq, v: int(f[3], 15)?, shape: int(f[4], 15)? })
}

/// a store's text read (None: not one)
pub fn decode(text: &[u8]) -> Option<Store> {
    let rest = text.strip_prefix(b"v1")?;
    let ws = rest.iter().take_while(|&&c| space(c)).count();
    if ws == 0 { return None; }
    let rest = rest[ws..].strip_prefix(b"lanes=")?;
    let head_len = rest.iter().take_while(|&&c| c.is_ascii_digit() || c == b',').count();
    let (head, rest) = rest.split_at(head_len);
    if !rest.is_empty() && !space(rest[0]) { return None; }
    let lanes = head.split(|&c| c == b',').filter_map(|d| int(d, 15)).collect();
    let events = rest.split(|&c| space(c)).filter(|t| !t.is_empty()).filter_map(event).collect();
    Some(Store { lanes, events })
}

/// a store's answer as a Lua chunk: "return { lanes = { ... }, events = { { cc =, ... }, ... } }" or "return nil"
pub fn lua(store: Option<&Store>) -> String {
    let Some(s) = store else { return "return nil".into() };
    let mut out = String::from("return {lanes={");
    for (k, c) in s.lanes.iter().enumerate() {
        if k > 0 { out.push(','); }
        out.push_str(&c.to_string());
    }
    out.push_str("},events={");
    for e in &s.events {
        out.push_str(&format!("{{cc={},chan={},ppq={},v={},shape={}}},", e.cc, e.chan, e.ppq, e.v, e.shape));
    }
    out.push_str("}}");
    out
}

/// a store as its text
pub fn encode(store: &Store) -> String {
    let mut list: Vec<&Event> = store.events.iter().collect();
    list.sort_by(|a, b| (a.ppq, a.cc, a.chan).cmp(&(b.ppq, b.cc, b.chan)));    // (stable: then as given)
    let lanes: Vec<String> = store.lanes.iter().map(|c| c.to_string()).collect();
    let mut out = format!("v1 lanes={}", lanes.join(","));
    for e in list {
        out.push_str(&format!(" {}:{}:{}:{}:{}", e.cc, e.chan, e.ppq, e.v, e.shape));
    }
    out
}

/// math.floor of a JSON number, as an integer ("%d" errs on one past i64)
fn floor(v: &Value, half: bool) -> Result<i64, String> {
    if let Some(i) = v.as_i64() { return Ok(i); }
    let f = v.as_f64().ok_or_else(|| format!("lanes: {v} is not a number"))?;
    let r = if half { (f + 0.5).floor() } else { f.floor() };
    if r.is_finite() && r >= -(2f64.powi(63)) && r < 2f64.powi(63) { Ok(r as i64) } else { Err(format!("lanes: {r} has no integer representation")) }
}
/// a store as the Lua sends it: {"lanes": [cc...], "events": [[cc, chan, ppq, v, shape]...]} (the
/// lanes each once, sorted; the ppq rounded, the rest floored)
pub fn store_json(json: &[u8]) -> Result<Store, String> {
    let v: Value = serde_json::from_slice(json).map_err(|e| format!("lanes: {e}"))?;
    let list = |k: &str| v.get(k).and_then(Value::as_array).ok_or_else(|| format!("lanes: no {k}"));
    let mut lanes: Vec<i64> = list("lanes")?.iter().map(|c| floor(c, false)).collect::<Result<_, _>>()?;
    lanes.sort_unstable();                                                       // (each once, sorted: as lane_set)
    lanes.dedup();
    let events = list("events")?.iter().map(|e| {
        let a = e.as_array().ok_or("lanes: an event is not a list")?;
        let at = |k: usize| a.get(k).ok_or_else(|| "lanes: an event is short".to_string());
        Ok(Event { cc: floor(at(0)?, false)?, chan: floor(at(1)?, false)?, ppq: floor(at(2)?, true)?,
                   v: floor(at(3)?, false)?, shape: floor(at(4)?, false)? })
    }).collect::<Result<_, String>>()?;
    Ok(Store { lanes, events })
}

// ---- the store, through the host ----

pub const KEY: &str = "ScoreEditor.lanes";
pub const HASH_KEY: &str = "ScoreEditor.lanes_hash";

/// the clip's store as kept (None: not seeded, or not a store)
pub fn read(h: &dyn Host, clip: Clip) -> Option<Store> {
    let mut st = decode(h.clip_get(clip, KEY)?.as_bytes())?;
    for from in own_dynamics(&mut st.lanes) { for e in st.events.iter_mut().filter(|e| e.cc == from) { e.cc = crate::codes::CC_DYNAMICS } }
    Some(st)
}
/// a store's lanes from when a plugin on the track chose the dynamics' (CC1, CC2, or none): CC11 now, as every
/// store's; the lanes its events move from
fn own_dynamics(lanes: &mut Vec<i64>) -> Vec<i64> {
    if lanes.contains(&crate::codes::CC_DYNAMICS) || !link::READ_CCS.iter().all(|c| lanes.contains(c)) { return Vec::new() }
    let from: Vec<i64> = lanes.iter().copied().filter(|c| !link::READ_CCS.contains(c)).collect();
    lanes.retain(|c| link::READ_CCS.contains(c));
    lanes.push(crate::codes::CC_DYNAMICS);
    lanes.sort_unstable();
    from
}

/// the clip's store written, with its MIDI's hash as it is now (the two in step), and its copy in
/// the track's backup; whether it was
pub fn write(h: &dyn Host, clip: Clip, store: &Store) -> bool {
    let text = encode(store);
    if h.clip_get(clip, KEY).as_deref() != Some(text.as_str()) && !h.clip_set(clip, KEY, &text) { return false; }
    back_up(h, clip, store);
    let hash = h.midi_hash(clip).unwrap_or_default();
    h.clip_get(clip, HASH_KEY).unwrap_or_default() == hash || h.clip_set(clip, HASH_KEY, &hash)
}

// ---- the track backup (MIDI_PROFILES.md, *The track backup*) ----
//
// A glue made while the editor is closed loses the glued takes' data (the probe, 2026-11-08), and a
// split gives the new item none. So every store written is also kept on its track
// (ScoreEditor.lanes_backup), in project ticks (quarter notes x 960) rather than the clip's: one
// entry a clip, its id (the take's GUID), its span, its notes and its lanes' events. A clip with
// no store adopts from the entries over it whose notes there are its own (a glue's or a split's:
// the same notes where they were; not an item put where a deleted one was), and reads its MIDI
// where none is. An entry of a clip that's gone stays until clips with stores cover its span, as
// does what a clip's entry covered before the clip was made shorter (a split).
//
// The text: "v1 lanes=..." then, a line each, "T <id> <start> <end>", "N tick:pitch ..." (pitch
// + 128 on voice 2's channel), "E cc:chan:tick:value:shape ...", for each entry.

pub const BACKUP_KEY: &str = "ScoreEditor.lanes_backup";
/// project ticks per quarter note
const TICKS: f64 = 960.0;
fn ticks(q: f64) -> i64 { (q * TICKS + 0.5).floor() as i64 }

/// a clip's copy in the backup
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: String,
    pub span: (i64, i64),
    /// (tick, pitch), sorted
    pub notes: Vec<(i64, i64)>,
    /// their ppq in project ticks
    pub events: Vec<Event>,
}

/// a track's backup
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Backup {
    pub lanes: Vec<i64>,
    pub entries: Vec<Entry>,
}

pub fn backup_decode(text: &str) -> Option<Backup> {
    let mut lines = text.lines();
    let head = lines.next()?.strip_prefix("v1 lanes=")?;
    let mut b = Backup { lanes: lane_set(head.as_bytes()), entries: Vec::new() };
    for line in lines {
        let (kind, rest) = line.split_once(' ').unwrap_or((line, ""));
        match kind {
            "T" => {
                let f: Vec<&str> = rest.split_whitespace().collect();
                let (Some(id), Some(a), Some(z)) = (f.first(), f.get(1).and_then(|x| x.parse().ok()), f.get(2).and_then(|x| x.parse().ok())) else { continue };
                b.entries.push(Entry { id: id.to_string(), span: (a, z), notes: Vec::new(), events: Vec::new() });
            }
            "N" => if let Some(e) = b.entries.last_mut() {
                e.notes = rest.split_whitespace().filter_map(|t| {
                    let (a, p) = t.split_once(':')?;
                    Some((a.parse().ok()?, p.parse().ok()?))
                }).collect();
            },
            "E" => if let Some(e) = b.entries.last_mut() {
                e.events = rest.split_whitespace().filter_map(|t| event(t.as_bytes())).collect();
            },
            _ => {}
        }
    }
    let from = own_dynamics(&mut b.lanes);
    for e in b.entries.iter_mut().flat_map(|e| &mut e.events).filter(|e| from.contains(&e.cc)) { e.cc = crate::codes::CC_DYNAMICS }
    Some(b)
}

pub fn backup_encode(b: &Backup) -> String {
    let lanes: Vec<String> = b.lanes.iter().map(|c| c.to_string()).collect();
    let mut out = format!("v1 lanes={}", lanes.join(","));
    for e in &b.entries {
        out.push_str(&format!("\nT {} {} {}\nN", e.id, e.span.0, e.span.1));
        for (t, p) in &e.notes { out.push_str(&format!(" {t}:{p}")); }
        out.push_str("\nE");
        for v in &e.events { out.push_str(&format!(" {}:{}:{}:{}:{}", v.cc, v.chan, v.ppq, v.v, v.shape)); }
    }
    out
}

/// a clip's span and unmuted notes in project ticks (notes within the span only)
fn clip_notes(h: &dyn Host, clip: Clip) -> Option<((i64, i64), Vec<(i64, i64)>)> {
    let (a, z) = h.clip_span(clip)?;
    let span = (ticks(a), ticks(z));
    let mut notes: Vec<(i64, i64)> = h.notes(clip).into_iter().filter(|n| !n.muted).filter_map(|n| {
        let t = ticks(h.clip_qn(clip, n.start)?);
        (t >= span.0 && t < span.1).then_some((t, crate::layer::kp(n.pitch as i64, n.chan as i64)))
    }).collect();
    notes.sort_unstable();
    Some((span, notes))
}

/// whether a tick is in one of some ranges
fn within(t: i64, ranges: &[(i64, i64)]) -> bool { ranges.iter().any(|&(a, z)| t >= a && t < z) }

/// the clip's store kept on its track too (replacing its entry; an entry of a clip that's gone
/// dropped once clips with stores cover it); whether it was
pub fn back_up(h: &dyn Host, clip: Clip, store: &Store) -> bool {
    let (Some(track), Some(id)) = (h.clip_track(clip), h.clip_id(clip)) else { return false };
    let Some((span, notes)) = clip_notes(h, clip) else { return false };
    let events = store.events.iter().filter_map(|e| {
        let t = ticks(h.clip_qn(clip, e.ppq as f64)?);
        (t >= span.0 && t < span.1).then_some(Event { ppq: t, ..e.clone() })
    }).collect();
    let mut b = h.track_get(track, BACKUP_KEY).and_then(|t| backup_decode(&t)).unwrap_or_default();
    if b.lanes != store.lanes { b = Backup { lanes: store.lanes.clone(), entries: Vec::new() }; }
    // (the clip's entry replaced; one from before it was made shorter, a split, kept as a
    // leftover where it reached past the clip now, as a gone clip's is, until the clips there
    // have their own: the part split off adopts from it)
    let old = b.entries.iter().position(|e| e.id == id).map(|k| b.entries.remove(k));
    if let Some(mut o) = old {
        if o.span.0 < span.0 || o.span.1 > span.1 {
            o.id = format!("{}~{}-{}", o.id, o.span.0, o.span.1);
            b.entries.retain(|e| e.id != o.id);
            b.entries.push(o);
        }
    }
    b.entries.push(Entry { id, span, notes, events });
    // (gone: not one of the track's clips now; covered: by the entries of clips still there)
    let live: Vec<String> = h.track_clips(track).into_iter().filter_map(|c| h.clip_id(c)).collect();
    let mut spans: Vec<(i64, i64)> = b.entries.iter().filter(|e| live.contains(&e.id)).map(|e| e.span).collect();
    spans.sort_unstable();
    let covered = |(a, z): (i64, i64)| {
        let mut at = a;
        for &(s, e) in &spans { if s <= at && e > at { at = e; } if at >= z { return true; } }
        at >= z
    };
    b.entries.retain(|e| live.contains(&e.id) || !covered(e.span));
    let text = backup_encode(&b);
    h.track_get(track, BACKUP_KEY).as_deref() == Some(text.as_str()) || h.track_set(track, BACKUP_KEY, &text)
}

/// a store for a clip that has none, from its track's backup: the events of the entries over it
/// whose notes there are the clip's own (at least one), and the MIDI's where none is; None when
/// no entry is (the MIDI is read as before)
pub fn adopt(h: &dyn Host, clip: Clip, lanes: &[i64]) -> Option<Store> {
    let track = h.clip_track(clip)?;
    let b = backup_decode(&h.track_get(track, BACKUP_KEY)?)?;
    if b.lanes != lanes { return None; }
    let id = h.clip_id(clip);
    let (span, notes) = clip_notes(h, clip)?;
    let mut covered: Vec<(i64, i64)> = Vec::new();
    let mut events: Vec<Event> = Vec::new();
    for e in b.entries.iter().rev().filter(|e| Some(&e.id) != id.as_ref()) {     // (the newest first)
        let (lo, hi) = (span.0.max(e.span.0), span.1.min(e.span.1));
        if lo >= hi { continue; }
        let mine: Vec<&(i64, i64)> = notes.iter().filter(|n| n.0 >= lo && n.0 < hi).collect();
        let theirs: Vec<&(i64, i64)> = e.notes.iter().filter(|n| n.0 >= lo && n.0 < hi).collect();
        let same = !mine.is_empty() && mine.len() == theirs.len()
            && mine.iter().zip(&theirs).all(|(m, t)| m.1 == t.1 && (m.0 - t.0).abs() <= 1);
        if !same { continue; }
        // (where a newer entry already gave the events, not again: an entry from before a split
        // still spans the part split off)
        for v in e.events.iter().filter(|v| v.ppq >= lo && v.ppq < hi && !within(v.ppq, &covered)) {
            let Some(p) = h.clip_ppq(clip, v.ppq as f64 / TICKS) else { continue };
            events.push(Event { ppq: (p + 0.5).floor() as i64, ..v.clone() });
        }
        covered.push((lo, hi));
    }
    if covered.is_empty() { return None; }
    // (where no entry is: the clip's own MIDI)
    for v in from_midi(h, clip, lanes).events {
        let Some(q) = h.clip_qn(clip, v.ppq as f64) else { continue };
        if !within(ticks(q), &covered) { events.push(v); }
    }
    events.sort_by(|a, b| (a.ppq, a.cc, a.chan).cmp(&(b.ppq, b.cc, b.chan)));
    Some(Store { lanes: lanes.to_vec(), events })
}

/// the clip's store when it is the one to read: seeded, holding these lanes (sorted, as
/// `lane_set` gives them), and in step with the MIDI (written after its last change); else None
/// (the MIDI is read)
pub fn current(h: &dyn Host, clip: Clip, lanes: &[i64]) -> Option<Store> {
    let store = read(h, clip)?;
    if store.lanes != lanes { return None; }
    let hash = h.midi_hash(clip)?;
    (h.clip_get(clip, HASH_KEY).unwrap_or_default() == hash).then_some(store)
}

/// a store from the clip's MIDI: the lanes' unmuted CC messages, as S.ccs reads them
pub fn from_midi(h: &dyn Host, clip: Clip, lanes: &[i64]) -> Store {
    let events = h.ccs(clip).into_iter()
        .filter(|e| !e.muted && e.chanmsg == 0xB0 && lanes.contains(&(e.msg2 as i64)))
        .map(|e| Event { cc: e.msg2 as i64, chan: e.chan as i64, ppq: (e.ppq + 0.5).floor() as i64, v: e.msg3 as i64, shape: e.shape as i64 })
        .collect();
    let mut s = Store { lanes: lanes.to_vec(), events };
    s.events.sort_by(|a, b| (a.ppq, a.cc, a.chan).cmp(&(b.ppq, b.cc, b.chan)));
    s
}

/// the lanes a track's clips keep, from a list of CCs ("15,16,...,11": N.READ_CCS and the
/// dynamics CC): each once, sorted
pub fn lane_set(list: &[u8]) -> Vec<i64> {
    let mut out: Vec<i64> = list.split(|&c| c == b',').filter_map(|d| int(d, 15)).collect();
    out.sort_unstable();
    out.dedup();
    out
}

// ---- the view: what the editor's edits see of a clip's CCs (MIDI_PROFILES.md, step 2) ----
//
// A clip's CC-type events as edit.lua addresses them (by index, as REAPER's MIDI_GetCC does):
// the store's events for the lanes it holds, when it is current, with the MIDI's other events
// (the other CCs, pitch bends, muted events) in their order; else the MIDI's events as they are.
// During an edit (`begin` to `commit_all`) the view is a stage: edit.lua's CC calls change it, and
// the end of the undo step mirrors it to the MIDI (only what differs: an event kept keeps its
// Bézier tension and selection) and writes the store with the MIDI's hash. Outside an edit it is a
// cache, checked against the MIDI's hash and the store's text.

/// an event of the view
#[derive(Clone, Debug, PartialEq)]
pub struct Ev {
    pub sel: bool,
    pub muted: bool,
    pub ppq: f64,
    pub chanmsg: i32,
    pub chan: i32,
    pub msg2: i32,
    pub msg3: i32,
    pub shape: i32,
    /// None: the MIDI's own, whatever it is (an event from the store)
    pub tension: Option<f64>,
    /// one of the notation lanes' (the store's), else the MIDI's
    pub notation: bool,
}
impl Ev {
    fn of(c: &Cc) -> Ev {
        Ev { sel: c.selected, muted: c.muted, ppq: c.ppq, chanmsg: c.chanmsg, chan: c.chan, msg2: c.msg2, msg3: c.msg3, shape: c.shape,
             tension: Some(c.tension), notation: false }
    }
    fn from_event(e: &Event, notation: bool) -> Ev {
        Ev { sel: false, muted: false, ppq: e.ppq as f64, chanmsg: 0xB0, chan: e.chan as i32, msg2: e.cc as i32, msg3: e.v as i32,
             shape: e.shape as i32, tension: None, notation }
    }
    fn event(&self) -> Event {
        Event { cc: self.msg2 as i64, chan: self.chan as i64, ppq: (self.ppq + 0.5).floor() as i64, v: self.msg3 as i64, shape: self.shape as i64 }
    }
    /// one of the store's (an unmuted controller message of a lane it holds)
    pub fn in_lanes(&self, lanes: &[i64]) -> bool { !self.muted && self.chanmsg == 0xB0 && lanes.contains(&(self.msg2 as i64)) }
    /// what tells two events apart for the mirror (all but selection and tension)
    fn key(&self) -> (u64, i32, i32, i32, i32, i32, bool) {
        (self.ppq.to_bits(), self.chanmsg, self.chan, self.msg2, self.msg3, self.shape, self.muted)
    }
}

/// what a clip's lanes render with: the project's Link mode and the instrument's profile
#[derive(Clone, Debug, PartialEq)]
pub struct Ctx {
    pub mode: Mode,
    pub rendering: Rendering,
}
impl Default for Ctx {
    /// (as the editor wrote markings before profiles: the lanes as they are, both ways)
    fn default() -> Ctx { Ctx { mode: Mode::Bi, rendering: Rendering::Identity } }
}

/// what was last rendered to a clip's MIDI (its generated events), in the store's format
pub const GEN_KEY: &str = "ScoreEditor.lanes_gen";
fn read_gen(h: &dyn Host, clip: Clip) -> Option<Vec<Event>> { decode(h.clip_get(clip, GEN_KEY)?.as_bytes()).map(|s| s.events) }
fn write_gen(h: &dyn Host, clip: Clip, lanes: &[i64], gen: &[Event]) -> bool {
    let text = encode(&Store { lanes: lanes.to_vec(), events: gen.to_vec() });
    h.clip_get(clip, GEN_KEY).as_deref() == Some(text.as_str()) || h.clip_set(clip, GEN_KEY, &text)
}

/// a clip's view: its events, the lanes it was made for, and what it was made from
#[derive(Clone, Debug)]
pub struct Stage {
    pub lanes: Vec<i64>,
    pub events: Vec<Ev>,
    /// the MIDI's events the rendering owns (generated, or adjusted by hand), left out of the view:
    /// as they are when the MIDI isn't written (Off, Pull)
    pub kept: Vec<Ev>,
    /// the adjusted ones, by (ppq, cc, chan): (the value rendered, the value played)
    pub adjusted: std::collections::HashMap<(i64, i64, i64), (i64, i64)>,
    /// what was rendered last (the snapshot's), or would have been
    pub gen: Vec<Event>,
    pub ctx: Ctx,
    /// changed by an edit since it was made (then written when the edit ends)
    pub changed: bool,
    /// the clip's store was the one read when the view was made (then the hash is written again
    /// when an edit ends, the notes' writing having changed it)
    pub was_current: bool,
    /// the MIDI was replaced under the view (MIDI_SetAllEvts): the store is made from it again
    pub reseed: bool,
    /// (the MIDI's hash and the store's text it was made from: a cache's check)
    made_from: (Option<String>, Option<String>),
}

fn sort_by_ppq(v: &mut [Ev]) { v.sort_by(|a, b| a.ppq.partial_cmp(&b.ppq).unwrap_or(std::cmp::Ordering::Equal)); }

/// the store a clip's view is made from: the current one; one adopted from the track's backup
/// (a clip split or glued from clips that had one: written now, as the layer's is, not an undo
/// step); or, the MIDI changed elsewhere since it was written: in Pull and Bidirectional, the
/// store with the MIDI's changes taken in through the profile (link::pull: written now, with
/// what it renders to as the snapshot), else (Off, Push) the store as it is. None: the MIDI is read.
fn store_for(h: &dyn Host, clip: Clip, lanes: &[i64], ctx: &Ctx) -> Option<Store> {
    if let Some(st) = current(h, clip, lanes) { return Some(st); }
    match read(h, clip) {
        None => {
            let st = adopt(h, clip, lanes)?;
            write(h, clip, &st).then_some(st)
        }
        Some(st) if st.lanes == lanes => {
            if !ctx.mode.pulls() { return Some(st); }
            let gen = read_gen(h, clip).unwrap_or_else(|| link::render(&ctx.rendering, &st));
            let midi: Vec<Event> = h.ccs(clip).iter().map(Ev::of).filter(|e| !e.muted && e.chanmsg == 0xB0).map(|e| e.event()).collect();
            let (pulled, _) = link::pull(&ctx.rendering, &st, &gen, &midi);
            // (the keyswitch notes too: phase 3, step 2)
            let pulled = pull_keyswitches(h, clip, &ctx.rendering, &pulled, &|_| true).0;
            let rendering = sfz_marks(h, clip, ctx, &gen, &st, &pulled);
            // (written in step with the MIDI as it is: its changes now the score's, rendering
            // them is what the MIDI has)
            write(h, clip, &pulled);
            // (what was written there and is no longer rendered, the profile having changed: still the
            // rendering's own, taken out when the MIDI is next written)
            let mut now = link::render(&rendering, &pulled);
            for g in gen { if midi.contains(&g) && !now.contains(&g) { now.push(g) } }
            write_gen(h, clip, lanes, &now);
            Some(pulled)
        }
        Some(_) => None,
    }
}

/// the clip's unmuted notes as (ppq, pitch), its program changes with them
fn note_places(h: &dyn Host, clip: Clip) -> Vec<(i64, i64)> {
    let mut out: Vec<(i64, i64)> = h.notes(clip).iter().filter(|n| !n.muted).map(|n| ((n.start + 0.5).floor() as i64, n.pitch as i64)).collect();
    // (and its program changes, as link::PROGRAM + their program: a program change rule's switches)
    out.extend(h.ccs(clip).iter().filter(|c| !c.muted && c.chanmsg == 0xC0).map(|c| ((c.ppq + 0.5).floor() as i64, link::PROGRAM + c.msg2 as i64)));
    out
}

/// the notes of a clip the score plays, (ppq, channel), as keyswitches takes them: its unmuted
/// notes but the keyswitches (the editor's, any on the profile's keyswitch pitches) and an
/// ornament's
fn played_notes(h: &dyn Host, clip: Clip, r: &Rendering) -> Vec<(i64, i64)> {
    let ks = crate::keyswitch::written(h, clip);
    let pitches = link::keyswitch_pitches(r);
    let orn: std::collections::HashSet<String> = h.clip_get(clip, "ScoreEditor.ornnotes").unwrap_or_default().split_whitespace().map(str::to_owned).collect();
    h.notes(clip).iter().filter(|n| !n.muted).filter_map(|n| {
        let at = (n.start + 0.5).floor() as i64;
        let key = format!("{at}:{}", n.pitch);
        (!ks.contains(&key) && !orn.contains(&key) && !pitches.contains(&(n.pitch as i64))).then_some((at, if crate::layer::second(n.chan as i64) { 1 } else { n.chan as i64 }))
    }).collect()
}

/// the chords a clip's fingered tremolos go to, told to a plugin that plays the editor's tremolo switch (a profile's
/// `tremolo_switch`: fingered.rs); for any other rendering, those written before taken out
fn told(h: &dyn Host, clip: Clip, r: &Rendering) {
    if !matches!(r, Rendering::Rules(rules) if rules.tremolo_switch) { return drop_told(h, clip) }
    let skip = h.clip_get(clip, "ScoreEditor.ornnotes").unwrap_or_default().split_whitespace().map(str::to_owned).collect();
    crate::fingered::write(h, clip, &skip);
}
/// the pitches once written beside a fingered tremolo's switch, for a plugin that played it (CC104 to 109, in a
/// clip marked as having them): taken out, the tremolo's notes being written now
fn drop_told(h: &dyn Host, clip: Clip) {
    const KEY: &str = "ScoreEditor.fingered";
    if h.clip_get(clip, KEY).is_none_or(|v| v.is_empty()) { return }
    let old: Vec<i32> = h.ccs(clip).iter().enumerate().filter(|(_, c)| !c.muted && c.chanmsg == 0xB0 && (104..110).contains(&c.msg2)).map(|(i, _)| i as i32).collect();
    for i in old.into_iter().rev() { h.cc_delete(clip, i); }
    h.clip_set(clip, KEY, "");
}

/// a store with the clip's keyswitch notes taken in where `within` says (link::pull_keyswitches),
/// the editor's list of its keyswitch notes kept as it now is; the store and how many markings
/// changed
fn pull_keyswitches(h: &dyn Host, clip: Clip, r: &Rendering, store: &Store, within: &dyn Fn(i64) -> bool) -> (Store, usize) {
    if !matches!(r, Rendering::Rules(_)) { return (store.clone(), 0); }
    let written = crate::keyswitch::written(h, clip);
    let (out, changed, now) = link::pull_keyswitches(r, store, &written, &note_places(h, clip), &played_notes(h, clip, r), within);
    let text = now.join(" ");
    if h.clip_get(clip, crate::keyswitch::KEY).unwrap_or_default() != text { h.clip_set(clip, crate::keyswitch::KEY, &text); }
    let n = if changed { places_apart(&store.events, &out.events) } else { 0 };
    (out, n)
}

/// a profile's sfz drawn in the MIDI and just taken in (an accent now, not what was rendered there last: `gen`, nor
/// for a keyswitch an accent in the store before): its marking put on the note there, as the editor's sfz is one.
/// The rendering then
fn sfz_marks(h: &dyn Host, clip: Clip, ctx: &Ctx, gen: &[Event], before: &Store, now: &Store) -> Rendering {
    use crate::{take, track::Num};
    let r = &ctx.rendering;
    const MARKS: &str = "ScoreEditor.custom_marks";
    let midi: Vec<Event> = h.ccs(clip).iter().map(Ev::of).filter(|e| !e.muted && e.chanmsg == 0xB0).map(|e| e.event()).filter(|e| !gen.contains(e)).collect();
    let accent = |s: &Store, at: i64| s.events.iter().any(|e| e.cc == crate::codes::CC_ACCENT && e.v == 8 && e.ppq == at);
    let mut drawn = link::sfz_drawn(r, &midi, &[]);
    drawn.extend(link::sfz_drawn(r, &[], &note_places(h, clip)).into_iter().filter(|&at| !accent(before, at)));
    drawn.retain(|&at| accent(now, at));
    if drawn.is_empty() { return r.clone() }
    let pitches = link::keyswitch_pitches(r);
    let notes: Vec<(i64, i64)> = h.notes(clip).iter().filter(|n| !n.muted && !pitches.contains(&(n.pitch as i64)))
        .map(|n| ((n.start + 0.5).floor() as i64, n.pitch as i64)).collect();
    let mut marks = take::custom_marks(h.clip_get(clip, MARKS).unwrap_or_default().as_bytes());
    for at in drawn {
        let Some(&(ppq, pitch)) = notes.iter().filter(|n| (0..=2).contains(&(n.0 - at))).max_by_key(|n| n.1) else { continue };
        if marks.iter().any(|m| m.effect.as_deref() == Some(b"sfz") && (m.ppq.f() - ppq as f64).abs() < 0.5) { continue }
        marks.push(take::Mark { ppq: Num::I(ppq), pitch: Num::I(pitch), effect: Some(b"sfz".to_vec()), text: b"sfz".to_vec(), class: None });
    }
    if let Ok(t) = take::custom_marks_text(&marks) { h.clip_set(clip, MARKS, &String::from_utf8_lossy(&t)); }
    sfz_ctx(h, clip, ctx).rendering
}

/// A clip's own context: a profile's rules told where its sfz markings are (sfz_ctx) and where the
/// clip is (place)
pub fn clip_ctx(h: &dyn Host, clip: Clip, ctx: &Ctx) -> Ctx {
    let ctx = sfz_ctx(h, clip, ctx);
    let place = place(h, clip, &ctx.rendering);
    Ctx { mode: ctx.mode, rendering: ctx.rendering.placed(place) }
}

/// Where a clip is, for its profile's rendering (link::Place): where its notes end (its unmuted
/// notes', keyswitches aside, inside it) and it ends, so that a note's markings still on there end
/// then, as the score starts each clip with them at rest; and, for a profile that it changes, what
/// the track's clips before it leave on (left_on, the later clip's over the earlier's).
fn place(h: &dyn Host, clip: Clip, r: &Rendering) -> link::Place {
    if !matches!(r, Rendering::Rules(_)) { return link::Place::default() }
    let tick = |p: f64| (p + 0.5).floor() as i64;
    let span = h.clip_span(clip);
    let tail = span.and_then(|(_, e)| h.clip_ppq(clip, e)).map(tick).map(|end| {
        let pitches = link::keyswitch_pitches(r);
        let notes = h.notes(clip).iter().filter(|n| !n.muted && tick(n.start) < end && !pitches.contains(&(n.pitch as i64)))
            .map(|n| tick(n.end)).max().unwrap_or(0);
        link::Tail { notes: notes.min(end - 1).max(0), end }
    });
    let mut entering = Vec::new();
    if let (true, Some((start, _)), Some(track)) = (r.needs_entering(), span, h.clip_track(clip)) {
        let mut before: Vec<(f64, Clip)> = h.track_items(track).into_iter().filter(|&(_, c)| c != clip && !h.clip_muted(c))
            .filter_map(|(_, c)| h.clip_span(c).filter(|s| s.0 < start).map(|s| (s.0, c))).collect();
        before.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut on = std::collections::BTreeMap::new();
        for (_, c) in before { for e in left_on(h, c) { on.insert((e.cc, e.chan), e); } }
        entering = on.into_values().collect();
    }
    link::Place { tail, entering }
}

/// what a clip leaves on: each carrying-on lane's last event inside it (each channel's), as its
/// store has them (its MIDI's when it has none)
fn left_on(h: &dyn Host, clip: Clip) -> Vec<Event> {
    let Some((s, e)) = h.clip_span(clip) else { return Vec::new() };
    let (Some(a), Some(b)) = (h.clip_ppq(clip, s), h.clip_ppq(clip, e)) else { return Vec::new() };
    let events = match read(h, clip) { Some(st) => st.events, None => from_midi(h, clip, &link::READ_CCS).events };
    let mut last = std::collections::BTreeMap::new();
    for x in events.into_iter().filter(|x| link::carries_on(x.cc) && x.ppq as f64 > a - 0.5 && (x.ppq as f64) < b) {
        last.insert((x.cc, x.chan), x);
    }
    last.into_values().collect()
}

/// a clip's context for its sfz markings: a profile's rules told where they are (its custom
/// markings with the sfz effect, P_EXT ScoreEditor.custom_marks: "ppq|pitch|effect|..." records,
/// ";" apart), so an accent there renders as the profile's sfz (phase 3, step 5)
fn sfz_ctx(h: &dyn Host, clip: Clip, ctx: &Ctx) -> Ctx {
    let Rendering::Rules(_) = ctx.rendering else { return ctx.clone() };
    let text = h.clip_get(clip, "ScoreEditor.custom_marks").unwrap_or_default();
    let at: Vec<i64> = text.split(';').filter_map(|r| {
        let mut f = r.split('|');
        let ppq: f64 = f.next()?.trim().parse().ok()?;
        let _pitch = f.next()?;
        (f.next()? == "sfz").then_some((ppq + 0.5).floor() as i64)
    }).collect();
    Ctx { mode: ctx.mode, rendering: ctx.rendering.with_sfz(at) }
}

/// a clip's view made now
pub fn view(h: &dyn Host, clip: Clip, lanes: &[i64], ctx: &Ctx) -> Stage {
    let ctx = &clip_ctx(h, clip, ctx);
    use std::collections::HashMap;
    let midi = h.ccs(clip);
    let cur = store_for(h, clip, lanes, ctx);
    let made_from = (h.midi_hash(clip), h.clip_get(clip, KEY));
    let mut out: Vec<Ev> = Vec::with_capacity(midi.len());
    let mut kept: Vec<Ev> = Vec::new();
    let mut adjusted = HashMap::new();
    let (gen, was_current) = match cur {
        Some(store) => {
            // the MIDI's events: generated (as rendered: the snapshot's, else as the store renders
            // now: a store from before the snapshot, or adopted), adjusted (one at a generated
            // event's place, its value changed by hand), else the MIDI's own, in the view
            let gen = read_gen(h, clip).unwrap_or_else(|| link::render(&ctx.rendering, &store));
            let mut exact: HashMap<(i64, i64, i64, i64, i64), usize> = HashMap::new();
            let mut at: HashMap<(i64, i64, i64), Vec<i64>> = HashMap::new();
            for g in &gen {
                *exact.entry((g.ppq, g.cc, g.chan, g.v, g.shape)).or_default() += 1;
                at.entry((g.ppq, g.cc, g.chan)).or_default().push(g.v);
            }
            for c in &midi {
                let e = Ev::of(c);
                if !e.muted && e.chanmsg == 0xB0 {
                    let x = e.event();
                    if let Some(n) = exact.get_mut(&(x.ppq, x.cc, x.chan, x.v, x.shape)).filter(|n| **n > 0) {
                        *n -= 1;
                        kept.push(e);
                        continue;
                    }
                    if let Some(vs) = at.get_mut(&(x.ppq, x.cc, x.chan)).filter(|v| !v.is_empty()) {
                        adjusted.insert((x.ppq, x.cc, x.chan), (vs.remove(0), x.v));
                        kept.push(e);
                        continue;
                    }
                }
                out.push(e);
            }
            out.extend(store.events.iter().map(|e| Ev::from_event(e, true)));
            (gen, true)
        }
        None => {
            // the MIDI only: the lanes' events are the notation (the lanes' own encoding, as it
            // was written), and what the rendering owns as they are
            for c in &midi {
                let mut e = Ev::of(c);
                if e.in_lanes(lanes) {
                    kept.push(e.clone());
                    e.notation = true;
                }
                out.push(e);
            }
            (kept.iter().map(Ev::event).collect(), false)
        }
    };
    sort_by_ppq(&mut out);
    Stage { lanes: lanes.to_vec(), events: out, kept, adjusted, gen, ctx: ctx.clone(), changed: false, was_current, reseed: false, made_from }
}

/// the MIDI's CC-type events made the view's: what differs deleted and added, an event kept as it
/// is (its tension set when the view says another)
pub fn mirror(h: &dyn Host, clip: Clip, target: &[Ev]) {
    use std::collections::HashMap;
    let live = h.ccs(clip);
    let mut by_key: HashMap<_, Vec<usize>> = HashMap::new();
    for (k, c) in live.iter().enumerate() { by_key.entry(Ev::of(c).key()).or_default().push(k); }
    for v in by_key.values_mut() { v.reverse(); }               // (taken in their order)
    let mut kept = vec![false; live.len()];
    let mut added: Vec<&Ev> = Vec::new();
    for t in target {
        match by_key.get_mut(&t.key()).and_then(|v| v.pop()) {
            Some(k) => {
                kept[k] = true;
                if let Some(tn) = t.tension {
                    if tn != live[k].tension { h.cc_set_shape(clip, live[k].index, t.shape, tn); }
                }
            }
            None => added.push(t),
        }
    }
    let mut touched = false;
    for k in (0..live.len()).rev() {
        if !kept[k] { h.cc_delete(clip, live[k].index); touched = true; }
    }
    for t in &added {
        let c = Cc { index: 0, selected: t.sel, muted: t.muted, ppq: t.ppq, chanmsg: t.chanmsg, chan: t.chan, msg2: t.msg2, msg3: t.msg3, shape: 0, tension: 0.0 };
        h.cc_insert(clip, &c);
        touched = true;
    }
    // (an added event's shape: set once it's in, on an event like it still square)
    let shaped: Vec<&&Ev> = added.iter().filter(|t| t.shape != 0 || t.tension.is_some_and(|x| x != 0.0)).collect();
    if !shaped.is_empty() {
        let now = h.ccs(clip);
        let mut done = vec![false; now.len()];
        for t in shaped {
            let k = now.iter().enumerate().position(|(k, c)| !done[k] && c.shape == 0 && c.ppq.to_bits() == t.ppq.to_bits()
                && c.chanmsg == t.chanmsg && c.chan == t.chan && c.msg2 == t.msg2 && c.msg3 == t.msg3 && c.muted == t.muted);
            if let Some(k) = k {
                done[k] = true;
                h.cc_set_shape(clip, now[k].index, t.shape, t.tension.unwrap_or(0.0));
            }
        }
    }
    if touched { h.cc_sort(clip); }
}

/// the store a view holds: its notation events
pub fn store_of(stage: &Stage) -> Store {
    let mut events: Vec<Event> = stage.events.iter().filter(|e| e.notation && e.in_lanes(&stage.lanes)).map(Ev::event).collect();
    events.sort_by(|a, b| (a.ppq, a.cc, a.chan).cmp(&(b.ppq, b.cc, b.chan)));
    Store { lanes: stage.lanes.clone(), events }
}

/// The view's notation events whose MIDI differs from the score (Differences, MIDI_PROFILES.md,
/// phase 2, step 6), by the view's index: those whose rendering through the profile isn't in the
/// MIDI as rendered (an edit not written in Off or Pull, an event adjusted by hand, one taken out
/// of the MIDI). A view not made from a store (the MIDI is the notation), or None's (nothing is
/// rendered): none.
pub fn differing(v: &Stage) -> Vec<bool> {
    use std::collections::HashMap;
    let mut out = vec![false; v.events.len()];
    if !v.was_current { return out; }
    let idx = store_positions(v);
    let store = store_of(v);
    let key = |e: &Event| (e.ppq, e.cc, e.chan, e.v, e.shape);
    let mut midi: HashMap<(i64, i64, i64, i64, i64), usize> = HashMap::new();
    for e in v.kept.iter().chain(v.events.iter().filter(|e| !e.notation)).filter(|e| !e.muted && e.chanmsg == 0xB0) {
        *midi.entry(key(&e.event())).or_default() += 1;
    }
    for t in link::render_tagged(&v.ctx.rendering, &store) {
        match midi.get_mut(&key(&t.e)).filter(|n| **n > 0) {
            Some(n) => *n -= 1,
            None => if let Some(&i) = idx.get(t.origin) { out[i] = true },
        }
    }
    out
}

/// the store's events as store_of has them, by the view's index
fn store_positions(v: &Stage) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..v.events.len()).filter(|&i| v.events[i].notation && v.events[i].in_lanes(&v.lanes)).collect();
    idx.sort_by_key(|&i| { let e = v.events[i].event(); (e.ppq, e.cc, e.chan) });
    idx
}

/// differing, the keyswitches too: a marking whose keyswitch note isn't in the clip's MIDI where
/// the score renders it differs (ord.'s, where a marking ends, aside)
pub fn differing_in(h: &dyn Host, clip: Clip, v: &Stage) -> Vec<bool> {
    let mut out = differing(v);
    if !v.was_current || !matches!(v.ctx.rendering, Rendering::Rules(_)) { return out; }
    let tagged = link::keyswitches_tagged(&v.ctx.rendering, &store_of(v), &played_notes(h, clip, &v.ctx.rendering));
    if tagged.is_empty() { return out; }
    let notes: std::collections::HashSet<(i64, i64)> = note_places(h, clip).into_iter().collect();
    let idx = store_positions(v);
    for (n, origin, ord) in tagged {
        if !ord && !notes.contains(&(n.ppq, n.ks.pitch)) {
            if let Some(&i) = idx.get(origin) { out[i] = true; }
        }
    }
    out
}

/// at how many places (ppq, controller, channel) two lists of events differ
fn places_apart(a: &[Event], b: &[Event]) -> usize {
    use std::collections::BTreeMap;
    let mut at: BTreeMap<(i64, i64, i64), (Vec<(i64, i64)>, Vec<(i64, i64)>)> = BTreeMap::new();
    for e in a { at.entry((e.ppq, e.cc, e.chan)).or_default().0.push((e.v, e.shape)) }
    for e in b { at.entry((e.ppq, e.cc, e.chan)).or_default().1.push((e.v, e.shape)) }
    at.into_values().map(|(mut x, mut y)| { x.sort(); y.sort(); x != y }).filter(|d| *d).count()
}

/// what Push to MIDI / Pull from MIDI do to a clip's markings
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Settle { Push, Pull }

/// the views of the clips the editor works on (by clip), and whether an edit runs
#[derive(Default)]
pub struct Views {
    views: std::collections::HashMap<usize, Stage>,
    pub editing: bool,
}

impl Views {
    /// a clip's view: as it is during an edit; else made again when what it was made from changed
    /// (its MIDI, its store, its mode or profile)
    pub fn get(&mut self, h: &dyn Host, clip: Clip, lanes: &[i64], ctx: &Ctx, check: bool) -> &mut Stage {
        // (where the clip is aside: its notes are its MIDI's, and what the clips before leave on is written again
        // to it when it changes)
        let ctx = &sfz_ctx(h, clip, ctx);
        let id = clip.0 as usize;
        let stale = match self.views.get(&id) {
            None => true,
            Some(v) if v.changed || v.reseed => false,
            Some(v) if v.lanes != lanes => true,
            Some(_) if self.editing || !check => false,
            Some(v) => v.ctx != *ctx || v.made_from != (h.midi_hash(clip), h.clip_get(clip, KEY)),
        };
        if stale { self.views.insert(id, view(h, clip, lanes, ctx)); }
        self.views.get_mut(&id).expect("made above")
    }

    /// an edit starts: the views kept as caches are made again when first used
    pub fn begin(&mut self) {
        self.views.retain(|_, v| v.changed || v.reseed);
        self.editing = true;
    }

    /// the MIDI replaced under a clip's view (MIDI_SetAllEvts): the view goes, the store is made
    /// from the new MIDI when the edit ends
    pub fn replaced(&mut self, clip: Clip, lanes: &[i64], ctx: &Ctx) {
        self.views.insert(clip.0 as usize, Stage { lanes: lanes.to_vec(), events: Vec::new(), kept: Vec::new(), adjusted: Default::default(),
                                                    gen: Vec::new(), ctx: ctx.clone(), changed: false, was_current: false, reseed: true,
                                                    made_from: (None, None) });
    }

    /// a clip's view written: its store kept and its MIDI written as the mode says (changed), its
    /// store made from the MIDI again (replaced), or its hash written again (its store was the one
    /// read, and the notes' writing changed the MIDI); then forgotten. Whether anything was written.
    pub fn commit(&mut self, h: &dyn Host, clip: Clip) -> bool {
        let Some(mut v) = self.views.remove(&(clip.0 as usize)) else { return false };
        // (its sfz markings as they are now: an edit adds an sfz's accent, then its marking; where it is, its notes
        // as the edit left them)
        v.ctx = clip_ctx(h, clip, &v.ctx);
        // (its notes changed, its markings not: written again where the MIDI they render to moves with them, a
        // note's markings ending after its last note)
        if !v.changed && !v.reseed && v.was_current && v.ctx.mode.pushes() && matches!(v.ctx.rendering, Rendering::Rules(_))
            && places_apart(&link::render(&v.ctx.rendering, &store_of(&v)), &v.gen) > 0 { v.changed = true }
        if v.reseed {
            let st = from_midi(h, clip, &v.lanes);
            let ok = write(h, clip, &st);
            write_gen(h, clip, &v.lanes, &st.events);
            return ok;
        }
        if v.changed {
            let store = store_of(&v);
            // (what it leaves on, before: its store's, or its MIDI's)
            let left = left_on(h, clip);
            // the MIDI: its own events as the edit left them, and the notation's as the mode says:
            // rendered through the profile (Push, Bidirectional: an adjusted dynamic scaled), else
            // the rendering's events as they were (Off, Pull)
            let mut target: Vec<Ev> = v.events.iter().filter(|e| !e.notation).cloned().collect();
            let gen = if v.ctx.mode.pushes() {
                let rendered = link::render(&v.ctx.rendering, &store);
                let dyn_cc = link::dyn_out(&v.ctx.rendering, &v.lanes);
                for r in &rendered {
                    let mut e = Ev::from_event(r, false);
                    if let Some(&(old, played)) = v.adjusted.get(&(r.ppq, r.cc, r.chan)) {
                        if Some(r.cc) == dyn_cc { e.msg3 = link::scale(played, r.v, old) as i32; }
                    }
                    target.push(e);
                }
                rendered
            } else {
                target.extend(v.kept.iter().cloned());
                v.gen.clone()
            };
            mirror(h, clip, &target);
            // (the keyswitches the markings make: written as the CCs are, in the modes that send
            // score changes to the MIDI; the editor's earlier ones replaced)
            if v.ctx.mode.pushes() {
                let played = played_notes(h, clip, &v.ctx.rendering);
                crate::keyswitch::write(h, clip, &link::keyswitches(&v.ctx.rendering, &store, &played), &|_| true);
                told(h, clip, &v.ctx.rendering);
            }
            let ok = write(h, clip, &store);
            write_gen(h, clip, &v.lanes, &gen);
            // (what it leaves on changed, for a profile it matters to: the clips after it written again)
            if v.ctx.mode.pushes() && v.ctx.rendering.needs_entering() && left_on(h, clip) != left { self.after(h, clip, &v.lanes, &v.ctx) }
            return ok;
        }
        // (the notes changed, the markings not: the keyswitches follow the notes, in the modes
        // that send score changes to the MIDI; a clip whose markings aren't kept yet, with none in
        // its MIDI, as having none: ord. before its first note)
        if v.ctx.mode.pushes() && matches!(v.ctx.rendering, Rendering::Rules(_)) {
            let store = if v.was_current { Some(store_of(&v)) } else {
                let st = from_midi(h, clip, &v.lanes);
                st.events.is_empty().then_some(st)
            };
            if let Some(store) = store {
                let played = played_notes(h, clip, &v.ctx.rendering);
                crate::keyswitch::write(h, clip, &link::keyswitches(&v.ctx.rendering, &store, &played), &|_| true);
            }
        }
        // (the chords the fingered tremolos go to follow the notes too)
        if v.ctx.mode.pushes() && matches!(&v.ctx.rendering, Rendering::Rules(r) if r.tremolo_switch) { told(h, clip, &v.ctx.rendering) }
        if v.was_current {
            if let Some(hash) = h.midi_hash(clip) {
                if h.clip_get(clip, HASH_KEY).as_deref() != Some(hash.as_str()) { return h.clip_set(clip, HASH_KEY, &hash); }
            }
        }
        false
    }

    /// the clips after one on its track (by place) written again from their stores, what it leaves
    /// on having changed (a slur or a pizz. carried on to them); those the edit has views of aside,
    /// written after it, from it
    fn after(&mut self, h: &dyn Host, clip: Clip, lanes: &[i64], ctx: &Ctx) {
        let (Some(track), Some((start, _))) = (h.clip_track(clip), h.clip_span(clip)) else { return };
        for (_, c) in h.track_items(track) {
            if c == clip || self.views.contains_key(&(c.0 as usize)) || h.clip_span(c).is_none_or(|s| s.0 <= start) { continue }
            let mut v = view(h, c, lanes, ctx);
            if !v.was_current { continue }
            v.changed = true;
            self.views.insert(c.0 as usize, v);
            self.commit(h, c);
        }
    }

    /// the edit ends: every clip's view written (ok) or dropped (it failed); the edit is over
    pub fn commit_all(&mut self, h: &dyn Host, ok: bool) -> usize {
        self.editing = false;
        // (in a fixed order: the track backups' entries the same each time)
        let mut ids: Vec<usize> = self.views.keys().copied().collect();
        ids.sort_unstable();
        let mut n = 0;
        for id in ids {
            if ok { n += self.commit(h, Clip(id as *mut std::ffi::c_void)) as usize } else { self.views.remove(&id); }
        }
        n
    }

    /// Push to MIDI or Pull from MIDI for a clip's markings, where `ranges` say (ppq, from and to:
    /// the selected notes' spans), whatever the mode (MIDI_PROFILES.md, phase 2, step 6):
    /// - Push: the MIDI there gets the score's rendering, an event adjusted by hand replaced
    ///   (as written: not scaled), one the score no longer has taken out; the MIDI's own events
    ///   (playback-only) left as they are.
    /// - Pull: the score there takes the MIDI's changes (link::pull_in): a value changed by hand,
    ///   an event taken out, one drawn that a rule of the profile writes.
    /// The store, its hash and the snapshot written (the MIDI too for Push). A clip whose view an
    /// edit changed is written first; its view is made again after. How many events changed
    /// (the MIDI's for Push, the score's for Pull); 0 for a clip with no store (the MIDI is the
    /// notation) or one on None.
    pub fn settle(&mut self, h: &dyn Host, clip: Clip, lanes: &[i64], ctx: &Ctx, ranges: &[(f64, f64)], how: Settle) -> usize {
        let ctx = &clip_ctx(h, clip, ctx);
        if self.views.get(&(clip.0 as usize)).is_some_and(|v| v.changed || v.reseed) { self.commit(h, clip); }
        self.forget(clip);
        let v = view(h, clip, lanes, ctx);
        if !v.was_current || ctx.rendering == Rendering::Nothing { return 0; }
        let within = |ppq: i64| ranges.iter().any(|&(a, b)| ppq as f64 >= a && (ppq as f64) < b);
        let store = store_of(&v);
        let n = match how {
            Settle::Push => {
                let rendered: Vec<Event> = link::render(&ctx.rendering, &store).into_iter().filter(|e| within(e.ppq)).collect();
                let (inside, outside): (Vec<Ev>, Vec<Ev>) = v.kept.iter().cloned().partition(|e| within(e.event().ppq));
                let n = places_apart(&inside.iter().map(Ev::event).collect::<Vec<_>>(), &rendered);
                if n > 0 {
                    let mut target: Vec<Ev> = v.events.iter().filter(|e| !e.notation).cloned().collect();
                    target.extend(outside);
                    target.extend(rendered.iter().map(|e| Ev::from_event(e, false)));
                    mirror(h, clip, &target);
                }
                let played = played_notes(h, clip, &ctx.rendering);
                let n = n + crate::keyswitch::write(h, clip, &link::keyswitches(&ctx.rendering, &store, &played), &within);
                let mut gen: Vec<Event> = v.gen.iter().filter(|e| !within(e.ppq)).cloned().collect();
                gen.extend(rendered);
                gen.sort_by(|a, b| (a.ppq, a.cc, a.chan).cmp(&(b.ppq, b.cc, b.chan)));
                write(h, clip, &store);
                write_gen(h, clip, lanes, &gen);
                n
            }
            Settle::Pull => {
                let midi: Vec<Event> = h.ccs(clip).iter().map(Ev::of).filter(|e| !e.muted && e.chanmsg == 0xB0).map(|e| e.event()).collect();
                let (pulled, _) = link::pull_in(&ctx.rendering, &store, &v.gen, &midi, &within);
                let (pulled, _) = pull_keyswitches(h, clip, &ctx.rendering, &pulled, &within);
                let rendering = sfz_marks(h, clip, &ctx, &v.gen, &store, &pulled);
                let n = places_apart(&store.events, &pulled.events);
                if n == 0 { return 0; }
                let mut gen: Vec<Event> = v.gen.iter().filter(|e| !within(e.ppq)).cloned().collect();
                gen.extend(link::render(&rendering, &pulled).into_iter().filter(|e| within(e.ppq)));
                gen.sort_by(|a, b| (a.ppq, a.cc, a.chan).cmp(&(b.ppq, b.cc, b.chan)));
                write(h, clip, &pulled);
                write_gen(h, clip, lanes, &gen);
                n
            }
        };
        // (made again: during an edit, so its end writes the hash again after the notes)
        if self.editing { self.get(h, clip, lanes, ctx, false); }
        n
    }

    /// a clip's view forgotten, unwritten
    pub fn forget(&mut self, clip: Clip) { self.views.remove(&(clip.0 as usize)); }
}

/// a view's events of one controller on one side (voice 2's channel or the others), with their
/// indices, in time order (as edit.lua's lane() gives them); a notation lane's are the notation's
pub fn lane(v: &Stage, cc: i32, chan2: bool) -> Vec<(usize, f64, i32)> {
    // (a notation lane: the notation's events only, not the MIDI's own on that controller)
    let notation = v.lanes.contains(&(cc as i64));
    let mut out: Vec<(usize, f64, i32)> = v.events.iter().enumerate()
        .filter(|(_, e)| e.chanmsg == 0xB0 && e.msg2 == cc && (e.chan == 1) == chan2 && (!notation || e.notation))
        .map(|(i, e)| (i, e.ppq, e.msg3)).collect();
    out.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    fn ev(cc: i64, chan: i64, ppq: i64, v: i64, shape: i64) -> Event { Event { cc, chan, ppq, v, shape } }

    #[test]
    fn reads() {
        let s = decode(b"v1 lanes=11,15,,1234567890123456 15:0:960:3:0 junk 11:1:-5:64:1 1:2:3 15:0:1:2:3:4").unwrap();
        assert_eq!(s.lanes, vec![11, 15]);
        assert_eq!(s.events, vec![ev(15, 0, 960, 3, 0), ev(11, 1, -5, 64, 1)]);
        assert_eq!(decode(b"v1\tlanes=").unwrap(), Store { lanes: vec![], events: vec![] });
        assert!(decode(b"").is_none());
        assert!(decode(b"v1").is_none());
        assert!(decode(b"v1 lanes=11x 15:0:0:1:0").is_none());
        assert!(decode(b" v1 lanes=11").is_none());
        // (more than 15 digits: skipped)
        assert!(decode(b"v1 lanes=11 11:0:1234567890123456:1:0").unwrap().events.is_empty());
        assert_eq!(decode(b"v1 lanes=11 11:0:-123456789012345:1:0").unwrap().events[0].ppq, -123456789012345);
        assert_eq!(lua(decode(b"v1 lanes=11 11:0:0:5:0").as_ref()), "return {lanes={11},events={{cc=11,chan=0,ppq=0,v=5,shape=0},}}");
        assert_eq!(lua(None), "return nil");
    }

    #[test]
    fn writes() {
        let s = store_json(br#"{"lanes":[15,11],"events":[[15,0,960.4,3,0],[11,1,0,64,1],[11,0,0,80,0],[11,0,0,81,0],[11,0,959.5,1,0]]}"#).unwrap();
        assert_eq!(encode(&s), "v1 lanes=11,15 11:0:0:80:0 11:0:0:81:0 11:1:0:64:1 11:0:960:1:0 15:0:960:3:0");
        assert_eq!(encode(&Store { lanes: vec![], events: vec![] }), "v1 lanes=");
        assert!(store_json(br#"{"lanes":[1e300],"events":[]}"#).is_err());
    }

    // a host of its own: one clip's stored values and CCs, the hash its CCs'
    struct Fake { ext: RefCell<HashMap<String, String>>, ccs: RefCell<Vec<Cc>> }
    impl Host for Fake {
        fn clip_get(&self, _: Clip, k: &str) -> Option<String> { self.ext.borrow().get(k).cloned() }
        fn clip_set(&self, _: Clip, k: &str, v: &str) -> bool { self.ext.borrow_mut().insert(k.into(), v.into()); true }
        fn midi_hash(&self, _: Clip) -> Option<String> { Some(format!("{:?}", self.ccs.borrow())) }
        fn ccs(&self, _: Clip) -> Vec<Cc> {
            self.ccs.borrow().iter().enumerate().map(|(i, c)| Cc { index: i as i32, ..c.clone() }).collect()
        }
        fn cc_insert(&self, _: Clip, e: &Cc) -> bool { self.ccs.borrow_mut().push(e.clone()); true }
        fn cc_delete(&self, _: Clip, i: i32) -> bool { self.ccs.borrow_mut().remove(i as usize); true }
        fn cc_set_shape(&self, _: Clip, i: i32, shape: i32, t: f64) -> bool {
            let mut c = self.ccs.borrow_mut();
            c[i as usize].shape = shape;
            c[i as usize].tension = t;
            true
        }
        fn cc_sort(&self, _: Clip) { self.ccs.borrow_mut().sort_by(|a, b| a.ppq.partial_cmp(&b.ppq).unwrap()); }
    }
    fn cc(index: i32, muted: bool, ppq: f64, chanmsg: i32, chan: i32, msg2: i32, msg3: i32, shape: i32) -> Cc {
        Cc { index, selected: false, muted, ppq, chanmsg, chan, msg2, msg3, shape, tension: 0.0 }
    }

    #[test]
    fn the_store_through_the_host() {
        let h = Fake { ext: RefCell::new(HashMap::new()), ccs: RefCell::new(vec![
            cc(0, false, 960.4, 0xB0, 0, 15, 3, 0), cc(1, false, 0.0, 0xB0, 1, 11, 64, 1), cc(2, true, 0.0, 0xB0, 0, 11, 9, 0),
            cc(3, false, 0.0, 0xB0, 0, 7, 90, 0), cc(4, false, 0.0, 0xE0, 0, 11, 64, 0),
        ]) };
        let clip = Clip(std::ptr::null_mut());
        let lanes = lane_set(b"15,11,15");
        assert_eq!(lanes, vec![11, 15]);
        assert_eq!(current(&h, clip, &lanes), None, "not seeded");
        let s = from_midi(&h, clip, &lanes);
        assert_eq!(s.events, vec![ev(11, 1, 0, 64, 1), ev(15, 0, 960, 3, 0)], "unmuted controller messages of the lanes only");
        assert!(write(&h, clip, &s));
        assert_eq!(h.clip_get(clip, KEY).as_deref(), Some("v1 lanes=11,15 11:1:0:64:1 15:0:960:3:0"));
        assert_eq!(current(&h, clip, &lanes), Some(s.clone()), "in step");
        assert_eq!(current(&h, clip, &[11]), None, "other lanes");
        h.ccs.borrow_mut()[0].msg3 = 0;
        assert_eq!(current(&h, clip, &lanes), None, "the MIDI changed since");
        assert!(write(&h, clip, &Store { lanes: lanes.clone(), events: vec![] }));
        assert_eq!(current(&h, clip, &lanes), Some(Store { lanes: lanes.clone(), events: vec![] }), "an empty store is one");
    }

    #[test]
    fn views_mirror_and_commit() {
        let mut bez = cc(0, false, 0.0, 0xB0, 0, 1, 40, 5);           // (a hand-drawn CC1 swell: kept, tension too)
        bez.tension = 0.7;
        let h = Fake { ext: RefCell::new(HashMap::new()), ccs: RefCell::new(vec![
            bez, cc(1, false, 0.0, 0xB0, 0, 15, 3, 0), cc(2, false, 960.0, 0xB0, 0, 11, 80, 1), cc(3, true, 960.0, 0xB0, 0, 15, 9, 0),
        ]) };
        let clip = Clip(std::ptr::null_mut());
        let lanes = lane_set(b"11,15");
        let mut vs = Views::default();

        // outside an edit: a cache, made again when the MIDI changes
        assert_eq!(vs.get(&h, clip, &lanes, &Ctx::default(), true).events.len(), 4);
        assert!(!vs.get(&h, clip, &lanes, &Ctx::default(), true).was_current);
        h.ccs.borrow_mut().push(cc(4, false, 1920.0, 0xB0, 0, 15, 0, 0));
        assert_eq!(vs.get(&h, clip, &lanes, &Ctx::default(), true).events.len(), 5, "the MIDI changed: made again");
        assert_eq!(lane(vs.get(&h, clip, &lanes, &Ctx::default(), true), 15, false), vec![(1, 0.0, 3), (4, 1920.0, 0)], "the notation's (a muted event is the MIDI's)");

        // an edit: a staccato taken off, a value changed, an accent added (with a shape)
        vs.begin();
        {
            let v = vs.get(&h, clip, &lanes, &Ctx::default(), true);
            v.events.remove(1);
            v.events[1].msg3 = 90;
            v.events.push(Ev { sel: false, muted: false, ppq: 480.0, chanmsg: 0xB0, chan: 1, msg2: 25, msg3: 1, shape: 1, tension: None, notation: false });
            v.changed = true;
        }
        assert_eq!(vs.commit_all(&h, true), 1);
        let after = h.ccs.borrow().clone();
        assert_eq!(after.len(), 5);
        assert!(after.iter().any(|c| c.msg2 == 1 && c.tension == 0.7 && c.shape == 5), "the swell kept as it was");
        assert!(after.iter().any(|c| c.msg2 == 11 && c.msg3 == 90 && c.shape == 1), "the value changed, its shape kept");
        assert!(after.iter().any(|c| c.msg2 == 25 && c.chan == 1 && c.ppq == 480.0 && c.shape == 1), "the accent added, with its shape");
        assert!(!after.iter().any(|c| c.msg2 == 15 && c.ppq == 0.0), "the staccato taken off");
        assert!(after.iter().any(|c| c.muted), "a muted event left alone");
        // (the store: the lanes' unmuted events; the accent's lane isn't one of them)
        assert_eq!(h.clip_get(clip, KEY).as_deref(), Some("v1 lanes=11,15 11:0:960:90:1 15:0:1920:0:0"));
        assert!(current(&h, clip, &lanes).is_some(), "in step with the MIDI");

        // a view from the current store: the notation the store's; the MIDI's generated events
        // kept apart, its own (the swell, the accent, the muted one) in the view
        let v = view(&h, clip, &lanes, &Ctx::default());
        assert!(v.was_current);
        assert_eq!(v.events.len(), 5);
        assert_eq!(v.events.iter().filter(|e| e.notation).count(), 2);
        assert_eq!(v.kept.len(), 2, "{:?}", v.kept);

        // an edit that changes no CC (the notes'): the hash written again, the store still current
        vs.begin();
        vs.get(&h, clip, &lanes, &Ctx::default(), true);
        h.ccs.borrow_mut()[0].selected = true;  // (stands for the notes' writing changing the hash)
        assert!(current(&h, clip, &lanes).is_none());
        vs.commit_all(&h, true);
        assert!(current(&h, clip, &lanes).is_some(), "its hash written again");

        // the MIDI replaced during an edit: the store made from it again
        vs.begin();
        vs.replaced(clip, &lanes, &Ctx::default());
        h.ccs.borrow_mut().retain(|c| c.msg2 != 11);
        vs.commit_all(&h, true);
        assert_eq!(h.clip_get(clip, KEY).as_deref(), Some("v1 lanes=11,15 15:0:1920:0:0"));

        // a failed edit: nothing written
        vs.begin();
        { let v = vs.get(&h, clip, &lanes, &Ctx::default(), true); v.events.clear(); v.changed = true; }
        vs.commit_all(&h, false);
        assert_eq!(h.ccs.borrow().len(), 4);
    }

    // a project of its own: clips on one track, each at a place (in quarter notes, 960 ticks a
    // quarter in the clip too), with its id, notes, CCs and stored values
    struct Clp { id: String, at: f64, len: f64, notes: Vec<score_host::Note>, ccs: Vec<Cc>, ext: HashMap<String, String> }
    struct Proj { clips: RefCell<Vec<Clp>>, track: RefCell<HashMap<String, String>> }
    impl Proj {
        fn c<T>(&self, clip: Clip, f: impl FnOnce(&mut Clp) -> T) -> T { f(&mut self.clips.borrow_mut()[clip.0 as usize - 1]) }
    }
    impl Host for Proj {
        fn clip_get(&self, c: Clip, k: &str) -> Option<String> { self.c(c, |x| x.ext.get(k).cloned()) }
        fn clip_set(&self, c: Clip, k: &str, v: &str) -> bool { self.c(c, |x| { x.ext.insert(k.into(), v.into()); true }) }
        fn midi_hash(&self, c: Clip) -> Option<String> { self.c(c, |x| Some(format!("{:?}{:?}", x.ccs, x.notes))) }
        fn ccs(&self, c: Clip) -> Vec<Cc> { self.c(c, |x| x.ccs.iter().enumerate().map(|(i, e)| Cc { index: i as i32, ..e.clone() }).collect()) }
        fn cc_insert(&self, c: Clip, e: &Cc) -> bool { self.c(c, |x| { x.ccs.push(e.clone()); true }) }
        fn cc_delete(&self, c: Clip, i: i32) -> bool { self.c(c, |x| { x.ccs.remove(i as usize); true }) }
        fn cc_set_shape(&self, c: Clip, i: i32, sh: i32, t: f64) -> bool { self.c(c, |x| { x.ccs[i as usize].shape = sh; x.ccs[i as usize].tension = t; true }) }
        fn cc_sort(&self, c: Clip) { self.c(c, |x| x.ccs.sort_by(|a, b| a.ppq.partial_cmp(&b.ppq).unwrap())) }
        fn clip_track(&self, _: Clip) -> Option<score_host::Track> { Some(score_host::Track(std::ptr::null_mut())) }
        fn clip_id(&self, c: Clip) -> Option<String> { self.c(c, |x| Some(x.id.clone())) }
        fn clip_span(&self, c: Clip) -> Option<(f64, f64)> { self.c(c, |x| Some((x.at, x.at + x.len))) }
        fn clip_qn(&self, c: Clip, ppq: f64) -> Option<f64> { self.c(c, |x| Some(x.at + ppq / 960.0)) }
        fn clip_ppq(&self, c: Clip, qn: f64) -> Option<f64> { self.c(c, |x| Some((qn - x.at) * 960.0)) }
        fn notes(&self, c: Clip) -> Vec<score_host::Note> { self.c(c, |x| x.notes.clone()) }
        fn track_get(&self, _: score_host::Track, k: &str) -> Option<String> { self.track.borrow().get(k).cloned() }
        fn track_set(&self, _: score_host::Track, k: &str, v: &str) -> bool { self.track.borrow_mut().insert(k.into(), v.into()); true }
        fn track_clips(&self, _: score_host::Track) -> Vec<Clip> {
            (1..=self.clips.borrow().len()).filter(|&i| !self.clips.borrow()[i - 1].id.is_empty()).map(|i| Clip(i as *mut std::ffi::c_void)).collect()
        }
    }
    fn note(start: f64, pitch: i32) -> score_host::Note {
        score_host::Note { selected: false, muted: false, start, end: start + 480.0, chan: 0, pitch, vel: 90 }
    }
    fn clp(id: &str, at: f64, len: f64, notes: Vec<score_host::Note>, ccs: Vec<Cc>) -> Clp {
        Clp { id: id.into(), at, len, notes, ccs, ext: HashMap::new() }
    }

    #[test]
    fn the_track_backup_split_and_glue() {
        let lanes = lane_set(b"11,15");
        // a clip of 8 quarters at 0: four notes; its store (apart from its MIDI, as in the Off
        // mode: a staccato on the 3rd note the MIDI hasn't got)
        let p = Proj { clips: RefCell::new(vec![clp("{A}", 0.0, 8.0,
            vec![note(0.0, 60), note(1920.0, 62), note(3840.0, 64), note(5760.0, 65)],
            vec![cc(0, false, 0.0, 0xB0, 0, 11, 80, 0)])]), track: RefCell::new(HashMap::new()) };
        let a = Clip(1 as *mut std::ffi::c_void);
        let st = Store { lanes: lanes.clone(), events: vec![ev(11, 0, 0, 80, 0), ev(15, 0, 3840, 3, 0), ev(15, 0, 4800, 0, 0)] };
        assert!(write(&p, a, &st));
        let b = backup_decode(&p.track_get(score_host::Track(std::ptr::null_mut()), BACKUP_KEY).unwrap()).unwrap();
        assert_eq!(b.entries.len(), 1);
        assert_eq!(b.entries[0].notes, vec![(0, 60), (1920, 62), (3840, 64), (5760, 65)]);
        assert_eq!(b.entries[0].events[1], ev(15, 0, 3840, 3, 0), "in project ticks");

        // split at 3 quarters, with the editor closed: A keeps its data, the new clip B (3 to 8)
        // gets a copy of the MIDI from there on (its ppq from its own start), none of the data
        p.clips.borrow_mut()[0].len = 3.0;
        p.clips.borrow_mut().push(clp("{B}", 3.0, 5.0, vec![note(960.0, 64), note(2880.0, 65)], vec![]));
        let bc = Clip(2 as *mut std::ffi::c_void);
        // (A written again first, shorter now: its entry from before the split kept as a leftover)
        assert!(write(&p, a, &st));
        let v = view(&p, bc, &lanes, &Ctx::default());
        assert!(v.was_current, "B adopted its store");
        let got = read(&p, bc).unwrap();
        assert_eq!(got.events, vec![ev(15, 0, 960, 3, 0), ev(15, 0, 1920, 0, 0)], "the staccato over B's first note, at B's ppq");

        // an unrelated clip put where B was (B deleted): other notes, nothing adopted
        p.clips.borrow_mut()[1].id = String::new();
        p.clips.borrow_mut().push(clp("{C}", 3.0, 5.0, vec![note(0.0, 70)], vec![]));
        let c = Clip(3 as *mut std::ffi::c_void);
        assert!(!view(&p, c, &lanes, &Ctx::default()).was_current && read(&p, c).is_none(), "other notes: its MIDI read");
        p.clips.borrow_mut()[2].id = String::new();

        // A and B glued (with the editor closed) into D, 0 to 8: both gone, D has neither's data
        p.clips.borrow_mut()[0].id = String::new();
        p.clips.borrow_mut().push(clp("{D}", 0.0, 8.0,
            vec![note(0.0, 60), note(1920.0, 62), note(3840.0, 64), note(5760.0, 65)], vec![cc(0, false, 0.0, 0xB0, 0, 11, 80, 0)]));
        let d = Clip(4 as *mut std::ffi::c_void);
        assert!(view(&p, d, &lanes, &Ctx::default()).was_current, "D adopted");
        assert_eq!(read(&p, d).unwrap().events, vec![ev(11, 0, 0, 80, 0), ev(15, 0, 3840, 3, 0), ev(15, 0, 4800, 0, 0)],
                   "A's part from A's entry, B's from B's: the staccato back where it was");
        let b = backup_decode(&p.track_get(score_host::Track(std::ptr::null_mut()), BACKUP_KEY).unwrap()).unwrap();
        assert_eq!(b.entries.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), vec!["{D}"], "the gone entries and the leftover covered by D's: dropped");

        // D glued with a clip never edited (8 to 12: no entry) into E: D's part adopted, the rest
        // from E's own MIDI
        p.clips.borrow_mut()[3].id = String::new();
        p.clips.borrow_mut().push(clp("{E}", 0.0, 12.0,
            vec![note(0.0, 60), note(1920.0, 62), note(3840.0, 64), note(5760.0, 65), note(7680.0, 67)],
            vec![cc(0, false, 0.0, 0xB0, 0, 11, 80, 0), cc(1, false, 7680.0, 0xB0, 0, 11, 40, 0)]));
        let e = Clip(5 as *mut std::ffi::c_void);
        view(&p, e, &lanes, &Ctx::default());
        assert_eq!(read(&p, e).unwrap().events, vec![ev(11, 0, 0, 80, 0), ev(15, 0, 3840, 3, 0), ev(15, 0, 4800, 0, 0), ev(11, 0, 7680, 40, 0)]);
    }

    fn user_rendering() -> Rendering {
        let np = crate::profiles::from_json(&std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("profiles/codes.json")).unwrap()).unwrap();
        let user = crate::profiles::from_json(br#"{"format":"ScoreEditor MIDI profile","name":"Strings","version":1,"rules":{
            "dyn_source":{"type":"cc","cc":1},"mf":{"type":"cc","cc":1,"value":80},"f":{"type":"cc","cc":1,"value":96},
            "staccato":{"type":"cc","cc":32,"value":1}}}"#).unwrap();
        Rendering::Rules(link::Rules::of(&user, &np))
    }
    fn edit(vs: &mut Views, h: &Fake, lanes: &[i64], ctx: &Ctx, f: impl FnOnce(&mut Stage)) {
        let clip = Clip(std::ptr::null_mut());
        vs.begin();
        { let v = vs.get(h, clip, lanes, ctx, true); f(v); v.changed = true; }
        vs.commit_all(h, true);
    }
    fn add(v: &mut Stage, cc: i32, ppq: f64, val: i32) {
        v.events.push(Ev { sel: false, muted: false, ppq, chanmsg: 0xB0, chan: 0, msg2: cc, msg3: val, shape: 0, tension: Some(0.0), notation: true });
    }
    fn fresh() -> Fake { Fake { ext: RefCell::new(HashMap::new()), ccs: RefCell::new(vec![]) } }
    fn midi(h: &Fake) -> Vec<(i32, f64, i32)> {
        let mut v: Vec<_> = h.ccs.borrow().iter().map(|c| (c.msg2, c.ppq, c.msg3)).collect();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        v
    }

    #[test]
    fn rendered_as_the_mode_and_profile_say() {
        let lanes = lane_set(b"11,15");
        let clip = Clip(std::ptr::null_mut());

        // a user profile, Bidirectional: the MIDI gets the profile's events, the store its own
        let h = fresh();
        let ctx = Ctx { mode: Mode::Bi, rendering: user_rendering() };
        let mut vs = Views::default();
        edit(&mut vs, &h, &lanes, &ctx, |v| { add(v, 15, 0.0, 3); add(v, 15, 960.0, 0); add(v, 11, 0.0, 80); });
        assert_eq!(midi(&h), vec![(1, 0.0, 80), (32, 0.0, 1), (32, 960.0, 0)], "the profile's controllers, not the lanes'");
        assert_eq!(read(&h, clip).unwrap().events.len(), 3, "the store keeps the notation");
        let v = view(&h, clip, &lanes, &ctx);
        assert_eq!(v.kept.len(), 3, "the generated events kept apart");
        assert_eq!(v.events.iter().filter(|e| e.notation).count(), 3);
        assert!(v.events.iter().all(|e| e.notation), "nothing of the MIDI's own: {:?}", v.events);

        // None: nothing written
        let h = fresh();
        let mut vs = Views::default();
        edit(&mut vs, &h, &lanes, &Ctx { mode: Mode::Bi, rendering: Rendering::Nothing }, |v| add(v, 15, 0.0, 3));
        assert!(midi(&h).is_empty() && read(&h, clip).unwrap().events.len() == 1, "None: the score keeps it, the MIDI gets nothing");

        // Off: a marking added stays in the score; the MIDI's events as they were
        let h = fresh();
        h.ccs.borrow_mut().push(cc(0, false, 0.0, 0xB0, 0, 11, 80, 0));
        let off = Ctx { mode: Mode::Off, rendering: Rendering::Identity };
        let mut vs = Views::default();
        edit(&mut vs, &h, &lanes, &off, |v| add(v, 15, 0.0, 3));
        assert_eq!(midi(&h), vec![(11, 0.0, 80)], "the MIDI untouched");
        assert_eq!(read(&h, clip).unwrap().events.len(), 2, "the score has the staccato");
        // ...a dynamic taken off in the score: still in the MIDI
        edit(&mut vs, &h, &lanes, &off, |v| v.events.retain(|e| e.msg2 != 11));
        assert_eq!(midi(&h), vec![(11, 0.0, 80)]);

        // Push: a dynamic changed by hand in the MIDI (adjusted); the store stays the score's; the
        // dynamic then changed in the score: the hand's value scaled (80 played 70, made 96: 84)
        let h = fresh();
        let push = Ctx { mode: Mode::Push, rendering: Rendering::Identity };
        let mut vs = Views::default();
        edit(&mut vs, &h, &lanes, &push, |v| add(v, 11, 0.0, 80));
        h.ccs.borrow_mut()[0].msg3 = 70;
        h.ccs.borrow_mut().push(cc(1, false, 480.0, 0xB0, 0, 15, 3, 0));     // (a staccato drawn in the piano roll)
        let v = view(&h, clip, &lanes, &push);
        assert!(v.was_current, "Push: the MIDI's change stays in the MIDI, the store is the score");
        assert_eq!(v.adjusted.get(&(0, 11, 0)), Some(&(80, 70)));
        assert_eq!(lane(&v, 15, false), vec![], "the drawn staccato isn't the score's");
        edit(&mut vs, &h, &lanes, &push, |v| { for e in v.events.iter_mut().filter(|e| e.notation && e.msg2 == 11) { e.msg3 = 96 } });
        assert_eq!(midi(&h), vec![(11, 0.0, 84), (15, 480.0, 3)], "scaled; the drawn one left alone");

        // Bidirectional, the lanes as they are: a MIDI change taken into the score (pulled into the store)
        let h = fresh();
        let bi = Ctx::default();
        let mut vs = Views::default();
        edit(&mut vs, &h, &lanes, &bi, |v| add(v, 11, 0.0, 80));
        h.ccs.borrow_mut()[0].msg3 = 70;
        let v = view(&h, clip, &lanes, &bi);
        assert!(v.was_current && lane(&v, 11, false).iter().map(|e| e.2).collect::<Vec<_>>() == vec![70], "taken into the store: {:?}", v.events);
    }
    #[test]
    fn differences_push_and_pull_on_a_span() {
        let lanes = lane_set(b"11,15");
        let clip = Clip(std::ptr::null_mut());
        let diffs = |h: &Fake, ctx: &Ctx| -> Vec<(i32, f64)> {
            let v = view(h, clip, &lanes, ctx);
            let d = differing(&v);
            v.events.iter().zip(d).filter(|(_, d)| *d).map(|(e, _)| (e.msg2, e.ppq)).collect()
        };

        // Off: two staccatos added in the score, the MIDI not written: both differ
        let h = fresh();
        let off = Ctx { mode: Mode::Off, rendering: Rendering::Identity };
        let mut vs = Views::default();
        edit(&mut vs, &h, &lanes, &off, |v| { add(v, 15, 0.0, 3); add(v, 15, 960.0, 3); add(v, 15, 1920.0, 0); });
        assert!(midi(&h).is_empty());
        assert_eq!(diffs(&h, &off).len(), 3, "{:?}", diffs(&h, &off));
        // ...pushed on the first note only: that one written, the others still differ
        assert_eq!(vs.settle(&h, clip, &lanes, &off, &[(-1.5, 958.5)], Settle::Push), 1);
        assert_eq!(midi(&h), vec![(15, 0.0, 3)]);
        assert_eq!(diffs(&h, &off), vec![(15, 960.0), (15, 1920.0)]);
        // ...pushed again: nothing left to write there
        assert_eq!(vs.settle(&h, clip, &lanes, &off, &[(-1.5, 958.5)], Settle::Push), 0);
        // ...the whole take: all written, nothing differs
        assert_eq!(vs.settle(&h, clip, &lanes, &off, &[(f64::MIN, f64::MAX)], Settle::Push), 2);
        assert!(diffs(&h, &off).is_empty());

        // Push: a dynamic adjusted by hand differs; Push to MIDI puts it back as written (not scaled)
        let h = fresh();
        let push = Ctx { mode: Mode::Push, rendering: Rendering::Identity };
        let mut vs = Views::default();
        edit(&mut vs, &h, &lanes, &push, |v| { add(v, 11, 0.0, 80); add(v, 11, 960.0, 96); });
        h.ccs.borrow_mut()[0].msg3 = 70;
        h.ccs.borrow_mut()[1].msg3 = 90;
        h.ccs.borrow_mut().push(cc(2, false, 480.0, 0xB0, 0, 15, 3, 0));   // (a staccato drawn: the MIDI's own)
        assert_eq!(diffs(&h, &push), vec![(11, 0.0), (11, 960.0)]);
        assert_eq!(vs.settle(&h, clip, &lanes, &push, &[(-1.5, 478.5)], Settle::Push), 1, "the adjusted value back as written");
        assert_eq!(midi(&h), vec![(11, 0.0, 80), (11, 960.0, 90), (15, 480.0, 3)], "the drawn staccato left alone");
        // ...Pull from MIDI on the second: the score takes the hand's 90; the drawn staccato
        // (outside the span) stays the MIDI's own
        assert_eq!(vs.settle(&h, clip, &lanes, &push, &[(958.5, 1918.5)], Settle::Pull), 1);
        let st = read(&h, clip).unwrap();
        assert_eq!(st.events, vec![ev(11, 0, 0, 80, 0), ev(11, 0, 960, 90, 0)]);
        assert!(diffs(&h, &push).is_empty());
        let v = view(&h, clip, &lanes, &push);
        assert!(v.adjusted.is_empty(), "the snapshot has the pulled value: {:?}", v.adjusted);
        // ...Pull over the staccato drawn: a marking now
        assert_eq!(vs.settle(&h, clip, &lanes, &push, &[(f64::MIN, f64::MAX)], Settle::Pull), 1);
        assert!(read(&h, clip).unwrap().events.contains(&ev(15, 0, 480, 3, 0)));

        // a user profile in Off: its rendering compared, not the lanes' own encoding
        let h = fresh();
        let off_user = Ctx { mode: Mode::Off, rendering: user_rendering() };
        let mut vs = Views::default();
        edit(&mut vs, &h, &lanes, &off_user, |v| { add(v, 15, 0.0, 3); add(v, 15, 960.0, 0); });
        assert_eq!(diffs(&h, &off_user).len(), 2);
        assert_eq!(vs.settle(&h, clip, &lanes, &off_user, &[(f64::MIN, f64::MAX)], Settle::Push), 2);
        assert_eq!(midi(&h), vec![(32, 0.0, 1), (32, 960.0, 0)]);
        assert!(diffs(&h, &off_user).is_empty());

        // None: nothing rendered, nothing differs, nothing to settle
        let none = Ctx { mode: Mode::Off, rendering: Rendering::Nothing };
        assert!(diffs(&h, &none).is_empty());
        assert_eq!(vs.settle(&h, clip, &lanes, &none, &[(f64::MIN, f64::MAX)], Settle::Push), 0);
    }

    /// a store from when a plugin's setting chose the dynamics' lane (CC1 here): read as CC11's, the track's
    /// copies of it too, the MIDI as it was
    #[test]
    fn dynamics_once_kept_on_another_lane() {
        let clip = Clip(std::ptr::null_mut());
        let h = Fake { ext: RefCell::new(HashMap::new()), ccs: RefCell::new(vec![cc(0, false, 0.0, 0xB0, 0, 1, 80, 0)]) };
        let old = "v1 lanes=1,15,16,18,19,20,24,25,64,102,103,111 1:0:0:80:1 15:0:480:3:0";
        h.clip_set(clip, KEY, old);
        let st = read(&h, clip).unwrap();
        assert_eq!(st.lanes, vec![11, 15, 16, 18, 19, 20, 24, 25, 64, 102, 103, 111]);
        assert_eq!(st.events, vec![ev(11, 0, 0, 80, 1), ev(15, 0, 480, 3, 0)]);
        // (none at all: the dynamics were the velocities')
        h.clip_set(clip, KEY, "v1 lanes=15,16,18,19,20,24,25,64,102,103,111 15:0:480:3:0");
        assert_eq!(read(&h, clip).unwrap().lanes, st.lanes);
        // (a store of other lanes: as it is)
        h.clip_set(clip, KEY, "v1 lanes=11 11:0:0:80:0");
        assert_eq!(read(&h, clip).unwrap().lanes, vec![11]);
    }

    /// the profile changed and the MIDI too, before the next edit: what the old profile wrote is still the
    /// rendering's, gone at that edit; what's the MIDI's own stays
    #[test]
    fn a_profile_changed_its_old_events_go() {
        let clip = Clip(std::ptr::null_mut());
        let lanes = [11, 15, 16, 18, 19, 20, 24, 25, 64, 102, 103, 111];
        let h = Fake { ext: RefCell::new(HashMap::new()), ccs: RefCell::new(Vec::new()) };
        let was = Ctx { mode: Mode::Bi, rendering: Rendering::Identity };
        let mut vs = Views::default();
        edit(&mut vs, &h, &lanes, &was, |v| { add(v, 102, 0.0, 2); add(v, 102, 960.0, 0); });
        assert_eq!(midi(&h).len(), 2);
        h.ccs.borrow_mut().push(cc(0, false, 0.0, 0xB0, 0, 7, 90, 0));
        let now = Ctx { mode: Mode::Bi, rendering: user_rendering() };
        edit(&mut vs, &h, &lanes, &now, |v| add(v, 15, 0.0, 3));
        let got = midi(&h);
        assert!(got.contains(&(7, 0.0, 90)) && !got.iter().any(|e| e.0 == 102), "{got:?}");
        assert!(read(&h, clip).unwrap().events.contains(&ev(102, 0, 0, 2, 0)), "the marking kept");
    }
}
