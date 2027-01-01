//! Tempo markings and time signatures written into the tempo map and read back from it, the music keeping its beats;
//! rubato played live; 8va lines and lyrics.
use crate::common;
use common::draw::{glyph, Kind};
use common::edit::*;
use common::*;

/// an empty clip, and one at quarter 8 with a note of five beats and one of one
fn at_8() -> Project { flute(2.0, &[]).with_item(item(4.0, 4.0, &[n(0, 4800, 72), n(4800, 5760, 74)])) }
trait With { fn with_item(self, i: Item) -> Self; }
impl With for Project { fn with_item(mut self, i: Item) -> Project { self.tracks[0].items.push(i); self } }
/// ...3/4 from bar 5
fn three_four() -> Project { at_8().markers(&[mk(0.0, 120.0, 4, 4), mk(8.0, 120.0, 3, 4)]) }
fn marks(s: &Session) -> Vec<(String, f64, f64, bool)> { s.tempo_marks().iter().map(|m| (str_of(&m["kind"]), (num(&m["tick"]) / Q as f64).floor(), m["t2"].as_f64().unwrap_or(0.0) / Q as f64, m["cont"] == true)).collect() }
fn mark(k: &str, a: i64, b: i64) -> (String, f64, f64, bool) { (k.into(), a as f64, b as f64, false) }
fn kinds(s: &Session) -> Vec<(String, i64)> { marks(s).into_iter().map(|m| (m.0, m.1 as i64)).collect() }
fn at(k: &[(&str, i64)]) -> Vec<(String, i64)> { k.iter().map(|k| (k.0.to_string(), k.1)).collect() }
/// (quarter, tempo, beats) of the map's markers
fn map(s: &Session) -> Vec<(f64, f64, i32)> { (0..s.h.tempo_count().unwrap()).map(|i| { let m = s.h.tempo_marker(i).unwrap(); (s.h.time_qn(m.time).unwrap(), m.bpm, m.num) }).collect() }
fn act(s: &Session, name: &str, facts: Value) { s.act(name, facts); s.idle(2) }
fn remove(s: &Session, name: &str) { let m = s.marks_of("tempo").into_iter().find(|m| m["name"] == name).unwrap_or_else(|| panic!("no {name}")); s.select_mark(&m); s.act("delete_mark", json!({})); s.idle(2) }
fn beat(s: &Session, a: f64) -> f64 { s.h.qn_time(a + 1.0).unwrap() - s.h.qn_time(a).unwrap() }
fn second(s: &Session) -> (f64, f64) { let i = &s.h.items(s.track(0)).unwrap()[1]; (s.h.time_qn(i.pos).unwrap(), s.h.time_qn(i.pos + i.len).unwrap()) }

