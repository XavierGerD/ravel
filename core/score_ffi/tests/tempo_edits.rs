//! The tempo edits (core/score_core/src/edits/tempo.rs) in the editor: random tempo maps (markers at times in order,
//! on beats or between them, gradual changes, time signatures), two tracks of items; on each, random edits one after
//! another (a rit. or accel. and a bar's tempo typed in their dialogs, a tempo, a fermata, rubato, a time signature, a
//! tempo marking deleted), on a bar, the bars or the notes selected. Then what a dialog refuses, and says.
use crate::common;
use common::*;
use std::collections::BTreeMap;

/// the undo steps' flags, as REAPER's: the tempo map kept, the project's own text (the score's tempo text) kept
const TEMPO_MAP: i32 = 1;
const PROJECT: i32 = 8;

fn random_project(r: &mut Rng) -> Project {
    let mut tracks = vec![];
    for _ in 0..2 {
        let (mut items, mut at) = (vec![], 0.0);
        for _ in 0..r.int(1, 2) {
            let len = r.pick(&[8, 12, 16]);
            let notes: Vec<N> = (0..len * 2 - 2).step_by(2).map(|q| n(q * Q, q * Q + r.pick(&[480, 960, 1920]), r.int(60, 80) as i32)).collect();
            items.push(item(at, len as f64, &notes));
            at += len as f64 + r.pick(&[0.0, 2.0]);
        }
        tracks.push(track("Flute", items));
    }
    let (mut markers, mut at) = (vec![], 0.0);
    if r.once_in(0.3) { markers.push(mk(0.0, r.pick(&[100.0, 80.0, 132.0]), 4, 4)) }
    for _ in 0..r.int(0, 5) {
        at += r.pick(&[0.5, 1.0, 1.5, 2.0, 2.0, 4.0, 0.25, 0.625]);
        let (num, den) = if r.once_in(0.3) { (r.pick(&[3, 4, 6, 2]), r.pick(&[4, 8, 4])) } else { (0, 0) };
        markers.push(Mk { lin: r.once_in(0.3), ..mk(at, r.pick(&[60.0, 90.0, 120.0, 144.0, 72.5, 200.0, 45.0]), num, den) });
    }
    project(tracks).markers(&markers)
}

/// each item's start and end, in quarters
fn items(s: &Session) -> Vec<(f64, f64)> {
    (0..2).flat_map(|t| s.clips(t)).map(|c| s.h.clip_span(c).unwrap()).collect()
}
type Bar = (f64, f64, i32, i32);
fn bars(s: &Session) -> Vec<Bar> { (0..12).map(|m| s.h.measure(m).unwrap()).collect() }
/// (a bar can start between two ticks: the score's are whole)
fn at_tick(m: &Value, q: f64) -> bool { (num(&m["tick"]) - q * 960.0).abs() <= 0.501 }
fn kind_of(m: &Value) -> &str { m["kind"].as_str().unwrap() }

/// the tempo "a tempo" at q goes back to: the one before the last rit. or accel.
fn went_back_to(marks: &[Value], q: f64) -> Option<f64> {
    let mut back = None;
    for m in marks.iter().filter(|m| num(&m["tick"]) < q * 960.0 - 0.5) {
        match kind_of(m) { "rit" | "accel" => back = back.or(m["qpm"].as_f64()), "metro" | "atempo" => back = None, _ => {} }
    }
    back
}

