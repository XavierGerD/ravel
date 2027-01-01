//! Cue notes (score_core/src/cues.rs): the flute's line written small in the oboe's part over the bars before its
//! entrance, from the bar menu; labelled; not in the score, nor in the oboe's MIDI; kept with the track, so read again
//! when the project is opened again; their size set in Page setup; taken away, and undone; an instrument in two voices.
use crate::common;
use common::draw::glyph;
use common::*;

/// eight bars: the flute plays eighths in bars 2 and 3; the oboe rests until its whole note in bar 4 (and the flute's
/// other voice, these: channel 2)
fn eight(more: &[N]) -> Project {
    let mut fl: Vec<N> = (0..16).map(|k| n(3840 + k * 480, 3840 + (k + 1) * 480, 72 + (k % 5) as i32)).collect();
    fl.extend_from_slice(more);
    project(vec![track("Flute", vec![item(0.0, 16.0, &fl)]), track("Oboe", vec![item(0.0, 16.0, &[n(11520, 15360, 69)])])])
}
fn session(p: Project) -> Session { let s = Session::new(p); s.idle(3); s }
fn act(s: &Session, name: &str, facts: Value) -> Vec<String> { let n = s.undo().len(); s.act(name, facts); s.idle(2); s.undo()[n..].to_vec() }
/// a frame's noteheads (their sizes, left to right, with their glyphs) and its texts
fn drawn(s: &Session) -> (Vec<(f64, String)>, Vec<String>) {
    s.idle(1);
    let ops = s.ops();
    let mut heads: Vec<_> = ops.iter().filter(|o| o.is_head()).collect();
    heads.sort_by(|a, b| a.x.total_cmp(&b.x));
    let texts = ops.iter().filter(|o| o.is(draw::Kind::Text) && !o.over && o.face != "Leland").map(|o| o.s.clone()).collect();
    (heads.iter().map(|o| ((o.size * 10.0).round() / 10.0, o.s.clone())).collect(), texts)
}
fn sizes(s: &Session) -> Vec<f64> { drawn(s).0.into_iter().map(|h| h.0).collect() }
/// those smaller than the biggest
fn small(h: &[f64]) -> Vec<f64> { let most = h.iter().cloned().fold(0.0, f64::max); h.iter().copied().filter(|x| *x < most).collect() }
fn kept(s: &Session) -> String { s.track_data(1, "cues") }
fn oboe_midi(s: &Session) -> Vec<(i64, i64, i32)> { s.notes_of(1).iter().map(|n| (n.s, n.e, n.p)).collect() }
/// bar m's (0-based) menu on the oboe's staff, an item of it picked: its text, the steps added
fn bar_menu(s: &Session, m: i64, pick: impl Into<Pick>) -> (String, Vec<String>) {
    let n = s.undo().len();
    let x = num(&s.layout()["measures"][m as usize]["x"]) + 1.0;
    s.win(|w| w.menu = pick.into());
    s.act("bar_menu", json!({ "m": m, "x": x, "staff": 1 }));
    s.idle(1);
    s.win(|w| w.menu = Pick::None);
    (s.win(|w| w.last_menu.clone()), s.undo()[n..].to_vec())
}
/// Page setup, this typed in it (none: cancelled): what it offered, what it said, the steps added
fn page_setup(s: &Session, typed: Option<&str>) -> (String, String) {
    s.win(|w| { w.last_input = None; w.input = typed.map(String::from); w.by_hand = true });
    s.act("page_setup", json!({}));
    let d = s.st()["dialog"].clone();
    let offered = d["fields"].as_array().map(|f| f.iter().map(|f| str_of(&f["text"])).collect::<Vec<_>>().join("|")).unwrap_or_default();
    if let Some(t) = typed {
        let n = d["fields"].as_array().map_or(0, |f| f.len());
        let mut v: Vec<String> = t.splitn(n, '|').map(hex).collect();
        v.resize(n, String::new());
        s.dialog(json!({ "op": "fill", "values": v }));
        s.key(ENTER);
    }
    let d = s.st()["dialog"].clone();
    let said = d["error"].as_str().unwrap_or("").to_string();
    if d.is_object() { s.dialog(json!({ "op": "close" })); }
    s.win(|w| { w.input = None; w.by_hand = false });
    s.idle(1);
    (offered, said)
}

