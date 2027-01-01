//! An accent flipped (X) on a chord a note's held into; a custom marking that plays a dynamic, an instrument renamed, a
//! syllable typed, a tempo in dotted quarters: one undo step each; an export over a file already there asked first, a
//! name with a dot kept; the editor closed while its bars play alone: the solo undone.
use crate::common;
use common::*;

fn session(notes: &[N]) -> Session {
    let s = Session::new(project(vec![track("Flute", vec![item(0.0, 16.0, notes)]).data("midi_profile", "Sample")]).setting("notation_lanes", "0"));
    s.idle(3);
    s
}
fn v1() -> Vec<N> { (0..4).map(|i| n(i * Q, (i + 1) * Q, 76 + (i % 3) as i32).vel(100)).collect() }
fn pick(s: &Session, which: &[(i64, i32)]) {
    let v: Vec<N> = s.notes().into_iter().map(|x| N { sel: which.contains(&(x.s, x.p)), ..x }).collect();
    s.set_notes(0, 0, &v);
    call!(ScoreCore_EditorFrame, json!({ "id": s.id, "op": "edited" }));
    s.idle(3);
}
fn act(s: &Session, name: &str, facts: Value) -> Vec<String> { let n = s.undo().len(); s.act(name, facts); s.idle(3); s.undo()[n..].to_vec() }

#[test]
fn an_accent_flipped_on_a_chord_a_note_s_held_into() {
    let _one = alone();
    // (219: only the chord struck there)
    let s = session(&[n(0, 2 * Q, 60).vel(100), n(Q, 2 * Q, 64).vel(100)]);
    pick(&s, &[(0, 60), (Q, 64)]);
    act(&s, "artic", json!({ "name": "accent", "states": [[25, 8]] }));
    pick(&s, &[]);
    let m = s.marks_of("artic").into_iter().find(|m| m["tick"] == Q).expect("the accent at beat 2");
    s.click(s.mark_center(&m));
    assert_eq!(s.st()["sel_mark"], m["i"]);
    s.keys(&['x' as i64]);
    s.idle(3);
    let kept = s.clip_data(0, 0, "notation");
    assert!(kept.contains(':') && kept.contains("960") && !kept.starts_with('0'), "{kept}");
}

#[test]
fn one_step_each() {
    let _one = alone();
    let s = session(&v1());
    pick(&s, &[(0, 76)]);
    assert_eq!(act(&s, "custom", json!({ "text": "dolce p", "effect": "p" })), ["custom marking dolce p"], "222: a custom marking and the dynamic it plays");
    assert!(s.clip_data(0, 0, "custom_marks").contains("dolce p"));
    let g = s.h.track_guid(s.track(0)).unwrap();
    assert_eq!(act(&s, "setup_name", json!({ "track": g, "typed": ["Oboe"] })), ["rename instrument"], "231");
    assert_eq!(s.h.track_name(s.track(0)).as_deref(), Some("Oboe"));
    // (230: a syllable typed: no step for each letter, one at the end)
    pick(&s, &[(0, 76)]);
    let n = s.undo().len();
    s.act("lyric_start", json!({}));
    for c in "la".chars() { s.keys(&[c as i64]); s.idle(2); }
    let during = s.undo()[n..].to_vec();
    s.keys(&[ESC]);
    s.idle(3);
    assert!(during.is_empty() && s.undo()[n..] == ["lyrics"] && s.track_data(0, "lyrics").contains("la"), "{during:?} {:?} {:?}", &s.undo()[n..], s.track_data(0, "lyrics"));
    // (223: a tempo in dotted quarters, its step with the project's data)
    assert_eq!(act(&s, "tempo", json!({ "m": 1, "typed": ["q.", "60"] })).len(), 1);
    assert!(s.h.undo_flags() & 8 == 8 && !s.data("tempo_beats").is_empty(), "{} {:?}", s.h.undo_flags(), s.data("tempo_beats"));
}

#[test]
fn an_export_over_a_file_already_there() {
    let _one = alone();
    let d = folder("export_over");
    let s = session(&v1());
    let to = format!("{}/Dr.Gradus|svg", d.to_str().unwrap());
    s.act("export_to", json!({ "typed": to, "pdf": false }));
    s.idle(2);
    let names = |d: &std::path::Path| { let mut v: Vec<String> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect(); v.sort(); v };
    assert_eq!(names(&d), ["Dr.Gradus.svg"], "235: a name with a dot keeps it");
    let file = d.join("Dr.Gradus.svg");
    std::fs::write(&file, "mine").unwrap();
    s.act("export_to", json!({ "typed": to, "pdf": false }));
    s.idle(2);
    let said = str_of(&s.st()["said"]["text"]);
    assert!(std::fs::read_to_string(&file).unwrap() == "mine" && said.contains("is there already"), "234: asked first: {said:?}");
    s.keys(&[ENTER]);
    s.idle(2);
    assert_ne!(std::fs::read_to_string(&file).unwrap(), "mine", "replaced on yes");
}

#[test]
fn closed_while_its_bars_play_alone() {
    let _one = alone();
    // (237: the tracks' solos as they were)
    let s = Session::new(project(vec![track("Flute", vec![item(0.0, 8.0, &v1())]), track("Oboe", vec![])]));
    s.idle(3);
    s.select_bars((1, 0), (1, 0));
    s.h.play();
    s.idle(3);
    let solo = |h: &FileHost| h.track_value(h.track_at(0).unwrap(), "I_SOLO").unwrap_or(0.0);
    assert_eq!(solo(s.h), 2.0, "its bars alone");
    let h = s.close();
    assert_eq!(solo(h), 0.0, "closed while they play: not soloed any more");
}
