//! The notes of an edit (edit.lua's "safe notes", ported). Notes are
//! never edited through REAPER's note functions on the live take. MIDI keeps a note as a note-on
//! and a note-off and REAPER pairs them in order, so in a take with overlapping or back-to-back
//! notes of one pitch (a played-in piano part has many), deleting a note or changing its length
//! could take another note's note-off with it, and a note left without one runs to the end of its
//! item. So during an edit the note calls work on a copy of each take's notes (a stage), and when
//! the edit ends every pitch it touched is written back in the take's raw MIDI: all note-ons and
//! note-offs of that pitch and channel taken out (strays included), and its notes put back in
//! order, none overlapping the next of its pitch (a note is cut where the next one starts; a second
//! one starting at the same time goes, the longer stays). Every other event of the take stays as
//! it was.
//!
//! As edit.lua does it, but where Lua's sort leaves notes that sort the same in no given order:
//! here they keep the order they had.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use score_host::{Clip, Host};

/// a note as the take had it when the stage was made (its index then)
#[derive(Clone, Debug, PartialEq)]
pub struct Orig { pub i: i32, pub sel: bool, pub muted: bool, pub s: f64, pub e: f64, pub chan: i32, pub pitch: i32, pub vel: i32 }

/// a staged note: `orig` the note it was (None: added by the edit)
#[derive(Clone, Debug, PartialEq)]
pub struct Note { pub sel: bool, pub muted: bool, pub s: f64, pub e: f64, pub chan: i32, pub pitch: i32, pub vel: i32, pub orig: Option<usize>, seq: u64 }

/// a take's staged notes
#[derive(Clone, Debug, Default)]
pub struct Stage {
    pub orig: Vec<Orig>,
    pub notes: Vec<Note>,
    /// a note changed (written back when the edit ends)
    pub changed: bool,
    /// written back to make its notes unambiguous even if unchanged (E.fix_overlaps)
    pub check: bool,
    /// every note's selection set (MIDI_SelectAll): written back for every note kept
    pub sel_reset: bool,
}

fn pitch_key(chan: i32, pitch: i32) -> i32 { chan * 128 + pitch }

/// the staged notes of an edit, by take, and the order notes were made in
#[derive(Default, Clone)]
pub struct Stages {
    stages: HashMap<usize, Stage>,
    seq: u64,
}

impl Stages {
    /// a take's stage, made from its notes the first time the edit touches it
    pub fn stage(&mut self, h: &dyn Host, clip: Clip) -> &mut Stage {
        let id = clip.0 as usize;
        if !self.stages.contains_key(&id) {
            let mut st = Stage::default();
            for (i, n) in h.notes(clip).into_iter().enumerate() {
                self.seq += 1;
                st.orig.push(Orig { i: i as i32, sel: n.selected, muted: n.muted, s: n.start, e: n.end, chan: n.chan, pitch: n.pitch, vel: n.vel });
                st.notes.push(Note { sel: n.selected, muted: n.muted, s: n.start, e: n.end, chan: n.chan, pitch: n.pitch, vel: n.vel, orig: Some(i), seq: self.seq });
            }
            self.stages.insert(id, st);
        }
        self.stages.get_mut(&id).expect("made above")
    }
    pub fn has(&self, clip: Clip) -> bool { self.stages.contains_key(&(clip.0 as usize)) }
    pub fn get(&self, clip: Clip) -> Option<&Stage> { self.stages.get(&(clip.0 as usize)) }
    pub fn get_mut(&mut self, clip: Clip) -> Option<&mut Stage> { self.stages.get_mut(&(clip.0 as usize)) }
    /// a stage taken out (written back, or dropped)
    pub fn take(&mut self, clip: Clip) -> Option<Stage> { self.stages.remove(&(clip.0 as usize)) }
    /// the takes whose staged notes changed
    pub fn changed(&self) -> Vec<Clip> {
        let mut v: Vec<usize> = self.stages.iter().filter(|(_, s)| s.changed).map(|(&k, _)| k).collect();
        v.sort_unstable();
        v.into_iter().map(|k| Clip(k as *mut std::ffi::c_void)).collect()
    }
    /// every stage taken out, by take
    pub fn take_all(&mut self) -> Vec<(Clip, Stage)> {
        let mut v: Vec<(usize, Stage)> = self.stages.drain().collect();
        v.sort_by_key(|(k, _)| *k);
        v.into_iter().map(|(k, s)| (Clip(k as *mut std::ffi::c_void), s)).collect()
    }

