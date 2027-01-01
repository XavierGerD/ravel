//! Notes heard as they're clicked and written, their track armed meanwhile; values given to notes; what an undo step keeps.
use crate::common;
use common::draw::glyph;
use common::edit::*;
use common::*;

/// what was sent to the tracks' instruments since last asked: when, the track (from 0), the message
fn sent(s: &Session) -> Vec<(f64, usize, Vec<u8>)> {
    let ids: Vec<usize> = (0..s.h.track_count().unwrap() as usize).map(|t| s.track(t).0 as usize).collect();
    s.h.pull(0.0).into_iter().map(|o| (o.at, ids.iter().position(|&i| i == o.track).unwrap(), o.msg)).collect()
}
fn ons(v: &[(f64, usize, Vec<u8>)]) -> Vec<u8> { v.iter().filter(|m| m.2[0] == 0x90).map(|m| m.2[1]).collect() }
fn rec(s: &Session, t: usize) -> [i64; 3] { ["I_RECARM", "I_RECMON", "I_RECINPUT"].map(|k| s.h.track_value(s.track(t), k).unwrap_or(0.0) as i64) }
/// armed, monitored, hearing every MIDI input
const HEARD: [i64; 3] = [1, 1, 4096 + 63 * 32];
const REST: [i64; 3] = [0; 3];
fn wait(s: &Session, t: f64) { s.idle((t / 0.03) as usize) }
fn undo(s: &Session) { s.keys(&[26]) }
fn one(s: &Session) -> (i64, i64) { let w = s.written(0)[0]; (w.0, w.1 - w.0) }

