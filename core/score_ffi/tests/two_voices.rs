//! Two voices on a staff, each its own channel, each with its own lanes: pushed to the MIDI, copied, entered and heard by
//! its own voice; an articulation put on both voices' notes at once, each in its own lanes; a dynamic's velocities
//! reaching its own voice's notes; a note moved onto another of its pitch, both
//! kept (one voice's two channels, two heads on a stem); a rest of voice 2 deleted, voice 2 out of its bar.
use crate::common;
use common::*;

/// a flute's notes on the Sample profile, its lanes kept in the MIDI as they're played (the notation lanes off)
fn session(notes: &[N]) -> Session {
    let s = Session::new(project(vec![track("Flute", vec![item(0.0, 16.0, notes)]).data("midi_profile", "Sample")]).setting("notation_lanes", "0"));
    s.idle(3);
    s
}
/// voice 1's four quarters (channel 1), voice 2's under them (channel 2)
fn v1() -> Vec<N> { (0..4).map(|i| n(i * Q, (i + 1) * Q, 76 + (i % 3) as i32).vel(100)).collect() }
fn v2() -> Vec<N> { (0..4).map(|i| n(i * Q, (i + 1) * Q, 60 + (i % 3) as i32).vel(90).chan(1)).collect() }
/// these notes (tick, pitch) selected, the others not
fn pick(s: &Session, which: &[(i64, i32)]) {
    let v: Vec<N> = s.notes().into_iter().map(|x| N { sel: which.contains(&(x.s, x.p)), ..x }).collect();
    s.set_notes(0, 0, &v);
    call!(ScoreCore_EditorFrame, json!({ "id": s.id, "op": "edited" }));
    s.idle(3);
}
/// an act's undo steps
fn act(s: &Session, name: &str, facts: Value) -> Vec<String> { let n = s.undo().len(); s.act(name, facts); s.idle(3); s.undo()[n..].to_vec() }
fn staccato(s: &Session) { act(s, "artic", json!({ "name": "staccato", "states": [[15, 3]] })); }
/// a lane on a channel (from 0): (tick, value)s
fn lane(s: &Session, cc: i32, chan: i32) -> Vec<(i64, i32)> { let mut v: Vec<_> = s.ccs_of(0, cc).into_iter().filter(|c| c.chan == chan).map(|c| (c.t, c.v)).collect(); v.sort(); v }
/// the notes at a tick: (pitch, length)
fn at(s: &Session, t: i64) -> Vec<(i32, i64)> { let mut v: Vec<_> = s.notes().iter().filter(|x| x.s == t).map(|x| (x.p, x.e - x.s)).collect(); v.sort(); v }

#[test]
fn pushed_copied_by_each_note_s_voice() {
    let _one = alone();
    let s = session(&[v1(), v2()].concat());
    pick(&s, &[(Q, 61)]);
    staccato(&s);
    assert_eq!(at(&s, Q), [(61, 480), (77, 960)], "a staccato on voice 2's note alone: it short, voice 1's not");
    // (229: pushed, notes of both voices selected: each as its own voice has it)
    let v: Vec<N> = s.notes().into_iter().map(|x| if x.s == Q { N { e: 1700, ..x } } else { x }).collect();
    s.set_notes(0, 0, &v);
    s.h.setting_set("ScoreEditor", "link", "push");
    pick(&s, &[(Q, 61), (Q, 77)]);
    act(&s, "push", json!({ "say": true }));
    assert_eq!(at(&s, Q), [(61, 480), (77, 960)], "229");
    s.h.setting_set("ScoreEditor", "link", "");
    // (227: a bar copied with both voices' lanes; 228: a second voice's note copied alone, its text with it)
    pick(&s, &[(0, 60)]);
    act(&s, "custom", json!({ "text": "dolce", "effect": "none" }));
    s.select_bars((1, 0), (1, 0));
    s.idle(3);
    s.act("copy", json!({}));
    s.select_bars((1, 2), (1, 2));
    s.idle(3);
    act(&s, "paste", json!({}));
    let to = 2 * 4 * Q;
    assert!(lane(&s, 15, 1).contains(&(to + 959, 3)) && !lane(&s, 15, 0).contains(&(to + 959, 3)) && at(&s, to + Q) == [(61, 480), (77, 960)],
            "227: the bar pasted has voice 2's staccato, on it alone: {:?} {:?}", lane(&s, 15, 0), lane(&s, 15, 1));
    s.no_bars();
    pick(&s, &[(0, 60)]);
    s.act("copy", json!({}));
    pick(&s, &[(to + 3 * Q, 60)]);
    act(&s, "paste", json!({}));
    assert_eq!(s.clip_data(0, 0, "custom_marks").matches("dolce").count(), 3, "228: {}", s.clip_data(0, 0, "custom_marks"));
}

