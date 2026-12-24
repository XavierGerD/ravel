//! The editor's undo (docs/HOSTS.md phase 7 step 1): its steps on `Host`, and what each keeps.
//! One place for what four Lua wrappers of REAPER's undo functions did (edit.lua's flags,
//! layout_history.lua's layout steps, the live MIDI's and the solo's tracks around a step that
//! keeps the tracks): the steps' nesting (only the outermost is the host's), what a step touched
//! (its flags), the layout's own steps (a layout setting written outside a step opens one, closed
//! by `flush` or the next point), the layout's mirror on the master track (history.rs), and the
//! tracks armed to be heard or soloed for playing, put back as they were around a step that keeps
//! the tracks' settings (else Ctrl+Z would arm or solo them for good, B25).
//!
//! The core's writes come here directly (an action's, desk.rs; a frame's, frame.rs); the tests' own edits
//! in Lua through tests/score_undo.lua (ScoreCore_Undo*).

use crate::history::{History, KEYS, SECTION, FIELD};
use crate::live::Live;
use crate::reads::Reads;
use score_host::{Host, Track};

/// what an undo step keeps (REAPER's flags): the tracks' settings and envelopes (the tempo map, a
/// track's stored data, the layout's mirror)
pub const TRACKS: i32 = 1;
/// the items (notes, CCs, a take's stored data)
pub const ITEMS: i32 = 4;
/// the project's stored data (its extension state)
pub const PROJECT: i32 = 8;
/// the whole project
pub const WHOLE: i32 = -1;

/// a track's stored data of the editor's: its key's prefix
const TRACK_PREFIX: &str = "ScoreEditor.";

#[derive(Debug, Default)]
pub struct Undo {
    /// the steps open (only the outermost is the host's)
    depth: u32,
    /// what the step open touched (TRACKS, PROJECT: ITEMS always), from the host's step's start
    touched: i32,
    /// a layout setting written in the step open (it keeps the tracks: the mirror)
    pending: bool,
    /// the step open is the layout's own, opened by a setting written outside any
    automatic: bool,
    /// the layout's own step's name
    label: &'static str,
    /// the layout's mirror (None until started: no layout steps before)
    history: Option<History>,
    /// the tracks soloed for playing: (the track, its solo as it was, while playing)
    soloed: Vec<(Track, f64, f64)>,
    /// what the editor keeps of the host's data (told when a step of its own opens and closes)
    pub reads: Reads,
}

impl Undo {
    /// the layout's mirror read into the project (else the project mirrored): its steps from now on
    pub fn start(&mut self, h: &dyn Host) -> Result<(), String> {
        self.history = Some(History::start(h)?);
        self.depth = 0;
        self.pending = false;
        self.automatic = false;
        Ok(())
    }

    pub fn depth(&self) -> u32 { self.depth }

    /// what the step open touched (its flags are ITEMS and these)
    pub fn touched(&self) -> i32 { self.touched }
    /// the step open touches these too (a write the Lua made, or the core's tempo map)
    pub fn touch(&mut self, flags: i32) { self.touched |= flags }

    /// what a step keeps: a layout setting written in it adds the tracks (its mirror)
    fn flags(&self, flags: i32) -> i32 { if self.pending { flags | TRACKS } else { flags } }

    /// the host's step opened
    fn open(&mut self, h: &dyn Host) {
        self.touched = 0;
        self.reads.step_opened(h);
        h.undo_begin();
    }


    /// a step opened (inside another: part of it)
    pub fn begin(&mut self, h: &dyn Host) {
        if self.depth == 0 && !self.automatic { self.open(h) }
        self.depth += 1;
    }

    /// the step open closed; the outermost: the host's, named, keeping what `flags` say (and the
    /// tracks, when a layout setting was written in it)
    pub fn end(&mut self, h: &dyn Host, live: &mut Live, name: &str, flags: i32) {
        self.depth = self.depth.saturating_sub(1);
        if self.depth > 0 { return }
        let f = self.flags(flags);
        self.keep(h, live, f, |h| h.undo_end(name, f));
        self.reads.step_closed(h);
        self.pending = false;
        self.automatic = false;
    }

