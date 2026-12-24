use super::*;
use smf::{Event, Smf};

fn ev(tick: i64, msg: &[u8]) -> Event { Event { tick, msg: msg.to_vec() } }
fn track(h: &FileHost, i: i32) -> HostTrack { h.track_at(i).unwrap() }
fn clip(h: &FileHost, i: i32) -> Clip { h.track_clips(track(h, i))[0] }
fn starts(h: &FileHost, i: i32) -> Vec<(f64, f64, i32)> { h.notes(clip(h, i)).iter().map(|n| (n.start, n.end, n.pitch)).collect() }
fn cc(ppq: f64, v: i32) -> Cc { Cc { index: 0, selected: false, muted: false, ppq, chanmsg: 0xB0, chan: 0, msg2: 1, msg3: v, shape: 0, tension: 0.0 } }

/// two instruments at 480 ticks: 3/4 at 92, faster from bar 2; a marker, a key signature
fn file() -> Vec<u8> {
    let tempo = |us: u32| [&[0xFF, 0x51], &us.to_be_bytes()[1..]].concat();
    smf::write(&Smf { format: 1, div: 480, tracks: vec![
        vec![ev(0, b"\xFF\x03My piece"), ev(0, &tempo(652_174)), ev(0, &[0xFF, 0x58, 3, 2, 24, 8]), ev(0, &[0xFF, 0x59, 2, 0]), ev(1440, &tempo(500_000)), ev(1440, b"\xFF\x06A")],
        vec![ev(0, b"\xFF\x03Flute"), ev(0, &[0xC0, 73]), ev(0, &[0x90, 72, 80]), ev(480, &[0x80, 72, 33]), ev(1440, &[0x90, 74, 81]), ev(1920, &[0x90, 74, 0])],
        vec![ev(0, b"\xFF\x03Cello"), ev(0, &[0xB1, 7, 100]), ev(0, &[0x91, 40, 70]), ev(1440, &[0x81, 40, 0])],
    ] })
}
fn opened() -> FileHost { FileHost::read(&file(), None).unwrap().0 }
struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Dir { let d = std::env::temp_dir().join(format!("ravel-{name}-{}", std::process::id())); let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(&d).unwrap(); Dir(d) }
}
impl Drop for Dir { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

#[test]
fn a_file_opened() {
    let (h, said) = FileHost::read(&file(), None).unwrap();
    assert_eq!(said, None);
    assert_eq!((h.track_count(), h.track_name(track(&h, 0)), h.track_name(track(&h, 1))), (Some(2), Some("Flute".into()), Some("Cello".into())));
    assert_eq!(starts(&h, 0), [(0.0, 960.0, 72), (2880.0, 3840.0, 74)]);
    assert_eq!((h.measure(1), h.clip_span(clip(&h, 1)).map(|s| (s.1 * 1e6).round())), (Some((3.0, 6.0, 3, 4)), Some(6e6)), "whole bars, all as long");
    let m = h.tempo_marker(1).unwrap();
    assert_eq!((h.tempo_marker(0).unwrap().bpm, m.bpm, m.measure, m.num), (92.0, 120.0, 1, 0));
    assert!((h.clip_ppq(clip(&h, 0), 4.0).unwrap() - 3840.0).abs() < 1e-6);
}

#[test]
fn written_as_it_was() {
    let (a, b) = (smf::read(&file()).unwrap().0, smf::read(&opened().midi_file()).unwrap().0);
    let all = |f: &Smf, k: usize| { let mut v: Vec<(i64, Vec<u8>)> = f.tracks[k].iter().map(|e| (e.tick * 960 / f.div as i64, e.msg.clone())).collect(); v.sort(); v };
    assert_eq!((all(&a, 0), all(&a, 2)), (all(&b, 0), all(&b, 2)));
    let mut flute = all(&a, 1);
    flute.iter_mut().filter(|e| e.1 == [0x90, 74, 0]).for_each(|e| e.1 = vec![0x80, 74, 0]);
    flute.sort();
    assert_eq!(flute, all(&b, 1), "the note-off's velocity, the program too");
}

#[test]
fn one_track_parted_by_channel() {
    let f = Smf { format: 0, div: 960, tracks: vec![vec![ev(0, b"\xFF\x03Song"), ev(0, &[0x90, 60, 9]), ev(0, &[0x99, 36, 9]), ev(960, &[0x80, 60, 0]), ev(960, &[0x89, 36, 0])]] };
    let h = FileHost::read(&smf::write(&f), None).unwrap().0;
    assert_eq!((h.track_name(track(&h, 0)), h.track_name(track(&h, 1)), starts(&h, 1)), (Some("Channel 1".into()), Some("Channel 10".into()), vec![(0.0, 960.0, 36)]));
}

#[test]
fn edits_undone_and_redone() {
    let h = opened();
    let (c, t) = (clip(&h, 0), track(&h, 0));
    let was = (h.midi_hash(c), h.notes_hash(c));
    h.undo_begin();
    assert!(h.cc_insert(c, &cc(960.0, 50)) && h.cc_insert(c, &cc(480.0, 40)));
    h.cc_sort(c);
    h.clip_set(c, "k", "v");
    h.track_value_set(t, "I_RECARM", 1.0);
    h.undo_end("Dynamics", 4);
    assert_eq!(h.ccs(c).iter().map(|c| c.ppq).collect::<Vec<_>>(), [0.0, 480.0, 960.0], "in order (the program change is one)");
    assert!(h.midi_hash(c) != was.0 && h.notes_hash(c) == was.1);
    h.undo_begin();
    h.undo_end("Nothing", 4);
    assert_eq!((h.undo_name(), h.redo_name()), (Some("Dynamics".into()), None), "nothing changed: no step");
    let n = h.change_count();
    assert!(h.undo() && !h.undo());
    assert!(h.change_count() > n);
    assert_eq!((h.midi_hash(c), h.clip_get(c, "k"), h.track_value(t, "I_RECARM")), (was.0, None, Some(1.0)), "the same clip; armed as it is now");
    assert!(h.redo() && !h.redo());
    assert_eq!((h.ccs(c).len(), h.clip_get(c, "k").as_deref()), (3, Some("v")));
    h.undo();
    h.track_name_set(t, b"Oboe");
    h.undo_point("Name", 1);
    assert_eq!((h.undo_name(), h.redo_name()), (Some("Name".into()), None));
}

#[test]
fn saved_and_opened_again() {
    let d = Dir::new("saved");
    let path = d.0.join("piece.mid");
    let h = opened();
    let (c, t) = (clip(&h, 0), track(&h, 0));
    assert!(!h.unsaved());
    h.clip_set(c, "ScoreEditor.lanes", "v1 é");
    h.track_set_bytes(t, "raw", &[0xFF, 1, 2]);
    h.track_set(h.master_track().unwrap(), "m", "x");
    h.project_set_bytes("ScoreEditor", "breaks", b"4");
    h.tempo_set(1, 2.0, -1, -1.0, 100.0, 0, 0, true);
    h.tempo_set(-1, 3.0, -1, -1.0, 60.0, 0, 0, false);
    h.cc_insert(c, &cc(7.0, 50));
    h.cc_sort(c);
    h.cc_set_shape(c, 1, 5, 0.25);
    h.note_select(c, 1, true);
    assert!(h.unsaved() && h.save().is_err(), "no file yet");
    h.save_as(&path).unwrap();
    assert!(!h.unsaved());
    let (g, said) = FileHost::open(&path).unwrap();
    assert_eq!(said, None);
    let (c2, t2) = (clip(&g, 0), track(&g, 0));
    assert_eq!((g.midi_hash(c2), g.ccs(c2), g.notes(c2)), (h.midi_hash(c), h.ccs(c), h.notes(c)));
    assert_eq!((g.clip_get(c2, "ScoreEditor.lanes"), g.track_get_bytes(t2, "raw"), g.track_guid(t2)), (Some("v1 é".into()), Some(vec![0xFF, 1, 2]), h.track_guid(t)));
    assert_eq!((g.project_get("ScoreEditor", "breaks"), g.track_get(g.master_track().unwrap(), "m")), (Some("4".into()), Some("x".into())));
    assert_eq!((g.tempo_map(), g.state()), (h.tempo_map(), h.state()));
    assert_eq!(FileHost::from_state(&h.state()).unwrap().state(), h.state(), "a plugin's state");
}

#[test]
fn a_file_changed_outside() {
    let d = Dir::new("outside");
    let path = d.0.join("piece.mid");
    let h = opened();
    h.clip_set(clip(&h, 1), "k", "cello's");
    h.project_set_bytes("ScoreEditor", "breaks", b"4");
    h.save_as(&path).unwrap();
    // (the cello alone, first, with another note)
    let mut f = smf::read(&std::fs::read(&path).unwrap()).unwrap().0;
    f.tracks.remove(1);
    f.tracks[1].push(ev(2880, &[0x91, 41, 70]));
    f.tracks[1].push(ev(3840, &[0x81, 41, 70]));
    std::fs::write(&path, smf::write(&f)).unwrap();
    let (g, said) = FileHost::open(&path).unwrap();
    assert!(said.unwrap().contains("changed outside"));
    assert_eq!((g.track_count(), g.track_guid(track(&g, 0))), (Some(1), h.track_guid(track(&h, 1))));
    assert_eq!((g.clip_get(clip(&g, 0), "k").as_deref(), starts(&g, 0).len(), g.project_get("ScoreEditor", "breaks").as_deref()), (Some("cello's"), 2, Some("4")));
    // (a sidecar that can't be read: said, and kept when it's written over)
    std::fs::write(sidecar(&path), "{ broken").unwrap();
    let (g, said) = FileHost::open(&path).unwrap();
    assert!(said.unwrap().contains("couldn't be read"));
    g.save().unwrap();
    assert_eq!(std::fs::read_to_string(d.0.join("piece.mid.rv.bak")).unwrap(), "{ broken");
    assert_eq!(FileHost::open(&path).unwrap().1, None);
    // (the first builds' ending: read where there's no other)
    std::fs::rename(sidecar(&path), d.0.join("piece.mid.ravel")).unwrap();
    let (g, said) = FileHost::open(&path).unwrap();
    assert_eq!((said, g.track_count()), (None, Some(1)));
    g.project_set_bytes("ScoreEditor", "breaks", b"7");
    g.save().unwrap();
    assert_eq!(FileHost::open(&path).unwrap().0.project_get("ScoreEditor", "breaks").as_deref(), Some("7"), "saved as .rv, and that one read");
}

#[test]
fn time_put_in() {
    let h = opened();
    let (c, t) = (clip(&h, 1), track(&h, 1));
    h.clip_set(c, "k", "v");
    let at = h.qn_time(3.0).unwrap();
    assert!(h.insert_time(at - h.qn_time(1.0).unwrap(), h.qn_time(3.0).unwrap()), "inside a bar and a note");
    let parts = h.track_clips(t);
    assert_eq!(parts.len(), 2);
    assert_eq!(h.notes(parts[0]).iter().map(|n| (n.start, n.end)).collect::<Vec<_>>(), [(0.0, 1920.0)]);
    assert_eq!((h.clip_get(parts[1], "k").as_deref(), h.notes(parts[1]).len()), (Some("v"), 0));
    let d = h.track_clips(track(&h, 0))[1];
    let n = &h.notes(d)[0];
    assert_eq!((n.start, h.clip_qn(d, n.start).map(|q| (q * 1000.0).round())), (2880.0, Some(6000.0)), "its tick as it was, a bar later");
    assert_eq!(h.tempo_marker(1).map(|m| (m.measure, m.beat.abs() < 1e-6)), Some((2, true)), "the tempo with it");
}

#[test]
fn an_item_made_longer() {
    let h = opened();
    let it = h.items(track(&h, 0)).unwrap()[0];
    assert!(h.item_extents(it.id, 0.0, 9.0));
    assert!((h.clip_span(clip(&h, 0)).unwrap().1 - 9.0).abs() < 1e-9 && h.clip_qn(clip(&h, 0), 0.0).unwrap().abs() < 1e-9);
}

#[test]
fn played() {
    let h = FileHost::new(&["Flute"], 2);                        // (4/4 at 120: a bar is 2 s)
    let c = clip(&h, 0);
    let ev = |t: i32, m: [u8; 3]| [&t.to_le_bytes()[..], &[0], &3u32.to_le_bytes(), &m].concat();
    assert!(h.set_midi_raw(c, &[ev(0, [0xB0, 1, 20]), ev(0, [0x90, 60, 80]), ev(960, [0x80, 60, 0]), ev(0, [0x90, 62, 80]), ev(2880, [0x80, 62, 0]), ev(3840, [0xB0, 123, 0])].concat()));
    let pull = |t: f64| { h.set_clock(Some(t)); h.pull(0.1).into_iter().map(|o| ((o.at * 1000.0).round() as i64, o.msg)).collect::<Vec<_>>() };
    h.set_clock(Some(10.0));
    h.play();
    assert_eq!(pull(10.0), [(10000, vec![0xB0, 1, 20]), (10000, vec![0x90, 60, 80])]);
    assert_eq!(pull(10.2), []);
    assert_eq!(pull(10.45), [(10500, vec![0x80, 60, 0]), (10500, vec![0x90, 62, 80])], "the note-off first");
    assert_eq!((h.play_state(), h.play_cursor().map(|t| (t * 1000.0).round())), (Some(1), Some(450.0)));
    // (at the bar's end, back to its start: a repeat, without a gap)
    assert!(h.play_on_from(0.0, true));
    assert_eq!(pull(11.95), [(12000, vec![0x80, 62, 0]), (12000, vec![0xB0, 1, 20]), (12000, vec![0x90, 60, 80])]);
    assert_eq!(pull(12.1).len(), 0);
    assert_eq!(h.play_cursor().map(|t| (t * 1000.0).round()), Some(100.0));
    // (changed while it plays: what sounds still ends)
    h.select_all(c, false);
    h.set_midi_raw(c, &ev(3840, [0xB0, 123, 0]));
    assert_eq!(pull(12.45), [(12500, vec![0x80, 60, 0])]);
    pull(16.0);
    assert_eq!(h.play_state(), Some(0), "over");
    // (heard: the tracks armed)
    h.midi_out(0x90, 64, 80);
    assert_eq!(pull(17.0), []);
    h.track_value_set(track(&h, 0), "I_RECARM", 1.0);
    h.midi_out(0x90, 64, 80);
    assert_eq!(pull(17.0), [(17000, vec![0x90, 64, 80])]);
    h.played(&[0x90, 65, 70]);
    h.set_clock(Some(17.5));
    assert_eq!((h.midi_in(0), h.midi_in(1).unwrap().0), (Some((1, vec![0x90, 65, 70], -24000)), 0));
}
#[test]
fn curves_and_gradual_tempos_in_steps() {
    let h = FileHost::new(&["A"], 1);
    let c = clip(&h, 0);
    h.cc_insert(c, &cc(0.0, 0));
    h.cc_insert(c, &cc(960.0, 100));
    h.cc_set_shape(c, 0, 1, 0.0);
    h.tempo_set(-1, 0.0, -1, -1.0, 60.0, 0, 0, true);
    h.tempo_set(-1, 2.0, -1, -1.0, 120.0, 0, 0, false);
    let f = smf::read(&h.midi_file()).unwrap().0;
    let v: Vec<(i64, u8)> = f.tracks[1].iter().filter(|e| e.msg[0] == 0xB0).map(|e| (e.tick, e.msg[2])).collect();
    assert!(v.len() > 40 && v.contains(&(480, 50)) && v.windows(2).all(|w| w[0].1 < w[1].1), "{v:?}");
    let t = f.tracks[0].iter().filter(|e| e.msg[1] == 0x51).count();
    assert!(t > 8, "{t}");
}

#[test]
fn a_keyboard_heard_through_the_track_armed() {
    let h = opened();
    h.set_clock(Some(5.0));
    h.played_ago(&[0x90, 65, 70], 0.01);
    assert_eq!((h.pull(0.1), h.midi_in(0).unwrap().2), (vec![], -480), "nothing armed: only taken down, when it was played");
    let t = track(&h, 0);
    for (k, v) in [("I_RECARM", 1.0), ("I_RECMON", 1.0), ("I_RECINPUT", (4096 + (62 << 5)) as f64)] { h.track_value_set(t, k, v); }
    h.played(&[0x80, 65, 0]);
    assert_eq!(h.pull(0.1), vec![], "listening to the editor's own notes only");
    h.track_value_set(t, "I_RECINPUT", (4096 + (63 << 5)) as f64);
    h.played(&[0x90, 67, 70]);
    assert_eq!(h.pull(0.1), vec![Out { at: 5.0, track: t.0 as usize, msg: vec![0x90, 67, 70] }]);
}
