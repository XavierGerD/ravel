//! Stems turned over and markings dragged up or down, by the core (stem_acts.rs, lifts.rs): X on a beamed note turns
//! its beam's stems and lays the score out at once, one step keeping the items; a note with no beam only its stem; a
//! flag's stem and a beam's ends dragged by quarter spaces as the mouse goes, one step the track's, none for less
//! than a quarter space; a beam dragged past its notes turning their stems; a dynamic pulled down, not sideways; the
//! bar numbers' height, the project's. (The beam's distance mirrored and back: stem_flips.rs; beams and flags dragged
//! and deleted: edit_marks.rs.)
use crate::common;
use common::*;

/// four beamed eighths, an eighth with a flag, a whole note; mf at the start
fn session() -> Session {
    let notes = [(0, 480, 72), (480, 960, 74), (960, 1440, 76), (1440, 1920, 72), (1920, 2400, 65), (3840, 7680, 79)].map(|(a, b, p)| n(a, b, p).vel(90));
    let mut p = flute(8.0, &notes).setting("page", "1").data("score_key", "0,0");
    p.tracks[0].items[0].ccs = vec![cc(0, 11, 80)];
    let s = Session::new(p);
    s.idle(3);
    s
}
fn pick(s: &Session, at: &[i64]) { s.piano_roll(0, |v| for n in v.iter_mut() { n.sel = at.contains(&n.s) }) }
fn stems(s: &Session) -> Vec<String> { s.find(json!({})).iter().map(|h| h["ev"]["stem"].as_str().unwrap_or("none").to_string()).collect() }
fn kept(s: &Session) -> String { s.track_data(0, "marks_dy") }
fn flags_of(s: &Session) -> Vec<String> { let mut v: Vec<String> = s.clip_data(0, 0, "notation").split_whitespace().map(String::from).collect(); v.sort(); v }
fn reread(s: &Session) { call!(ScoreCore_EditorFrame, json!({ "id": s.id, "op": "edited" })); s.idle(2) }
/// the mouse pressed at a place and taken by each of these (spaces across, down): what's kept with the track after
/// each; let go: the undo steps made, the last one's flags
fn pressed(s: &Session, at: P, by: &[(f64, f64)]) -> (Vec<String>, Vec<String>, i32) {
    let (sp, n) = (s.space(), s.undo().len());
    s.mouse(at, LMB);
    let mut during = vec![];
    for &(dx, dy) in by { s.mouse((at.0 + dx * sp, at.1 + dy * sp), LMB); during.push(kept(s)) }
    s.up();
    s.idle(2);
    (during, s.undo()[n..].to_vec(), s.h.undo_flags())
}
fn first(s: &Session, kind: &str) -> Value { s.marks_of(kind)[0].clone() }
fn beam_mid(s: &Session) -> P { let b = first(s, "beam"); let (a, z) = (s.anchor_screen(&b, 1), s.anchor_screen(&b, 2)); ((a.0 + z.0) / 2.0, (a.1 + z.1) / 2.0) }

#[test]
fn x_turns_the_beams_stems() {
    let _one = alone();
    let s = session();
    s.h.track_set(s.track(0), &format!("{EXT}marks_dy"), "beam:0:1.1=1;");
    reread(&s);
    assert_eq!(stems(&s), ["down", "down", "down", "down", "up", "none"]);
    pick(&s, &[480]);
    let n = s.undo().len();
    let r = s.act("flip_stems", json!({}));
    assert!(r["edited"] == true && r["laid"] == true, "the score laid out at once: {r}");
    s.idle(2);
    assert_eq!((s.undo()[n..].to_vec(), s.h.undo_flags()), (vec!["flip stems".to_string()], 5), "one step, with the items");
    assert_eq!((flags_of(&s), stems(&s)), (vec!["0:u".to_string(), "480:u".into()], ["up", "up", "down", "down", "up", "none"].map(String::from).to_vec()),
               "the stems of the beam the note is under, all turned");
    pick(&s, &[3840]);
    let n = s.undo().len();
    assert!(s.act("flip_stems", json!({}))["laid"].is_null(), "a note with no beam or flag: nothing laid out in between");
    s.idle(2);
    assert_eq!((s.undo()[n..].to_vec(), s.h.undo_flags()), (vec!["flip stems".to_string()], 4), "...its stem's flag only");
    pick(&s, &[]);
    let n = s.undo().len();
    s.act("flip_stems", json!({}));
    s.idle(2);
    assert_eq!(s.undo().len(), n, "no note selected: nothing done");
}

