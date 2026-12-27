//! The notation lanes (MIDI_PROFILES.md phase 2 on): a take's store of the score's own CC events, kept beside its MIDI
//! (core/score_core/src/lanes.rs; its format's own tests are its unit tests), reached through the host; what the score
//! reads of a take's CCs (the store's when it's current, else the MIDI's); an edit's CC calls staged and mirrored to the
//! MIDI when it ends; the track's backup for takes split and glued; then what an edit writes as the Link mode and the
//! instrument's profile say, keyswitches and program changes, a profile changed, the Shorten and Repeated notes rules.
mod common;
use common::*;
use std::path::PathBuf;

/// the score's lanes (input.rs's READ_CCS) and the dynamics' (CC11)
const LIST: &str = "11,15,16,18,19,20,24,25,64,102,103,111";
fn text(p: *const std::ffi::c_char) -> Option<String> { (!p.is_null()).then(|| unsafe { std::ffi::CStr::from_ptr(p) }.to_string_lossy().into_owned()) }
/// a take's events as the score reads them: "v1 15@0=3/0"..., sorted
fn lanes_of(v: &Value) -> String {
    let mut o = vec![];
    for (side, ls) in [("v1", &v["lanes"]), ("v2", &v["v2"])] {
        for (cc, l) in ls.as_object().into_iter().flatten() {
            for e in list(l).iter().filter(|e| e["reset"] != true) {
                o.push(format!("{side} {cc}@{}={}/{}{}", num(&e["t"]), num(&e["v"]), num(&e["shape"]), if e["repeated"] == true { "r" } else { "" }));
            }
        }
    }
    o.sort();
    o.join(" ")
}
/// a track's CCs as the score reads them: with the notation lanes (on) or the MIDI's
fn ccs(t: Track, on: bool, wanted: &str) -> String {
    let w = c(wanted);
    let l = c(if on { LIST } else { "" });
    lanes_of(&lua(&text(unsafe { score_ffi::ScoreCore_SourceCcs(t.0, l.as_ptr(), w.as_ptr()) }).expect("no ccs")))
}
fn seed(take: Clip, list: &str) -> i32 { unsafe { score_ffi::ScoreCore_LanesSeed(take.0, c(list).as_ptr()) } }
fn write(take: Clip, events: &str) -> i32 { unsafe { score_ffi::ScoreCore_LanesWrite(take.0, c(&format!("{{\"lanes\":[{LIST}],\"events\":[{events}]}}")).as_ptr()) } }
/// a controller's event as the host takes it
fn host_cc(ppq: f64, cc: i32, v: i32) -> score_host::Cc { score_host::Cc { index: 0, selected: false, muted: false, ppq, chanmsg: 0xB0, chan: 0, msg2: cc, msg3: v, shape: 0, tension: 0.0 } }
/// the profiles read again (a profile saved in MIDI Setup)
fn reread(res: &std::path::Path) { let dirs = c(&format!("\n{}", res.join("ScoreEditor/MIDI Profiles").display())); unsafe { score_ffi::ScoreCore_LanesProfiles(dirs.as_ptr()) } }
fn store(d: &Daw, take: Clip, k: &str) -> String { d.file.clip_get(take, &format!("{EXT}{k}")).unwrap_or_default() }

#[test]
fn a_take_s_store() {
    let _one = alone();
    let it = item(0.0, 4.0, &[n(0, 960, 72), n(960, 1920, 74), n(1920, 3840, 76).chan(1)])
        .ccs(&[cc(0, 15, 3), C { shape: 1, ..cc(0, 11, 70) }, cc(960, 11, 100), C { chan: 1, ..cc(1920, 25, 1) }, cc(1920, 1, 40), cc(2400, 7, 90)]);
    let d = Daw::bare(&project(vec![track("Flute", vec![it]).data("midi_profile", "Sample")]));
    let h = d.file;
    let t = h.track_at(0).unwrap();
    let take = h.track_clips(t)[0];
    let midi_read = ccs(t, false, LIST);
    assert!(midi_read.contains("v1 15@0=3/0") && midi_read.contains("v2 25@1920=1/0") && !midi_read.contains("7@"), "no store: the MIDI read: {midi_read}");

    let stored = { assert_eq!(seed(take, LIST), 4); store(d, take, "lanes") };
    assert!(stored.starts_with("v1 lanes=") && !stored.contains(" 7:") && !stored.contains(" 1:0:1920") && stored.contains("15:0:0:3:0"),
            "seeded from the MIDI through the host: the lanes only, sorted: {stored}");
    assert_eq!(Some(store(d, take, "lanes_hash")), h.midi_hash(take), "...with the MIDI's hash beside it");
    assert_eq!(ccs(t, true, LIST), midi_read, "on, in step with the MIDI: the store read, the same lanes");

    assert_eq!(write(take, "[15,0,0,0,0],[15,0,960,3,0],[11,0,0,70,1],[11,0,960,100,0],[25,1,1920,1,0]"), 1);
    let changed = ccs(t, true, LIST);
    assert!(changed.contains("v1 15@0=0/0") && changed.contains("v1 15@960=3/0"), "a store written apart from the MIDI is what the score reads: {changed}");

    let i = h.ccs(take).iter().position(|c| c.msg2 == 11 && c.ppq == 960.0).unwrap();
    assert!(h.cc_delete(take, i as i32) && h.cc_insert(take, &host_cc(960.0, 11, 90)));
    let now = midi_read.replace("@960=100/", "@960=90/");
    assert_eq!(ccs(t, true, LIST), now, "a MIDI changed since (the piano roll): the store stale, the MIDI read");
    seed(take, LIST);
    assert!(!ccs(t, true, &format!("1,{LIST}")).contains("1@1920"), "a CC outside the notation lanes isn't the score's, wanted or not");
    seed(take, "11");
    assert_eq!(ccs(t, true, LIST), now, "a store holding other lanes (the dynamics source changed): the MIDI read");
    h.clip_set(take, &format!("{EXT}lanes"), "");
    assert_eq!(ccs(t, true, LIST), now, "a take not seeded: the MIDI read");

    assert_eq!(write(take, "x"), 0, "a bad store: not written");
    assert!(text(score_ffi::ScoreCore_Error()).unwrap_or_default().contains("lanes"), "...the error said");
    assert_eq!((text(unsafe { score_ffi::ScoreCore_LanesView(std::ptr::null_mut(), c(LIST).as_ptr()) }).as_deref(), seed(Clip(std::ptr::null_mut()), LIST)),
               (Some("return nil"), -1), "no take: nothing");
}

