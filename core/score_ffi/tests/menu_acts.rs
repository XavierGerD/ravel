//! What the markings' menus and the settings' acts do, by the core (menu_acts.rs): a marking hidden and shown again
//! from its menu, a dynamic deleted from it, no menu for one that isn't there; a slur hidden and deleted from its
//! menu, none with no slur selected; a staff's menu's settings kept with its tracks, every instrument hidden and each
//! back from Instrument Setup; the MIDI tab's Close all; the page's settings read again, the project's else the
//! user's. (The menus' items, the dictionary, credits, page setup, transpositions, the lanes and the Link menu:
//! native_menus.rs, view_dialogs.rs, banner_messages.rs, asks.rs, transposition.rs, midi_lanes.rs, lanes.rs.)
use crate::common;
use common::*;
use score_host::Host;

fn session() -> Session {
    let cl = [(0, 960, 72), (960, 1920, 74), (1920, 2880, 76), (2880, 3840, 77), (3840, 5760, 79), (5760, 7680, 81)].map(|(a, b, p)| n(a, b, p).vel(80));
    let clarinet = track("Clarinet in Bb", vec![item(0.0, 8.0, &cl).ccs(&[cc(0, 11, 80)])]);
    let piano = track("Piano", vec![item(0.0, 8.0, &[n(0, 1920, 72).vel(80), n(0, 1920, 40).vel(80)])]);
    let s = Session::new(project(vec![clarinet, piano]));
    s.idle(3);
    s
}
fn pick(s: &Session, at: &[i64]) { s.piano_roll(0, |v| for n in v.iter_mut() { n.sel = at.contains(&n.s) }) }
/// an act with this menu item picked (0: none): the undo steps made, the menus shown
fn menu_act(s: &Session, act: &str, facts: Value, item: usize) -> (Vec<String>, Vec<String>) {
    let n = s.undo().len();
    s.win(|w| { w.menu_log.clear(); w.menu = item.into() });
    s.act(act, facts);
    s.win(|w| w.menu = Pick::None);
    s.idle(2);
    (s.undo()[n..].to_vec(), s.win(|w| w.menu_log.iter().map(|m| m.0.clone()).collect()))
}
fn of(s: &Session, kind: &str) -> Option<Value> { s.marks_of(kind).into_iter().next().map(|m| m["i"].clone()) }
fn strs(v: &[&str]) -> Vec<String> { v.iter().map(|s| s.to_string()).collect() }
/// a slur and a hairpin over the clarinet's first three notes
fn marked() -> Session {
    let s = session();
    pick(&s, &[0, 960, 1920]);
    s.act("slur", json!({}));
    s.act("hairpin", json!({ "dir": 1 }));
    s.idle(2);
    pick(&s, &[]);
    s
}

#[test]
fn a_markings_menu() {
    let _one = alone();
    let s = marked();
    let pin = of(&s, "pin").unwrap();
    assert_eq!(menu_act(&s, "mark_menu", json!({ "i": pin }), 0), (vec![], strs(&["Hide\tCtrl+Shift+H|Delete\tDelete|Write as text (cresc.)"])), "a hairpin's menu");
    assert_eq!(s.picked(), "pin", "...it's selected");
    assert_eq!(menu_act(&s, "mark_menu", json!({ "i": of(&s, "pin").unwrap() }), 1).0, ["hide crescendo"], "hidden");
    let (steps, shown) = menu_act(&s, "mark_menu", json!({ "i": of(&s, "pin").unwrap() }), 1);
    assert!(steps == ["show crescendo"] && shown[0].starts_with("Show|"), "then shown: {steps:?} {shown:?}");

    let (steps, shown) = menu_act(&s, "mark_menu", json!({ "i": of(&s, "dyn").unwrap() }), 2);
    assert!(!steps.is_empty() && shown == ["Hide\tCtrl+Shift+H|Delete\tDelete"] && of(&s, "dyn").is_none(), "a dynamic's: deleted from it: {steps:?} {shown:?}");
    assert_eq!(menu_act(&s, "mark_menu", json!({ "i": 9999 }), 1), (vec![], vec![]), "a marking that isn't there: no menu");
}

