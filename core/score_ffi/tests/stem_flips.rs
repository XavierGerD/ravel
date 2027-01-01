//! Stems flipped (X): the layout still, a beam's or a flag's distance from its noteheads mirrored and back again (moved
//! by hand too), a quarter's stem as long either side, across a piano's staves on lines folded either way; stems
//! written earlier on chords not selected not defeating a beam's flip, none vanishing; a tied note's pieces in chords
//! of other directions keeping their stems.
use crate::common;
use common::*;

fn x(s: &Session) { s.keys(&['x' as i64]) }
/// the staves' tops and the lines' pages, places and heights
fn layout(s: &Session) -> Vec<f64> {
    let h = num(&s.layout()["height"]);
    list(&s.layout()["staves"]).iter().map(|x| num(&x["top"])).chain(list(&s.pages()["systems"]).iter().flat_map(|sy| [num(&sy["page"]), num(&sy["y"]), sy["h"].as_f64().unwrap_or(h)])).collect()
}
/// a beam's or a flag's notes
fn beam_notes(s: &Session, m: &Value) -> Vec<Value> {
    let voice = m["voice"].as_i64().unwrap_or(1);
    let at = s.find(json!({ "ids": true, "staff": m["staff"], "tick": m["tick"], "voice": voice }));
    if m["kind"] == "flag" || at.is_empty() { return at }
    let tick = num(&m["tick"]);
    let last = list(&s.layout()["mticks"]).iter().filter(|mt| tick >= num(&mt["start"]) && tick < num(&mt["start"]) + num(&mt["len"])).map(|mt| num(&mt["start"]) + num(&mt["len"])).last();
    s.find(json!({ "ids": true, "staff": m["staff"], "voice": voice, "t1": tick, "t2": last })).into_iter().filter(|h| h["ev"]["beam_group"] == at[0]["ev"]["beam_group"]).collect()
}
/// a note's middle's height in the window, with the staff it's drawn on
fn note_y(s: &Session, h: &Value) -> f64 {
    let p = s.placed();
    let (x, y) = ((num(&h["x1"]) + num(&h["x2"])) / 2.0, (num(&h["y1"]) + num(&h["y2"])) / 2.0);
    let sy = p.system_of(x);
    let staff = (num(&h["staff"]) as i64 + h["ev"]["cross"].as_i64().unwrap_or(0)) as usize;
    p.system_rect(&sy).5 + (y - p.staff_dy(&sy, staff).unwrap_or(0.0)) * p.sp
}
/// each beam's and flag's ends: (tick, its notes' middle there, how far its end is from it), in the window
fn geometry(s: &Session) -> Vec<(i64, f64, f64)> {
    s.idle(1);
    s.marks(json!({ "kinds": ["beam", "flag"] })).iter().flat_map(|m| {
        let notes = beam_notes(s, m);
        let ticks: Vec<f64> = notes.iter().map(|h| num(&h["ev"]["tick"])).collect();
        let (t1, t2) = (ticks.iter().cloned().fold(f64::MAX, f64::min), ticks.iter().cloned().fold(f64::MIN, f64::max));
        (1..=list(&m["anchors"]).len() / 2).map(|k| {
            let t = if k == 1 { t1 } else { t2 };
            let ys: Vec<f64> = notes.iter().filter(|h| num(&h["ev"]["tick"]) == t).map(|h| note_y(s, h)).collect();
            let head = (ys.iter().cloned().fold(f64::MAX, f64::min) + ys.iter().cloned().fold(f64::MIN, f64::max)) / 2.0;
            (num(&m["tick"]) as i64, head, s.anchor_screen(m, k).1 - head)
        }).collect::<Vec<_>>()
    }).collect()
}
fn mirrored(a: &[(i64, f64, f64)], b: &[(i64, f64, f64)], sign: f64) -> bool { a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x.1 - y.1).abs() < 1e-6 && (x.2 * sign - y.2).abs() < 0.01) }
/// each stemmed chord: (tick, its stem's side, how far it shows past its noteheads; > 0 when it shows)
fn stems(s: &Session) -> Vec<(i64, String, f64)> {
    let mut by: std::collections::BTreeMap<i64, (String, f64, f64, f64)> = Default::default();
    for h in s.find(json!({})) {
        let (ev, y) = (&h["ev"], (num(&h["y1"]) + num(&h["y2"])) / 2.0);
        let (Some(stem), Some(tip)) = (ev["stem"].as_str(), ev["tip"].as_f64()) else { continue };
        let e = by.entry(num(&ev["tick"]) as i64).or_insert((stem.into(), tip, y, y));
        (e.2, e.3) = (e.2.min(y), e.3.max(y));
    }
    by.into_iter().map(|(t, (stem, tip, lo, hi))| { let h = if stem == "up" { hi - tip } else { tip - lo }; (t, stem, h) }).collect()
}

