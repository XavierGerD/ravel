//! Dialogs in the view (view_dialog.rs, field.rs), drawn under the toolbar, their fields typed into through the core.
//! While one's open it takes the keys and the mouse; OK (Enter) gives its values to what asked, which closes it or
//! says what's wrong in it, kept open to fix; Cancel (Esc) closes it. Tab and Shift+Tab between fields, a click
//! focuses one; Ctrl+C, X and V (Ctrl+Insert, Shift+Delete, Shift+Insert) through the clipboard. The time signature's,
//! the tempo's, Page setup's, Engraving settings'; the custom markings', a written marking's, a rit.'s, the credits', Go to bar's;
//! Instrument Setup's and MIDI Setup's, over the setup; a press closing one held: nothing under it gets it.
use crate::common;
use common::*;

fn session_with(p: Project) -> Session { let s = Session::new(p.size(900.0, 700.0)); s.idle(3); s.win(|w| { w.by_hand = true; w.input = None }); s }
fn session() -> Session { session_with(flute(8.0, &[n(0, Q, 72), n(4 * Q, 5 * Q, 79)])) }
fn dialog(s: &Session) -> Value { s.idle(1); s.st()["dialog"].clone() }
/// its fields: text, caret, anchor
fn fields(s: &Session) -> Vec<(String, i64, i64)> {
    list(&dialog(s)["fields"]).iter().map(|f| (str_of(&f["text"]), f["caret"].as_i64().unwrap(), f["anchor"].as_i64().unwrap())).collect()
}
fn field(s: &Session) -> (String, i64, i64) { fields(s).into_iter().next().expect("a dialog open") }
fn f(t: &str, caret: i64, anchor: i64) -> (String, i64, i64) { (t.into(), caret, anchor) }
fn focus(s: &Session) -> Value { dialog(s)["focus"].clone() }
fn error(s: &Session) -> String { str_of(&dialog(s)["error"]) }
fn typed(s: &Session, t: &str) { s.keys(&t.chars().map(|c| if (c as u32) < 256 { c as i64 } else { 0x7500_0000 + c as i64 }).collect::<Vec<_>>()) }
fn hit(s: &Session, id: &str, k: Option<i64>) -> Option<Value> { list(&dialog(s)["hits"]).into_iter().find(|h| h["id"] == id && k.map_or(true, |k| h["k"] == k)) }
fn press_at(s: &Session, h: &Value, dx: Option<f64>, cap: i64) { s.click_with((num(&h["x"]) + dx.unwrap_or(num(&h["w"]) / 2.0), num(&h["y"]) + num(&h["h"]) / 2.0), cap) }
fn drawn(s: &Session) -> Vec<String> { s.idle(1); s.texts().into_iter().map(|o| o.s).collect() }
fn shows(s: &Session, t: &str) -> bool { drawn(s).iter().any(|x| x == t) }
/// the bar menu (a right-click on bar's staff past its note), an item picked
fn bar_menu(s: &Session, item: &str, bar: usize) {
    let h = s.heads();
    s.menu((h[bar - 1].0 + (h[1].0 - h[0].0) * 0.55, h[bar - 1].1), item);
    s.idle(1);
}
fn other(s: &Session) { bar_menu(s, "Time signature at bar 1>Other...", 1) }
fn meters(s: &Session) -> Vec<(i32, i32)> { (0..s.h.tempo_count().unwrap()).filter_map(|i| s.h.tempo_marker(i)).filter(|m| m.num > 0).map(|m| (m.num, m.den)).collect() }
fn tempos(s: &Session) -> Vec<f64> { (0..s.h.tempo_count().unwrap()).filter_map(|i| s.h.tempo_marker(i)).map(|m| (m.bpm * 1000.0).round() / 1000.0).collect() }
/// a dialog of one field opened for the test, holding `value`
fn open_field(s: &Session, value: &str) { s.dialog(json!({ "op": "open", "title": "A dialog", "fields": [{ "label": "Name", "value": hex(value) }] })); s.idle(1) }
const TIME_SIG: &str = "Write the time signature as two numbers, e.g. 7/8 (the lower one 1, 2, 4, 8, 16 or 32), or C for common time and C| for cut time.";
const TEMPO: &str = "Write the beat (q, q., h, h., e or e.: a dot for a dotted note) and the beats per minute, e.g. q. and 60.";
const PAGE: &str = "Enter staff size from 3 to 12 mm, and spacing values from 0 to 12 spaces.";
const KEY_DELETE: i64 = 6579564;
const KEY_LEFT: i64 = 1818584692;
const KEY_RIGHT: i64 = 1919379572;
const KEY_HOME: i64 = 1752132965;
const KEY_INSERT: i64 = 6909555;
const KEY_END: i64 = 6647396;

