//! Note input and the notes heard, by the core (input_acts.rs): where note input starts, the caret moved and kept in
//! view, a letter's note in the key, in voice 2, a grace note, a rest, a click's note joined to a chord; what's heard
//! and what isn't; step input played on a MIDI keyboard. A flute of quarters in G major (bar 2 a half note and a half
//! rest), a piano on two staves.
use crate::common;
use common::*;

fn session() -> Session {
    let flute = [(0, 960, 72), (960, 1920, 74), (1920, 2880, 76), (2880, 3840, 79), (3840, 5760, 79)];
    let piano = [(0, 1920, 84), (1920, 3840, 86), (0, 3840, 40)];
    let t = |name: &str, l: &[(i64, i64, i32)]| track(name, vec![item(0.0, 8.0, &l.iter().map(|&(a, b, p)| n(a, b, p).vel(80)).collect::<Vec<_>>())]);
    let s = Session::new(project(vec![t("Flute", &flute), t("Piano", &piano)]).data("score_key", "1,0"));
    s.idle(3);
    s
}
fn pick(s: &Session, t: usize, at: &[i64]) {
    for k in 0..2 { s.piano_roll(k, |v| for n in v.iter_mut() { n.sel = k == t && n.p > 60 && at.contains(&n.s) }) }
    s.no_bars();
    s.idle(1);
}
/// what an act did: whether it edited, its undo steps, the caret and its staff, where it's kept in view
#[derive(Debug, PartialEq)]
struct Did { edited: bool, steps: Vec<String>, caret: Option<i64>, staff: Option<i64>, to: Option<i64> }
fn did(edited: bool, steps: &[&str], caret: Option<i64>, staff: Option<i64>, to: Option<i64>) -> Did { Did { edited, steps: steps.iter().map(|s| s.to_string()).collect(), caret, staff, to } }
fn entered(s: &Session, name: &str, facts: Value) -> Did {
    let n = s.undo().len();
    s.h.pull(0.0);
    let r = s.act(name, facts);
    s.idle(3);
    let int = |v: &Value| v.as_f64().map(|x| x as i64);
    let st = s.st();
    Did { edited: r["edited"] == true, steps: s.undo()[n..].to_vec(), caret: int(&st["caret"]), staff: int(&st["caret_staff"]), to: int(&r["to"]) }
}
/// the pitches played since last asked, low to high
fn heard(s: &Session) -> Vec<u8> { let mut v: Vec<u8> = s.h.pull(0.0).into_iter().filter(|o| o.msg[0] & 0xF0 == 0x90 && o.msg[2] > 0).map(|o| o.msg[1]).collect(); v.sort(); v }
/// a track's notes starting from a to b: (start, end, pitch, channel)
fn midi(s: &Session, t: usize, a: i64, b: i64) -> Vec<(i64, i64, i32, i32)> { let mut v: Vec<_> = s.notes_of(t).iter().filter(|n| n.s >= a && n.s < b).map(|n| (n.s, n.e, n.p, n.chan)).collect(); v.sort(); v }
fn last_pitch(s: &Session) -> Option<i64> { s.st()["last_pitch"].as_f64().map(|x| x as i64) }

#[test]
fn where_note_input_starts_and_the_caret() {
    let _one = alone();
    let s = session();
    pick(&s, 0, &[960, 1920]);
    assert_eq!(entered(&s, "input", json!({})), did(false, &[], Some(2880), Some(1), None), "after the last note selected, on its staff");
    assert_eq!((s.st()["input"].clone(), last_pitch(&s)), (json!(true), Some(76)), "...its pitch the one to go near");
    s.set("input", json!(false));
    call!(ScoreCore_EditorBars, json!({ "id": s.id, "op": "select", "staff": 2, "bar": 1, "extend": false }));
    assert_eq!(entered(&s, "input", json!({})), did(false, &[], Some(3840), Some(2), None), "at the start of the bar selected");
    assert!(s.st()["sel_bars"].is_null(), "...the bar let go");
    pick(&s, 0, &[]);
    s.h.set_edit_cursor(1.3, false, false);
    s.set("caret_staff", json!(9));
    s.idle(1);
    assert_eq!(entered(&s, "input", json!({})), did(false, &[], Some(2880), Some(3), None), "at the edit cursor on the grid (1.3 s: beat 3.6), on the last staff there is");
    assert_eq!(entered(&s, "caret", json!({ "dir": -1 })), did(false, &[], Some(1920), Some(3), Some(1920)), "the caret a beat back, kept in view");
    assert_eq!(entered(&s, "caret", json!({ "dir": 1 })), did(false, &[], Some(2880), Some(3), Some(2880)), "and on");
}