both! {
fn the_music_keeps_its_beats() {
    let s = edit(three_four());
    s.idle(3);
    act(&s, "tempo", json!({ "m": 1, "typed": ["q", "60"] }));
    let i = second(&s);
    assert!(near(i.0, 8.0) && near(i.1, 16.0) && near(s.h.items(s.track(0)).unwrap()[1].pos, 6.0), "the later clip on its beats: {i:?}");
    let m = map(&s);
    assert!(m.iter().any(|m| near(m.0, 16.0) && m.2 == 3), "the 3/4 on its bar: {m:?}");
    assert!(near(s.qpm(4.0), 60.0) && near(s.qpm(0.0), 120.0));
    act(&s, "time_signature", json!({ "m": 2, "num": 6, "den": 8 }));
    let b = s.h.measure(2).unwrap();
    assert_eq!((b.2, b.3), (6, 8));
    assert!(near(s.qpm(8.0), 60.0) && near(second(&s).0, 8.0), "bar 3 in 6/8, its tempo as it was");
    let before = map(&s).len();
    act(&s, "tempo", json!({ "m": 1, "typed": ["q", "90"] }));
    assert_eq!(map(&s).len(), before, "a tempo there already: changed, not a second one");
    assert!(near(s.qpm(4.0), 90.0) && near(second(&s).0, 8.0));
}

fn a_rit_its_end_and_a_fermata() {
    let s = edit(three_four());
    s.idle(3);
    act(&s, "ramp", json!({ "dir": -1, "q1": 4, "q2": 8, "typed": ["60"] }));
    let m = map(&s);
    assert!(m.iter().any(|m| near(m.0, 4.0)) && m.iter().any(|m| near(m.0, 8.0) && near(m.1, 60.0)) && m.iter().any(|m| near(m.0, 16.0) && m.2 == 3), "{m:?}");
    assert!((s.qpm(4.0) - 120.0).abs() < 0.02 && s.qpm(6.0) > 60.0 && s.qpm(6.0) < 120.0 && near(s.qpm(8.0), 60.0), "falling through bar 2");
    assert!(near(second(&s).0, 8.0));
    assert_eq!(marks(&s), [mark("metro", 0, 0), mark("rit", 4, 8)], "read back: no tempo at its end, nor at the 3/4");
    act(&s, "a_tempo", json!({ "q1": 12, "q2": 16 }));
    assert!((s.qpm(12.0) - 120.0).abs() < 0.01);
    assert_eq!(marks(&s).last(), Some(&mark("atempo", 12, 0)));
    act(&s, "fermata", json!({ "q1": 13, "q2": 14, "factor": 2 }));
    assert!((beat(&s, 13.0) - 1.0).abs() < 1e-4 && (s.qpm(14.0) - 120.0).abs() < 0.01, "held twice as long, the tempo back after it");
    let m = marks(&s);
    assert!(m.contains(&mark("fermata", 13, 14)) && !m.iter().any(|m| m.0 == "metro" && m.1 > 0.0), "{m:?}");
    assert!(map(&s).last().is_some_and(|m| near(m.0, 16.0) && m.2 == 3), "the 3/4 still on its bar");
    remove(&s, "fermata");
    assert!((beat(&s, 13.0) - 0.5).abs() < 1e-4 && !marks(&s).iter().any(|m| m.0 == "fermata"));
    remove(&s, "rit");
    assert!(near(s.qpm(6.0), 120.0) && near(s.qpm(10.0), 120.0));
    assert_eq!(marks(&s), [mark("metro", 0, 0)], "and the a tempo, with nothing to do");
}

fn a_fermata_in_a_rit() {
    // (on its last beat: the rit. runs up to it)
    let s = edit(at_8());
    s.idle(3);
    act(&s, "ramp", json!({ "dir": -1, "q1": 4, "q2": 8, "typed": ["60"] }));
    act(&s, "fermata", json!({ "q1": 7, "q2": 8, "factor": 2 }));
    let up_to = s.qpm(7.0 - 2.0 / 4096.0);
    assert!(up_to > 70.0 && up_to < 80.0 && (s.qpm(7.0) - up_to / 2.0).abs() < 0.2 && near(s.qpm(8.0), 60.0), "{up_to} {}", s.qpm(7.0));
    assert_eq!(kinds(&s), at(&[("metro", 0), ("rit", 4), ("fermata", 7)]));
    act(&s, "a_tempo", json!({ "q1": 8, "q2": 12 }));
    assert_eq!(kinds(&s), at(&[("metro", 0), ("rit", 4), ("fermata", 7), ("atempo", 8)]));
    drop(s);
    // (inside it: it goes on after)
    let s = edit(at_8());
    s.idle(3);
    act(&s, "ramp", json!({ "dir": -1, "q1": 4, "q2": 12, "typed": ["60"] }));
    act(&s, "fermata", json!({ "q1": 6, "q2": 7, "factor": 2 }));
    assert_eq!(kinds(&s), at(&[("metro", 0), ("rit", 4), ("fermata", 6), ("rit", 7)]));
    assert!(marks(&s)[3].3, "its continuation");
    assert!(near(s.qpm(12.0), 60.0) && s.qpm(9.0) > 60.0 && s.qpm(9.0) < s.qpm(7.01));
}

fn a_rit_from_a_note_s_menu() {
    let s = edit(scale());
    s.pick_to(4, 7);
    s.type_in("80");
    s.note_menu(4, "Tempo>rit. (gradually slower)...");
    s.idle(2);
    assert!(near(s.qpm(8.0), 80.0) && (s.qpm(4.0) - 120.0).abs() < 0.02, "{} {}", s.qpm(4.0), s.qpm(8.0));
    let rit = || s.score_ops().into_iter().filter(|o| o.is(Kind::Text) && o.s == "rit.").collect::<Vec<_>>();
    let r = rit();
    assert_eq!(r.len(), 1);
    let dashes = s.score_ops().iter().filter(|o| o.is(Kind::Rect) && o.h <= 2.0 && (3.0..=8.0).contains(&o.w) && o.x > r[0].x && (o.y - r[0].y).abs() < 30.0).count();
    assert!(dashes >= 3, "{dashes}");
    s.click((r[0].x + 6.0, r[0].y + 10.0));
    s.keys(&[DELETE]);
    s.idle(2);
    assert!(rit().is_empty() && near(s.qpm(6.0), 120.0), "deleted: out of the tempo map too");
    s.note_menu(7, "Tempo>Fermata (held twice as long)");
    s.idle(2);
    assert_eq!(s.glyphs_of(glyph::FERMATA).len(), 1);
    assert!(near(beat(&s, 7.0), 1.0));
}

fn a_tempo_on_a_dotted_beat() {
    let s = edit(scale());
    let at = s.between(4, 5);
    let drawn = || { let v: Vec<String> = s.score_ops().into_iter().filter(|o| o.is(Kind::Text) && o.y < s.staff_tops()[0] && o.x > at.0 - 200.0).map(|o| o.s).collect(); v };
    let metro = score_core::glyphs::metro_text;
    for (typed, bpm, kept, head) in [("q.|60", "= 60", "4.000000:1.5", "q"), ("h.|30", "= 30", "4.000000:3.0", "h")] {
        s.type_in(typed);
        s.menu(at, "Tempo at bar 2...");
        s.idle(2);
        assert!(near(s.qpm(4.5), 90.0), "{typed}: {}", s.qpm(4.5));
        assert!(s.data("tempo_beats").starts_with(kept), "{}", s.data("tempo_beats"));
        let d = drawn();
        let all = d.concat();
        assert!(d.iter().any(|t| t == bpm) && all.contains(&metro(head)) && all.contains(&metro(".")), "{typed}: {d:?}");
    }
}

fn tempo_marks_dragged_across() {
    let s = edit(scale());
    s.idle(3);
    act(&s, "tempo", json!({ "m": 1, "typed": ["q", "60"] }));
    let metro = |s: &Session| s.marks_of("tempo").into_iter().find(|m| m["name"] == "metro" && num(&m["tick"]) > 0.0).expect("the change of tempo");
    let (m, h, sp) = (metro(&s), s.heads(), s.space());
    // a little way: drawn there, still at its note
    let steps = s.undo().len();
    s.drag(s.mark_center(&m), (s.mark_center(&m).0 + 0.6 * sp, s.mark_center(&m).1));
    let now = metro(&s);
    let by = num(&now["x1"]) - num(&m["x1"]);
    assert!(num(&now["tick"]) == 4.0 * Q as f64 && by > 0.2 && by < 0.8, "moved across, at bar 2's first note still: {m} {now}");
    assert!(near(s.qpm(4.0), 60.0) && near(s.qpm(3.5), 120.0), "the tempo as it was");
    assert_eq!((s.undo().len(), s.last_undo().as_str()), (steps + 1, "move tempo change"));
    assert!(s.track_data(0, "marks_dy").starts_with(&format!("tempo.x:{}:metro=", 4 * Q)), "{}", s.track_data(0, "marks_dy"));
    // to the third note of the bar: the tempo changes there, drawn where it was let go
    let (m, from) = (metro(&s), s.mark_center(&metro(&s)));
    s.drag(from, (from.0 + h[6].0 - h[4].0, from.1));
    let now = metro(&s);
    assert_eq!(num(&now["tick"]), 6.0 * Q as f64, "at note 7: {now}");
    assert!((num(&now["x1"]) - num(&m["x1"]) - (h[6].0 - h[4].0) / sp).abs() < 0.5, "drawn where it was let go: {m} {now}");
    assert!(near(s.qpm(5.0), 120.0) && near(s.qpm(6.0), 60.0), "the tempo changes at note 7 now: {} {}", s.qpm(5.0), s.qpm(6.0));
    assert_eq!(kinds(&s), at(&[("metro", 0), ("metro", 6)]));
    assert_eq!((s.undo().len(), s.last_undo().as_str()), (steps + 2, "move tempo change"), "one step");
    assert!(s.track_data(0, "marks_dy").starts_with(&format!("tempo.x:{}:metro=", 6 * Q)), "its place across kept with it: {}", s.track_data(0, "marks_dy"));
    // deleted: where it was moved to goes too
    s.select_mark(&metro(&s));
    act(&s, "delete_mark", json!({}));
    assert_eq!((kinds(&s), s.track_data(0, "marks_dy")), (at(&[("metro", 0)]), String::new()));
}

fn a_rit_dragged_across() {
    let s = edit(scale());
    s.idle(3);
    act(&s, "ramp", json!({ "dir": -1, "q1": 4, "q2": 8, "typed": ["60"] }));
    let h = s.heads();
    let m = s.marks_of("tempo").into_iter().find(|m| m["name"] == "rit").expect("the rit.");
    let from = s.mark_center(&m);
    s.drag(from, (from.0 + h[5].0 - h[4].0, from.1));
    assert_eq!(marks(&s), [mark("metro", 0, 0), mark("rit", 5, 9)], "from note 6, as long as it was");
    assert!((s.qpm(5.0) - 120.0).abs() < 0.02 && near(s.qpm(9.0), 60.0), "the tempo it reaches as it was");
    assert_eq!(s.last_undo(), "move rit.");
}

fn a_tempo_text_dragged_across() {
    let s = edit(scale());
    s.idle(3);
    s.pick(0);
    act(&s, "typed_text", json!({ "class": "tempo", "typed": ["Allegro"] }));
    let word = |s: &Session| s.marks(json!({})).into_iter().find(|m| m["label"] == "tempo:Allegro").expect("the tempo text");
    let (m, h) = (word(&s), s.heads());
    let from = s.mark_center(&m);
    s.drag(from, (from.0 + h[2].0 - h[0].0, from.1));
    assert_eq!(num(&word(&s)["tick"]), 2.0 * Q as f64, "at note 3 now: {}", word(&s));
    assert_eq!(s.last_undo(), "move tempo text");
    assert!(s.track_data(0, "marks_dy").starts_with(&format!("text.x:{}:tempo:Allegro=", 2 * Q)), "{}", s.track_data(0, "marks_dy"));
}

fn an_8va_line() {
    let s = edit(scale());
    let was = s.heads();
    s.pick_to(0, 3);
    s.note_menu(0, "8va / 8vb>8va (written an octave lower)");
    let down: Vec<f64> = s.heads().iter().zip(&was).map(|(a, b)| a.1 - b.1).collect();
    assert!(down[..4].iter().all(|d| (d - 3.5 * s.space()).abs() < 1.0) && down[4..].iter().all(|d| d.abs() < 0.1), "3.5 spaces down, the others as they were: {down:?}");
    assert!(s.score_ops().iter().any(|o| o.text("8va")));
    assert_eq!((s.ottavas(0), s.pitches(0)), (vec![(0, 4 * Q, 1)], SCALE.to_vec()));
    s.note_menu(0, "8va / 8vb>None (remove the line)");
    assert!(s.heads().iter().zip(&was).all(|(a, b)| (a.1 - b.1).abs() < 0.1) && s.ottavas(0).is_empty());
}

fn lyrics_typed() {
    let s = edit(scale());
    let h = s.heads();
    s.pick(0);
    s.keys(&[12]);                                            // (Ctrl+L)
    s.typed("Hel-lo world");
    s.keys(&[ESC]);
    assert_eq!((s.track_data(0, "lyrics").as_str(), s.last_undo().as_str()), ("0\t-\tHel\n1\t\tlo\n2\t\tworld\n", "lyrics"));
    let ops = s.score_ops();
    let w = ["Hel", "lo", "world"].map(|t| ops.iter().find(|o| o.text(t)).unwrap_or_else(|| panic!("no {t}")));
    assert!(w.iter().all(|o| o.y > h[0].1 + 20.0) && (w[1].x - (h[1].0 - 12.0)).abs() < 20.0, "under the staff, under their notes");
    assert!(ops.iter().any(|o| o.is(Kind::Rect) && o.h <= 2.0 && (3.0..=12.0).contains(&o.w) && o.x > w[0].x && o.x < w[1].x && (o.y - w[1].y).abs() < 30.0), "the hyphen between");
}
}