#[test]
fn a_time_signature_s() {
    let _one = alone();
    let s = session();
    other(&s);
    assert!(dialog(&s)["title"] == "Time signature at bar 1" && s.win(|w| w.last_input.is_none()), "a dialog in the view, not REAPER's");
    assert_eq!(field(&s), f("4/4", 3, 0), "its value, selected");
    assert!(["Time signature at bar 1", "Time signature (e.g. 7/8, C or C|)", "4/4", "OK (Enter)", "Cancel (Esc)"].iter().all(|t| shows(&s, t)), "its title, label, value and buttons drawn");
    typed(&s, "7/8");
    assert_eq!(field(&s), f("7/8", 3, 3), "typing replaces the selection");
    s.keys(&[ENTER]);
    assert!(meters(&s) == [(7, 8)] && dialog(&s).is_null() && !shows(&s, "OK (Enter)"), "Enter: set, closed");
    let s = session();
    other(&s);
    typed(&s, "7/5");
    s.keys(&[ENTER]);
    assert!(error(&s) == TIME_SIG && s.st()["said"].is_null() && meters(&s).is_empty() && field(&s) == f("7/5", 3, 3), "said in the dialog, kept open, nothing changed");
    let words: Vec<String> = drawn(&s).into_iter().filter(|t| t.len() > 4 && TIME_SIG.contains(t.as_str())).collect();
    assert_eq!(words.join(" "), TIME_SIG, "the problem drawn in it");
    s.keys(&[8]);
    typed(&s, "4");
    assert_eq!(field(&s), f("7/4", 3, 3), "Backspace, then typed");
    s.keys(&[ENTER]);
    assert!(meters(&s) == [(7, 4)] && dialog(&s).is_null(), "fixed: set, closed");
    let s = session();
    other(&s);
    typed(&s, "5/4");
    s.keys(&[ESC]);
    assert!(dialog(&s).is_null() && meters(&s).is_empty(), "Esc: closed, nothing changed");
    let s = session();
    call!(ScoreCore_EditorSay, json!({ "id": s.id, "op": "say", "text": "Something." }));
    other(&s);
    assert!(s.st()["said"].is_null() && dialog(&s).is_object(), "opened over a message: the message gone");
    other(&s);
}

#[test]
fn the_keys_and_the_mouse_go_to_it() {
    let _one = alone();
    let s = session();
    s.click(s.heads()[0]);
    let n = s.notes().len();
    open_field(&s, "abc");
    s.keys(&[KEY_HOME, KEY_DELETE]);
    assert!(field(&s) == f("bc", 0, 0) && s.notes().len() == n, "Delete in the dialog: its text, not the selected note");
    s.keys(&[KEY_LEFT]);
    s.keys_with(&[1], CTRL);
    assert_eq!(field(&s), f("bc", 2, 0), "Ctrl+A: all of it selected");
    typed(&s, "é€");
    assert_eq!(field(&s), f("é€", 2, 2), "characters past ASCII typed");
    s.keys(&[9]);
    assert_eq!(focus(&s), 1, "Tab with one field: still that one");
    s.keys(&[ENTER]);
    assert!(dialog(&s).is_null());
    let s = session();
    open_field(&s, "abcdef");
    let b = hit(&s, "field", Some(1)).expect("the field's box");
    assert!(num(&b["w"]) > 100.0);
    press_at(&s, &b, Some(2.0), LMB);
    assert_eq!(field(&s), f("abcdef", 0, 0), "a press at its left: the caret at the start");
    press_at(&s, &b, Some(num(&b["w"]) - 4.0), LMB);
    assert_eq!(field(&s), f("abcdef", 6, 6), "at its right: at the end");
    press_at(&s, &b, Some(2.0), LMB | SHIFT);
    assert_eq!(field(&s), f("abcdef", 0, 6), "Shift+press: the selection to there");
    let y = num(&b["y"]) + num(&b["h"]) / 2.0;
    s.drag((num(&b["x"]) + 2.0, y), (num(&b["x"]) + num(&b["w"]) - 4.0, y));
    assert_eq!(field(&s), f("abcdef", 6, 0), "a drag: the text it crossed selected");
    s.click(s.heads()[0]);
    assert!(!s.notes().iter().any(|n| n.sel) && dialog(&s).is_object(), "a click on the score under it: nothing selected, the dialog kept");
    press_at(&s, &hit(&s, "cancel", None).unwrap(), None, LMB);
    assert!(dialog(&s).is_null(), "Cancel clicked: closed");
    let s = session();
    other(&s);
    typed(&s, "3/4");
    press_at(&s, &hit(&s, "ok", None).unwrap(), None, LMB);
    assert!(meters(&s) == [(3, 4)] && dialog(&s).is_null(), "OK clicked: set, closed");
}

