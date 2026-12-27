//! Drum sets (ROADMAP 191): the drums written where General MIDI's go, their heads and signs; put in by clicks and
//! letters; moved from drum to drum; their note's menu (another drum, the MIDI note written otherwise, kept with the
//! track); hands and feet in two voices; MusicXML out and in; ghost notes; a kit in the MIDI profile (MIDI Setup's
//! Drum map); undone.
mod common;
use common::draw::Op;
use common::*;
use std::path::{Path, PathBuf};

const PAGE_DOWN: i64 = 1_885_824_110;

/// the drums' glyphs the tests know
fn kind(g: &str) -> Option<&'static str> {
    Some(match g {
        "\u{e0a4}" => "black", "\u{e0a9}" => "x", "\u{e0db}" => "diamond", "\u{e0d9}" => "half diamond", "\u{e0be}" => "triangle", "\u{e0b3}" => "circle x",
        "\u{e5e7}" => "open", _ => return None,
    })
}
fn kit(notes: &[(i64, i64, i32, i32)]) -> Project {
    let ns: Vec<N> = notes.iter().map(|&(a, b, p, c)| n(a, b, p).vel(100).chan(c)).collect();
    project(vec![track("Drum Kit", vec![item(0.0, 8.0, &ns)])])
}
fn session(p: Project) -> Session { let s = Session::new(p); s.idle(3); s }
/// the drums' glyphs, left to right, top to bottom: (kind, middle x, y)
fn drawn(s: &Session) -> Vec<(&'static str, f64, f64)> {
    let mut g: Vec<(&str, f64, f64)> = s.ops().iter().filter(|o| o.is_music() && !o.over && o.x > 60.0).filter_map(|o: &Op| { let c = o.center(); Some((kind(&o.s)?, c.0, c.1)) }).collect();
    g.sort_by(|a, b| ((a.1 / 8.0).round() as i64, a.2).partial_cmp(&((b.1 / 8.0).round() as i64, b.2)).unwrap());
    g
}
fn kinds(g: &[(&'static str, f64, f64)]) -> Vec<&'static str> { g.iter().map(|x| x.0).collect() }
fn act(s: &Session, name: &str, facts: Value) -> Vec<String> { let n = s.undo().len(); s.act(name, facts); s.idle(2); s.undo()[n..].to_vec() }
/// (start, pitch, channel), as kept
fn midi(s: &Session) -> Vec<(i64, i32, i32)> { s.notes_of(0).iter().map(|n| (n.s, n.p, n.chan)).collect() }
fn sorted(mut v: Vec<(i64, i32, i32)>) -> Vec<(i64, i32, i32)> { v.sort(); v }
/// the notes' velocities, in time order
fn vels(s: &Session) -> Vec<i32> { let mut v: Vec<(i64, i32)> = s.notes_of(0).iter().map(|n| (n.s, n.vel)).collect(); v.sort(); v.iter().map(|x| x.1).collect() }
fn kept(s: &Session) -> String { s.track_data(0, "drum_map") }
fn spelled(s: &Session) -> String { s.clip_data(0, 0, "spell") }
/// the menu of the note there: its text; an item of it picked, the first with this leaf after one that says `after`
fn menu(s: &Session, at: P, pick: Option<(&str, &str)>) -> String {
    let text = s.menu_text(at);
    let Some((after, leaf)) = pick else { return text };
    let items = menu_items(&text);
    let from = items.iter().position(|(p, _)| p.contains(after)).unwrap_or_else(|| panic!("no {after} in {text}"));
    let k = items.iter().enumerate().skip(from).find(|(_, (p, _))| p.rsplit('>').next() == Some(leaf)).unwrap_or_else(|| panic!("no {leaf} in {text}")).0;
    s.menu(at, Pick::At(k + 1));
    s.idle(2);
    text
}
/// exported: the Export panel opened, Export... in this format, the file typed
fn export(s: &Session, to: &Path, fmt: &str) {
    s.type_in(to.to_str().unwrap());
    s.tab_menu("score", "Export");
    s.act("export_go", json!({ "fmt": fmt }));
    s.win(|w| w.input = None)
}
/// a project with nothing in it, a file imported
fn imported(file: &Path) -> Session {
    let s = session(project(vec![]));
    s.act("import_from", json!({ "path": file.to_str().unwrap() }));
    s.idle(3);
    s
}

const Q: i64 = 960;
/// a bar of rock
fn rock() -> Vec<(i64, i64, i32, i32)> {
    let mut v: Vec<_> = (0..8).map(|i| (i * 480, i * 480 + 480, if i == 7 { 46 } else { 42 }, 0)).collect();
    v.extend([(0, Q, 36, 0), (Q, 2 * Q, 38, 0), (2 * Q, 3 * Q, 36, 0), (3 * Q, 4 * Q, 38, 0)]);
    v
}
/// then crash with a kick, ride bell, side stick, a half-note ride; a tom fill; a cowbell, a pedal hi-hat
fn more() -> Vec<(i64, i64, i32, i32)> {
    let mut v = vec![(4 * Q, 5 * Q, 49, 0), (4 * Q, 5 * Q, 36, 0), (5 * Q, 5 * Q + Q / 2, 53, 0), (5 * Q + Q / 2, 6 * Q, 37, 0), (6 * Q, 8 * Q, 51, 0)];
    v.extend([50, 50, 48, 48, 45, 45, 43, 41].iter().enumerate().map(|(i, &p)| (8 * Q + i as i64 * 240, 8 * Q + i as i64 * 240 + 240, p, 0)));
    v.extend([(10 * Q, 11 * Q, 56, 0), (11 * Q, 12 * Q, 44, 0)]);
    v
}
fn rock_and_more() -> Vec<(i64, i64, i32, i32)> { let mut v = rock(); v.extend(more()); v }
/// from the hi-hat's place to the kick's: 8 places
fn space_of(g: &[(&str, f64, f64)]) -> f64 { (g[1].2 - g[0].2) / 4.0 }

#[test]
fn written_where_general_midi_has_them() {
    let _one = alone();
    let dir = folder("drums-written");
    let s = session(kit(&rock_and_more()));
    let g = drawn(&s);
    let k = kinds(&g);
    assert!(k[..13].iter().filter(|x| **x == "x").count() == 8 && k.iter().filter(|x| **x == "open").count() == 1 && k[..2] == ["x", "black"],
            "a rock bar: the hi-hats x, the open one's o, the kick and snare round: {k:?}");
    assert_eq!(["diamond", "half diamond", "triangle"].map(|w| k.iter().filter(|x| **x == w).count()), [1, 1, 1], "a diamond for the bell and the half-note ride, a triangle for the cowbell: {k:?}");
    let space = space_of(&g);
    let snare = g.iter().find(|x| x.0 == "black" && x.1 > g[1].1 + 5.0).unwrap();
    assert!(((snare.2 - g[0].2) / space - 2.0).abs() < 0.1, "the snare in the third space: {snare:?} {:?} {space}", g[0]);
    export(&s, &dir.join("drums"), "svg");
    let svgs: Vec<PathBuf> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.file_name().unwrap().to_str().unwrap().starts_with("drums") && p.extension().is_some_and(|e| e == "svg")).collect();
    assert_eq!(svgs.len(), 1, "drawn in an exported page too");
}

#[test]
fn put_in_and_moved() {
    let _one = alone();
    let s = session(kit(&[(0, Q, 38, 0)]));
    let g = drawn(&s);
    s.click((g[0].1, g[0].2));
    s.idle(2);
    let steps = act(&s, "steps", json!({ "by": 1 }));
    assert!(steps == ["move notes"] && midi(&s)[0].1 == 48, "a snare a place up: the next drum, a tom: {steps:?} {:?}", midi(&s));
    act(&s, "steps", json!({ "by": -3 }));
    assert_eq!(midi(&s)[0].1, 43, "three places down: the floor tom");
    assert!(act(&s, "accidental", json!({ "alter": 1 })).is_empty() && midi(&s)[0].1 == 43, "no accidental on a drum");
    drop(s);

    let s = session(kit(&[(0, Q, 38, 0)]));
    let g = drawn(&s);
    let space = s.space();
    s.drag((g[0].1, g[0].2), (g[0].1, g[0].2 - 2.0 * space));
    s.idle(2);
    assert_eq!(midi(&s)[0].1, 42, "dragged two spaces up: onto the hi-hat");
    act(&s, "input", json!({}));
    for l in ["f", "c", "g", "a"] { act(&s, "letter", json!({ "letter": l })); }
    let got = sorted(midi(&s));
    assert_eq!(got[got.len() - 4..].iter().map(|n| n.1).collect::<Vec<_>>(), [36, 38, 42, 49], "letters: the kick, the snare, the hi-hat, the crash: {got:?}");
}

#[test]
fn the_note_s_menu() {
    let _one = alone();
    let s = session(kit(&[(0, Q, 24, 0), (Q, 2 * Q, 42, 0), (2 * Q, 3 * Q, 42, 0)]));
    let g = drawn(&s);
    let text = menu(&s, (g[0].1, g[0].2), Some(("Write MIDI note 24 as", "Bass drum")));
    assert!(text.starts_with(">Drum: MIDI note 24|") && !text.contains("Alterations") && !text.contains("Respell"), "a note's menu: its drum, no accidentals: {text}");
    assert!(kept(&s) == "24:1:o:f:-:36" && midi(&s)[0].1 == 24, "a MIDI note written as the kick, kept with the track: {}", kept(&s));
    let g = drawn(&s);
    menu(&s, (g[1].1, g[1].2), Some(("Notehead", "Diamond")));
    let g = drawn(&s);
    assert_eq!(kinds(&g), ["black", "diamond", "diamond"], "every closed hi-hat a diamond: {}", kept(&s));
    menu(&s, (g[2].1, g[2].2), Some(("Change the selected notes to", "Bass drum")));
    assert_eq!(midi(&s).iter().map(|n| n.1).collect::<Vec<_>>(), [24, 42, 24], "one note changed to the kick: the MIDI note that plays it here");
    s.keys(&[26, 26, 26]);
    s.idle(2);
    assert_eq!(kept(&s), "", "undone: the map as General MIDI has it");
    assert_eq!(midi(&s).iter().map(|n| n.1).collect::<Vec<_>>(), [24, 42, 42], "...and the note as it was");
}

#[test]
fn a_track_with_nothing_on_it() {
    let _one = alone();
    let s = session(project(vec![track("Flute", vec![item(0.0, 8.0, &[n(0, Q, 72)])]), track("Band", vec![]), track("Drums", vec![]).within(1), track("Oboe", vec![]).data("hidden", "1")]));
    let names: Vec<Op> = s.texts().into_iter().filter(|o| !o.over && ["Flute", "Band", "Drums", "Oboe"].contains(&o.s.as_str())).collect();
    let mut said: Vec<&str> = names.iter().map(|o| o.s.as_str()).collect();
    said.sort();
    said.dedup();
    assert_eq!(said, ["Drums", "Flute"], "an empty track is a staff; a folder and a hidden track aren't");
    let drums = names.iter().find(|o| o.s == "Drums").unwrap();
    s.keys(&['n' as i64]);
    s.click((s.heads()[0].0, drums.y + drums.size / 2.0 - s.space() / 2.0));
    s.idle(2);
    assert_eq!(s.notes_of(2).first().map(|n| n.p), Some(38), "a click there puts a snare in, its item made");
}

#[test]
fn hands_and_feet_in_two_voices() {
    let _one = alone();
    let dir = folder("drums-voices");
    let s = session(kit(&rock()));
    let steps = act(&s, "drum_voices", json!({ "staff": 1, "two": true }));
    let feet: std::collections::HashSet<i32> = midi(&s).iter().filter(|n| n.2 == 1).map(|n| n.1).collect();
    assert!(steps == ["drums in two voices"] && feet == [36].into() && midi(&s).iter().map(|n| n.2).sum::<i32>() == 2, "hands and feet in two voices: {steps:?} {:?}", midi(&s));
    export(&s, &dir.join("voices"), "svg");
    act(&s, "drum_voices", json!({ "staff": 1, "two": false }));
    assert!(midi(&s).iter().all(|n| n.2 == 0), "...and all in one again");
}

#[test]
fn musicxml() {
    let _one = alone();
    let dir = folder("drums-xml");
    let s = session(kit(&rock_and_more()));
    let before: Vec<(i64, i32)> = { let mut v: Vec<_> = midi(&s).iter().map(|n| (n.0, n.1)).collect(); v.sort(); v };
    export(&s, &dir.join("drums"), "musicxml");
    drop(s);
    let x = std::fs::read_to_string(dir.join("drums.musicxml")).unwrap();
    assert!(x.matches("<notehead>x</notehead>").count() == 12 && x.matches("<open/>").count() == 1 && x.contains("<instrument-name>Snare</instrument-name>"),
            "exported: heads, the open hi-hat, the drums named: {}", x.matches("<notehead>x</notehead>").count());
    // (as a program that names no MIDI notes writes it)
    let bare = { let mut b = String::new(); let mut rest = x.as_str(); while let Some(i) = rest.find("<instrument id=\"") { b += &rest[..i]; rest = &rest[i..]; rest = &rest[rest.find("/>").unwrap() + 2..]; } b + rest };
    for (name, text) in [("named", x.clone()), ("bare", bare)] {
        let f = dir.join(format!("{name}.musicxml"));
        std::fs::write(&f, text).unwrap();
        let t = imported(&f);
        let mut got: Vec<(i64, i32)> = midi(&t).iter().map(|n| (n.0, n.1)).collect();
        got.sort();
        assert_eq!(got, before, "imported again ({name}): the same drums");
    }
}

#[test]
fn ghost_notes() {
    let _one = alone();
    let dir = folder("drums-ghost");
    let s = session(kit(&[(0, Q, 38, 0), (Q, 2 * Q, 38, 0)]));
    let g = drawn(&s);
    s.click((g[1].1, g[1].2));
    s.idle(2);
    let steps = act(&s, "ghost", json!({}));
    assert_eq!((steps, spelled(&s)), (vec!["ghost notes".to_string()], format!("{Q}:38:7")), "a ghost note, in one step");
    assert_eq!(vels(&s), [100, 50], "...played at half its velocity, the other note as it was");
    export(&s, &dir.join("ghost"), "musicxml");
    let x = std::fs::read_to_string(dir.join("ghost.musicxml")).unwrap();
    assert_eq!(x.matches("<notehead parentheses=\"yes\">normal</notehead>").count(), 1, "...exported in brackets, it alone");
    export(&s, &dir.join("ghost"), "svg");
    let moved = x.replace("<midi-unpitched>39<", "<midi-unpitched>41<").replace("<display-step>C</display-step><display-octave>5<", "<display-step>E</display-step><display-octave>5<");
    std::fs::write(dir.join("ghost.musicxml"), moved).unwrap();
    let t = imported(&dir.join("ghost.musicxml"));
    assert_eq!((kept(&t), midi(&t).iter().map(|n| n.1).collect::<Vec<_>>(), spelled(&t)), ("40:7:o:h:-:40".into(), vec![40, 40], format!("{Q}:40:7")),
               "imported: the file's own place for its drum, the brackets");
    let v = vels(&t);
    assert_eq!(v[1] * 2, v[0], "...the ghost note at half the other's velocity");
    drop(t);
    s.idle(2);
    act(&s, "ghost", json!({}));
    assert_eq!((spelled(&s), vels(&s)), (String::new(), vec![100, 100]), "...and not one any more, as loud as before");
    drop(s);

    // (no profile, the notation lanes off: the notes' velocities follow the dynamics)
    let s = session(kit(&[(0, Q, 38, 0), (Q, 2 * Q, 38, 0)]).setting("notation_lanes", "0"));
    let g = drawn(&s);
    s.click((g[1].1, g[1].2));
    s.idle(2);
    act(&s, "ghost", json!({}));
    let g = drawn(&s);
    s.click((g[0].1, g[0].2));
    s.idle(2);
    act(&s, "dynamic", json!({ "name": "p" }));
    assert_eq!(vels(&s), [49, 25], "a dynamic over a ghost note: it plays at half the dynamic's velocity");
}

// ---- a kit in the MIDI profile (MIDI Setup's Drum map) ----

/// a Drum Kit track on the user's profile "Kit", its drum map this (lanes: the notation lanes on); the profile's file
fn kit_session(name: &str, notes: &[(i64, i64, i32)], map: &str, lanes: bool) -> (Session, PathBuf) {
    let res = folder(name);
    let dir = res.join("ScoreEditor/MIDI Profiles");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("Kit.json");
    std::fs::write(&file, json!({ "format": "ScoreEditor MIDI profile", "name": "Kit", "rules": {}, "settings": { "drum_map": map }, "version": 1 }).to_string()).unwrap();
    let mut p = kit(&notes.iter().map(|&(a, b, p)| (a, b, p, 0)).collect::<Vec<_>>()).setting("notation_lanes", if lanes { "1" } else { "0" });
    p.tracks[0] = p.tracks[0].clone().data("midi_profile", "Kit");
    let s = Session::with(p, |w, _| w.resources = res.to_str().unwrap().into());
    s.idle(3);
    (s, file)
}
fn kit_kept(file: &Path) -> String { serde_json::from_str::<Value>(&std::fs::read_to_string(file).unwrap()).unwrap()["settings"]["drum_map"].as_str().unwrap_or("").into() }
/// Instrument Setup, then the drum kit's MIDI Setup
fn midi_setup(s: &Session) {
    s.tab_menu("score", "Instrument setup");
    s.idle(2);
    s.act("setup_cell", json!({ "row": 1, "col": "midi" }));
    s.idle(2);
}
/// what the modal shows: its texts drawn after its title
fn modal(s: &Session, title: &str) -> Vec<Op> {
    let t = s.texts();
    let from = t.iter().position(|o| o.s.starts_with(title)).unwrap_or(t.len());
    t[from..].to_vec()
}
/// the texts on the row of one that says this, after it, left to right
fn row_of(m: &[Op], first: &str) -> Vec<String> {
    let Some(name) = m.iter().find(|o| o.s == first) else { return vec![] };
    let mut cells: Vec<&Op> = m.iter().filter(|o| (o.y - name.y).abs() < 1.0 && o.x > name.x).collect();
    cells.sort_by(|a, b| a.x.total_cmp(&b.x));
    cells.iter().map(|o| o.s.clone()).collect()
}

#[test]
fn a_kit_in_the_profile() {
    let _one = alone();
    let gm = session(kit(&[(0, Q, 36, 0), (Q, 2 * Q, 38, 0)]));
    let g = drawn(&gm);
    drop(gm);
    let (s, file) = kit_session("drums-kit", &[(0, Q, 24), (Q, 2 * Q, 38)], "24:1:o:f:-:36;38:5:d:h:-:38", true);
    let d = drawn(&s);
    assert!(kinds(&d) == ["black", "diamond"] && (d[0].2 - g[0].2).abs() < 0.5, "a kit in the profile: its kick on 24 where General MIDI's goes, its snare a diamond: {d:?} {g:?}");
    midi_setup(&s);
    assert_eq!(row_of(&modal(&s, "MIDI Setup"), "Drum map"), ["2 notes changed", "Open..."], "...MIDI Setup has a row for its Drum map: how many notes the kit writes its own way");
    s.act("setup_cell", json!({ "which": "midi", "row": 2, "col": "value" }));
    s.idle(2);
    let m = modal(&s, "Drum map:");
    assert!(!m.is_empty(), "...pressed: the Drum map opens over MIDI Setup");
    assert_eq!((row_of(&m, "Bass drum *"), row_of(&m, "Snare *")),
               (["24 (C1), 36 (C2)", "space 1, normal, feet"].map(String::from).to_vec(), ["38 (D2)", "space 3, diamond, hands"].map(String::from).to_vec()),
               "...the kick (after Kick's title), changed: the notes that play it, how it's written; then the snare: {:?}", m.iter().map(|o| &o.s).collect::<Vec<_>>());
    s.keys(&[PAGE_DOWN]);
    let m = modal(&s, "Drum map:");
    assert!(m.iter().any(|o| o.s == "above the staff (+1), x, hands, open (o)"), "...the longest it says (the open hi-hat) not cut");
    s.act("drum_look", json!({ "drum": 38, "picked": 1 }));
    s.idle(3);
    assert!(kit_kept(&file) == "24:1:o:f:-:36" && kinds(&drawn(&s)) == ["black", "black"], "...the snare's head made normal again: kept in the profile, drawn so: {}", kit_kept(&file));
    s.type_in("E2");
    s.act("drum_add", json!({ "drum": 42 }));
    s.win(|w| w.input = None);
    s.idle(2);
    assert_eq!(kit_kept(&file), "24:1:o:f:-:36;40:9:x:h:-:42", "...a note added to the closed hi-hat (E2: 40), written as it is");
    s.act("drum_notes", json!({ "drum": 36, "picked": 2 }));
    s.idle(2);
    assert_eq!(kit_kept(&file), "40:9:x:h:-:42", "...a note taken away from the kick");
    s.keys(&[ESC]);
    let st = s.st();
    assert!(modal(&s, "Drum map:").is_empty() && !modal(&s, "MIDI Setup").is_empty(), "...Esc: back to MIDI Setup: {:?}", st["dialog"]);
    drop(s);

    let (s, file) = kit_session("drums-kit-off", &[(0, Q, 24), (Q, 2 * Q, 38)], "24:1:o:f:-:36;38:5:d:h:-:38", false);
    midi_setup(&s);
    s.act("drum_look", json!({ "drum": 38, "picked": 1 }));
    s.idle(3);
    assert!(kit_kept(&file) == "24:1:o:f:-:36" && kinds(&drawn(&s)) == ["black", "black"], "the notation lanes off: the kit changed is drawn at once too: {}", kit_kept(&file));
}