#[test]
fn an_edit_s_calls_staged() {
    let _one = alone();
    let it = item(0.0, 4.0, &[n(0, 960, 72)]).ccs(&[cc(0, 15, 3), C { shape: 0, ..cc(0, 11, 70) }, cc(960, 11, 100), C { chan: 1, ..cc(1920, 25, 1) }]);
    let d = Daw::bare(&project(vec![track("Flute", vec![it]).data("midi_profile", "Sample")]));
    let h = d.file;
    let take = h.track_clips(h.track_at(0).unwrap())[0];
    seed(take, LIST);
    let l = c(LIST);
    let lane = |cc: i32| lua(&text(unsafe { score_ffi::ScoreCore_LanesLane(take.0, l.as_ptr(), cc, 0) }).unwrap());
    let before = h.ccs(take).len();
    score_ffi::ScoreCore_LanesBegin();
    for e in list(&lane(15)).iter().rev() { assert_eq!(unsafe { score_ffi::ScoreCore_LanesDelete(take.0, l.as_ptr(), num(&e["index"]) as i32) }, 1) }  // (the staccato off)
    assert_eq!(unsafe { score_ffi::ScoreCore_LanesInsert(take.0, l.as_ptr(), c"0 0 480 176 1 25 1".as_ptr()) }, 1);                                 // (an accent on voice 2)
    unsafe { score_ffi::ScoreCore_LanesSort(take.0, l.as_ptr()) };
    let dyn0 = num(&list(&lane(11))[0]["index"]) as i32;
    assert_eq!(unsafe { score_ffi::ScoreCore_LanesSetShape(take.0, l.as_ptr(), dyn0, c"1 0".as_ptr()) }, 1);
    assert_eq!((h.ccs(take).len(), unsafe { score_ffi::ScoreCore_LanesCount(take.0, l.as_ptr()) }), (before, 4), "during the edit the MIDI untouched; its view has the change");
    assert_eq!(score_ffi::ScoreCore_LanesEnd(1), 1);
    let m = h.ccs(take);
    assert!(m.iter().all(|c| c.msg2 != 15) && m.iter().any(|c| (c.ppq, c.msg2, c.msg3, c.chan) == (480.0, 25, 1, 1)) && m.iter().any(|c| c.msg2 == 11 && c.ppq == 0.0 && c.shape == 1),
            "when it ends: mirrored to the MIDI (the staccato off, the accent in, the shape set): {m:?}");
    let stored = store(d, take, "lanes");
    assert!(stored.contains(" 25:1:480:1:0") && !stored.contains(" 15:") && Some(store(d, take, "lanes_hash")) == h.midi_hash(take), "...the store kept, current: {stored}");

    score_ffi::ScoreCore_LanesBegin();
    unsafe { score_ffi::ScoreCore_LanesInsert(take.0, l.as_ptr(), c"0 0 0 176 0 15 3".as_ptr()) };
    let n = h.ccs(take).len();
    assert_eq!((score_ffi::ScoreCore_LanesEnd(0), h.ccs(take).len()), (0, n), "a failed edit: nothing written");
    unsafe { score_ffi::ScoreCore_LanesInsert(take.0, l.as_ptr(), c"0 0 0 176 0 15 3".as_ptr()) };
    assert!(h.ccs(take).iter().any(|c| c.msg2 == 15), "outside an edit: written at once");

    // (a store longer than the host's first buffer, apart from the MIDI, which has none of it: read whole)
    for i in (0..h.ccs(take).len()).rev() { h.cc_delete(take, i as i32); }
    let ev: Vec<String> = (0..4000).map(|i| format!("[11,0,{},{},0]", i * 10, i % 128)).collect();
    assert_eq!(write(take, &ev.join(",")), 1);
    let (long, view) = (store(d, take, "lanes"), list(&lua(&text(unsafe { score_ffi::ScoreCore_LanesView(take.0, l.as_ptr()) }).unwrap())));
    assert!(long.len() > 4096 * 4 && view.len() == 4000, "a long store ({} bytes) read back whole: {}", long.len(), view.len());
    assert_eq!(list(&view[3999])[1..7].iter().map(num).collect::<Vec<_>>(), [39990.0, 0.0, 11.0, (3999 % 128) as f64, 0.0, 1.0], "...the last as written, differing from the MIDI");
}

