//! What's done to whole takes and tracks, by the core (take_acts.rs): an earlier project's second voice put on MIDI
//! channel 2 once read; Push and Pull from the ribbon, a staff's menu and a note's; a bar put in after the edit cursor's
//! bar; a MIDI profile picked (its staccato's CC gone and back); a keyboard's track split from its staff's menu.
//! (A bar put in after the bar selected: host_extras.rs; the hands' split itself: edit_hands.rs.)
use crate::common;
use common::draw::Op;
use common::edit::{events, raw_of};
use common::*;

fn session() -> Session {
    let fl = [(0, 960, 72), (960, 1920, 74), (1920, 3840, 76), (3840, 7680, 77)].map(|(a, b, p)| n(a, b, p).vel(90));
    let flute = track("Flute", vec![item(0.0, 8.0, &fl).ccs(&[cc(0, 11, 80)])]).data("midi_profile", "Sample");
    let piano = track("Piano", vec![item(0.0, 8.0, &[(0, 1920, 72), (0, 1920, 48), (3840, 5760, 50)].map(|(a, b, p)| n(a, b, p).vel(90))).data("voice", "3840:50")]);
    let s = Session::new(project(vec![flute, piano]).setting("notation_lanes", "1").setting("link", "off").data("score_key", "0,0"));
    s.idle(3);
    s
}
fn pick(s: &Session, t: usize, at: &[usize]) {
    s.no_bars();
    for k in 0..2 { s.piano_roll(k, |v| for (i, n) in v.iter_mut().enumerate() { n.sel = k == t && at.contains(&i) }) }
}
/// what's done: what was said, the undo steps it made
fn done(s: &Session, f: impl FnOnce()) -> (String, Vec<String>) {
    let n = s.undo().len();
    call!(ScoreCore_EditorSay, json!({ "id": s.id, "op": "clear_notice" }));
    f();
    s.idle(2);
    (s.notice().unwrap_or_default(), s.undo()[n..].to_vec())
}
fn ribbon(s: &Session, act: &str) -> (String, Vec<String>) { done(s, || { s.act(act, json!({ "say": true })); }) }
fn staff_menu(s: &Session, staff: usize, pick: &str) -> (String, Vec<String>) {
    done(s, || { s.win(|w| w.menu = pick.into()); s.act("staff_menu", json!({ "staff": staff })); s.win(|w| w.menu = Pick::None) })
}
/// each note of a track as it plays: start, end, pitch, velocity, muted, channel
fn plays(s: &Session, t: usize) -> Vec<(i64, i64, u8, u8, bool, u8)> {
    let evs = events(&s.h.midi_raw(s.clips(t)[0]).unwrap());
    let mut out = vec![];
    for (i, (at, flag, m)) in evs.iter().enumerate() {
        if m.len() < 3 || m[0] & 0xF0 != 0x90 || m[2] == 0 { continue }
        let end = evs[i + 1..].iter().find(|(_, _, o)| o.len() >= 3 && (o[0] & 0xF0 == 0x80 || (o[0] & 0xF0 == 0x90 && o[2] == 0)) && o[1] == m[1] && o[0] & 15 == m[0] & 15).map(|e| e.0).unwrap();
        out.push((*at, end, m[1], m[2], flag & 2 != 0, m[0] & 15));
    }
    out
}
/// the MIDI changed by hand: its events, in order, each note's on and off
fn by_hand(s: &Session, t: usize, f: impl FnOnce(&mut Vec<(i64, u8, Vec<u8>)>)) {
    let c = s.clips(t)[0];
    let mut evs = events(&s.h.midi_raw(c).unwrap());
    f(&mut evs);
    evs.sort_by_key(|e| e.0);
    s.h.set_midi_raw(c, &raw_of(&evs));
    call!(ScoreCore_EditorFrame, json!({ "id": s.id, "op": "edited" }));
    s.idle(3);
}
fn on(evs: &[(i64, u8, Vec<u8>)], p: u8, nth: usize) -> usize { evs.iter().enumerate().filter(|(_, e)| e.2.len() >= 3 && e.2[0] & 0xF0 == 0x90 && e.2[2] > 0 && e.2[1] == p).nth(nth).unwrap().0 }
fn off(evs: &[(i64, u8, Vec<u8>)], p: u8, from: usize) -> usize { from + 1 + evs[from + 1..].iter().position(|e| e.2.len() >= 3 && e.2[1] == p && (e.2[0] & 0xF0 == 0x80 || e.2[2] == 0)).unwrap() }
fn strs(v: &[&str]) -> Vec<String> { v.iter().map(|s| s.to_string()).collect() }

