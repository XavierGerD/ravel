//! Each take's written layer kept in step with what of the MIDI is the score's (source.lua's
//! S.sync_layers, ported). A take the editor sees for the first time
//! gets one from its MIDI (as the score reads it now), or what the track's other takes wrote for
//! its notes (an item glued from others, or split off another with that one's data copied in that
//! one's ppq: see `adopt`, `KEEP_GONE`); afterwards a note deleted in the MIDI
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
/// them in another take; and which take it is (its lasting id: REAPER gives a take made as others
/// go, a glue's, the pointer of one of them); `more`: the rest it keeps by place, as `MORE` lists it
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snap { pub q0: f64, pub ppqn: f64, pub layer: String, pub spell: String, pub written: String, pub cross: String, pub id: String,
                  pub more: Vec<String> }

const SPELL_KEY: &str = "ScoreEditor.spell";
const CROSS_KEY: &str = "ScoreEditor.cross";
const ORN_NOTES_KEY: &str = "ScoreEditor.ornnotes";

/// where an entry of one of `MORE`'s keys has its place (ppq)
#[derive(Clone, Copy, PartialEq)]
enum Form {
    /// tokens "ppq..." for a note, where it starts
    Note,
    /// a note's ornament, "ppq:kind:a:b[:end]": a trill line's end a place too
    Ornament,
    /// a marking repeated, "cc:ppq"
    Repeat,
    /// a custom marking, "ppq|pitch|effect|label[|class]", ';' between them
    Mark,
}
/// the rest of what a take keeps by place, adopted as its written notes are: grace notes, looks (notehead, stem,
/// beam...), ornaments, the notes an ornament or a keyswitch plays, the velocities Humanize gave, voices, markings
/// repeated, custom markings. (The notation lanes keep their own copy, on the track: `crate::lanes::adopt`.)
const MORE: [(&str, Form); 9] = [("ScoreEditor.grace", Form::Note), ("ScoreEditor.notation", Form::Note), ("ScoreEditor.ornament", Form::Ornament),
    (ORN_NOTES_KEY, Form::Note), ("ScoreEditor.ksnotes", Form::Note), ("ScoreEditor.human", Form::Note), ("ScoreEditor.voice", Form::Note),
    ("ScoreEditor.mark_repeats", Form::Repeat), ("ScoreEditor.custom_marks", Form::Mark)];

fn snapshot(h: &dyn Host, clip: Clip) -> Snap {
    let q0 = h.clip_qn(clip, 0.0).unwrap_or(0.0);
    let ppqn = h.clip_ppq(clip, q0 + 1.0).unwrap_or(960.0);
    let g = |k: &str| h.clip_get(clip, k).unwrap_or_default();
    Snap { q0, ppqn, layer: g(notes::LAYER_KEY), spell: g(SPELL_KEY), written: g(notes::WRITTEN_KEY), cross: g(CROSS_KEY), id: h.clip_id(clip).unwrap_or_default(),
           more: MORE.iter().map(|(k, _)| g(k)).collect() }
}

/// a note as the sync reads it (its key pitch: + 128 on voice 2's channel)
#[derive(Clone, Debug)]
struct N { muted: bool, s: f64, e: f64, pitch: i64, vel: i64 }

fn ints(tok: &str) -> Option<Vec<i64>> { tok.split(':').map(|x| x.parse().ok()).collect() }

