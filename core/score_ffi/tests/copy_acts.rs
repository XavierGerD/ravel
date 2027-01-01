//! Copy, cut, paste and repeat, by the core (copy_acts.rs): what each says with nothing to act on; notes copied; a bar
//! pasted with what's kept of it (markings moved and hidden by hand, lyrics, slurs' sides, clefs, 8va lines, breaks,
//! its lanes), R again after it; a grand staff's lower staff alone, both staves from the upper one; one voice's notes;
//! onto a rest; cut; in note input. A flute of quarters (bars 3 and 4 empty, a voice 2 half note in bar 2) and a piano
//! on two staves (a half note in each hand of bar 1). (Bars and notes copied as the user sees them: edit_copy.rs.)
use crate::common;
use common::*;

const COPY: i64 = 3;
const PASTE: i64 = 22;
const CUT: i64 = 24;

fn session() -> Session {
    let fl = [(0, 960, 72, 90), (960, 1920, 74, 91), (1920, 2880, 76, 92), (2880, 3840, 77, 93), (3840, 5760, 79, 90), (5760, 7680, 77, 90)];
    let mut notes: Vec<N> = fl.iter().map(|&(a, b, p, v)| n(a, b, p).vel(v)).collect();
    notes.push(n(3840, 5760, 64).vel(50).chan(1));
    let flute = track("Flute", vec![item(0.0, 8.0, &notes).ccs(&[cc(0, 11, 80), cc(959, 18, 12)])])
        .data("marks_dy", "dyn:0:mf=2;artic:960:pizz.=-1;junk=1;").data("lyrics", "0\t-\tla\n0\t2\tmi\n1\t\tlo\n")
        .data("slurs_flip", "1").data("clefs", "2:alto;").data("ottava", "2:3:1;");
    let piano = track("Piano", vec![item(0.0, 8.0, &[n(0, 1920, 72).vel(90), n(0, 1920, 48).vel(90), n(3840, 5760, 50).vel(90)])]);
    let p = project(vec![flute, piano]).setting("page", "1").data("score_key", "0,0").data("breaks", "0:page 1:hold")
        .data("hidden_marks", &format!("no bars here\ndyn|mf|0|{}:0", guid(0)));
    let s = common::edit::edit(p);
    s.idle(3);
    s
}
/// these notes of a track selected (start, pitch), no bars nor marking
fn pick(s: &Session, t: usize, of: &[(i64, i32)]) {
    s.no_bars();
    call!(ScoreCore_EditorMark, json!({ "id": s.id, "op": "set" }));
    for k in 0..2 { for (i, c) in s.clips(k).into_iter().enumerate() { let _ = c; s.set_notes(k, i, &notes_of(s.h, s.clips(k)[i]).into_iter().map(|mut n| { n.sel = k == t && of.contains(&(n.s, n.p)); n }).collect::<Vec<_>>()) } }
    s.idle(2);
}
fn bars(s: &Session, s1: usize, s2: usize, b1: usize, b2: usize) {
    call!(ScoreCore_EditorBars, json!({ "id": s.id, "op": "select", "staff": s1, "bar": b1 }));
    call!(ScoreCore_EditorBars, json!({ "id": s.id, "op": "select", "staff": s2, "bar": b2, "extend": true }));
    s.idle(2);
}
/// the bars selected: first staff, last, first bar, last
fn range(s: &Session) -> Vec<i64> {
    let r = call!(ScoreCore_EditorBars, json!({ "id": s.id, "op": "range" }))["range"].clone();
    if r.is_null() { return vec![] }
    ["s1", "s2", "m1", "m2"].iter().map(|k| num(&r[k]) as i64).collect()
}
/// a track's notes from a tick on, over its items: start, pitch, channel, selected
fn notes(s: &Session, t: usize, from: i64) -> Vec<(i64, i32, i32, bool)> {
    let mut v = vec![];
    for it in s.h.items(s.track(t)).unwrap() {
        let at = (it.pos * 1920.0).round() as i64;
        for n in notes_of(s.h, it.take.unwrap().0) { if n.s + at >= from { v.push((n.s + at, n.p, n.chan, n.sel)) } }
    }
    v.sort_by_key(|n| (n.0, n.1));
    v
}
/// a key pressed: what was said, the undo steps it made, the last one's flags
fn key(s: &Session, k: i64) -> (String, Vec<String>, i32) {
    let n = s.undo().len();
    call!(ScoreCore_EditorSay, json!({ "id": s.id, "op": "clear_notice" }));
    s.keys(&[k]);
    let said = s.notice().unwrap_or_default();
    s.idle(1);
    let steps = s.undo()[n..].to_vec();
    (said, steps.clone(), if steps.is_empty() { 0 } else { s.h.undo_flags() })
}
fn strs(v: &[&str]) -> Vec<String> { v.iter().map(|s| s.to_string()).collect() }
/// what a list of the flute's has: the track's, then its takes'
fn keeps(s: &Session, k: &str) -> String { std::iter::once(s.track_data(0, k)).chain((0..s.clips(0).len()).map(|i| s.clip_data(0, i, k))).collect() }
const COPIED_NOTE: &str = "Copied 1 note. Ctrl+V pastes it over the selected bar, note or rest.";