// ---- the track's backup: takes split and glued with the editor closed (REAPER gives the new takes none of the data) ----

#[test]
fn the_track_s_backup() {
    let _one = alone();
    let notes = [n(0, 480, 60), n(1920, 2400, 62), n(3840, 4320, 64), n(5760, 6240, 65)];
    let d = Daw::bare(&project(vec![track("Oboe", vec![item(0.0, 4.0, &notes).ccs(&[cc(0, 11, 80)])]).data("midi_profile", "Sample")]));
    let h = d.file;
    let t = h.track_at(0).unwrap();
    let a = h.track_clips(t)[0];
    // (as an edit in the Off mode leaves it: what was rendered, the MIDI's, hasn't the staccato)
    assert_eq!(write(a, "[11,0,0,80,0],[15,0,3840,3,0],[15,0,4800,0,0]"), 1);
    h.clip_set(a, &format!("{EXT}lanes_gen"), &format!("v1 lanes={LIST} 11:0:0:80:0"));
    let backup = h.track_get(t, &format!("{EXT}lanes_backup")).unwrap_or_default();
    assert!(backup.starts_with("v1 lanes=") && backup.contains("\nT {") && backup.contains(" 3840:64") && backup.contains(" 15:0:3840:3:0"),
            "a store written: its copy on the track, in project ticks, with its notes: {backup}");
    let track = || ccs(t, true, LIST);
    assert!(track().contains("v1 15@3840=3/0"), "...the score reads the store (the staccato)");

    // (split at 3 quarters, 1.5 s: A keeps its data; B, from there on, has its MIDI from there)
    let item_a = h.items(t).unwrap()[0].id;
    h.item_set(item_a, "D_LENGTH", 1.5);
    set_notes(h, a, &notes[..2]);
    let (_, b) = h.midi_item_new(t, 1.5, 4.0).unwrap();
    set_notes(h, b, &[n(960, 1440, 64), n(2880, 3360, 65)]);
    let split = track();
    assert!(split.contains("v1 15@3840=3/0") && store(d, b, "lanes").contains(" 15:0:960:3:0"),
            "split: the new take adopts its part from the backup (the staccato kept): {split} {}", store(d, b, "lanes"));

    // (glued into one take: both gone, the new one has neither's data)
    let (_, g) = h.midi_item_new(t, 0.0, 4.0).unwrap();
    set_notes(h, g, &notes);
    h.cc_insert(g, &host_cc(0.0, 11, 80));
    d.remove(a);
    d.remove(b);
    let glued = track();
    assert!(glued.contains("v1 15@3840=3/0"), "glued: adopted from the gone takes' entries (the staccato kept): {glued}");
    let entries = h.track_get(t, &format!("{EXT}lanes_backup")).unwrap_or_default().matches("\nT ").count();
    assert_eq!(entries, 1, "...the gone takes' entries dropped, the glued take's kept");

    // (an item put where another was, other notes: nothing adopted)
    let (_, other) = h.midi_item_new(t, 0.0, 4.0).unwrap();
    set_notes(h, other, &[n(0, 480, 70)]);
    d.remove(g);
    assert!(!track().contains("15@") && store(d, other, "lanes").is_empty(), "an unrelated item where one was: its MIDI read, nothing adopted: {}", track());
}

// ---- what an edit writes, by the Link mode and the instrument's profile ----

/// the user's profiles, written in a folder of the test's: their rules by name
fn profiles(name: &str, list: &[(&str, Value)]) -> PathBuf {
    let r = folder(name);
    let dir = r.join("ScoreEditor/MIDI Profiles");
    std::fs::create_dir_all(&dir).unwrap();
    for (p, rules) in list {
        std::fs::write(dir.join(format!("{p}.json")), json!({ "format": "ScoreEditor MIDI profile", "name": p, "version": 1, "rules": rules }).to_string()).unwrap();
    }
    r
}
/// a violin's two selected notes, on a profile (None: none), in a Link mode, the user's profiles there
fn violin(res: &std::path::Path, profile: Option<&str>, link: &str, notes: &[N]) -> Session {
    let mut t = track("Violin", vec![item(0.0, 4.0, notes)]).data("midi_profile_seen", "1");
    if let Some(p) = profile { t = t.data("midi_profile", p) }
    let mut p = project(vec![t]);
    if !link.is_empty() { p = p.setting("link", link) }
    let s = Session::with(p, |w, _| w.resources = res.to_str().unwrap().into());
    s.idle(2);
    s
}
fn two() -> [N; 2] { [n(0, 480, 60).sel(), n(960, 1440, 62).sel()] }
/// a clip's controllers: "19=1"..., sorted
fn midi_ccs(s: &Session) -> String { let mut v: Vec<String> = s.h.ccs(s.clips(0)[0]).iter().filter(|c| c.chanmsg == 0xB0).map(|c| format!("{}={}", c.msg2, c.msg3)).collect(); v.sort(); v.join(" ") }
fn input(s: &Session) -> Value { s.front(); lua(&text(unsafe { score_ffi::ScoreCore_SourceInput(s.track(0).0, c"".as_ptr()) }).unwrap()) }
/// what the core found differing in its reading of the track: "19@0"..., sorted
fn diffs(s: &Session) -> String { s.idle(2); let mut v: Vec<String> = list(&input(s)["diffs"]).iter().map(|d| format!("{}@{}", num(&d["cc"]), num(&d["t"]))).collect(); v.sort(); v.join(" ") }
fn staccato(s: &Session) { s.act("artic", json!({ "name": "staccato", "states": [[15, 3]] })); s.idle(2) }
fn lanes_store(s: &Session) -> String { s.clip_data(0, 0, "lanes") }