    /// a note added (MIDI_InsertNote): channel 0 and velocity 90 when not given
    #[allow(clippy::too_many_arguments)]
    pub fn insert(&mut self, h: &dyn Host, clip: Clip, sel: bool, muted: bool, s: f64, e: f64, chan: Option<i32>, pitch: i32, vel: Option<i32>, nosort: bool) {
        self.seq += 1;
        let seq = self.seq;
        let st = self.stage(h, clip);
        st.notes.push(Note { sel, muted, s, e, chan: chan.unwrap_or(0), pitch, vel: vel.unwrap_or(90), orig: None, seq });
        st.changed = true;
        if !nosort { st.sort(); }
    }
}

impl Stage {
    /// in order: start, then pitch, then the order they were made in
    pub fn sort(&mut self) {
        self.notes.sort_by(|a, b| a.s.partial_cmp(&b.s).unwrap_or(std::cmp::Ordering::Equal)
            .then(a.pitch.cmp(&b.pitch)).then(a.seq.cmp(&b.seq)));
    }
    /// a note changed (MIDI_SetNote: None, as it is); whether there is one at i
    #[allow(clippy::too_many_arguments)]
    pub fn set(&mut self, i: usize, sel: Option<bool>, muted: Option<bool>, s: Option<f64>, e: Option<f64>, chan: Option<i32>,
               pitch: Option<i32>, vel: Option<i32>, nosort: bool) -> bool {
        let Some(n) = self.notes.get_mut(i) else { return false };
        if let Some(x) = sel { n.sel = x }
        if let Some(x) = muted { n.muted = x; self.changed = true }
        if let Some(x) = s { n.s = x; self.changed = true }
        if let Some(x) = e { n.e = x; self.changed = true }
        if let Some(x) = chan { n.chan = x; self.changed = true }
        if let Some(x) = pitch { n.pitch = x; self.changed = true }
        if let Some(x) = vel { n.vel = x; self.changed = true }
        if !nosort { self.sort(); }
        true
    }
    /// a note taken out (MIDI_DeleteNote); whether there was one at i
    pub fn delete(&mut self, i: usize) -> bool {
        if i >= self.notes.len() { return false; }
        self.notes.remove(i);
        self.changed = true;
        true
    }
    /// every note's selection (MIDI_SelectAll)
    pub fn select_all(&mut self, sel: bool) {
        for n in &mut self.notes { n.sel = sel; }
        self.sel_reset = true;
    }
}

/// a pitch's notes in order, none overlapping the next: (them, how many were cut or dropped)
fn untangle(list: &[&Note]) -> (Vec<Note>, usize) {
    let mut sorted: Vec<&Note> = list.to_vec();
    sorted.sort_by(|a, b| a.s.partial_cmp(&b.s).unwrap_or(std::cmp::Ordering::Equal)
        .then(b.e.partial_cmp(&a.e).unwrap_or(std::cmp::Ordering::Equal)));
    let mut out: Vec<Note> = Vec::new();
    let mut fixed = 0;
    for n in sorted {
        if let Some(prev) = out.last_mut() {
            if n.s - prev.s < 1.0 {
                prev.sel = prev.sel || n.sel;
                fixed += 1;
                continue;
            }
            if prev.e > n.s { prev.e = n.s; fixed += 1; }
        }
        out.push(Note { orig: None, ..n.clone() });
    }
    (out, fixed)
}

/// one raw MIDI event
struct Raw { t: i64, flag: u8, msg: Vec<u8>, off: bool, n: usize }

