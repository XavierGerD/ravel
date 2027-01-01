//! The radial note menu (radial_view.rs, mouse_acts.rs), held open by the right button over a note: a group aimed at,
//! one of its choices under the mouse, done once as the button's let go and never saved; its pages by Ctrl and Shift
//! (Shift first), as the button and the modifiers are let go together; closed with nothing done by Escape, by a let go
//! in its middle or without moving, by the window or the score changing under it; the groups each page has; the
//! regular menu instead, by the View menu.
use crate::common;
use common::*;

fn session_with(p: Project, pages: bool) -> Session {
    let s = Session::new(p.setting("radial_menu", "1").setting("page", if pages { "1" } else { "0" }).size(1100.0, 700.0));
    s.idle(3);
    s
}
fn session(pages: bool) -> Session { session_with(orchestra(), pages) }
fn menu(s: &Session) -> Value { call!(ScoreCore_EditorRadial, json!({ "id": s.id, "op": "menu" })) }
fn open(s: &Session) -> Value { s.st()["radial"].clone() }
/// the right button pressed on a note (the first; modifiers: cap's), the menu opened there
fn press(s: &Session, at: P, cap: i64) -> Value { s.mouse(at, RMB | cap); s.idle(1); assert!(!open(s).is_null(), "the radial menu opened"); menu(s) }
fn first(s: &Session) -> P { s.hit_center(&s.find(json!({ "ids": true }))[0]) }
fn polar(m: &Value, r: f64, a: f64) -> P { (num(&m["x"]) + r * a.cos(), num(&m["y"]) + r * a.sin()) }
fn group(m: &Value, id: &str) -> (usize, Value) {
    list(&m["pages"]).iter().enumerate().find_map(|(p, g)| list(g).into_iter().find(|g| g["id"] == id || g["label"] == id).map(|g| (p + 1, g))).unwrap_or_else(|| panic!("no {id} group"))
}
/// the mouse (cap: the right button and modifiers) on a group, then on one of its choices
fn aim(s: &Session, m: &Value, id: &str, cap: i64) { let g = group(m, id).1; s.mouse(polar(m, (num(&m["inner"]) + num(&m["middle"])) / 2.0, num(&g["angle"])), cap) }
fn choose(s: &Session, m: &Value, id: &str, choice: &str, cap: i64) {
    let c = list(&group(m, id).1["children"]).iter().find(|c| c["id"] == choice).unwrap_or_else(|| panic!("no {choice} in {id}")).clone();
    s.mouse(polar(m, (num(&m["middle"]) + num(&m["outer"])) / 2.0, num(&c["angle"])), cap);
}
fn middle(s: &Session, m: &Value, cap: i64) { s.mouse((num(&m["x"]), num(&m["y"])), cap) }
fn let_go(s: &Session) { let (x, y) = s.win(|w| (w.mx, w.my)); s.mouse((x, y), 0); s.idle(1) }
/// what a group defaults to (its label)
fn default_of(m: &Value, id: &str) -> String { let g = group(m, id).1; str_of(&g["children"][num(&g["default"]) as usize - 1]["label"]) }
const PAGE: [i64; 3] = [0, CTRL, SHIFT];

#[test]
fn a_first_page_choice_done_as_it_s_let_go() {
    let _one = alone();
    for pages in [false, true] {
        for (id, choice, default) in [("Alterations", "Sharp", "Natural"), ("Note value", "Eighth", "Quarter"), ("Dynamic", "pp", "ff")] {
            let s = session(pages);
            let m = press(&s, first(&s), 0);
            middle(&s, &m, RMB);
            aim(&s, &m, id, RMB);
            assert_eq!((open(&s)["group"].clone(), default_of(&m, id)), (group(&m, id).1["i"].clone(), default.to_string()), "{id} aimed at, its default");
            choose(&s, &m, id, choice, RMB);
            s.idle(1);
            assert!(s.undo().is_empty(), "{id}: nothing done by the mouse over it");
            let_go(&s);
            assert_eq!(s.undo().len(), 1, "{id} {choice}: one step as it's let go");
            assert!(s.setting(&format!("radial/{id}")).is_empty() && s.win(|w| w.menu_log.is_empty()), "the choice not saved, no other menu shown");
        }
    }
}