#[test]
fn an_articulation_on_both_voices_at_once() {
    let _one = alone();
    // (the notes of both voices selected: each voice's lane, notes and dots, as if put on each alone; the notation
    // lanes off, then on)
    for lanes in ["0", "1"] {
        let s = Session::new(project(vec![track("Flute", vec![item(0.0, 16.0, &[v1(), v2()].concat())]).data("midi_profile", "Sample")]).setting("notation_lanes", lanes));
        s.idle(3);
        pick(&s, &[(Q, 61), (Q, 77), (2 * Q, 62), (2 * Q, 78)]);
        staccato(&s);
        assert_eq!((at(&s, Q), at(&s, 2 * Q)), (vec![(61, 480), (77, 480)], vec![(62, 480), (78, 480)]), "lanes {lanes}: both voices' notes short");
        assert_eq!((lane(&s, 15, 0), lane(&s, 15, 1)), (vec![(Q - 1, 3), (3 * Q - 1, 0)], vec![(Q - 1, 3), (3 * Q - 1, 0)]), "lanes {lanes}: each voice's lane");
        s.idle(3);
        let mut dots: Vec<i64> = s.marks_of("artic").iter().filter(|m| m["name"] == "staccato").map(|m| num(&m["tick"]) as i64).collect();
        dots.sort();
        assert_eq!(dots, [Q, Q, 2 * Q, 2 * Q], "lanes {lanes}: a dot on each voice's notes");
        assert!(s.message().is_none_or(|t| !t.contains("failed")), "lanes {lanes}: {:?}", s.message());
    }
}

#[test]
fn a_note_entered_in_voice_2() {
    let _one = alone();
    // (225: between two staccato ones, it's plain; voice 1's lanes left alone)
    let s = session(&[vec![n(0, Q, 60).vel(90).chan(1), n(2 * Q, 3 * Q, 62).vel(90).chan(1)], v1()].concat());
    for keys in [&[(0, 60), (2 * Q, 62)][..], &[(Q, 77)]] { pick(&s, keys); staccato(&s); }
    pick(&s, &[]);
    let before = lane(&s, 15, 0);
    pick(&s, &[(0, 76)]);                                    // (a note of voice 1 selected: not whose lanes count)
    s.act("input", json!({}));
    s.set("voice", json!(2));
    s.set("caret", json!(Q));
    s.idle(2);
    act(&s, "letter", json!({ "letter": "D" }));
    let got: Vec<i64> = s.notes().iter().filter(|x| x.s == Q && x.chan == 1).map(|x| x.e - x.s).collect();
    let last = lane(&s, 15, 1).into_iter().filter(|c| c.0 <= Q).last().map(|c| c.1);
    assert!(got == [Q] && lane(&s, 15, 0) == before && last == Some(0), "plain in voice 2's lanes, voice 1's as they were: {got:?} {before:?} {:?} {:?}", lane(&s, 15, 0), lane(&s, 15, 1));
}

