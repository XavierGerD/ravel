//! Instrument Setup (Score > Instrument setup) and the MIDI Setup it opens: the instruments' names, abbreviations and
//! clefs, their MIDI profiles, a profile made, changed, renamed, deleted, its files.
use crate::common;
use common::draw::{Kind, Op};
use common::*;
use std::path::{Path, PathBuf};

const MIDI_COLUMN: usize = 3;
const PAGE_DOWN: i64 = 1_885_824_110;

fn opened(p: Project, resources: &Path) -> Session {
    let s = Session::with(p, |w, _| w.resources = resources.to_str().unwrap().into());
    s.idle(3);
    open(&s);
    s
}
fn open(s: &Session) { s.tab_menu("score", "Instrument setup"); s.idle(2) }
/// what the modal has: the texts drawn after its title
fn modal(s: &Session) -> Vec<Op> {
    let t = s.texts();
    let from = t.iter().position(|o| o.s == "Instrument Setup" || o.s.starts_with("MIDI Setup")).unwrap_or(t.len());
    t[from..].to_vec()
}
fn strings(s: &Session) -> Vec<String> { modal(s).into_iter().map(|o| o.s).collect() }
fn has(s: &Session, t: &str) -> bool { strings(s).iter().any(|x| x == t) }
fn press(s: &Session, o: &Op) { s.click((o.x + 4.0, o.y + 4.0)) }
/// the violas' row, its cells after the name from the left
fn row(s: &Session) -> Vec<Op> {
    let m = modal(s);
    let name = m.iter().find(|o| o.s == "Violas").expect("the violas' row").clone();
    let mut cells: Vec<Op> = m.into_iter().filter(|o| o.y == name.y && o.x > name.x).collect();
    cells.sort_by(|a, b| a.x.total_cmp(&b.x));
    cells
}
fn midi_setup(s: &Session) { press(s, row(s).last().unwrap()); assert!(has(s, "MIDI Setup: Violas"), "{:?}", strings(s)) }
/// the profile shown: its button's label, without its arrow
fn shown(s: &Session) -> String { strings(s).iter().find_map(|x| x.strip_suffix(" \u{25BC}")).expect("the profile's button").to_string() }
/// the profile's menu, an item picked, what it asks typed
fn profile_menu(s: &Session, pick: &str, typed: &str) {
    s.type_in(typed);
    s.win(|w| w.menu = pick.into());
    press(s, &modal(s).into_iter().find(|o| o.s.ends_with(" \u{25BC}")).unwrap());
    s.win(|w| w.menu = Pick::None);
}
fn profile_of(s: &Session, t: usize) -> String { s.track_data(t, "midi_profile") }
fn files(dir: &Path) -> Vec<String> {
    let mut l: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    l.sort();
    l
}
fn rules(path: &Path) -> Value { serde_json::from_str::<Value>(&std::fs::read_to_string(path).unwrap()).unwrap()["rules"].clone() }
/// REAPER's resource folder for a test, the profiles' one in it
fn resources(name: &str) -> (PathBuf, PathBuf) { let r = folder(name); (r.clone(), r.join("ScoreEditor/MIDI Profiles")) }
fn on_profile(name: &str) -> Project { let mut p = orchestra(); p.tracks[2] = p.tracks[2].clone().data("midi_profile", name); p }

#[test]
fn instrument_setup() {
    let _one = alone();
    let s = opened(orchestra(), Path::new(""));
    let rows: Vec<String> = strings(&s).into_iter().filter(|x| ["Violins I", "Violas", "Cellos", "Piano"].contains(&x.as_str())).collect();
    assert_eq!(rows, ["Violins I", "Violas", "Cellos", "Piano"], "a row an instrument");
    let cells = row(&s);
    assert_eq!((cells[0].s.as_str(), cells[1].s.as_str(), cells.last().unwrap().s.as_str()), ("Vla.", "Alto", "None"), "the usual abbreviation, the clef it finds, no profile");
    assert!(cells.len() > MIDI_COLUMN - 1);
    // an abbreviation typed
    s.type_in("Vle.");
    press(&s, &cells[0]);
    assert_eq!((s.track_data(2, "abbr").as_str(), row(&s)[0].s.as_str()), ("Vle.", "Vle. *"), "kept with the track, shown changed");
    // a clef from its menu, then its default again
    s.win(|w| w.menu = "Bass".into());
    press(&s, &row(&s)[1]);
    assert!(s.win(|w| w.last_menu.contains("Treble")));
    assert_eq!(s.track_data(2, "clef"), "bass");
    assert!(row(&s)[1].s.ends_with('*'));
    s.win(|w| w.menu = "Alto".into());
    press(&s, &row(&s)[1]);
    assert_eq!((s.track_data(2, "clef").as_str(), row(&s)[1].s.as_str()), ("", "Alto"), "none kept, no asterisk");
    s.keys(&[ESC]);
    assert!(!s.texts().iter().any(|o| o.s == "Instrument Setup"), "Esc closes it");
}

