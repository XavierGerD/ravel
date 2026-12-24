//! The notes' selection set and read (score/edit.lua's E.selected, E.select, E.keep_chord_note,
//! E.toggle_select, E.clear_selection), stage 3's selection step (docs/HOSTS.md): on a take's
//! stage where an edit has one (notes.rs: the Lua makes it first, as its own calls would, its
//! notation lanes' view touched), else on the take itself through the host, as edit.lua's
//! `reaper` table does: its selected notes enumerated, each note read as it's asked for.
//!
//! The Lua's step for step: the selected notes in the takes' order, then Lua's sort by start and
//! pitch (equal ones as it leaves them); a note's selection written only where it changes, each
//! counted, a note asked for that isn't there counted too (its MIDI_SetNote does nothing).

use std::collections::{HashMap, HashSet};

use score_host::{Clip, Host};

use crate::edits::VOICE_KEY;
use crate::notes::Stages;
use crate::util::lua_sort;

/// a selected note (E.selected's): its take (by its place in the takes given), index, ticks,
/// pitch, channel, velocity and place in quarter notes
#[derive(Debug, Clone, PartialEq)]
pub struct Row { pub t: usize, pub index: usize, pub s: f64, pub e: f64, pub pitch: i64, pub chan: i64, pub vel: i64, pub qs: f64, pub qe: f64 }

#[derive(Clone)]
struct N { sel: bool, s: f64, e: f64, chan: i64, pitch: i64, vel: i64 }

/// the takes' notes: their stages, else the takes themselves (their selected notes enumerated,
/// each read as asked for, as the Lua's MIDI_EnumSelNotes and MIDI_GetNote do)
pub struct Picks<'a> {
    h: &'a dyn Host,
    stages: &'a mut Stages,
}

impl<'a> Picks<'a> {
    pub fn new(h: &'a dyn Host, stages: &'a mut Stages) -> Self { Picks { h, stages } }

    /// the selected notes' indices, in order
    fn sel_list(&self, clip: Clip) -> Vec<usize> {
        if let Some(st) = self.stages.get(clip) { return st.notes.iter().enumerate().filter(|(_, n)| n.sel).map(|(i, _)| i).collect() }
        match self.h.selected_notes(clip) {
            Some(v) => v.into_iter().filter_map(|i| usize::try_from(i).ok()).collect(),
            None => self.h.notes(clip).iter().enumerate().filter(|(_, n)| n.selected).map(|(i, _)| i).collect(),
        }
    }
    fn note(&self, clip: Clip, i: i64) -> Option<N> {
        if let Some(st) = self.stages.get(clip) {
            let n = usize::try_from(i).ok().and_then(|i| st.notes.get(i))?;
            return Some(N { sel: n.sel, s: n.s, e: n.e, chan: n.chan as i64, pitch: n.pitch as i64, vel: n.vel as i64 })
        }
        let n = self.h.note(clip, i32::try_from(i).ok()?)?;
        Some(N { sel: n.selected, s: n.start, e: n.end, chan: n.chan as i64, pitch: n.pitch as i64, vel: n.vel as i64 })
    }
    /// a take's notes (start, pitch, channel), its stage's where it has one
    fn all(&self, clip: Clip) -> Vec<(f64, i64, i64)> {
        match self.stages.get(clip) {
            Some(st) => st.notes.iter().map(|n| (n.s, n.pitch as i64, n.chan as i64)).collect(),
            None => self.h.notes(clip).iter().map(|n| (n.start, n.pitch as i64, n.chan as i64)).collect(),
        }
    }
    /// where each note (take, index) ends as written, in QN (edits::written_end)
    pub fn written_ends(&self, refs: &[(Clip, i64)]) -> Result<Vec<f64>, String> {
        refs.iter().map(|&(clip, i)| {
            let n = self.note(clip, i).ok_or("selection: no such note")?;
            let e = crate::edits::written_end(self.h, clip, || self.all(clip), n.s, n.e, n.pitch, n.chan);
            self.h.clip_qn(clip, e).ok_or_else(|| "selection: no QN".to_string())
        }).collect()
    }
    /// whether a note is selected in the takes
    pub fn any(&self, takes: &[Clip]) -> bool { takes.iter().any(|&t| !self.sel_list(t).is_empty()) }
    /// the selected notes' places in a take
    pub fn chosen(&self, clip: Clip) -> Vec<i64> { self.sel_list(clip).into_iter().map(|i| i as i64).collect() }
    fn is_sel(&self, clip: Clip, i: i64) -> bool { self.note(clip, i).is_some_and(|n| n.sel) }
    /// MIDI_SetNote of the selection alone, not sorted
    fn set(&mut self, clip: Clip, i: i64, sel: bool) {
        let Ok(i) = usize::try_from(i) else { return };
        match self.stages.get_mut(clip) {
            Some(st) => { st.set(i, Some(sel), None, None, None, None, None, None, true); }
            None => { if let Ok(i) = i32::try_from(i) { self.h.note_select(clip, i, sel); } }
        }
    }
    /// MIDI_SelectAll: the stage's notes, then the take's own (its CCs too)
    fn select_all(&mut self, clip: Clip, sel: bool) {
        if let Some(st) = self.stages.get_mut(clip) { st.select_all(sel) }
        self.h.select_all(clip, sel);
    }

