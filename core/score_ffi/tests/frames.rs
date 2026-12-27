//! The editor's frames (frame.rs): drawn once for what changed, then not; the score read for what the project says
//! changed and no more; a note dragged laid out where it goes, nothing read till it's let go; every instrument hidden, or
//! a score that can't be read: said in its place; a pinch with a dialog open; playing with bars selected, then paused;
//! the layout's own step undone in REAPER.
mod common;
use common::*;
use score_host::Host;

/// whether a score's drawn: its noteheads
fn shown(s: &Session) -> bool { s.ops().iter().any(|o| o.is_head()) }
fn started() -> Session {
    let s = Session::new(common::edit::scale().setting("page", "1"));
    s.idle(4);
    s
}

#[test]
fn drawn_as_something_opens_then_not() {
    let _one = alone();
    let s = started();
    s.win(|w| { (w.mx, w.my) = (600.0, 400.0); w.by_hand = true; w.input = None; w.still = true });
    s.idle(2);
    let opens: [(&str, &dyn Fn(&Session)); 4] = [
        ("a dialog", &|s| { s.act("page_setup", json!({})); }),
        ("Instrument Setup", &|s| s.tab_menu("score", "Instrument setup")),
        ("a message", &|s| { call!(ScoreCore_EditorSay, json!({ "id": s.id, "op": "say", "text": "Hello" })); }),
        ("a notice", &|s| { call!(ScoreCore_EditorSay, json!({ "id": s.id, "op": "notice", "text": "x", "secs": 100 })); }),
    ];
    for (what, open) in opens {
        let was = s.win(|w| w.draws);
        open(&s);
        s.idle(30);
        let n = s.win(|w| w.draws) - was;
        let st = s.st();
        assert!((1..=3).contains(&n) && ["dialog", "setup", "said", "notice"].iter().any(|k| !st[*k].is_null()), "{what} open: drawn as it opens, then not: {n}");
        s.keys(&[ESC]);
    }
}

#[test]
fn read_for_what_changed() {
    let _one = alone();
    let s = started();
    s.count_reads();
    s.idle(20);
    assert!(s.reads().is_empty(), "nothing changed: nothing read");
    s.h.track_set(s.track(0), "Other.thing", "1");
    s.idle(3);
    assert!(s.reads().is_empty(), "the project's count alone: nothing read");
    s.count_reads();
    s.h.track_name_set(s.track(0), b"Oboe");
    s.idle(3);
    assert_eq!(s.reads(), ["(score)", "Oboe"], "a track's name: that track");
}

#[test]
fn a_note_dragged_laid_out_where_it_goes() {
    let _one = alone();
    let s = started();
    let h = s.heads()[1];
    let laid = |s: &Session| s.find(json!({ "ids": true })).iter().map(|h| h["note"]["pitch"].as_i64().unwrap()).collect::<Vec<_>>();
    let before = laid(&s);
    s.count_reads();
    s.mouse(h, LMB);
    for k in 1..5 { s.mouse((h.0, h.1 - 3.0 * k as f64), LMB) }
    let (held, during) = (laid(&s), s.reads());
    s.count_reads();
    s.up();
    s.idle(3);
    assert!(before != held && held == laid(&s) && during.is_empty() && s.reads().first().map(String::as_str) == Some("(score)"),
            "shown there at once, nothing read; let go: read, there: {before:?} {held:?} {during:?}");
}

#[test]
fn nothing_to_show_and_back() {
    let _one = alone();
    let s = started();
    let hide = |v: &[u8]| { for t in 0..s.h.track_count().unwrap() as usize { s.h.track_set_bytes(s.track(t), "ScoreEditor.hidden", v); } s.idle(3) };
    hide(b"1");
    assert!(!shown(&s) && s.message().unwrap_or_default().contains("hidden"), "every instrument hidden: no score, said why: {:?}", s.message());
    hide(b"");
    assert!(shown(&s) && s.message().is_none(), "shown again: the score, nothing said");
}

#[test]
fn a_score_that_can_t_be_read() {
    let _one = alone();
    let s = Session::new(common::edit::scale_cc(&[cc(0, 15, 3)]).setting("page", "1"));
    s.idle(4);
    // (a marking repeated at no place: the core's own error; said in its place, the editor going on)
    let clip = s.clips(0)[0];
    s.h.clip_set(clip, &format!("{EXT}mark_repeats"), "15:.");
    s.idle(3);
    let (none, said) = (!shown(&s), s.message().unwrap_or_default());
    s.win(|w| w.still = true);
    let n = s.draws(|s| s.idle(20));
    s.h.clip_set(clip, &format!("{EXT}mark_repeats"), "");
    s.idle(3);
    assert!(none && said.starts_with("Error: ") && n == 0 && shown(&s) && s.message().is_none(), "{none} {said:?} {n} {:?}", s.message());
}

#[test]
fn a_pinch_with_a_dialog_open() {
    let _one = alone();
    let s = Session::with(common::edit::scale().setting("page", "1"), |w, _| w.pinch = Some(1.0));
    s.idle(4);
    let sp = s.space();
    s.win(|w| { (w.mx, w.my) = (600.0, 400.0); w.pinch = Some(1.25) });
    s.idle(2);
    let wide = s.space();
    s.win(|w| { w.by_hand = true; w.input = None });
    s.act("page_setup", json!({}));
    s.idle(2);
    s.win(|w| w.pinch = Some(1.25));
    s.idle(2);
    assert!((wide / sp - 1.25).abs() < 1e-6 && s.st()["dialog"].is_object() && s.space() == wide, "zoomed by it; a dialog open: not: {sp} {wide} {}", s.space());
    s.keys(&[ESC]);
}

#[test]
fn playing_with_a_bar_selected_then_paused() {
    let _one = alone();
    let s = Session::new(project(vec![track("Flute", vec![item(0.0, 8.0, &common::edit::scale().tracks[0].items[0].notes)]), track("Oboe", vec![])]).setting("page", "1"));
    s.idle(3);
    let solo = || [0, 1].map(|t| s.h.track_value(s.track(t), "I_SOLO").unwrap_or(0.0));
    s.h.track_value_set(s.track(0), "I_SOLO", 1.0);
    s.select_bars((1, 0), (1, 0));
    let was = solo();
    s.h.play();
    s.idle(3);
    let playing = solo();
    s.h.pause();
    s.idle(2);
    assert!(playing == [2.0, 0.0] && solo() == was, "its instrument soloed, no other; paused: each as it was: {was:?} {playing:?} {:?}", solo());
}

#[test]
fn the_layout_s_step_undone_in_reaper() {
    let _one = alone();
    let s = started();
    let size = s.st()["staff_mm"].clone();
    s.type_in("4|0|0");
    s.act("page_setup", json!({}));
    s.win(|w| w.input = None);
    s.idle(3);
    let small = s.st()["staff_mm"].clone();
    assert!(s.h.undo());                                   // (REAPER's own Edit > Undo, not the editor's key)
    s.idle(3);
    assert!(small == json!(4.0) && s.st()["staff_mm"] == size, "the staff size typed, then undone: as it was: {size} {small} {}", s.st()["staff_mm"]);
}
