//! What's dragged laid out where it goes from the core's last reading, nothing read until it's let go
//! (press_view.rs's press_live, core.rs's reselect): the note just pressed the one that moves, not the one selected
//! before; a barline's stretch kept for its bar once let go; a clef change moved onto another note.
use crate::common;
use common::*;

/// six bars of a flute's quarters, bass clef from bar 2, the page view
fn session() -> Session {
    let notes: Vec<N> = (0..24).map(|i| n(i * Q, (i + 1) * Q, 72 + (i % 4 % 3) as i32)).collect();
    let s = Session::new(flute(12.0, &notes).setting("page", "1"));
    s.idle(2);
    track_write(s.h, s.track(0), json!({ "op": "clef_change", "tick": 4 * Q, "clef": hex("bass") }));
    call!(ScoreCore_EditorFrame, json!({ "id": s.id, "op": "edited" }));
    s.idle(3);
    s
}
/// the pitches the score shows in bar 1
fn bar_1(s: &Session) -> Vec<i64> {
    let mut h: Vec<(f64, i64)> = s.find(json!({})).iter().filter(|h| num(&h["ev"]["tick"]) < 3840.0).map(|h| (num(&h["ev"]["tick"]), h["note"]["pitch"].as_i64().unwrap())).collect();
    h.sort_by(|a, b| a.0.total_cmp(&b.0));
    h.into_iter().map(|h| h.1).collect()
}

#[test]
fn the_note_pressed_moves_nothing_read_till_let_go() {
    let _one = alone();
    let s = session();
    let at = |tick: i64| s.hit_center(&s.find(json!({ "tick": tick }))[0]);
    let (second, third) = (at(Q), at(2 * Q));
    s.click(third);
    let before = bar_1(&s);
    s.count_reads();
    let (reads, during) = s.drag_with(second, (second.0, second.1 - s.space()), LMB, |s| (s.reads(), bar_1(s)));
    assert_eq!((reads, before, during), (vec![], vec![72, 73, 74, 72], vec![72, 76, 74, 72]), "the note pressed shown moved, nothing read");
    assert_eq!(s.notes().iter().map(|n| n.p).take(3).collect::<Vec<_>>(), [72, 76, 74], "let go: that one moved, the one selected before not");
}

#[test]
fn a_barline_stretched_as_laid_out() {
    let _one = alone();
    let s = session();
    let p = s.placed();
    let m = &p.lay["measures"][0];
    let (w0, at) = (num(&m["w"]), p.screen(num(&m["x"]) + num(&m["w"]), num(&p.lay["staves"][0]["top"]) + 2.0));
    s.count_reads();
    let (reads, st, w) = s.drag_with(at, (at.0 + 3.0 * s.space(), at.1), LMB, |s| (s.reads(), s.st(), num(&s.layout()["measures"][0]["w"])));
    assert!(reads.is_empty() && st["drag"] == true && st["press"]["kind"] == "barline" && w - w0 > 1.0,
            "its bar wider as it goes, nothing read: {reads:?} {w0} to {w}, {}", st["press"]);
    let f = num(&st["press"]["f"]);
    let kept = s.data("bar_widths");
    assert!(s.st()["drag"].is_null(), "let go: none dragged");
    let w: f64 = kept.strip_prefix("0:").and_then(|k| k.split(';').next()?.parse().ok()).unwrap_or_else(|| panic!("bar 1's width kept: {kept:?}"));
    assert!(near(w, f), "the stretch as laid out: {w} for {f}");
}

#[test]
fn a_clef_change_moved_nothing_read() {
    let _one = alone();
    let s = session();
    let clef = |s: &Session| s.marks_of("clef").into_iter().find(|m| num(&m["tick"]) >= 3840.0);
    let m = clef(&s).expect("the clef change");
    let (x, y) = ((num(&m["x1"]) + num(&m["x2"])) / 2.0, (num(&m["y1"]) + num(&m["y2"])) / 2.0);
    let to = s.find(json!({ "tick": 6 * Q }))[0].clone();
    let p = s.placed();
    let (a, b) = (p.mark_screen(&m, x, y), p.mark_screen(&m, (num(&to["x1"]) + num(&to["x2"])) / 2.0, y));
    s.count_reads();
    let (reads, mid) = s.drag_with(a, (b.0, a.1), LMB, |s| (s.reads(), clef(s).map(|m| num(&m["tick"]) as i64)));
    let mid = mid.expect("shown as it goes");
    assert!(reads.is_empty() && mid > 4 * Q, "laid out on another note with nothing read: {reads:?} {mid}");
    assert_eq!(s.clefs(0), [(mid, "bass".to_string())], "kept there when let go");
}