    /// one step of what changed since the last (the layout's own step open: closed as it)
    pub fn point(&mut self, h: &dyn Host, live: &mut Live, name: &str, flags: i32) {
        let f = self.flags(flags);
        if self.automatic && self.depth == 0 {
            self.keep(h, live, f, |h| h.undo_end(name, f));
            self.reads.step_closed(h);
        } else {
            self.keep(h, live, f, |h| h.undo_point(name, f));
        }
        if self.depth == 0 {
            self.pending = false;
            self.automatic = false;
        }
    }

    /// the layout's own step, when one is open and nothing is inside it: closed (a drag's
    /// settings, once the mouse is up; closing)
    pub fn flush(&mut self, h: &dyn Host, live: &mut Live) {
        if self.automatic && self.depth == 0 {
            let name = format!("Score Editor: {}", if self.label.is_empty() { "layout" } else { self.label });
            self.keep(h, live, TRACKS, |h| h.undo_end(&name, TRACKS));
            self.reads.step_closed(h);
            self.pending = false;
            self.automatic = false;
        }
    }

    /// a step made: one that keeps the tracks' settings is taken with the tracks armed to be heard
    /// and soloed for playing as they were, armed and soloed again right after; one keeping only
    /// the items leaves them as they are (arming and soloing at every edit has the host work out
    /// its routing again)
    fn keep(&mut self, h: &dyn Host, live: &mut Live, flags: i32, step: impl FnOnce(&dyn Host)) {
        if flags != WHOLE && flags & TRACKS == 0 { return step(h) }
        live.undo_point(h, true);
        self.solo_set(h, false);
        step(h);
        live.undo_point(h, false);
        self.solo_set(h, true);
    }

    /// a layout setting (or a track's stored data, by its key) changed: in the step open, else in
    /// the layout's own, opened now
    fn change(&mut self, h: &dyn Host, key: &str) {
        if self.history.is_none() { return }
        if !self.pending {
            if self.depth == 0 {
                self.open(h);
                self.automatic = true;
            }
            self.label = match key {
                "line_gaps" => "staff and system spacing",
                "bar_widths" => "bar width",
                "transposition" => "instrument transposition",
                _ => "layout",
            };
        }
        self.pending = true;
    }

    /// the project's layout mirrored on the master track
    pub fn mirror(&mut self, h: &dyn Host) {
        if let Some(hs) = self.history.as_mut() { hs.mirror(h) }
    }

    /// a value the project keeps, written: a layout setting that changes is a layout step's (in
    /// the step open, else its own) and mirrored
    pub fn set_project(&mut self, h: &dyn Host, section: &str, key: &str, value: &[u8]) -> bool {
        self.touched |= PROJECT;
        let layout = section == SECTION && KEYS.contains(&key) && self.history.is_some();
        if !layout || h.project_get_bytes(section, key).unwrap_or_default() == value {
            return h.project_set_bytes(section, key, value);
        }
        self.change(h, key);
        let done = h.project_set_bytes(section, key, value);
        self.mirror(h);
        done
    }

    /// a track's stored data of the editor's (`key` past "ScoreEditor."), written: a change is a
    /// step's (in the one open, else its own), unless `quiet` (the editor's own bookkeeping: an
    /// existing project's instruments given their profile)
    pub fn set_track(&mut self, h: &dyn Host, track: Track, key: &str, value: &[u8], quiet: bool) -> bool {
        self.touched |= TRACKS;
        let full = format!("{TRACK_PREFIX}{key}");
        if !quiet && full != FIELD && h.track_get_bytes(track, &full).unwrap_or_default() != value {
            self.change(h, key);
        }
        let before = h.change_count();
        let done = h.track_set_bytes(track, &full, value);
        self.reads.mark(h, track.0, before);
        done
    }

    /// the key the score was found in, kept before the first note edit: its baseline, not a layout
    /// step (it mustn't make an edit of the items one that keeps the tracks)
    pub fn freeze_key(&mut self, h: &dyn Host, value: &[u8]) {
        if self.history.is_none() {
            self.set_project(h, SECTION, "score_key", value);
            return;
        }
        self.quiet(h, &vec![("score_key".into(), value.to_vec())])
    }
    /// layout settings written and mirrored, no step made or opened for them
    pub fn quiet(&mut self, h: &dyn Host, w: &crate::project::Writes) {
        self.touched |= PROJECT;
        for (k, v) in w { h.project_set_bytes(SECTION, k, v); }
        self.mirror(h);
    }
    /// no step open, no layout setting waiting for one
    pub fn settled(&self) -> bool { !self.pending && self.depth == 0 }

