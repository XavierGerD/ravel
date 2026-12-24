//! Each take's written layer kept in step with what of the MIDI is the score's (source.lua's
//! S.sync_layers, ported: docs/HOSTS.md, phase 3). A take the editor sees for the first time
//! gets one from its MIDI (as the score reads it now), or what the track's other takes wrote for
//! its notes (an item split off, or glued: see `adopt`); afterwards a note deleted in the MIDI
//! leaves it, one added there (or moved further than a 32nd) joins it as it is, a pitch changed
//! there is its pitch; the performance (exact length, small shifts, velocity, mute) stays as
//! written. Not while a take is recorded or open in the MIDI editor (it catches up after: a note
//! just drawn is often resized next), and only takes whose notes or layer changed. Not an undo
//! step: only the score's own record is written.

use std::collections::HashMap;

use score_host::{Clip, Host, Track};

use crate::layer;
use crate::notes::{self, Rec};

/// what a take keeps for the score (its written layer, spellings, staccato lengths, cross-staff
/// marks) and where its ppq are in the project (q0: the QN of ppq 0, ppqn: ppq per QN), to find
/// them in another take
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snap { pub q0: f64, pub ppqn: f64, pub layer: String, pub spell: String, pub written: String, pub cross: String }

const SPELL_KEY: &str = "ScoreEditor.spell";
const CROSS_KEY: &str = "ScoreEditor.cross";
const ORN_NOTES_KEY: &str = "ScoreEditor.ornnotes";

fn snapshot(h: &dyn Host, clip: Clip) -> Snap {
    let q0 = h.clip_qn(clip, 0.0).unwrap_or(0.0);
    let ppqn = h.clip_ppq(clip, q0 + 1.0).unwrap_or(960.0);
    let g = |k: &str| h.clip_get(clip, k).unwrap_or_default();
    Snap { q0, ppqn, layer: g(notes::LAYER_KEY), spell: g(SPELL_KEY), written: g(notes::WRITTEN_KEY), cross: g(CROSS_KEY) }
}

/// a note as the sync reads it (its key pitch: + 128 on voice 2's channel)
#[derive(Clone, Debug)]
struct N { muted: bool, s: f64, e: f64, pitch: i64, vel: i64 }

fn ints(tok: &str) -> Option<Vec<i64>> { tok.split(':').map(|x| x.parse().ok()).collect() }

/// A take with nothing written for its notes yet, but other takes of its track (or takes gone in
/// this same change) wrote them: REAPER gives an item split off another, or glued from others, a
/// copy of the MIDI but not the editor's data. What those wrote for notes of this take (the same
/// pitch, within tol of where it starts in the project) is moved into it: written records
/// (returned), and its spellings, staccato lengths and cross-staff marks when it has none.
fn adopt(h: &dyn Host, clip: Clip, t: &Snap, donors: &[&Snap], notes: &[N], tol: f64) -> Option<Vec<Rec>> {
    let mut starts: HashMap<i64, Vec<f64>> = HashMap::new();
    for n in notes { starts.entry(n.pitch).or_default().push(n.s); }
    let near = |ppq: f64, pitch: Option<i64>| match pitch {
        Some(p) => starts.get(&p).is_some_and(|v| v.iter().any(|&ns| (ns - ppq).abs() <= tol)),
        None => starts.values().flatten().any(|&ns| (ns - ppq).abs() <= tol),
    };
    let (mut recs, mut spell, mut written, mut cross) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for d in donors {
        let at = |ppq: f64| ((d.q0 + ppq / d.ppqn - t.q0) * t.ppqn + 0.5).floor();
        let len = |ppq: f64| (ppq * t.ppqn / d.ppqn + 0.5).floor();
        let f = |n: layer::Num| match n { layer::Num::I(v) => v as f64, layer::Num::F(v) => v };
        for r in layer::decode(d.layer.as_bytes()) {
            let (ps, pitch) = (at(f(r.s)), f(r.p) as i64);
            if near(ps, Some(pitch)) {
                recs.push(Rec { s: ps, p: pitch, len: len(f(r.len)), vel: r.vel.map(f), cuts: r.cuts.map(|c| c.into_iter().map(|x| len(f(x))).collect()) });
            }
        }
        for tok in d.spell.split_whitespace() {
            if let Some(v) = ints(tok).filter(|v| v.len() == 3) {
                let ps = at(v[0] as f64);
                if near(ps, Some(v[1])) { spell.push(format!("{}:{}:{}", ps as i64, v[1], v[2])); }
            }
        }
        for tok in d.written.split_whitespace() {
            if let Some(v) = ints(tok).filter(|v| v.len() == 4) {
                let ps = at(v[0] as f64);
                if near(ps, Some(v[1])) { written.push(format!("{}:{}:{}:{}", ps as i64, v[1], len(v[2] as f64) as i64, len(v[3] as f64) as i64)); }
            }
        }
        for tok in d.cross.split_whitespace() {
            if let Some(v) = ints(tok).filter(|v| v.len() == 2) {
                let ps = at(v[0] as f64);
                if near(ps, None) { cross.push(format!("{}:{}", ps as i64, v[1])); }
            }
        }
    }
    for (key, list, mine) in [(SPELL_KEY, &spell, &t.spell), (notes::WRITTEN_KEY, &written, &t.written), (CROSS_KEY, &cross, &t.cross)] {
        if !list.is_empty() && mine.is_empty() { h.clip_set(clip, key, &list.join(" ")); }
    }
    (!recs.is_empty()).then_some(recs)
}