#[test]
fn a_slur_written_by_mode_and_profile() {
    let _one = alone();
    let res = profiles("lanes-slur", &[("Strings", json!({ "slur": { "type": "cc", "cc": 68, "value": 127 } }))]);
    for (profile, link, want, what) in [(Some("Sample"), "", "19=0 19=1", "Sample: its CC19"), (None, "", "", "None: nothing in the MIDI"),
                                        (Some("Strings"), "", "68=0 68=127", "a user profile: its rule's controller (CC68)"), (Some("Gone"), "", "", "a profile not found: nothing"),
                                        (Some("Sample"), "off", "", "Off: the MIDI untouched"), (Some("Sample"), "pull", "", "Pull: the MIDI untouched"), (Some("Sample"), "push", "19=0 19=1", "Push: written")] {
        let s = violin(&res, profile, link, &two());
        s.act("slur", json!({}));
        s.idle(2);
        assert_eq!(midi_ccs(&s), want, "{what}");
        assert!(lanes_store(&s).contains(" 19:0:0:1:0"), "{what}: the slur in the score: {}", lanes_store(&s));
        if profile == Some("Sample") && link.is_empty() { assert_eq!(s.h.undo_flags() & 1, 1, "an edit keeping notation lanes: its undo point keeps the tracks too") }
    }
}

#[test]
fn a_marking_drawn_in_the_piano_roll() {
    let _one = alone();
    let res = profiles("lanes-drawn", &[("Strings", json!({ "slur": { "type": "cc", "cc": 68, "value": 127 }, "staccato": { "type": "cc", "cc": 32, "value": 1 } })),
                                         ("Sforz", json!({ "slur": { "type": "cc", "cc": 68, "value": 127 }, "accent": { "type": "cc", "cc": 40, "value": 1 }, "sfz": { "type": "cc", "cc": 40, "value": 2 } }))]);
    let drawn = |profile: &str, link: &str, cc: (i32, i32)| {
        let s = violin(&res, Some(profile), "", &two());
        s.act("slur", json!({}));                   // (an edit first: the take has its store and snapshot)
        s.h.setting_set("ScoreEditor", "link", link);
        s.h.cc_insert(s.clips(0)[0], &host_cc(960.0, cc.0, cc.1));
        s.idle(3);
        (ccs(s.track(0), true, LIST), s.clip_data(0, 0, "custom_marks"))
    };
    for (link, want, what) in [("", true, "Bidirectional"), ("pull", true, "Pull"), ("push", false, "Push"), ("off", false, "Off")] {
        let got = drawn("Strings", link, (32, 1)).0;
        assert_eq!(got.contains("v1 15@960=3/0"), want, "{what}: a staccato drawn in the piano roll (the profile's CC32): {got}");
    }
    let (got, marks) = drawn("Sforz", "", (40, 2));
    assert!(got.contains("v1 25@960=8/0") && marks.contains("960.000|") && marks.contains("|sfz|sfz"), "a profile's sfz drawn: an accent with the sfz marking: {got} {marks}");
    let (got, marks) = drawn("Sforz", "", (40, 1));
    assert!(got.contains("v1 25@960=8/0") && marks.is_empty(), "...its accent: an accent alone: {got} {marks:?}");
}

/// what the editor said of a Push or a Pull
fn said_of(s: &Session) -> String { [s.notice(), s.said(), s.message()].into_iter().flatten().find(|t| t.contains(" MIDI: ")).unwrap_or_default() }

#[test]
fn push_and_pull_for_markings() {
    let _one = alone();
    let res = profiles("lanes-push", &[]);
    let s = violin(&res, Some("Sample"), "off", &two());
    s.act("slur", json!({}));
    let off = diffs(&s);
    assert!(off.starts_with("19@") && off.matches("19@").count() == 2 && midi_ccs(&s).is_empty(), "Off: a slur added in the score, not in the MIDI, differs: {off}");
    s.act("push", json!({ "say": true }));
    assert!(midi_ccs(&s) == "19=0 19=1" && said_of(&s).contains(" marking(s) played as written again") && diffs(&s).is_empty(),
            "Push to MIDI on the selected notes (in Off): the slur written, nothing differs: {} {:?}", midi_ccs(&s), said_of(&s));
    s.h.setting_set("ScoreEditor", "link", "push");
    let take = s.clips(0)[0];
    let i = s.h.ccs(take).iter().position(|c| c.msg2 == 19 && c.msg3 == 1).unwrap();
    let was = s.h.ccs(take)[i].clone();
    s.h.cc_delete(take, i as i32);
    s.h.cc_insert(take, &score_host::Cc { msg3: 5, ..was });        // (changed by hand)
    let push = diffs(&s);
    assert!(push.starts_with("19@") && push.matches("19@").count() == 1 && lanes_store(&s).contains("19:0:0:1:0"), "Push: changed by hand, it differs; the score keeps its own: {push}");
    s.act("pull", json!({ "say": true }));
    let said = said_of(&s);
    assert!(lanes_store(&s).contains("19:0:0:5:0") && said.contains("2 selected note(s)") && said.contains(", 1 marking(s) the MIDI's.") && diffs(&s).is_empty(),
            "Pull from MIDI: the score takes the hand's value, nothing differs: {} {said:?}", lanes_store(&s));
}

