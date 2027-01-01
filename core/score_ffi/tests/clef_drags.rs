//! A clef change dragged onto another note: moved there, as one step; while it's held, the staff's clef and the pitches
//! it reads shown moved, nothing written yet. Its bar selected and deleted: the clef change with it, in that step; an
//! empty bar's too, the next bar's kept.
use crate::common;
use common::*;

/// eight quarters up a scale, bass clef from the second
fn scale_with_a_clef() -> Session {
    let s = Session::new(flute(8.0, &[72, 74, 76, 77, 79, 81, 83, 84].iter().enumerate().map(|(i, &p)| n(i as i64 * Q, (i as i64 + 1) * Q, p)).collect::<Vec<_>>()));
    s.idle(2);
    track_write(s.h, s.track(0), json!({ "op": "clef_change", "tick": Q, "clef": hex("bass") }));
    call!(ScoreCore_EditorFrame, json!({ "id": s.id, "op": "edited" }));
    s.idle(2);
    s
}
/// the clef change's middle, and that height over the note at 2880
fn clef_and_note(s: &Session) -> (P, P) {
    let m = s.marks_of("clef").into_iter().find(|m| m["tick"] == Q).expect("the clef change");
    let h = s.find(json!({ "tick": 3 * Q }))[0].clone();
    let (p, y) = (s.placed(), (num(&m["y1"]) + num(&m["y2"])) / 2.0);
    (p.screen((num(&m["x1"]) + num(&m["x2"])) / 2.0, y), p.screen((num(&h["x1"]) + num(&h["x2"])) / 2.0, y))
}

#[test]
fn a_clef_change_dragged_onto_a_note() {
    let _one = alone();
    let s = scale_with_a_clef();
    let (a, b) = clef_and_note(&s);
    s.drag(a, b);
    assert_eq!((s.clefs(0), s.last_undo()), (vec![(3 * Q, "bass".into())], "move clef change".into()));
}

#[test]
fn held_shown_moved_not_written() {
    let _one = alone();
    let s = scale_with_a_clef();
    let (a, b) = clef_and_note(&s);
    s.mouse(a, LMB);
    s.mouse(b, LMB);
    s.idle(2);
    let shown: Vec<i64> = list(&s.layout()["staves"][0]["clef_changes"]).iter().map(|c| num(&c["tick"]) as i64).collect();
    assert!(shown.contains(&(3 * Q)) && !shown.iter().any(|&t| t <= 2 * Q), "shown moved (treble at 1920): {shown:?}");
    assert_eq!(s.clefs(0), [(Q, "bass".to_string())], "nothing written while it's held");
    s.up();
    s.idle(2);
    assert_eq!(s.clefs(0), [(3 * Q, "bass".to_string())]);
    // (its bar selected, by the empty staff between its notes, and deleted: the clef change with it, in that step)
    let x = { let h = |t: i64| { let h = s.find(json!({ "tick": t }))[0].clone(); (num(&h["x1"]) + num(&h["x2"])) / 2.0 }; (h(0) + h(Q)) / 2.0 };
    s.keys(&[ESC]);
    s.click(s.placed().screen(x, num(&s.layout()["staves"][0]["top"]) + 1.0));
    assert!(s.st()["sel_bars"].is_object(), "its bar selected");
    let n = s.undo().len();
    s.keys(&[DELETE]);
    assert!(s.clefs(0).is_empty() && s.undo().len() == n + 1);
}

#[test]
fn an_empty_bar_deleted_with_its_clef_change() {
    let _one = alone();
    let s = Session::new(flute(8.0, &[]));
    s.idle(2);
    for (t, c) in [(Q, "bass"), (5 * Q, "alto")] { track_write(s.h, s.track(0), json!({ "op": "clef_change", "tick": t, "clef": hex(c) })) }
    call!(ScoreCore_EditorFrame, json!({ "id": s.id, "op": "edited" }));
    s.idle(2);
    s.select_bars((1, 0), (1, 0));
    let n = s.undo().len();
    s.keys(&[DELETE]);
    assert_eq!((s.clefs(0), s.undo().len()), (vec![(5 * Q, "alto".into())], n + 1), "its own gone, the next bar's kept");
}
