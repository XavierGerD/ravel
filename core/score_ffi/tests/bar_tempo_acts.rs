//! Clefs, 8va lines, keys, time signatures and the tempo, by the core (bar_acts.rs, tempo_acts.rs): one undo step each,
//! what has to be typed asked in the editor's dialog. A flute of quarters (bar 2 two halves, bar 3 a whole), a
//! piano on two staves.
use crate::common;
use common::*;

fn session() -> Session {
    let flute = [(0, 960, 72), (960, 1920, 74), (1920, 2880, 76), (2880, 3840, 77), (3840, 5760, 79), (5760, 7680, 81), (7680, 11520, 72)];
    let piano = [(0, 1920, 84), (1920, 3840, 86), (0, 3840, 40)];
    let t = |name: &str, l: &[(i64, i64, i32)]| track(name, vec![item(0.0, 8.0, &l.iter().map(|&(a, b, p)| n(a, b, p).vel(80)).collect::<Vec<_>>())]);
    let s = Session::new(project(vec![t("Flute", &flute), t("Piano", &piano)]));
    s.idle(3);
    s
}
/// the notes of a track starting at these ticks selected (those over middle C), no bars
fn pick(s: &Session, t: usize, at: &[i64]) {
    for k in 0..2 { s.piano_roll(k, |v| for n in v.iter_mut() { n.sel = k == t && n.p > 60 && at.contains(&n.s) }) }
    s.no_bars();
    s.idle(1);
}
/// an act: the undo steps it made, and its answer
fn act(s: &Session, name: &str, facts: Value) -> (Vec<String>, Value) { let n = s.undo().len(); let r = s.act(name, facts); s.idle(2); (s.undo()[n..].to_vec(), r) }
fn steps(s: &Session, name: &str, facts: Value) -> Vec<String> { act(s, name, facts).0 }
fn strs(v: &[&str]) -> Vec<String> { v.iter().map(|s| s.to_string()).collect() }
fn clefs_of(s: &Session, t: usize, key: &str) -> Vec<(i64, String)> { s.track_list(t, &format!("clef_changes:{key}")).iter().map(|c| (num(&c["tick"]) as i64, str_of(&c["clef"]))).collect() }
fn lines_of(s: &Session, t: usize, key: &str) -> Vec<(i64, i64, i64)> { s.track_list(t, &format!("ottavas:{key}")).iter().map(|o| (num(&o["t1"]) as i64, num(&o["t2"]) as i64, num(&o["dir"]) as i64)).collect() }
fn asked(s: &Session) -> String { s.win(|w| w.last_input.clone().map(|a| a.title).unwrap_or_default()) }

#[test]
fn clef_changes() {
    let _one = alone();
    let s = session();
    assert_eq!((steps(&s, "clef", json!({ "staff": 1, "tick": 1920, "clef": "bass" })), s.clefs(0)), (strs(&["clef change"]), vec![(1920, "bass".into())]), "its staff's, one step");
    assert_eq!(steps(&s, "clef", json!({ "staff": 3, "tick": 0, "clef": "alto" })), ["clef change"]);
    assert_eq!((clefs_of(&s, 1, "clefs_lower"), clefs_of(&s, 1, "clefs_upper")), (vec![(0, "alto".into())], vec![]), "the piano's lower staff's");

    s.select_mark(&s.marks_of("clef").into_iter().find(|m| m["staff"] == 1).unwrap());
    let (did, r) = act(&s, "move_clef", json!({ "dir": 1 }));
    let sel_tick = s.marks(json!({})).into_iter().find(|m| m["i"] == s.st()["sel_mark"]).map(|m| num(&m["tick"]));
    assert_eq!((did, r["to"].clone(), s.clefs(0), sel_tick), (strs(&["move clef change"]), json!(2880), vec![(2880, "bass".into())], Some(2880.0)), "to the next note, still selected");
    assert_eq!(steps(&s, "move_clef", json!({ "dir": -1 })), ["move clef change"]);
    let (did, r) = act(&s, "move_clef", json!({ "dir": -1 }));
    assert_eq!((did, r["to"].clone(), s.clefs(0)), (strs(&["move clef change"]), json!(960), vec![(960, "bass".into())]), "back twice");
    let (did, r) = act(&s, "move_clef", json!({ "dir": -1 }));
    assert!(did.is_empty() && r["to"].is_null() && s.clefs(0) == [(960, "bass".to_string())], "never to the very start");
    assert_eq!((steps(&s, "clef", json!({ "staff": 1, "tick": 960 })), s.clefs(0)), (strs(&["remove clef change"]), vec![]), "taken away");
}