pub(crate) fn parse(buf: &[u8]) -> Vec<(i64, u8, Vec<u8>)> {
    let mut out = Vec::new();
    let (mut pos, mut t) = (0usize, 0i64);
    while pos + 9 <= buf.len() {
        let offs = i32::from_le_bytes(buf[pos..pos + 4].try_into().expect("4 bytes")) as i64;
        let flag = buf[pos + 4];
        let len = u32::from_le_bytes(buf[pos + 5..pos + 9].try_into().expect("4 bytes")) as usize;
        let start = pos + 9;
        if start + len > buf.len() { break; }
        t += offs;
        out.push((t, flag, buf[start..start + len].to_vec()));
        pos = start + len;
    }
    out
}

/// a stage written back to its take (see the top): the selection of the notes not rewritten, and
/// the pitches touched (or, checked, overlapping) rewritten in the raw MIDI. How many overlapping
/// notes were cut or dropped.
pub fn commit(h: &dyn Host, clip: Clip, st: &Stage) -> usize {
    let mut groups: BTreeMap<i32, Vec<&Note>> = BTreeMap::new();
    for n in &st.notes { groups.entry(pitch_key(n.chan, n.pitch)).or_default().push(n); }
    let mut touched: BTreeSet<i32> = BTreeSet::new();
    if st.changed || st.check {
        let mut alive = vec![false; st.orig.len()];
        for n in &st.notes {
            match n.orig.map(|k| (k, &st.orig[k])) {
                Some((k, o)) => {
                    alive[k] = true;
                    if n.s != o.s || n.e != o.e || n.chan != o.chan || n.pitch != o.pitch || n.vel != o.vel || n.muted != o.muted {
                        touched.insert(pitch_key(n.chan, n.pitch));
                        touched.insert(pitch_key(o.chan, o.pitch));
                    }
                }
                None => { touched.insert(pitch_key(n.chan, n.pitch)); }
            }
        }
        for (k, o) in st.orig.iter().enumerate() { if !alive[k] { touched.insert(pitch_key(o.chan, o.pitch)); } }
        for (k, g) in &groups {             // (pitches with overlapping notes: written back too)
            if !touched.contains(k) && g.len() > 1 && untangle(g).1 > 0 { touched.insert(*k); }
        }
    }
    // the selection of the notes not written back
    for n in &st.notes {
        if let Some(o) = n.orig.map(|k| &st.orig[k]) {
            if !touched.contains(&pitch_key(o.chan, o.pitch)) && (st.sel_reset || n.sel != o.sel) { h.note_select(clip, o.i, n.sel); }
        }
    }
    if touched.is_empty() { return 0; }
    // the raw events: the touched pitches' note-ons and note-offs out, their notes back in;
    // note-offs before note-ons at one time
    let Some(buf) = h.midi_raw(clip) else { return 0 };
    let mut evs: Vec<Raw> = Vec::new();
    for (t, flag, msg) in parse(&buf) {
        let b1 = msg.first().copied().unwrap_or(0);
        let kind = b1 & 0xF0;
        let note = (kind == 0x80 || kind == 0x90) && msg.len() >= 3;
        if note && touched.contains(&pitch_key((b1 & 0x0F) as i32, msg[1] as i32)) { continue; }
        let off = note && (kind == 0x80 || msg[2] == 0);
        let n = evs.len();
        evs.push(Raw { t, flag, msg, off, n });
    }
    // (the source ends with an all-notes-off, CC123: it stays last)
    let tail = match evs.last() {
        Some(e) if e.msg.first().copied().unwrap_or(0) & 0xF0 == 0xB0 && e.msg.get(1) == Some(&123) => evs.pop(),
        _ => None,
    };
    let mut fixed = 0;
    for k in &touched {
        let (list, f) = untangle(groups.get(k).map(Vec::as_slice).unwrap_or(&[]));
        fixed += f;
        for n in list {
            let s = (n.s + 0.5).floor() as i64;
            let e = ((n.e + 0.5).floor() as i64).max(s + 1);
            let flag = (n.sel as u8) | ((n.muted as u8) << 1);
            let ch = (n.chan & 0x0F) as u8;
            let len = evs.len();
            evs.push(Raw { t: s, flag, msg: vec![0x90 | ch, n.pitch as u8, n.vel.clamp(1, 127) as u8], off: false, n: len });
            evs.push(Raw { t: e, flag, msg: vec![0x80 | ch, n.pitch as u8, 0], off: true, n: len + 1 });
        }
    }
    evs.sort_by(|a, b| a.t.cmp(&b.t).then(b.off.cmp(&a.off)).then(a.n.cmp(&b.n)));
    let mut out: Vec<u8> = Vec::with_capacity(buf.len() + 64);
    let mut last = 0i64;
    let mut pack = |t: i64, flag: u8, msg: &[u8], last: &mut i64| {
        out.extend_from_slice(&((t - *last) as i32).to_le_bytes());
        out.push(flag);
        out.extend_from_slice(&(msg.len() as u32).to_le_bytes());
        out.extend_from_slice(msg);
        *last = t;
    };
    for e in &evs { pack(e.t, e.flag, &e.msg, &mut last); }
    if let Some(t) = tail { let at = t.t.max(last); pack(at, t.flag, &t.msg, &mut last); }
    h.set_midi_raw(clip, &out);
    fixed
}

