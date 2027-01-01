//! How the selected notes are written (note_acts.rs) and how long they are (value_acts.rs): by the core, one undo step
//! each. A clarinet in B flat shown at written pitch (concert G major, A major written) and a piano on two staves;
//! then a flute (two notes tied over the barline from beat 3) and a piano.
use crate::common;
use common::*;

/// the notes that fit selected, on that track alone, as the user does in the MIDI editor
fn pick(s: &Session, t: usize, of: impl Fn(&N) -> bool) {
    for k in 0..s.h.track_count().unwrap() as usize { s.piano_roll(k, |v| for n in v.iter_mut() { n.sel = k == t && of(n) }) }
    s.idle(1);
}
/// what's done (an act, with its facts): the undo steps it made
fn did(s: &Session, f: impl FnOnce(&Session)) -> Vec<String> { let n = s.undo().len(); f(s); s.idle(2); s.undo()[n..].to_vec() }
fn act(s: &Session, name: &str, facts: Value) -> Vec<String> { did(s, |s| { s.act(name, facts); }) }
/// a track's notes: (start, pitch), by start then pitch; ...the selected ones'
fn at(s: &Session, t: usize) -> Vec<(i64, i32)> { let mut v: Vec<_> = s.notes_of(t).iter().map(|n| (n.s, n.p)).collect(); v.sort(); v }
fn sel(s: &Session, t: usize) -> Vec<i32> { s.notes_of(t).iter().filter(|n| n.sel).map(|n| n.p).collect() }
fn pitches(s: &Session, t: usize) -> Vec<i32> { at(s, t).iter().map(|n| n.1).collect() }
fn kept(s: &Session, t: usize, k: &str) -> String { s.clip_data(t, 0, k) }
fn strs(v: &[&str]) -> Vec<String> { v.iter().map(|s| s.to_string()).collect() }

fn clarinet_and_piano() -> Session {
    let clarinet = track("Clarinet in Bb", vec![item(0.0, 8.0, &[n(0, Q, 64), n(Q, 2 * Q, 69), n(2 * Q, 6 * Q, 71)].map(|n| n.vel(80)))]);
    let piano = track("Piano", vec![item(0.0, 8.0, &[n(0, 480, 72), n(480, Q, 74), n(Q, 2 * Q, 76), n(0, 4 * Q, 40)].map(|n| n.vel(80)))]);
    let s = Session::new(project(vec![clarinet, piano]).data("score_key", "1,0").data("written", "1"));
    s.idle(3);
    s
}

#[test]
fn accidentals_steps_and_spelling() {
    let _one = alone();
    let s = clarinet_and_piano();
    pick(&s, 0, |n| n.s == 0);
    assert_eq!((act(&s, "accidental", json!({ "alter": 0, "staff": 1, "tick": 0 })), pitches(&s, 0)), (strs(&["natural"]), vec![63, 69, 71]),
               "on the written note (concert E, written F sharp): natural, by the note given (a menu's)");
    assert_eq!((act(&s, "accidental", json!({ "alter": 1 })), pitches(&s, 0)), (strs(&["sharp"]), vec![64, 69, 71]), "...sharp again, by the first selected (the palette's)");
    pick(&s, 0, |n| n.s < 2 * Q);
    assert_eq!((did(&s, |s| s.keys(&[UP])), pitches(&s, 0)), (strs(&["move notes"]), vec![66, 71, 71]), "Up: onto the next of the key at concert pitch");
    assert_eq!((did(&s, |s| s.keys_with(&[UP], SHIFT)), pitches(&s, 0)), (strs(&["transpose"]), vec![67, 72, 71]), "Shift+Up: a semitone");
    assert_eq!((act(&s, "respell", json!({})), pitches(&s, 0)), (strs(&["respell"]), vec![67, 72, 71]), "respelled: the same pitches");
    assert!(!kept(&s, 0, "spell").is_empty(), "...its spelling kept with the take");
}

