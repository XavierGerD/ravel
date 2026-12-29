//! Beams and stems (was Score
//! Editor.lua's flip_stems, beam_notes, note_screen_y and set_beam_screen_ends): the selected notes'
//! stems turned to their other side (X), their beams and flags as far from the notes there as they
//! were; the notes of a beam, and where a beam's ends and its notes are drawn on their page line.
//! A drag of a beam's height past its notes turns them with the same (lifts.rs).

use std::collections::{HashMap, HashSet};

use score_host::{Clip, Track};
use serde_json::json;

use crate::deletes::height_keys;
use crate::desk::Edits;
use crate::edits;
use crate::layout::{Layout, MarkRec};
use crate::model::Staff;
use crate::pages::{Pages, System};
use crate::query;
use crate::render::Fold;
use crate::track;
use crate::writes;

/// how near a beam's end has to come to its place (pixels)
const NEAR: f64 = 0.001;

/// the score as it's drawn, in staff spaces: on pages, each line's staves where it has them, down
/// from the pages' top; without pages, as laid out
pub(crate) struct Drawn<'a> { pub lay: &'a Layout, pub staves: &'a [Staff], pub pages: Option<&'a Pages> }

impl<'a> Drawn<'a> {
    /// the line showing x
    pub fn line(&self, x: f64) -> Option<&'a System> {
        let list = &self.pages?.systems;
        list.iter().find(|sy| x < sy.xb).or(list.last())
    }
    /// ...and how its staves are moved on it (none: they aren't)
    pub fn fold(&self, x: f64) -> Option<Fold> { Fold::of(self.line(x)?, self.lay) }
    fn tick(&self, i: usize) -> i64 { let (si, r) = self.lay.hits[i].ev; self.staves[si].ev(r).tick }
    fn stem(&self, i: usize) -> Option<&'static str> { let (si, r) = self.lay.hits[i].ev; self.staves[si].ev(r).stem }
    /// hit i's middle
    pub fn middle(&self, i: usize) -> (f64, f64) { let h = &self.lay.hits[i]; ((h.x1 + h.x2) / 2.0, (h.y1 + h.y2) / 2.0) }
    /// how far down hit i's notehead is on a line with these staves moved
    pub fn note_y(&self, i: usize, sy: Option<&System>, fold: Option<&Fold>) -> f64 {
        let h = &self.lay.hits[i];
        let crossed = self.staves[h.ev.0].ev(h.ev.1).cross.unwrap_or(0);
        let up = fold.and_then(|f| f.staff_dy(usize::try_from(h.staff as i64 + crossed - 1).ok()?)).unwrap_or(0.0);
        sy.map_or(0.0, |s| s.y) + self.middle(i).1 - up
    }
    /// how far down end k (0-based) of a beam or a flag's stem is drawn
    pub fn end_y(&self, m: &MarkRec, k: usize) -> f64 {
        let ends = m.anchors.as_deref().unwrap_or(&[]);
        let (Some(&x), Some(&y)) = (ends.get(2 * k), ends.get(2 * k + 1)) else { return 0.0 };
        let Some(sy) = self.line(x) else { return y };
        sy.y + (y - self.end_up(m, k, Fold::of(sy, self.lay).as_ref()))
    }
    /// how far up end k of a beam or a flag's stem is drawn on a line with these staves moved
    pub fn end_up(&self, m: &MarkRec, k: usize, fold: Option<&Fold>) -> f64 {
        let (Some(f), Some(&[a, b, ..])) = (fold, m.bm.as_deref()) else { return self.up(m, fold) };
        let (a, b) = (f.smooth(a), f.smooth(b));         // (across the staves: each end where its middle goes)
        a + (b - a) * (k as f64 / (m.anchors.as_ref().map_or(0, Vec::len) / 2).saturating_sub(1).max(1) as f64)
    }
    /// how far up a marking is drawn there: with its staff
    pub fn up(&self, m: &MarkRec, fold: Option<&Fold>) -> f64 {
        fold.and_then(|f| f.staff_dy(self.mark_staff(m)?)).unwrap_or(0.0)
    }
    /// how far down a point of a marking laid out at (x, y) is drawn: moved with its staff
    pub fn mark_y(&self, m: &MarkRec, x: f64, y: f64) -> f64 {
        let Some(sy) = self.line(x) else { return y };
        sy.y + (y - self.up(m, Fold::of(sy, self.lay).as_ref()))
    }
    /// the staff (0-based) a marking is drawn with (none: a tempo marking, one of no staff): its own, but
    /// a beam's or a flag's when its notes all cross to the other
    pub fn mark_staff(&self, m: &MarkRec) -> Option<usize> {
        let own = m.staff.filter(|_| m.kind != "tempo")?.checked_sub(1)?;
        Some(if matches!(m.kind, "beam" | "flag") && m.bm.is_none() { self.drawn_on(m) } else { own })
    }
    /// the staff (0-based) a beam or a flag is drawn on: the other one, when its notes all cross to it
    fn drawn_on(&self, m: &MarkRec) -> usize {
        let staff = m.staff.unwrap_or(1);
        let first = query::first_note(self.lay, self.staves, staff, m.tick, m.voice.unwrap_or(1));
        let crossed = first.map_or(0, |i| { let (si, r) = self.lay.hits[i].ev; self.staves[si].ev(r).cross.unwrap_or(0) });
        (staff as i64 + crossed - 1).max(0) as usize
    }

    /// a beam's notes, or a flag's (places among the layout's hits)
    pub fn notes_of(&self, m: &MarkRec) -> Vec<usize> {
        let (Some(staff), Some(tick)) = (m.staff, m.tick) else { return vec![] };
        let voice = m.voice.unwrap_or(1);
        let at = query::notes(self.lay, self.staves, &json!({ "ids": true, "staff": staff, "tick": tick, "voice": voice }));
        if m.kind == "flag" { return at }
        let group = |i: usize| { let (si, r) = self.lay.hits[i].ev; self.staves[si].ev(r).beam_group };
        let Some(beam) = at.first().and_then(|&i| group(i)) else { return vec![] };
        if let Some(t2) = m.t2 {
            // (a beam across barlines: its chords drawn with it, to its last there)
            let notes = query::notes(self.lay, self.staves, &json!({ "ids": true, "staff": staff, "voice": voice, "t1": tick, "t2": t2, "t2_in": true }));
            return self.in_beam(at[0], notes)
        }
        let Some(end) = self.lay.mticks.iter().find(|t| tick >= t.0 as f64 && tick < (t.0 + t.1) as f64).map(|t| t.0 + t.1) else { return vec![] };
        let mut notes = query::notes(self.lay, self.staves, &json!({ "ids": true, "staff": staff, "voice": voice, "t1": tick, "t2": end }));
        notes.retain(|&i| group(i) == Some(beam));
        notes
    }
    /// a beam's notes, across every barline it goes over (on a page line after this one too); a flag's
    pub fn beam_notes(&self, m: &MarkRec) -> Vec<usize> {
        let notes = self.notes_of(m);
        let (Some(&first), Some(_), Some(staff)) = (notes.first(), m.t2.filter(|_| m.kind == "beam"), m.staff) else { return notes };
        let all = query::notes(self.lay, self.staves, &json!({ "ids": true, "staff": staff, "voice": m.voice.unwrap_or(1) }));
        self.in_beam(first, all)
    }
    /// those of notes under the beam of hit i's chord
    fn in_beam(&self, i: usize, mut notes: Vec<usize>) -> Vec<usize> {
        let (si, r) = self.lay.hits[i].ev;
        let chain: HashSet<crate::model::EvRef> = self.staves[si].beam_of(r).into_iter().collect();
        notes.retain(|&j| { let (s, r) = self.lay.hits[j].ev; s == si && chain.contains(&r) });
        notes
    }
    /// the first and last ticks of notes
    fn span(&self, notes: &[usize]) -> (i64, i64) {
        notes.iter().map(|&i| self.tick(i)).fold((i64::MAX, i64::MIN), |(a, b), t| (a.min(t), b.max(t)))
    }
    pub fn chord(&self, i: usize) -> (i64, Option<&'static str>) { (self.tick(i), self.stem(i)) }
}