#[test]
fn in_the_view_s_overlay() {
    let _one = alone();
    let s = session_with(flute(8.0, &[n(0, Q, 72), n(4 * Q, 5 * Q, 79)]).setting("page", "1"));
    let over = |s: &Session| { s.idle(2); let o = s.win(|w| w.overlay.clone()); o.lines().filter(|l| l.starts_with("T ")).map(|l| common::draw::unhex(l.rsplit(' ').next().unwrap())).collect::<Vec<_>>() };
    open_field(&s, "abc");
    let o = over(&s);
    assert!(s.win(|w| w.attached) && ["A dialog", "Name", "abc", "OK (Enter)"].iter().all(|t| o.iter().any(|x| x == t)), "{o:?}");
    typed(&s, "x");
    let o = over(&s);
    assert!(o.iter().any(|x| x == "x") && !o.iter().any(|x| x == "abc"), "typed, drawn");
    s.keys(&[ESC]);
    assert!(!over(&s).iter().any(|x| x == "A dialog"), "closed, gone from the overlay");
}

#[test]
fn several_fields() {
    let _one = alone();
    let s = session();
    bar_menu(&s, "Tempo at bar 1...", 1);
    assert!(fields(&s) == [f("q", 1, 0), f("120", 3, 0)] && focus(&s) == 1 && s.win(|w| w.last_input.is_none()), "the tempo's: two fields, the beat's focused and selected");
    assert!(shows(&s, "Beat (q, q., h, h., e, e.)") && shows(&s, "Beats per minute"));
    s.keys(&[9]);
    assert!(focus(&s) == 2 && fields(&s)[1] == f("120", 3, 0), "Tab: the next, its value selected");
    typed(&s, "90");
    s.keys(&[ENTER]);
    assert!(tempos(&s) == [90.0] && dialog(&s).is_null(), "Enter from the second: set, closed: {:?}", tempos(&s));
    let s = session();
    bar_menu(&s, "Tempo at bar 1...", 1);
    s.keys(&[9]);
    s.keys_with(&[9], SHIFT);
    assert!(focus(&s) == 1 && fields(&s)[0] == f("q", 1, 0), "Shift+Tab: back to the first, its value selected");
    typed(&s, "q.");
    s.keys(&[9]);
    typed(&s, "60");
    s.keys(&[9]);
    assert_eq!(focus(&s), 1, "Tab past the last: the first again");
    s.keys(&[ENTER]);
    assert!(tempos(&s) == [90.0] && dialog(&s).is_null(), "a dotted quarter at 60: 90 quarters a minute");
    let s = session();
    bar_menu(&s, "Tempo at bar 1...", 1);
    typed(&s, "w");
    s.keys(&[ENTER]);
    assert!(error(&s) == TEMPO && fields(&s) == [f("w", 1, 1), f("120", 3, 0)] && tempos(&s).is_empty(), "a bad beat: said, its fields kept: {:?}", tempos(&s));
    s.keys_with(&[1], CTRL);
    typed(&s, "q");
    s.keys(&[9]);
    typed(&s, "100");
    s.keys(&[ENTER]);
    assert!(tempos(&s) == [100.0] && dialog(&s).is_null(), "fixed");
    let s = session();
    bar_menu(&s, "Tempo at bar 1...", 1);
    let f2 = hit(&s, "field", Some(2)).unwrap();
    press_at(&s, &f2, Some(num(&f2["w"]) - 4.0), LMB);
    assert!(focus(&s) == 2 && fields(&s)[1] == f("120", 3, 3), "a click in the second: focused, the caret at its end");
    s.keys(&[8]);
    typed(&s, "5");
    s.keys(&[ENTER]);
    assert_eq!(tempos(&s), [125.0]);
}