#[test]
fn each_voice_s_note_heard_as_its_own() {
    let _one = alone();
    // (221: voice 2's staccato note heard so, voice 1's at the same beat not)
    let s = session(&[v1(), v2()].concat());
    pick(&s, &[(Q, 61)]);
    staccato(&s);
    pick(&s, &[]);
    let mut got: std::collections::BTreeMap<u8, Vec<Option<u8>>> = Default::default();
    for h in s.find(json!({})) {
        s.h.pull(0.0);
        s.click(s.hit_center(&h));
        s.idle(3);
        let sent: Vec<Vec<u8>> = s.h.pull(0.0).into_iter().map(|o| o.msg).collect();
        for p in sent.iter().filter(|m| m[0] & 0xF0 == 0x90).map(|m| m[1]) {
            got.entry(p).or_default().push(sent.iter().find(|m| m[0] & 0xF0 == 0xB0 && m[1] == 15).map(|m| m[2]));
        }
        s.keys(&[ESC]);
    }
    assert!(got.get(&61).and_then(|v| v.first()) == Some(&Some(3)) && got.get(&77).is_some_and(|v| v.iter().all(|c| matches!(c, None | Some(0)))), "{got:?}");
}

#[test]
fn a_dynamic_s_velocities_by_voice() {
    let _one = alone();
    // (218: no profile, the notes' velocities: voice 2's dynamic reaches its own notes alone; voice 1's, voice 2's too, up
    // to its own first dynamic)
    let s = Session::new(project(vec![track("Flute", vec![item(0.0, 16.0, &[v1(), v2()].concat())])]).setting("notation_lanes", "0"));
    s.idle(3);
    let vels = |s: &Session| { let mut ns = s.notes(); ns.sort_by_key(|x| (x.s, x.p)); [0, 1].map(|c| ns.iter().filter(|x| x.chan == c).map(|x| x.vel).collect::<Vec<_>>()) };
    let put = |at: (i64, i32), name: &str| { pick(&s, &[at]); act(&s, "dynamic", json!({ "name": name })); vels(&s) };
    assert_eq!(put((2 * Q, 62), "ff"), [vec![100; 4], vec![90, 90, 112, 112]], "voice 2's: its notes alone");
    assert_eq!(put((0, 76), "p"), [vec![49; 4], vec![49, 49, 112, 112]], "voice 1's: voice 2's too, up to its own first dynamic");
    assert_eq!(put((2 * Q, 78), "f"), [vec![49, 49, 96, 96], vec![49, 49, 112, 112]]);
}