#[test]
fn letters_voices_grace_notes_rests() {
    let _one = alone();
    let s = session();
    pick(&s, 0, &[1920]);
    assert_eq!(entered(&s, "letter", json!({ "letter": "f", "start": true })), did(true, &["insert note"], Some(3840), Some(1), Some(3840)), "a letter: the caret after its note");
    assert_eq!((midi(&s, 0, 1920, 5760), last_pitch(&s)), (vec![(1920, 2880, 76, 0), (2880, 3840, 78, 0), (3840, 5760, 79, 0)], Some(78)),
               "its note after the one selected, over what's there, in the key (F sharp)");
    s.set("voice", json!(2));
    assert_eq!(entered(&s, "letter", json!({ "letter": "d" })), did(true, &["insert note"], Some(4800), Some(1), Some(4800)));
    assert_eq!(midi(&s, 0, 3840, 5760), [(3840, 4800, 74, 1), (3840, 5760, 79, 0)], "in voice 2: added, voice 1's note kept");
    s.set("voice", json!(1));
    s.set("grace_next", json!(true));
    s.set("caret", json!(1920));
    assert_eq!(entered(&s, "letter", json!({ "letter": "c" })), did(true, &["grace note"], Some(1920), Some(1), None), "a grace note: the caret stays");
    assert_eq!((midi(&s, 0, 960, 2880), s.st()["grace_next"].clone(), heard(&s)), (vec![(960, 1920, 74, 0), (1800, 1920, 72, 0), (1920, 2880, 76, 0)], json!(false), vec![]),
               "a 32nd before the caret; not heard");
    s.set("caret", json!(960));
    s.set("caret_staff", json!(2));
    assert_eq!(entered(&s, "rest", json!({})), did(true, &["rest"], Some(1920), Some(2), Some(1920)));
    assert_eq!(midi(&s, 1, 0, 3840), [(0, 960, 84, 0), (0, 3840, 40, 0), (1920, 3840, 86, 0)], "a rest: the piano's upper staff only, the note sounding into it cut");
}

#[test]
fn a_rest_in_one_voice_leaves_the_others_notes() {
    let _one = alone();
    let s = session();
    pick(&s, 0, &[960]);
    entered(&s, "input", json!({}));
    s.set("voice", json!(2));
    for (at, letter) in [(1920, "d"), (2880, "d")] { s.set("caret", json!(at)); entered(&s, "letter", json!({ "letter": letter })); }
    let both = midi(&s, 0, 1920, 3840);
    assert_eq!(both.iter().filter(|n| n.3 == 1).count(), 2, "two notes in voice 2: {both:?}");
    s.set("caret", json!(2400));
    assert_eq!(entered(&s, "rest", json!({})), did(true, &["rest"], Some(3360), Some(1), Some(3360)));
    let v2_at = |v: &[(i64, i64, i32, i32)]| v.iter().filter(|n| n.3 == 1).map(|n| (n.0, n.1)).collect::<Vec<_>>();
    let got = midi(&s, 0, 1920, 3840);
    assert_eq!(got.iter().filter(|n| n.3 == 0).copied().collect::<Vec<_>>(), [(1920, 2880, 76, 0), (2880, 3840, 79, 0)],
               "a rest in voice 2: voice 1's notes as they were, the one sounding into it not cut: {got:?}");
    assert_eq!(v2_at(&got), [(1920, 2400)], "...voice 2's own note sounding into it cut, the one under it gone");
    s.set("voice", json!(1));
    s.set("caret", json!(1920));
    entered(&s, "rest", json!({}));
    let got = midi(&s, 0, 1920, 3840);
    assert_eq!(got.iter().filter(|n| n.3 == 0).map(|n| n.0).collect::<Vec<_>>(), [2880], "a rest in voice 1: its note there gone: {got:?}");
    assert_eq!(v2_at(&got), [(1920, 2400)], "...voice 2's kept");
}

#[test]
fn a_rest_in_a_voice_with_nothing_yet() {
    let _one = alone();
    let s = session();
    pick(&s, 0, &[960]);
    entered(&s, "input", json!({}));
    s.set("voice", json!(2));
    s.set("caret", json!(3840));
    assert_eq!(entered(&s, "rest", json!({})), did(true, &["rest"], Some(4800), Some(1), Some(4800)));
    assert_eq!(midi(&s, 0, 3840, 7680), [(3840, 5760, 79, 0)], "voice 1's note kept");
    let two: Vec<(i64, i64)> = s.marks_of("rest").iter().filter(|m| m["staff"] == 1 && m["voice"] == 2)
        .map(|m| (m["tick"].as_f64().unwrap() as i64, m["t2"].as_f64().unwrap() as i64)).collect();
    assert_eq!(two.first(), Some(&(3840, 4800)), "a quarter rest in voice 2, which had no notes or rests: {two:?}");
    assert!(two.iter().all(|r| r.0 >= 3840 && r.1 <= 7680), "...voice 2 in that bar alone: {two:?}");
}

