//! What the editor shows from what the core keeps across readings: the markings whose MIDI differs drawn red, still
//! after another instrument's edit (core.rs); Focus on staves until its instrument is hidden, and why nothing shows
//! (shown.rs); the ribbon's "No MIDI profile" warning (core.rs's unplayed_warning); markings selected with a box
//! found again once one before them is gone.
use crate::common;
use common::edit::{events, raw_of};
use common::*;

fn two_notes(name: &str, p: i32, sel: bool) -> Tr {
    let notes = [n(0, Q, p), n(Q, 2 * Q, p + 2)].map(|n| if sel { n.sel() } else { n });
    track(name, vec![item(0.0, 4.0, &notes)])
}
fn session_of(p: Project) -> Session { let s = Session::new(p.setting("page", "1")); s.idle(3); s }
/// something in the project changed as REAPER would: read again
fn reread(s: &Session) { call!(ScoreCore_EditorFrame, json!({ "id": s.id, "op": "edited" })); s.idle(3) }
fn hide(s: &Session, t: usize, hidden: bool) { s.h.track_set(s.track(t), &format!("{EXT}hidden"), if hidden { "1" } else { "" }); s.idle(3) }

/// whether any line of the score is drawn otherwise with the differences shown
fn red(s: &Session) -> bool {
    let lines = list(&s.pages()["systems"]).len() as i32;
    (1..=lines).any(|k| unsafe { text(score_ffi::ScoreCore_Line(k, 1)) != text(score_ffi::ScoreCore_Line(k, 0)) })
}

#[test]
fn differences_kept_across_another_instruments_edit() {
    let _one = alone();
    let tracks = [two_notes("Flute", 72, true), two_notes("Oboe", 67, false)].map(|t| t.data("midi_profile", "Sample").data("midi_profile_seen", "1"));
    let s = session_of(project(tracks.to_vec()).setting("notation_lanes", "1").setting("link", "off").setting("show_diff", "1"));
    let before = red(&s);
    s.act("slur", json!({}));
    s.idle(3);
    let slurred = red(&s);
    s.piano_roll(1, |v| for n in v.iter_mut() { n.p += 1 });
    let other = red(&s);
    s.act("push", json!({ "tracks": [0] }));
    reread(&s);
    assert_eq!((before, slurred, other, red(&s)), (false, true, true, false),
               "a slur the MIDI hasn't: red, still after the oboe's edit, not once pushed");
}

/// the message in the score's place, or the staves shown by name; "(focus)" while it's on
fn shown(s: &Session) -> String {
    let names: Vec<String> = list(&s.layout()["staves"]).iter().map(|st| str_of(&st["name"])).collect();
    let what = s.message().unwrap_or_else(|| names.join(" "));
    if s.st()["focus"].is_null() || s.st()["focus"] == false { what } else { what + " (focus)" }
}

#[test]
fn focus_on_staves_until_its_instrument_is_hidden() {
    let _one = alone();
    let cello = track("Cello", vec![item(0.0, 4.0, &[n(0, Q, 48)])]);
    let s = session_of(project(vec![two_notes("Flute", 72, false), track("Oboe", vec![item(0.0, 4.0, &[n(0, Q, 67).sel(), n(Q, 2 * Q, 69)])]), cello]));
    s.keys_with(&[6], CTRL);
    let mut got = vec![shown(&s)];
    for (t, h) in [(1, true), (0, true), (2, true), (1, false)] { hide(&s, t, h); got.push(shown(&s)) }
    assert_eq!(got, ["Oboe (focus)", "Flute Cello", "Cello", "Every instrument is hidden: tick Shown in Score > Instrument setup.", "Oboe"],
               "the selected note's instrument, until it's hidden (every other shown, the focus let go); none shown: why; shown again");
    assert_eq!(s.message(), None, "the message gone once one is shown");
}

/// the ribbon's warning: the instruments it names ("" none)
fn warned(s: &Session) -> String {
    s.idle(2);
    s.texts().into_iter().find_map(|o| o.s.strip_prefix("No MIDI profile: ").map(|w| w.split(" (").next().unwrap().to_string())).unwrap_or_default()
}

#[test]
fn the_no_midi_profile_warning() {
    let _one = alone();
    let tracks: Vec<Tr> = [("Flute", 72), ("Oboe", 67), ("Cello", 48)].iter().map(|&(name, p)| two_notes(name, p, false).data("midi_profile", "").data("midi_profile_seen", "1")).collect();
    let s = session_of(project(tracks).setting("notation_lanes", "1").setting("link", "").size(1600.0, 700.0));
    let slur = |t: usize| {
        for k in 0..3 { s.piano_roll(k, |v| for n in v.iter_mut() { n.sel = k == t }) }
        s.act("slur", json!({}));
        reread(&s);
    };
    let mut got = vec![warned(&s)];
    slur(0);
    got.push(warned(&s));
    slur(1);
    got.push(warned(&s));
    s.piano_roll(2, |v| for n in v.iter_mut() { n.p += 1 });
    got.push(warned(&s));
    for link in ["off", "push"] { s.h.setting_set("ScoreEditor", "link", link); reread(&s); got.push(warned(&s)) }
    s.h.track_set(s.track(0), &format!("{EXT}midi_profile"), "Sample");
    reread(&s);
    got.push(warned(&s));
    hide(&s, 1, true);
    got.push(warned(&s));
    assert_eq!(got, ["", "Flute", "Flute, Oboe", "Flute, Oboe", "", "Flute, Oboe", "Oboe", ""],
               "the instruments with markings and no profile, still after another's edit; not in Off, with a profile or hidden");
    hide(&s, 1, false);
    let again = warned(&s);
    for t in 0..3 { hide(&s, t, true) }
    assert_eq!([again, warned(&s)], ["Oboe".to_string(), String::new()], "shown again: warned of; nothing shown: not");
}

#[test]
fn boxed_markings_found_again() {
    let _one = alone();
    let notes: Vec<N> = (0..8).map(|i| n(i * Q, (i + 1) * Q, 72)).collect();
    let mut p = flute(4.0, &notes);
    p.tracks[0].items[0].ccs = vec![cc(0, 11, 40), cc(3839, 11, 96)];
    let s = session_of(p);
    let boxed = |s: &Session| {
        let is = list(&s.st()["sel_marks"]);
        s.marks(json!({})).into_iter().filter(|m| is.contains(&m["i"])).map(|m| format!("{}{}{}", str_of(&m["kind"]), str_of(&m["label"]), m["tick"])).collect::<Vec<_>>()
    };
    let later: Vec<Value> = s.marks_of("dyn").into_iter().filter(|m| num(&m["tick"]) > 0.0).map(|m| m["i"].clone()).collect();
    s.sel(json!({ "op": "marks", "is": later }));
    let was = boxed(&s);
    let clip = s.clips(0)[0];
    let ev: Vec<_> = events(&s.h.midi_raw(clip).unwrap()).into_iter().filter(|e| !(e.0 == 0 && e.2.len() == 3 && e.2[0] & 0xF0 == 0xB0 && e.2[1] == 11)).collect();
    assert!(s.h.set_midi_raw(clip, &raw_of(&ev)));
    s.idle(3);
    assert!(!was.is_empty() && boxed(&s) == was, "still the same ones once the dynamic before them is gone: {was:?} {:?}", boxed(&s));
}