/// The Link mode on notes: in the modes that don't send score changes to
/// the MIDI (Off, Pull), a note the edit kept (its pitch and channel as they were) keeps its MIDI
/// length and velocity, its written layer having taken the edit; which notes there are, their
/// pitches and where they start are written as always.
pub fn keep_performance(st: &mut Stage) {
    for n in &mut st.notes {
        let Some(o) = n.orig.map(|k| &st.orig[k]) else { continue };
        if n.pitch != o.pitch || n.chan != o.chan { continue; }
        n.e = n.s + (o.e - o.s);
        n.vel = o.vel;
    }
}

// ---- the written layer after an edit (edit.lua's update_layer) ----

use crate::layer::{self, Entry, Num};

pub const LAYER_KEY: &str = "ScoreEditor.layer";
pub const WRITTEN_KEY: &str = "ScoreEditor.written";

fn f(n: Num) -> f64 { match n { Num::I(v) => v as f64, Num::F(v) => v } }
/// a number as the Lua has it: an integer when it is one
fn num(x: f64) -> Num { if x.fract() == 0.0 && x.abs() < 9.0e15 { Num::I(x as i64) } else { Num::F(x) } }

/// a written record (LY's), in numbers
#[derive(Clone, Debug, PartialEq)]
pub struct Rec { pub s: f64, pub p: i64, pub len: f64, pub vel: Option<f64>, pub cuts: Option<Vec<f64>> }

/// the take's staccato lengths (P_EXT ScoreEditor.written, "ppq:pitch:written:played"): key -> (w, p)
pub fn staccato_map(h: &dyn Host, clip: Clip) -> HashMap<String, (f64, f64)> {
    let mut map = HashMap::new();
    for tok in h.clip_get(clip, WRITTEN_KEY).unwrap_or_default().split_whitespace() {
        let f: Vec<&str> = tok.split(':').collect();
        if f.len() < 4 { continue; }
        let (Ok(_), Ok(_), Ok(w), Ok(p)) = (f[0].parse::<i64>(), f[1].parse::<i64>(), f[2].parse::<f64>(), f[3].parse::<f64>()) else { continue };
        map.insert(format!("{}:{}", f[0], f[1]), (w, p));
    }
    map
}
/// "ppq:pitch" of a note (its start rounded, its key pitch)
fn note_key(s: f64, pitch: i32, chan: i32) -> String { format!("{}:{}", (s + 0.5).floor() as i64, layer::kp(pitch as i64, chan as i64)) }
/// a note's written length: a staccato note's from the staccato map, else its own
fn staccato_written(map: &HashMap<String, (f64, f64)>, s: f64, e: f64, pitch: i32, chan: i32) -> f64 {
    match map.get(&note_key(s, pitch, chan)) { Some(&(w, p)) if ((e - s) - p).abs() < 1.0 => w, _ => e - s }
}

/// what an edit means notes to be written as (edit.lua's intend): by "ppq:pitch", any of s, p,
/// len, vel, cuts
pub type Intended = HashMap<String, serde_json::Map<String, serde_json::Value>>;

