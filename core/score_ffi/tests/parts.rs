//! Parts (ROADMAP 76): an instrument shown alone, with its own breaks and multi-bar rests, its name at the head of page
//! 1; back to the score, whose layout is as it was; bars made one in a part; undone and redone; its instrument hidden.
mod common;
use common::*;
use std::collections::BTreeMap;

fn act(s: &Session, name: &str, facts: Value) -> Vec<String> { let n = s.undo().len(); s.act(name, facts); s.idle(2); s.undo()[n..].to_vec() }
fn staves(s: &Session) -> Vec<String> { list(&s.layout()["staves"]).iter().map(|x| str_of(&x["name"])).collect() }
/// the multi-bar rests: bar (from 1) -> how many
fn multi(s: &Session) -> BTreeMap<usize, i64> { list(&s.layout()["measures"]).iter().enumerate().filter_map(|(i, m)| Some((i + 1, m["multi"].as_i64().filter(|n| *n > 0)?))).collect() }
fn lines(s: &Session) -> Vec<(i64, i64)> { list(&s.pages()["systems"]).iter().map(|y| (num(&y["m1"]) as i64, num(&y["m2"]) as i64)).collect() }
fn rests(of: &[(usize, i64)]) -> BTreeMap<usize, i64> { of.iter().copied().collect() }

#[test]
fn parts() {
    let _one = alone();
    // (eight bars: the flute plays them all; the piano's hands, a folder, the first and the last one)
    let all: Vec<N> = (0..8).map(|b| n(b * 3840, (b + 1) * 3840, 72 + (b % 5) as i32).vel(100)).collect();
    let two: Vec<N> = [0, 7].iter().map(|&b| n(b * 3840, (b + 1) * 3840, 60).vel(100)).collect();
    let s = Session::new(project(vec![track("Flute", vec![item(0.0, 16.0, &all)]), track("Piano", vec![]), track("R.H.", vec![item(0.0, 16.0, &two)]).within(1),
                                      track("L.H.", vec![item(0.0, 16.0, &two)]).within(1)])
        .setting("page", "1").data("breaks", "3:line").data("credit_title", "Duo"));
    s.idle(3);
    let score = (staves(&s), multi(&s), lines(&s));
    assert!(score.0.len() == 3 && score.1.is_empty() && score.2 == [(1, 4), (5, 8)], "the score: every staff, every bar, its line break: {score:?}");
    let got = (act(&s, "show_part", json!({ "tracks": [2, 3] })), staves(&s).len(), multi(&s), lines(&s));
    assert_eq!(got, (vec!["show Piano's part".to_string()], 2, rests(&[(2, 6)]), vec![(1, 8)]), "the piano's part: its two staves, its empty bars one rest, without the score's break");
    let p = s.pages();
    assert!(p["credits"] == json!({ "part": "Piano", "title": "Duo" }) && num(&p["systems"][0]["names_w"]) == 0.0, "...its name at the head of the page with the title, not before its lines: {}", p["credits"]);
    let got = (act(&s, "break", json!({ "bar": 4, "kind": "line" })), multi(&s), lines(&s));
    assert_eq!(got, (vec!["line break".to_string()], rests(&[(2, 4), (6, 2)]), vec![(1, 5), (6, 8)]), "a break of its own, among the empty bars: the rest in two");
    act(&s, "show_part", json!({ "tracks": [0] }));
    assert_eq!((staves(&s), multi(&s), lines(&s), s.data("breaks")), (vec!["Flute".to_string()], rests(&[]), vec![(1, 8)], String::new()), "the flute's: another layout");
    let got = (act(&s, "show_part", json!({ "tracks": [] })), staves(&s), multi(&s), lines(&s));
    assert_eq!(got, (vec!["show the score".to_string()], score.0.clone(), score.1.clone(), score.2.clone()), "the score again, as it was");
    act(&s, "show_part", json!({ "tracks": [2, 3] }));
    assert_eq!(lines(&s), [(1, 5), (6, 8)], "the piano's again: its break kept");
    act(&s, "unmeasured", json!({ "m1": 0, "m2": 1 }));
    let got = lines(&s);
    act(&s, "show_part", json!({ "tracks": [] }));
    assert_eq!((got, lines(&s)), (vec![(1, 4), (5, 7)], vec![(1, 3), (4, 7)]), "two bars made one in the part: its break and the score's a bar earlier");
    s.keys(&[26]);
    s.idle(2);
    assert!(staves(&s).len() == 2 && lines(&s) == [(1, 4), (5, 7)], "undone: the piano's part again");
    s.keys(&[25]);
    s.idle(2);
    assert!(staves(&s).len() == 3 && s.data("part").is_empty(), "redone: the score");
    act(&s, "show_part", json!({ "tracks": [0] }));
    s.h.track_set_bytes(s.track(0), "ScoreEditor.hidden", b"1");
    s.idle(2);
    let msg = s.message().unwrap_or_default();
    assert!(msg.starts_with("The part shown is of an instrument"), "its instrument hidden: said, with the way back: {msg}");
    let got = (act(&s, "show_part", json!({ "tracks": [] })), staves(&s).len());
    assert_eq!(got, (vec!["show the score".to_string()], 2), "...and back to the score");
}