#[test]
fn midi_setup_shows_a_profile() {
    let _one = alone();
    let s = opened(orchestra(), Path::new(""));
    midi_setup(&s);
    let t = strings(&s);
    assert_eq!(shown(&s), "None");
    assert!(t.iter().filter(|x| *x == "None").count() >= 10 && t.iter().any(|x| x.contains("No profile.")) && !has(&s, "CC11 = 80"), "without one: every rule none, said so: {t:?}");
    drop(s);
    // the editor's own Sample: as it's written, the rest further down
    let s = opened(on_profile("Sample"), Path::new(""));
    midi_setup(&s);
    assert_eq!(shown(&s), "Sample");
    assert!(has(&s, "Dynamics") && has(&s, "CC11 = 80"), "{:?}", strings(&s));
    let texts = modal(&s);
    let mf = texts.iter().find(|o| o.s == "CC11 = 80").unwrap();
    let kind = texts.iter().find(|o| o.y == mf.y && o.s == "CC").unwrap();
    // (it can't be changed: a type clicked asks nothing, keeps nothing)
    let (kept, menus) = (s.h.state(), s.win(|w| w.menu_log.len()));
    press(&s, kind);
    assert_eq!((s.h.state(), s.win(|w| w.menu_log.len())), (kept, menus));
    s.keys(&[PAGE_DOWN; 4]);
    assert!(has(&s, "Repeated notes") && has(&s, "CC64 = 127"), "{:?}", strings(&s));
    s.keys(&[ESC]);
    assert!(has(&s, "Instrument Setup") && has(&s, "Sample *") && !has(&s, "MIDI Setup: Violas"), "Esc: back to the instruments");
}