#[test]
fn page_setup_s() {
    let _one = alone();
    let s = session();
    let page_setup = |s: &Session| s.tab_menu("layout", "Page setup...");
    page_setup(&s);
    let shown: Vec<String> = fields(&s).into_iter().map(|f| f.0).collect();
    assert!(dialog(&s)["title"] == "Page setup" && shown.len() == 7
            && ["Staff size (mm, 3 to 12)", "Default staff spacing (0 to 12 spaces)", "Default space between groups (0 to 12 spaces)", "Paper (A4, Letter landscape, 230 x 305...)",
                "Margins (mm, 3 to 40)", "Cue notes' size (to a note's, 0.2 to 1)", "Bar numbers"].iter().all(|t| shows(&s, t)), "seven fields: {shown:?}");
    let (mm, gap) = (shown[0].clone(), shown[1].clone());                  // (what it opens with: the stored values)
    s.keys(&[9, 9]);
    typed(&s, "4");
    s.keys(&[ENTER]);
    assert!(s.setting("default_group_gap") == "4" && s.setting("staff_mm") == mm && s.setting("default_staff_gap") == gap && dialog(&s).is_null(), "the space between groups set, the rest kept");
    let papers = |s: &Session| (s.setting("paper_w"), s.setting("paper_h"), s.setting("margin"));
    page_setup(&s);
    s.keys(&[9, 9, 9]);
    typed(&s, "letter landscape");
    s.keys(&[9]);
    typed(&s, "15.5");
    s.keys(&[ENTER]);
    assert!(shown[3..6] == ["A4", "12", "0.5"] && papers(&s) == ("279.4".into(), "215.9".into(), "15.5".into()) && dialog(&s).is_null(), "Letter on its side, wider margins: {:?}", papers(&s));
    page_setup(&s);
    assert_eq!(fields(&s).into_iter().map(|f| f.0).collect::<Vec<_>>()[3..6], ["Letter landscape", "15.5", "0.5"], "shown by its name");
    s.keys(&[9, 9, 9]);
    typed(&s, "B9");
    s.keys(&[ENTER]);
    assert!(error(&s).starts_with("Write the paper as A4") && papers(&s).0 == "279.4", "a paper not known: said, nothing changed");
    s.keys(&[ESC]);
    page_setup(&s);
    typed(&s, "2");
    s.keys(&[ENTER]);
    assert!(error(&s) == PAGE && s.setting("staff_mm") == mm, "a 2 mm staff: said, nothing changed");
    s.keys(&[ESC]);
    assert!(dialog(&s).is_null());
}

#[test]
fn page_setup_s_bar_numbers() {
    let _one = alone();
    let s = session();
    let page_setup = |s: &Session| s.tab_menu("layout", "Page setup...");
    // (to the slider, the last field, a stop along: OK)
    let picked = |s: &Session, by: i64| { page_setup(s); s.keys(&[9; 6]); s.keys(&[by]); s.keys(&[ENTER]); };
    page_setup(&s);
    assert!(shows(&s, "Bar numbers") && shows(&s, "Every bar") && fields(&s)[6].0 == "0", "a slider, at every bar: {:?}", fields(&s));
    s.keys(&[ESC]);
    let n = s.undo().len();
    picked(&s, KEY_RIGHT);
    assert!(s.data("bar_numbers") == "system" && dialog(&s).is_null() && s.undo().len() == n + 1, "a line's first bar only: kept with the project, one step");
    page_setup(&s);
    assert!(shows(&s, "Start of each line") && fields(&s)[6].0 == "1", "opened at the project's: {:?}", fields(&s));
    s.keys(&[ESC]);
    picked(&s, KEY_RIGHT);
    assert_eq!(s.data("bar_numbers"), "none", "hidden");
    picked(&s, KEY_RIGHT);
    assert_eq!(s.data("bar_numbers"), "none", "no stop past the last");
    s.keys(&[26]);
    assert_eq!(s.data("bar_numbers"), "system", "undone");
    picked(&s, KEY_LEFT);
    picked(&s, KEY_LEFT);
    assert_eq!(s.data("bar_numbers"), "", "every bar again");
}