#[test]
fn legato_drawn_then_pulled() {
    let _one = alone();
    let res = profiles("lanes-legato", &[]);
    let s = violin(&res, Some("Sample"), "push", &two());
    let take = s.clips(0)[0];
    write(take, "");
    s.idle(2);
    s.act("pull", json!({}));                     // (its written layer there already, as in a project)
    s.idle(2);
    for (t, v) in [(0.0, 1), (1439.0, 0)] { s.h.cc_insert(take, &host_cc(t, 19, v)); }
    s.idle(3);
    let slur_on = |s: &Session| list(&input(s)["input"]["cc"]["19"]).iter().any(|e| num(&e["v"]) != 0.0 && e["reset"] != true);
    assert!(!slur_on(&s), "Push: legato drawn in the piano roll isn't the score's: {}", input(&s)["input"]["cc"]);
    s.act("pull", json!({}));
    s.idle(2);
    assert!(slur_on(&s), "...Pull from MIDI on its notes: the slur read into the score");
}

#[test]
fn notes_under_the_link_mode() {
    let _one = alone();
    let res = profiles("lanes-notes", &[("Strings", json!({ "slur": { "type": "cc", "cc": 68, "value": 127 }, "staccato": { "type": "cc", "cc": 32, "value": 1 } }))]);
    let notes = [n(0, 960, 60).sel().vel(100), n(960, 1920, 62).sel().vel(100)];
    let case = |profile: Option<&str>, link: &str, f: &dyn Fn(&Session)| {
        let s = violin(&res, profile, link, &notes);
        f(&s);
        s.idle(2);
        let midi: Vec<String> = s.notes().iter().map(|n| format!("{}-{}", n.s, n.e)).collect();
        (midi.join(" "), s.clip_data(0, 0, "layer"), midi_ccs(&s))
    };
    let shorter = |s: &Session| {               // (a rest put in its second half)
        for (k, v) in [("input", json!(true)), ("caret", json!(480)), ("caret_staff", json!(1)), ("dur", json!(480)), ("dots", json!(0)), ("tuplet", Value::Null), ("voice", Value::Null), ("grace_next", json!(false))] { s.set(k, v) }
        s.act("rest", json!({}));
    };
    let (midi, layer, _) = case(Some("Sample"), "off", &shorter);
    assert!(midi == "0-960 960-1920" && layer.contains("0:60:480"), "Off: a note cut by a rest: the written layer has it, the MIDI's notes keep their lengths: {midi} {layer}");
    let (midi, layer, _) = case(Some("Sample"), "", &shorter);
    assert!(midi.starts_with("0-480") && layer.contains("0:60:480"), "Bidirectional: written to the MIDI too: {midi} {layer}");
    let (midi, _, ccs) = case(Some("Sample"), "", &staccato);
    assert!(midi.starts_with("0-480") && ccs.contains("15=3"), "Sample: a staccato note played shorter: {midi} {ccs}");
    let (midi, _, ccs) = case(Some("Strings"), "", &staccato);
    assert!(midi == "0-960 960-1920" && ccs.contains("32=1") && !ccs.contains("15="), "a user profile: the staccato's rule (CC32), its notes as written: {midi} {ccs}");
    let (midi, _, ccs) = case(None, "", &staccato);
    assert!(midi == "0-960 960-1920" && ccs.is_empty(), "None: nothing written, the notes as written: {midi} {ccs}");

    let longer = |by: i64| move |s: &Session| s.piano_roll(0, |n| n[0].e += by);
    for (link, by, want, what) in [("", 480, true, "Bidirectional: a MIDI note made longer by an 8th"), ("pull", 480, true, "Pull: the same"), ("push", 480, false, "Push: not"),
                                   ("off", 480, false, "Off: not"), ("", 50, false, "Bidirectional, rounding to the same 32nd (50 ticks): performance, not")] {
        let (_, layer, _) = case(Some("Sample"), link, &longer(by));
        let got = if want { format!("0:60:{}", ((960 + by) as f64 / 120.0).round() as i64 * 120) } else { "0:60:960".into() };
        assert!(layer.contains(&got), "{what}: {layer}");
    }
    let (midi, layer, _) = case(Some("Sample"), "", &longer(-620));
    assert!(layer.contains("0:60:360:") && midi.starts_with("0-340"), "Bidirectional: a quarter made 340 long in the MIDI is a dotted 8th in the score: {midi} {layer}");
    let open = |s: &Session| { s.daw.editor.set(Some(s.clips(0)[0])); s.piano_roll(0, |n| n[0].e += 480); s.idle(2); s.daw.editor.set(None) };
    let (_, layer, _) = case(Some("Sample"), "", &open);
    assert!(layer.contains("0:60:1440"), "Bidirectional: made longer with the MIDI editor still open: reaches the score live: {layer}");
    let (_, layer, _) = case(Some("Sample"), "push", &open);
    assert!(layer.contains("0:60:960"), "Push: the open take left until the MIDI editor closes: {layer}");
}

