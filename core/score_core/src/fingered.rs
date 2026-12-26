//! What a fingered tremolo needs to be heard by a plugin that plays it (a profile with `tremolo_switch`:
//! NotePerformer Control, ROADMAP 21): the two chords in turn from the start of the first, so it's told the
//! second's pitches before that one is struck. They're controllers beside the tremolo's switch (CC102, 4 to 6),
//! on its channel: CC104 to 109, a pitch each, 0 after the last; written again from the notes each time an edit
//! is kept, as the keyswitches are.

use std::collections::HashSet;

use score_host::{Cc, Clip, Host};

use crate::codes::CC_TREMOLO;

/// the controllers the second chord's pitches are on
const TO: std::ops::Range<i32> = 104..110;
/// set in a clip that has had them (its events there are the editor's)
const KEY: &str = "ScoreEditor.fingered";

/// a chord of a voice: where it starts and ends (ppq), its pitches
struct Chord { s: f64, e: f64, pitches: Vec<i32> }

/// a voice's chords in time order: the notes starting within `near` of a chord's first are in it
fn chords(notes: &[(f64, f64, i32)], near: f64) -> Vec<Chord> {
    let mut out: Vec<Chord> = Vec::new();
    for &(s, e, p) in notes {
        match out.last_mut().filter(|c| s - c.s <= near) {
            Some(c) => { c.e = c.e.max(e); if !c.pitches.contains(&p) { c.pitches.push(p) } }
            None => out.push(Chord { s, e, pitches: vec![p] }),
        }
    }
    out
}