/// four 16ths, an 8th and a half (or across a piano's staves: the 16ths and the 8th over a whole note), selected
fn group(piano: bool) -> Vec<N> {
    let ps: [i32; 4] = if piano { [72, 74, 76, 77] } else { [84, 86, 88, 89] };
    let mut v: Vec<N> = ps.iter().enumerate().map(|(k, &p)| n(k as i64 * 240, (k as i64 + 1) * 240, p).sel()).collect();
    v.push(n(1920, 2400, ps[0]).sel());
    v.push(if piano { n(0, 3840, 36) } else { n(2880, 3840, 84).sel() });
    v
}

#[test]
fn mirrored_and_back() {
    let _one = alone();
    for page in ["0", "1"] {
        // (moved by hand too: a beam's height and slant, a flag's stem)
        let p = project(vec![track("Flute", vec![item(0.0, 8.0, &group(false))]).data("marks_dy", "beam:0:1.1=1.25;beam:0:1.2=-0.75;stem:1920:1=2;")]).setting("page", page);
        let s = Session::new(p);
        s.idle(1);
        let (before, original) = (geometry(&s), layout(&s));
        assert!(before.len() >= 3, "{before:?}");
        let undos = s.undo().len();
        x(&s);
        assert_eq!(layout(&s), original, "page {page}: X shifts nothing of the layout");
        assert!(mirrored(&before, &geometry(&s), -1.0) && s.undo().len() == undos + 1, "page {page}: X mirrors the beam's and the flag's distances: {before:?} {:?}", geometry(&s));
        x(&s);
        assert!(layout(&s) == original && mirrored(&before, &geometry(&s), 1.0), "page {page}: a second X puts them back");
    }
}

#[test]
fn a_quarter_s_stem_as_long_either_side() {
    let _one = alone();
    let s = Session::new(flute(8.0, &group(false)));
    s.idle(1);
    let q = |s: &Session| { let h = s.find(json!({ "tick": 2880 }))[0].clone(); (num(&h["ev"]["tip"]), (num(&h["y1"]) + num(&h["y2"])) / 2.0) };
    let ((tip, head), base) = (q(&s), layout(&s));
    x(&s);
    assert!(((q(&s).0 - head) + (tip - head)).abs() < 1e-6 && layout(&s) == base, "its stem as long the other way, its staff still");
    x(&s);
    assert!((q(&s).0 - tip).abs() < 1e-6);
}

#[test]
fn across_a_piano_s_staves() {
    let _one = alone();
    for mixed in [false, true] {
        for gap in [-6, 6] {
            let cross = if mixed { "240:1 720:1 1920:1" } else { "0:1 240:1 480:1 720:1 1920:1" };
            let s = Session::new(project(vec![track("Piano", vec![item(0.0, 8.0, &group(true)).data("cross", cross)])]).setting("page", "1").data("line_gaps", &format!("0:{}:2={gap};", guid(0))));
            s.idle(1);
            let (original, before) = (layout(&s), geometry(&s));
            x(&s);
            assert!(layout(&s) == original && mirrored(&before, &geometry(&s), -1.0), "mixed {mixed}, gap {gap}: X mirrors the ends round their own chords: {before:?} {:?}", geometry(&s));
            x(&s);
            assert!(layout(&s) == original && mirrored(&before, &geometry(&s), 1.0), "mixed {mixed}, gap {gap}: and back");
        }
    }
}

