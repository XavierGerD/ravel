//! The markings put on the selected notes, by the core (mark_acts.rs), one undo step each: articulations, techniques,
//! let ring, the dictionary's markings, fingerings, dynamics (on a piano's staff, sfz, fp, on a tied note's piece),
//! hairpins (as text and back), slurs and the pedal, ornaments and trill lines in the key, grace notes; nothing done
//! with nothing selected or no score; a dynamic it doesn't know said. In G major, a flute (its fourth note tied over
//! the barline) and a piano on two staves, the MIDI read as it is.
use crate::common;
use common::*;

const FL: [(i64, i32); 5] = [(0, 72), (960, 74), (1920, 76), (2880, 78), (5760, 79)];

fn session() -> Session {
    let flute = track("Flute", vec![item(0.0, 8.0, &[n(0, Q, 72), n(Q, 2 * Q, 74), n(2 * Q, 3 * Q, 76), n(3 * Q, 6 * Q, 78), n(6 * Q, 8 * Q, 79)].map(|n| n.vel(80)))]);
    let piano = track("Piano", vec![item(0.0, 8.0, &[n(0, Q, 72), n(Q, 2 * Q, 74), n(0, 2 * Q, 40)].map(|n| n.vel(80)))]);
    let s = Session::new(project(vec![flute, piano]).data("score_key", "1,0").setting("notation_lanes", "0"));
    s.idle(3);
    s
}
/// these notes of a track selected (start, pitch), the others not
fn pick(s: &Session, t: usize, of: &[(i64, i32)]) {
    for k in 0..2 { s.piano_roll(k, |v| for n in v.iter_mut() { n.sel = k == t && of.contains(&(n.s, n.p)) }) }
    s.idle(1);
}
fn did(s: &Session, f: impl FnOnce(&Session)) -> Vec<String> { let n = s.undo().len(); f(s); s.idle(2); s.undo()[n..].to_vec() }
fn act(s: &Session, name: &str, facts: Value) -> Vec<String> { did(s, |s| { s.act(name, facts); }) }
fn key(s: &Session, k: &str) -> Vec<String> { did(s, |s| s.typed(k)) }
/// a controller's events on a track: (tick, value, shape)
fn ccs(s: &Session, t: usize, cc: i32) -> Vec<(i64, i32, i32)> { let mut v: Vec<_> = s.ccs_of(t, cc).iter().map(|c| (c.t, c.v, c.shape)).collect(); v.sort(); v }
fn values(s: &Session, t: usize, cc: i32) -> Vec<i32> { ccs(s, t, cc).iter().map(|c| c.1).collect() }
fn kept(s: &Session, t: usize, k: &str) -> String { s.clip_data(t, 0, k) }
fn strs(v: &[&str]) -> Vec<String> { v.iter().map(|s| s.to_string()).collect() }
fn end_of(s: &Session, t: usize, at: (i64, i32)) -> i64 { s.notes_of(t).iter().find(|n| (n.s, n.p) == at).unwrap().e }

#[test]
fn articulations_techniques_let_ring() {
    let _one = alone();
    let s = session();
    pick(&s, 0, &[FL[0], FL[2]]);
    assert_eq!((act(&s, "artic", json!({ "name": "accent", "states": [[25, 8]] })), ccs(&s, 0, 25)), (strs(&["accent"]), vec![(0, 8, 0), (959, 0, 0), (1919, 8, 0), (2879, 0, 0)]),
               "an accent on two notes apart: on them only");
    pick(&s, 0, &[FL[1]]);
    assert_eq!((act(&s, "state", json!({ "name": "pizz.", "cc": 18, "value": 12 })), ccs(&s, 0, 18)), (strs(&["pizz."]), vec![(959, 12, 0)]), "a technique: from the note on");
    pick(&s, 1, &[(0, 72)]);
    assert_eq!(act(&s, "state", json!({ "name": "let ring", "cc": 103, "value": 1 })), ["let ring"]);
    assert!(end_of(&s, 1, (0, 72)) > 960, "let ring: the note sounds on past its value");
    assert_eq!((act(&s, "state", json!({ "name": "let ring off", "cc": 103, "value": 0 })), end_of(&s, 1, (0, 72))), (strs(&["let ring off"]), 960), "off: it stops there again");
}

