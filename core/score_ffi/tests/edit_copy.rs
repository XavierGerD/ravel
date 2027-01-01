//! Bars and notes copied, cut, pasted and repeated; the instruments focused on; notes put on the other staff.
use crate::common;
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

fn a_tied_note_s_piece_repeated() {
    // (F5 on beat 4 over the barline to a quarter, then G5)
    let first: Vec<(i64, i64, i32)> = vec![(0, Q, 72), (Q, 2 * Q, 74), (2 * Q, 3 * Q, 76)];
    let tied = || edit(flute(8.0, &[n(0, Q, 72), n(Q, 2 * Q, 74), n(2 * Q, 3 * Q, 76), n(3 * Q, 5 * Q, 77), n(5 * Q, 6 * Q, 79)]));
    let then = |more: &[(i64, i64, i32)]| [first.clone(), more.to_vec()].concat();
    let s = tied();
    s.pick(4);
    s.typed("r");
    assert_eq!((s.played(0), s.selected(0)), (then(&[(3 * Q, 5 * Q, 77), (5 * Q, 6 * Q, 77)]), vec![5 * Q]), "its second piece: a quarter after it, over the G");
    drop(s);
    let s = tied();
    s.pick(3);
    s.typed("r");
    assert_eq!(s.played(0), then(&[(3 * Q, 4 * Q, 77), (4 * Q, 5 * Q, 77), (5 * Q, 6 * Q, 79)]), "its first: a quarter over the second");
    drop(s);
    let s = tied();
    s.pick_to(3, 4);
    s.typed("r");
    assert_eq!(s.played(0), then(&[(3 * Q, 5 * Q, 77), (5 * Q, 7 * Q, 77)]), "both: the tied note whole");
}

fn repeated_over_notes_played_early() {
    // (a right hand's bar, its first eighths on the lower staff, repeated over a bar played a little early, as
    // humanized MIDI is: the bar it goes over gone whole, the bar after it kept)
    const E: i64 = Q / 2;
    let one: Vec<N> = [52, 55, 59, 62, 64, 67, 71, 74].iter().zip(0..).map(|(&p, i)| n(i * E, (i + 1) * E, p)).collect();
    let (two, three) = (quarters(BAR, &[60, 62, 64, 65]), quarters(2 * BAR, &[67, 67, 67, 67]));
    let early = |x: &N| if x.s >= BAR && x.s <= 2 * BAR { N { s: x.s - 30, e: x.e - 50, ..*x } } else { *x };
    let written: Vec<N> = one.iter().chain(&two).chain(&three).copied().collect();
    let layer = written.iter().map(|x| format!("{}:{}:{}:96", x.s, x.p, x.e - x.s)).collect::<Vec<_>>().join(" ");
    let s = edit(project(vec![track("Piano", vec![]),
        track("R.H.", vec![item(0.0, 12.0, &written.iter().map(early).collect::<Vec<_>>()).data("layer", &format!("v1 {layer}")).data("cross", "0:1 480:1 960:1")]).within(0),
        track("L.H.", vec![item(0.0, 12.0, &[n(0, E, 52), n(0, E, 47), n(0, E, 40), n(BAR, 2 * BAR, 48), n(2 * BAR, 3 * BAR, 48)])]).within(0)]));
    s.click(s.bar_point_at(1, 0.2, 1, 1.5));
    s.typed("r");
    let at = |v: &[N], by: i64| v.iter().map(|x| (x.s + by, x.e + by, x.p)).collect::<Vec<_>>();
    assert_eq!(s.written(1), [at(&one, 0), at(&one, BAR), at(&three, 0)].concat(),
               "bar 2 a copy of bar 1, nothing left of what it held; bar 3's first note, played before the barline, kept");
    assert_eq!(s.clip_data(1, 0, "cross"), "0:1 3840:1 4320:1 4800:1 480:1 960:1", "crossed down there too");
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
    assert!(s.texts().iter().any(|o| o.s.contains("Focus on staves: select bars")) && names().len() == 3, "nothing selected: said, nothing hidden");
    s.click(s.bar_point_at(1, 0.95, 2, 2.0));
    s.keys(&[focus]);
    assert_eq!((names(), s.heads().len()), (vec!["Harp".to_string()], 5), "the harp's, both hands");
    assert_eq!(s.selected(2), [0, 960, 1920], "its notes still selected");
    s.press("focus");
    s.idle(2);
    assert_eq!((names().len(), s.heads().len()), (3, 21), "again: every one");
}
