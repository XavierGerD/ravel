//! What the editor keeps of the host's data between readings (docs/HOSTS.md phase 7 step 2; was
//! score/source.lua's): a take's Score Editor data, kept while the host can't have changed it; the
//! score's content key (what the frame compares to know whether to read the score again); a
//! track's data; the measures and tempo markings worked out last.
//!
//! "Can't have changed it": the host's change count (`Host::change_count`) is still the one at
//! which everything kept was read (`known`), carried on through the editor's own changes: its
//! undo steps (undo.rs tells: a step opened with nothing changed since, closed with the count
//! then) and its writes of a take's or a track's data, which mark that take or track read again
//! (`mark`). Anything
//! else moves the count (an undo, the piano roll, another script): a new generation, everything
//! read again once in it.

use crate::history::SECTION;
use crate::layout::Tempo;
use crate::model::Measure;
use crate::tempo;
use score_host::{Clip, Host, Track};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

/// a take's data the editor reads (what its content key is made of)
pub const TAKE_DATA: [&str; 20] = ["layer", "spell", "written", "cross", "voice", "grace", "notation", "ornament", "ornnotes",
    "ksnotes", "mark_repeats", "clefs", "clefs_upper", "clefs_lower", "ottava", "ottava_upper", "ottava_lower", "custom_marks",
    "lanes", "lanes_gen"];
/// a track's data the score's content key is made of
const TRACK_KEY: [&str; 26] = ["key", "clef", "clef_upper", "clef_lower", "clefs", "clefs_upper", "clefs_lower", "hidden", "group",
    "slurs", "slurs_upper", "slurs_lower", "slurs_flip", "slurs_upper_flip", "slurs_lower_flip", "gap",
    "ottava", "ottava_upper", "ottava_lower", "lyrics", "marks_dy", "marks_dy_upper", "marks_dy_lower",
    "dynamics_staff", "pins_text", "cues"];
/// the project's data the score's content key is made of
const PROJECT_KEY: [&str; 12] = ["repeats", "part", "unmeasured", "keys", "view", "tempo_text", "tempo_beats", "line_gaps", "score_key", "bar_widths",
    "bar_numbers", "bar_numbers_dy"];

fn id(p: *mut std::ffi::c_void) -> usize { p as usize }

#[derive(Debug, Default)]
pub struct Reads {
    /// a change count at which everything kept is the host's (None: nothing read yet)
    known: Option<i64>,
    /// the generation of what's kept, and the count it started at
    gen: u64,
    gen_count: Option<i64>,
    /// a step of the editor's own is open, and whether what's kept was the host's when it opened
    open: bool,
    clean: bool,
    gen_clean: bool,
    /// takes and tracks the editor wrote since they were last read
    wrote: HashSet<usize>,
    /// a take's data as last read: (its generation, its values)
    data: HashMap<usize, (u64, Vec<Vec<u8>>)>,
    /// the takes written since the notation lanes' edit began (marked again when it ends)
    staged: HashSet<usize>,
    /// the bars and tempo markings last worked out, and what from
    bars: Option<(BarsKey, Vec<Measure>, Vec<Tempo>)>,
}
/// what the bars and tempo markings are worked out from: the tempo map, where the music ends, the
/// stored tempo texts and beats
type BarsKey = (Option<(f64, i32, Vec<[f64; 7]>)>, f64, [Vec<u8>; 2]);

impl Reads {
    fn count(h: &dyn Host) -> Option<i64> { h.change_count() }

    /// everything kept read as of now (the score collected)
    pub fn collected(&mut self, h: &dyn Host) { self.known = Self::count(h) }

    /// a step of the editor's own opened (undo.rs)
    pub fn step_opened(&mut self, h: &dyn Host) {
        let c = Self::count(h);
        self.open = true;
        self.clean = c.is_some() && c == self.known;
        self.gen_clean = c.is_some() && c == self.gen_count;
    }
    /// ...and closed: what's kept stays good if it was when it opened
    pub fn step_closed(&mut self, h: &dyn Host) {
        let c = Self::count(h);
        self.open = false;
        if self.clean { self.known = c }
        if self.gen_clean { self.gen_count = c }
    }