/// the beam flags that put the chords of the notes `picked` (hits) under one beam: each note of a chord
/// its flag ("j" joined to the chord before, "b" broken from it, "" neither), but a note tied into
/// (its flags are its first piece's); by staff and voice
fn together(lay: &Layout, staves: &[Staff], picked: &HashSet<usize>) -> Vec<(usize, &'static str)> {
    use crate::layout::Sel;
    use crate::model::EvRef;
    // (each chord's notes that take a flag)
    let mut own: HashMap<(usize, EvRef), Vec<usize>> = HashMap::new();
    for (i, h) in lay.hits.iter().enumerate() {
        let Sel::Note(si, r, k) = h.note else { continue };
        let n = &staves[si].ev(r).notes[k];
        if !n.tie_end && n.id.is_some() && !staves[si].ev(r).cue { own.entry((si, r)).or_default().push(i) }
    }
    let mut voices: HashMap<(usize, i64), Vec<EvRef>> = HashMap::new();
    for &i in picked {
        let (si, r) = lay.hits[i].ev;
        if !own.contains_key(&(si, r)) { continue }
        let list = voices.entry((si, staves[si].ev(r).voice.unwrap_or(1))).or_default();
        if !list.contains(&r) { list.push(r) }
    }
    let mut out = Vec::new();
    let mut put = |si: usize, r: EvRef, flag: &'static str| { for &i in &own[&(si, r)] { out.push((i, flag)) } };
    let mut keys: Vec<(usize, i64)> = voices.keys().copied().collect();
    keys.sort();
    for key in keys {
        let si = key.0;
        let mut list = voices.remove(&key).unwrap();
        list.sort_by_key(|&r| (staves[si].ev(r).tick, r.mi, r.ei));
        let (first, last) = (list[0], list[list.len() - 1]);
        if list.len() == 1 { put(si, first, ""); continue }
        // (where a chord is under its beam now: the beam's chords, its place among them)
        let beam = |r: EvRef| { let b = staves[si].beam_of(r); let k = b.iter().position(|&c| c == r); (b, k) };
        let (_, k) = beam(first);
        put(si, first, if k.is_some_and(|k| k > 0) { "b" } else { "" });
        for &r in &list[1..] { put(si, r, "j") }
        let (b, k) = beam(last);
        if let Some(&after) = k.and_then(|k| b.get(k + 1)).filter(|a| !list.contains(a) && own.contains_key(&(si, **a))) { put(si, after, "b") }
    }
    out
}