#[test]
fn stems_and_beams_by_quarter_spaces() {
    let _one = alone();
    let s = session();
    s.click(s.mark_center(&first(&s, "flag")));
    assert_eq!(s.picked(), "flag");
    let tip = s.anchor_screen(&first(&s, "flag"), 1);
    assert_eq!(pressed(&s, tip, &[(0.0, 0.1), (0.0, -0.4), (0.0, -1.6), (3.0, -1.6)]),
               (vec![String::new(), "stem:1920:1=-0.5;".into(), "stem:1920:1=-1.5;".into(), "stem:1920:1=-1.5;".into()], vec!["move stem".to_string()], 1),
               "a flag's stem by its end: longer as the mouse goes, by quarter spaces; one step, the track's");
    s.click(beam_mid(&s));
    let end = s.anchor_screen(&first(&s, "beam"), 2);
    assert_eq!(pressed(&s, end, &[(0.0, 1.0)]), (vec!["beam:0:1.2=1;stem:1920:1=-1.5;".to_string()], vec!["move beam".to_string()], 1), "a beam's end: that one");
    let mid = beam_mid(&s);
    assert_eq!(pressed(&s, mid, &[(0.0, 0.5), (0.0, 0.0)]),
               (vec!["beam:0:1.1=0.5;beam:0:1.2=1.5;stem:1920:1=-1.5;".to_string(), "beam:0:1.2=1;stem:1920:1=-1.5;".into()], vec!["move beam".to_string()], 1),
               "a beam by its middle: both ends; put back where it was: a step still");
    let (during, steps, _) = pressed(&s, mid, &[(0.0, 0.05)]);
    assert_eq!((during, steps), (vec!["beam:0:1.2=1;stem:1920:1=-1.5;".to_string()], vec![]), "not moved a quarter space: no step");
}

#[test]
fn a_beam_dragged_past_its_notes() {
    let _one = alone();
    let s = session();
    s.click(beam_mid(&s));
    let (mid, sp) = (beam_mid(&s), s.space());
    s.mouse(mid, LMB);
    for dy in [-4.0, -9.0] { s.mouse((mid.0, mid.1 + dy * sp), LMB) }
    let now = beam_mid(&s);
    assert!((now.1 - (mid.1 - 9.0 * sp)).abs() < 0.01, "the beam where the mouse is: {now:?} for {mid:?}");
    assert_eq!((stems(&s)[..4].to_vec(), flags_of(&s)), (["up", "up", "down", "down"].map(String::from).to_vec(), vec!["0:u".to_string(), "480:u".into()]), "their stems turned");
    let n = s.undo().len();
    s.up();
    s.idle(2);
    assert_eq!((s.undo()[n..].to_vec(), s.h.undo_flags()), (vec!["move beam".to_string()], 5), "one step, with the items");
}

#[test]
fn a_dynamic_and_the_bar_numbers_lifted() {
    let _one = alone();
    let s = session();
    let at = s.mark_center(&first(&s, "dyn"));
    let (down, steps, _) = pressed(&s, at, &[(0.0, 2.0)]);
    assert_eq!((down, steps), (vec!["dyn:0:mf=2;".to_string()], vec!["move marking".to_string()]), "a dynamic pulled down: so far down");
    let (side, _, _) = pressed(&s, (at.0, at.1 + 2.0 * s.space()), &[(2.0, 0.3)]);
    assert_eq!(side, ["dyn:0:mf=2;"], "sideways: not");
    let m = first(&s, "barnum");
    let at = s.mark_center(&m);
    s.click(at);
    let (_, steps, _) = pressed(&s, at, &[(0.0, -1.5)]);
    assert_eq!((steps, s.data("bar_numbers_dy")), (vec!["move bar numbers".to_string()], "-1.5".into()), "a bar number: all of them, the project's height");
}