#[test]
fn intervals_staves_stems_voices() {
    let _one = alone();
    let s = clarinet_and_piano();
    pick(&s, 1, |n| n.s == 480);
    assert_eq!((act(&s, "interval", json!({ "n": 3, "dir": 1 })), sel(&s, 1)), (strs(&["add interval above"]), vec![78]), "a third above in the key (D: F sharp), selected then");
    assert_eq!(at(&s, 1), [(0, 40), (0, 72), (480, 74), (480, 78), (960, 76)]);
    assert_eq!((act(&s, "interval", json!({ "n": 8, "dir": -1 })), sel(&s, 1)), (strs(&["add interval below"]), vec![66]), "an octave below that");

    pick(&s, 1, |n| (n.s, n.p) == (480, 78));
    let mut got = vec![];
    for dir in [json!(1), json!(-1), Value::Null, Value::Null] {
        let facts = if dir.is_null() { json!({}) } else { json!({ "dir": dir }) };
        got.push((act(&s, "cross", facts), kept(&s, 1, "cross")));
    }
    assert_eq!(got, [(strs(&["cross to the staff below"]), "480:1".into()), (strs(&["cross to the staff above"]), String::new()),
                     (strs(&["cross to the other staff"]), "480:1".into()), (strs(&["cross to the other staff"]), String::new())],
               "a chord to the staff below and back; to its instrument's other staff and back");
    pick(&s, 0, |n| n.s == Q);
    assert_eq!((act(&s, "cross", json!({})), kept(&s, 0, "cross")), (strs(&["cross to the other staff"]), String::new()), "...an instrument of one staff: it stays");

    pick(&s, 1, |n| (n.s, n.p) == (0, 72) || (n.s, n.p) == (480, 78));
    assert_eq!((act(&s, "look", json!({ "kind": "stem", "value": "d" })), kept(&s, 1, "notation")), (strs(&["stem direction"]), "0:d 480:d".into()), "stems down");
    assert_eq!((act(&s, "look", json!({ "kind": "beam", "value": "b" })), kept(&s, 1, "notation")), (strs(&["beaming"]), "0:db 480:db".into()), "a beam broken");
    let both = did(&s, |s| { s.act("look", json!({ "kind": "stem" })); s.act("look", json!({ "kind": "beam" })); });
    assert_eq!((both, kept(&s, 1, "notation")), (strs(&["stem direction", "beaming"]), String::new()), "both automatic again");

    pick(&s, 1, |n| (n.s, n.p) == (0, 72));
    let twos = |s: &Session| s.notes_of(1).iter().filter(|n| n.chan == 1).count();
    assert_eq!((act(&s, "voice", json!({ "v": 2 })), twos(&s)), (strs(&["voice 2"]), 1), "into voice 2");
    assert_eq!((act(&s, "voice", json!({ "v": 1 })), twos(&s)), (strs(&["voice 1"]), 0), "and back into voice 1");

    assert_eq!(act(&s, "artic", json!({ "name": "staccato", "states": [[15, 3]] })), ["staccato"]);
    assert_eq!((act(&s, "flip_articulations", json!({})), kept(&s, 1, "notation")), (strs(&["flip articulations"]), "0:a".into()), "a staccato to the other side");
    pick(&s, 1, |_| false);
    s.select_mark(&s.marks_of("artic")[0]);
    assert_eq!((did(&s, |s| s.typed("x")), kept(&s, 1, "notation")), (strs(&["flip articulations"]), String::new()), "X on the dot itself: back");
}

#[test]
fn nothing_to_write() {
    let _one = alone();
    let s = clarinet_and_piano();
    pick(&s, 1, |n| n.s == 480);
    let steps = did(&s, |s| { s.act("interval", json!({ "n": 1, "dir": 1 })); });
    pick(&s, 1, |_| false);
    let more = did(&s, |s| { s.act("transpose", json!({ "by": 1 })); });
    assert!(steps.is_empty() && more.is_empty() && s.message().is_none(), "no interval of 1; no note selected: no step, nothing said");
    let e = Session::new(project(vec![]));
    assert_ne!(e.act("transpose", json!({ "by": 1 }))["edited"], true, "no score shown: nothing done");
}

fn flute_and_piano() -> Session {
    let flute = track("Flute", vec![item(0.0, 8.0, &[n(0, Q, 72), n(Q, 2 * Q, 74), n(2 * Q, 6 * Q, 76), n(2 * Q, 6 * Q, 79), n(8 * Q, 9 * Q, 77)].map(|n| n.vel(80)))]);
    let piano = track("Piano", vec![item(0.0, 8.0, &[n(0, 480, 72), n(480, Q, 74), n(Q, 2 * Q, 76), n(Q, 2 * Q, 40)].map(|n| n.vel(80)))]);
    let s = Session::new(project(vec![flute, piano]).data("score_key", "0,0"));
    s.idle(3);
    s
}
fn spans(s: &Session, t: usize) -> Vec<(i64, i64, i32)> { s.played(t) }
fn entered(s: &Session) -> (f64, f64) { (num(&s.st()["dur"]), num(&s.st()["dots"])) }
fn last(s: &Session) -> (i64, i64, i32) { *spans(s, 0).iter().find(|n| n.2 == 77).unwrap() }

#[test]
fn a_value_and_its_dots() {
    let _one = alone();
    let s = flute_and_piano();
    pick(&s, 0, |n| n.p == 77);
    let mut got = vec![(act(&s, "value", json!({ "dur": 1920 })), last(&s), entered(&s))];
    for _ in 0..3 { got.push((did(&s, |s| s.typed(".")), last(&s), entered(&s))) }
    let nv = strs(&["note value"]);
    assert_eq!(got, [(nv.clone(), (7680, 9600, 77), (1920.0, 0.0)), (nv.clone(), (7680, 10560, 77), (1920.0, 0.0)),
                     (nv.clone(), (7680, 11040, 77), (1920.0, 0.0)), (nv.clone(), (7680, 9600, 77), (1920.0, 0.0))],
               "a half from the menu, entered then; . a dot, two, none (the note's own, not kept for the next notes)");
    assert_eq!((act(&s, "value", json!({ "dots": "single-dot" })), last(&s)), (nv, (7680, 10560, 77)), "Dotted: one");
}