#[test]
fn stems_written_before_on_chords_not_selected() {
    let _one = alone();
    // (a stem gone the wrong way has no length: checked on each chord's stem as well as the beam's ends)
    for over in ["u", "d"] {
        for selected in [0, 1] {
            let notes: Vec<N> = [(0, 480, 72), (480, 960, 74), (1920, 2400, 76), (2400, 2880, 77)].iter().enumerate().map(|(i, &(a, b, p))| { let x = n(a, b, p); if i == selected { x.sel() } else { x } }).collect();
            let s = Session::new(project(vec![track("Flute", vec![item(0.0, 8.0, &notes).data("notation", &format!("0:{over} 480:{over}"))])]).setting("page", "1"));
            s.idle(1);
            let (before, base, initial, undos) = (geometry(&s), layout(&s), stems(&s), s.undo().len());
            assert_eq!(initial.len(), 4, "{initial:?}");
            for turn in 1..=2 {
                x(&s);
                let now = stems(&s);
                for (old, new) in initial.iter().zip(&now) {
                    assert!(new.2 > 0.0, "{over} {selected} turn {turn}: a stem vanished: {new:?}");
                    let flipped = if old.1 == "up" { "down" } else { "up" };
                    assert_eq!(new.1, if old.0 < 960 && turn == 1 { flipped } else { old.1.as_str() }, "{over} {selected} turn {turn}: the beam's stems flipped, the others not");
                }
                for (old, new) in before.iter().zip(&geometry(&s)) {
                    let sign = if old.0 == 0 && turn == 1 { -1.0 } else { 1.0 };
                    assert!((new.2 - sign * old.2).abs() < 0.01, "{old:?} {new:?}");
                }
                assert!(layout(&s) == base && s.undo().len() == undos + turn, "the layout still, a step a turn");
                assert_eq!(s.notes().iter().map(|n| n.sel).collect::<Vec<_>>(), (0..4).map(|i| i == selected).collect::<Vec<_>>(), "the selection kept");
            }
        }
    }
}

#[test]
fn a_tied_note_s_pieces_keep_their_stems() {
    let _one = alone();
    // (a tied note in chords of other directions: the notation flag they share changed, an unchanged piece's stem not
    // turned inside out)
    let notes = [n(960, 1200, 50).sel(), n(720, 1680, 79), n(720, 960, 88).sel(), n(1920, 2880, 70).sel(), n(240, 720, 55), n(960, 1920, 60).sel(), n(720, 1200, 86).sel()];
    let s = Session::new(flute(8.0, &notes));
    s.idle(1);
    for _ in 0..2 {
        x(&s);
        let got = stems(&s);
        assert!(!got.is_empty() && got.iter().all(|e| e.2 > 0.0), "a tied piece lost its stem after X: {got:?}");
    }
}

#[test]
fn crossed_stems_flipped_and_back() {
    let _one = alone();
    for mixed in [false, true] {
        // (a piano's two 8ths crossed down, both or the first alone, over a whole note)
        let s = Session::new(project(vec![track("Piano", vec![item(0.0, 8.0, &[n(0, 480, 72).sel(), n(480, 960, 74), n(0, 3840, 36)])])]));
        s.idle(1);
        let upper = |s: &Session, sel: bool| { let v: Vec<N> = s.notes().into_iter().map(|x| N { sel: sel && x.p >= 60, ..x }).collect(); s.set_notes(0, 0, &v); call!(ScoreCore_EditorFrame, json!({ "id": s.id, "op": "edited" })); s.idle(1) };
        if !mixed { upper(&s, true) }
        s.act("cross", json!({ "dir": 1 }));
        assert_eq!(s.clip_data(0, 0, "cross"), if mixed { "0:1" } else { "0:1 480:1" });
        upper(&s, true);
        let at = |s: &Session| -> Vec<String> { [0, 480].iter().map(|&t| str_of(&s.find(json!({})).into_iter().find(|h| h["ev"]["kind"] == "chord" && num(&h["ev"]["tick"]) == t as f64 && h["note"]["pitch"].as_i64().unwrap_or(0) >= 60).unwrap()["ev"]["stem"])).collect() };
        x(&s);
        let first = at(&s);
        x(&s);
        let second = at(&s);
        assert!(first.iter().zip(&second).all(|(a, b)| a != b && !a.is_empty()), "mixed {mixed}: X flips crossed stems, and back: {first:?} {second:?}");
    }
}