#[test]
fn cue_notes() {
    let _one = alone();
    let s = session(eight(&[]));
    let midi = oboe_midi(&s);
    let (text, _) = bar_menu(&s, 1, 0);
    assert!(!text.contains("Cue from"), "the score's bar menu: no cue to make there: {text}");
    act(&s, "show_part", json!({ "tracks": [1] }));
    let heads = sizes(&s);
    assert_eq!(heads.len(), 1, "the oboe's part: its own note only");
    let normal = heads[0];
    let (text, undo) = bar_menu(&s, 1, "Cue from>Flute");
    assert!(text.contains(">Cue from|<Flute|Remove cues from these bars"), "its bar menu: a cue from the other instrument, and taken away: {text}");
    let (heads, texts) = drawn(&s);
    let heads: Vec<f64> = heads.into_iter().map(|h| h.0).collect();
    let little: Vec<f64> = heads.iter().copied().filter(|h| *h < normal).collect();
    let fl = guid(0);
    assert_eq!((undo, kept(&s)), (vec!["cue from Fl.".to_string()], format!("4:8:{fl};")), "Cue from > Flute on bar 2: one step, kept with the oboe's track");
    assert!(little.len() == 8 && little.iter().all(|h| (h / normal - 0.5).abs() < 0.05) && heads.len() == 9, "...the flute's 8 eighths of bar 2 written small, about half size: {heads:?}");
    assert_eq!(texts.iter().filter(|t| *t == "Fl.").count(), 1, "...labelled with the flute's abbreviation: {texts:?}");
    let got = (act(&s, "cue", json!({ "s1": 1, "s2": 1, "m1": 1, "m2": 2, "from": [0] })), kept(&s), sizes(&s).iter().filter(|h| **h < normal).count());
    assert_eq!(got, (vec!["cue from Fl.".to_string()], format!("4:12:{fl};"), 16), "over bars 2 and 3: the one there made one with it, bar 3's eighths too");
    assert_eq!(oboe_midi(&s), midi, "...never the oboe's MIDI");
    let multi: Vec<i64> = list(&s.layout()["measures"]).iter().map(|m| m["multi"].as_i64().unwrap_or(0)).collect();
    assert!(multi[1..3] == [0, 0] && multi[4] == 4, "...its bars not in a multi-bar rest, the empty ones after the entrance still one: {multi:?}");

    let (offered, _) = page_setup(&s, None);
    assert!(offered.ends_with("|0.5|0"), "Page setup: the cue notes' size, 0.5 unless set (the bar numbers' after it): {offered}");
    let (_, said) = page_setup(&s, Some("7|0|3|||0.6"));
    let heads = sizes(&s);
    assert!(s.data("cue_scale") == "0.6" && s.setting("cue_scale") == "0.6" && heads.iter().filter(|h| (*h / normal - 0.6).abs() < 0.05).count() == 16,
            "...0.6 typed: kept with the project and for new ones, the cue drawn that size: {said} {heads:?}");
    let (_, said) = page_setup(&s, Some("7|0|3|||5"));
    assert!(said.starts_with("Enter the cue notes' size") && s.data("cue_scale") == "0.6", "...5: said, and left as it was: {said}");
    page_setup(&s, Some("7|0|3|||0.5"));

    act(&s, "show_part", json!({ "tracks": [] }));
    let (heads, texts) = drawn(&s);
    assert!(heads.len() == 17 && heads.iter().all(|h| h.0 == heads[0].0) && !texts.contains(&"Fl.".into()), "the score: no cue: {heads:?}");

    // (the project opened again: what the track keeps)
    let saved = kept(&s);
    drop(s);
    let mut p = eight(&[]).data("part", &guid(1));
    p.tracks[1] = p.tracks[1].clone().data("cues", &saved);
    let s = session(p);
    let (heads, texts) = drawn(&s);
    assert!(small(&heads.iter().map(|h| h.0).collect::<Vec<_>>()).len() == 16 && texts.contains(&"Fl.".into()), "opened again with the oboe's part: the cue as it was: {heads:?}");

    // (the flute's line edited: the cue follows it)
    let mut fl = s.notes_of(0);
    fl.sort_by_key(|n| n.s);
    fl.remove(0);
    s.set_notes(0, 0, &fl);
    s.idle(2);
    assert_eq!(small(&sizes(&s)).len(), 15, "a note of the flute's taken out: the cue one note less");
    let (_, undo) = bar_menu(&s, 2, "Remove cues from these bars");
    assert_eq!((undo, kept(&s), sizes(&s).len()), (vec!["remove cues".to_string()], format!("4:8:{fl};", fl = guid(0)), 1 + 7), "Remove cues from bar 3: bar 2's kept");
    act(&s, "cue", json!({ "s1": 1, "s2": 1, "m1": 0, "m2": 7, "from": [] }));
    let (heads, texts) = drawn(&s);
    assert!(kept(&s).is_empty() && heads.len() == 1 && !texts.contains(&"Fl.".into()), "...and from every bar: none left");
    s.keys(&[26]);
    s.idle(2);
    assert_eq!((kept(&s), sizes(&s).len()), (format!("4:8:{};", guid(0)), 8), "undone: bar 2's again");
}

#[test]
fn an_instrument_in_two_voices() {
    let _one = alone();
    // (the flute in two voices in bar 2: its eighths over two half notes on C, its second voice)
    let s = session(eight(&(0..2).map(|h| n(3840 + h * 1920, 3840 + (h + 1) * 1920, 60).chan(1)).collect::<Vec<_>>()));
    act(&s, "show_part", json!({ "tracks": [1] }));
    let (text, undo) = bar_menu(&s, 1, "Cue from>Flute");
    assert!(text.contains(">Cue from|Flute|Flute (upper voice)|<Flute (lower voice)|Remove cues"), "an instrument in two voices: both cued, or either: {text}");
    let fl = guid(0);
    let (heads, _) = drawn(&s);
    let hs: Vec<f64> = heads.iter().map(|h| h.0).collect();
    assert_eq!((undo, kept(&s), small(&hs).len()), (vec!["cue from Fl.".to_string()], format!("4:8:{fl};"), 10), "...both: its eighths and the two half notes on C, not C in every eighth");
    let most = hs.iter().cloned().fold(0.0, f64::max);
    let halves: Vec<f64> = heads.iter().filter(|h| h.1 == glyph::HALF).map(|h| h.0).collect();
    assert!(halves.len() == 2 && halves.iter().all(|h| *h < most), "...the C two half notes, small: {halves:?}");
    let (_, undo) = bar_menu(&s, 1, "Cue from>Flute (upper voice)");
    assert_eq!((undo, kept(&s), small(&sizes(&s)).len()), (vec!["cue from Fl. (upper voice)".to_string()], format!("4:8:{fl}:1;"), 8), "the upper voice only: kept as such, its 8 eighths");
    let (_, undo) = bar_menu(&s, 1, "Cue from>Flute (lower voice)");
    assert_eq!((undo, kept(&s), small(&sizes(&s)).len()), (vec!["cue from Fl. (lower voice)".to_string()], format!("4:8:{fl}:2;"), 2), "the lower voice only: its two half notes");
}