#[test]
fn a_note_moved_onto_another_of_its_pitch() {
    let _one = alone();
    // (114: both kept, the one moved on channel 15, selected; two noteheads side by side)
    let chans = |s: &Session| { let mut v: Vec<_> = s.notes().iter().map(|x| (x.s, x.p, x.chan, x.sel)).collect(); v.sort(); v };
    let drawn = |s: &Session| { let mut v: Vec<(f64, i64)> = s.find(json!({ "ids": true })).iter().filter(|h| h["ev"]["tick"] == 0).map(|h| (num(&h["x1"]), h["note"]["pitch"].as_i64().unwrap())).collect(); v.sort_by(|a, b| a.0.total_cmp(&b.0)); v };
    let s = session(&[n(0, Q, 72).vel(100), n(0, Q, 74).vel(80), n(Q, 2 * Q, 72).vel(100)]);
    pick(&s, &[(0, 72)]);
    act(&s, "transpose", json!({ "by": 2 }));
    assert_eq!(chans(&s), [(0, 74, 0, false), (0, 74, 14, true), (Q, 72, 0, false)]);
    let seen = drawn(&s);
    assert!(seen.len() == 2 && seen.iter().all(|h| h.1 == 74) && seen[1].0 - seen[0].0 > 0.8, "{seen:?}");
    act(&s, "transpose", json!({ "by": 2 }));
    assert_eq!(chans(&s), [(0, 74, 0, false), (0, 76, 0, true), (Q, 72, 0, false)], "moved on: back on the voice's channel");
    act(&s, "transpose", json!({ "by": -2 }));
    pick(&s, &[(0, 74)]);
    act(&s, "transpose", json!({ "by": -1 }));
    assert_eq!(chans(&s)[..2], [(0, 73, 0, true), (0, 73, 14, true)], "moved together: still two");
    s.idle(5);
    assert_eq!(drawn(&s).len(), 2, "read again: still two in the score");
    // (onto a held note: it isn't cut short)
    let s = session(&[n(0, 4 * Q, 72).vel(100), n(Q, 2 * Q, 74).vel(80)]);
    pick(&s, &[(Q, 74)]);
    act(&s, "transpose", json!({ "by": -2 }));
    let mut got: Vec<_> = s.notes().iter().map(|x| (x.s, x.e, x.p, x.chan)).collect();
    got.sort();
    assert_eq!(got, [(0, 4 * Q, 72, 0), (Q, 2 * Q, 72, 14)]);
    // (in voice 2: on channel 16, still voice 2)
    let s = session(&[n(0, Q, 72).vel(100).chan(1), n(0, Q, 74).vel(80).chan(1), n(0, Q, 79).vel(80)]);
    pick(&s, &[(0, 72)]);
    act(&s, "transpose", json!({ "by": 2 }));
    assert_eq!(chans(&s), [(0, 74, 1, false), (0, 74, 15, true), (0, 79, 0, false)]);
}

#[test]
fn a_rest_of_voice_2_deleted_takes_voice_2_out_of_its_bar() {
    let _one = alone();
    // (voice 2: a quarter in bar 1, and a note from its third beat sounding on into bar 2; a quarter on bar 2's third beat)
    let bar = 4 * Q;
    let s = session(&[v1(), vec![n(0, Q, 60).vel(90).chan(1), n(2 * Q, 5 * Q, 62).vel(90).chan(1), n(bar + 2 * Q, bar + 3 * Q, 64).vel(90).chan(1)]].concat());
    let rest2 = |s: &Session| s.marks_of("rest").into_iter().filter(|m| m["voice"] == 2).collect::<Vec<Value>>();
    let in_bar = |m: &Value, b: i64| m["tick"].as_i64().is_some_and(|t| t >= b * bar && t < (b + 1) * bar);
    let notes = |s: &Session, c: i32| { let mut v: Vec<_> = s.notes().iter().filter(|x| x.chan == c).map(|x| (x.s, x.e, x.p)).collect(); v.sort(); v };
    let voice1 = notes(&s, 0);
    // (bar 2's last rest, at the bar's end)
    let last = rest2(&s).into_iter().filter(|m| in_bar(m, 1)).last().expect("a rest of voice 2 in bar 2");
    assert_eq!(last["t2"].as_i64(), Some(2 * bar));
    s.select_mark(&last);
    s.idle(2);
    assert_eq!(act(&s, "delete_mark", json!({})), ["delete voice 2"]);
    assert_eq!(notes(&s, 0), voice1, "voice 1 as it was");
    assert_eq!(notes(&s, 1), [(0, Q, 60), (2 * Q, bar, 62)], "voice 2's note in bar 2 gone, the one sounding into it cut where the bar starts");
    assert!(rest2(&s).iter().all(|m| in_bar(m, 0)), "no rest of voice 2 left in bar 2: {:?}", rest2(&s));
    let first = rest2(&s).into_iter().next().expect("a rest of voice 2 in bar 1");
    s.select_mark(&first);
    s.idle(2);
    assert_eq!(act(&s, "delete_mark", json!({})), ["delete voice 2"]);
    assert_eq!((notes(&s, 0), notes(&s, 1), rest2(&s).len()), (voice1, vec![], 0), "no voice 2 left, voice 1 as it was");
}