#[test]
fn the_dictionarys_markings_and_fingerings() {
    let _one = alone();
    let s = session();
    pick(&s, 0, &[FL[1]]);
    assert_eq!(act(&s, "custom", json!({ "text": "sempre | stacc.", "effect": "staccato" })), ["marking sempre | stacc."], "an articulation's text: one step");
    assert_eq!((kept(&s, 0, "custom_marks").split('|').nth(2).map(String::from), ccs(&s, 0, 15)), (Some("staccato".into()), vec![(959, 3, 0)]), "...what it plays with it");
    assert_eq!(act(&s, "custom", json!({ "text": "dolce", "effect": "none" })), ["custom marking dolce"]);
    pick(&s, 0, &[FL[4]]);
    assert_eq!((act(&s, "custom", json!({ "text": "punta", "effect": "marcato" })), ccs(&s, 0, 25)[..1].to_vec()), (strs(&["marking punta"]), vec![(5759, 9, 0)]));
    assert_eq!((act(&s, "custom", json!({ "text": "sordino", "effect": "con_sord" })), ccs(&s, 0, 16)), (strs(&["custom marking sordino"]), vec![(5759, 55, 0)]));
    assert_eq!((act(&s, "custom", json!({ "text": "piano", "effect": "p" })), ccs(&s, 0, 11)), (strs(&["custom marking piano"]), vec![(5759, 49, 0)]));
    pick(&s, 0, &[FL[0]]);
    assert_eq!(act(&s, "text_mark", json!({ "text": "3", "class": "fingering" })), ["fingering marking 3"]);
    assert!(kept(&s, 0, "custom_marks").contains("0|72||3|fingering"), "a fingering on a note: {}", kept(&s, 0, "custom_marks"));
    // a tempo in words: one, at the first note selected, the tempo the project's
    let tempos = s.tempo_marks();
    pick(&s, 0, &[FL[0], FL[1], FL[2]]);
    let words = |s: &Session| kept(s, 0, "custom_marks").split(';').filter(|m| m.ends_with("|tempo")).map(String::from).collect::<Vec<_>>();
    assert_eq!((act(&s, "typed_text", json!({ "class": "tempo", "typed": ["Allegro"] })), words(&s)), (strs(&["tempo marking Allegro"]), strs(&["0.000|72||Allegro|tempo"])),
               "one tempo text, on the first of the notes selected");
    pick(&s, 0, &[FL[0]]);
    assert_eq!((act(&s, "typed_text", json!({ "class": "tempo", "typed": ["Presto"] })), words(&s)), (strs(&["tempo marking Presto"]), strs(&["0.000|72||Presto|tempo"])),
               "another there takes its place");
    assert_eq!(s.tempo_marks(), tempos, "drawn only: no tempo marking added or changed");
    let marks = s.marks(json!({}));
    let m = marks.iter().find(|m| m["label"] == "tempo:Presto").expect("the tempo text drawn");
    let metro = marks.iter().find(|m| m["kind"] == "tempo" && m["name"] == "metro").expect("the tempo mark at the start");
    assert!(num(&m["y2"]) < num(&s.layout()["staves"][0]["top"]), "over the flute's staff: {m}");
    assert!(num(&metro["x1"]) > num(&m["x2"]) && num(&metro["y1"]) < num(&m["y2"]) && num(&metro["y2"]) > num(&m["y1"]),
            "in the tempo marks' row, the one at its beat after it: {m} {metro}");
}

#[test]
fn dynamics_on_a_pianos_staff() {
    let _one = alone();
    let s = session();
    let staff = |s: &Session| s.track_data(1, "dynamics_staff");
    pick(&s, 1, &[(0, 40)]);
    assert_eq!((act(&s, "dynamic", json!({ "name": "f" })), ccs(&s, 1, 11), staff(&s)), (strs(&["dynamic f"]), vec![(0, 96, 0)], "0:2;".into()), "on the staff its notes are on");
    pick(&s, 1, &[(0, 72)]);
    assert_eq!((act(&s, "dynamic", json!({ "name": "mf" })), ccs(&s, 1, 11), staff(&s)), (strs(&["dynamic mf"]), vec![(0, 80, 0)], "0:1;".into()));
    pick(&s, 1, &[(0, 72), (0, 40)]);
    assert_eq!((act(&s, "dynamic", json!({ "name": "p" })), staff(&s)), (strs(&["dynamic p"]), "0:1;".into()));
    assert!(s.notes_of(1).iter().all(|n| n.vel == 49), "the notes' velocities follow it: {:?}", s.notes_of(1));
}

#[test]
fn sfz_fp_and_a_tied_notes_piece() {
    let _one = alone();
    let s = session();
    pick(&s, 0, &[FL[1]]);
    assert_eq!((act(&s, "dynamic", json!({ "name": "sfz" })), ccs(&s, 0, 25)), (strs(&["sfz"]), vec![(959, 8, 0), (1919, 0, 0)]), "sfz: an accent");
    assert!(kept(&s, 0, "custom_marks").contains("|sfz|sfz"), "...and its text, one step");
    pick(&s, 0, &[FL[2]]);
    assert_eq!((act(&s, "dynamic", json!({ "name": "fp" })), values(&s, 0, 11)), (strs(&["dynamic fp"]), vec![127, 127, 49]), "fp: f held a moment, then p");

    let s = session();
    pick(&s, 0, &[FL[3]]);
    s.set("piece_tick", json!(3840));
    assert_eq!((act(&s, "dynamic", json!({ "name": "f" })), ccs(&s, 0, 11)), (strs(&["dynamic f"]), vec![(3840, 96, 0)]), "on a tied note's later piece selected on its own: there");
    assert_eq!((key(&s, "H"), ccs(&s, 0, 11)), (strs(&["diminuendo"]), vec![(3840, 96, 1), (5759, 81, 0)]), "...a hairpin along it");
    s.set("piece_tick", json!(2880));
    assert_eq!(act(&s, "dynamic", json!({ "name": "p" })), ["dynamic p"]);
    assert_eq!(ccs(&s, 0, 11)[0], (2879, 49, 0), "on its first: the whole note's");
}