#[test]
fn closed_with_nothing_done() {
    let _one = alone();
    let s = session(false);
    let m = press(&s, first(&s), 0);
    aim(&s, &m, "Dynamic", RMB);
    s.keys(&[ESC]);
    let_go(&s);
    assert!(s.undo().is_empty() && open(&s).is_null(), "Escape");
    let m = press(&s, first(&s), 0);
    aim(&s, &m, "Dynamic", RMB);
    middle(&s, &m, RMB);
    let_go(&s);
    assert!(s.undo().is_empty(), "let go in its middle");
    press(&s, first(&s), 0);
    let_go(&s);
    assert!(s.undo().is_empty() && s.win(|w| w.menu_log.is_empty()), "a quick click: nothing, no other menu either");
    press(&s, first(&s), 0);
    s.idle(3);
    let_go(&s);
    assert!(s.undo().is_empty(), "held without moving (where the menu's kept in the window too)");
    let m = press(&s, first(&s), 0);
    aim(&s, &m, "Dynamic", RMB);
    s.win(|w| w.w -= 20.0);
    s.idle(1);
    let gone = open(&s).is_null();
    let_go(&s);
    assert!(gone && s.undo().is_empty(), "the window resized");
    let m = press(&s, first(&s), 0);
    aim(&s, &m, "Dynamic", RMB);
    let mut notes = s.notes_of(1);
    notes[0].p = 75;
    s.set_notes(1, 0, &notes);
    s.idle(1);
    let_go(&s);
    assert!(s.undo().is_empty(), "the score changed under it");
}

#[test]
fn its_pages() {
    let _one = alone();
    let s = session(false);
    let m = press(&s, first(&s), 0);
    aim(&s, &m, "Dynamic", RMB);
    middle(&s, &m, RMB | CTRL);
    let page = open(&s)["page"].clone();
    let_go(&s);
    assert!(page == 2 && s.undo().is_empty(), "Ctrl: the second page, what was under the mouse let go");
    for pages in [false, true] {
        for (page, id, choice) in [(2, "Mute", "straight mute"), (3, "Voice", "Voice 2\tCtrl+Alt+2")] {
            let s = session(pages);
            let m = press(&s, first(&s), 0);
            let cap = RMB | PAGE[page - 1];
            middle(&s, &m, cap);
            let m = menu(&s);
            aim(&s, &m, id, cap);
            choose(&s, &m, id, choice, cap);
            s.idle(1);
            let (on, before) = (open(&s)["page"].clone(), s.undo().len());
            let_go(&s);
            assert!(on == page && before == 0 && s.undo().len() == 1, "{id}: page {page}, done once as the button and the modifier are let go together");
            assert!(s.setting(&format!("radial/{id}")).is_empty());
        }
        let s = session(pages);
        let m = press(&s, first(&s), 0);
        aim(&s, &m, "Dynamic", RMB);
        s.mouse((num(&m["x"]) + num(&m["outer"]) - 1.0, num(&m["y"])), RMB | CTRL | SHIFT);
        let r = open(&s);
        assert!(r["page"] == 3 && r["group"].is_null() && r["hover"].is_null(), "Ctrl and Shift: Shift's page, nothing under the mouse: {r}");
        s.mouse(s.win(|w| (w.mx, w.my)), RMB | CTRL);
        let r = open(&s);
        assert!(r["page"] == 2 && r["group"].is_null() && r["hover"].is_null(), "Shift let go: Ctrl's: {r}");
        s.mouse(s.win(|w| (w.mx, w.my)), RMB);
        assert_eq!(open(&s)["page"], 1);
        let_go(&s);
        assert!(s.undo().is_empty());
    }
}

#[test]
fn the_groups_on_each_page() {
    let _one = alone();
    let s = session(false);
    let m = press(&s, first(&s), 0);
    let ids: Vec<Vec<String>> = list(&m["pages"]).iter().map(|p| list(p).iter().map(|g| str_of(&g["label"])).collect()).collect();
    let has = |p: usize, l: &str| ids[p].iter().any(|x| x == l);
    let anywhere = |l: &str| ids.iter().flatten().any(|x| x == l);
    assert!(has(0, "Alterations") && has(0, "Note value"), "{ids:?}");
    assert!(["Mute", "Vibrato", "Ornament", "Tempo", "Written marking"].iter().all(|l| has(1, l)), "{ids:?}");
    assert!(["Beam", "Voice", "8va / 8vb", "Respell (enharmonic)", "Delete"].iter().all(|l| has(2, l)), "{ids:?}");
    assert!(!anywhere("Custom marking") && !anywhere("Note spacing") && !anywhere("Playback") && !anywhere("Lyrics"),
            "one group with Written marking; no note spacing; Push / Pull from MIDI left to the toolbar; Ctrl+L types lyrics: {ids:?}");
    assert!(ids.iter().enumerate().all(|(p, a)| a.iter().all(|l| ids.iter().enumerate().all(|(q, b)| p == q || !b.contains(l)))), "each on one page");
    let mut stem: Vec<String> = list(&group(&m, "Stem").1["children"]).iter().map(|c| str_of(&c["label"])).collect();
    stem.sort();
    assert_eq!(stem, ["Automatic", "Down", "Up"], "X flips the stems");
}

