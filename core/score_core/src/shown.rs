//! Which instruments an editor shows (docs/HOSTS.md phase 7 step 3, the layout's group; was Score
//! Editor.lua's st.focus, toggle_focus and rebuild's message): those tracks.rs gives (those not
//! hidden), narrowed by Focus on staves (as in Sibelius): only the
//! instruments with selected bars, else with selected notes, until it's turned off again or none of
//! them is there any more; a keyboard instrument's hands stay together. The tracks' own shown /
//! hidden setting (Instrument Setup's Shown) is left alone. With no instrument to show,
//! the message where the score would be says why (messages.rs).

use std::collections::HashSet;

use score_host::{Host, Track};
use crate::editor::Editor;
use crate::layout::Layout;
use crate::{parts, tracks};

const NOTHING_TO_KEEP: &str = "Focus on staves: first select bars (or notes) on the staves to keep.";

const NO_PART: &str = "The part shown is of an instrument that is hidden or gone: View > Score or part > Score.";

/// why no instrument is shown
fn none_shown(h: &dyn Host) -> Result<&'static str, String> {
    Ok(if !tracks::midi_tracks(h)?.is_empty() {
        "Every instrument is hidden: tick Shown in Score > Instrument setup."
    } else {
        "No instrument tracks yet: add a track."
    })
}

/// the tracks to show, in project order, each with its index: an editor's (its focus let go when
/// none of its tracks is among them; none to show: its message says why), else every one tracks.rs
/// gives
pub fn shown(h: &dyn Host, ed: Option<&mut Editor>) -> Result<Vec<(i64, Track)>, String> {
    let mut list: Vec<(i64, Track)> = tracks::tracks(h)?.into_iter().filter_map(|i| Some((i as i64, h.track_at(i)?))).collect();
    // (a part shown: its tracks alone, parts.rs)
    let part = parts::shown(h);
    let there = !list.is_empty();
    if !part.is_empty() { list.retain(|e| h.track_guid(e.1).is_some_and(|g| part.contains(&g))) }
    let Some(ed) = ed else { return Ok(list) };
    if let Some(focus) = &ed.focus {
        let kept: Vec<(i64, Track)> = list.iter().copied().filter(|e| h.track_guid(e.1).is_some_and(|g| focus.contains(&g))).collect();
        if !kept.is_empty() { return Ok(kept) }
        ed.set_focus(None);
    }
    if list.is_empty() { ed.set_message(Some(if there { NO_PART } else { none_shown(h)? })) }
    Ok(list)
}

impl Editor {
    /// the tracks focused on (by their GUID; none: every instrument shown)
    pub fn set_focus(&mut self, tracks: Option<HashSet<String>>) {
        if self.focus != tracks { self.focus = tracks; self.version += 1 }
    }