    /// after an undo or a redo (or another project): the mirror copied back into the project's
    /// settings; whether it was (never while a step is open or a layout setting waits for one)
    pub fn poll(&mut self, h: &dyn Host) -> bool {
        if self.pending || self.depth > 0 { return false }
        self.history.as_mut().is_some_and(|hs| hs.poll(h))
    }

    // ---- the tracks soloed for playing ----

    /// whether tracks are soloed for playing
    pub fn soloing(&self) -> bool { !self.soloed.is_empty() }
    /// none soloed for playing any more (as they were already: `solo_set(false)` first)
    pub fn solo_clear(&mut self) { self.soloed.clear() }
    /// a track soloed for playing: its solo as it was, and while playing
    pub fn solo_add(&mut self, track: Track, was: f64, playing: f64) { self.soloed.push((track, was, playing)) }
    /// the tracks soloed for playing (on), or as they were
    pub fn solo_set(&self, h: &dyn Host, on: bool) {
        for &(tr, was, playing) in &self.soloed {
            if h.track_valid(tr) { h.track_value_set(tr, "I_SOLO", if on { playing } else { was }); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// a host keeping its stored values and the undo calls made
    #[derive(Default)]
    struct Fake {
        proj: RefCell<HashMap<String, Vec<u8>>>,
        track: RefCell<HashMap<String, Vec<u8>>>,
        solo: RefCell<HashMap<usize, f64>>,
        log: RefCell<Vec<String>>,
    }
    impl Host for Fake {
        fn clip_get(&self, _: score_host::Clip, _: &str) -> Option<String> { None }
        fn clip_set(&self, _: score_host::Clip, _: &str, _: &str) -> bool { false }
        fn midi_hash(&self, _: score_host::Clip) -> Option<String> { None }
        fn ccs(&self, _: score_host::Clip) -> Vec<score_host::Cc> { Vec::new() }
        fn cc_insert(&self, _: score_host::Clip, _: &score_host::Cc) -> bool { false }
        fn cc_delete(&self, _: score_host::Clip, _: i32) -> bool { false }
        fn cc_set_shape(&self, _: score_host::Clip, _: i32, _: i32, _: f64) -> bool { false }
        fn cc_sort(&self, _: score_host::Clip) {}
        fn project_get_bytes(&self, s: &str, k: &str) -> Option<Vec<u8>> {
            self.proj.borrow().get(&format!("{s}/{k}")).filter(|v| !v.is_empty()).cloned()
        }
        fn project_set_bytes(&self, s: &str, k: &str, v: &[u8]) -> bool { self.proj.borrow_mut().insert(format!("{s}/{k}"), v.to_vec()); true }
        fn master_track(&self) -> Option<Track> { Some(Track(8 as *mut _)) }
        fn track_get_bytes(&self, t: Track, k: &str) -> Option<Vec<u8>> {
            self.track.borrow().get(&format!("{}/{k}", t.0 as usize)).filter(|v| !v.is_empty()).cloned()
        }
        fn track_set_bytes(&self, t: Track, k: &str, v: &[u8]) -> bool { self.track.borrow_mut().insert(format!("{}/{k}", t.0 as usize), v.to_vec()); true }
        fn track_value_set(&self, t: Track, key: &str, v: f64) -> bool {
            self.log.borrow_mut().push(format!("{key} {} {v}", t.0 as usize));
            self.solo.borrow_mut().insert(t.0 as usize, v);
            true
        }
        fn undo_begin(&self) { self.log.borrow_mut().push("begin".into()) }
        fn undo_end(&self, name: &str, flags: i32) { self.log.borrow_mut().push(format!("end {name} {flags}")) }
        fn undo_point(&self, name: &str, flags: i32) { self.log.borrow_mut().push(format!("point {name} {flags}")) }
    }
    fn log(f: &Fake) -> Vec<String> { std::mem::take(&mut *f.log.borrow_mut()) }

    #[test]
    fn nested_steps_are_one_and_keep_what_they_touched() {
        let (f, mut live) = (Fake::default(), Live::default());
        let mut u = Undo::default();
        u.start(&f).unwrap();
        u.touch(PROJECT);                                   // (before the step: forgotten when it opens)
        u.begin(&f);
        u.begin(&f);
        u.touch(TRACKS);
        u.end(&f, &mut live, "inner", 4);
        assert_eq!(u.touched(), TRACKS);
        u.end(&f, &mut live, "Score Editor: edit", ITEMS | u.touched());
        assert_eq!(log(&f), ["begin", "end Score Editor: edit 5"]);
        u.end(&f, &mut live, "too many", 4);                // (one end too many: the host's own)
        assert_eq!(u.depth(), 0);
    }

    #[test]
    fn a_layout_setting_written_outside_a_step_is_its_own_step() {
        let (f, mut live) = (Fake::default(), Live::default());
        let mut u = Undo::default();
        u.start(&f).unwrap();
        log(&f);
        assert!(u.set_project(&f, SECTION, "line_gaps", b"0:line=7;"));
        assert!(u.set_project(&f, SECTION, "line_gaps", b"0:line=8;"));   // (a drag: the same step)
        assert!(!u.poll(&f), "no copying back while it waits");
        // (a step opened inside it: part of it, the host's step not opened again)
        u.begin(&f);
        u.end(&f, &mut live, "Score Editor: inside", 4);
        assert_eq!(log(&f), ["begin", "end Score Editor: inside 5"]);
        // (outside, then closed by flush)
        u.set_project(&f, SECTION, "bar_widths", b"3=2");
        u.flush(&f, &mut live);
        assert_eq!(log(&f), ["begin", "end Score Editor: bar width 1"]);
        // (closed by a point: named by it)
        u.set_project(&f, SECTION, "breaks", b"0:page");
        u.point(&f, &mut live, "Score Editor: make into page", 8);
        assert_eq!(log(&f), ["begin", "end Score Editor: make into page 9"]);
        // (the mirror kept: the last setting in it)
        let m = f.track_get_bytes(Track(8 as *mut _), FIELD).unwrap();
        assert!(crate::history::decode(&m).unwrap().iter().any(|(k, v)| *k == "breaks" && v == b"0:page"));
        // (unchanged, or not the layout's: no step, no mirror)
        u.set_project(&f, SECTION, "breaks", b"0:page");
        u.set_project(&f, SECTION, "link", b"push");
        u.flush(&f, &mut live);
        assert!(log(&f).is_empty());
    }

    #[test]
    fn a_tracks_data_is_a_step_unless_quiet() {
        let (f, mut live) = (Fake::default(), Live::default());
        let mut u = Undo::default();
        let tr = Track(3 as *mut _);
        u.set_track(&f, tr, "clef", b"bass", false);       // (not started: no layout step)
        u.flush(&f, &mut live);
        u.start(&f).unwrap();
        log(&f);
        u.set_track(&f, tr, "midi_profile", b"np", true);
        u.flush(&f, &mut live);
        assert!(log(&f).is_empty());
        u.set_track(&f, tr, "transposition", b"-2", false);
        u.flush(&f, &mut live);
        assert_eq!(log(&f), ["begin", "end Score Editor: instrument transposition 1"]);
        assert_eq!(f.track_get_bytes(tr, "ScoreEditor.transposition").as_deref(), Some(&b"-2"[..]));
    }

    #[test]
    fn soloed_tracks_put_back_around_a_step_keeping_the_tracks() {
        let (f, mut live) = (Fake::default(), Live::default());
        let mut u = Undo::default();
        u.solo_add(Track(3 as *mut _), 0.0, 2.0);
        u.begin(&f);
        u.end(&f, &mut live, "items", ITEMS);
        assert_eq!(log(&f), ["begin", "end items 4"]);
        u.point(&f, &mut live, "tracks", 5);
        assert_eq!(log(&f), ["I_SOLO 3 0", "point tracks 5", "I_SOLO 3 2"]);
        u.point(&f, &mut live, "all", -1);
        assert_eq!(log(&f), ["I_SOLO 3 0", "point all -1", "I_SOLO 3 2"]);
        u.solo_clear();
        u.point(&f, &mut live, "tracks", 1);
        assert_eq!(log(&f), ["point tracks 1"]);
    }

    #[test]
    fn freezing_the_key_is_no_step() {
        let (f, mut live) = (Fake::default(), Live::default());
        let mut u = Undo::default();
        u.start(&f).unwrap();
        log(&f);
        u.freeze_key(&f, b"2");
        u.flush(&f, &mut live);
        assert!(log(&f).is_empty());
        assert_eq!(f.project_get_bytes(SECTION, "score_key").as_deref(), Some(&b"2"[..]));
        assert_eq!(u.touched(), PROJECT);
    }
}
