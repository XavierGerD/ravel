//! Dynamics and hairpins anywhere along a note (core/score_core/src/mark_acts.rs, on edits/dynamics.rs's dynamic_at and
//! hairpin_at): at a place or over a span of a staff's dynamics row, not on the selected notes. A dynamic on a note's
//! start goes a tick before it, inside a held note at the tick itself; a hairpin ramps from the level at its start to
//! the dynamic written at its end (else one marking on, implied). The swell on one whole note, written either way; a
//! dynamic inside a hairpin's ramp its goal; a held note's later piece; the other hand mirrored; a text hairpin. Then
//! the row itself: a click there picks a beat, a drag a span, Ctrl+E a dynamic, H / Shift+H a hairpin.
use crate::common;
use common::edit::{edit, CTRL_E};
use common::*;

const SWELL: [(i64, i32, i32); 3] = [(0, 33, 1), (1920, 80, 1), (3839, 33, 0)];
fn whole2() -> Vec<N> { vec![n(0, 3840, 60), n(3840, 7680, 62)] }
/// a violin's notes in the editor, or a piano's two hands (a folder of tracks) with these each
fn score(notes: &[N], hands: bool) -> Session {
    let it = || vec![item(0.0, 4.0, notes)];
    let s = edit(if hands { project(vec![track("Piano", vec![]), track("R.H.", it()).within(0), track("L.H.", it()).within(0)]) } else { project(vec![track("Violin", it())]) });
    s.idle(3);
    s
}
/// a dynamic at a place of staff 1's row: the undo steps made
fn dynamic(s: &Session, tick: i64, name: &str) -> Vec<String> {
    let n = s.undo().len();
    s.sel(json!({ "op": "dyn_span", "staff": 1, "t1": tick, "t2": tick, "voice": 1 }));
    s.act("dynamic", json!({ "name": name }));
    s.idle(1);
    s.undo()[n..].to_vec()
}
fn hairpin(s: &Session, t1: i64, t2: i64, dir: i32, text: bool) {
    s.sel(json!({ "op": "dyn_span", "staff": 1, "t1": t1, "t2": t2, "voice": 1 }));
    s.act("hairpin", json!({ "dir": dir, "text": if text { json!(true) } else { Value::Null } }));
    s.idle(1);
}
/// the dynamics lane (CC11) of a track: (ppq, value, shape)s in time order
fn lane(s: &Session, t: usize) -> Vec<(i64, i32, i32)> { let mut v: Vec<_> = s.ccs_of(t, 11).iter().map(|c| (c.t, c.v, c.shape)).collect(); v.sort(); v }

#[test]
fn the_swell_on_one_whole_note() {
    let _one = alone();
    let v = score(&whole2(), false);
    let made: Vec<String> = [(0, "pp"), (1920, "mf"), (3840, "pp")].iter().flat_map(|(t, d)| dynamic(&v, *t, d)).collect();
    assert_eq!(made, ["dynamic pp", "dynamic mf", "dynamic pp"], "an undo step each");
    assert_eq!(lane(&v, 0), [(0, 33, 0), (1920, 80, 0), (3839, 33, 0)], "dynamics at a note's start (a tick before it) and on its third beat (the tick itself)");
    hairpin(&v, 0, 1920, 1, false);
    hairpin(&v, 1920, 3840, -1, false);
    assert_eq!(lane(&v, 0), SWELL, "then the hairpins: a crescendo into beat 3's mf, a diminuendo from it to the next bar's pp");
    drop(v);

    let v = score(&whole2(), false);
    hairpin(&v, 0, 1920, 1, false);
    hairpin(&v, 1920, 3840, -1, false);
    let first = lane(&v, 0);
    assert!(first.iter().map(|c| (c.0, c.2)).eq([(0, 1), (1920, 1), (3839, 0)]) && first[1].1 > first[0].1 && first[2].1 < first[1].1
            && first.iter().all(|c| ![16, 33, 49, 64, 80, 96, 112, 127].contains(&c.1)), "hairpins first, no dynamics around: two ramps, their levels implied: {first:?}");
    dynamic(&v, 0, "pp");
    assert_eq!(lane(&v, 0), [(0, 33, 1), (1920, 50, 1), (3839, 34, 0)], "pp on the crescendo's start: both hairpins kept, their implied ends moved the way they went");
    dynamic(&v, 1920, "mf");
    dynamic(&v, 3840, "pp");
    assert_eq!(lane(&v, 0), SWELL, "then mf on beat 3 and pp on the next bar: the same swell");
}