#[test]
fn the_regular_menu_by_the_view_menu() {
    let _one = alone();
    for pages in [false, true] {
        let s = session(pages);
        s.tab_menu("view", "Radial note menu on right-click");
        assert_eq!(s.setting("radial_menu"), "0");
        let text = s.menu_text(first(&s));
        assert!(open(&s).is_null() && text.contains("Articulation") && text.contains("Push to MIDI") && text.contains("Pull from MIDI"), "the regular menu, with Playback: {text}");
        s.tab_menu("view", "Radial note menu on right-click");
        assert_eq!(s.setting("radial_menu"), "1");
    }
    let s = Session::new(orchestra().setting("radial_menu", "0"));
    assert!(s.menu_text(first(&s)).contains("Articulation"), "the regular menu kept as the editor opens");
}

#[test]
fn the_default_dynamic_kept() {
    let _one = alone();
    let s = session(false);
    let m = press(&s, first(&s), 0);
    aim(&s, &m, "Dynamic", RMB);
    choose(&s, &m, "Dynamic", "pp", RMB);
    let_go(&s);
    s.idle(3);
    assert_eq!(default_of(&press(&s, first(&s), 0), "Dynamic"), "ff", "pp chosen, ff still the next menu's");
    let_go(&s);
    let s = session_with(orchestra().setting("radial/Dynamic", "pp"), false);
    assert_eq!(default_of(&press(&s, first(&s), 0), "Dynamic"), "ff", "a choice saved by an earlier version: not used");
}

#[test]
fn treble_and_bass_nearest_the_clef_group() {
    let _one = alone();
    let s = session(false);
    let m = press(&s, first(&s), 0);
    let g = group(&m, "Clef from here").1;
    let ga = num(&g["angle"]);
    let off = |a: f64| ((a - ga + std::f64::consts::PI).rem_euclid(2.0 * std::f64::consts::PI) - std::f64::consts::PI).abs();
    let clefs: Vec<(String, f64)> = list(&g["children"]).iter().map(|c| (str_of(&c["label"]), off(num(&c["angle"])))).collect();
    let mut names: Vec<&str> = clefs.iter().map(|c| c.0.as_str()).collect();
    names.sort();
    assert_eq!(names, ["Alto", "Bass", "Tenor", "Treble"]);
    let d = |l: &str| clefs.iter().find(|c| c.0 == l).unwrap().1;
    assert!(d("Treble").max(d("Bass")) < d("Alto").min(d("Tenor")), "{clefs:?}");
    aim(&s, &m, "Clef from here", RMB);
    for (k, (l, _)) in clefs.iter().enumerate() {
        choose(&s, &m, "Clef from here", l, RMB);
        assert_eq!(open(&s)["hover"], k + 1, "{l} under the mouse there");
    }
    s.keys(&[ESC]);
    let_go(&s);
}

/// a note picked (on a staff, at a tick) and its menu's group (choice) done: how it was drawn crossed before
fn pick(s: &Session, staff: i64, tick: i64, id: &str, choice: Option<&str>) -> i64 {
    let h = s.find(json!({ "staff": staff, "tick": tick, "ids": true })).remove(0);
    let drawn = h["ev"]["cross"].as_i64().unwrap_or(0);
    let m = press(s, s.hit_center(&h), 0);
    let cap = RMB | PAGE[group(&m, id).0 - 1];
    middle(s, &m, cap);
    let m = menu(s);
    aim(s, &m, id, cap);
    if let Some(c) = choice { choose(s, &m, id, c, cap) }
    let_go(s);
    s.idle(2);
    drawn
}

