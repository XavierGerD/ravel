//! A rest's value set by hand: a rest selected takes a value from the palette or the keys, as a note selected does.
//! Written so however the rest around it is cut (that's still automatic), kept with the staff; longer, it takes over
//! the notes of its voice under it, never past its bar; gone with the rest when it's deleted.
use crate::common;
use common::edit::*;
use common::*;

/// the first bar: a quarter, a quarter rest, two quarters; the second empty
fn bar() -> Project { flute(8.0, &[n(0, Q, 72), n(2 * Q, 3 * Q, 74), n(3 * Q, 4 * Q, 76)]) }
/// the rests drawn in the first two bars: where each starts and ends (ticks)
fn rests(s: &Session) -> Vec<(i64, i64)> {
    s.marks_of("rest").iter().map(|m| (num(&m["tick"]) as i64, num(&m["t2"]) as i64)).filter(|r| r.0 < 8 * Q).collect()
}
/// the rest at a tick clicked
fn click_rest(s: &Session, tick: i64) {
    let m = s.marks_of("rest").into_iter().find(|m| num(&m["tick"]) as i64 == tick).unwrap_or_else(|| panic!("no rest at {tick}: {:?}", rests(s)));
    s.click(s.mark_center(&m));
    assert_eq!(s.picked(), "rest");
}

#[test]
fn a_rest_given_a_value() {
    let _one = alone();
    let s = edit(bar());
    assert_eq!(rests(&s), [(Q, 2 * Q), (4 * Q, 8 * Q)], "as ever: a quarter rest, a bar's rest");
    click_rest(&s, Q);
    let steps = s.undo().len();
    // (the palette's half: longer, the note on the third beat taken over)
    s.palette(1, 1, 2);
    assert_eq!(s.notes().iter().map(|n| n.s).collect::<Vec<_>>(), [0, 3 * Q], "the note under it gone");
    assert_eq!(s.track_data(0, "marks_dy"), format!("restv:{Q}:1=1920;"));
    assert_eq!(rests(&s)[0], (Q, 3 * Q), "a half rest from the second beat, where the score writes two quarters");
    assert_eq!((s.undo().len(), s.last_undo().as_str()), (steps + 1, "rest value"), "one undo step");
    assert_eq!(s.picked(), "rest", "still selected");
    // (a whole: past the bar's end)
    s.palette(1, 1, 1);
    assert!(s.notice().is_some_and(|t| t.contains("past the end of its bar")), "said: {:?}", s.notice());
    assert_eq!((s.undo().len(), rests(&s)[0]), (steps + 1, (Q, 3 * Q)), "nothing done");
    // (shorter, by the keys: an 8th, then dotted; what's left cut as ever)
    click_rest(&s, Q);
    s.typed("4");
    assert_eq!(rests(&s)[..3], [(Q, Q + Q / 2), (Q + Q / 2, 2 * Q), (2 * Q, 3 * Q)], "an 8th, the rest of the beat, a quarter");
    assert_eq!(s.notes().len(), 2, "no note back");
    s.typed(".");
    assert_eq!(s.track_data(0, "marks_dy"), format!("restv:{Q}:1=720;"));
    assert_eq!(rests(&s)[0], (Q, Q + 720), "a dotted 8th");
    // (a bar's rest given a half: two)
    click_rest(&s, 4 * Q);
    s.palette(1, 1, 2);
    assert_eq!(rests(&s)[rests(&s).len() - 2..], [(4 * Q, 6 * Q), (6 * Q, 8 * Q)], "a bar's rest given a half: two");
    // (deleted: the gap closed, its value gone with it)
    click_rest(&s, Q);
    s.keys(&[DELETE]);
    assert_eq!(s.last_undo(), "delete rest");
    assert!(!s.track_data(0, "marks_dy").contains(&format!("restv:{Q}:")), "{}", s.track_data(0, "marks_dy"));
}

/// voice 2's rest made longer takes over voice 2's notes alone
#[test]
fn a_second_voice_s_rest() {
    let _one = alone();
    // (voice 1's four quarters; voice 2's on the first and third beats, rests on the second and fourth)
    let v1 = (0..4).map(|i| n(i * Q, (i + 1) * Q, 76)).collect::<Vec<_>>();
    let s = edit(flute(4.0, &[v1, vec![n(0, Q, 60).chan(1), n(2 * Q, 3 * Q, 62).chan(1)]].concat()));
    let two = |s: &Session| s.marks_of("rest").iter().filter(|m| m["voice"] == 2).map(|m| (num(&m["tick"]) as i64, num(&m["t2"]) as i64)).collect::<Vec<_>>();
    assert_eq!(two(&s), [(Q, 2 * Q), (3 * Q, 4 * Q)]);
    let m = s.marks_of("rest").into_iter().find(|m| m["voice"] == 2 && num(&m["tick"]) as i64 == Q).unwrap();
    s.click(s.mark_center(&m));
    s.palette(1, 1, 2);
    assert_eq!(s.notes().iter().filter(|n| n.chan == 1).map(|n| n.s).collect::<Vec<_>>(), [0], "voice 2's note under it gone");
    assert_eq!(s.notes().iter().filter(|n| n.chan == 0).count(), 4, "voice 1's kept");
    assert_eq!(two(&s), [(Q, 3 * Q), (3 * Q, 4 * Q)], "a half rest, then the last beat's");
    assert_eq!(s.track_data(0, "marks_dy"), format!("restv:{Q}:2=1920;"));
}
