//! What's dragged laid out where it goes from the core's last reading, nothing read until it's let go
//! (press_view.rs's press_live, core.rs's reselect): the note just pressed the one that moves, not the one selected
//! before; a barline on the pages moved alone (a line's first and last too, with room before and after the line),
//! with Focus on staves its bar's stretch kept once let go; a clef change moved onto another note.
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

/// sixteen bars of a flute's quarters, the page view: three lines
fn lines() -> Session {
    let notes: Vec<N> = (0..64).map(|i| n(i * Q, (i + 1) * Q, 72 + (i % 4 % 3) as i32)).collect();
    let s = Session::new(flute(32.0, &notes).setting("page", "1"));
    s.idle(3);
    s
}
/// where each bar's barline is drawn across (its line's), and each line's first (where its staves start); the
/// middle of the first staff on bar i's line
fn barlines(s: &Session) -> (Vec<f64>, Vec<f64>) {
    let p = s.placed();
    let ends = list(&p.lay["measures"]).iter().map(|m| p.screen(num(&m["x"]) + num(&m["w"]) - 0.01, 0.0).0 + 0.01 * p.sp).collect();
    let starts = p.systems().iter().map(|sy| p.system_rect(sy).0 + (sy["names_w"].as_f64().unwrap_or(0.0) + num(&p.lay["left"])) * p.sp).collect();
    (ends, starts)
}
fn staff_y(s: &Session, bar: usize) -> f64 {
    let p = s.placed();
    let m = &p.lay["measures"][bar];
    p.screen(num(&m["x"]) + 0.01, num(&p.lay["staves"][0]["top"]) + 2.0).1
}
/// the lines' bars (from 1)
fn line_bars(s: &Session) -> Vec<(usize, usize)> { list(&s.pages()["systems"]).iter().map(|sy| (num(&sy["m1"]) as usize, num(&sy["m2"]) as usize)).collect() }
/// each of a and b's the same but those listed (by place)
fn same_but(a: &[f64], b: &[f64], but: &[usize]) -> bool { a.len() == b.len() && a.iter().zip(b).enumerate().all(|(i, (x, y))| but.contains(&i) || (x - y).abs() < 0.6) }

#[test]
fn a_barline_moved_alone() {
    let _one = alone();
    let s = lines();
    let lines0 = line_bars(&s);
    assert!(lines0.len() >= 2 && lines0[0].1 >= 3, "lines of several bars: {lines0:?}");
    let (ends, starts) = barlines(&s);
    let sp = s.space();
    let at = (ends[1], staff_y(&s, 1));                   // (between bars 2 and 3)
    s.count_reads();
    let (reads, st, (mid, _)) = s.drag_with(at, (at.0 + 3.0 * sp, at.1), LMB, |s| (s.reads(), s.st(), barlines(s)));
    assert!(reads.is_empty() && st["press"]["kind"] == "barline", "dragged with nothing read: {reads:?} {}", st["press"]);
    assert!((mid[1] - ends[1] - 3.0 * sp).abs() < 1.0 && same_but(&mid, &ends, &[1]), "that barline 3 spaces right as it goes, no other: {ends:?} {mid:?}");
    let (after, starts2) = barlines(&s);
    assert!((after[1] - ends[1] - 3.0 * sp).abs() < 1.0 && same_but(&after, &ends, &[1]) && same_but(&starts2, &starts, &[]), "let go: kept there, no other moved: {ends:?} {after:?}");
    assert_eq!((s.data("bar_room"), s.last_undo(), line_bars(&s)), ("4:3;8:-3".to_string(), "move barline".to_string(), lines0),
               "bar 2 3 spaces wider, bar 3 as much narrower, one step; the lines as they were");
    // (a bar given no more than the room past its notes)
    let at = (after[1], at.1);
    s.drag(at, (at.0 + 40.0 * sp, at.1));
    let (far, _) = barlines(&s);
    assert!(far[1] < far[2] - 3.0 && same_but(&far, &ends, &[1]), "short of the next barline: {far:?}");
}

#[test]
fn a_line_s_last_barline_leaves_room_after_it() {
    let _one = alone();
    let s = lines();
    let (ends, starts) = barlines(&s);
    let (sp, last) = (s.space(), line_bars(&s)[0].1 - 1);
    let at = (ends[last], staff_y(&s, last));
    s.drag(at, (at.0 + 5.0 * sp, at.1));
    assert!(same_but(&barlines(&s).0, &ends, &[]), "no further right than the margin: {:?}", barlines(&s).0);
    s.drag(at, (at.0 - 4.0 * sp, at.1));
    let (after, starts2) = barlines(&s);
    assert!((ends[last] - after[last] - 4.0 * sp).abs() < 1.0 && same_but(&after, &ends, &[last]) && same_but(&starts2, &starts, &[]),
            "4 spaces left, its line's other barlines where they were: {ends:?} {after:?}");
    let tick = |m: usize| m as f64;
    assert_eq!((s.data("line_after"), s.data("bar_room")), (format!("{}:4", tick(last * 4)), format!("{}:-4", tick(last * 4))), "room after the line, out of its last bar");
    s.drag((after[last], at.1), (after[last] + 2.0 * sp, at.1));
    assert!((ends[last] - barlines(&s).0[last] - 2.0 * sp).abs() < 1.0, "back 2 of them: {:?}", barlines(&s).0);
}

#[test]
fn a_line_s_first_barline_leaves_room_before_it() {
    let _one = alone();
    let s = lines();
    let (ends, starts) = barlines(&s);
    let (sp, second) = (s.space(), line_bars(&s)[1].0 - 1);
    for (k, first) in [(0, 0), (1, second)] {
        let (ends, starts) = barlines(&s);
        let at = (starts[k], staff_y(&s, first));
        s.drag(at, (at.0 - 3.0 * sp, at.1));
        assert!(same_but(&barlines(&s).1, &starts, &[]), "line {}: no further left than it was: {:?}", k + 1, barlines(&s).1);
        s.count_reads();
        let (reads, (_, mid)) = s.drag_with(at, (at.0 + 3.0 * sp, at.1), LMB, |s| (s.reads(), barlines(s)));
        let (after, starts2) = barlines(&s);
        assert!(reads.is_empty() && (mid[k] - starts[k] - 3.0 * sp).abs() < 1.0, "line {}: its start 3 spaces right as it goes: {starts:?} {mid:?}", k + 1);
        assert!((starts2[k] - starts[k] - 3.0 * sp).abs() < 1.0 && same_but(&starts2, &starts, &[k]) && same_but(&after, &ends, &[]),
                "line {}: let go, kept there; every barline after it where it was: {starts:?} {starts2:?}", k + 1);
        assert!(s.st()["sel_barline"].is_null(), "a line's first isn't selected");
    }
    assert_eq!((s.data("line_before"), s.data("bar_room")), (format!("0:3;{}:3", second * 4), format!("0:-3;{}:-3", second * 4)));
    let _ = (ends, starts);
}

#[test]
fn a_barline_stretched_as_laid_out_with_focus_on_staves() {
    let _one = alone();
    let s = session();
    s.click(s.bar_point_at(1, 0.5, 1, 2.0));
    s.keys(&[6]);                                             // (Ctrl+F: Focus on staves)
    s.idle(2);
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
    assert!(near(w, f) && s.data("bar_room").is_empty(), "the stretch as laid out: {w} for {f}");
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
