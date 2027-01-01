//! An instrument's own transposition (a track's): the score written at pitch with it, a staff's key and another's
//! untouched, the MIDI not; undone and redone; at concert pitch by hand, back to its name's; a bad one not taken.
//! Typed in Score > Instrument setup: semitones either way and past an octave, the spelling worked out, its own again.
use crate::common;
use common::*;

fn session() -> Session {
    let p = project(vec![track("Clarinet", vec![item(0.0, 8.0, &line(&[60, 62, 64, 65], 240))]), track("Horn", vec![item(0.0, 8.0, &[n(0, Q, 60)])])]).setting("page", "1");
    let s = Session::new(p);
    s.idle(2);
    s
}
/// the clarinet's transposition written (none: taken out) as a step: what the writer answered
fn set(s: &Session, semis: Option<f64>, steps: Option<f64>) -> bool {
    let op = c(&json!({ "op": "transposition", "semis": semis, "steps": steps }).to_string());
    let plan = ask(unsafe { score_ffi::ScoreCore_TrackWrite(s.track(0).0, op.as_ptr()) }, "ScoreCore_TrackWrite");
    for w in list(&plan["writes"]) { s.h.track_set(s.track(0), &format!("{EXT}{}", str_of(&w["key"])), &str_of(&w["value"])); }
    s.h.undo_point("Score Editor: instrument transposition", -1);
    edited(s);
    plan["ret"] == true
}
/// a value the project keeps, written where the undo sees it
fn project_set(k: &str, v: &str) { unsafe { score_ffi::ScoreCore_UndoProject(c"ScoreEditor".as_ptr(), c(k).as_ptr(), c(v).as_ptr()); } }
fn edited(s: &Session) { call!(ScoreCore_EditorFrame, json!({ "id": s.id, "op": "edited" })); s.idle(2); }
fn semis(s: &Session, i: usize) -> Value { s.layout()["staves"][i]["trans"]["semis"].clone() }

#[test]
fn an_instrument_s_own_transposition() {
    let _one = alone();
    let s = session();
    let key = num(&s.layout()["staves"][0]["key"]) as i64;
    project_set("written", "1");
    assert!(set(&s, Some(3.0), Some(2.0)));
    assert_eq!((semis(&s, 0), num(&s.layout()["staves"][0]["key"]) as i64), (json!(3), (key - 3 + 7).rem_euclid(12) - 7), "written with it: its key");
    assert_eq!(semis(&s, 1), json!(7), "the horn's its name's");
    assert_eq!(s.notes_of(0)[0].p, 60, "the MIDI as it was");
    s.keys(&[26]);
    assert_eq!(s.track_data(0, "transposition"), "", "undone");
    s.keys(&[25]);
    assert_eq!(semis(&s, 0), json!(3), "redone");
    assert!(set(&s, Some(0.0), Some(0.0)));
    assert_eq!(semis(&s, 0), json!(0), "at concert pitch by hand");
    assert!(set(&s, None, None));
    assert_eq!(semis(&s, 0), json!(2), "taken out: its name's (a clarinet in B-flat)");
    project_set("written", "");
    edited(&s);
    assert!(s.layout()["staves"][0]["trans"].is_null(), "the score at concert pitch");
    assert!(!set(&s, Some(2.5), Some(1.0)), "half a semitone: not taken");
    assert_eq!(s.track_data(0, "transposition"), "");
}

/// the clarinet's transposition cell pressed, this typed in its dialog: what it said
fn typed(s: &Session, v: &str) -> String {
    s.win(|w| { w.input = Some(v.into()); w.by_hand = true });
    s.act("setup_cell", json!({ "row": 1, "col": "trans" }));
    let d = s.st()["dialog"].clone();
    if d.is_object() {
        s.dialog(json!({ "op": "fill", "values": [hex(v)] }));
        s.key(ENTER);
    }
    let d = s.st()["dialog"].clone();
    let said = str_of(&d["error"]);
    if d.is_object() { s.dialog(json!({ "op": "close" })); }
    s.win(|w| { w.input = None; w.by_hand = false });
    s.idle(2);
    said
}
fn cells(s: &Session) -> Vec<String> { let t = s.texts(); let at = t.iter().position(|o| o.s == "Instrument Setup").unwrap_or(t.len()); t[at..].iter().map(|o| o.s.clone()).collect() }

#[test]
fn typed_in_instrument_setup() {
    let _one = alone();
    let s = session();
    s.tab_menu("score", "Instrument setup");
    s.idle(2);
    assert!(cells(&s).iter().any(|c| c == "Horn"), "{:?}", cells(&s));
    let trans = |s: &Session| s.track_data(0, "transposition");
    for (v, want) in [("3", "3:2"), ("-2", "-2:-1"), ("+19", "19:11"), ("-27", "-27:-16")] {
        typed(&s, v);
        assert_eq!(trans(&s), want, "{v}: its spelling worked out");
    }
    assert_eq!(s.track_data(1, "transposition"), "", "the horn's untouched");
    assert!(cells(&s).iter().any(|c| c == "-27 *"), "changed from its own: {:?}", cells(&s));
    typed(&s, "2");
    assert!(trans(&s).is_empty() && cells(&s).iter().any(|c| c == "+2"), "a clarinet's own (B-flat): none kept: {:?}", cells(&s));
    typed(&s, "-27");
    typed(&s, "");
    assert_eq!(trans(&s), "", "empty: its own again");
    let n = s.undo().len();
    let said = typed(&s, "2.5");
    assert!(s.undo().len() == n && trans(&s).is_empty() && !said.is_empty(), "half a semitone: not taken, said in its dialog: {said:?}");
}