#[test]
fn markings_no_profile_plays() {
    let _one = alone();
    let res = profiles("lanes-warn", &[]);
    let warn = |profile: Option<&str>, slur: bool| {
        let s = violin(&res, profile, "", &two());
        if slur { s.act("slur", json!({})); s.idle(2) }
        input(&s)["no_profile"] == true
    };
    assert_eq!([warn(None, true), warn(Some("Sample"), true), warn(None, false)], [true, false, false],
               "a reading says an instrument on None has markings; not one on Sample, nor one without markings");
}

// ---- keyswitches and program changes ----

fn keys_res(name: &str) -> PathBuf {
    profiles(name, &[("Keys", json!({ "staccato": { "type": "keyswitch", "note": 24 }, "ord": { "type": "keyswitch", "note": 23 } })),
                     ("Programs", json!({ "staccato": { "type": "program", "program": 2 }, "ord": { "type": "program", "program": 1 } })),
                     ("Short", json!({ "staccato": { "type": "shorten", "length": 60 } }))])
}
fn pitches_at(s: &Session) -> String { let mut v: Vec<String> = s.notes().iter().map(|n| format!("{}@{}", n.p, n.s)).collect(); v.sort(); v.join(" ") }
fn shown_pitches(s: &Session) -> String { s.idle(2); let mut v: Vec<String> = list(&input(s)["input"]["notes"]).iter().map(|n| num(&n["p"]).to_string()).collect(); v.sort(); v.join(" ") }
/// the keyswitches written: "ord@0 stacc@1919"...
fn ks_list(s: &Session) -> String {
    let mut o: Vec<(i64, i32)> = s.notes().iter().filter(|n| [23, 24].contains(&n.p)).map(|n| (n.s, n.p)).collect();
    o.sort();
    o.iter().map(|(t, p)| format!("{}@{t}", if *p == 23 { "ord" } else { "stacc" })).collect::<Vec<_>>().join(" ")
}

#[test]
fn keyswitches() {
    let _one = alone();
    let res = keys_res("lanes-keys");
    let ks_case = |link: &str| {
        let s = violin(&res, Some("Keys"), link, &[n(0, 480, 60).sel(), n(960, 1440, 62)]);
        staccato(&s);
        s
    };
    let s = ks_case("");
    let flagged = s.clip_data(0, 0, "ksnotes");
    let midi = pitches_at(&s);
    assert!(midi.contains("24@") && midi.contains("23@") && flagged.matches(':').count() == 2 && flagged.contains(":24") && flagged.contains(":23"),
            "Bidirectional: a staccato's keyswitch (C1) before its note, ord. (B0) where it ends, flagged the editor's: {midi} {flagged}");
    assert_eq!(shown_pitches(&s), "60 62", "...the keyswitches aren't the score's notes");
    let s = ks_case("off");
    assert!(!pitches_at(&s).contains("24@") && s.clip_data(0, 0, "ksnotes").is_empty(), "Off: no keyswitch written");
    s.piano_roll(0, |v| v.push(n(1920, 1940, 24)));
    assert_eq!(shown_pitches(&s), "60 62", "...a note on the keyswitch's pitch drawn by hand: left out of the score too");

    // (read back: the staccato's C1 deleted in the piano roll, or one drawn by hand)
    let after = |link: &str, f: &dyn Fn(&mut Vec<N>)| {
        let s = ks_case("");
        s.h.setting_set("ScoreEditor", "link", link);
        s.piano_roll(0, |v| f(v));
        let d = diffs(&s);
        (lanes_store(&s), d)
    };
    let del_c1 = |v: &mut Vec<N>| v.retain(|n| n.p != 24);
    let (store, d) = after("push", &del_c1);
    assert!(store.contains(":3:0") && d.contains("15@"), "Push: the keyswitch deleted in the MIDI: the score keeps the staccato, and it differs: {store} {d}");
    let (store, _) = after("", &del_c1);
    assert!(!store.contains(" 15:0:0:3:0"), "Bidirectional: the keyswitch deleted takes the staccato out: {store}");
    let (store, _) = after("", &|v| v.push(n(959, 979, 24)));
    assert!(store.contains(" 15:0:959:3:0"), "Bidirectional: C1 drawn before the second note: a staccato there: {store}");
}

