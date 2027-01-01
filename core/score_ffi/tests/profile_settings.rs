//! A profile's settings, in the editor (core/score_core/profiles/SETTINGS.md): `tremolo_switch`, the tremolos sent to
//! a plugin that plays them (as NotePerformer Control does) in place of repeated notes.
use crate::common;
use common::edit::scale;
use common::*;

const RULES: &str = r#""dyn_source":{"type":"cc","cc":11},"mf":{"type":"cc","cc":11,"value":80},"staccato":{"type":"cc","cc":15,"value":3},
    "tremolo_1":{"type":"repeat","rate":"8ths"},"tremolo_2":{"type":"repeat","rate":"16ths"},"tremolo_3":{"type":"repeat","rate":"32nds"}"#;

/// a session whose user profiles are `Repeats` (its tremolos repeated notes) and `Switch` (the same, with
/// `tremolo_switch`), its flute on `profile`
fn session(profile: &str) -> (Session, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("ravel_profile_settings_{}", std::process::id()));
    let folder = dir.join("ScoreEditor/MIDI Profiles");
    std::fs::create_dir_all(&folder).unwrap();
    for (name, settings) in [("Repeats", "{}"), ("Switch", r#"{"tremolo_switch":true}"#)] {
        let text = format!(r#"{{"format":"ScoreEditor MIDI profile","name":"{name}","version":1,"settings":{settings},"rules":{{{RULES}}}}}"#);
        std::fs::write(folder.join(format!("{name}.json")), text).unwrap();
    }
    let mut p = scale();
    p.tracks[0] = p.tracks[0].clone().data("midi_profile", profile);
    let s = Session::with(p, |w, _| w.resources = dir.to_str().unwrap().into());
    s.idle(2);
    (s, dir)
}

#[test]
fn tremolos_to_the_plugin() {
    let _one = alone();
    let (s, dir) = session("Repeats");
    // (2 strokes on the third note: repeated as 16ths, no switch in the MIDI)
    s.note_menu(2, "Tremolo>2 strokes (16ths)");
    s.idle(2);
    let at3 = |s: &Session| s.played(0).iter().filter(|n| (1920..2880).contains(&n.0)).count();
    assert_eq!((at3(&s), s.lane(0, 102)), (4, vec![]), "repeated notes: {:?}", s.played(0));
    // (the profile changed to one whose plugin plays them: the written note again, the switch in the MIDI)
    s.h.track_set(s.track(0), "ScoreEditor.midi_profile", "Switch");
    s.act("profile_changed", json!({ "tracks": [0] }));
    s.idle(2);
    assert_eq!(at3(&s), 1, "{:?}", s.played(0));
    assert!(s.lane(0, 102).iter().any(|c| c.1 == 2), "{:?}", s.lane(0, 102));
    assert!(s.lane(0, 104).is_empty(), "an ordinary tremolo: no chord to tell");
    // (a fingered one, the fifth and sixth notes: the second's pitch beside the switch, 0 after it)
    s.note_menu(4, "Tremolo>Fingered, 2 strokes");
    s.idle(2);
    let at = s.lane(0, 102).into_iter().find(|c| c.1 == 5).expect("a fingered tremolo's switch").0;
    assert_eq!((s.lane(0, 104), s.lane(0, 105)), (vec![(at, 81)], vec![(at, 0)]));
    assert!(s.played(0).iter().filter(|n| n.0 >= 3840 && n.0 < 5760).count() == 2, "{:?}", s.played(0));
    drop(s);
    // (a clip repeated by the first profile, its instrument on the second since, its next edit one that changes no
    // note (a tremolo elsewhere): the notes as written, the tremolo not heard twice)
    let (s, _) = session("Repeats");
    s.note_menu(2, "Tremolo>2 strokes (16ths)");
    s.idle(2);
    assert_eq!(at3(&s), 4);
    s.h.track_set(s.track(0), "ScoreEditor.midi_profile", "Switch");
    s.idle(2);
    s.note_menu(6, "Tremolo>1 stroke (8ths)");
    s.idle(2);
    assert_eq!(at3(&s), 1, "{:?}", s.played(0));
    std::fs::remove_dir_all(dir).ok();
}