#[test]
fn engraving_settings_the_stems_length() {
    let _one = alone();
    let s = session();
    let engraving = |s: &Session| s.tab_menu("layout", "Engraving settings...");
    // (the quarter's stem, C5's: down, from its notehead's middle to its end)
    let stem = |s: &Session| { s.idle(2); let h = s.hit(0, 72); num(&h["ev"]["tip"]) - (num(&h["y1"]) + num(&h["y2"])) / 2.0 };
    let was = stem(&s);
    engraving(&s);
    assert!(dialog(&s)["title"] == "Engraving settings" && shows(&s, "Beam and flag distance from the notehead (spaces, 2 to 6)")
            && fields(&s).len() == 1 && field(&s).0 == "2.5", "one field, at 2.5 spaces: {:?}", fields(&s));
    let n = s.undo().len();
    s.keys(&[KEY_DELETE; 3]);
    typed(&s, "4.5");
    s.keys(&[ENTER]);
    let now = stem(&s);
    assert!(dialog(&s).is_null() && s.data("stem_len") == "4.5" && s.setting("stem_len") == "4.5" && s.undo().len() == n + 1,
            "4.5 typed: kept with the project and for new ones, one step");
    assert!(was > 0.0 && (now / was - 4.5 / 2.5).abs() < 0.02, "...the stem that much longer: {was} then {now}");
    engraving(&s);
    assert_eq!(field(&s).0, "4.5", "opened at the project's");
    s.keys(&[KEY_DELETE; 3]);
    typed(&s, "9");
    s.keys(&[ENTER]);
    assert!(error(&s).starts_with("Enter the beams' and flags' distance") && s.data("stem_len") == "4.5", "9: said, nothing changed");
    s.keys(&[ESC]);
    s.keys(&[26]);
    assert!((stem(&s) - was).abs() < 1e-6 && s.data("stem_len") != "4.5", "undone: the stem as it was");
}

#[test]
fn the_clipboard() {
    let _one = alone();
    let s = session();
    let clip = |s: &Session| s.win(|w| w.clipboard.clone());
    open_field(&s, "sul tasto");
    s.keys_with(&[3], CTRL);
    assert!(clip(&s) == "sul tasto" && field(&s) == f("sul tasto", 9, 0), "Ctrl+C: what's selected copied, the field kept");
    s.keys(&[KEY_END]);
    s.keys_with(&[22], CTRL);
    assert_eq!(field(&s), f("sul tastosul tasto", 18, 18), "Ctrl+V: pasted at the caret");
    s.keys_with(&[KEY_LEFT; 5], SHIFT);
    s.keys_with(&[24], CTRL);
    assert!(field(&s) == f("sul tastosul ", 13, 13) && clip(&s) == "tasto", "Ctrl+X: the selection cut");
    s.keys(&[ESC]);
    open_field(&s, "");
    s.keys_with(&[22], CTRL);
    assert_eq!(field(&s).0, "tasto", "pasted in the next dialog");
    s.keys(&[ESC]);
    open_field(&s, "abc");
    s.keys_with(&[3], CTRL);
    assert_eq!(clip(&s), "abc", "Ctrl+C on opening (all of it selected): copied");
    s.keys(&[KEY_END]);
    s.keys_with(&[3], CTRL);
    s.keys_with(&[24], CTRL);
    assert!(clip(&s) == "abc" && field(&s) == f("abc", 3, 3), "Ctrl+C and X with nothing selected: nothing copied or cut");
    s.keys_with(&[1], CTRL);
    s.keys_with(&[KEY_DELETE], SHIFT);
    assert!(field(&s) == f("", 0, 0) && clip(&s) == "abc", "Shift+Delete: cut");
    s.keys_with(&[KEY_INSERT], SHIFT);
    assert_eq!(field(&s), f("abc", 3, 3), "Shift+Insert: pasted");
    s.keys_with(&[1], CTRL);
    s.win(|w| w.clipboard = "x".into());
    s.keys_with(&[KEY_INSERT], CTRL);
    assert_eq!(clip(&s), "abc", "Ctrl+Insert: copied");
    s.keys(&[ESC]);
    // (its line breaks as spaces; an empty one: nothing pasted)
    s.win(|w| w.clipboard = "pizz.\r\narco".into());
    open_field(&s, "sul tasto");
    s.keys_with(&[22], CTRL);
    assert_eq!(field(&s), f("pizz. arco", 10, 10), "pasted, on one line, over the selection");
    s.keys_with(&[KEY_LEFT; 4], SHIFT);
    s.keys_with(&[24], CTRL);
    assert!(clip(&s) == "arco" && field(&s) == f("pizz. ", 6, 6));
    s.win(|w| w.clipboard.clear());
    s.keys_with(&[22], CTRL);
    assert_eq!(field(&s), f("pizz. ", 6, 6), "an empty clipboard: nothing pasted");
}