#[test]
fn a_click_joins_the_chord_and_whats_heard() {
    let _one = alone();
    let s = session();
    let h = s.find(json!({ "staff": 1, "tick": 0 }))[0].clone();
    let (x, y) = ((num(&h["x1"]) + num(&h["x2"])) / 2.0, (num(&h["y1"]) + num(&h["y2"])) / 2.0 - 1.0);
    s.set("input", json!(true));
    assert_eq!(entered(&s, "input_note", json!({ "staff": 1, "x": x, "y": y })), did(true, &["insert note"], Some(960), Some(1), Some(960)));
    assert_eq!(midi(&s, 0, 0, 960), [(0, 960, 72, 0), (0, 960, 76, 0)], "a click a space above C: E, joined to the chord there");
    s.set("input", json!(false));

    let i = s.find(json!({ "staff": 1, "tick": 0 })).into_iter().find(|h| h["note"]["pitch"] == 72).unwrap()["i"].clone();
    let d = entered(&s, "click_note", json!({ "i": i }));
    assert_eq!((d.edited, d.steps.is_empty(), heard(&s)), (false, true, vec![72]), "a note clicked: heard alone");
    pick(&s, 0, &[0]);
    let d = entered(&s, "steps", json!({ "by": 1, "hear": true }));
    assert_eq!((d.edited, d.steps, heard(&s)), (true, vec!["move notes".to_string()], vec![74, 78]), "the notes moved by a key: heard");
    pick(&s, 0, &[2880]);
    let d = entered(&s, "interval", json!({ "n": 3, "dir": 1, "hear": true }));
    assert_eq!((d.edited, d.steps, heard(&s)), (true, vec!["add interval above".to_string()], vec![79, 83]), "a chord with its new interval (G: B over it): heard");
    let d = entered(&s, "transpose", json!({ "by": 1 }));
    assert_eq!((d.steps, heard(&s)), (vec!["transpose".to_string()], vec![]), "a menu's transposition: not");
}

/// keys struck together on a MIDI keyboard, some frames later: the undo steps made, the caret, what's heard
fn keyed(s: &Session, pitches: &[u8]) -> (Vec<String>, Option<i64>, Vec<u8>) {
    let n = s.undo().len();
    s.h.pull(0.0);
    for &p in pitches { s.h.played(&[0x90, p, 70]) }
    s.idle(6);
    let got_heard = heard(s);
    (s.undo()[n..].to_vec(), s.st()["caret"].as_f64().map(|x| x as i64), got_heard)
}

#[test]
fn step_input_from_a_midi_keyboard() {
    let _one = alone();
    let s = session();
    s.set("input", json!(true));
    s.set("caret", json!(0));
    s.set("caret_staff", json!(1));
    s.idle(3);
    let strs = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(keyed(&s, &[67, 60]), (strs(&["insert note"]), Some(960), vec![60, 67]), "a chord played: entered at the caret in one step, heard");
    assert_eq!((midi(&s, 0, 0, 960), last_pitch(&s)), (vec![(0, 960, 60, 0), (0, 960, 67, 0)], Some(67)), "...over what's there");
    assert_eq!(keyed(&s, &[62]), (strs(&["insert note"]), Some(1920), vec![62]), "the next key: at the caret");
    assert_eq!(midi(&s, 0, 960, 1920), [(960, 1920, 62, 0)], "...a value on");
    s.h.play();
    s.idle(2);
    let along = keyed(&s, &[64]);
    s.h.stop();
    s.idle(3);
    assert_eq!((along, s.st()["caret"].as_f64()), ((vec![], Some(1920), vec![]), Some(1920.0)), "played along with REAPER: nothing entered, then or after");
    s.set("input", json!(false));
    s.idle(2);
    assert_eq!(keyed(&s, &[65]), (vec![], Some(1920), vec![]), "out of note input: nothing entered");
}

#[test]
fn nothing_to_enter() {
    let _one = alone();
    let e = Session::new(project(vec![]));
    for (a, f) in [("input", json!({})), ("letter", json!({ "letter": "c" })), ("rest", json!({})), ("input_note", json!({ "staff": 1, "x": 9, "y": 9 })), ("click_note", json!({ "i": 1 }))] {
        assert_ne!(e.act(a, f)["edited"], true, "no score shown: {a} nothing done");
    }
    assert!(e.undo().is_empty());
    drop(e);
    let s = session();
    s.set("caret", Value::Null);
    s.act("letter", json!({ "letter": "c" }));
    s.idle(1);
    assert_eq!(s.message().or_else(|| s.notice()), Some("Edit failed: note input: no caret".into()), "not entering notes: said");
}
