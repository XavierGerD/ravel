//! Unmeasured bars (ROADMAP 178): the bars selected made one without a time signature, their notes, the bars after and
//! what's kept by bar where they were; and measured again.
mod common;
use common::*;

/// an act, the notice cleared before it: the undo steps it made
fn act(s: &Session, name: &str, facts: Value) -> Vec<String> {
    let n = s.undo().len();
    call!(ScoreCore_EditorSay, json!({ "id": s.id, "op": "clear_notice" }));
    s.act(name, facts);
    s.idle(2);
    s.undo()[n..].to_vec()
}
/// the project's first bars: "start num/den"
fn bars(s: &Session, n: i32) -> Vec<String> { (0..n).map(|m| { let (a, _, num, den) = s.h.measure(m).unwrap(); format!("{a} {num}/{den}") }).collect() }
/// where the score shows a time signature: its bars, from 0
fn signatures(s: &Session) -> Vec<i64> { s.idle(1); let mut v: Vec<i64> = s.marks_of("timesig").iter().map(|m| num(&m["bar"]) as i64).collect(); v.sort(); v }
fn notes(s: &Session) -> Vec<(i64, i32)> { let mut v: Vec<(i64, i32)> = s.notes().iter().map(|n| (n.s, n.p)).collect(); v.sort(); v }

/// six bars of quarters, 4/4 (then 3/4 from bar 5: the tests'); a key change at bar 5, a line break after bar 4
fn session() -> Session {
    let ns: Vec<N> = (1..=22).map(|i| n((i - 1) * Q, i * Q, 60 + ((i * 5) % 12) as i32).vel(100)).collect();
    let s = Session::new(flute(11.0, &ns).data("keys", "4:2").data("breaks", "3:line"));
    s.idle(3);
    s
}

#[test]
fn unmeasured_bars() {
    let _one = alone();
    let s = session();
    act(&s, "time_signature", json!({ "m": 4, "num": 3, "den": 4 }));
    let (first, played) = (bars(&s, 7), notes(&s));
    assert_eq!((first.clone(), signatures(&s)), (["0 4/4", "4 4/4", "8 4/4", "12 4/4", "16 3/4", "19 3/4", "22 3/4"].map(String::from).to_vec(), vec![0, 4]), "the score to start with");
    assert_eq!((act(&s, "unmeasured", json!({ "m1": 1, "m2": 2 })), bars(&s, 5), signatures(&s)),
               (vec!["unmeasured bar".to_string()], ["0 4/4", "4 8/4", "12 4/4", "16 3/4", "19 3/4"].map(String::from).to_vec(), vec![0, 2, 3]),
               "bars 2 and 3 made one: as long as both, no time signature shown, the next bar's shown again");
    assert_eq!((notes(&s) == played, s.data("keys"), s.data("breaks")), (true, "3:2".into(), "2:line".into()), "...the notes where they were; the key and the break a bar earlier");
    assert_eq!((act(&s, "unmeasured", json!({ "m1": 1, "m2": 3 })), bars(&s, 4), signatures(&s)),
               (vec!["unmeasured bar".to_string()], ["0 4/4", "4 15/4", "19 3/4", "22 3/4"].map(String::from).to_vec(), vec![0, 2]), "it and the two after it made one: over two time signatures");
    assert_eq!((act(&s, "unmeasured", json!({ "m1": 1, "m2": 1 })), bars(&s, 7), signatures(&s), s.data("unmeasured")),
               (vec!["measured bars".to_string()], first, vec![0, 4], String::new()), "measured again: the bars it was");
    assert_eq!(notes(&s), played, "...its notes where they were");
    assert_eq!((act(&s, "unmeasured", json!({ "m1": 0, "m2": 0 })), bars(&s, 2), signatures(&s)),
               (vec!["unmeasured bar".to_string()], ["0 4/4", "4 4/4"].map(String::from).to_vec(), vec![1, 4]), "the first bar alone: the same length, no time signature, the next bar's shown");
    assert_eq!((act(&s, "unmeasured", json!({})), s.notice()), (vec![], Some("Unmeasured: select bars first.".into())), "no bars selected: said");
}

/// (REAPER's and FileHost's tempo map: the time signature at bar 1 that the unmeasured bar wrote out again now inside a
/// 5/4 bar 0, which it cuts back to the 4 quarters the unmeasured bar had: still taken for it. The Lua suite's fake
/// REAPER read time signatures at bar starts alone, and passed)
#[test]
#[ignore = "an unmeasured first bar given a time signature stays unmeasured: see the comment"]
fn an_unmeasured_bar_given_a_time_signature() {
    let _one = alone();
    let s = session();
    act(&s, "unmeasured", json!({ "m1": 0, "m2": 0 }));
    assert_eq!(signatures(&s), [1], "the first bar unmeasured: no time signature, the next bar's shown");
    assert_eq!((act(&s, "time_signature", json!({ "m": 0, "num": 5, "den": 4 })), signatures(&s)[..1].to_vec()), (vec!["time signature 5/4".to_string()], vec![0]),
               "a time signature given to it: a bar like any other: {:?} {:?}", bars(&s, 3), s.data("unmeasured"));
}