/// a right-click on note 2, its menus answered in turn
fn note_menu(s: &Session, picks: &[&str]) {
    s.win(|w| { w.menus = picks.iter().map(|p| Pick::Named(p.to_string())).collect(); w.last_input = None });
    s.click_with(s.heads()[1], RMB);
    s.idle(1);
    s.win(|w| w.menus.clear());
}
const RIT: &str = "Tempo (rit., accel., a tempo...)>rit. (gradually slower)...";
const A_TEMPO: &str = "Tempo (rit., accel., a tempo...)>a tempo";

#[test]
fn the_score_s_small_dialogs() {
    let _one = alone();
    let s = session();
    note_menu(&s, &["Custom marking>Add custom marking..."]);
    assert!(dialog(&s)["title"] == "Add technique or marking" && field(&s) == f("", 0, 0) && s.win(|w| w.last_input.is_none()), "Add custom marking...: in the view");
    typed(&s, "largo");
    s.win(|w| { w.menus = [Pick::Named("Pizzicato".into())].into(); w.menu_log.clear() });
    s.keys(&[ENTER]);
    assert!(s.data("custom_markings").contains("largo") && dialog(&s).is_null() && s.win(|w| w.menu_log.len()) == 1, "OK: the effect asked, largo in the dictionary");
    let kept = s.data("custom_markings");
    note_menu(&s, &["Custom marking>Add custom marking..."]);
    typed(&s, "largo");
    s.win(|w| w.menu_log.clear());
    s.keys(&[ENTER]);
    assert!(error(&s) == "That marking is already in the dictionary." && s.win(|w| w.menu_log.is_empty()) && s.data("custom_markings") == kept, "largo again: said, no menu");
    s.keys(&[ESC]);
    let steps = s.undo().len();
    note_menu(&s, &["Written marking>Fingering..."]);
    assert!(dialog(&s)["title"] == "Fingering" && dialog(&s)["fields"][0]["label"] == "Fingering");
    typed(&s, &"1".repeat(81));
    s.keys(&[ENTER]);
    assert!(error(&s) == "Marking text must be 80 characters or fewer." && s.undo().len() == steps);
    s.keys_with(&[1], CTRL);
    typed(&s, "3");
    s.keys(&[ENTER]);
    assert!(dialog(&s).is_null() && s.undo().len() > steps && shows(&s, "3"), "3: written, closed");
    // a rit.'s tempo: its guess selected; one ending faster said
    let s = session();
    bar_menu(&s, RIT, 1);
    assert!(dialog(&s)["title"] == "rit. from 120" && field(&s) == f("90", 2, 0), "rit.: its guess selected: {}", dialog(&s));
    typed(&s, "500");
    s.keys(&[ENTER]);
    assert!(error(&s).starts_with("A rit. ends slower") && tempos(&s).is_empty());
    s.keys_with(&[1], CTRL);
    typed(&s, "90");
    s.keys(&[ENTER]);
    assert!(dialog(&s).is_null() && tempos(&s).contains(&90.0), "90: the rit. written: {:?}", tempos(&s));
    // (the beat in force and the tempo to go back to)
    let s = session_with(flute(8.0, &[n(0, Q, 72), n(4 * Q, 5 * Q, 79)]).data("tempo_beats", "0.000000:1.5000;"));
    bar_menu(&s, RIT, 1);
    assert!(dialog(&s)["title"] == "rit. from 80" && dialog(&s)["fields"][0]["label"] == "Tempo it reaches (dotted quarter notes per minute)" && field(&s).0 == "60",
            "a rit. from a tempo counted in dotted quarters: asked in those: {}", dialog(&s));
    s.keys(&[ESC]);
    bar_menu(&s, A_TEMPO, 2);
    assert!(s.notice().unwrap_or_default().contains("there is no rit. or accel.") && tempos(&s).is_empty(), "a tempo with no rit. before it: said, nothing written");
    // (bar 1 slowing from 110 to 70: its second marker at bar 2's start)
    let rit = |t: f64| vec![Mk { lin: true, ..mk(0.0, 110.0, 4, 4) }, mk(t, 70.0, 0, 0)];
    let mut t = 2.7;
    for _ in 0..20 { let q = flute(8.0, &[]).markers(&rit(t)).host().time_qn(t).unwrap(); t *= 4.0 / q }
    let s = session_with(flute(8.0, &[n(0, Q, 72), n(4 * Q, 5 * Q, 79)]).markers(&rit(t)));
    bar_menu(&s, A_TEMPO, 2);
    assert_eq!(tempos(&s).last().map(|t| t.round()), Some(110.0), "a tempo at bar 2, after bar 1's rit.: back to the tempo before it: {:?}", tempos(&s));
}

