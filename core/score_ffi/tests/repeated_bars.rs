//! Notes and bars repeated (R) and pasted over: what's kept with them goes with them (a beam's ends, a stem's and an
//! articulation's offsets, a slur's shape and side, lyrics, hidden markings, stems, spellings, grace notes,
//! ornaments; a bar's width, its line break, clef changes, octave lines); pasted over, what was there before gone.
use crate::common;
use common::*;

/// a project's value written as the core plans it
fn project_write(s: &Session, op: Value) { for w in list(&call!(ScoreCore_ProjectWrite, op)) { s.h.project_set_bytes("ScoreEditor", &str_of(&w["key"]), str_of(&w["value"]).as_bytes()); } }
fn edited(s: &Session) { call!(ScoreCore_EditorFrame, json!({ "id": s.id, "op": "edited" })); s.idle(2); }
/// a bar of eight 8ths, selected
fn eighths() -> Session {
    let s = Session::new(flute(8.0, &(0..8).map(|i| n(i * 480, (i + 1) * 480, 72 + (i % 4) as i32).sel()).collect::<Vec<_>>()));
    s.idle(2);
    s
}
fn has(v: &str, what: &str) -> bool { v.split([';', ' ', '\n']).any(|x| x == what) }

#[test]
fn notes_repeated_with_what_s_kept_with_them() {
    let _one = alone();
    let s = eighths();
    s.act("look", json!({ "kind": "stem", "value": "d" }));
    s.act("look", json!({ "kind": "beam", "value": "together" }));
    let t = s.track(0);
    for (k, v) in [("beam:0:1.1", -1.25), ("beam:0:1.2", 2.5), ("stem:960:1", 0.75), ("artic:0:accent", -0.5)] { track_write(s.h, t, json!({ "op": "mark_offset", "key": hex(k), "spaces": v })) }
    track_write(s.h, t, json!({ "op": "slur_flip", "tick": 0 }));
    track_write(s.h, t, json!({ "op": "slur_shape", "tick": 0, "offsets": [0, 1, 0, 2, 0, 3, 0, 4] }));
    track_write(s.h, t, json!({ "op": "lyric", "tick": 0, "text": hex("Hel"), "hyphen": true }));
    track_write(s.h, t, json!({ "op": "lyric", "tick": 480, "text": hex("lo"), "extend": true }));
    s.h.track_set(t, &format!("{EXT}unused"), "unchanged");
    s.h.project_set_bytes("ScoreEditor", "hidden_marks", format!("artic|accent|0|{}:0", guid(0)).as_bytes());
    s.h.clip_set(s.clips(0)[0], &format!("{EXT}spell"), "0:72:6");
    edited(&s);
    s.keys(&[3, 'r' as i64, 'r' as i64]);
    for at in [3840, 7680] {
        let qn = at / 960;
        let dy = s.track_data(0, "marks_dy");
        for k in [format!("beam:{at}:1.1=-1.25"), format!("beam:{at}:1.2=2.5"), format!("stem:{}:1=0.75", at + 960), format!("artic:{at}:accent=-0.5")] { assert!(has(&dy, &k), "{k} in {dy}") }
        assert!(has(&s.track_data(0, "slurs_flip"), &qn.to_string()), "the slur's side");
        assert!(has(&s.track_data(0, "slurs"), &format!("{qn}:0,1,0,2,0,3,0,4")), "its shape");
        assert!(s.track_data(0, "lyrics").contains(&format!("\n{qn}\t-\tHel\n")), "the lyric: {:?}", s.track_data(0, "lyrics"));
        assert!(has(&s.data("hidden_marks"), &format!("artic|accent|{at}|{}:0", guid(0))), "the accent hidden");
        assert!(has(&s.clip_data(0, 0, "notation"), &format!("{at}:d")), "its stem");
        assert!(has(&s.clip_data(0, 0, "spell"), &format!("{at}:72:6")), "its spelling");
    }
    assert_eq!(s.track_data(0, "unused"), "unchanged");
    // (pasted over the first bar repeated: what that bar had gone, the copy's there)
    let v: Vec<N> = s.notes().into_iter().map(|x| N { sel: x.s == 3840, ..x }).collect();
    s.set_notes(0, 0, &v);
    track_write(s.h, t, json!({ "op": "mark_offset", "key": hex("beam:3840:1.1"), "spaces": 9 }));
    edited(&s);
    s.keys(&[22]);
    assert!(has(&s.track_data(0, "marks_dy"), "beam:3840:1.1=-1.25"), "{}", s.track_data(0, "marks_dy"));
}

#[test]
fn grace_notes_and_ornaments_repeated() {
    let _one = alone();
    let s = Session::new(flute(8.0, &[n(960, 1920, 72).sel()]));
    s.idle(3);
    s.act("grace", json!({}));
    s.idle(1);
    s.keys(&['r' as i64]);
    assert!(has(&s.clip_data(0, 0, "grace"), "1800:a"), "an attached grace note: {}", s.clip_data(0, 0, "grace"));
    let s = Session::new(flute(8.0, &[n(0, 960, 72).sel()]));
    s.idle(3);
    s.act("ornament", json!({ "kind": "mo" }));
    s.idle(1);
    s.keys(&['r' as i64]);
    assert!(s.clip_data(0, 0, "ornament").split(' ').any(|x| x.starts_with("960:mo")), "a played ornament: {}", s.clip_data(0, 0, "ornament"));
}

#[test]
fn bars_repeated_with_their_widths_breaks_clefs_and_octave_lines() {
    let _one = alone();
    let s = eighths();
    let t = s.track(0);
    project_write(&s, json!({ "op": "bar_widths", "ticks": [0], "by": 1.5 }));
    project_write(&s, json!({ "op": "breaks", "map": [[0, hex("line")]] }));
    track_write(s.h, t, json!({ "op": "clef_change", "tick": 960, "clef": hex("bass") }));
    track_write(s.h, t, json!({ "op": "ottava", "t1": 0, "t2": 3840, "dir": 1 }));
    edited(&s);
    s.select_bars((1, 0), (1, 0));
    s.keys(&['r' as i64]);
    assert!(has(&s.data("bar_widths"), "4:1.5"), "its width: {}", s.data("bar_widths"));
    assert!(has(&s.data("breaks"), "1:line"), "its line break: {}", s.data("breaks"));
    assert!(has(&s.clip_data(0, 0, "clefs"), "4800:bass"), "its clef change: {}", s.clip_data(0, 0, "clefs"));
    assert!(has(&s.clip_data(0, 0, "ottava"), "3840:7680:1"), "its octave line: {}", s.clip_data(0, 0, "ottava"));
}