/// a beam or a flag, to be found again once the score is laid out again
#[derive(Clone, Debug)]
pub(crate) struct Which { kind: &'static str, staff: Option<usize>, tick: Option<f64>, label: Option<String>, voice: i64 }
impl Which {
    pub fn of(m: &MarkRec) -> Which { Which { kind: m.kind, staff: m.staff, tick: m.tick, label: m.label.clone(), voice: m.voice.unwrap_or(1) } }
    /// its place in a layout
    pub fn find(&self, lay: &Layout) -> Option<usize> {
        lay.marks.iter().position(|m| m.kind == self.kind && m.staff == self.staff && m.tick == self.tick && m.label == self.label && m.voice.unwrap_or(1) == self.voice)
    }
}

/// a beam or a flag to be turned over: where its ends go, where they were, their chords' stems then
struct Flip { which: Which, to: Vec<f64>, was: Vec<f64>, stems: Vec<Option<&'static str>> }

impl Edits<'_> {
    pub(crate) fn drawn(&mut self) -> Drawn<'_> {
        let a = self.desk.act();
        Drawn { lay: a.lay, staves: a.staves, pages: a.pages.filter(|_| a.shown && a.ed.page) }
    }

    /// notes of the score (places among the layout's hits) as their takes' own: the takes, and each
    /// note's take among them, its index there and what `of` says of it (the last said of it); one whose
    /// take is gone left out
    pub(crate) fn refs(&mut self, notes: &[(usize, &'static str)]) -> (Vec<Clip>, Vec<(usize, usize, Vec<u8>)>) {
        let ids: Vec<(String, i64, &str)> = {
            let a = self.desk.act();
            notes.iter().filter_map(|&(i, v)| { let id = query::note_id(a.lay, a.staves, i)?; Some((id.take.to_string(), id.index, v)) }).collect()
        };
        let mut takes: Vec<Clip> = Vec::new();
        let mut named: HashMap<String, Option<usize>> = HashMap::new();
        let mut out: Vec<(usize, usize, Vec<u8>)> = Vec::new();
        for (name, index, v) in ids {
            let t = *named.entry(name).or_insert_with_key(|n| {
                let c = self.desk.take_named(n)?;
                Some(takes.iter().position(|&t| t == c).unwrap_or_else(|| { takes.push(c); takes.len() - 1 }))
            });
            let (Some(t), Ok(index)) = (t, usize::try_from(index)) else { continue };
            match out.iter_mut().find(|r| (r.0, r.1) == (t, index)) { Some(r) => r.2 = v.into(), None => out.push((t, index, v.into())) }
        }
        (takes, out)
    }
    /// notes' stems one way each ("u", "d"), by their chords' flags
    pub(crate) fn turn(&mut self, takes: &[Clip], refs: &[(usize, usize, Vec<u8>)]) -> Result<(), String> {
        if refs.is_empty() { return Ok(()) }
        self.edit(takes, &[], |h, env, _| edits::set_beam_stems(h, env, takes, refs)).map(|_| ())
    }

    /// the ends of the marking at place i (a beam, a flag) put where they're drawn that far down, by
    /// their heights kept with their staff
    pub(crate) fn put_ends(&mut self, i: usize, to: &[f64]) -> Result<(), String> {
        let (staff, moves) = {
            let d = self.drawn();
            let m = &d.lay.marks[i];
            let fold = m.anchors.as_ref().and_then(|a| d.fold(*a.first()?));
            let moves: Vec<(String, f64)> = height_keys(m).into_iter().zip(to).enumerate().map(|(k, (key, &to))| {
                let by = to - d.end_y(m, k);
                let by = match (&fold, m.bm.as_ref().and_then(|b| b.get(k))) {
                    (Some(f), Some(&mid)) => f.unsmooth(mid - f.smooth(mid) + by) - mid,
                    _ => by,
                };
                (key, by)
            }).collect();
            (m.staff, moves)
        };
        let s = self.staff(staff).ok_or("stems: a beam of no track's")?;
        let mut a = self.desk.act();
        let kept = track::mark_offsets(a.h, s.track, &s.key("marks_dy"));
        for (key, by) in moves {
            let was = kept.iter().find(|e| e.0 == key.as_bytes()).map_or(0.0, |e| e.1.f());
            let plan = writes::set_mark_offset(a.h, s.track, &s.key("marks_dy"), key.as_bytes(), Some(was + by));
            a.write_track(s.track, &plan);
        }
        Ok(())
    }

    /// The selected notes' stems to their other side (X), and every note's of a beam with one of
    /// them. Their beams and flags are turned over with them: each end as far from its chord on the
    /// other side as it was on this one, not where the score would put it there. (A height moved
    /// past the other's default stays so, and X again puts it back.)
    pub(crate) fn flip_stems(&mut self) -> Result<bool, String> {
        self.on_notes(|d, takes, notes| {
            let heads = d.heads(takes, notes);
            let picked: HashSet<usize> = heads.values().flatten().copied().collect();
            let mut tracks: Vec<Track> = { let h = d.desk.act().h; notes.iter().filter_map(|n| h.clip_track(takes[n.t])).collect() };
            let (up, flips, beamed) = {
                let v = d.drawn();
                // (the chords drawn with their stems up: the others go up)
                let up: Vec<(usize, Vec<u8>)> = notes.iter().filter(|n| heads.get(&(n.t, n.index)).and_then(|h| h.first()).is_some_and(|&i| v.stem(i) == Some("up")))
                    .map(|n| (n.t, edits::look_key(n.s, n.chan))).collect();
                let (mut flips, mut beamed) = (Vec::new(), Vec::new());
                for m in v.lay.marks.iter().filter(|m| m.kind == "beam" || m.kind == "flag") {
                    let notes = v.notes_of(m);
                    let all = v.beam_notes(m);
                    if !all.iter().any(|i| picked.contains(i)) { continue }
                    // (a beam goes one way whole, across the barlines and page lines it goes over too: its
                    // notes not selected turn too, or a stem of theirs set by hand would hold it back)
                    if m.kind == "beam" { beamed.extend(all.iter().map(|&i| (i, if v.stem(i) == Some("up") { "d" } else { "u" }))) }
                    let (first, last) = v.span(&notes);
                    let mut f = Flip { which: Which::of(m), to: vec![], was: vec![], stems: vec![] };
                    for k in 0..m.anchors.as_ref().map_or(0, |a| a.len() / 2) {
                        let tick = if k == 0 { first } else { last };
                        let (mut top, mut bottom, mut stem) = (f64::INFINITY, f64::NEG_INFINITY, None);
                        for &i in notes.iter().filter(|&&i| v.tick(i) == tick) {
                            let x = v.middle(i).0;
                            let y = v.note_y(i, v.line(x), v.fold(x).as_ref());
                            (top, bottom, stem) = (top.min(y), bottom.max(y), v.stem(i));
                        }
                        let y = v.end_y(m, k);
                        f.was.push(y);
                        f.to.push(top + bottom - y);
                        f.stems.push(stem);
                    }
                    flips.push(f);
                }
                (up, flips, beamed)
            };
            let (beam_takes, refs) = d.refs(&beamed);
            for f in &flips { if let Some(s) = d.staff(f.which.staff) { tracks.push(s.track) } }
            d.undo("flip stems", |d| {
                d.edit(takes, &[], |h, env, _| edits::set_look(h, env, takes, b"stem", Some(b"flip"), &up))?;
                if flips.is_empty() { return Ok(()) }
                d.turn(&beam_takes, &refs)?;
                // (a beam reaches past its last stem: on a line with staves moved its ends come where they
                // go in a few steps, each on the score as laid out then)
                for _ in 0..8 {
                    d.lay_out(&tracks)?;
                    let mut moved = false;
                    for f in &flips { moved |= d.turn_over(f)? }
                    if !moved { break }
                }
                Ok(())
            })
        })
    }
    /// The selected notes under one beam: each voice's chords joined to the one before, across the
    /// barlines and the takes they're in too; a chord beamed before its first one broken from it, as is
    /// the one beamed after its last (its beam goes on without them). One chord: its beam's flags taken
    /// off, as the score would beam it
    pub(crate) fn beam_together(&mut self) -> Result<bool, String> {
        self.on_notes(|d, takes, notes| {
            let picked: HashSet<usize> = d.heads(takes, notes).values().flatten().copied().collect();
            let looks = { let v = d.drawn(); together(v.lay, v.staves, &picked) };
            let (looks_takes, refs) = d.refs(&looks);
            d.undo("beaming", |d| d.edit(&looks_takes, &[], |h, env, _| edits::set_beam_looks(h, env, &looks_takes, &refs)).map(|_| ()))
        })
    }

    /// a beam or a flag, its stems turned, put where it goes; whether it wasn't there yet
    fn turn_over(&mut self, f: &Flip) -> Result<bool, String> {
        let sp = self.desk.act().ed.sp;
        let (i, to) = {
            let v = self.drawn();
            let Some(i) = f.which.find(v.lay) else { return Ok(false) };
            let m = &v.lay.marks[i];
            let notes = v.notes_of(m);
            let (first, last) = v.span(&notes);
            // (a tied note's pieces share its flag, but not the side their stems are on by
            // themselves: an end whose chord's didn't turn stays where it was)
            let to: Vec<f64> = (0..f.to.len()).map(|k| {
                let tick = if k == 0 { first } else { last };
                if notes.iter().any(|&n| v.tick(n) == tick && v.stem(n) == f.stems[k]) { f.was[k] } else { f.to[k] }
            }).collect();
            let off = to.iter().enumerate().map(|(k, y)| (y - v.end_y(m, k)).abs()).fold(0.0, f64::max);
            if off * sp <= NEAR { return Ok(false) }
            (i, to)
        };
        self.put_ends(i, &to)?;
        Ok(true)
    }
}