/// What other takes of a take's track (or takes gone from it lately) wrote for notes of this take (the same
/// pitch, within tol of where it starts in the project): written records (None: none), and its spellings,
/// staccato lengths and cross-staff marks, and the rest of what it keeps by place (`MORE`: for a note that
/// starts there, within a tick; a marking, in the take). REAPER gives an item glued from others a copy of the
/// MIDI but none of the editor's data, and an item split off another a copy of the MIDI from there on (its ppq
/// from its own start) with all the other's data as it was, in the other's ppq. `mine`: the take's own data
/// isn't its own (a split's copy): each key replaced by what's adopted, none if nothing is, and its notation
/// lanes dropped (they adopt from their backup, on the track); else each key is set only when it has none.
fn adopt(h: &dyn Host, clip: Clip, t: &Snap, donors: &[&Snap], here: &Here, tol: f64, mine: bool) -> Option<Vec<Rec>> {
    let a = adopted(t, donors, here, tol);
    let lists = [(SPELL_KEY, a.spell.join(" "), &t.spell), (notes::WRITTEN_KEY, a.written.join(" "), &t.written), (CROSS_KEY, a.cross.join(" "), &t.cross)];
    let more = MORE.iter().zip(&a.more).zip(&t.more).map(|((&(k, f), list), had)| (k, list.join(if f == Form::Mark { ";" } else { " " }), had));
    for (key, list, had) in lists.into_iter().chain(more) {
        if mine { if *had != list { h.clip_set(clip, key, &list); } }
        else if !list.is_empty() && had.is_empty() { h.clip_set(clip, key, &list); }
    }
    if mine {
        for k in [crate::lanes::KEY, crate::lanes::HASH_KEY, crate::lanes::GEN_KEY] { if h.clip_get(clip, k).is_some_and(|v| !v.is_empty()) { h.clip_set(clip, k, ""); } }
    }
    (!a.recs.is_empty()).then_some(a.recs)
}
/// a take as `adopt` finds places in it: its notes as the sync reads them, where all its MIDI's notes start
/// (sorted), where it is (its item's start and end, in its ppq)
struct Here { notes: Vec<N>, starts: Vec<f64>, span: (f64, f64) }
/// what `adopt` takes from the donors, in the take's ppq (`more`: `MORE`'s, in its order)
struct Adopted { recs: Vec<Rec>, spell: Vec<String>, written: Vec<String>, cross: Vec<String>, more: Vec<Vec<String>> }
/// a donor's entries of a key (`form`) at their places in the take (`to`): those for a note of the take (`note`:
/// where the one that starts there starts) or, a marking, in it (`inside`)
fn moved(text: &str, form: Form, to: &dyn Fn(f64) -> f64, note: &dyn Fn(f64) -> Option<i64>, inside: &dyn Fn(f64) -> bool) -> Vec<String> {
    let mut out = Vec::new();
    match form {
        Form::Note | Form::Ornament => for tok in text.split_whitespace() {
            let n = tok.char_indices().position(|(i, c)| !(c.is_ascii_digit() || (i == 0 && c == '-'))).unwrap_or(tok.len());
            let Some(s) = tok[..n].parse::<f64>().ok().and_then(|p| note(to(p))) else { continue };
            let mut rest = tok[n..].to_string();
            if form == Form::Ornament {
                let mut f: Vec<String> = rest.split(':').map(str::to_owned).collect();
                if let Some(e) = f.get_mut(4).filter(|e| !e.is_empty()) {
                    let Ok(p) = e.parse::<f64>() else { continue };
                    *e = ((to(p) + 0.5).floor() as i64).to_string();
                }
                rest = f.join(":");
            }
            out.push(format!("{s}{rest}"));
        },
        Form::Repeat => for tok in text.split_whitespace() {
            let Some((cc, p)) = tok.split_once(':') else { continue };
            let Ok(p) = p.parse::<f64>() else { continue };
            if inside(to(p)) { out.push(format!("{cc}:{:.3}", to(p))); }
        },
        Form::Mark => for rec in text.split(';').filter(|r| !r.is_empty()) {
            let Some((p, rest)) = rec.split_once('|') else { continue };
            let Ok(p) = p.parse::<f64>() else { continue };
            if inside(to(p)) { out.push(format!("{:.3}|{rest}", to(p))); }
        },
    }
    out
}
fn adopted(t: &Snap, donors: &[&Snap], here: &Here, tol: f64) -> Adopted {
    let notes = &here.notes;
    let mut starts: HashMap<i64, Vec<f64>> = HashMap::new();
    for n in notes { starts.entry(n.pitch).or_default().push(n.s); }
    let near = |ppq: f64, pitch: Option<i64>| match pitch {
        Some(p) => starts.get(&p).is_some_and(|v| v.iter().any(|&ns| (ns - ppq).abs() <= tol)),
        None => starts.values().flatten().any(|&ns| (ns - ppq).abs() <= tol),
    };
    let (mut recs, mut spell, mut written, mut cross) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut more = vec![Vec::new(); MORE.len()];
    // (a note's start within a tick, the nearest; a place in the take, from its start to its end)
    let note = |ppq: f64| {
        let i = here.starts.partition_point(|&s| s < ppq - 1.0);
        here.starts[i..].iter().take_while(|&&s| s <= ppq + 1.0).min_by(|a, b| (*a - ppq).abs().total_cmp(&(*b - ppq).abs())).map(|&s| (s + 0.5).floor() as i64)
    };
    let inside = |ppq: f64| ppq >= here.span.0 - 0.5 && ppq < here.span.1;
    for d in donors {
        let at = |ppq: f64| ((d.q0 + ppq / d.ppqn - t.q0) * t.ppqn + 0.5).floor();
        let to = |ppq: f64| (d.q0 + ppq / d.ppqn - t.q0) * t.ppqn;
        for ((_, form), (text, list)) in MORE.iter().zip(d.more.iter().zip(more.iter_mut())) { list.extend(moved(text, *form, &to, &note, &inside)); }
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
    Adopted { recs, spell, written, cross, more }
}

/// how many notes have a written record of their own pitch within reach (as match_records pairs them first)
fn fits(recs: &[Rec], notes: &[N], reach: f64) -> usize {
    let keys: Vec<(f64, i64)> = recs.iter().map(|r| (r.s, r.p)).collect();
    let nk: Vec<(f64, i64)> = notes.iter().map(|n| (n.s, n.pitch)).collect();
    layer::match_records(&keys, &nk, reach).iter().zip(&nk).filter(|(m, n)| m.is_some_and(|i| keys[i].1 == n.1)).count()
}

/// how many of a track's syncs a take gone from it is kept for, to adopt from: REAPER's timer runs the editor
/// while an action is still under way (a glue: its items gone a sync before the item glued from them is there)
const KEEP_GONE: u32 = 8;

/// what the sync keeps from one call to the next: each take's notes' hash and layer when last in
/// step, each track's takes as they were, and those gone from it lately, with how many more of its
/// syncs they're kept for (what a new take may adopt)
#[derive(Default)]
pub struct Sync {
    synced: HashMap<usize, String>,
    seen: HashMap<usize, HashMap<usize, Snap>>,
    gone: HashMap<usize, Vec<(usize, Snap, u32)>>,
}

impl Sync {
    /// a track's takes' written layers in step with their MIDI (`open`: the take open in the MIDI
    /// editor, left until it closes); how many were written
    pub fn track(&mut self, h: &dyn Host, track: Track, open: Option<Clip>) -> usize { self.track_linked(h, track, open, false, &|_| Vec::new()) }

    /// as `track`; `pull`: the MIDI's changes to a note's length and velocity are the score's too
    /// (the Link mode's Pull and Bidirectional), by the 32nd rule: the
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
        // (the takes gone since the last sync, and those gone lately: none that's here again. A take at a
        // gone one's pointer is another)
        let here = |k: &usize, s: &Snap| snaps.get(k).is_some_and(|n| n.id == s.id);
        let mut gone = self.gone.remove(&tid).unwrap_or_default();
        if let Some(m) = self.seen.get(&tid) {
            for (&k, s) in m.iter().filter(|(k, s)| !here(k, s) && !s.layer.is_empty()) {
                gone.retain(|g| g.0 != k || g.1.id != s.id);
                gone.push((k, s.clone(), KEEP_GONE));
            }
        }
        gone.retain(|g| !here(&g.0, &g.1));
        let mut wrote = 0;
        for &take in &takes {
            if Some(take) == open { continue; }
            let id = take.0 as usize;
            let hash = h.notes_hash(take).unwrap_or_default();
            let snap = &snaps[&id];
            if self.synced.get(&id).map(String::as_str) == Some(&format!("{hash}|{}", snap.layer)) { continue; }
            let all = h.notes(take);
            let ks_pitches = ks(take);
            // (an ornament's notes, a keyswitch's: not the score's)
            let score_notes = || -> Vec<N> {
                let mut orn: std::collections::HashSet<String> = h.clip_get(take, ORN_NOTES_KEY).unwrap_or_default().split_whitespace().map(str::to_owned).collect();
                orn.extend(crate::keyswitch::written(h, take));
                all.iter().filter(|n| !orn.contains(&format!("{}:{}", (n.start + 0.5).floor() as i64, n.pitch)) && !ks_pitches.contains(&(n.pitch as i64)))
                    .map(|n| N { muted: n.muted, s: n.start, e: n.end, pitch: layer::kp(n.pitch as i64, n.chan as i64), vel: n.vel as i64 }).collect()
            };
            let notes = score_notes();
            let tol = notes::tolerance(h, take);
            let mut starts: Vec<f64> = all.iter().map(|n| n.start).collect();
            starts.sort_by(f64::total_cmp);
            let span = h.clip_span(take).map_or((f64::NEG_INFINITY, f64::INFINITY), |(a, b)| ((a - snap.q0) * snap.ppqn, (b - snap.q0) * snap.ppqn));
            let here = Here { notes, starts, span };
            let notes = &here.notes;
            let mut donors: Vec<&Snap> = takes.iter().filter(|&&o| o != take).map(|o| &snaps[&(o.0 as usize)]).filter(|s| !s.layer.is_empty()).collect();
            donors.extend(gone.iter().map(|g| &g.1));
            let recs = if !snap.layer.is_empty() {
                let own = notes::read_layer(h, take);
                // (a layer another take has too: this one's own (a copy of an item, in its own ppq), or a copy
                // of the one it was split off, in that one's: whichever fits its notes. A split item's notes
                // are where the other's written notes are in the project, a copy's where its own are. Of
                // several, the one that fits best, the first (leftmost) of those that fit as well: the
                // others may be copies too, in its ppq)
                if donors.iter().any(|d| d.layer == snap.layer) && !notes.is_empty() {
                    let reach = notes::reach(h, take);
                    let mine = fits(own.as_deref().unwrap_or(&[]), notes, reach);
                    let mut twins: Vec<&Snap> = donors.iter().copied().filter(|d| d.layer == snap.layer && (d.q0 - snap.q0).abs() > 1e-9).collect();
                    twins.sort_by(|a, b| a.q0.total_cmp(&b.q0));
                    let best = twins.iter().map(|d| (fits(&adopted(snap, &[d], &here, tol).recs, notes, reach), *d))
                        .fold(None, |b: Option<(usize, &Snap)>, (f, d)| if b.is_none_or(|b| f > b.0) { Some((f, d)) } else { b });
                    match best { Some((f, d)) if f > mine => adopt(h, take, snap, &[d], &here, tol, true), _ => own }
                } else { own }
            } else if !all.is_empty() {
                if donors.is_empty() { None } else { adopt(h, take, snap, &donors, &here, tol, false) }
            } else { None };
            // (again, with the ornaments' and keyswitches' notes it may have adopted)
            let notes = score_notes();
            let wmap = notes::staccato_map(h, take);
            let human = crate::edits::humanize::given(h, take);
            let written_len = |n: &N| match wmap.get(&format!("{}:{}", (n.s + 0.5).floor() as i64, n.pitch)) {
                Some(&(w, p)) if ((n.e - n.s) - p).abs() < 1.0 => w,
                _ => n.e - n.s,
            };
            if let Some(recs) = recs {
                let keys: Vec<(f64, i64)> = recs.iter().map(|r| (r.s, r.p)).collect();
                let nk: Vec<(f64, i64)> = notes.iter().map(|n| (n.s, n.pitch)).collect();
                let m = layer::match_records(&keys, &nk, notes::reach(h, take));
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
        for g in &mut gone { g.2 -= 1; }
        gone.retain(|g| g.2 > 0);
        if !gone.is_empty() { self.gone.insert(tid, gone); }
        wrote
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use score_host::{Cc, Note};
    use std::cell::RefCell;

    // one track, one clip at the project's start (960 ticks a quarter)
    struct One { notes: RefCell<Vec<Note>>, ext: RefCell<HashMap<String, String>>, guid: RefCell<String> }
    impl Host for One {
        fn clip_id(&self, _: Clip) -> Option<String> { Some(self.guid.borrow().clone()) }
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
        let h = One { notes: RefCell::new(vec![note(0.0, 960.0, 60, 100), note(960.0, 1920.0, 62, 90)]), ext: RefCell::new(HashMap::new()), guid: RefCell::new("{A}".into()) };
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

    #[test]
    fn a_glued_take_at_a_gone_one_s_pointer() {
        // (the second note written on the beat, played late)
        let h = One { notes: RefCell::new(vec![note(0.0, 960.0, 60, 100), note(990.0, 1900.0, 62, 90)]), ext: RefCell::new(HashMap::new()), guid: RefCell::new("{A}".into()) };
        h.ext.borrow_mut().insert(notes::LAYER_KEY.into(), "v1 0:60:960:100 960:62:960:90".into());
        let t = Track(std::ptr::null_mut());
        let mut s = Sync::default();
        s.track(&h, t, None);
        assert_eq!(h.ext.borrow()[notes::LAYER_KEY], "v1 0:60:960:100 960:62:960:90", "performance: as written");
        // (glued with the next item: a new take, at the old one's pointer, with none of its data)
        *h.guid.borrow_mut() = "{B}".into();
        h.ext.borrow_mut().clear();
        h.notes.borrow_mut().push(note(1920.0, 2880.0, 64, 80));
        s.track(&h, t, None);
        assert_eq!(h.ext.borrow()[notes::LAYER_KEY], "v1 0:60:960:100 960:62:960:90 1920:64:960:80", "the take gone's written notes adopted: the second on the beat still");
    }

    #[test]
    fn a_take_s_data_at_its_places_in_another() {
        // (a take split off another at its ppq 960: notes at 0 and 960 of its own, it ends at 3840 of its own)
        let to = |p: f64| p - 960.0;
        let note = |p: f64| [0.0, 960.0].iter().find(|&&s| (s - p).abs() <= 1.0).map(|&s| s as i64);
        let inside = |p: f64| (-0.5..3840.0).contains(&p);
        let m = |text: &str, form: Form| moved(text, form, &to, &note, &inside).join(if form == Form::Mark { ";" } else { " " });
        assert_eq!(m("960:a 1920:a 1500:a", Form::Note), "0:a 960:a", "grace flags: those for a note there");
        assert_eq!(m("960/2:u 1921:xd 0:d", Form::Note), "0/2:u 960:xd", "looks, voice 2's too: a tick off, the note's start");
        assert_eq!(m("960:76 1920:74:88", Form::Note), "0:76 960:74:88", "an ornament's or keyswitch's notes, Humanize's velocities");
        assert_eq!(m("960:tl:2:2:2880:1 1920:mo:2:2", Form::Ornament), "0:tl:2:2:1920:1 960:mo:2:2", "ornaments, a trill line's end");
        assert_eq!(m("15:960.000 24:4800.000 11:100.500", Form::Repeat), "15:0.000", "repeated markings: those in the take");
        assert_eq!(m("2880.000|77|none|x;-5.000|60||y;4000|61|sfz|a%3Bb|big", Form::Mark), "1920.000|77|none|x;3040.000|61|sfz|a%3Bb|big", "custom markings");
    }
}

