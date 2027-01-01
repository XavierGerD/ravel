//! MIDI profiles taken from one computer to another (profile_share.rs): MIDI Setup's Export..., Export all... and
//! Import..., with their questions; a file's profiles added or brought up to date, the instruments of the same names
//! given theirs (one undo step), played by them once Instrument Setup closes (another); a file that isn't one. (The file
//! chosen in REAPER's dialog is the app's: app.rs; here the act it runs.)
use crate::common;
use common::draw::Op;
use common::*;
use std::path::{Path, PathBuf};

fn profiles_of(res: &Path) -> PathBuf { res.join("ScoreEditor/MIDI Profiles") }
/// a profile of the user's: its staccato a keyswitch on this note
fn keep(res: &Path, name: &str, note: i64) {
    std::fs::create_dir_all(profiles_of(res)).unwrap();
    let rules = json!({ "staccato": { "type": "keyswitch", "note": note, "velocity": 100 }, "ord": { "type": "keyswitch", "note": 12, "velocity": 100 } });
    std::fs::write(profiles_of(res).join(format!("{name}.json")), json!({ "format": "ScoreEditor MIDI profile", "version": 1, "name": name, "rules": rules }).to_string()).unwrap();
}
fn note_of(res: &Path, name: &str) -> Value {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(profiles_of(res).join(format!("{name}.json"))).unwrap()).unwrap();
    v["rules"]["staccato"]["note"].clone()
}
fn modal(s: &Session) -> Vec<Op> {
    let t = s.texts();
    let from = t.iter().position(|o| o.s == "Instrument Setup" || o.s.starts_with("MIDI Setup")).unwrap_or(t.len());
    t[from..].to_vec()
}
fn press(s: &Session, o: &Op) { s.click((o.x + 4.0, o.y + 4.0)) }
/// Instrument Setup opened, the MIDI Setup of this instrument
fn midi_setup(s: &Session, name: &str) {
    s.tab_menu("score", "Instrument setup");
    s.idle(2);
    let m = modal(s);
    let row = m.iter().find(|o| o.s == name).unwrap_or_else(|| panic!("{name}'s row")).clone();
    let mut cells: Vec<Op> = m.into_iter().filter(|o| o.y == row.y && o.x > row.x).collect();
    cells.sort_by(|a, b| a.x.total_cmp(&b.x));
    press(s, cells.last().unwrap());
    s.idle(1);
}
/// MIDI Setup's profile menu, an item of it, its dialog answered with this
fn pick(s: &Session, item: &str, typed: &str) {
    s.type_in(typed);
    s.win(|w| w.menu = item.into());
    press(s, &modal(s).into_iter().find(|o| o.s.ends_with(" \u{25BC}")).expect("the profile's button"));
    s.win(|w| w.menu = Pick::None);
    s.win(|w| w.input = None);
    s.idle(3);
}
/// Instrument Setup closed, the MIDI's rewrite it asks for okayed
fn closed(s: &Session) {
    s.keys(&[ESC, ESC]);
    if s.said().is_some_and(|t| t.starts_with("Ravel is about to rewrite")) { s.keys(&[ENTER]) }
    s.idle(3);
}
/// an editor on a project of these instruments (a staccato note, a plain one), its profiles in this folder, MIDI Setup
/// open on the first
fn computer(res: &Path, names: &[&str]) -> Session {
    let tracks = names.iter().map(|n| track(n, vec![item(0.0, 4.0, &[n_(0, 480, 72), n_(960, 1920, 74)])])).collect();
    let s = Session::with(project(tracks).setting("notation_lanes", "1"), |w, _| w.resources = res.to_str().unwrap().into());
    s.idle(3);
    for t in 0..names.len() {
        for k in 0..names.len() { s.piano_roll(k, |v| for (j, n) in v.iter_mut().enumerate() { n.sel = k == t && j == 0 }) }
        s.act("artic", json!({ "name": "staccato", "states": [[15, 3]] }));
        s.idle(2);
    }
    midi_setup(&s, names[0]);
    s
}
fn n_(a: i64, b: i64, p: i32) -> N { n(a, b, p) }
fn given(s: &Session, names: usize) -> Vec<String> { (0..names).map(|t| s.track_data(t, "midi_profile")).collect() }
/// the keyswitches in a track (its notes below C2)
fn switches(s: &Session, t: usize) -> Vec<i32> { let mut v: Vec<i32> = s.notes_of(t).iter().map(|n| n.p).filter(|&p| p < 36).collect(); v.sort(); v.dedup(); v }
fn import(s: &Session, path: &Path) { call!(ScoreCore_EditorSay, json!({ "id": s.id, "op": "clear_notice" })); s.act("profiles_import", json!({ "path": path.to_str().unwrap() })); s.idle(3) }