    /// a take or track written by the editor (`before`: the change count before the write): read
    /// again; outside a step, what's kept stays good, its generation too
    pub fn mark(&mut self, h: &dyn Host, obj: *mut std::ffi::c_void, before: Option<i64>) {
        self.wrote.insert(id(obj));
        if !self.open && before.is_some() {
            if before == self.known { self.known = Self::count(h) }
            if before == self.gen_count { self.gen_count = Self::count(h) }
        }
    }
    /// a take written by one of the core's writers: it and its track, and kept for the notation
    /// lanes' edit's end
    pub fn mark_take(&mut self, h: &dyn Host, take: Clip, before: Option<i64>) {
        if take.0.is_null() { return }
        self.staged.insert(id(take.0));
        self.mark(h, take.0, before);
        if let Some(tr) = h.clip_track(take) { self.mark(h, tr.0, before) }
    }
    /// the notation lanes' edit began: its takes from now on
    pub fn lanes_begin(&mut self) { self.staged.clear() }
    /// ...and ended (its takes written now): every take written since it began, marked again
    pub fn lanes_end(&mut self, h: &dyn Host, before: Option<i64>) {
        let staged: Vec<usize> = self.staged.drain().collect();
        for t in staged {
            let take = Clip(t as *mut _);
            self.mark(h, take.0, before);
            if let Some(tr) = h.clip_track(take) { self.mark(h, tr.0, before) }
        }
    }
    /// the written layers synced on a track (some written): the track and each of its takes
    pub fn mark_track_takes(&mut self, h: &dyn Host, track: Track, before: Option<i64>) {
        self.mark(h, track.0, before);
        for (_, c) in h.track_items(track) { self.mark(h, c.0, before) }
    }

    /// a take's Score Editor data (TAKE_DATA), as last read while that's still the host's
    pub fn take_data(&mut self, h: &dyn Host, take: Clip) -> &[Vec<u8>] {
        let c = Self::count(h);
        if !(self.known.is_some() && c == self.known) && self.gen_count != c {
            self.gen += 1;
            self.gen_count = c;
        }
        let k = id(take.0);
        let fresh = self.data.get(&k).is_some_and(|d| d.0 == self.gen) && !self.wrote.contains(&k);
        if !fresh {
            let vals = TAKE_DATA.iter().map(|key| h.clip_get_bytes(take, &format!("ScoreEditor.{key}")).unwrap_or_default()).collect();
            self.data.insert(k, (self.gen, vals));
            self.wrote.remove(&k);
        }
        &self.data[&k].1
    }
    /// a take's data as one text (its content key's part): each value as <length>:<bytes>
    pub fn take_text(&mut self, h: &dyn Host, take: Clip) -> Vec<u8> {
        let mut out = Vec::new();
        for v in self.take_data(h, take) {
            out.extend_from_slice(v.len().to_string().as_bytes());
            out.push(b':');
            out.extend_from_slice(v);
        }
        out
    }


    /// the score's bars, up to `last` (the tick its music ends at: its notes and items), and its
    /// tempo markings up to the end of these: worked out again only when the tempo map, the tick
    /// or the stored tempo texts changed
    pub fn bars(&mut self, h: &dyn Host, last: f64) -> Result<(Vec<Measure>, Vec<Tempo>), String> {
        let stored = |k| h.project_get_bytes(SECTION, k).unwrap_or_default();
        let key: BarsKey = (h.tempo_map(), last, [stored("tempo_text"), stored("tempo_beats")]);
        if self.bars.as_ref().is_none_or(|b| b.0 != key) {
            self.bars = None;
            let measures = tempo::measures(h, last)?;
            let end = measures.last().map(|m| (m.start + m.len) as f64).ok_or("tempo: no bars")?;
            let marks = tempo::tempo_marks(h, end)?.iter().map(tempo::Mark::drawn).collect();
            self.bars = Some((key, measures, marks));
        }
        let (_, measures, marks) = self.bars.as_ref().unwrap();
        Ok((measures.clone(), marks.clone()))
    }