// ---- rubato played on a keyboard ----

fn armed(s: &Session) -> [f64; 2] { ["I_RECARM", "I_RECMON"].map(|k| s.h.track_value(s.track(0), k).unwrap_or(0.0)) }
fn banner(s: &Session) -> Option<String> { s.texts().into_iter().map(|o| o.s).find(|t| t.starts_with("\u{25cf} Record rubato")) }
/// bars 1-2 selected, Tempo > Record rubato
fn record(s: &Session) {
    s.click(s.between(0, 1));
    s.click_with(s.between(4, 5), LMB | SHIFT);
    s.menu(s.between(1, 2), "Tempo (rit., accel., a tempo...)>Record rubato (play these bars on your keyboard)");
}
fn press(s: &Session, label: &str) { let o = s.texts().into_iter().find(|o| o.s == label).unwrap_or_else(|| panic!("no {label}")); s.click((o.x + 4.0, o.y + 6.0)) }
fn clock(s: &Session) -> f64 { s.h.now().unwrap() }
fn play(s: &Session, pitches: &[i32], gaps: &[f64]) {
    let mut t = clock(s) + 0.4;
    for (p, g) in pitches.iter().zip(gaps) {
        while clock(s) < t { s.frame(); }
        s.h.played_ago(&[0x90, *p as u8, 90], clock(s) - t);
        t += g;
    }
}
fn wait(s: &Session, t: f64) { s.idle((t / 0.03) as usize) }
fn rubato() -> Session { let s = Session::new(scale()); s.idle(1); s }