    /// E.selected: the selected notes in time order, and whether every one is in voice 2 (None: none)
    pub fn selected(&mut self, takes: &[Clip]) -> (Vec<Row>, Option<bool>) {
        let mut out = Vec::new();
        let mut all2 = None;
        for (t, &clip) in takes.iter().enumerate() {
            let v2 = voice2_of(self.h, clip);
            for index in self.sel_list(clip) {
                let Some(n) = self.note(clip, index as i64) else { continue };
                let qs = self.h.clip_qn(clip, n.s).unwrap_or(0.0);
                let qe = self.h.clip_qn(clip, n.e).unwrap_or(0.0);
                all2 = Some(all2 != Some(false) && v2(n.s, n.chan, n.pitch));
                out.push(Row { t, index, s: n.s, e: n.e, pitch: n.pitch, chan: n.chan, vel: n.vel, qs, qe });
            }
        }
        lua_sort(&mut out, |a, b| if a.qs != b.qs { a.qs < b.qs } else { a.pitch < b.pitch });
        (out, all2)
    }

    /// E.select: the notes (take, index) selected, the others in the takes unselected unless
    /// additive; how many notes changed
    pub fn select(&mut self, takes: &[Clip], refs: &[(Clip, i64)], additive: bool) -> usize {
        let mut changed = 0;
        if !additive {
            let want: HashSet<(usize, i64)> = refs.iter().map(|&(c, i)| (c.0 as usize, i)).collect();
            for &clip in takes {
                for i in self.sel_list(clip).into_iter().map(|i| i as i64) {
                    if !want.contains(&(clip.0 as usize, i)) { self.set(clip, i, false); changed += 1 }
                }
            }
        }
        for &(clip, i) in refs {
            if !self.is_sel(clip, i) { self.set(clip, i, true); changed += 1 }
        }
        changed
    }

    /// E.keep_chord_note: of each selected chord (a take's notes of one voice starting together),
    /// only its k-th note from the top stays selected, a chord of fewer notes none; how many
    /// notes changed
    pub fn keep_chord_note(&mut self, takes: &[Clip], k: i64) -> usize {
        let (rows, _) = self.selected(takes);
        let mut order: Vec<(usize, i64, bool)> = Vec::new();
        let mut chords: HashMap<(usize, i64, bool), Vec<Row>> = HashMap::new();
        let mut voices: HashMap<usize, Box<dyn Fn(f64, i64, i64) -> bool>> = HashMap::new();
        for n in rows {
            let clip = takes[n.t];
            let v2 = voices.entry(clip.0 as usize).or_insert_with(|| Box::new(voice2_of(self.h, clip)));
            let key = (clip.0 as usize, (n.s + 0.5).floor() as i64, v2(n.s, n.chan, n.pitch));
            if !chords.contains_key(&key) { order.push(key) }
            chords.entry(key).or_default().push(n);
        }
        let mut keep = Vec::new();
        for key in order {
            let c = chords.get_mut(&key).expect("made above");
            lua_sort(c, |a, b| a.pitch > b.pitch);
            if k >= 1 { if let Some(n) = c.get(k as usize - 1) { keep.push((takes[n.t], n.index as i64)) } }
        }
        self.select(takes, &keep, false)
    }

    /// E.toggle_select
    pub fn toggle(&mut self, clip: Clip, i: i64) {
        let sel = self.is_sel(clip, i);
        self.set(clip, i, !sel);
    }

    /// E.clear_selection
    pub fn clear(&mut self, takes: &[Clip]) {
        for &clip in takes { self.select_all(clip, false) }
    }
}