#[test]
fn an_earlier_projects_second_voice() {
    let _one = alone();
    let s = session();
    let steps = s.undo();
    assert_eq!(steps.iter().filter(|u| *u == "voice 2 on MIDI channel 2").count(), 1, "one step: {steps:?}");
    assert_eq!((plays(&s, 1).last().unwrap().5, s.clip_data(1, 0, "voice")), (1, String::new()), "on MIDI channel 2 once it's read, the list gone");
}

#[test]
fn push_and_pull() {
    let _one = alone();
    let s = session();
    pick(&s, 0, &[]);
    assert_eq!((ribbon(&s, "push"), ribbon(&s, "pull")), (("Push to MIDI: select notes or bars first.".into(), vec![]), ("Pull from MIDI: select notes or bars first.".into(), vec![])),
               "nothing selected: said, nothing done");

    pick(&s, 0, &[0, 1, 2]);
    let written = plays(&s, 0);
    by_hand(&s, 0, |e| {
        let a = on(e, 72, 0); let z = off(e, 72, a); e[z].0 = 700;
        let b = on(e, 74, 0); e[b].2[2] = 40;
        let c = on(e, 76, 0); let d = off(e, 76, c); e[c].1 |= 2; e[d].1 |= 2;
        if let Some(k) = e.iter().position(|x| x.2.len() >= 3 && x.2[0] & 0xF0 == 0xB0 && x.2[1] == 11) { e[k].2[2] = 33 }
    });
    assert_ne!(plays(&s, 0), written);
    let (said, steps) = ribbon(&s, "push");
    assert!(said.starts_with("Push to MIDI: 3 note(s)") && said.ends_with(" played as written again.") && steps == ["push to MIDI"], "{said} {steps:?}");
    assert_eq!(plays(&s, 0), written, "the selected notes as written again: length, velocity, unmuted");
    assert_eq!(ribbon(&s, "push").0, "Push to MIDI: the selected notes already play as written.", "again: they already are");

    pick(&s, 0, &[1]);
    by_hand(&s, 0, |e| { let a = on(e, 72, 0); let z = off(e, 72, a); e[z].0 = 700; let b = on(e, 74, 0); e[b].2[2] = 40 });
    assert_eq!(ribbon(&s, "pull"), ("Pull from MIDI: 1 selected note(s) have the MIDI's lengths, timing and velocities now.".into(), strs(&["pull from MIDI"])), "Pull on one note");
    assert_eq!(staff_menu(&s, 1, "Push to MIDI (this instrument, as written)"), (String::new(), strs(&["push to MIDI"])), "then Push from its staff's menu on all of them");
    assert_eq!(plays(&s, 0)[..2].iter().map(|n| (n.1, n.3)).collect::<Vec<_>>(), [(960, 90), (1920, 40)], "the note pulled keeps the MIDI's, the other as written");

    pick(&s, 1, &[0]);
    by_hand(&s, 0, |e| { let a = on(e, 72, 0); e[a].2[2] = 11 });
    by_hand(&s, 1, |e| { let a = on(e, 72, 0); e[a].2[2] = 12 });
    assert_eq!(staff_menu(&s, 1, "Pull from MIDI (this instrument, as it plays)"), (String::new(), strs(&["pull from MIDI"])), "Pull from a staff's menu: that staff's, whatever is selected");
    let h = s.find(json!({ "staff": 2, "tick": 0 }))[0].clone();
    let got = done(&s, || s.menu(s.hit_center(&h), "Playback>Push to MIDI (the selected notes as written)"));
    assert_eq!((got, plays(&s, 0)[0].3, plays(&s, 1)[0].3), ((String::new(), strs(&["push to MIDI"])), 11, 90), "Push from the note menu: the note's, nothing said");
}