#[test]
fn rubato_recorded() {
    let _one = alone();
    let s = rubato();
    record(&s);
    let texts: Vec<String> = s.texts().into_iter().map(|o| o.s).collect();
    assert!(banner(&s).is_some() && ["Retry", "Done (Enter)", "Cancel (Esc)"].iter().all(|b| texts.iter().any(|t| t == b)));
    assert_eq!(armed(&s), [1.0, 1.0], "its track heard");
    let gaps: Vec<f64> = (0..8).map(|b| 60.0 / (120.0 - 5.0 * b as f64)).collect();
    play(&s, &SCALE, &gaps);
    s.idle(3);
    assert!(banner(&s).is_some_and(|b| b.contains("8 notes, at bar 2")), "{:?}", banner(&s));
    wait(&s, 2.5);
    assert!((s.qpm(0.5) - 120.0).abs() < 9.6 && (s.qpm(7.5) - 85.0).abs() < 6.8 && near(s.qpm(8.5), 120.0), "done by itself: the bars follow it: {} {}", s.qpm(0.5), s.qpm(7.5));
    assert!(banner(&s).is_none() && armed(&s) == [0.0, 0.0], "its track as before");
    let result = || s.texts().into_iter().map(|o| o.s).find(|t| t.starts_with("Rubato from your playing"));
    assert!(result().is_some_and(|t| t.starts_with("Rubato from your playing: 8 of 8 notes placed.")));
    press(&s, "Retry");
    assert!(near(s.qpm(0.5), 120.0) && near(s.qpm(7.5), 120.0) && banner(&s).is_some(), "Retry: the tempo it replaced, listening again");
    play(&s, &SCALE, &[1.0; 8]);
    wait(&s, 2.5);
    assert!((s.qpm(1.5) - 60.0).abs() < 3.0 && (s.qpm(6.5) - 60.0).abs() < 3.0);
    press(&s, "Keep");
    assert!(result().is_none() && (s.qpm(3.5) - 60.0).abs() < 3.0);
}