#[test]
fn keyswitches_follow_the_notes() {
    let _one = alone();
    let res = keys_res("lanes-follow");
    let notes: Vec<N> = (0..8).map(|k| N { sel: [2, 3, 6, 7].contains(&k), ..n(k * Q, (k + 1) * Q, 60 + k as i32) }).collect();
    let s = Session::with(project(vec![track("Clarinet", vec![item(0.0, 8.0, &notes)]).data("midi_profile", "Keys").data("midi_profile_seen", "1")]),
                          |w, _| w.resources = res.to_str().unwrap().into());
    s.idle(2);
    staccato(&s);
    assert_eq!(ks_list(&s), "ord@0 stacc@1919 ord@3839 stacc@5759", "ord. before the 1st, staccato before the 3rd and 7th (none before the repeats), ord. before the 5th");
    let v: Vec<N> = s.notes().into_iter().map(|x| if [23, 24].contains(&x.p) { x } else { N { sel: x.s == 1920 || x.s == 2880, ..x } }).collect();
    s.set_notes(0, 0, &v);
    s.idle(3);
    s.act("artic", json!({ "name": "clear articulations", "states": [[15, 0], [24, 0], [25, 0]] }));
    s.idle(2);
    assert_eq!(ks_list(&s), "ord@0 stacc@5759", "...the 1st bar's staccatos cleared: their keyswitch gone, no extra ord.");
    for (k, v) in [("input", json!(true)), ("caret", json!(8 * Q)), ("caret_staff", json!(1)), ("dur", json!(Q)), ("dots", json!(0)), ("last_pitch", json!(71)), ("tuplet", Value::Null), ("voice", Value::Null), ("grace_next", json!(false))] { s.set(k, v) }
    s.act("letter", json!({ "letter": "b", "pitch": 71 }));
    s.idle(2);
    assert_eq!(ks_list(&s), "ord@0 stacc@5759 ord@7679", "...an ordinary note entered after the staccatos: ord. before it");
}

#[test]
fn a_rule_set_after_the_core_read_the_profile() {
    let _one = alone();
    let res = profiles("lanes-fresh", &[("Fresh", json!({}))]);
    let s = Session::with(project(vec![track("Clarinet", vec![item(0.0, 4.0, &[n(0, Q, 60), n(Q, 2 * Q, 62).sel()])]).data("midi_profile", "Fresh").data("midi_profile_seen", "1")]),
                          |w, _| w.resources = res.to_str().unwrap().into());
    s.idle(2);                                   // (the core reads "Fresh": every rule None)
    std::fs::write(res.join("ScoreEditor/MIDI Profiles/Fresh.json"), json!({ "format": "ScoreEditor MIDI profile", "name": "Fresh", "version": 1,
        "rules": { "staccato": { "type": "keyswitch", "note": 24, "velocity": 100, "channel": 1 }, "ord": { "type": "keyswitch", "note": 23, "velocity": 100, "channel": 1 } } }).to_string()).unwrap();
    reread(&res);
    staccato(&s);
    assert!(pitches_at(&s).contains("24@"), "a rule set after the core read the profile: seen (the keyswitch written): {}", pitches_at(&s));
}

#[test]
fn program_changes_and_a_profile_changed() {
    let _one = alone();
    let res = keys_res("lanes-programs");
    let notes: Vec<N> = (0..4).map(|k| N { sel: k == 1 || k == 2, ..n(k * Q, (k + 1) * Q, 60 + k as i32) }).collect();
    let s = Session::with(project(vec![track("Oboe", vec![item(0.0, 4.0, &notes)]).data("midi_profile", "Programs").data("midi_profile_seen", "1")]),
                          |w, _| w.resources = res.to_str().unwrap().into());
    s.idle(2);
    staccato(&s);
    let now = |s: &Session| {
        let mut o: Vec<String> = s.h.ccs(s.clips(0)[0]).iter().filter(|c| c.chanmsg == 0xC0).map(|c| format!("P{}@{}", c.msg2 + 1, c.ppq)).collect();
        o.extend(s.notes().iter().filter(|n| [23, 24].contains(&n.p)).map(|n| format!("{}@{}", if n.p == 23 { "ord" } else { "stacc" }, n.s)));
        o.sort();
        o.join(" ")
    };
    assert_eq!(now(&s), "P1@0 P1@2879 P2@959", "program change rules: program 1 before the 1st note, 2 before the staccatos, 1 after");
    assert_eq!(shown_pitches(&s), "60 61 62 63", "...the score's notes all there (a program change isn't a note)");
    let steps = s.undo().len();
    s.h.track_set(s.track(0), &format!("{EXT}midi_profile"), "Keys");
    s.act("profile_changed", json!({ "tracks": [0] }));
    assert_eq!(now(&s), "ord@0 ord@2879 stacc@959", "a profile changed (programs to keyswitches): rendered at once, no edit of its own");
    s.h.track_set(s.track(0), &format!("{EXT}midi_profile"), "");
    s.act("profile_changed", json!({ "tracks": [0] }));
    assert_eq!(now(&s), "", "...then None: neither");
    assert_eq!(s.undo().len() - steps, 2, "...each one undo step");
}

#[test]
fn the_link_mode_a_setting_of_the_user_s() {
    let _one = alone();
    let s = Session::new(scale_of_two());
    let dirty = s.h.unsaved();
    s.act("link_menu", json!({ "picked": 2, "shown": false }));     // (its menu's items: Off, Push, Pull, Bidirectional)
    assert_eq!((s.setting("link"), s.h.unsaved()), ("push".to_string(), dirty), "a setting kept across sessions, the project not marked changed");
}
fn scale_of_two() -> Project { flute(4.0, &[n(0, Q, 60), n(Q, 2 * Q, 62)]) }