/// the take's written records (None: not written yet)
pub fn read_layer(h: &dyn Host, clip: Clip) -> Option<Vec<Rec>> {
    let text = h.clip_get(clip, LAYER_KEY)?;
    Some(layer::decode(text.as_bytes()).into_iter().map(|r| Rec {
        s: f(r.s), p: match r.p { Num::I(v) => v, Num::F(v) => v as i64 }, len: f(r.len), vel: r.vel.map(f), cuts: r.cuts.map(|c| c.into_iter().map(f).collect()),
    }).collect())
}
/// the take's written records written (as LY.write: only when the text changes)
pub fn write_layer(h: &dyn Host, clip: Clip, recs: &[Rec]) -> bool {
    let entries: Vec<Entry> = recs.iter().map(|r| Entry {
        s: num(r.s), p: Num::I(r.p), len: num(r.len), vel: r.vel.map(num), cuts: r.cuts.clone().unwrap_or_default().into_iter().map(num).collect(),
    }).collect();
    let Ok(text) = layer::encode(&entries) else { return false };
    h.clip_get(clip, LAYER_KEY).as_deref() == Some(text.as_str()) || h.clip_set(clip, LAYER_KEY, &text)
}

/// how far a note's start may move and still be the same written note: a 32nd (LY.tolerance)
pub fn tolerance(h: &dyn Host, clip: Clip) -> f64 {
    match (h.clip_ppq(clip, 1.0), h.clip_ppq(clip, 0.0)) { (Some(a), Some(b)) => (a - b) / 8.0, _ => 120.0 }
}

/// how far a written note may be from where its MIDI note plays and still be that note's: a 16th, twice
/// the tolerance (Quantize score writes a note up to that far from where it's played; the nearest
/// pairs are made first, so a note as near as ever keeps its own)
pub fn reach(h: &dyn Host, clip: Clip) -> f64 { 2.0 * tolerance(h, clip) }

/// After an edit, the take's written layer follows it (edit.lua's update_layer): a note the edit
/// moved, resized, transposed or gave another velocity has its record changed by as much (or as
/// the edit intends); a note it added gets one, a note it deleted loses its own. Not while Push to
/// MIDI runs (`restoring`: the MIDI follows the layer then).
pub fn update_layer(h: &dyn Host, clip: Clip, st: &Stage, want: &Intended) {
    let wmap = staccato_map(h, clip);
    let recs: Vec<Rec> = match read_layer(h, clip) {
        Some(r) => r,
        None => st.orig.iter().filter(|o| !o.muted).map(|o| Rec {
            s: o.s, p: layer::kp(o.pitch as i64, o.chan as i64), len: staccato_written(&wmap, o.s, o.e, o.pitch, o.chan), vel: Some(o.vel as f64), cuts: None,
        }).collect(),
    };
    let orig_keys: Vec<(f64, i64)> = st.orig.iter().map(|o| (o.s, layer::kp(o.pitch as i64, o.chan as i64))).collect();
    let rec_keys: Vec<(f64, i64)> = recs.iter().map(|r| (r.s, r.p)).collect();
    let rec_of = layer::match_records(&rec_keys, &orig_keys, reach(h, clip));
    let as_meant = |n: &Note, mut rec: Rec| -> Rec {
        if let Some(m) = want.get(&note_key(n.s, n.pitch, n.chan)) {
            let g = |k: &str| m.get(k).and_then(serde_json::Value::as_f64);
            if let Some(x) = g("s") { rec.s = x }
            if let Some(x) = g("p") { rec.p = x as i64 }
            let cuts = || m.get("cuts").and_then(|c| c.as_array()).map(|c| c.iter().filter_map(serde_json::Value::as_f64).collect());
            if m.contains_key("cuts") { rec.cuts = cuts() }
            if let Some(x) = g("len") { rec.len = x; rec.cuts = cuts() }      // (a length meant: its cuts as meant, none if not)
            if let Some(x) = g("vel") { rec.vel = Some(x) }
        }
        if rec.p < 128 { rec.p = layer::kp(rec.p, n.chan as i64); }      // (an intended pitch: of the note's voice)
        rec
    };
    let mut out = Vec::new();
    for n in &st.notes {
        let rec = n.orig.and_then(|k| rec_of[k].map(|ri| (k, ri)));
        if let Some((k, ri)) = rec {
            let o = &st.orig[k];
            let mut rec = recs[ri].clone();
            rec.p = layer::kp(n.pitch as i64, n.chan as i64);          // (a pitch changed in the MIDI is the score's; the voice too)
            if n.s != o.s { rec.s += n.s - o.s; }
            if n.s != o.s || n.e != o.e { rec.len = staccato_written(&wmap, n.s, n.e, n.pitch, n.chan); }
            if n.vel != o.vel { rec.vel = Some(n.vel as f64); }
            out.push(as_meant(n, rec));
        } else if !n.muted {                                         // (added by the edit, or in the MIDI before it)
            let rec = Rec { s: n.s, p: layer::kp(n.pitch as i64, n.chan as i64), len: staccato_written(&wmap, n.s, n.e, n.pitch, n.chan),
                            vel: Some(n.vel as f64), cuts: None };
            out.push(as_meant(n, rec));
        }
    }
    write_layer(h, clip, &out);
}