#[test]
fn rubato_begun_again_or_left() {
    let _one = alone();
    let s = rubato();
    s.h.track_value_set(s.track(0), "I_RECARM", 1.0);          // (armed before: not left so, it would sound twice)
    record(&s);
    play(&s, &SCALE[..2], &[0.5; 2]);
    press(&s, "Retry");
    assert!(banner(&s).is_some_and(|b| b.contains("play the selected bars")));
    play(&s, &SCALE, &[0.5; 8]);
    wait(&s, 2.5);
    assert!((s.qpm(1.5) - 120.0).abs() < 4.0 && armed(&s)[0] == 0.0, "the second go alone: {}", s.qpm(1.5));
    drop(s);
    let s = rubato();
    record(&s);
    play(&s, &SCALE[..3], &[0.6; 3]);
    s.keys(&[ESC]);
    assert!(near(s.qpm(1.5), 120.0) && banner(&s).is_none() && armed(&s)[0] == 0.0, "Esc: nothing changed");
    drop(s);
    let s = rubato();
    record(&s);
    play(&s, &SCALE[..4], &[0.5, 0.7, 0.9, 1.1]);
    s.keys(&[ENTER]);
    assert!(s.qpm(0.5) > s.qpm(2.5) && banner(&s).is_none(), "Enter: what was played");
    drop(s);
    // (a note heard just before: its end doesn't put the track back meanwhile)
    let s = rubato();
    s.pick(2);
    record(&s);
    wait(&s, 1.2);
    assert_eq!(armed(&s), [1.0, 1.0]);
    s.keys(&[ESC]);
    assert_eq!(armed(&s), [0.0, 0.0]);
}