#[test]
fn octave_lines() {
    let _one = alone();
    let s = session();
    pick(&s, 0, &[960, 1920]);
    assert_eq!((steps(&s, "ottava", json!({ "dir": 1 })), s.ottavas(0)), (strs(&["8va"]), vec![(960, 2880, 1)]), "8va over two notes");
    assert_eq!((steps(&s, "ottava", json!({ "dir": 0 })), s.ottavas(0)), (strs(&["remove 8va / 8vb"]), vec![]), "taken away");
    call!(ScoreCore_EditorBars, json!({ "id": s.id, "op": "select", "staff": 2, "bar": 0, "extend": false }));
    call!(ScoreCore_EditorBars, json!({ "id": s.id, "op": "select", "staff": 3, "bar": 1, "extend": true }));
    assert_eq!(steps(&s, "ottava", json!({ "dir": -1 })), ["8vb"]);
    assert_eq!((lines_of(&s, 1, "ottava_lower"), lines_of(&s, 1, "ottava_upper"), s.ottavas(0)), (vec![(0, 7680, -1)], vec![(0, 7680, -1)], vec![]),
               "8vb over the bars selected, on each of the piano's staves");
    pick(&s, 0, &[]);
    assert!(steps(&s, "ottava", json!({ "dir": 1 })).is_empty(), "nothing selected: nothing");
    assert_eq!(s.notice(), Some("8va / 8vb: select notes or bars first.".into()), "...said");
}

#[test]
fn keys_and_time_signatures() {
    let _one = alone();
    let s = session();
    assert_eq!(steps(&s, "key", json!({ "m": 1, "fifths": -3 })), ["key signature"]);
    assert!(s.data("keys").contains("-3"), "a key at bar 2: {}", s.data("keys"));
    assert_eq!((steps(&s, "key", json!({ "m": 1 })), s.data("keys")), (strs(&["key signature"]), String::new()), "none there again");

    assert_eq!(steps(&s, "time_signature", json!({ "m": 1, "num": 3, "den": 4 })), ["time signature 3/4"], "one given");
    s.win(|w| w.by_hand = false);
    s.type_in("7/7");
    assert!(steps(&s, "time_signature", json!({ "m": 2 })).is_empty(), "7/7 typed: refused");
    assert_eq!((asked(&s), s.st()["dialog"].is_object()), ("Time signature at bar 3".into(), true), "...its dialog left open");
    s.dialog(json!({ "op": "close" }));
    s.type_in("5/8");
    assert_eq!(steps(&s, "time_signature", json!({ "m": 2 })), ["time signature 5/8"], "5/8 taken");
    assert!(s.st()["dialog"].is_null());
    let meters: Vec<(i32, i32)> = (0..s.h.tempo_count().unwrap()).filter_map(|i| s.h.tempo_marker(i)).filter(|m| m.num > 0).map(|m| (m.num, m.den)).collect();
    assert!(meters.ends_with(&[(3, 4), (5, 8)]), "bar 2 in 3/4, bar 3 on in 5/8: {meters:?}");
}

#[test]
fn tempo_rit_a_tempo_rubato() {
    let _one = alone();
    let s = session();
    s.type_in("q.|60");
    assert_eq!((steps(&s, "tempo", json!({ "m": 0 })), asked(&s), s.data("tempo_beats")), (strs(&["tempo 90.0"]), "Tempo at bar 1".into(), "0.000000:1.5000;".into()), "typed, its beat kept");
    s.type_in("60");
    assert!(steps(&s, "ramp", json!({ "dir": -1, "m": 0 })).is_empty(), "a rit. to 60: not slower, refused");
    assert_eq!((asked(&s), s.st()["dialog"].is_object()), ("rit. from 60".into(), true), "...in that beat, the dialog left open");
    s.dialog(json!({ "op": "close" }));
    s.type_in("40");
    assert_eq!(steps(&s, "ramp", json!({ "dir": -1, "m": 0 })), ["rit."], "40 is");
    s.win(|w| w.input = None);
    assert!(steps(&s, "ramp", json!({ "dir": 1, "m": 1 })).is_empty(), "its dialog cancelled: nothing");

    assert_eq!(steps(&s, "a_tempo", json!({ "m": 2 })), ["a tempo"], "a tempo after the rit.");
    assert!(steps(&s, "a_tempo", json!({ "m": 0 })).is_empty(), "none before it: nothing");
    assert_eq!(s.notice(), Some("a tempo: there is no rit. or accel. before it to come back from.".into()));
    pick(&s, 0, &[5760]);
    assert_eq!(steps(&s, "rubato", json!({})), ["rubato"], "rubato at the note selected");
    assert_eq!(steps(&s, "fermata", json!({ "factor": 2 })), ["fermata"], "a fermata");
    assert!(steps(&s, "rubato_take", json!({})).is_empty());
    assert_eq!(s.said().unwrap_or_default().lines().next(), Some("No item is selected in REAPER."), "no item to take rubato from: said");
}

#[test]
fn nothing_selected() {
    let _one = alone();
    let s = session();
    pick(&s, 0, &[]);
    let n = s.undo().len();
    for (a, f) in [("clef", json!({ "staff": 1, "tick": 960, "clef": "alto" })), ("move_clef", json!({ "dir": 1 })), ("ottava", json!({ "dir": 1 })), ("ramp", json!({ "dir": 1 })),
                   ("a_tempo", json!({})), ("fermata", json!({ "factor": 2 })), ("rubato", json!({})), ("rubato_take", json!({})), ("rubato_record", json!({})), ("rubato_again", json!({}))] {
        s.act(a, f);
        s.idle(1);
    }
    assert_eq!((s.undo().len() - n, s.message()), (1, None), "none of them does anything, but the clef, put where it's told");
}
