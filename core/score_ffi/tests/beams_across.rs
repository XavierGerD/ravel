//! Beams across a barline: two bars' beams joined, or a note broken from its beam and beamed on into the
//! next bar ("Join the beam to the note before" on a bar's first note; the selected notes under one beam,
//! across the barline and the items there too); one way for all their stems, X turning them all; on pages,
//! in two pieces across a line's end.
use crate::common;
use common::*;

/// a project's value written as the core plans it
fn project_write(s: &Session, op: Value) { for w in list(&call!(ScoreCore_ProjectWrite, op)) { s.h.project_set_bytes("ScoreEditor", &str_of(&w["key"]), str_of(&w["value"]).as_bytes()); } }
fn edited(s: &Session) { call!(ScoreCore_EditorFrame, json!({ "id": s.id, "op": "edited" })); s.idle(2); }
/// the selected notes' beams so (null: as the score puts them), the score read again
fn look(s: &Session, value: Value) { s.act("look", json!({ "kind": "beam", "value": value })); s.idle(2); }
/// two bars of 8ths, those at `sel` (by their place) selected
fn eighths(sel: &[i64]) -> Vec<N> {
    (0..16).map(|i| { let x = n(i * 480, (i + 1) * 480, 72 + (i % 5) as i32); if sel.contains(&i) { x.sel() } else { x } }).collect()
}
/// the flags kept with item k's notes (by their place in it)
fn flags(s: &Session, k: usize) -> Vec<String> {
    let mut v: Vec<String> = s.clip_data(0, k, "notation").split([' ', ';', '\n']).filter(|x| !x.is_empty()).map(String::from).collect();
    v.sort();
    v
}
/// the beams drawn: (first tick, last tick across a barline)
fn beams(s: &Session) -> Vec<(i64, Option<i64>)> {
    s.marks_of("beam").iter().map(|m| (num(&m["tick"]) as i64, m["t2"].as_f64().map(|t| t as i64))).collect()
}
/// each chord's stem, by its tick
fn stems(s: &Session) -> Vec<(i64, String)> {
    let mut v: Vec<(i64, String)> = s.find(json!({})).iter().map(|h| (num(&h["ev"]["tick"]) as i64, str_of(&h["ev"]["stem"]))).collect();
    v.sort();
    v.dedup();
    v
}

#[test]
fn a_bars_last_note_beamed_on_into_the_next_bar() {
    let _one = alone();
    // (the bar's last 8th and the next bar's first two, under one beam: broken from the one before it)
    let s = Session::new(flute(8.0, &eighths(&[7, 8, 9])));
    s.idle(2);
    assert_eq!(beams(&s).len(), 8, "a beam a beat");
    look(&s, json!("together"));
    assert_eq!(flags(&s, 0), ["3360:b", "3840:j", "4320:j"]);
    assert_eq!(s.undo().last().map(String::as_str), Some("beaming"), "one undo step");
    let b = beams(&s);
    assert!(b.contains(&(3360, Some(4320))) && !b.iter().any(|x| x.0 == 2880), "the 8th before it on its own: {b:?}");
    let st = stems(&s);
    let way = |t: i64| st.iter().find(|x| x.0 == t).map(|x| x.1.clone());
    assert!(way(3360) == way(3840) && way(3840) == way(4320), "one way: {st:?}");
    // (and back: as the score beams them)
    look(&s, Value::Null);
    assert!(flags(&s, 0).is_empty(), "{:?}", flags(&s, 0));
    assert_eq!(beams(&s).len(), 8);
}

#[test]
fn two_beams_joined_across_the_barline_and_the_items_there() {
    let _one = alone();
    // (bar 1 one item, bar 2 another: the beam before the barline and the one after, selected)
    let notes = eighths(&[6, 7, 8, 9]);
    let s = Session::new(project(vec![track("Flute", vec![item(0.0, 2.0, &notes[..8]), item(2.0, 2.0, &notes[8..].iter().map(|x| N { s: x.s - 3840, e: x.e - 3840, ..*x }).collect::<Vec<_>>())])]));
    s.idle(2);
    look(&s, json!("together"));
    assert_eq!((flags(&s, 0), flags(&s, 1)), (vec!["3360:j".to_string()], vec!["0:j".to_string(), "480:j".to_string()]), "each item's own");
    assert!(beams(&s).contains(&(2880, Some(4320))), "{:?}", beams(&s));
    // (one note joined by itself: the next bar's first, to the beam before it)
    let s = Session::new(flute(8.0, &eighths(&[8])));
    s.idle(2);
    look(&s, json!("j"));
    assert!(beams(&s).contains(&(2880, Some(4320))), "{:?}", beams(&s));
}

#[test]
fn x_turns_every_stem_of_a_beam_across_the_barline() {
    let _one = alone();
    for page in ["0", "1"] {
        let p = project(vec![track("Flute", vec![item(0.0, 8.0, &eighths(&[9])).data("notation", "3840:j")])]).setting("page", page);
        let s = Session::new(p);
        s.idle(2);
        let way = |s: &Session| { let st = stems(s); [2880, 3360, 3840, 4320].map(|t| st.iter().find(|x| x.0 == t).unwrap().1.clone()) };
        let before = way(&s);
        assert!(before.iter().all(|w| *w == before[0]), "page {page}: {before:?}");
        s.keys(&['x' as i64]);
        let after = way(&s);
        assert!(after.iter().all(|w| *w == after[0]) && after[0] != before[0], "page {page}: all turned, those before the barline too: {after:?}");
    }
}

#[test]
fn across_a_lines_end_in_two_pieces() {
    let _one = alone();
    let s = Session::new(flute(8.0, &eighths(&[8])).setting("page", "1"));
    s.idle(2);
    look(&s, json!("j"));
    project_write(&s, json!({ "op": "breaks", "map": [[0, hex("line")]] }));
    edited(&s);
    let lines: Vec<(i64, i64)> = list(&s.pages()["systems"]).iter().map(|sy| (num(&sy["m1"]) as i64, num(&sy["m2"]) as i64)).collect();
    assert_eq!(lines[0], (1, 1), "the line's end after bar 1: {lines:?}");
    let b = beams(&s);
    assert!(b.contains(&(2880, Some(3360))) && b.contains(&(3840, Some(4320))), "a piece on each line: {b:?}");
    // (X on the second line's piece: the first's stems turn with it)
    let before = stems(&s);
    s.keys(&['x' as i64]);
    let after = stems(&s);
    for t in [2880, 3360, 3840, 4320] {
        let w = |l: &[(i64, String)]| l.iter().find(|x| x.0 == t).unwrap().1.clone();
        assert_ne!(w(&before), w(&after), "{t}: {before:?} {after:?}");
    }
}