#[test]
fn a_bar_put_in_after_the_edit_cursors() {
    let _one = alone();
    let s = session();
    pick(&s, 0, &[]);
    s.h.set_edit_cursor(2.5, false, false);
    s.idle(1);
    let got = done(&s, || { s.act("insert_bar", json!({})); });
    let items = s.h.items(s.track(0)).unwrap().iter().map(|i| (i.pos, i.len)).collect::<Vec<_>>();
    assert_eq!((got.1, items, s.st()["sel_bars"].is_null()), (strs(&["insert bar"]), vec![(0.0, 4.0), (6.0, 4.0)], true), "none selected: a bar's space after the edit cursor's bar (4 s to 6 s)");
}

// ---- a MIDI profile picked in the setup ----

fn modal(s: &Session) -> Vec<Op> {
    let t = s.texts();
    let from = t.iter().position(|o| o.s == "Instrument Setup" || o.s.starts_with("MIDI Setup")).unwrap_or(t.len());
    t[from..].to_vec()
}
fn press(s: &Session, o: &Op) { s.click((o.x + 4.0, o.y + 4.0)) }

#[test]
fn a_midi_profile_picked() {
    let _one = alone();
    let s = session();
    s.h.setting_set("ScoreEditor", "link", "");
    s.idle(2);
    pick(&s, 0, &[1]);
    s.act("artic", json!({ "name": "staccato", "states": [[15, 3]] }));
    s.idle(2);
    let end = plays(&s, 0)[1].1;
    assert!(!s.ccs_of(0, 15).is_empty(), "the staccato's CC");
    let (_, none) = picked(&s, "None");
    assert!(none.iter().any(|u| u == "MIDI profile") && s.ccs_of(0, 15).is_empty(), "None: the staccato's CC gone from the MIDI once the setup closes, one step: {none:?}");
    let (_, back) = picked(&s, "Sample (built in)");
    assert!(back.iter().any(|u| u == "MIDI profile") && !s.ccs_of(0, 15).is_empty(), "Sample: back, a step: {back:?}");
    assert_eq!((end, plays(&s, 0)[1].1), (1440, 1440), "the note as long all along");
}
/// the flute's MIDI setup opened, a profile picked, the setup closed and its rewrite okayed
fn picked(s: &Session, pick: &str) -> (String, Vec<String>) {
    done(s, || {
        s.tab_menu("score", "Instrument setup");
        s.idle(2);
        let m = modal(s);
        let name = m.iter().find(|o| o.s == "Flute").expect("the flute's row").clone();
        let mut cells: Vec<Op> = m.into_iter().filter(|o| o.y == name.y && o.x > name.x).collect();
        cells.sort_by(|a, b| a.x.total_cmp(&b.x));
        press(s, cells.last().unwrap());
        s.win(|w| w.menu = pick.into());
        press(s, &modal(s).into_iter().find(|o| o.s.ends_with(" \u{25BC}")).expect("the profile's button"));
        s.win(|w| w.menu = Pick::None);
        s.keys(&[ESC, ESC]);
        assert!(s.said().is_some_and(|t| t.starts_with("Ravel is about to rewrite the MIDI of 1 instrument (Flute)")), "closed: asked first");
        s.keys(&[ENTER]);
        s.idle(2);
    })
}

#[test]
fn a_keyboards_track_split() {
    let _one = alone();
    let s = session();
    let mut before: Vec<_> = plays(&s, 1).iter().map(|n| (n.0, n.1, n.2)).collect();
    before.sort();
    let got = staff_menu(&s, 2, "Split into R.H. and L.H. tracks (in a folder)");
    assert_eq!((got.1, s.h.undo_flags()), (strs(&["split into R.H. and L.H."]), -1), "one step that keeps the whole project");
    let names: Vec<String> = (0..4).map(|t| s.h.track_name(s.track(t)).unwrap_or_default()).collect();
    assert_eq!(names, ["Flute", "Piano", "R.H.", "L.H."], "a folder of two hands' tracks");
    let hand = |t: usize| { let mut v: Vec<_> = plays(&s, t).iter().map(|n| (n.0, n.1, n.2)).collect(); v.sort(); v };
    let (rh, lh) = (hand(2), hand(3));
    let mut all = [rh.clone(), lh.clone()].concat();
    all.sort();
    assert!(all == before && rh.iter().all(|n| n.2 >= 60) && lh.iter().all(|n| n.2 < 60), "each note in its own: {rh:?} {lh:?}");
}