#[test]
fn nothing_to_act_on() {
    let _one = alone();
    let s = session();
    pick(&s, 0, &[]);
    let got: Vec<(String, Vec<String>)> = [COPY, CUT, PASTE, 'r' as i64].iter().map(|&k| { let (a, b, _) = key(&s, k); (a, b) }).collect();
    let said = |t: &str| (t.to_string(), vec![]);
    assert_eq!(got, [said("Copy: select bars (click a staff between notes) or notes first."), said("Copy: select bars (click a staff between notes) or notes first."),
                     said("Paste: copy something first (Ctrl+C)."), said("R repeats the selection: select bars or notes first.")], "each says what to do");
    pick(&s, 0, &[(0, 72), (960, 74)]);
    assert_eq!((key(&s, COPY).0, notes(&s, 0, 0)[..2].to_vec()), ("Copied 2 notes. Ctrl+V pastes it over the selected bar, note or rest.".into(), vec![(0, 72, 0, true), (960, 74, 0, true)]),
               "notes copied: said how many, nothing changed");
    pick(&s, 0, &[]);
    assert_eq!(key(&s, PASTE), ("Paste: select the bar, note or rest to paste at.".into(), vec![], 0), "nowhere to paste them: said");
}

#[test]
fn a_bar_pasted_with_all_it_keeps() {
    let _one = alone();
    let s = session();
    pick(&s, 0, &[]);
    bars(&s, 1, 1, 0, 0);
    assert_eq!(key(&s, COPY), ("Copied 1 bar. Ctrl+V pastes it over the selected bar, note or rest.".into(), vec![], 0));
    bars(&s, 1, 1, 2, 2);
    assert_eq!(key(&s, PASTE), (String::new(), strs(&["paste"]), 13), "one step, of the items, the track's and the project's data");
    assert_eq!((notes(&s, 0, 7680), range(&s)), (vec![(7680, 72, 0, true), (8640, 74, 0, true), (9600, 76, 0, true), (10560, 77, 0, true)], vec![1, 1, 2, 2]),
               "bar 1 pasted on bar 3: its notes there, the bar selected");
    let mut dy: Vec<String> = keeps(&s, "marks_dy").split(';').map(String::from).collect();
    dy.sort();
    assert_eq!(dy, ["", "artic:8640:pizz.=-1", "artic:960:pizz.=-1", "dyn:0:mf=2", "dyn:7680:mf=2", "junk=1"], "its markings moved by hand; keys not the editor's kept");
    assert_eq!(keeps(&s, "lyrics").split('\n').collect::<Vec<_>>(), ["0\t-\tla", "0\t2\tmi", "1\t\tlo", "8\t-\tla", "8\t2\tmi", "9\t\tlo", ""], "lyrics");
    assert_eq!((keeps(&s, "slurs_flip"), keeps(&s, "clefs"), keeps(&s, "ottava"), s.data("breaks")),
               ("1 9".into(), "1920:alto;9600:alto;".into(), "1920:2880:1;9600:10560:1;".into(), "0:page 1:hold 2:page".into()), "slurs' sides, clefs, 8va lines and breaks");
    let mut hidden: Vec<String> = s.data("hidden_marks").split('\n').map(String::from).collect();
    hidden.sort();
    assert_eq!(hidden, [format!("dyn|mf|0|{}:0", guid(0)), format!("dyn|mf|7680|{}:0", guid(0)), "no bars here".into()], "its markings hidden by hand");
    let mut lanes: Vec<(i64, i32, i32)> = vec![];
    for it in s.h.items(s.track(0)).unwrap() {
        let at = (it.pos * 1920.0).round() as i64;
        lanes.extend(s.h.ccs(it.take.unwrap().0).iter().filter(|c| c.chanmsg == 0xB0).map(|c| (c.ppq as i64 + at, c.msg2, c.msg3)));
    }
    lanes.sort();
    assert_eq!(lanes, [(0, 11, 80), (959, 18, 12), (7679, 11, 80), (7679, 18, 0), (8639, 18, 12)], "its lanes: the dynamic and arco from its start, pizz. from its second note");
    assert_eq!(key(&s, 'r' as i64), (String::new(), strs(&["paste"]), 13), "R: the bar again");
    assert_eq!((notes(&s, 0, 11520).iter().map(|n| (n.0, n.1)).collect::<Vec<_>>(), range(&s)), (vec![(11520, 72), (12480, 74), (13440, 76), (14400, 77)], vec![1, 1, 3, 3]),
               "...in the next one, then the selection");
}