#[test]
fn shorten() {
    let _one = alone();
    let res = keys_res("lanes-shorten");
    let len = |profile: &str| {
        let s = Session::with(project(vec![track("Horn", vec![item(0.0, 4.0, &[n(0, Q, 60).sel(), n(Q, 2 * Q, 62)])]).data("midi_profile", profile).data("midi_profile_seen", "1")]),
                              |w, _| w.resources = res.to_str().unwrap().into());
        s.idle(2);
        staccato(&s);
        s.notes().iter().find(|n| n.p == 60).map(|n| n.e - n.s).unwrap()
    };
    assert_eq!(["Short", "Keys", "Sample"].map(len), [576, 960, 480], "a staccato quarter played 60% on Shorten; as written with a keyswitch; half on Sample");

    // (the staccato's rule switched from a keyswitch to Shorten in MIDI Setup: its notes shortened at once; back: as written)
    let file = res.join("ScoreEditor/MIDI Profiles/Switch.json");
    let rule = |r: Value| std::fs::write(&file, json!({ "format": "ScoreEditor MIDI profile", "name": "Switch", "version": 1, "rules": { "staccato": r } }).to_string()).unwrap();
    let ks = json!({ "type": "keyswitch", "note": 24, "velocity": 100, "channel": 1 });
    rule(ks.clone());
    let s = Session::with(project(vec![track("Horn", vec![item(0.0, 4.0, &[n(0, Q, 60).sel(), n(Q, 2 * Q, 62)])]).data("midi_profile", "Switch").data("midi_profile_seen", "1")]),
                          |w, _| w.resources = res.to_str().unwrap().into());
    s.idle(2);
    staccato(&s);
    let len = |s: &Session| s.notes().iter().find(|n| n.p == 60).map(|n| n.e - n.s).unwrap();
    let first = len(&s);
    rule(json!({ "type": "shorten", "length": 60 }));
    reread(&res);
    s.act("profile_changed", json!({ "tracks": [0] }));
    let short = len(&s);
    rule(ks);
    reread(&res);
    s.act("profile_changed", json!({ "tracks": [0] }));
    assert_eq!((first, short, len(&s)), (960, 576, 960), "switched to Shorten: shortened at once; back to a keyswitch: as written");
}

#[test]
fn repeated_notes() {
    let _one = alone();
    let res = folder("lanes-trem");
    let dir = res.join("ScoreEditor/MIDI Profiles");
    std::fs::create_dir_all(&dir).unwrap();
    let rule = |unmeasured: &str| std::fs::write(dir.join("Trem.json"), json!({ "format": "ScoreEditor MIDI profile", "name": "Trem", "version": 1,
        "rules": { "tremolo_1": { "type": "repeat", "rate": "8ths" }, "tremolo_2": { "type": "repeat", "rate": "16ths" }, "tremolo_unmeasured": if unmeasured.is_empty() { json!({ "type": "none" }) } else { json!({ "type": "repeat", "rate": unmeasured }) } } }).to_string()).unwrap();
    rule("unmeasured");
    let notes = |s: &Session| { let mut v: Vec<(i64, i64, i32)> = s.notes().iter().map(|n| (n.s, n.e, n.p)).collect(); v.sort(); v.iter().map(|n| format!("{}-{}:{}", n.0, n.1, n.2)).collect::<Vec<_>>().join(" ") };
    let on = |list: &[N]| {
        let s = Session::with(project(vec![track("Violin", vec![item(0.0, 4.0, list)]).data("midi_profile", "Trem").data("midi_profile_seen", "1")]),
                              |w, _| w.resources = res.to_str().unwrap().into());
        s.idle(2);
        s
    };
    let s = on(&[n(0, Q, 60).sel(), n(Q, 2 * Q, 62)]);
    let trem = |v: i32| { s.act("artic", json!({ "name": "tremolo", "states": [[102, v]] })); s.idle(2) };
    trem(1);
    assert!(notes(&s) == "0-479:60 480-960:60 960-1920:62" && s.clip_data(0, 0, "ornnotes").contains("480:60"),
            "a tremolo of one stroke: 8ths, the second the editor's own; the next note as it was: {} {}", notes(&s), s.clip_data(0, 0, "ornnotes"));
    trem(3);
    assert_eq!(s.notes().len(), 9, "unmeasured at 120: 32nds, 16 a second");
    rule("");
    reread(&res);
    s.act("profile_changed", json!({ "tracks": [0] }));
    assert_eq!(notes(&s), "0-960:60 960-1920:62", "the rule taken away: the note as written");
    trem(2);
    trem(0);
    assert_eq!(notes(&s), "0-960:60 960-1920:62", "...another tremolo taken off: too");
    drop(s);
    let s = on(&[n(0, 480, 60).sel(), n(480, Q, 64), n(Q, 2 * Q, 62)]);
    s.act("state", json!({ "name": "tremolo", "cc": 102, "value": 5 }));
    s.idle(2);
    assert_eq!(notes(&s), "0-480:60 480-719:64 720-960:60 960-1920:62", "fingered: the two notes in turn, 16ths, no other note touched");
}