#[test]
fn inside_a_ramp_and_a_held_note() {
    let _one = alone();
    let v = score(&whole2(), false);
    dynamic(&v, 0, "pp");
    hairpin(&v, 0, 3840, 1, false);
    assert_eq!(lane(&v, 0), [(0, 33, 1), (3839, 50, 0)]);
    dynamic(&v, 1920, "mf");
    assert_eq!(lane(&v, 0), [(0, 33, 1), (1920, 80, 0)], "a crescendo over the whole note, then mf on beat 3: the crescendo ends there, on mf");
    drop(v);

    let v = score(&[n(0, 5760, 60), n(5760, 7680, 62)], false);
    dynamic(&v, 0, "pp");
    dynamic(&v, 3840, "f");
    assert_eq!(lane(&v, 0), [(0, 33, 0), (3840, 96, 0)], "a note tied over the bar line: f on its second piece, at the bar line itself");
    hairpin(&v, 3840, 5760, -1, false);
    assert_eq!(lane(&v, 0), [(0, 33, 0), (3840, 96, 1), (5759, 81, 0)], "a diminuendo along that piece to the next note: from f, one marking down, implied");
    drop(v);

    let v = score(&[n(0, 960, 60), n(960, 4800, 62), n(4800, 7680, 64)], false);
    dynamic(&v, 0, "pp");
    hairpin(&v, 0, 960, 1, false);
    assert_eq!(lane(&v, 0), [(0, 33, 1), (959, 50, 0)]);
    dynamic(&v, 2880, "f");
    assert_eq!(lane(&v, 0), [(0, 33, 1), (2880, 96, 0)], "a crescendo up to a held note, then f inside it: the crescendo runs on to the f");
}

#[test]
fn the_other_hand_and_a_text_hairpin() {
    let _one = alone();
    let v = score(&whole2(), true);
    dynamic(&v, 1920, "mf");
    hairpin(&v, 1920, 3840, -1, false);
    assert!(lane(&v, 1) == lane(&v, 2) && lane(&v, 1)[..1] == [(1920, 80, 1)], "a keyboard's other hand gets the same points: {:?} {:?}", lane(&v, 1), lane(&v, 2));
    drop(v);

    let v = score(&whole2(), false);
    dynamic(&v, 0, "p");
    dynamic(&v, 3840, "f");
    hairpin(&v, 1920, 3840, 1, true);
    let pins = v.track_data(0, "pins_text");
    assert!(pins.split(' ').next().and_then(|x| x.parse::<f64>().ok()).is_some_and(|q| near(q, 2.0)) && lane(&v, 0).contains(&(1920, 49, 1)) && lane(&v, 0).contains(&(3839, 96, 0)),
            "a text crescendo from beat 3: kept as text where it starts, its ramp to the f: {pins} {:?}", lane(&v, 0));
    let steps = v.undo().len();
    hairpin(&v, 1920, 1920, 1, false);
    assert!(v.undo().len() == steps && v.notice().unwrap_or_default().contains("needs a span"), "a hairpin at a place, no span: nothing written, it says what it needs: {:?}", v.notice());
}

// ---- the editor's way in: a click or drag in the dynamics row, then Ctrl+E or H ----