/// the pitches written at a clip's tremolo switches made what its notes say (skip: the notes that aren't
/// the score's, "ppq:pitch"); whether any changed
pub fn write(h: &dyn Host, clip: Clip, skip: &HashSet<String>) -> bool {
    let ccs = h.ccs(clip);
    let is = |c: &&Cc, lanes: std::ops::Range<i32>| !c.muted && c.chanmsg == 0xB0 && lanes.contains(&c.msg2);
    let tremolo = CC_TREMOLO as i32;
    let switches: Vec<&Cc> = ccs.iter().filter(|c| is(c, tremolo..tremolo + 1) && (4..=6).contains(&c.msg3)).collect();
    let had = h.clip_get(clip, KEY).is_some_and(|v| !v.is_empty());
    if switches.is_empty() && !had { return false }
    // (a 32nd note: a chord's notes played not quite together)
    let near = h.clip_qn(clip, 0.0).and_then(|q| h.clip_ppq(clip, q + 0.125)).unwrap_or(120.0);
    let voice = |two: bool| {
        let mut notes: Vec<(f64, f64, i32)> = h.notes(clip).iter()
            .filter(|n| !n.muted && crate::layer::second(n.chan as i64) == two && !skip.contains(&format!("{}:{}", (n.start + 0.5).floor() as i64, n.pitch)))
            .map(|n| (n.start, n.end, n.pitch)).collect();
        notes.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
        chords(&notes, near)
    };
    let voices = if switches.is_empty() { [Vec::new(), Vec::new()] } else { [voice(false), voice(true)] };
    let mut want: Vec<(f64, i32, i32, i32)> = Vec::new();   // (ppq, channel, controller, value)
    for c in switches {
        let list = &voices[(c.chan == 1) as usize];
        let first = list.partition_point(|x| x.s < c.ppq - 0.5);
        let to = list.get(first).zip(list.get(first + 1)).filter(|(a, b)| {
            // (as the score pairs them: one straight after the other, as long: roughly, as they're played)
            let (la, lb) = (a.e - a.s, b.e - b.s);
            (la - lb).abs() <= 0.25 * la.max(lb) && (b.s - a.e).abs() <= la.max(near)
        }).map_or(&[][..], |(_, b)| &b.pitches[..b.pitches.len().min(TO.len())]);
        for (k, &p) in to.iter().enumerate() { want.push((c.ppq, c.chan, TO.start + k as i32, p)) }
        if to.len() < TO.len() { want.push((c.ppq, c.chan, TO.start + to.len() as i32, 0)) }
    }
    let mut gone = Vec::new();
    for c in ccs.iter().filter(|c| is(c, TO)) {
        match want.iter().position(|w| *w == (c.ppq, c.chan, c.msg2, c.msg3)) { Some(i) => { want.swap_remove(i); } None => gone.push(c.index) }
    }
    gone.sort_unstable();
    for &i in gone.iter().rev() { h.cc_delete(clip, i); }
    want.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
    for &(ppq, chan, cc, v) in &want {
        h.cc_insert(clip, &Cc { index: 0, selected: false, muted: false, ppq, chanmsg: 0xB0, chan, msg2: cc, msg3: v, shape: 0, tension: 0.0 });
    }
    let changed = !gone.is_empty() || !want.is_empty();
    if changed { h.cc_sort(clip) }
    if !had { h.clip_set(clip, KEY, "1"); }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use score_host::Note;

    #[derive(Default)]
    struct Fake { ext: RefCell<HashMap<String, String>>, ccs: RefCell<Vec<Cc>>, notes: Vec<Note> }
    impl Host for Fake {
        fn clip_get(&self, _: Clip, k: &str) -> Option<String> { self.ext.borrow().get(k).cloned() }
        fn clip_set(&self, _: Clip, k: &str, v: &str) -> bool { self.ext.borrow_mut().insert(k.into(), v.into()); true }
        fn midi_hash(&self, _: Clip) -> Option<String> { None }
        fn ccs(&self, _: Clip) -> Vec<Cc> { self.ccs.borrow().iter().enumerate().map(|(i, c)| Cc { index: i as i32, ..c.clone() }).collect() }
        fn cc_insert(&self, _: Clip, e: &Cc) -> bool { self.ccs.borrow_mut().push(e.clone()); true }
        fn cc_delete(&self, _: Clip, i: i32) -> bool { self.ccs.borrow_mut().remove(i as usize); true }
        fn cc_set_shape(&self, _: Clip, _: i32, _: i32, _: f64) -> bool { true }
        fn cc_sort(&self, _: Clip) { self.ccs.borrow_mut().sort_by(|a, b| a.ppq.total_cmp(&b.ppq).then(a.msg2.cmp(&b.msg2))) }
        fn notes(&self, _: Clip) -> Vec<Note> { self.notes.clone() }
    }
    fn cc(ppq: f64, msg2: i32, msg3: i32) -> Cc { Cc { index: 0, selected: false, muted: false, ppq, chanmsg: 0xB0, chan: 0, msg2, msg3, shape: 0, tension: 0.0 } }
    fn note(start: f64, end: f64, pitch: i32) -> Note { Note { selected: false, muted: false, start, end, chan: 0, pitch, vel: 90 } }
    fn told(h: &Fake) -> Vec<(f64, i32, i32)> { h.ccs.borrow().iter().filter(|c| c.msg2 != CC_TREMOLO as i32).map(|c| (c.ppq, c.msg2, c.msg3)).collect() }

    /// a fingered tremolo's switch (CC102 = 5): the second chord's pitches beside it, 0 after the last; the second
    /// chord changed, told again; the switch gone, taken out
    #[test]
    fn the_second_chord_told() {
        let clip = Clip(std::ptr::null_mut());
        let mut h = Fake { notes: vec![note(0.0, 960.0, 60), note(0.0, 960.0, 64), note(960.0, 1920.0, 62), note(960.0, 1920.0, 65)], ..Default::default() };
        h.ccs.borrow_mut().push(cc(0.0, CC_TREMOLO as i32, 5));
        assert!(write(&h, clip, &HashSet::new()));
        assert_eq!(told(&h), vec![(0.0, 104, 62), (0.0, 105, 65), (0.0, 106, 0)]);
        assert!(!write(&h, clip, &HashSet::new()), "as it is: nothing written");
        h.notes[3].pitch = 67;
        assert!(write(&h, clip, &HashSet::new()));
        assert_eq!(told(&h), vec![(0.0, 104, 62), (0.0, 105, 67), (0.0, 106, 0)]);
        // (an ordinary tremolo: nothing to tell; the clip had some, taken out)
        h.ccs.borrow_mut()[0].msg3 = 2;
        assert!(write(&h, clip, &HashSet::new()));
        assert!(told(&h).is_empty());
    }
}