#[test]
fn a_dot_on_a_tied_note() {
    let _one = alone();
    let s = flute_and_piano();
    s.set("dur", json!(960));
    s.set("dots", json!(2));
    pick(&s, 0, |n| n.p == 76);
    assert_eq!(act(&s, "value", json!({ "dots": "dot" })), ["note value"]);
    assert_eq!((entered(&s), spans(&s, 0).into_iter().find(|n| n.2 == 76).unwrap()), ((960.0, 2.0), (1920, 7680, 76)),
               "the whole tied note dotted (a whole, then dotted); the value entered before kept for the next notes");
}

#[test]
fn enter_on_tied_notes() {
    let _one = alone();
    let head = |s: &Session, tick: i64| s.hit_center(&s.find(json!({ "staff": 1, "tick": tick }))[0]);
    let cut = vec![(1920, 3840, 76), (1920, 3840, 79), (3840, 5760, 76), (3840, 5760, 79)];
    let mut got = vec![];
    for (clicked, first) in [(1920, false), (3840, false), (0, true)] {
        let s = flute_and_piano();
        if first { s.menu(head(&s, clicked), 0) }
        pick(&s, 0, |n| n.s == 2 * Q);
        if !first { s.menu(head(&s, clicked), 0) }
        let steps = act(&s, "tie", json!({}));
        got.push((steps, spans(&s, 0).into_iter().filter(|n| n.2 == 76 || n.2 == 79).collect::<Vec<_>>()));
    }
    assert_eq!(got, [(strs(&["untie"]), cut.clone()), (strs(&["tie"]), vec![(1920, 7680, 76), (1920, 7680, 79)]), (strs(&["untie"]), cut)],
               "untied where one's first notehead was clicked; on the last, held for that piece again; elsewhere, untied at their first");
}

#[test]
fn tuplets() {
    let _one = alone();
    let s = flute_and_piano();
    pick(&s, 1, |n| n.s < Q && n.p > 60);
    assert_eq!((act(&s, "tuplet", json!({ "n": 3 })), spans(&s, 1)), (strs(&["tuplet"]), vec![(0, 320, 72), (320, 640, 74), (960, 1920, 40), (960, 1920, 76)]),
               "two 8ths of the right hand made a triplet: a third 8th's rest, the left hand's kept");

    let s = flute_and_piano();
    pick(&s, 1, |n| n.p > 60 && n.s >= 480);
    assert_eq!(act(&s, "tuplet", json!({ "n": 3 })), ["tuplet"]);
    assert!(spans(&s, 1).contains(&(960, 1920, 40)), "from the second 8th on: the lower staff's note kept: {:?}", spans(&s, 1));
    pick(&s, 1, |n| n.s == 480);
    assert_eq!(act(&s, "value", json!({ "dur": 240 })), ["note value"]);
    let n = spans(&s, 1).into_iter().find(|n| n.0 == 480).unwrap();
    assert_eq!((n.0, n.1), (480, 640), "its first note then a 16th: a 16th of the triplet");

    let s = flute_and_piano();
    pick(&s, 1, |n| (n.s, n.p) == (0, 72));
    s.set("input", json!(true));
    s.set("caret", json!(480));
    s.set("caret_staff", json!(2));
    assert_eq!((act(&s, "tuplet", json!({ "n": 3 })), num(&s.st()["caret"])), (strs(&["tuplet"]), 960.0), "in note input: what's entered next goes after the group");
}

#[test]
fn heard_with_its_own_voices_articulations() {
    let _one = alone();
    let s = flute_and_piano();
    pick(&s, 0, |n| n.p == 79);
    act(&s, "voice", json!({ "v": 2 }));
    act(&s, "artic", json!({ "name": "staccato", "states": [[15, 3]] }));
    act(&s, "value", json!({ "dur": 960 }));
    let h = s.find(json!({ "staff": 1, "tick": 1920, "voice": 1 }))[0].clone();
    s.h.pull(0.0);
    s.click(s.hit_center(&h));
    let sent = s.h.pull(0.0);
    let cc15 = sent.iter().rev().find(|o| o.msg.len() == 3 && o.msg[0] & 0xF0 == 0xB0 && o.msg[1] == 15).map(|o| o.msg[2]);
    assert_eq!(cc15, Some(0), "a voice 1 note clicked after voice 2's staccato edit: heard with voice 1's articulations");
}

#[test]
fn no_value_to_give() {
    let _one = alone();
    let s = flute_and_piano();
    pick(&s, 0, |_| false);
    let steps = did(&s, |s| { s.act("value", json!({})); s.act("tie", json!({})); s.act("tuplet", json!({ "n": 5 })); });
    assert!(steps.is_empty() && s.message().is_none(), "no note selected: no step, nothing said");
    let e = Session::new(project(vec![]));
    for (a, f) in [("value", json!({})), ("tie", json!({})), ("tuplet", json!({ "n": 5 }))] { assert_ne!(e.act(a, f)["edited"], true, "no score: {a} nothing done") }
}