#[test]
fn a_profile_of_the_user_s() {
    let _one = alone();
    let (res, dir) = resources("profile");
    let file = |name: &str| dir.join(format!("{name}.json"));
    let s = opened(orchestra(), &res);
    midi_setup(&s);
    profile_menu(&s, "New profile...", "My Strings");
    assert_eq!(s.win(|w| w.last_menu.clone()), "!None||Sample (built in)||New profile...|#Duplicate...|#Rename...|#Delete...||Import...|#Export...|Export all...");
    assert!(file("My Strings").is_file());
    assert_eq!((shown(&s).as_str(), profile_of(&s, 2).as_str()), ("My Strings", "My Strings"), "shown, the instrument's");
    assert!(strings(&s).iter().filter(|x| *x == "None").count() >= 10, "every rule none");
    s.keys(&[ESC, ESC, ENTER]);                              // (closed: what it asks, OK)
    drop(s);

    // read back from its file; a rule's type picked asks for what it needs
    let s = opened(orchestra(), &res);
    midi_setup(&s);
    profile_menu(&s, "My Strings", "");
    let rule = |mark: &str, pick: &str, typed: &str| {
        s.type_in(typed);
        let t = modal(&s);
        let name = t.iter().find(|o| o.s == mark).unwrap_or_else(|| panic!("no row {mark}: {:?}", strings(&s)));
        // (the type: the first cell after the marking's name)
        let kind = t.iter().filter(|o| (o.y - name.y).abs() < 1.0 && o.x > name.x).min_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
        s.win(|w| w.menu = pick.into());
        press(&s, kind);
        s.win(|w| w.menu = Pick::None);
        rules(&file("My Strings"))
    };
    let r = rule("mf", "Keyswitch", "C1|90|2");
    assert_eq!(r["mf"], json!({ "type": "keyswitch", "note": 24, "velocity": 90, "channel": 2 }), "saved");
    assert!(has(&s, "C1, vel 90, ch 2") && has(&s, "Keyswitch"));
    assert!(s.win(|w| w.last_input.clone()).unwrap().captions.iter().any(|c| c.contains("Note")));
    let r = rule("pp", "CC", "200|5");
    assert_eq!((&r["pp"], &r["mf"]["type"]), (&json!({ "type": "none" }), &json!("keyswitch")), "no controller 200: nothing kept");
    assert!(s.texts().iter().any(|o| o.s.contains("Controller")), "...said why");
    s.win(|w| w.last_input = None);
    let r = rule("pp", "None", "");
    assert_eq!((&r["pp"], s.win(|w| w.last_input.is_none())), (&json!({ "type": "none" }), true), "none: nothing asked");
    s.keys(&[ESC, ESC]);                                     // (what's said of the controller, then MIDI Setup)
    let t = strings(&s);
    assert!(t.contains(&"My Strings *".to_string()) && t.iter().filter(|x| *x == "None").count() == 3, "the instrument's, no other's: {t:?}");
    assert_eq!([1, 3, 4].map(|t| profile_of(&s, t)), ["", "", ""]);
    s.keys(&[ESC, ENTER]);
    drop(s);

    // found by its name, case aside
    let s = opened(on_profile("my strings"), &res);
    midi_setup(&s);
    assert_eq!(shown(&s), "My Strings");
    assert!(has(&s, "C1, vel 90, ch 2"));
    // copied, renamed
    profile_menu(&s, "Duplicate...", "My Strings 2");
    assert_eq!((rules(&file("My Strings 2"))["mf"]["type"].as_str(), shown(&s).as_str(), profile_of(&s, 2).as_str()), (Some("keyswitch"), "My Strings 2", "My Strings 2"));
    profile_menu(&s, "Rename...", "Brass");
    assert_eq!(files(&dir), ["Brass.json", "My Strings.json"]);
    assert_eq!((shown(&s).as_str(), profile_of(&s, 2).as_str()), ("Brass", "Brass"));
    // deleted: asked first
    profile_menu(&s, "Delete...", "");
    let asked: String = s.texts().iter().map(|o| o.s.clone() + " ").collect();
    for part in ["Delete the MIDI profile \"Brass\"?", "1 instrument in this project uses it; it goes back to None.", "Delete (Enter)", "Cancel (Esc)"] { assert!(asked.contains(part), "{part}: {asked}") }
    assert!(file("Brass").is_file() && profile_of(&s, 2) == "Brass", "nothing gone yet");
    s.keys(&[ESC]);
    assert!(file("Brass").is_file() && profile_of(&s, 2) == "Brass" && !s.texts().iter().any(|o| o.s == "Delete (Enter)"), "no: nothing gone");
    profile_menu(&s, "Delete...", "");
    s.keys(&[ENTER]);
    assert_eq!((files(&dir), shown(&s).as_str(), profile_of(&s, 2).as_str()), (vec!["My Strings.json".to_string()], "None", ""));
    // the editor's own: copied, not renamed or deleted
    profile_menu(&s, "Sample (built in)", "");
    profile_menu(&s, "Duplicate...", "Sample copy");
    let menu = s.win(|w| w.last_menu.clone());
    assert!(menu.contains("#Rename") && menu.contains("#Delete"), "{menu}");
    assert_eq!(rules(&file("Sample copy"))["staccato"], json!({ "type": "shorten", "length": 50, "cc": 15, "value": 3 }));
    assert_eq!(profile_of(&s, 2), "Sample copy");
    // none picked: none kept
    profile_menu(&s, "None", "");
    assert_eq!((shown(&s).as_str(), profile_of(&s, 2).as_str()), ("None", ""));
}

#[test]
fn a_profile_s_file_gone() {
    let _one = alone();
    let (res, _) = resources("gone");
    let s = opened(on_profile("Gone"), &res);
    assert_eq!(row(&s).last().unwrap().s, "Gone (missing)");
    midi_setup(&s);
    assert!(strings(&s).iter().any(|x| x.contains("\"Gone\" was not found")), "{:?}", strings(&s));
}

#[test]
fn keyswitches_on_notes_played() {
    let _one = alone();
    let (res, dir) = resources("clash");
    std::fs::create_dir_all(&dir).unwrap();
    let k = |note: i32| json!({ "type": "keyswitch", "note": note });
    std::fs::write(dir.join("Clash.json"), json!({ "format": "ScoreEditor MIDI profile", "name": "Clash", "version": 1, "rules": { "pp": k(62), "p": k(62), "mf": k(24) } }).to_string()).unwrap();
    let s = opened(on_profile("Clash"), &res);
    midi_setup(&s);
    let t = strings(&s);
    assert_eq!(t.iter().filter(|x| *x == "! D4").count(), 2, "pp's and p's, on a note the violas play: {t:?}");
    assert!(has(&s, "C1") && !has(&s, "! C1"), "mf's, under them all");
    let foot: Vec<&String> = t.iter().filter(|x| x.starts_with("! ") && x.len() > 8).collect();
    assert_eq!(foot, ["! pp: keyswitch D4 is a note this instrument plays (+2 more)"]);
}

