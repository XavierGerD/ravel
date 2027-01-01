//! Rests moved up or down by hand: dragged from line to space to line, Up and Down on the one selected, a bar's rest
//! too; whole and half rests off the staff on their ledger lines; kept with the staff by tick and voice, one undo step,
//! and gone with the rest when it's deleted.
use crate::common;
use common::draw::{glyph, Kind, Op};
use common::edit::*;
use common::*;

/// a half note and a half rest, a bar's rest, a quarter note then a quarter and a half rest
fn rests() -> Project { flute(12.0, &[n(0, 2 * Q, 72), n(8 * Q, 9 * Q, 72)]) }

/// the first staff's lines, from the top
fn lines(s: &Session) -> Vec<f64> {
    let mut v: Vec<f64> = s.score_ops().iter().filter(|o| o.is(Kind::Rect) && o.w > 50.0 && o.h < 2.0).map(|o| o.y + o.h / 2.0).collect();
    v.sort_by(f64::total_cmp);
    v.dedup_by(|a, b| (*a - *b).abs() < 0.5);
    v.truncate(5);
    v
}
/// a glyph's staff position (0: the bottom line, 8: the top one)
fn pos(s: &Session, o: &Op) -> f64 { 8.0 - (o.base() - lines(s)[0]) / (s.space() / 2.0) }
/// the rest at a tick: its mark
fn rest_at(s: &Session, tick: i64) -> Value {
    s.marks_of("rest").into_iter().find(|m| m["tick"].as_f64() == Some(tick as f64)).unwrap_or_else(|| panic!("no rest at {tick}"))
}
/// the glyph drawn nearest a rest's mark
fn drawn(s: &Session, g: &str, tick: i64) -> Op {
    let x = s.mark_center(&rest_at(s, tick)).0;
    s.glyphs_of(g).into_iter().min_by(|a, b| (a.x - x).abs().total_cmp(&(b.x - x).abs())).unwrap()
}
/// the short thin rects under a glyph: ledger lines (their heights, from the top)
fn ledgers(s: &Session, o: &Op) -> Vec<f64> {
    let staff = lines(s);
    let mut v: Vec<f64> = s.score_ops().iter()
        .filter(|r| r.is(Kind::Rect) && r.w < 50.0 && r.w > 4.0 && r.h < 2.0 && r.x <= o.x && r.x + r.w >= o.x + 4.0)
        .map(|r| r.y + r.h / 2.0).filter(|y| staff.iter().all(|l| (l - y).abs() > 0.5)).collect();
    v.sort_by(f64::total_cmp);
    v
}

#[test]
fn a_rest_dragged_from_line_to_space() {
    let _one = alone();
    let s = edit(rests());
    let sp = s.space();
    let q = drawn(&s, glyph::REST_QUARTER, 9 * Q);
    assert!((pos(&s, &q) - 4.0).abs() < 0.1, "on the middle line: {}", pos(&s, &q));
    let at = s.mark_center(&rest_at(&s, 9 * Q));
    s.click(at);
    assert_eq!(s.picked(), "rest");
    let undos = s.undo().len();
    // (1.3 spaces up: to the nearest line or space, 1.5)
    s.drag(at, (at.0, at.1 - 1.3 * sp));
    assert_eq!(s.track_data(0, "marks_dy"), format!("rest:{}:1=-1.5;", 9 * Q));
    let q = drawn(&s, glyph::REST_QUARTER, 9 * Q);
    assert!((pos(&s, &q) - 7.0).abs() < 0.1, "three positions up: {}", pos(&s, &q));
    assert_eq!((s.undo().len(), s.last_undo().as_str()), (undos + 1, "move rest"), "one undo step");
    assert_eq!(s.picked(), "rest", "still selected");
    assert!(ledgers(&s, &q).is_empty(), "a quarter rest takes no ledger lines");
    let h = drawn(&s, glyph::REST_HALF, 10 * Q);
    assert!((pos(&s, &h) - 4.0).abs() < 0.1, "the other rests stay");
}