#[test]
fn a_grand_staffs_halves() {
    let _one = alone();
    let s = session();
    pick(&s, 0, &[]);
    bars(&s, 1, 1, 1, 1);
    key(&s, COPY);
    bars(&s, 3, 3, 0, 0);
    assert_eq!(key(&s, PASTE).1, ["paste"]);
    assert_eq!((notes(&s, 1, 0), range(&s)), (vec![(0, 64, 1, false), (0, 72, 0, false), (0, 79, 0, false), (1920, 77, 0, false), (3840, 50, 0, false)], vec![3, 3, 0, 0]),
               "a bar pasted on the lower staff: its notes there gone, the upper staff's not; above middle C, the upper staff's");
    pick(&s, 0, &[]);
    bars(&s, 2, 3, 0, 1);
    assert_eq!(key(&s, COPY).0, "Copied 2 bars on 2 staves. Ctrl+V pastes it over the selected bar, note or rest.");
    bars(&s, 2, 2, 2, 2);
    assert_eq!(key(&s, PASTE).1, ["paste"]);
    assert_eq!((notes(&s, 1, 7680), range(&s)), (vec![(7680, 64, 1, true), (7680, 72, 0, true), (7680, 79, 0, true), (9600, 77, 0, true), (11520, 50, 0, true)], vec![2, 3, 2, 3]),
               "two bars of both staves pasted from the upper one: on both, both bars selected");
}

#[test]
fn a_voice_a_rest_cut_and_note_input() {
    let _one = alone();
    let s = session();
    pick(&s, 0, &[(3840, 64)]);
    assert_eq!(key(&s, COPY).0, COPIED_NOTE);
    pick(&s, 0, &[]);
    bars(&s, 1, 1, 2, 2);
    assert_eq!(key(&s, PASTE).1, ["paste"]);
    assert_eq!((notes(&s, 0, 7680), range(&s)), (vec![(7680, 64, 1, true)], vec![]), "a voice's note pasted on a bar: over that voice alone, selected in the bar's place");

    pick(&s, 0, &[]);
    let rest = s.marks_of("rest").into_iter().find(|m| m["staff"] == 3 && m["tick"] == 5760).expect("the piano's rest at 5760");
    s.select_mark(&rest);
    let (_, steps, flags) = key(&s, PASTE);
    assert_eq!((steps, flags), (strs(&["paste"]), 12), "on a rest");
    assert_eq!((notes(&s, 1, 0).into_iter().filter(|n| n.3).collect::<Vec<_>>(), s.st()["sel_mark"].is_null()), (vec![(5760, 64, 1, true)], true), "...at its beat, the rest no longer selected");

    pick(&s, 0, &[(5760, 77)]);
    assert_eq!(key(&s, CUT), (COPIED_NOTE.into(), strs(&["delete notes"]), 4), "cut: copied, then deleted, one step");
    assert!(!notes(&s, 0, 0).iter().any(|n| n.0 == 5760), "...gone");

    s.set("input", json!(true));
    s.set("caret", json!(5760));
    s.set("caret_staff", json!(1));
    let r = s.act("paste", json!({}));
    s.idle(2);
    let sel = |s: &Session| notes(s, 0, 0).into_iter().filter(|n| n.3).collect::<Vec<_>>();
    assert_eq!((sel(&s), r["to"].clone(), num(&s.st()["caret"])), (vec![(5760, 77, 0, true)], json!(7680), 5760.0), "in note input, nothing selected: at the caret, its end kept in view");
    assert_eq!(key(&s, 'r' as i64).2, 12);
    assert_eq!((sel(&s), num(&s.st()["caret"])), (vec![(7680, 77, 0, true)], 9600.0), "R: the note again after itself, the caret after that");
    let n = notes(&s, 0, 0).len();
    assert_eq!(key(&s, PASTE).1, ["paste"]);
    assert_eq!((sel(&s), notes(&s, 0, 0).len() as i64 - n as i64), (vec![(7680, 77, 0, true)], 0), "Ctrl+V then: over the note selected");
}
