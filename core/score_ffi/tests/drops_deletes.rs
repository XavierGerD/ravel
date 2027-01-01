//! What was dragged and let go, done with by the core (drops.rs, on desk.rs's edits), and what's deleted (deletes.rs):
//! one undo step each. A custom marking or an articulation dragged onto another note is that note's; a slur's pin
//! dragged keeps its shape; a voice 2 hairpin's end moves its own voice's dynamics. Delete on a marking selected, on
//! a box of them, on those Filter by selected, on a tied note's second head, on a bar with a clef change.
use crate::common;
use common::*;

fn select(s: &Session, of: impl Fn(usize) -> bool) { s.piano_roll(0, |v| for (i, n) in v.iter_mut().enumerate() { n.sel = of(i + 1) }) }
fn mark_where(s: &Session, of: impl Fn(&Value) -> bool) -> Option<Value> { s.marks(json!({})).into_iter().find(|m| of(m)) }
fn note_at(s: &Session, tick: i64) -> P { s.hit_center(&s.find(json!({ "tick": tick }))[0]) }
/// dragged from a to b and let go: the undo steps it made
fn dropped(s: &Session, a: P, b: P) -> Vec<String> { let n = s.undo().len(); s.drag(a, b); s.idle(2); s.undo()[n..].to_vec() }
/// a point of a marking's, as drawn (a slur's curve, a hairpin's anchors: at k from 1)
fn point(s: &Session, m: &Value, k: usize) -> P {
    let p = if m["curve"].is_object() { list(&m["curve"]["pts"]) } else { list(&m["anchors"]) };
    s.placed().mark_screen(m, num(&p[2 * k - 2]), num(&p[2 * k - 1]))
}

