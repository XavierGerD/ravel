//! Bars and notes copied, cut, pasted and repeated; the instruments focused on; notes put on the other staff.
mod common;
use common::edit::*;
use common::*;

const BAR_1: [i32; 4] = [72, 74, 76, 77];
/// (start, pitch) of a track's notes from a tick to another
fn from_to(s: &Session, t: usize, a: i64, b: i64) -> Vec<(i64, i32)> { s.played(t).iter().filter(|n| n.0 >= a && n.0 < b).map(|n| (n.0, n.2)).collect() }
fn bar(at: i64, pitches: &[i32]) -> Vec<(i64, i32)> { (0i64..).zip(pitches).map(|(i, &p)| (at + i * Q, p)).collect() }
const BAR: i64 = 4 * Q;
/// a place in bar 3, which has no notes
fn bar_3(s: &Session) -> P { s.bar_point_at(3, 0.8, 1, 2.0) }

both! {
fn bars_copied() {
    let s = edit(scale());
    s.note_menu(1, "Articulation>Staccato");
    s.pick(0);
    s.key_menu(CTRL_E, "f");
    s.pick(4);
    s.key_menu(CTRL_E, "pp");
    s.click(s.between(0, 1));
    s.keys(&[COPY]);
    assert!(s.texts().iter().any(|o| o.s.starts_with("Copied")), "said so");
    s.click(bar_3(&s));
    s.keys(&[PASTE]);
    assert_eq!(from_to(&s, 0, 2 * BAR, 9 * BAR), bar(2 * BAR, &BAR_1));
    assert_eq!((s.midi_at(8640), s.written_at(8640)), (vec![(480, 74)], vec![(960, 74)]), "its staccato note short there too");
    let l = s.lane(0, 15);
    assert!(l.contains(&(8639, 3)) && l.contains(&(9599, 0)) && s.clip_data(0, 0, "written").contains("8640:74:960:480"), "{l:?}");
    let l = s.lane(0, 11);
    assert!(l.contains(&(7679, 96)) && l.contains(&(11519, 33)), "its f, and pp again after it: {l:?}");
    assert_eq!((s.boxes().len(), s.selected(0)), (1, bar(2 * BAR, &BAR_1).iter().map(|n| n.0).collect()), "the pasted bar selected");
    s.click(s.between(4, 5));
    s.keys(&[PASTE]);
    assert_eq!(from_to(&s, 0, BAR, 2 * BAR), bar(BAR, &BAR_1), "over bar 2's notes");
    assert_eq!(s.undo().iter().filter(|u| *u == "paste").count(), 2, "a step each");
    s.click(s.between(0, 1));
    s.keys(&[CUT]);
    assert!(from_to(&s, 0, 0, BAR).is_empty(), "cut: emptied");
    s.keys(&[ESC]);
    s.pick(0);
    s.keys(&[PASTE]);
    assert_eq!((from_to(&s, 0, BAR, 2 * BAR), s.selected(0)), (bar(BAR, &BAR_1), vec![3840, 4800, 5760, 6720]), "a bar pasted at a note: over that span");
}

fn a_dynamic_hidden_by_a_paste() {
    // (bar 2 with its f pasted over bar 1: bar 2's own f isn't shown, and doesn't come back after a pp)
    let s = edit(scale());
    s.pick(4);
    s.key_menu(CTRL_E, "f");
    s.click(s.between(4, 5));
    s.keys(&[COPY]);
    s.click(s.between(0, 1));
    s.keys(&[PASTE]);
    s.pick(0);
    s.key_menu(CTRL_E, "pp");
    let l = s.lane(0, 11);
    assert!(l.iter().all(|c| c.1 != 96) && l.contains(&(0, 33)), "{l:?}");
}

fn notes_copied() {
    let s = edit(scale());
    s.pick_to(0, 1);
    s.keys(&[COPY]);
    s.pick(6);
    s.keys(&[PASTE]);
    assert_eq!((from_to(&s, 0, 0, 9 * BAR), s.selected(0)), (bar(0, &[72, 74, 76, 77, 79, 81, 72, 74]), vec![5760, 6720]));
}

fn bars_of_two_staves_copied() {
    let (fl, ob) = ([72, 74, 76, 77, 79, 81, 83, 84, 86, 88, 89, 91], [65, 67, 69, 70, 72, 74, 76, 77, 79, 81, 82, 84]);
    let s = edit(project(vec![track("Flute", vec![item(0.0, 12.0, &quarters(0, &fl))]), track("Oboe", vec![item(0.0, 12.0, &quarters(0, &ob))])]));
    let h = s.heads();
    let at = |i: usize, staff: usize| ((h[2 * i].0 + h[2 * i + 2].0) / 2.0, h[staff].1);
    s.click(at(0, 0));
    s.click_with(at(0, 1), LMB | SHIFT);
    s.keys(&[COPY]);
    s.click(at(8, 0));
    s.keys(&[PASTE]);
    assert_eq!([0, 1].map(|t| from_to(&s, t, 2 * BAR, 9 * BAR)), [bar(2 * BAR, &fl[..4]), bar(2 * BAR, &ob[..4])], "at the flute's bar 3: both staves");
    assert_eq!(s.boxes().len(), 1);
}

fn repeated() {
    let s = edit(scale());
    s.click(s.between(0, 1));
    s.typed("r");
    assert_eq!((from_to(&s, 0, BAR, 2 * BAR), s.selected(0), s.boxes().len()), (bar(BAR, &BAR_1), vec![3840, 4800, 5760, 6720], 1), "R on bar 1: bar 2 a copy, selected");
    s.typed("r");
    assert_eq!((from_to(&s, 0, 2 * BAR, 9 * BAR), s.selected(0)), (bar(2 * BAR, &BAR_1), vec![7680, 8640, 9600, 10560]), "again: bar 3");
    drop(s);
    let s = edit(scale());
    s.pick(0);
    s.typed("r");
    assert_eq!((from_to(&s, 0, 0, 2 * Q + 1), s.selected(0)), (vec![(0, 72), (960, 72), (1920, 76)], vec![960]), "a note: again after itself");
    s.pick(s.heads().len() - 1);
    for k in ["n", "d", "r", "e"] { s.typed(k) }
    s.keys(&[ESC]);
    assert_eq!(from_to(&s, 0, 2 * BAR, 9 * BAR), bar(2 * BAR, &[86, 86, 88]), "in note input: the caret after it");
}

fn notes_on_the_other_staff() {
    let s = edit(project(vec![track("Piano", vec![]),
        track("R.H.", vec![item(0.0, 8.0, &[n(0, 240, 55), n(240, 480, 60), n(480, 720, 64), n(720, 960, 67), n(960, 3840, 72)])]).within(0),
        track("L.H.", vec![item(0.0, 8.0, &[n(960, 3840, 48)])]).within(0)]));
    let before = s.heads();
    s.pick_to(0, 1);
    s.keys_with(&[DOWN], CTRL | SHIFT);
    assert_eq!(s.clip_data(1, 0, "cross"), "0:1 240:1", "kept with the take");
    let (after, sp) = (s.heads(), s.space());
    let c3 = after.iter().map(|h| h.1).fold(0.0, f64::max);
    assert!((after[0].1 - (c3 - 2.0 * sp)).abs() < 1.0 && (after[1].1 - (c3 - 3.5 * sp)).abs() < 1.0, "G3 and C4 by the lower staff's bass clef: {after:?}");
    assert!([2, 3].iter().all(|&i| (after[i].1 - before[i].1).abs() < 0.5), "the others where they were");
    assert!(s.undo().iter().any(|u| u == "cross to the staff below"), "{:?}", s.undo());
    s.keys_with(&[UP], CTRL | SHIFT);
    assert_eq!(s.clip_data(1, 0, "cross"), "");
    assert!(s.heads().iter().zip(&before).take(4).all(|(a, b)| (a.1 - b.1).abs() < 0.5), "back");
}
}