    /// What the score is made of, as one text: the shown tracks (`tracks`, in order), their names,
    /// folders and Score Editor data, their items and takes (the MIDI's hash, the take's data), the
    /// tempo map and the project's settings. The change count also moves for what doesn't change
    /// the score (faders, selections...): the same text, no new reading.
    pub fn content_key(&mut self, h: &dyn Host, tracks: &[Track]) -> Vec<u8> {
        let mut o: Vec<u8> = Vec::new();
        fn part(o: &mut Vec<u8>, b: &[u8]) { o.extend_from_slice(b); o.push(b'|') }
        let map = h.tempo_map();
        part(&mut o, format!("{:?}", map.as_ref().map(|m| m.0)).as_bytes());
        for &tr in tracks {
            part(&mut o, h.track_guid(tr).unwrap_or_default().as_bytes());
            part(&mut o, &h.track_name_bytes(tr).unwrap_or_default());
            let parent = h.track_parent(tr);
            part(&mut o, parent.and_then(|p| h.track_guid(p)).unwrap_or_default().as_bytes());
            if let Some(p) = parent { part(&mut o, &h.track_name_bytes(p).unwrap_or_default()) }
            for k in TRACK_KEY { part(&mut o, &h.track_get_bytes(tr, &format!("ScoreEditor.{k}")).unwrap_or_default()) }
            for it in h.items(tr).unwrap_or_default() {
                let mut s = String::new();
                let _ = write!(s, "{:.6}/{:.6}/{}", it.pos, it.len, it.mute as i64);
                part(&mut o, s.as_bytes());
                if let Some((take, true)) = it.take {
                    part(&mut o, h.midi_hash(take).unwrap_or_default().as_bytes());
                    let t = self.take_text(h, take);
                    part(&mut o, &t);
                }
            }
        }
        if let Some((_, _, markers)) = &map {
            for m in markers { part(&mut o, format!("{m:?}").as_bytes()) }
        }
        for k in PROJECT_KEY { part(&mut o, &h.project_get_bytes(SECTION, k).unwrap_or_default()) }
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// a host whose take data is counted when read, and whose change count moves on each write
    #[derive(Default)]
    struct Fake { count: Cell<i64>, data: RefCell<HashMap<String, Vec<u8>>>, reads: Cell<usize> }
    impl Host for Fake {
        fn clip_get(&self, _: Clip, _: &str) -> Option<String> { None }
        fn clip_get_bytes(&self, c: Clip, k: &str) -> Option<Vec<u8>> {
            self.reads.set(self.reads.get() + 1);
            self.data.borrow().get(&format!("{}/{k}", c.0 as usize)).cloned()
        }
        fn clip_set(&self, c: Clip, k: &str, v: &str) -> bool {
            self.data.borrow_mut().insert(format!("{}/{k}", c.0 as usize), v.as_bytes().to_vec());
            self.count.set(self.count.get() + 1);
            true
        }
        fn midi_hash(&self, _: Clip) -> Option<String> { None }
        fn ccs(&self, _: Clip) -> Vec<score_host::Cc> { Vec::new() }
        fn cc_insert(&self, _: Clip, _: &score_host::Cc) -> bool { false }
        fn cc_delete(&self, _: Clip, _: i32) -> bool { false }
        fn cc_set_shape(&self, _: Clip, _: i32, _: i32, _: f64) -> bool { false }
        fn cc_sort(&self, _: Clip) {}
        fn change_count(&self) -> Option<i64> { Some(self.count.get()) }
    }
    const T: Clip = Clip(16 as *mut _);

    #[test]
    fn kept_while_the_host_cant_have_changed_it() {
        let (f, mut r) = (Fake::default(), Reads::default());
        f.clip_set(T, "ScoreEditor.voice", "2");
        r.collected(&f);
        assert_eq!(r.take_text(&f, T), r.take_text(&f, T));
        let n = f.reads.get();
        r.take_data(&f, T);
        assert_eq!(f.reads.get(), n, "kept");
        // (the editor's own write, outside a step: read again, what's kept stays good)
        let before = f.change_count();
        f.clip_set(T, "ScoreEditor.voice", "1");
        r.mark(&f, T.0, before);
        assert_eq!(r.take_data(&f, T)[4], b"1");
        let n = f.reads.get();
        r.take_data(&f, T);
        assert_eq!(f.reads.get(), n, "kept after the editor's write");
        // (a change from outside: a new generation, read again once)
        f.count.set(f.count.get() + 5);
        r.take_data(&f, T);
        assert!(f.reads.get() > n);
        let n = f.reads.get();
        r.take_data(&f, T);
        assert_eq!(f.reads.get(), n);
    }

    #[test]
    fn a_step_of_the_editors_keeps_what_was_kept() {
        let (f, mut r) = (Fake::default(), Reads::default());
        r.collected(&f);
        r.take_data(&f, T);
        r.step_opened(&f);
        let before = f.change_count();
        f.clip_set(T, "ScoreEditor.layer", "x");
        r.mark(&f, T.0, before);
        f.count.set(f.count.get() + 1);                  // (the step's own changes: the MIDI)
        r.step_closed(&f);
        assert_eq!(r.take_data(&f, T)[0], b"x");
        let n = f.reads.get();
        r.take_data(&f, T);
        assert_eq!(f.reads.get(), n, "the same generation after the step");
        // (a step opened after a change from outside: not carried on)
        f.count.set(f.count.get() + 1);
        r.step_opened(&f);
        r.step_closed(&f);
        r.take_data(&f, T);
        assert!(f.reads.get() > n);
    }

    /// a project in 4/4 at a tempo, one bar read counted
    #[derive(Default)]
    struct Timed { bpm: Cell<f64>, text: RefCell<String>, bars: Cell<usize> }
    impl Host for Timed {
        fn clip_get(&self, _: Clip, _: &str) -> Option<String> { None }
        fn clip_set(&self, _: Clip, _: &str, _: &str) -> bool { false }
        fn midi_hash(&self, _: Clip) -> Option<String> { None }
        fn ccs(&self, _: Clip) -> Vec<score_host::Cc> { Vec::new() }
        fn cc_insert(&self, _: Clip, _: &score_host::Cc) -> bool { false }
        fn cc_delete(&self, _: Clip, _: i32) -> bool { false }
        fn cc_set_shape(&self, _: Clip, _: i32, _: i32, _: f64) -> bool { false }
        fn cc_sort(&self, _: Clip) {}
        fn project_get_bytes(&self, _: &str, k: &str) -> Option<Vec<u8>> { self.project_get("", k).map(String::into_bytes) }
        fn project_get(&self, _: &str, k: &str) -> Option<String> { (k == "tempo_text").then(|| self.text.borrow().clone()) }
        fn measure(&self, i: i32) -> Option<(f64, f64, i32, i32)> {
            self.bars.set(self.bars.get() + 1);
            Some((4.0 * i as f64, 4.0 * (i + 1) as f64, 4, 4))
        }
        fn tempo_markers(&self) -> Option<Vec<(f64, bool)>> { Some(Vec::new()) }
        fn tempo_map(&self) -> Option<(f64, i32, Vec<[f64; 7]>)> { Some((self.bpm.get(), 4, Vec::new())) }
        fn qn_time(&self, q: f64) -> Option<f64> { Some(q * 60.0 / self.bpm.get()) }
    }

    #[test]
    fn the_bars_worked_out_again_only_when_what_theyre_made_from_changes() {
        let (f, mut r) = (Timed::default(), Reads::default());
        f.bpm.set(90.0);
        let (bars, marks) = r.bars(&f, 5000.0).unwrap();
        assert_eq!(bars.iter().map(|m| (m.start, m.len)).collect::<Vec<_>>(), vec![(0, 3840), (3840, 3840)], "up to the music's end");
        assert_eq!(marks.len(), 1);
        assert!((marks[0].qpm.unwrap() - 90.0).abs() < 1e-6);
        let n = f.bars.get();
        assert_eq!(r.bars(&f, 5000.0).unwrap(), (bars, marks));
        assert_eq!(f.bars.get(), n, "kept");
        assert_eq!(r.bars(&f, 0.0).unwrap().0.len(), 1, "at least one bar");
        f.bpm.set(60.0);
        assert!((r.bars(&f, 0.0).unwrap().1[0].qpm.unwrap() - 60.0).abs() < 1e-6, "the tempo changed");
        // (a rubato marked past the end isn't the score's; within it, it is)
        *f.text.borrow_mut() = "rubato:2.000000:2.000000:0.0000;rubato:9.000000:9.000000:0.0000;".into();
        let kinds: Vec<_> = r.bars(&f, 0.0).unwrap().1.into_iter().map(|m| (m.kind.unwrap(), m.tick)).collect();
        assert_eq!(kinds, vec![("metro".to_string(), 0.0), ("rubato".to_string(), 1920.0)]);
    }
}