#[test]
fn a_hairpin_as_text_and_back() {
    let _one = alone();
    let s = session();
    pick(&s, 0, &[FL[0]]);
    assert_eq!(act(&s, "dynamic", json!({ "name": "p" })), ["dynamic p"]);
    pick(&s, 0, &FL[..3]);
    assert_eq!((key(&s, "h"), ccs(&s, 0, 11)), (strs(&["crescendo"]), vec![(0, 49, 1), (1919, 65, 0)]), "h: a crescendo from the p over the notes");
    let pin = s.marks_of("pin")[0]["i"].clone();
    assert_eq!((act(&s, "hairpin_text", json!({ "i": pin, "on": true })), s.track_data(0, "pins_text")), (strs(&["hairpin as text"]), "0".into()), "written as text");
    assert_eq!((act(&s, "hairpin_text", json!({ "i": pin, "on": false })), s.track_data(0, "pins_text")), (strs(&["hairpin as a wedge"]), String::new()), "as a wedge again");
    assert!(act(&s, "hairpin_text", json!({ "i": 9999, "on": true })).is_empty(), "no such marking: nothing");
}

#[test]
fn slurs_and_the_pedal_on_and_off() {
    let _one = alone();
    let s = session();
    pick(&s, 0, &FL[..3]);
    assert_eq!((key(&s, "s"), ccs(&s, 0, 19).len()), (strs(&["slur"]), 2), "s: a slur");
    assert_eq!(key(&s, "s"), ["remove slur"], "again: gone, the step called by what it did");
    assert!(values(&s, 0, 19).iter().all(|&v| v == 0));
    pick(&s, 1, &[(0, 72), (960, 74)]);
    assert_eq!((key(&s, "p"), ccs(&s, 1, 64)), (strs(&["pedal"]), vec![(0, 127, 0), (1919, 0, 0)]), "p: the pedal");
    assert_eq!(key(&s, "p"), ["remove pedal"]);
    assert!(values(&s, 1, 64).iter().all(|&v| v == 0));
}

#[test]
fn ornaments_in_the_key() {
    let _one = alone();
    let s = session();
    let orn = |s: &Session| kept(s, 0, "ornament");
    pick(&s, 0, &[FL[2], FL[4]]);
    assert_eq!((act(&s, "ornament", json!({ "kind": "mo" })), orn(&s)), (strs(&["ornament"]), "1920:mo:2:2 5760:mo:2:1".into()), "with the key's neighbours (E's F sharp and D, G's A and F sharp)");
    assert_eq!((act(&s, "ornament", json!({})), orn(&s)), (strs(&["remove ornament"]), String::new()), "taken away");
    pick(&s, 0, &FL[2..4]);
    assert_eq!((act(&s, "trill_line", json!({})), orn(&s)), (strs(&["trill line"]), "1920:tl:2:2:5760:1".into()), "a trill line over two notes, in its key");
    pick(&s, 0, &[FL[2]]);
    assert_eq!((act(&s, "ornament", json!({})), orn(&s)), (strs(&["remove ornament"]), String::new()));

    let s = session();
    pick(&s, 0, &[FL[2]]);
    assert_eq!(act(&s, "grace", json!({})), ["grace note"]);
    assert_eq!(s.notes().iter().filter(|n| n.s > 1700 && n.s < 1920).map(|n| n.p).collect::<Vec<_>>(), [78], "a grace note: a step of the key above (E: F sharp)");
}

const ALL: [(&str, &str); 12] = [("artic", r#"{ "name": "x", "states": [[25, 8]] }"#), ("state", r#"{ "name": "x", "cc": 18, "value": 12 }"#), ("custom", r#"{ "text": "x", "effect": "none" }"#),
    ("text_mark", r#"{ "text": "x" }"#), ("dynamic", r#"{ "name": "f" }"#), ("dynamic", r#"{ "name": "sfz" }"#), ("hairpin", r#"{ "dir": 1 }"#), ("slur", "{}"), ("pedal", "{}"),
    ("ornament", r#"{ "kind": "tr" }"#), ("trill_line", "{}"), ("grace", "{}")];

#[test]
fn nothing_selected_no_score_no_such_dynamic() {
    let _one = alone();
    let s = session();
    pick(&s, 0, &[]);
    let steps = did(&s, |s| for (a, f) in ALL { s.act(a, serde_json::from_str(f).unwrap()); });
    assert!(steps.is_empty() && s.message().is_none(), "no note selected: no step, nothing said: {steps:?}");
    let e = Session::new(project(vec![]));
    for (a, f) in ALL { assert_ne!(e.act(a, serde_json::from_str(f).unwrap())["edited"], true, "no score: {a} nothing done") }
    drop(e);
    let s = session();
    pick(&s, 0, &[FL[0]]);
    s.act("dynamic", json!({ "name": "loud" }));
    assert_eq!(s.message().or_else(|| s.notice()), Some("Edit failed: act: no dynamic \"loud\"".into()), "a dynamic it doesn't know: said");
}