#[test]
fn a_slurs_menu() {
    let _one = alone();
    let s = marked();
    s.select_mark(&s.marks_of("slur").remove(0));
    assert_eq!(menu_act(&s, "slur_menu", json!({}), 3), (strs(&["hide slur"]), strs(&["#Reset shape|Delete slur||Hide\tCtrl+Shift+H"])), "hidden");
    s.select_mark(&s.marks_of("slur").remove(0));
    let (steps, shown) = menu_act(&s, "slur_menu", json!({}), 2);
    assert_eq!((steps.len(), shown), (1, strs(&["#Reset shape|Delete slur||Show"])), "deleted, its menu one to show it");
    assert!(s.marks_of("slur").is_empty());
    call!(ScoreCore_EditorMark, json!({ "id": s.id, "op": "set" }));
    assert_eq!(menu_act(&s, "slur_menu", json!({}), 1), (vec![], vec![]), "with no slur selected, no menu");
}

#[test]
fn a_staffs_settings_and_every_instrument_hidden() {
    let _one = alone();
    let s = session();
    let shown = |s: &Session| s.layout()["staves"].as_array().map_or(0, |v| v.len());
    assert_eq!(shown(&s), 3);
    s.act("staff_data", json!({ "writes": [[0, "clef", "alto"], [1, "hidden", "1"]] }));
    s.idle(3);
    assert_eq!((s.track_data(0, "clef"), s.track_data(1, "hidden"), shown(&s)), ("alto".into(), "1".into(), 1), "kept with its tracks: the piano hidden");
    s.act("staff_data", json!({ "writes": [[0, "hidden", "1"]] }));
    s.idle(3);
    assert_eq!(s.message(), Some("Every instrument is hidden: tick Shown in Score > Instrument setup.".into()), "every one hidden: said");
    s.act("setup_cell", json!({ "row": 1, "col": "shown" }));
    s.act("setup_cell", json!({ "row": 2, "col": "shown" }));
    s.idle(3);
    assert_eq!((s.track_data(0, "hidden"), s.track_data(1, "hidden"), shown(&s)), (String::new(), String::new(), 3), "each back from Instrument Setup");
}

#[test]
fn close_all_lanes() {
    let _one = alone();
    let s = session();
    for k in [1, 2] { s.act("midi_lane", json!({ "staff": k })); }
    s.idle(2);
    assert_eq!((s.track_data(0, "lane"), s.track_data(1, "lane")), ("velocity".into(), "velocity".into()), "a lane on each");
    s.act("close_lanes", json!({}));
    s.idle(2);
    assert_eq!((s.track_data(0, "lane"), s.track_data(1, "lane")), (String::new(), String::new()), "Close all: every lane closed");
}

#[test]
fn the_pages_settings_read_again() {
    let _one = alone();
    let s = session();
    let page = |s: &Session| { let st = s.st(); (num(&st["staff_mm"]), num(&st["default_staff_gap"]), num(&st["default_group_gap"])) };
    s.type_in("6.5|1.25|4");
    s.act("page_setup", json!({}));
    s.idle(2);
    assert_eq!(page(&s), (6.5, 1.25, 4.0));
    s.h.project_set_bytes("ScoreEditor", "staff_mm", b"5");
    s.h.project_set_bytes("ScoreEditor", "default_staff_gap", b"");
    s.h.setting_set("ScoreEditor", "default_staff_gap", "2");
    s.act("page_settings", json!({}));
    s.idle(1);
    assert_eq!((page(&s), s.data("default_staff_gap")), ((5.0, 2.0, 4.0), String::new()), "read again: the project's, else the user's");
    s.act("page_settings", json!({ "seed": true }));
    s.idle(1);
    assert_eq!((page(&s), s.data("default_staff_gap")), ((5.0, 2.0, 4.0), "2.0".into()), "as the editor opens: the project given what it lacks");
}
