//! Common and cut time: a 4/4 time signature drawn as C, a 2/2 one as ¢, kept with the project by the
//! bar's place; through the bars after it in the same time signature, numbers again where asked.
use crate::common;
use common::edit::char_of;
use common::*;

/// an act, the notice cleared before it: the undo steps it made
fn act(s: &Session, name: &str, facts: Value) -> Vec<String> {
    let n = s.undo().len();
    call!(ScoreCore_EditorSay, json!({ "id": s.id, "op": "clear_notice" }));
    s.act(name, facts);
    s.idle(2);
    s.undo()[n..].to_vec()
}
/// where the score shows a time signature: its bars, from 0
fn signatures(s: &Session) -> Vec<i64> { s.idle(1); let mut v: Vec<i64> = s.marks_of("timesig").iter().map(|m| num(&m["bar"]) as i64).collect(); v.sort(); v }
/// how many C, ¢ and 4s are drawn
fn drawn(s: &Session) -> (usize, usize, usize) {
    (s.glyphs_of(&char_of("timeCommon")).len(), s.glyphs_of(&char_of("timeCut")).len(), s.glyphs_of(&char_of("time4")).len())
}
/// the project's first bars: "start num/den"
fn bars(s: &Session, n: i32) -> Vec<String> { (0..n).map(|m| { let (a, _, num, den) = s.h.measure(m).unwrap(); format!("{a} {num}/{den}") }).collect() }

/// six bars of quarters, 4/4
fn session() -> Session {
    let ns: Vec<N> = (1..=24).map(|i| n((i - 1) * Q, i * Q, 60 + ((i * 5) % 12) as i32).vel(100)).collect();
    let s = Session::new(flute(11.0, &ns));
    s.idle(3);
    s
}

#[test]
fn common_and_cut_time() {
    let _one = alone();
    let s = session();
    assert_eq!((signatures(&s), drawn(&s)), (vec![0], (0, 0, 2)), "4/4 to start with, as numbers");
    assert_eq!(act(&s, "time_signature", json!({ "m": 0, "num": 4, "den": 4, "sym": "common" })), ["common time"]);
    assert_eq!((signatures(&s), drawn(&s), s.data("time_symbols")), (vec![0], (1, 0, 0), "0.000000:common;".into()), "C in place of 4/4");
    assert_eq!(act(&s, "time_signature", json!({ "m": 3, "sym": "cut" })), ["cut time"]);
    assert_eq!((signatures(&s), drawn(&s), bars(&s, 5)), (vec![0, 3], (1, 1, 0), ["0 4/4", "4 4/4", "8 4/4", "12 2/2", "16 2/2"].map(String::from).to_vec()),
               "¢ from bar 4 on: 2/2, the bars after it too");
    assert_eq!(act(&s, "time_signature", json!({ "m": 1, "num": 4, "den": 4 })), ["time signature 4/4"]);
    assert_eq!((signatures(&s), drawn(&s)), (vec![0, 1, 3], (1, 1, 2)), "4/4 chosen at bar 2: numbers again there, where C went on");
    assert_eq!(act(&s, "time_signature", json!({ "m": 1, "sym": "common" })), ["common time"]);
    assert_eq!((signatures(&s), drawn(&s), s.data("time_symbols")), (vec![0, 3], (1, 1, 0), "0.000000:common;12.000000:cut;".into()),
               "C again at bar 2: the one at bar 1 goes on, nothing kept for it");
    assert_eq!(act(&s, "time_signature", json!({ "m": 0, "num": 3, "den": 4, "sym": "common" })), ["time signature 3/4"]);
    assert_eq!(drawn(&s).0, 0, "C asked for a 3/4 bar: numbers");
}

#[test]
fn typed_and_deleted() {
    let _one = alone();
    let s = session();
    let r = s.act("time_signature", json!({ "m": 2, "typed": ["c|"] }));
    s.idle(2);
    assert_eq!((s.undo().last().cloned(), signatures(&s), drawn(&s).1), (Some("cut time".into()), vec![0, 2], 1), "C| typed: cut time {r}");
    act(&s, "time_signature", json!({ "m": 0, "sym": "common" }));
    act(&s, "time_signature", json!({ "m": 2, "num": 4, "den": 4 }));
    assert_eq!((signatures(&s), drawn(&s)), (vec![0, 2], (1, 0, 2)), "4/4 at bar 3 after C");
    let there = s.marks_of("timesig").into_iter().find(|m| num(&m["bar"]) == 2.0).unwrap();
    s.select_mark(&there);
    s.act("delete_mark", json!({}));
    s.idle(2);
    assert_eq!((signatures(&s), drawn(&s), s.data("time_symbols")), (vec![0], (1, 0, 0), "0.000000:common;".into()), "that deleted: C goes on");
}