both! {
fn a_note_clicked_is_heard() {
    let s = edit(scale());
    s.pick(2);
    let v = sent(&s);
    let mut ccs: Vec<u8> = v.iter().filter(|m| m.2[0] == 0xB0).map(|m| m.2[1]).collect();
    ccs.sort();
    assert_eq!((ons(&v), ccs), (vec![76], vec![11, 15, 16, 18, 19, 20, 24, 25, 102]), "its states, then the note");
    assert!(v.iter().position(|m| m.2[0] == 0x90) > v.iter().rposition(|m| m.2[0] == 0xB0));
    assert_eq!(rec(&s, 0), HEARD);
    let on = v.iter().find(|m| m.2[0] == 0x90).unwrap().0;
    wait(&s, 0.9);
    let end = sent(&s).into_iter().find(|m| m.2[0] == 0x80).expect("its end");
    assert!(end.2[1] == 76 && (end.0 - on - 0.5).abs() < 0.07, "for its value: {}", end.0 - on);
    assert_eq!(rec(&s, 0), REST, "the track as it was");
}

fn notes_written_are_heard() {
    let s = edit(scale());
    s.pick(4);
    s.typed_with("5", ALT);
    s.typed("nc");
    let seq: Vec<(u8, u8)> = sent(&s).iter().filter(|m| [0x80, 0x90].contains(&m.2[0])).map(|m| (m.2[0], m.2[1])).collect();
    assert_eq!(seq[..3], [(0x90, 79), (0x80, 79), (0x90, 84)], "the clicked one stopped for it");
    drop(s);
    let s = edit(scale());
    s.pick(0);
    wait(&s, 0.9);
    sent(&s);
    s.typed("3");
    let mut v = ons(&sent(&s));
    v.sort();
    assert_eq!(v, [72, 76], "an interval: the chord");
    drop(s);
    let s = edit(scale());
    s.pick(0);
    wait(&s, 0.9);
    for cap in [0, SHIFT, CTRL] { s.keys_with(&[UP], cap) }
    assert_eq!(ons(&sent(&s)), [72, 74, 75, 87], "transposed: each new pitch");
}

fn not_heard_while_playing() {
    let s = edit(scale());
    s.h.play();
    s.idle(2);
    s.h.stop();
    s.h.play();
    sent(&s);
    s.pick(2);
    assert!(!sent(&s).iter().any(|m| m.2[0] == 0x90 && m.2[1] == 76) && rec(&s, 0) == REST);
}

// (an edit while a note sounds: its undo step hasn't the track armed in it)
fn undone_after_a_note_was_heard() {
    let s = edit(scale());
    s.pick(4);
    s.typed_with("5", ALT);
    s.typed("ncd");
    assert_eq!(rec(&s, 0), HEARD);
    assert_eq!(s.h.undo_flags() & 1, 0, "nothing of the tracks' settings kept: {}", s.h.undo_flags());
    assert_ne!(s.pitches(0), SCALE);
    wait(&s, 1.2);
    assert_eq!(rec(&s, 0), REST);
    undo(&s);
    undo(&s);
    assert_eq!(s.pitches(0), SCALE);
    wait(&s, 1.2);
    assert_eq!(rec(&s, 0), REST);
    s.keys(&[25]);
    wait(&s, 1.2);
    assert_eq!(rec(&s, 0), REST, "nor redone");
    drop(s);
    let s = edit(scale());
    s.pick(2);
    s.keys(&[UP, UP]);
    wait(&s, 1.2);
    undo(&s);
    assert_eq!((s.pitches(0)[2], rec(&s, 0)), (77, REST));
}

fn two_tracks_heard() {
    let s = edit(project(vec![track("Flute", vec![item(0.0, 8.0, &quarters(0, &SCALE))]), track("Oboe", vec![item(0.0, 8.0, &quarters(0, &[65, 67, 69, 70, 72, 74, 76, 77]))])]));
    for (t, p) in [(0, 72), (1, 67)] { let h = s.hit(t * Q, p); s.click(s.hit_center(&h)) }
    assert_eq!([rec(&s, 0), rec(&s, 1)], [HEARD; 2]);
    s.keys(&[UP, UP]);
    wait(&s, 1.2);
    assert_eq!([rec(&s, 0), rec(&s, 1)], [REST; 2]);
    undo(&s);
    assert_eq!([rec(&s, 0), rec(&s, 1)], [REST; 2]);
}

fn a_track_armed_already() {
    let s = edit(scale());
    for (k, v) in [("I_RECARM", 1.0), ("I_RECMON", 2.0), ("I_RECINPUT", 5.0)] { s.h.track_value_set(s.track(0), k, v); }
    s.pick(2);
    s.keys(&[UP, UP]);
    wait(&s, 1.2);
    undo(&s);
    assert_eq!(rec(&s, 0), [1, 2, 5], "its own settings kept");
    drop(s);
    // disarmed while a note sounds: armed again for the next one
    let s = edit(scale());
    s.pick(2);
    s.h.track_value_set(s.track(0), "I_RECARM", 0.0);
    sent(&s);
    s.pick(5);
    s.idle(3);
    assert_eq!(sent(&s).iter().filter(|m| m.2[0] == 0x90).map(|m| (m.1, m.2[1])).collect::<Vec<_>>(), [(0, 81)], "it reaches it");
}

fn closed_while_a_note_sounds() {
    let s = edit(scale());
    s.pick(2);
    let t = s.track(0);
    let h = s.close();
    assert!(h.pull(0.0).iter().any(|o| o.msg[0] == 0x80 && o.msg[1] == 76), "stopped");
    assert_eq!(h.track_value(t, "I_RECARM").unwrap_or(0.0), 0.0);
}

// ---- values ----

fn a_longer_value_at_a_clip_s_end() {
    let s = edit({ let mut p = scale(); p.tracks[0].items[0].len = 4.0; p });
    let i = || s.h.items(s.track(0)).unwrap()[0].clone();
    s.h.item_set(i().id, "B_LOOPSRC", 1.0);
    s.idle(3);
    s.pick(7);
    s.typed_with("6", ALT);
    let last = || { let w = *s.written(0).last().unwrap(); (w.0, w.1 - w.0) };
    assert_eq!((last(), s.played(0)[7]), ((6720, 1920), (6720, 8640, 84)));
    assert!(near(i().len, 6.0) && i().loop_src == 0.0, "the clip longer, to its bar's end, not looped: {} {}", i().len, i().loop_src);
    s.typed(".");
    assert_eq!(last(), (6720, 2880));
    drop(s);
    let s = edit(project(vec![track("Flute", vec![item(0.0, 2.0, &quarters(0, &SCALE[..4])), item(2.0, 2.0, &quarters(0, &SCALE[4..]))])]));
    s.pick(3);
    s.typed_with("6", ALT);
    assert!(s.texts().iter().any(|o| o.s.contains("runs into the next item")), "into the next clip: not, and said");
    let v = s.h.items(s.track(0)).unwrap();
    assert!(near(v[0].len, 2.0) && near(v[1].pos, 2.0));
}

fn a_longer_value_takes_over() {
    let s = edit(scale());
    let first = || s.written(0)[..4].iter().map(|n| (n.0, n.1 - n.0)).collect::<Vec<_>>();
    s.pick(0);
    s.typed(".");
    assert_eq!(first(), [(0, 1440), (1440, 480), (1920, 960), (2880, 960)], "dotted: the next one's first half");
    assert_eq!(s.played(0)[..3], [(0, 1440, 72), (1440, 1920, 74), (1920, 2880, 76)]);
    s.typed_with("6", ALT);
    assert_eq!(first(), [(0, 1920), (1920, 960), (2880, 960), (3840, 960)], "a half: all of it");
}

fn dots() {
    let s = edit(flute(8.0, &[n(0, Q, 72), n(Q, 3 * Q, 74), n(4 * Q, 5 * Q, 76)]));
    s.pick(0);
    s.typed_with("5", ALT);
    s.pick(1);
    let len = || { s.typed("."); let w = s.written(0)[1]; w.1 - w.0 };
    assert_eq!([len(), len(), len()], [2880, 3360, 1920], "a half: dotted, double-dotted, plain");
    drop(s);
    let s = edit(scale());
    s.pick(0);
    s.palette(1, 7, 1);
    assert_eq!((one(&s), s.glyphs_of(glyph::DOT).len()), ((0, 1680), 2), "two dots drawn");
    s.palette(1, 5, 1);
    assert_eq!(one(&s), (0, 1440), "the single dot's button: one");
    s.palette(1, 5, 1);
    assert_eq!(one(&s), (0, 960), "pressed again: none");
}

fn the_next_note_s_value() {
    let s = edit(scale());
    let next = || { s.idle(2); let st = s.st(); ["dur", "dots", "tuplet"].map(|k| st[k].as_f64().unwrap_or(0.0) as i64) };
    s.palette(1, 2, 1);
    s.palette(1, 5, 1);
    s.palette(1, 5, 2);
    assert_eq!(next(), [960, 1, 3]);
    s.keys(&[ESC]);
    assert_eq!(next(), [960, 0, 0], "Esc: plain again");
    s.typed(".");
    s.palette(1, 5, 2);
    assert_eq!(next(), [960, 1, 3], "not in note input");
    s.keys(&[ESC]);
    assert_eq!(next(), [960, 0, 0]);
    s.palette(1, 2, 1);
    s.palette(1, 7, 1);
    assert_eq!(next(), [960, 2, 0]);
}

fn what_an_undo_step_keeps() {
    // (the items: 4; the tracks' settings and data too: 1; never the effects': 2, nor everything: -1)
    let s = edit(scale());
    let after = |f: &dyn Fn()| { f(); s.h.undo_flags() };
    s.pick(0);
    assert_eq!(after(&|| s.typed_with("6", ALT)), 4, "a value");
    for f in [after(&|| s.keys(&[UP])), after(&|| s.typed("s"))] { assert!(f != -1 && f & 2 == 0, "{f}") }
    assert_eq!(after(&|| { s.act("tempo", json!({ "m": 1, "typed": ["q", "90"] })); s.idle(2) }) & 7, 5, "a tempo");
    assert_eq!(after(&|| s.note_menu(3, "Clef from here>Bass")) & 7, 5, "a clef");
}
}