/// as %.6g has it
fn g6(x: f64) -> String {
    let d = (5 - x.abs().log10().floor() as i32).max(0) as usize;
    let s = format!("{x:.d$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// six bars of quarters: dolce on note 2, a slur over 5 to 7, bar 3 in voice 2 with p and a crescendo, a staccato on 13
fn to_drop() -> Session {
    let notes: Vec<N> = (0..24).map(|i| { let x = n(i * Q, (i + 1) * Q, 72 + (i % 4 % 3) as i32); if (8..12).contains(&i) { x.chan(1) } else { x } }).collect();
    let mut p = flute(12.0, &notes).setting("page", "1");
    p.tracks[0].items[0] = p.tracks[0].items[0].clone().data("custom_marks", "960|73||dolce;");
    let s = common::edit::edit(p);
    s.idle(3);
    select(&s, |i| (5..=7).contains(&i));
    s.act("slur", json!({}));
    select(&s, |i| (9..=11).contains(&i));
    s.act("dynamic", json!({ "name": "p" }));
    s.act("hairpin", json!({ "dir": 1 }));
    select(&s, |i| i == 13);
    s.act("artic", json!({ "name": "staccato", "states": [[15, 3]] }));
    select(&s, |_| false);
    s.idle(2);
    s
}

#[test]
fn a_custom_marking_onto_another_note() {
    let _one = alone();
    let s = to_drop();
    let dolce = |s: &Session| mark_where(s, |m| m["label"] == "dolce").expect("dolce");
    let m = dolce(&s);
    let (at, to) = (s.mark_center(&m), note_at(&s, 3 * Q));
    assert_eq!(num(&m["tick"]), 960.0);
    assert_eq!(dropped(&s, at, (to.0, at.1)), ["move dolce"], "one step");
    assert_eq!((s.clip_data(0, 0, "custom_marks"), num(&dolce(&s)["tick"]), s.st()["sel_mark"].is_null()), ("2880.000|72||dolce".into(), 2880.0, true),
               "that note's, selected no more");
    let at = s.mark_center(&dolce(&s));
    assert!(dropped(&s, at, (at.0 + 8.0, at.1)).is_empty() && s.clip_data(0, 0, "custom_marks") == "2880.000|72||dolce", "let go nearest its own note: nothing done");
}

#[test]
fn an_articulation_onto_another_note() {
    let _one = alone();
    let s = to_drop();
    let stacc = |s: &Session| mark_where(s, |m| m["name"] == "staccato").expect("the staccato");
    let m = stacc(&s);
    assert_eq!(num(&m["tick"]), 11520.0);
    let (at, to, before) = (s.mark_center(&m), note_at(&s, 16 * Q), s.lane(0, 15));
    assert_eq!(dropped(&s, at, (to.0, at.1)), ["move staccato"], "one step");
    assert!(s.lane(0, 15) != before && s.selected(0) == [16 * Q], "off its own, on that one, which is then selected: {before:?} {:?} {:?}", s.lane(0, 15), s.selected(0));
    assert_eq!(num(&stacc(&s)["tick"]), 15360.0, "drawn there");
}

#[test]
fn a_slurs_pin_dragged() {
    let _one = alone();
    let s = to_drop();
    let m = mark_where(&s, |m| m["curve"].is_object()).expect("the slur");
    let t = num(&m["tick"]);
    s.click(s.mark_center(&m));
    let sp = s.space();
    let pin = point(&s, &m, 2);
    assert_eq!(dropped(&s, pin, (pin.0 + sp * 2.0 / 3.0, pin.1 - sp * 4.0 / 3.0)), ["reshape slur"]);
    assert_eq!(s.track_data(0, "slurs"), format!("{}:0,0,0.667,-1.333,0,0,0,0", g6(t / 960.0)), "its shape kept with the track");
    assert!(!s.st()["sel_mark"].is_null(), "still selected");
}

#[test]
fn a_voice_2_hairpins_end_a_note_later() {
    let _one = alone();
    let s = to_drop();
    let m = mark_where(&s, |m| m["kind"] == "pin").expect("the crescendo");
    s.click(s.mark_center(&m));
    let (end, to) = (point(&s, &m, 2), note_at(&s, 11 * Q));
    let lane = |s: &Session| { let mut v: Vec<(i64, i32, i32)> = s.ccs_of(0, 11).iter().map(|c| (c.t, c.v, c.chan)).collect(); v.sort(); v };
    let before = lane(&s);
    assert_eq!(dropped(&s, end, (to.0 + 2.0, end.1)), ["move hairpin endpoint"]);
    let after = lane(&s);
    assert!(after != before && after.len() == before.len() && after.iter().all(|c| c.2 == 1), "its own voice's dynamics moved, nothing in voice 1's: {before:?} {after:?}");
}

/// two bars of quarters (the fourth tied over the barline) and four more from bar 3; p on 1, dolce and a staccato on
/// 2, ff and largo on 5, an alto clef change at 10560
fn to_delete() -> Session {
    let notes = [(0, 960, 72), (960, 1920, 74), (1920, 2880, 76), (2880, 5760, 77), (7680, 8640, 72), (9600, 10560, 74), (10560, 11520, 76), (11520, 12480, 77)];
    let s = Session::new(flute(16.0, &notes.map(|(a, b, p)| n(a, b, p).vel(80))));
    s.idle(3);
    select(&s, |i| i == 1);
    s.act("dynamic", json!({ "name": "p" }));
    select(&s, |i| i == 2);
    s.act("custom", json!({ "text": "dolce", "effect": "none" }));
    s.act("artic", json!({ "name": "staccato", "states": [[15, 3]] }));
    select(&s, |i| i == 5);
    s.act("dynamic", json!({ "name": "ff" }));
    s.act("custom", json!({ "text": "largo", "effect": "none" }));
    track_write(s.h, s.track(0), json!({ "op": "clef_change", "tick": 10560, "clef": hex("alto") }));
    select(&s, |_| false);
    call!(ScoreCore_EditorFrame, json!({ "id": s.id, "op": "edited" }));
    s.idle(3);
    s
}
fn bars(s: &Session) -> String { let b = s.st()["sel_bars"].clone(); format!("{}-{}", b["a"]["bar"], b["b"]["bar"]) }
fn kinds(s: &Session) -> Vec<String> {
    let mut v: Vec<String> = s.marks(json!({})).iter().filter(|m| ["text", "dyn", "artic"].contains(&m["kind"].as_str().unwrap_or(""))).map(|m| format!("{} {}", str_of(&m["kind"]), m["tick"])).collect();
    v.sort();
    v
}
fn pressed(s: &Session) -> Vec<String> { let n = s.undo().len(); s.keys(&[DELETE]); s.idle(3); s.undo()[n..].to_vec() }

#[test]
fn markings_deleted() {
    let _one = alone();
    let s = to_delete();
    assert_eq!(kinds(&s), ["artic 960", "dyn 0", "dyn 7679", "text 7680", "text 960"]);
    s.select_mark(&mark_where(&s, |m| m["label"] == "dolce").unwrap());
    assert_eq!((pressed(&s), kinds(&s), s.st()["sel_mark"].is_null()), (vec!["remove dolce".to_string()], vec!["artic 960".to_string(), "dyn 0".into(), "dyn 7679".into(), "text 7680".into()], true),
               "a custom marking selected: gone, one step, the others kept (212)");
    let later: Vec<Value> = s.marks(json!({})).into_iter().filter(|m| num(&m["tick"]) >= 7679.0 && (m["kind"] == "text" || m["kind"] == "dyn")).map(|m| m["i"].clone()).collect();
    s.sel(json!({ "op": "marks", "is": later }));
    assert_eq!((pressed(&s), kinds(&s), s.st()["sel_marks"].is_null()), (vec!["delete 2 markings".to_string()], vec!["artic 960".to_string(), "dyn 0".into()], true), "a box's: both in one step");

    let n = s.undo().len();
    s.tab_menu("filter", "Filter by>Slurs");
    let none = (s.notice(), s.undo().len() - n);
    s.tab_menu("filter", "Filter by>Articulations");
    let one = (s.notice(), s.undo().len() - n);
    assert_eq!((none, one), ((Some("No slurs in the score.".into()), 0), (Some("Selected 1 articulations in the score.".into()), 0)), "Filter by: said, no step");
    assert_eq!((pressed(&s), kinds(&s)), (vec!["delete 1 markings".to_string()], vec!["dyn 0".to_string()]), "Delete: those gone, one step");
}

#[test]
fn a_tied_piece_and_a_bar_deleted() {
    let _one = alone();
    let s = to_delete();
    s.click(note_at(&s, 4 * Q));
    assert_eq!(s.st()["piece_tick"], 3840.0, "the tied note's second head");
    assert_eq!(pressed(&s), ["delete notes"]);
    assert_eq!(s.notes()[3..5].iter().map(|n| (n.s, n.e)).collect::<Vec<_>>(), [(2880, 3840), (7680, 8640)], "that piece alone goes");

    assert!(!s.clefs(0).is_empty());
    s.select_bars((1, 2), (1, 2));
    s.set("reselect", json!(true));
    call!(ScoreCore_EditorFrame, json!({ "id": s.id, "op": "edited" }));
    s.idle(3);
    assert_eq!((bars(&s), s.selected(0)), ("2-2".into(), vec![7680, 9600, 10560]), "bar 3 selected, its notes with it");
    assert_eq!(pressed(&s), ["delete notes"], "Delete: one step");
    assert_eq!((s.clefs(0), s.notes().iter().map(|n| n.s).collect::<Vec<_>>()), (vec![], vec![0, 960, 1920, 2880, 11520]), "its notes and its clef change gone");
}