#[test]
fn focus_on_staves() {
    let _one = alone();
    let s = Session::new(project(vec![
        track("Flute", vec![item(0.0, 8.0, &quarters(0, &SCALE))]), track("Harp", vec![]),
        track("R.H.", vec![item(0.0, 8.0, &quarters(0, &[72, 76, 79]))]).within(1), track("L.H.", vec![item(0.0, 8.0, &[n(0, 1920, 48), n(1920, 3840, 43)])]).within(1),
        track("Oboe", vec![item(0.0, 8.0, &quarters(0, &[65, 67, 69, 70, 72, 74, 76, 77]))])]));
    let names = || { let mut v: Vec<String> = s.texts().into_iter().map(|o| o.s).filter(|t| ["Flute", "Harp", "Oboe"].contains(&t.as_str())).collect(); v.sort(); v.dedup(); v };
    let focus = 6;                                            // (Ctrl+F)
    s.keys(&[focus]);
    assert!(s.texts().iter().any(|o| o.s.contains("first select bars")) && names().len() == 3, "nothing selected: said, nothing hidden");
    s.click(s.bar_point_at(1, 0.95, 2, 2.0));
    s.keys(&[focus]);
    assert_eq!((names(), s.heads().len()), (vec!["Harp".to_string()], 5), "the harp's, both hands");
    assert_eq!(s.selected(2), [0, 960, 1920], "its notes still selected");
    s.press("focus");
    s.idle(2);
    assert_eq!((names().len(), s.heads().len()), (3, 21), "again: every one");
}