/// one random edit, everything about it checked; its kind when one was done
fn an_edit(s: &Session, r: &mut Rng, here: &str) -> Option<&'static str> {
    let (was, on, marks, undos) = (bars(s), items(s), s.tempo_marks(), s.undo().len());
    // where: a bar of a menu, the bars selected (two), or the notes there (in the first bars, which the items have)
    let m = r.int(0, 3) as usize;
    let place = r.pick(&["bar", "bars", "notes"]);
    let (q1, mut q2, ..) = was[m];
    for c in s.clips(0).into_iter().chain(s.clips(1)) { s.h.select_all(c, false) }
    s.no_bars();
    s.idle(1);                                               // (deselected: read again before anything else is selected)
    let mut facts = json!({});
    let mut held: Vec<(f64, f64)> = vec![];
    match place {
        "bar" => facts = json!({ "m": m }),
        "bars" => { s.select_bars((1, m), (1, m + 1)); q2 = was[m + 1].1 }
        _ => {
            for c in s.clips(0) {
                for (i, n) in s.h.notes(c).iter().enumerate() {
                    let (a, b) = (s.h.clip_qn(c, n.start).unwrap(), s.h.clip_qn(c, n.end).unwrap());
                    if a >= q1 - 1e-6 && a < q2 - 1e-6 { s.h.note_select(c, i as i32, true); held.push((a, b)) }
                }
            }
            if held.is_empty() { return None }
            q2 = held.iter().map(|h| h.1).fold(0.0, f64::max);
        }
    }
    let q1 = held.first().map_or(q1, |h| h.0);
    s.idle(2);
    let with = |more: Value| { let mut f = facts.clone(); for (k, v) in more.as_object().unwrap() { f[k] = v.clone() } f };
    let secs = |a: f64, b: f64| s.h.qn_time(b).unwrap() - s.h.qn_time(a).unwrap();
    let marker_inside = s.h.tempo_markers().unwrap().iter().any(|k| { let q = s.h.time_qn(k.0).unwrap(); q1 < q && q < q2 });
    let now = s.qpm(q1);
    let kind = r.pick(&["ramp", "ramp", "a_tempo", "fermata", "rubato", "tempo", "time_signature", "delete", "delete"]);
    let here = format!("{here}: {kind} on {place} at {q1}");
    let asked = |got: f64, want: f64, by: f64| assert!(near_by(got, want, by), "{here}: the tempo {got}, {want} asked");
    // (its undo step's name; whether the score's tempo text is written with it)
    let (mut name, mut text) = (None, false);
    match kind {
        "ramp" => {
            let by = r.pick(&[-1, 1]);
            let to = (now * if by < 0 { 0.7 } else { 1.4 }).round();
            let sig = was.iter().find(|b| b.0 - 1e-6 <= q1 && q1 < b.1 - 1e-6).unwrap();
            let unit = marks.iter().rfind(|x| kind_of(x) == "metro" && num(&x["tick"]) <= q1 * 960.0 + 0.001).and_then(|x| x["beat"].as_f64())
                .unwrap_or(if sig.3 == 8 && sig.2 % 3 == 0 { 1.5 } else { 1.0 });
            let typed = format!("{:.4}", to / unit);
            s.type_in(&typed);
            s.act("ramp", with(json!({ "dir": by })));
            s.idle(3);
            name = Some(if by < 0 { "rit." } else { "accel." }.to_string());
            asked(s.qpm(q2), typed.parse::<f64>().unwrap() * unit, 1e-3);
        }
        "a_tempo" => {
            s.act("a_tempo", facts.clone());
            match went_back_to(&marks, q1) {
                Some(back) => { name = Some("a tempo".into()); asked(s.qpm(q1), back, 1e-4) }
                None => assert_eq!(s.notice().as_deref(), Some("a tempo: there is no rit. or accel. before it to come back from."), "{here}"),
            }
        }
        "fermata" => {
            let factor = r.pick(&[1.5, 2.0, 3.0]);
            let there = marks.iter().any(|x| kind_of(x) == "fermata" && at_tick(x, q1));
            s.act("fermata", with(json!({ "factor": factor })));
            text = true;
            match place {
                "bars" => return None,                       // (its notes are not selected with it here)
                "notes" => {
                    name = Some("fermata".into());
                    let end = held.iter().filter(|h| near(h.0, q1)).map(|h| h.1).fold(0.0, f64::max);
                    let want = 60.0 * (end - q1) * factor / now;
                    assert!(there || marker_inside || near_by(secs(q1, end), want, 1e-4), "{here}: {} s, {want} asked", secs(q1, end));
                }
                _ => {}
            }
        }
        "rubato" => {
            s.act("rubato", facts.clone());
            (name, text) = (Some("rubato".into()), true);
            assert!(s.tempo_marks().iter().any(|x| kind_of(x) == "rubato" && at_tick(x, q1)), "{here}: no rubato there");
        }
        "tempo" => {
            let (beat, unit) = r.pick(&[("q", 1.0), ("q.", 1.5), ("h", 2.0)]);
            let n = r.pick(&[50.0, 72.0, 90.5, 120.0]);
            s.type_in(&format!("{beat}|{n}"));
            s.act("tempo", json!({ "m": m }));
            s.idle(3);
            name = Some(format!("tempo {}", n * unit));
            asked(s.qpm(was[m].0), n * unit, 1e-4);
        }
        "time_signature" => {
            let (num, den) = r.pick(&[(3, 4), (6, 8), (2, 4), (5, 4), (4, 4)]);
            let before = s.qpm(was[m].0);
            s.act("time_signature", json!({ "m": m, "num": num, "den": den }));
            name = Some(format!("time signature {num}/{den}"));
            let b = bars(s)[m];
            assert_eq!((b.2, b.3), (num, den), "{here}");
            asked(s.qpm(was[m].0), before, 1e-4);
        }
        _ => {
            let there: Vec<Value> = s.marks_of("tempo").into_iter().filter(|m| num(&m["tick"]) > 0.0).collect();
            if there.is_empty() { return None }
            let mark = &there[r.int(0, 9) as usize % there.len()];
            s.select_mark(mark);
            s.act("delete_mark", json!({}));
            let what = mark["name"].as_str().unwrap();
            let label = match what { "rit" => "rit.", "accel" => "accel.", "atempo" => "a tempo", "metro" => "tempo change", other => other };
            (name, text) = (Some(format!("remove {label}")), what == "fermata" || what == "rubato");
        }
    }
    s.idle(2);
    // (90 and 90.0 are the same tempo)
    let said: Vec<String> = s.undo()[undos..].iter().map(|n| if n.starts_with("tempo ") { n.trim_end_matches(".0").into() } else { n.clone() }).collect();
    assert_eq!(said, Vec::from_iter(name.clone()), "{here}: one undo step, of its name");
    if name.is_some() {
        let flags = s.h.undo_flags();
        assert!(flags & TEMPO_MAP != 0 && (!text || flags & PROJECT != 0), "{here}: its undo step keeps {flags}");
    }
    assert_eq!(s.message(), None, "{here}");
    let same = items(s).iter().zip(&on).all(|(a, b)| near(a.0, b.0) && near(a.1, b.1));
    assert!(same && items(s).len() == on.len(), "{here}: every item on the beats it was on: {on:?}, now {:?}", items(s));
    if kind != "time_signature" {
        let same = bars(s).iter().zip(&was).all(|(a, b)| near(a.0, b.0) && near(a.1, b.1) && (a.2, a.3) == (b.2, b.3));
        assert!(same, "{here}: the bars as they were: {was:?}, now {:?}", bars(s));
    }
    name.map(|_| kind)
}