/// is a note of the take (start s, channel c, pitch p) in voice 2? (edit.lua's voice2_of)
fn voice2_of(h: &dyn Host, clip: Clip) -> impl Fn(f64, i64, i64) -> bool {
    let list = [b" ".as_slice(), &h.clip_get_bytes(clip, VOICE_KEY).unwrap_or_default(), b" "].concat();
    move |s, c, p| {
        let k = format!(" {}:{p} ", (s + 0.5).floor() as i64).into_bytes();
        crate::layer::second(c) || list.windows(k.len()).any(|w| w == k.as_slice())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use score_host::{Cc, Note};

    struct Fake { notes: RefCell<Vec<Note>>, voice: String }
    impl Host for Fake {
        fn clip_get(&self, _: Clip, k: &str) -> Option<String> { (k == VOICE_KEY).then(|| self.voice.clone()) }
        fn clip_set(&self, _: Clip, _: &str, _: &str) -> bool { false }
        fn midi_hash(&self, _: Clip) -> Option<String> { None }
        fn ccs(&self, _: Clip) -> Vec<Cc> { Vec::new() }
        fn cc_insert(&self, _: Clip, _: &Cc) -> bool { false }
        fn cc_delete(&self, _: Clip, _: i32) -> bool { false }
        fn cc_set_shape(&self, _: Clip, _: i32, _: i32, _: f64) -> bool { false }
        fn cc_sort(&self, _: Clip) {}
        fn notes(&self, _: Clip) -> Vec<Note> { self.notes.borrow().clone() }
        fn clip_qn(&self, _: Clip, ppq: f64) -> Option<f64> { Some(ppq / 960.0) }
        fn note_select(&self, _: Clip, i: i32, sel: bool) -> bool {
            match self.notes.borrow_mut().get_mut(i as usize) { Some(n) => { n.selected = sel; true } None => false }
        }
        fn select_all(&self, _: Clip, sel: bool) { for n in self.notes.borrow_mut().iter_mut() { n.selected = sel } }
    }
    fn note(sel: bool, s: f64, chan: i32, pitch: i32) -> Note {
        Note { selected: sel, muted: false, start: s, end: s + 240.0, chan, pitch, vel: 90 }
    }
    fn sels(f: &Fake) -> Vec<bool> { f.notes.borrow().iter().map(|n| n.selected).collect() }

    #[test]
    fn selected_selects_and_keeps() {
        let f = Fake { notes: RefCell::new(vec![note(true, 0.0, 0, 60), note(true, 0.0, 0, 64), note(false, 240.0, 0, 62),
                                                note(true, 480.0, 1, 67), note(true, 480.0, 0, 55)]), voice: "480:55".into() };
        let take = Clip(8 as *mut _);
        let mut stages = Stages::default();
        let mut p = Picks::new(&f, &mut stages);
        let (rows, all2) = p.selected(&[take]);
        assert_eq!(rows.iter().map(|r| r.pitch).collect::<Vec<_>>(), vec![60, 64, 55, 67]);
        assert_eq!(all2, Some(false));
        // (the top note of each chord: 64 at 0, 67 at 480 in voice 2 with 55)
        assert_eq!(p.keep_chord_note(&[take], 1), 2);
        assert_eq!(sels(&f), vec![false, true, false, true, false]);
        let mut p = Picks::new(&f, &mut stages);
        assert_eq!(p.select(&[take], &[(take, 2), (take, 2), (take, 9)], true), 2);
        assert_eq!(sels(&f), vec![false, true, true, true, false]);
        p.toggle(take, 1);
        p.clear(&[take]);
        assert_eq!(sels(&f), vec![false; 5]);
    }

    #[test]
    fn staged_takes_change_their_stage() {
        let f = Fake { notes: RefCell::new(vec![note(true, 0.0, 0, 60), note(false, 240.0, 0, 62)]), voice: String::new() };
        let take = Clip(8 as *mut _);
        let mut stages = Stages::default();
        stages.stage(&f, take);
        assert_eq!(Picks::new(&f, &mut stages).select(&[take], &[(take, 1)], false), 2);
        assert_eq!(sels(&f), vec![true, false]);                      // (the take as it was)
        assert_eq!(stages.get(take).unwrap().notes.iter().map(|n| n.sel).collect::<Vec<_>>(), vec![false, true]);
        let mut p = Picks::new(&f, &mut stages);
        assert_eq!(p.selected(&[take]).0.iter().map(|r| (r.t, r.index, r.pitch, r.qs, r.qe)).collect::<Vec<_>>(), vec![(0, 1, 62, 0.25, 0.5)]);
        assert_eq!((p.any(&[take]), p.chosen(take)), (true, vec![1]));
    }
}