#[test]
fn from_one_computer_to_another() {
    let _one = alone();
    let (one, two, out) = (folder("share-one"), folder("share-two"), folder("share-out"));
    keep(&one, "Strings", 24);
    keep(&one, "Winds", 26);
    let a = computer(&one, &["Violins I", "Oboe"]);
    pick(&a, "Strings", "");
    a.h.track_set(a.track(1), &format!("{EXT}midi_profile"), "Winds");
    a.idle(3);
    assert_eq!(given(&a, 2), ["Strings", "Winds"], "the first computer's instruments on their profiles");

    let (alone_, every) = (out.join("Strings.json"), out.join("All.json"));
    pick(&a, "Export...", alone_.to_str().unwrap());
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&alone_).expect("the file written")).unwrap();
    assert_eq!(v["name"], "Strings", "Export: the profile shown, in a file of its own");
    let before = std::fs::read(&alone_).unwrap();
    pick(&a, "Export...", alone_.to_str().unwrap());
    assert!(a.said().is_some_and(|t| t.contains("Replace it?")), "over a file there: asked first: {:?}", a.said());
    a.keys(&[ESC]);
    assert!(a.said().is_none() && std::fs::read(&alone_).unwrap() == before, "Esc: left as it was");
    pick(&a, "Export all...", out.join("All").to_str().unwrap());
    let got: Value = serde_json::from_str(&std::fs::read_to_string(&every).expect("All.json")).unwrap();
    assert_eq!(list(&got["profiles"]).iter().map(|p| str_of(&p["name"])).collect::<Vec<_>>(), ["Strings", "Winds"], "Export all: every profile of the user's");
    assert_eq!(got["instruments"], json!({ "Violins I": "Strings", "Oboe": "Winds" }), "...and the instruments'");
    drop(a);

    // (the other computer: its own Strings, another project)
    keep(&two, "Strings", 30);
    let b = computer(&two, &["Oboe", "Violins I", "Flute"]);
    let (was, n) = (given(&b, 3), b.undo().len());
    import(&b, &every);
    let asked = b.said().unwrap_or_default();
    assert!(asked.contains("changes 1 profile there already (Strings)") && asked.contains("gives 2 instruments"), "Import: asked first, as it changes a profile and instruments: {asked}");
    b.keys(&[ESC]);
    let mut files: Vec<String> = std::fs::read_dir(profiles_of(&two)).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    files.sort();
    assert!(given(&b, 3) == was && note_of(&two, "Strings") == 30 && files == ["Strings.json"], "Esc: nothing");
    import(&b, &every);
    b.say_yes(true);
    b.idle(3);
    let told = b.notice().unwrap_or_default();
    assert_eq!(given(&b, 3), ["Winds", "Strings", was[2].as_str()], "added and updated, the instruments given theirs");
    assert_eq!((note_of(&two, "Strings"), note_of(&two, "Winds")), (json!(24), json!(26)));
    assert!(told.contains("1 profile added, 1 updated") && told.contains("2 instruments given theirs"), "what was done, said: {told}");
    closed(&b);
    assert!(switches(&b, 0).contains(&26) && switches(&b, 1).contains(&24), "played by them once Instrument Setup closes: {:?} {:?}", switches(&b, 0), switches(&b, 1));
    assert_eq!(b.undo()[n..], ["layout", "MIDI profile"], "one step for the import (the instruments' profiles, kept with the setup's), one for the MIDI rewritten as it closes");

    midi_setup(&b, "Oboe");
    let n = b.undo().len();
    import(&b, &every);
    assert!(b.said().is_none() && b.undo().len() == n && b.notice().unwrap_or_default().contains("2 the same already"), "again: nothing to change, nothing asked: {:?}", b.notice());

    // (a profile brought up to date: every instrument on it)
    let mut text: Value = serde_json::from_str(&std::fs::read_to_string(&alone_).unwrap()).unwrap();
    text["rules"]["staccato"]["note"] = json!(28);
    std::fs::write(&alone_, text.to_string()).unwrap();
    import(&b, &alone_);
    b.say_yes(true);
    b.idle(3);
    closed(&b);
    assert_eq!((note_of(&two, "Strings"), given(&b, 3)[..2].to_vec()), (json!(28), vec!["Strings".to_string(), "Strings".into()]), "a profile updated; the one shown put on it");
    assert!(switches(&b, 0).contains(&28) && switches(&b, 1).contains(&28) && !switches(&b, 1).contains(&24), "the instruments on it played by the new one: {:?} {:?}", switches(&b, 0), switches(&b, 1));

    let bad = out.join("bad.json");
    for what in ["", "[1, 2]", "{\"format\": \"something else\"}"] {
        std::fs::write(&bad, what).unwrap();
        import(&b, &bad);
        let said = b.said().or(b.notice()).unwrap_or_default();
        b.keys(&[ENTER]);
        assert!(said.starts_with("bad.json could not be imported") && note_of(&two, "Strings") == 28, "a file that isn't one ({what:?}): said, nothing changed: {said}");
    }
}