#[test]
fn random_edits_of_random_tempo_maps() {
    let _one = alone();
    let mut done: BTreeMap<&str, usize> = BTreeMap::new();
    for case in 0..60 {
        let mut r = Rng::new(500 + case);
        let s = Session::new(random_project(&mut r));
        s.idle(3);
        for step in 0..5 {
            if let Some(kind) = an_edit(&s, &mut r, &format!("case {case} step {step}")) { *done.entry(kind).or_default() += 1 }
        }
    }
    assert!(done.len() == 7 && done.values().all(|&n| n >= 5), "each kind of edit many times: {done:?}");
}

/// an act asked and its dialog's answers typed: what it says is wrong with them, the undo steps then
fn answered(s: &Session, act: &str, facts: Value, typed: &[&str]) -> (Option<String>, Vec<String>) {
    let n = s.undo().len();
    let mut facts = facts;
    facts["typed"] = json!(typed);
    let r = s.act(act, facts);
    s.idle(2);
    (r["problem"].as_str().or(r["r"]["problem"].as_str()).map(String::from), s.undo()[n..].to_vec())
}
fn two_notes() -> Session { let s = Session::new(flute(8.0, &[n(0, 960, 72), n(3840, 4800, 74)])); s.idle(3); s }
fn taken(name: &str) -> (Option<String>, Vec<String>) { (None, vec![name.into()]) }