/// the screen point at a tick in staff 1's dynamics row (spaces under the staff's bottom line)
fn row_point(s: &Session, tick: i64, below: f64) -> P {
    let p = s.placed();
    s.front();
    let x = score_ffi::ScoreCore_XAt(tick as f64);
    p.screen(x, num(&p.lay["staves"][0]["top"]) + 4.0 + below)
}
fn span_of(s: &Session) -> Option<(i64, i64, i64)> { let d = s.st()["dyn_span"].clone(); (!d.is_null()).then(|| (num(&d["t1"]) as i64, num(&d["t2"]) as i64, d["voice"].as_i64().unwrap_or(1))) }
fn dyn_at(s: &Session, tick: i64, name: &str) { s.click(row_point(s, tick, 2.0)); s.key_menu(CTRL_E, name) }
/// the layout's dynamics and hairpins: their ticks
fn drawn(s: &Session) -> (Vec<i64>, Vec<i64>) {
    s.idle(1);
    let of = |k: &str| { let mut v: Vec<i64> = s.marks_of(k).iter().map(|m| num(&m["tick"]).round() as i64).collect(); v.sort(); v };
    (of("dyn"), of("pin"))
}
fn mark_point(s: &Session, tick: i64) -> P { let m = s.marks_of("dyn").into_iter().find(|m| (num(&m["tick"]) - tick as f64).abs() < 0.5).unwrap(); s.mark_center(&m) }

#[test]
fn the_dynamics_row() {
    let _one = alone();
    let notes: Vec<N> = (0..8).map(|b| n(b * 4 * Q, (b + 1) * 4 * Q, 72)).collect();
    let s = edit(project(vec![track("Violin", vec![item(0.0, 16.0, &notes)])]).setting("space", "5").setting("page", "1").size(1400.0, 1000.0));
    s.idle(4);
    let r = row_point(&s, 1920, 2.0);
    s.click((r.0 + 0.3 * s.space(), r.1));
    assert_eq!(span_of(&s).map(|d| (d.0, d.2)), Some((1920, 1)), "a point just right of beat 3 under the staff is beat 3, voice 1");
    s.keys(&[ESC]);
    s.click(row_point(&s, 1920, -2.0));
    assert_eq!(span_of(&s), None, "inside the staff: nothing");
    s.keys(&[ESC]);

    dyn_at(&s, 0, "pp");
    dyn_at(&s, 1920, "mf");
    dyn_at(&s, 3840, "pp");
    assert_eq!(lane(&s, 0), [(0, 33, 0), (1920, 80, 0), (3839, 33, 0)], "clicks in the dynamics row and Ctrl+E: pp, mf on beat 3, pp on the next bar");

    s.click(mark_point(&s, 0));
    s.click_with(mark_point(&s, 1920), LMB | SHIFT);
    let span1 = span_of(&s);
    s.typed("h");
    s.click(mark_point(&s, 1920));
    s.click_with(mark_point(&s, 3839), LMB | SHIFT);
    let span2 = span_of(&s);
    s.typed_with("H", SHIFT);
    assert_eq!((span1.map(|d| (d.0, d.1)), span2.map(|d| (d.0, d.1)), lane(&s, 0)), (Some((0, 1920)), Some((1920, 3839)), SWELL.to_vec()),
               "a dynamic clicked, Shift+click on the next: the span between them; H, Shift+H: the swell");
    assert_eq!(drawn(&s), (vec![0, 1920, 3839], vec![0, 1920]), "laid out: the three markings, a hairpin from each of the first two");

    s.drag(row_point(&s, 7680, 2.0), row_point(&s, 9600, 2.0));
    let span3 = span_of(&s);
    s.typed("h");
    assert_eq!((span3.map(|d| (d.0, d.1)), lane(&s, 0)[3..].to_vec()), (Some((7680, 9600)), vec![(7679, 33, 1), (9600, 50, 0)]),
               "a drag along the row where nothing is written: that span; H: a crescendo from bar 3's note to its beat 3");
}