#[cfg(test)]
mod tests {
    use super::*;
    use score_host::Note as HNote;
    use std::cell::RefCell;

    // a take of its own: its notes, as REAPER pairs them from the raw MIDI
    struct Take { raw: RefCell<Vec<u8>>, sel: RefCell<Vec<(i32, bool)>> }
    fn ev(t: i64, msg: &[u8]) -> (i64, u8, Vec<u8>) { (t, 0, msg.to_vec()) }
    fn pack(evs: &[(i64, u8, Vec<u8>)]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut last = 0;
        for (t, f, m) in evs {
            out.extend_from_slice(&((t - last) as i32).to_le_bytes());
            out.push(*f);
            out.extend_from_slice(&(m.len() as u32).to_le_bytes());
            out.extend_from_slice(m);
            last = *t;
        }
        out
    }
    impl Host for Take {
        fn clip_get(&self, _: Clip, _: &str) -> Option<String> { None }
        fn clip_set(&self, _: Clip, _: &str, _: &str) -> bool { false }
        fn midi_hash(&self, _: Clip) -> Option<String> { None }
        fn ccs(&self, _: Clip) -> Vec<score_host::Cc> { Vec::new() }
        fn cc_insert(&self, _: Clip, _: &score_host::Cc) -> bool { false }
        fn cc_delete(&self, _: Clip, _: i32) -> bool { false }
        fn cc_set_shape(&self, _: Clip, _: i32, _: i32, _: f64) -> bool { false }
        fn cc_sort(&self, _: Clip) {}
        fn notes(&self, _: Clip) -> Vec<HNote> {
            // (paired in order per pitch, as REAPER does)
            let mut open: HashMap<i32, Vec<(f64, u8, u8)>> = HashMap::new();
            let mut out = Vec::new();
            for (t, flag, m) in parse(&self.raw.borrow()) {
                let (k, c) = (m[0] & 0xF0, (m[0] & 0x0F) as i32);
                if k == 0x90 && m[2] > 0 { open.entry(c * 128 + m[1] as i32).or_default().push((t as f64, flag, m[2])) }
                else if k == 0x80 || (k == 0x90 && m[2] == 0) {
                    if let Some(v) = open.get_mut(&(c * 128 + m[1] as i32)) {
                        if !v.is_empty() {
                            let (s, f, vel) = v.remove(0);
                            out.push(HNote { selected: f & 1 == 1, muted: f & 2 == 2, start: s, end: t as f64, chan: c, pitch: m[1] as i32, vel: vel as i32 });
                        }
                    }
                }
            }
            out.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap().then(a.pitch.cmp(&b.pitch)));
            out
        }
        fn midi_raw(&self, _: Clip) -> Option<Vec<u8>> { Some(self.raw.borrow().clone()) }
        fn set_midi_raw(&self, _: Clip, raw: &[u8]) -> bool { *self.raw.borrow_mut() = raw.to_vec(); true }
        fn note_select(&self, _: Clip, i: i32, sel: bool) -> bool { self.sel.borrow_mut().push((i, sel)); true }
    }
    fn take(evs: &[(i64, u8, Vec<u8>)]) -> Take { Take { raw: RefCell::new(pack(evs)), sel: RefCell::new(Vec::new()) } }
    fn notes_of(t: &Take) -> Vec<(f64, f64, i32)> { t.notes(Clip(std::ptr::null_mut())).iter().map(|n| (n.start, n.end, n.pitch)).collect() }

    #[test]
    fn a_length_changed_in_back_to_back_notes() {
        // C4 three times back to back, an E4 over them, a CC and the source's end
        let t = take(&[ev(0, &[0x90, 60, 100]), ev(0, &[0x90, 64, 100]), ev(480, &[0x80, 60, 0]), ev(480, &[0x90, 60, 100]),
                       ev(480, &[0xB0, 11, 80]), ev(960, &[0x80, 60, 0]), ev(960, &[0x90, 60, 100]), ev(1440, &[0x80, 60, 0]),
                       ev(1440, &[0x80, 64, 0]), ev(3840, &[0xB0, 123, 0])]);
        let clip = Clip(std::ptr::null_mut());
        let mut s = Stages::default();
        // the second C4 made longer, over the third: the third cut... no: the second is cut where the third starts
        let st = s.stage(&t, clip);
        let k = st.notes.iter().position(|n| n.pitch == 60 && n.s == 480.0).unwrap();
        st.set(k, None, None, None, Some(1200.0), None, None, None, true);
        let st = s.take(clip).unwrap();
        let fixed = commit(&t, clip, &st);
        assert_eq!(fixed, 1, "the longer note cut where the next starts");
        assert_eq!(notes_of(&t), vec![(0.0, 480.0, 60), (0.0, 1440.0, 64), (480.0, 960.0, 60), (960.0, 1440.0, 60)]);
        let evs = parse(&t.raw.borrow());
        assert!(evs.iter().any(|(t, _, m)| *t == 480 && m == &vec![0xB0, 11, 80]), "the CC kept");
        assert_eq!(evs.last().map(|(t, _, m)| (*t, m.clone())), Some((3840, vec![0xB0, 123, 0])), "the all-notes-off last");
    }

    #[test]
    fn added_deleted_moved_and_selected() {
        let t = take(&[ev(0, &[0x90, 60, 100]), ev(480, &[0x80, 60, 0]), ev(480, &[0x90, 62, 90]), ev(960, &[0x80, 62, 0]),
                       ev(1920, &[0xB0, 123, 0])]);
        let clip = Clip(std::ptr::null_mut());
        let mut s = Stages::default();
        s.insert(&t, clip, false, false, 960.0, 1440.0, None, 64, None, false);
        let st = s.stage(&t, clip);
        assert_eq!(st.notes.len(), 3);
        let k = st.notes.iter().position(|n| n.pitch == 60).unwrap();
        st.delete(k);
        let k = st.notes.iter().position(|n| n.pitch == 62).unwrap();
        st.set(k, Some(true), None, Some(240.0), Some(720.0), None, None, Some(70), false);
        assert_eq!(st.notes.iter().filter(|n| n.sel).map(|n| n.pitch).collect::<Vec<_>>(), vec![62]);
        let st = s.take(clip).unwrap();
        commit(&t, clip, &st);
        let got: Vec<_> = t.notes(clip).iter().map(|n| (n.start, n.end, n.pitch, n.vel, n.selected)).collect();
        assert_eq!(got, vec![(240.0, 720.0, 62, 70, true), (960.0, 1440.0, 64, 90, false)]);

        // only the selection changed: set through the note's index, the MIDI not rewritten
        let before = t.raw.borrow().clone();
        let mut s = Stages::default();
        let st = s.stage(&t, clip);
        st.select_all(false);
        let st = s.take(clip).unwrap();
        commit(&t, clip, &st);
        assert_eq!(*t.raw.borrow(), before);
        assert_eq!(*t.sel.borrow(), vec![(0, false), (1, false)]);
    }

    #[test]
    fn checked_overlaps_fixed_untouched_ones_left() {
        // two C4s starting together (the longer stays), D4 alone
        let t = take(&[ev(0, &[0x90, 60, 100]), ev(0, &[0x90, 60, 80]), ev(0, &[0x90, 62, 90]), ev(480, &[0x80, 60, 0]),
                       ev(480, &[0x80, 62, 0]), ev(960, &[0x80, 60, 0]), ev(1920, &[0xB0, 123, 0])]);
        let clip = Clip(std::ptr::null_mut());
        let mut s = Stages::default();
        s.stage(&t, clip).check = true;
        let st = s.take(clip).unwrap();
        assert_eq!(commit(&t, clip, &st), 1);
        assert_eq!(notes_of(&t), vec![(0.0, 960.0, 60), (0.0, 480.0, 62)]);
    }

    // a take with stored values too
    struct Stored { take: Take, ext: RefCell<HashMap<String, String>> }
    impl Host for Stored {
        fn clip_get(&self, _: Clip, k: &str) -> Option<String> { self.ext.borrow().get(k).cloned() }
        fn clip_set(&self, _: Clip, k: &str, v: &str) -> bool { self.ext.borrow_mut().insert(k.into(), v.into()); true }
        fn midi_hash(&self, _: Clip) -> Option<String> { None }
        fn ccs(&self, _: Clip) -> Vec<score_host::Cc> { Vec::new() }
        fn cc_insert(&self, _: Clip, _: &score_host::Cc) -> bool { false }
        fn cc_delete(&self, _: Clip, _: i32) -> bool { false }
        fn cc_set_shape(&self, _: Clip, _: i32, _: i32, _: f64) -> bool { false }
        fn cc_sort(&self, _: Clip) {}
        fn notes(&self, c: Clip) -> Vec<HNote> { self.take.notes(c) }
        fn clip_ppq(&self, _: Clip, qn: f64) -> Option<f64> { Some(qn * 960.0) }
    }

    #[test]
    fn the_layer_follows_the_edit() {
        let t = take(&[ev(0, &[0x90, 60, 100]), ev(240, &[0x80, 60, 0]), ev(960, &[0x90, 62, 90]), ev(1920, &[0x80, 62, 0]),
                       ev(1920, &[0x90, 64, 80]), ev(2880, &[0x80, 64, 0]), ev(3840, &[0xB0, 123, 0])]);
        let h = Stored { take: t, ext: RefCell::new(HashMap::new()) };
        let clip = Clip(std::ptr::null_mut());
        // C4 a staccato quarter (written 960, plays 240); D4 a quarter played a little late (the
        // record 950); E4 with no record yet... it has one: a velocity of its own
        h.ext.borrow_mut().insert(WRITTEN_KEY.into(), "0:60:960:240".into());
        h.ext.borrow_mut().insert(LAYER_KEY.into(), "v1 0:60:960:100 950:62:960:90 1920:64:960:80".into());
        let mut s = Stages::default();
        let st = s.stage(&h, clip);
        // C4 moved a quarter later (still staccato: 240 played); D4 deleted; E4 a half note now
        let c = st.notes.iter().position(|n| n.pitch == 60).unwrap();
        st.set(c, None, None, Some(960.0), Some(1200.0), None, None, None, false);
        let d = st.notes.iter().position(|n| n.pitch == 62).unwrap();
        st.delete(d);
        let e = st.notes.iter().position(|n| n.pitch == 64).unwrap();
        st.set(e, None, None, None, Some(3840.0), None, None, Some(70), false);
        let st = s.take(clip).unwrap();
        let mut want = Intended::new();
        h.ext.borrow_mut().insert(WRITTEN_KEY.into(), "960:60:960:240".into());   // (the staccato map as the edit left it)
        update_layer(&h, clip, &st, &want);
        assert_eq!(h.ext.borrow()[LAYER_KEY], "v1 960:60:960:100 1920:64:1920:70", "moved with its written length; deleted; resized");
        // an added note, and an edit meaning a written length of its own (a played tweak kept)
        let mut s = Stages::default();
        s.insert(&h, clip, false, false, 2880.0, 3000.0, None, 67, Some(64), false);
        let st = s.take(clip).unwrap();
        want.insert("2880:67".into(), serde_json::from_str(r#"{"len": 480}"#).unwrap());
        update_layer(&h, clip, &st, &want);
        let lay = h.ext.borrow()[LAYER_KEY].clone();
        assert!(lay.contains(" 2880:67:480:64"), "{lay}");
    }
}