#[test]
fn slow_edits_logged() {
    let _one = alone();
    let big = || project((1..=8).map(|t| track(&format!("Track {t}"), vec![item(0.0, 200.0, &(0..384i64).map(|i| n(i * Q / 2, (i + 1) * Q / 2, 60 + ((t * 3 + i) % 20) as i32)).collect::<Vec<_>>())])).collect());
    let s = Session::new(big());
    s.pick(2);
    s.typed_with("6", ALT);
    assert_eq!(s.win(|w| w.console.clone()), "", "off: nothing");
    // (a click: coloured where it's drawn)
    s.pick(5);
    let (lit, at) = (s.heads_lit(), s.heads()[5]);
    assert!(lit.len() == 1 && (lit[0].0 - at.0).abs() < 8.0);
    s.keys(&[ESC]);
    assert!(s.heads_lit().is_empty());
    drop(s);
    let s = Session::new(big().setting("perf_log", "1"));
    let op = std::ffi::CString::new(json!({ "op": "log", "on": true, "least": 0, "id": s.id }).to_string()).unwrap();
    assert!(!unsafe { score_ffi::app::ScoreCore_App(op.as_ptr()) }.is_null());
    s.pick(2);
    s.typed_with("3", ALT);
    s.idle(35);
    let log = s.win(|w| w.console.clone());
    assert!(log.lines().any(|l| l.contains("an action took") && ["edit: value", "core: rebuild", "core: layout"].iter().all(|p| l.contains(p))), "an edit and its parts: {log}");
}

#[test]
fn the_project_saved() {
    let _one = alone();
    let s = Session::new(scale());
    s.pick_to(0, 2);
    s.win(|w| w.commands.clear());
    s.keys_with(&[19], CTRL);
    assert_eq!((s.win(|w| w.commands.clone()), s.lane(0, 19)), (vec![40026], vec![]), "Ctrl+S: saved, no slur");
}