#[test]
fn up_and_down_on_the_rest_selected() {
    let _one = alone();
    let s = edit(rests());
    s.click(s.mark_center(&rest_at(&s, 10 * Q)));
    s.keys(&[UP]);
    assert_eq!(s.track_data(0, "marks_dy"), format!("rest:{}:1=-0.5;", 10 * Q));
    assert_eq!((s.last_undo().as_str(), s.picked().as_str()), ("move rest", "rest"));
    s.keys(&[UP, UP, UP, UP, UP]);
    let h = drawn(&s, glyph::REST_HALF, 10 * Q);
    assert!((pos(&s, &h) - 10.0).abs() < 0.1, "sitting on the first ledger line over the staff: {}", pos(&s, &h));
    let want = lines(&s)[0] - s.space();
    assert_eq!(ledgers(&s, &h).len(), 1);
    assert!((ledgers(&s, &h)[0] - want).abs() < 0.6, "its ledger line under it: {:?} {want}", ledgers(&s, &h));
    s.keys(&[UP]);
    assert_eq!(ledgers(&s, &drawn(&s, glyph::REST_HALF, 10 * Q)).len(), 1, "in the space over it: that line still");
    s.keys(&[DOWN, DOWN, DOWN, DOWN, DOWN, DOWN, DOWN]);
    assert_eq!(s.track_data(0, "marks_dy"), "", "back where the score puts it: nothing kept");
    assert!(ledgers(&s, &drawn(&s, glyph::REST_HALF, 10 * Q)).is_empty());
    s.keys(&[DOWN, DOWN, DOWN, DOWN, DOWN, DOWN]);
    let h = drawn(&s, glyph::REST_HALF, 10 * Q);
    assert!((pos(&s, &h) + 2.0).abs() < 0.1, "under the staff: {}", pos(&s, &h));
    assert_eq!(ledgers(&s, &h).len(), 1, "on its ledger line");
}

#[test]
fn a_bars_rest_moved() {
    let _one = alone();
    let s = edit(rests());
    let sp = s.space();
    let w = drawn(&s, glyph::REST_WHOLE, 4 * Q);
    assert!((pos(&s, &w) - 6.0).abs() < 0.1, "hanging from the fourth line: {}", pos(&s, &w));
    let at = s.mark_center(&rest_at(&s, 4 * Q));
    s.click(at);
    assert_eq!(s.picked(), "rest", "a bar's rest is picked too");
    s.drag(at, (at.0, at.1 - 3.0 * sp));
    assert_eq!(s.track_data(0, "marks_dy"), format!("rest:{}:1=-3;", 4 * Q));
    let w = drawn(&s, glyph::REST_WHOLE, 4 * Q);
    assert!((pos(&s, &w) - 12.0).abs() < 0.1, "{}", pos(&s, &w));
    let top = lines(&s)[0];
    let l = ledgers(&s, &w);
    assert_eq!(l.len(), 2, "the ledger lines up to the one it hangs from: {l:?}");
    assert!((l[0] - (top - 2.0 * sp)).abs() < 0.6 && (l[1] - (top - sp)).abs() < 0.6, "{l:?} {top}");
}

#[test]
fn kept_by_voice_and_gone_with_the_rest() {
    let _one = alone();
    // (two voices: a rest of each at the second beat)
    let s = edit(flute(4.0, &[n(0, Q, 72), n(2 * Q, 4 * Q, 72), n(0, Q, 64).chan(1), n(2 * Q, 4 * Q, 64).chan(1)]));
    let both: Vec<Value> = s.marks_of("rest").into_iter().filter(|m| m["tick"].as_f64() == Some(Q as f64)).collect();
    assert_eq!(both.len(), 2, "a rest of each voice");
    let lower = both.iter().max_by(|a, b| s.mark_center(a).1.total_cmp(&s.mark_center(b).1)).unwrap().clone();
    s.click(s.mark_center(&lower));
    s.keys(&[DOWN]);
    assert_eq!(s.track_data(0, "marks_dy"), format!("rest:{Q}:2=0.5;"), "kept with its voice");
    let lower = s.marks_of("rest").into_iter().filter(|m| m["tick"].as_f64() == Some(Q as f64)).max_by(|a, b| s.mark_center(a).1.total_cmp(&s.mark_center(b).1)).unwrap();
    s.click(s.mark_center(&lower));
    s.keys(&[DELETE]);
    assert_eq!(s.last_undo(), "delete voice 2", "a rest of voice 2: voice 2 out of its bar");
    assert_eq!(s.track_data(0, "marks_dy"), "", "its height gone with it");
}