#[test]
fn nothing_of_it_is_drawn_when_closed() {
    let _one = alone();
    let s = Session::new(orchestra());
    assert!(!s.ops().iter().any(|o| o.is(Kind::Text) && o.s == "Instrument Setup"));
}

/// what's changed in the Setups reaches the MIDI only as Instrument Setup closes, asked first: OK rewrites the instruments
/// it reaches (a profile playing the dynamics by velocity: each note's velocity the dynamic in force); Cancel puts the
/// profiles and the instruments' choices back as they were. Nothing that reaches no MIDI asks
#[test]
fn the_midi_rewritten_as_it_closes_asked_first() {
    let _one = alone();
    let (res, dir) = resources("rewrite");
    std::fs::create_dir_all(&dir).unwrap();
    let profile = |name: &str, source: Value| std::fs::write(dir.join(format!("{name}.json")), json!({ "format": "ScoreEditor MIDI profile",
        "name": name, "version": 1, "rules": { "dyn_source": source, "pp": { "type": "cc", "cc": 11, "value": 33 } } }).to_string()).unwrap();
    profile("Bowed", json!({ "type": "cc", "cc": 11 }));
    profile("Struck", json!({ "type": "cc_velocity", "cc": 11 }));
    let mut p = on_profile("Bowed");
    for n in p.tracks.iter_mut().flat_map(|t| &mut t.items).flat_map(|i| &mut i.notes) { n.sel = false }   // (a dynamic on the row, not on notes)
    let s = Session::with(p, |w, _| w.resources = res.to_str().unwrap().into());
    s.idle(3);
    s.sel(json!({ "op": "dyn_span", "staff": 2, "t1": 0, "t2": 0, "voice": 1 }));
    s.act("dynamic", json!({ "name": "pp" }));
    s.idle(1);
    let vels = |s: &Session| s.notes_of(2).iter().map(|n| n.vel).collect::<Vec<_>>();
    assert!(s.ccs_of(2, 11).iter().any(|c| c.v == 33) && vels(&s) == [96; 4], "the dynamics by CC: the violas' pp a CC, their velocities as they were");

    open(&s);
    s.keys(&[ESC]);
    assert!(s.st()["setup"].is_null() && s.said().is_none(), "nothing changed: closed, nothing asked");

    open(&s);
    midi_setup(&s);
    profile_menu(&s, "Struck", "");
    assert_eq!((profile_of(&s, 2).as_str(), vels(&s)), ("Struck", vec![96; 4]), "picked (the dynamics by velocity too): the instrument's, its MIDI not yet");
    s.keys(&[ESC]);
    press(&s, &modal(&s).into_iter().find(|o| o.s == "Done").expect("Done"));
    let asked = s.said().unwrap_or_default();
    assert!(asked.starts_with("Ravel is about to rewrite the MIDI of 1 instrument (Violas)") && !s.st()["setup"].is_null(), "Done: asked, still open: {asked}");
    assert_eq!(vels(&s), [96; 4]);
    s.keys(&[ENTER]);
    assert!(s.st()["setup"].is_null() && s.said().is_none(), "OK: closed");
    assert_eq!((profile_of(&s, 2).as_str(), vels(&s)), ("Struck", vec![33; 4]), "...the violas' MIDI rewritten: pp's velocity on every note");

    open(&s);
    midi_setup(&s);
    profile_menu(&s, "New profile...", "Mine");
    assert!(dir.join("Mine.json").is_file() && profile_of(&s, 2) == "Mine");
    s.keys(&[ESC, ESC]);
    assert!(s.said().is_some_and(|t| t.contains("(Violas)")) && !s.st()["setup"].is_null(), "Esc: asked too");
    s.keys(&[ESC]);
    assert!(s.st()["setup"].is_null() && s.said().is_none(), "Cancel: closed");
    assert_eq!((files(&dir), profile_of(&s, 2), vels(&s)), (vec!["Bowed.json".to_string(), "Struck.json".to_string()], "Struck".to_string(), vec![33; 4]),
               "...the profile made gone, the violas' back on theirs, their MIDI as it was");

    // the editor's window closed with it open: as Cancel (nothing rewritten that wasn't OK'd, nothing left that would be), but
    // the profile made kept: only Cancel takes one away
    open(&s);
    midi_setup(&s);
    profile_menu(&s, "New profile...", "Left");
    assert!(dir.join("Left.json").is_file());
    let violas = s.track(2);
    let h = s.h;
    drop(s);
    assert_eq!((files(&dir), h.track_get(violas, &format!("{EXT}midi_profile")).unwrap_or_default()),
               (vec!["Bowed.json".to_string(), "Left.json".to_string(), "Struck.json".to_string()], "Struck".to_string()));
}