#[test]
fn the_credits_and_go_to_bar() {
    let _one = alone();
    let s = session_with(flute(8.0, &[n(0, Q, 72), n(4 * Q, 5 * Q, 79)]).data("credit_title", "Old"));
    s.tab_menu("score", "Title, subtitle, composer, lyricist...");
    let labels: Vec<String> = list(&dialog(&s)["fields"]).iter().map(|f| str_of(&f["label"])).collect();
    assert!(labels == ["Title", "Subtitle", "Composer", "Lyricist"] && fields(&s)[0] == f("Old", 3, 0), "four fields, what they hold: {labels:?} {:?}", fields(&s));
    typed(&s, "Sonata | in C");
    s.keys(&[9, 9]);
    typed(&s, "Anon.");
    s.keys(&[ENTER]);
    assert!(dialog(&s).is_null());
    assert_eq!(["title", "subtitle", "composer", "lyricist"].map(|k| s.data(&format!("credit_{k}"))), ["Sonata | in C", "", "Anon.", ""], "the title (a | kept) and the composer");
    let s = session();
    s.keys_with(&[7], CTRL);
    assert!(dialog(&s)["title"] == "Go to bar" && str_of(&dialog(&s)["fields"][0]["label"]).starts_with("Bar number (1-"), "Ctrl+G: Go to bar in the view");
    typed(&s, "2");
    s.keys(&[ENTER]);
    assert!(s.h.edit_cursor() == Some(2.0) && dialog(&s).is_null(), "the cursor at bar 2 (2 s at 120 in 4/4): {:?}", s.h.edit_cursor());
}

fn setup_open(s: &Session) { s.tab_menu("score", "Instrument setup"); s.idle(2); assert!(!s.st()["setup"].is_null()) }
fn setup_cell(s: &Session, col: &str) { s.win(|w| w.last_input = None); s.act("setup_cell", json!({ "row": 1, "col": col })); s.idle(2) }
fn setup_is_open(s: &Session) -> bool { !s.st()["setup"].is_null() }

#[test]
fn instrument_setup_s() {
    let _one = alone();
    let s = session();
    setup_open(&s);
    let was = s.h.track_name(s.track(0)).unwrap();
    setup_cell(&s, "name");
    let order: Vec<String> = drawn(&s).into_iter().filter(|t| t == "Instrument Setup" || t == "Instrument name (the track's name)").collect();
    assert!(field(&s) == f(&was, was.chars().count() as i64, 0) && order == ["Instrument Setup", "Instrument name (the track's name)"] && s.win(|w| w.last_input.is_none()),
            "the name: in the view over Instrument Setup, drawn after it: {order:?}");
    typed(&s, "Oboe");
    s.keys(&[ENTER]);
    assert!(s.h.track_name(s.track(0)).as_deref() == Some("Oboe") && dialog(&s).is_null() && setup_is_open(&s), "Enter: renamed, the setup kept");
    setup_cell(&s, "name");
    s.keys(&[ESC]);
    assert!(dialog(&s).is_null() && setup_is_open(&s), "Esc: the dialog closed, the setup kept");
    s.keys(&[ESC]);
    assert!(!setup_is_open(&s), "the next Esc closes the setup");
    let s = session();
    setup_open(&s);
    setup_cell(&s, "trans");
    assert!(dialog(&s)["title"] == "Transposition: written pitch minus sounding pitch" && field(&s) == f("0", 1, 0));
    typed(&s, "2.5");
    s.keys(&[ENTER]);
    assert!(error(&s) == "Enter a whole number of semitones, + up or - down (a B-flat instrument: 2)." && s.track_data(0, "transposition").is_empty(), "2.5: said, nothing set");
    s.keys_with(&[1], CTRL);
    typed(&s, "2");
    s.keys(&[ENTER]);
    assert!(!s.track_data(0, "transposition").is_empty() && dialog(&s).is_null() && setup_is_open(&s), "2: set, the setup kept");
    setup_cell(&s, "trans");
    assert_eq!(field(&s).0, "+2", "shown again as set");
    s.keys(&[ESC]);
    setup_cell(&s, "abbr");
    assert!(str_of(&dialog(&s)["title"]).starts_with("Abbreviation (page mode"));
    typed(&s, "Ob.");
    s.keys(&[ENTER]);
    assert!(s.track_data(0, "abbr") == "Ob." && dialog(&s).is_null());
}