/// what the sync keeps from one call to the next: each take's notes' hash and layer when last in
/// step, and each track's takes as they were (what a new take may adopt, from takes gone since)
#[derive(Default)]
pub struct Sync {
    synced: HashMap<usize, String>,
    seen: HashMap<usize, HashMap<usize, Snap>>,
}

impl Sync {
    /// a track's takes' written layers in step with their MIDI (`open`: the take open in the MIDI
    /// editor, left until it closes); how many were written
    pub fn track(&mut self, h: &dyn Host, track: Track, open: Option<Clip>) -> usize { self.track_linked(h, track, open, false, &|_| Vec::new()) }

    /// as `track`; `pull`: the MIDI's changes to a note's length and velocity are the score's too
    /// (the Link mode's Pull and Bidirectional, MIDI_PROFILES.md step 5), by the 32nd rule: the
    /// MIDI length rounded to the nearest 32nd, as what the editor wrote (its own shortening, the
    /// staccato map's) is, stays performance; rounded to another value, that value is the written
    /// length (the note keeps its exact MIDI length as performance); a velocity crosses as it is
    /// With `pull` the take open in the MIDI editor is followed too, live: its lengths come across
    /// anyway (a note being drawn then resized reads as its final length), so the score needn't
    /// wait for the editor to close.
    /// (ks: a clip's profile's keyswitch pitches: its notes there aren't the score's, nor the
    /// editor's keyswitch notes, crate::keyswitch)
    pub fn track_linked(&mut self, h: &dyn Host, track: Track, open: Option<Clip>, pull: bool, ks: &dyn Fn(Clip) -> Vec<i64>) -> usize {
        let open = if pull { None } else { open };
        let takes = h.track_clips(track);
        let mut snaps: HashMap<usize, Snap> = HashMap::new();
        for &c in &takes { snaps.insert(c.0 as usize, snapshot(h, c)); }
        let mut now_snaps = snaps.clone();
        let tid = track.0 as usize;
        let gone: Vec<Snap> = self.seen.get(&tid).map(|m| m.iter().filter(|(k, _)| !snaps.contains_key(k)).map(|(_, s)| s.clone()).collect()).unwrap_or_default();
        let mut wrote = 0;
        for &take in &takes {
            if Some(take) == open { continue; }
            let id = take.0 as usize;
            let hash = h.notes_hash(take).unwrap_or_default();
            let snap = &snaps[&id];
            if self.synced.get(&id).map(String::as_str) == Some(&format!("{hash}|{}", snap.layer)) { continue; }
            let all = h.notes(take);
            let mut orn: std::collections::HashSet<String> = h.clip_get(take, ORN_NOTES_KEY).unwrap_or_default().split_whitespace().map(str::to_owned).collect();
            orn.extend(crate::keyswitch::written(h, take));
            let ks_pitches = ks(take);
            // (an ornament's notes, a keyswitch's: not the score's)
            let notes: Vec<N> = all.iter().filter(|n| !orn.contains(&format!("{}:{}", (n.start + 0.5).floor() as i64, n.pitch)) && !ks_pitches.contains(&(n.pitch as i64)))
                .map(|n| N { muted: n.muted, s: n.start, e: n.end, pitch: layer::kp(n.pitch as i64, n.chan as i64), vel: n.vel as i64 }).collect();
            let tol = notes::tolerance(h, take);
            let recs = if !snap.layer.is_empty() {
                notes::read_layer(h, take)
            } else if !all.is_empty() {
                let mut donors: Vec<&Snap> = takes.iter().filter(|&&o| o != take).map(|o| &snaps[&(o.0 as usize)]).filter(|s| !s.layer.is_empty()).collect();
                donors.extend(gone.iter().filter(|g| !g.layer.is_empty()));
                if donors.is_empty() { None } else { adopt(h, take, snap, &donors, &notes, tol) }
            } else { None };
            let wmap = notes::staccato_map(h, take);
            let human = crate::edits::humanize::given(h, take);
            let written_len = |n: &N| match wmap.get(&format!("{}:{}", (n.s + 0.5).floor() as i64, n.pitch)) {
                Some(&(w, p)) if ((n.e - n.s) - p).abs() < 1.0 => w,
                _ => n.e - n.s,
            };
            if let Some(recs) = recs {
                let keys: Vec<(f64, i64)> = recs.iter().map(|r| (r.s, r.p)).collect();
                let nk: Vec<(f64, i64)> = notes.iter().map(|n| (n.s, n.pitch)).collect();
                let m = layer::match_records(&keys, &nk, tol);
                let mut out = Vec::new();
                for (k, n) in notes.iter().enumerate() {
                    match m[k] {
                        Some(ri) => {
                            let r = &recs[ri];
                            let mut rec = Rec { s: r.s, p: n.pitch, len: r.len, vel: r.vel, cuts: r.cuts.clone() };
                            if pull {
                                // (what the editor wrote for it: its staccato map's played length, else its written one)
                                let wrote = match wmap.get(&format!("{}:{}", (n.s + 0.5).floor() as i64, n.pitch)) { Some(&(_, p)) => p, None => r.len };
                                // (to the nearest 32nd, as a written value: the same as what was
                                // written, performance; another, the score's)
                                let round = |x: f64| ((x / tol).round() * tol).max(tol);
                                let played = round(n.e - n.s);
                                if played != round(wrote) { rec.len = played; rec.cuts = None; }
                                // (a velocity Humanize gave: performance too)
                                if human.get(&format!("{}:{}", (n.s + 0.5).floor() as i64, n.pitch)) != Some(&n.vel) { rec.vel = Some(n.vel as f64); }
                            }
                            out.push(rec)
                        }
                        None if !n.muted => out.push(Rec { s: n.s, p: n.pitch, len: written_len(n), vel: Some(n.vel as f64), cuts: None }),
                        None => {}
                    }
                }
                notes::write_layer(h, take, &out);
                wrote += 1;
            } else if !all.is_empty() {
                let out: Vec<Rec> = notes.iter().filter(|n| !n.muted)
                    .map(|n| Rec { s: n.s, p: n.pitch, len: written_len(n), vel: Some(n.vel as f64), cuts: None }).collect();
                notes::write_layer(h, take, &out);
                wrote += 1;
            }
            let now = h.clip_get(take, notes::LAYER_KEY).unwrap_or_default();
            self.synced.insert(id, format!("{hash}|{now}"));
            now_snaps.insert(id, snapshot(h, take));         // (the others still adopt from it as it was)
        }
        self.seen.insert(tid, now_snaps);
        wrote
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use score_host::{Cc, Note};
    use std::cell::RefCell;

    // one track, one clip at the project's start (960 ticks a quarter)
    struct One { notes: RefCell<Vec<Note>>, ext: RefCell<HashMap<String, String>> }
    impl Host for One {
        fn clip_get(&self, _: Clip, k: &str) -> Option<String> { self.ext.borrow().get(k).cloned().filter(|v| !v.is_empty()) }
        fn clip_set(&self, _: Clip, k: &str, v: &str) -> bool { self.ext.borrow_mut().insert(k.into(), v.into()); true }
        fn midi_hash(&self, _: Clip) -> Option<String> { None }
        fn ccs(&self, _: Clip) -> Vec<Cc> { Vec::new() }
        fn cc_insert(&self, _: Clip, _: &Cc) -> bool { false }
        fn cc_delete(&self, _: Clip, _: i32) -> bool { false }
        fn cc_set_shape(&self, _: Clip, _: i32, _: i32, _: f64) -> bool { false }
        fn cc_sort(&self, _: Clip) {}
        fn notes(&self, _: Clip) -> Vec<Note> { self.notes.borrow().clone() }
        fn notes_hash(&self, _: Clip) -> Option<String> { Some(format!("{:?}", self.notes.borrow())) }
        fn clip_qn(&self, _: Clip, ppq: f64) -> Option<f64> { Some(ppq / 960.0) }
        fn clip_ppq(&self, _: Clip, qn: f64) -> Option<f64> { Some(qn * 960.0) }
        fn track_clips(&self, _: Track) -> Vec<Clip> { vec![Clip(1 as *mut std::ffi::c_void)] }
    }
    fn note(s: f64, e: f64, pitch: i32, vel: i32) -> Note { Note { selected: false, muted: false, start: s, end: e, chan: 0, pitch, vel } }

    #[test]
    fn the_layer_in_step_with_the_midi() {
        let h = One { notes: RefCell::new(vec![note(0.0, 960.0, 60, 100), note(960.0, 1920.0, 62, 90)]), ext: RefCell::new(HashMap::new()) };
        let (t, c) = (Track(std::ptr::null_mut()), Clip(1 as *mut std::ffi::c_void));
        let mut s = Sync::default();
        assert_eq!(s.track(&h, t, None), 1);
        assert_eq!(h.ext.borrow()[notes::LAYER_KEY], "v1 0:60:960:100 960:62:960:90", "seeded from the MIDI");
        assert_eq!(s.track(&h, t, None), 0, "nothing changed: nothing done");
        // the first note made longer by an 8th, the second's velocity changed (the piano roll)
        h.notes.borrow_mut()[0].end = 1440.0;
        h.notes.borrow_mut()[1].vel = 70;
        s.track(&h, t, None);
        assert_eq!(h.ext.borrow()[notes::LAYER_KEY], "v1 0:60:960:100 960:62:960:90", "not pulled: performance");
        h.notes.borrow_mut()[0].end = 1450.0;      // (changed again, the sync to look again)
        s.track_linked(&h, t, None, true, &|_| Vec::new());
        assert_eq!(h.ext.borrow()[notes::LAYER_KEY], "v1 0:60:1440:100 960:62:960:70", "pulled: the length to the nearest 32nd, and the velocity");
        // rounding to what was written (1000 long: a quarter to the nearest 32nd): performance
        h.notes.borrow_mut()[1].end = 1960.0;
        s.track_linked(&h, t, None, true, &|_| Vec::new());
        assert!(h.ext.borrow()[notes::LAYER_KEY].ends_with(" 960:62:960:70"));
        // the take open in the MIDI editor: followed live when pulled, else left until it closes
        h.notes.borrow_mut()[0].end = 1920.0;
        s.track_linked(&h, t, Some(c), true, &|_| Vec::new());
        assert!(h.ext.borrow()[notes::LAYER_KEY].starts_with("v1 0:60:1920:"), "pulled: open, followed");
        // a note deleted in the MIDI leaves the layer
        h.notes.borrow_mut().remove(1);
        s.track(&h, t, Some(c));
        assert!(h.ext.borrow()[notes::LAYER_KEY].contains(":62:"), "not pulled, open: left");
        s.track(&h, t, None);
        assert_eq!(h.ext.borrow()[notes::LAYER_KEY], "v1 0:60:1920:100");
    }
}