    /// Focus on staves turned off, or on: the staves of the bars selected in the score laid out now,
    /// else those of `notes` (the selected notes' tracks), their keyboards' other hands too. False,
    /// with a notice, when nothing is selected. ids: the staves' (their track's GUID and grand part);
    /// now: the host's clock
    pub fn toggle_focus(&mut self, lay: &Layout, ids: &[String], notes: Vec<String>, now: Option<f64>) -> bool {
        if self.focus.is_some() { self.set_focus(None); return true }
        // each staff's track (by GUID) and its keyboard's folder
        let staves: Vec<(Option<&str>, Option<&String>)> = lay.staves.iter().enumerate().map(|(i, s)| {
            let of = ids.get(i).and_then(|id| id.rsplit_once(':')).map(|x| x.0).filter(|g| !g.is_empty());
            (of, s.group.as_ref().filter(|g| g.starts_with("folder:")))
        }).collect();
        let chosen: Vec<String> = match self.passage_range(lay) {
            Some(r) => staves[r.s1 - 1..r.s2].iter().filter_map(|s| s.0.map(String::from)).collect(),
            None => notes,
        };
        let mut set = HashSet::new();
        for t in chosen {
            let folder = staves.iter().rev().find(|s| s.0 == Some(t.as_str())).and_then(|s| s.1);
            if folder.is_some() { set.extend(staves.iter().filter(|s| s.1 == folder).filter_map(|s| s.0.map(String::from))); }
            set.insert(t);
        }
        if set.is_empty() { self.notice(NOTHING_TO_KEEP, 4.0, now); return false }
        self.set_focus(Some(set));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::StaffInfo;
    use crate::sel_bars::{End, Passage};
    use score_host::{Cc, Clip};
    use std::cell::RefCell;

    /// tracks of MIDI by GUID ("a", "b"...), those hidden
    struct Fake { tracks: RefCell<Vec<&'static str>>, hidden: RefCell<Vec<&'static str>> }
    impl Fake {
        fn guid(&self, t: Track) -> &'static str { ["a", "b", "c", "d"][t.0 as usize - 1] }
    }
    impl Host for Fake {
        fn clip_get(&self, _: Clip, _: &str) -> Option<String> { None }
        fn clip_set(&self, _: Clip, _: &str, _: &str) -> bool { false }
        fn midi_hash(&self, _: Clip) -> Option<String> { None }
        fn ccs(&self, _: Clip) -> Vec<Cc> { Vec::new() }
        fn cc_insert(&self, _: Clip, _: &Cc) -> bool { false }
        fn cc_delete(&self, _: Clip, _: i32) -> bool { false }
        fn cc_set_shape(&self, _: Clip, _: i32, _: i32, _: f64) -> bool { false }
        fn cc_sort(&self, _: Clip) {}
        fn track_count(&self) -> Option<i32> { Some(self.tracks.borrow().len() as i32) }
        fn track_at(&self, i: i32) -> Option<Track> {
            let g = *self.tracks.borrow().get(i as usize)?;
            Some(Track((["a", "b", "c", "d"].iter().position(|x| *x == g)? + 1) as *mut _))
        }
        fn track_guid(&self, t: Track) -> Option<String> { Some(self.guid(t).into()) }
        fn track_value(&self, _: Track, _: &str) -> Option<f64> { Some(0.0) }
        fn track_instrument(&self, _: Track) -> Option<i32> { Some(0) }
        fn track_get_bytes(&self, t: Track, k: &str) -> Option<Vec<u8>> {
            (k == "ScoreEditor.hidden" && self.hidden.borrow().contains(&self.guid(t))).then(|| b"1".to_vec())
        }
    }
    fn fake(tracks: &[&'static str]) -> Fake { Fake { tracks: RefCell::new(tracks.to_vec()), hidden: Default::default() } }
    fn shown_of(h: &Fake, ed: &mut Editor) -> Vec<&'static str> { shown(h, Some(ed)).unwrap().iter().map(|e| h.guid(e.1)).collect() }
    fn focus(gs: &[&str]) -> Option<HashSet<String>> { Some(gs.iter().map(|g| g.to_string()).collect()) }

    /// the score of a, b and c (b and c a keyboard's hands), two bars
    fn score() -> (Layout, Vec<String>) {
        let staff = |t: &str, g: Option<&str>| StaffInfo { track: Some(t.into()), group: g.map(String::from), ..Default::default() };
        let lay = Layout { staves: vec![staff("p1", None), staff("p2", Some("folder:x")), staff("p3", Some("folder:x"))],
                           mticks: vec![(0, 3840), (3840, 3840)], ..Default::default() };
        (lay, ["a:0", "b:0", "c:0"].map(String::from).to_vec())
    }

    #[test]
    fn the_focus_narrows_what_is_shown_until_none_of_it_is_there() {
        let h = fake(&["a", "b", "c"]);
        let mut ed = Editor { focus: focus(&["b", "c"]), ..Editor::default() };
        assert_eq!(shown_of(&h, &mut ed), ["b", "c"]);
        assert_eq!(shown(&h, None).unwrap().len(), 3, "no editor: every one");
        h.hidden.borrow_mut().push("c");
        assert_eq!(shown_of(&h, &mut ed), ["b"], "one of them hidden: the other alone");
        assert!(ed.focus.is_some() && ed.version == 0);
        *h.tracks.borrow_mut() = vec!["a", "d"];
        assert_eq!(shown_of(&h, &mut ed), ["a", "d"], "none of them left: every one");
        assert_eq!((ed.focus.clone(), ed.version, ed.message.clone()), (None, 1, None), "the focus let go");
    }

    #[test]
    fn no_instrument_shown_says_why() {
        let h = fake(&["a"]);
        let mut ed = Editor::default();
        let mut said = |h: &Fake| { assert!(shown_of(h, &mut ed).is_empty()); ed.message.clone().unwrap() };
        h.hidden.borrow_mut().push("a");
        assert!(said(&h).starts_with("Every instrument is hidden"));
        h.tracks.borrow_mut().clear();
        assert!(said(&h).starts_with("No instrument tracks yet"));
    }

    #[test]
    fn toggled_by_the_selected_bars_or_notes() {
        let (lay, ids) = score();
        let mut ed = Editor::default();
        let toggle = |ed: &mut Editor, notes: &[&str]| ed.toggle_focus(&lay, &ids, notes.iter().map(|g| g.to_string()).collect(), None);
        assert!(!toggle(&mut ed, &[]), "nothing selected");
        assert!(ed.focus.is_none() && ed.notice.as_ref().unwrap().text.starts_with("Focus on staves: first select bars"));
        assert!(toggle(&mut ed, &["a"]));
        assert_eq!(ed.focus, focus(&["a"]), "a selected note's instrument");
        assert!(toggle(&mut ed, &["b"]));
        assert_eq!(ed.focus, None, "again: off");
        toggle(&mut ed, &["c"]);
        assert_eq!(ed.focus, focus(&["b", "c"]), "a keyboard's hands together");
        ed.set_focus(None);
        // (bars selected: their staves, whatever notes are)
        let end = |k: &str| End { key: k.into(), bar: 0 };
        ed.passage = Some(Passage { a: end("p1:0"), b: end("p1:0") });
        toggle(&mut ed, &["c"]);
        assert_eq!(ed.focus, focus(&["a"]));
        ed.set_focus(None);
        assert!(!ed.lua().contains("focus=true"));
    }
}