#[test]
fn midi_setup_s() {
    let _one = alone();
    let dir = folder("view-dialogs");
    let s = Session::with(flute(8.0, &[n(0, Q, 72), n(4 * Q, 5 * Q, 79)]).size(900.0, 700.0), |w, _| w.resources = dir.to_str().unwrap().into());
    s.idle(3);
    s.win(|w| { w.by_hand = true; w.input = None });
    setup_open(&s);
    setup_cell(&s, "midi");
    let profiles = dir.join("ScoreEditor/MIDI Profiles");
    let files = || { let mut v: Vec<String> = std::fs::read_dir(&profiles).map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default(); v.sort(); v };
    s.act("midi_new", json!({}));
    typed(&s, "   ");
    s.keys(&[ENTER]);
    assert!(error(&s) == "Give the profile a name." && files().is_empty(), "a blank name: said, nothing made");
    s.keys_with(&[1], CTRL);
    typed(&s, "Mine");
    s.keys(&[ENTER]);
    assert!(files() == ["Mine.json"] && dialog(&s).is_null() && s.track_data(0, "midi_profile") == "Mine", "Mine: made and shown");
    s.act("midi_duplicate", json!({}));
    assert_eq!(field(&s), f("Mine copy", 9, 0), "Duplicate...: its name offered");
    s.keys(&[ENTER]);
    assert!(files() == ["Mine copy.json", "Mine.json"] && s.track_data(0, "midi_profile") == "Mine copy");
    s.act("midi_rename", json!({}));
    typed(&s, "Mine");
    s.keys(&[ENTER]);
    assert!(!error(&s).is_empty() && files() == ["Mine copy.json", "Mine.json"], "renamed to a name taken: said");
    s.keys_with(&[1], CTRL);
    typed(&s, "Other");
    s.keys(&[ENTER]);
    assert!(files() == ["Mine.json", "Other.json"] && dialog(&s).is_null(), "renamed");
    s.act("midi_rule", json!({ "mark": "mf", "t": "keyswitch" }));
    let labels: Vec<String> = list(&dialog(&s)["fields"]).iter().map(|f| str_of(&f["label"])).collect();
    assert_eq!(labels, ["Note (C1 or 24)", "Velocity", "Channel"], "a rule's MIDI (a keyswitch): three fields");
    typed(&s, "X9");
    s.keys(&[ENTER]);
    assert!(!error(&s).is_empty(), "a note that can't be one: said");
    s.keys_with(&[1], CTRL);
    typed(&s, "C2");
    s.keys(&[ENTER]);
    let rule = serde_json::from_str::<Value>(&std::fs::read_to_string(profiles.join("Other.json")).unwrap()).unwrap()["rules"]["mf"].clone();
    assert!(dialog(&s).is_null() && rule["type"] == "keyswitch" && rule["note"] == 36, "C2: the rule set: {rule}");
    s.act("midi_profile", json!({ "picked": 4 }));                                       // (None, Sample, Mine, Other)
    let d = drawn(&s);
    assert!(s.track_data(0, "midi_profile") == "Other" && d.iter().any(|t| t == "Keyswitch") && d.iter().any(|t| t.starts_with("C2")), "picked again: the rule as its file has it");
}

#[test]
fn a_press_on_ok_held() {
    let _one = alone();
    let s = session();
    open_field(&s, "x");
    let o = hit(&s, "ok", None).unwrap();
    let at = (num(&o["x"]) + num(&o["w"]) / 2.0, num(&o["y"]) + num(&o["h"]) / 2.0);
    for _ in 0..4 { s.mouse(at, LMB) }
    let closed = dialog(&s).is_null();
    s.mouse(at, 0);
    s.idle(1);
    assert!(closed && s.st()["dialog_held"] != true && s.undo().is_empty() && !s.notes().iter().any(|n| n.sel), "closed, the score under it not pressed");
    s.click(s.heads()[0]);
    assert!(s.notes().iter().any(|n| n.sel), "then a click on the score works");
}