#[test]
fn cross_to_the_other_staff() {
    let _one = alone();
    let grouped = project(vec![track("Piano", vec![]),
                               track("R.H.", vec![item(0.0, 8.0, &[n(0, Q, 72), n(Q, 2 * Q, 74)])]).within(0),
                               track("L.H.", vec![item(0.0, 8.0, &[n(0, Q, 48), n(Q, 2 * Q, 50)])]).within(0)]);
    let grand = project(vec![track("Piano", vec![item(0.0, 8.0, &[n(0, Q, 72), n(Q, 2 * Q, 43)])])]);
    for pages in [false, true] {
        for (name, p, upper, lower) in [("two tracks", grouped.clone(), 1, 2), ("one track's two staves", grand.clone(), 0, 0)] {
            let s = session_with(p, pages);
            let m = press(&s, first(&s), 0);
            let on: Vec<(usize, String)> = list(&m["pages"]).iter().enumerate().flat_map(|(p, g)| list(g).into_iter().map(move |g| (p + 1, str_of(&g["label"])))).collect();
            s.keys(&[ESC]);
            let_go(&s);
            assert!(on.contains(&(3, "Cross to the other staff".into())) && !on.iter().any(|g| g.1 == "Cross to the staff below" || g.1 == "Cross to the staff above"), "{name}: one choice, on Shift's page: {on:?}");
            let mut kept = vec![];
            let mut drawn = vec![pick(&s, 1, 0, "Cross to the other staff", None)];
            kept.push(s.clip_data(upper, 0, "cross"));
            drawn.push(pick(&s, 1, 0, "Cross to the other staff", None));
            kept.push(s.clip_data(upper, 0, "cross"));
            drawn.push(pick(&s, 2, 960, "Cross to the other staff", None));
            kept.push(s.clip_data(lower, 0, "cross"));
            drawn.push(pick(&s, 2, 960, "Cross to the other staff", None));
            kept.push(s.clip_data(lower, 0, "cross"));
            assert_eq!(kept, ["0:1", "", "960:-1", ""], "{name}: across and back, each staff's");
            assert_eq!(drawn, [0, 1, 0, -1], "{name}: drawn on the other staff before going back");
            assert_eq!(s.undo().iter().filter(|u| *u == "cross to the other staff").count(), 4, "{:?}", s.undo());
            s.act("note_menu", json!({ "i": s.find(json!({ "staff": 1, "tick": 0, "ids": true }))[0]["i"] }));
            let text = s.win(|w| w.last_menu.clone());
            assert!(text.contains("Cross to the staff below") && text.contains("Cross to the staff above") && !text.contains("Cross to the other staff"), "the regular menu keeps both: {text}");
        }
    }
}

#[test]
fn written_and_custom_markings() {
    let _one = alone();
    for pages in [false, true] {
        let s = session_with(orchestra().data("custom_markings", "dolce|none\nsempre legato|tenuto"), pages);
        let m = press(&s, first(&s), 0);
        let (page, g) = group(&m, "Written marking");
        let written: Vec<String> = list(&g["children"]).iter().map(|c| str_of(&c["label"])).collect();
        assert!(page == 2 && !list(&m["pages"]).iter().flat_map(|p| list(p)).any(|g| g["label"] == "Custom marking"));
        assert_eq!(written, ["Fingering...", "Chord symbol...", "Rehearsal mark...", "Tempo text (Allegro, Andante...)...", "Breath mark", "Caesura", "Custom: dolce", "Custom: sempre legato", "Add custom marking..."]);
        s.keys(&[ESC]);
        let_go(&s);
        s.act("note_menu", json!({ "i": s.find(json!({ "ids": true }))[0]["i"] }));
        let text = s.win(|w| w.last_menu.clone());
        assert!(text.contains(">Custom marking|") && text.contains(">Written marking|"), "apart in the regular menu: {text}");
    }
}

#[test]
fn one_hairpin_choice() {
    let _one = alone();
    for pages in [false, true] {
        let s = session(pages);
        let m = press(&s, first(&s), 0);
        middle(&s, &m, RMB | CTRL);
        let m = menu(&s);
        let (page, g) = group(&m, "Hairpin");
        let children: Vec<String> = list(&g["children"]).iter().map(|c| str_of(&c["label"])).collect();
        aim(&s, &m, "Hairpin", RMB | CTRL);
        let first_default = default_of(&m, "Hairpin");
        choose(&s, &m, "Hairpin", "Diminuendo\tShift+H", RMB | CTRL);
        let before = s.undo().len();
        let_go(&s);
        assert!(first_default == "Crescendo" && before == 0 && s.undo() == ["diminuendo"], "Diminuendo done once: {first_default} {before} {:?}", s.undo());
        assert!(s.setting("radial/Hairpin").is_empty());
        let on: Vec<String> = list(&m["pages"]).iter().flat_map(|p| list(p)).map(|g| str_of(&g["label"])).collect();
        assert!(page == 2 && !on.iter().any(|l| l == "Crescendo" || l == "Diminuendo"), "{on:?}");
        assert_eq!(children, ["Crescendo", "Diminuendo", "cresc. (text)", "decresc. (text)"]);
        s.idle(3);
        assert_eq!(default_of(&press(&s, first(&s), 0), "Hairpin"), "Crescendo", "still the default");
        s.keys(&[ESC]);
        let_go(&s);
        s.act("note_menu", json!({ "i": s.find(json!({ "ids": true }))[0]["i"] }));
        let text = s.win(|w| w.last_menu.clone());
        assert!(text.contains("Crescendo\tH|") && text.contains("Diminuendo\tShift+H|") && !text.contains("Hairpin") && text.contains("cresc. (text)|") && text.contains("decresc. (text)|"), "{text}");
    }
}