#[test]
fn a_time_signature_typed() {
    let _one = alone();
    let s = two_notes();
    let refused = (Some("Write the time signature as two numbers, e.g. 7/8 (the lower one 1, 2, 4, 8, 16 or 32), or C for common time and C| for cut time.".to_string()), vec![]);
    for t in ["7/7", "0/4"] { assert_eq!(answered(&s, "time_signature", json!({ "m": 1 }), &[t]), refused, "{t}") }
    assert_eq!(answered(&s, "time_signature", json!({ "m": 1 }), &[" 7 / 8 "]), taken("time signature 7/8"));
}

#[test]
fn a_tempo_typed() {
    let _one = alone();
    let s = two_notes();
    let refused = (Some("Write the beat (q, q., h, h., e or e.: a dot for a dotted note) and the beats per minute, e.g. q. and 60.".to_string()), vec![]);
    // (a beat that isn't one, 0, nothing)
    for t in [["w", "60"], ["q", "0"], ["q", ""]] { assert_eq!(answered(&s, "tempo", json!({ "m": 1 }), &t), refused, "{t:?}") }
    assert_eq!(answered(&s, "tempo", json!({ "m": 1 }), &["Q.", " 60 "]), taken("tempo 90.0"));
    assert!(near(s.qpm(4.0), 90.0), "a dotted quarter = 60 is 90 quarters: {}", s.qpm(4.0));
    assert!(s.data("tempo_beats").contains("4.000000:1.5000;"), "its beat kept: {}", s.data("tempo_beats"));
}

#[test]
fn a_rit_typed() {
    let _one = alone();
    let s = two_notes();
    let refused = (Some("A rit. ends slower than the tempo it starts from (120): write the tempo it reaches, e.g. 90.".to_string()), vec![]);
    for t in ["120", "fast"] { assert_eq!(answered(&s, "ramp", json!({ "m": 0, "dir": -1 }), &[t]), refused, "{t}") }
    assert_eq!(answered(&s, "ramp", json!({ "m": 0, "dir": -1 }), &["80"]), taken("rit."));
}

#[test]
fn a_tempo_after_two_rits() {
    let _one = alone();
    let s = Session::new(flute(24.0, &run_of(0, 48, |i| 60 + i % 12)));
    s.idle(3);
    // (back to the tempo before the first of them, not to what it had come down to)
    assert_eq!(answered(&s, "ramp", json!({ "m": 0, "dir": -1 }), &["90"]), taken("rit."));
    assert_eq!(answered(&s, "ramp", json!({ "m": 1, "dir": -1 }), &["60"]), taken("rit."));
    assert_eq!(s.tempo_marks().iter().filter(|m| kind_of(m) == "rit").count(), 2);
    assert!(near_by(s.qpm(8.0), 60.0, 1e-3));
    s.act("a_tempo", json!({ "m": 2 }));
    s.idle(2);
    assert!(near_by(s.qpm(8.0), 120.0, 1e-4), "{}", s.qpm(8.0));
}
