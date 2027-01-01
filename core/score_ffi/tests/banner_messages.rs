//! Messages as toasts at the top of the score (messages.rs, above.rs) until clicked or 3 seconds go by, the score
//! usable meanwhile, its keys its own; a long one a card in the middle until its OK, Enter or Esc, the text wrapped
//! in it, its own line breaks kept. What a dialog's entry can't be
//! is said in the dialog itself, kept open to fix (the time signature's, the tempo's and the rit.'s: tempo_edits.rs);
//! the exports' in a toast; a question's yes (Enter) and Cancel (Esc), clicked or typed (a MIDI profile deleted:
//! asks.rs, setup.rs), in a card in the middle; a toast over Instrument Setup, clicked there, not what's under it.
use crate::common;
use common::draw::Op;
use common::*;

fn session_with(p: Project) -> Session { let s = Session::new(p); s.idle(3); s }
fn two() -> Project { flute(8.0, &[n(0, Q, 72), n(4 * Q, 5 * Q, 79)]).size(900.0, 700.0) }
fn session() -> Session { session_with(two()) }
fn say(s: &Session, op: Value) { let mut op = op; op["id"] = json!(s.id); call!(ScoreCore_EditorSay, op); s.idle(1) }
fn said(s: &Session) -> Option<String> { s.st()["said"]["text"].as_str().map(String::from) }
/// the toasts shown, oldest first
fn toasts(s: &Session) -> Vec<String> { list(&s.st()["toasts"]).iter().map(str_of).collect() }
/// the toast saying `text`: its button (toast_<id>)
fn toast_of(s: &Session, text: &str) -> String {
    let at = toasts(s).iter().position(|t| t == text).expect(text);
    str_of(&buttons(s).into_iter().filter(|b| str_of(&b["id"]).starts_with("toast_")).nth(at).expect("its button")["id"])
}
fn drawn(s: &Session) -> Vec<String> { s.idle(1); s.texts().into_iter().map(|o| o.s).collect() }
/// whether a message is drawn, its lines as wrapped one after another
fn says(d: &[String], text: &str) -> bool { d.join(" ").contains(text) }
fn buttons(s: &Session) -> Vec<Value> { s.idle(1); list(&call!(ScoreCore_EditorSay, json!({ "id": s.id, "op": "buttons" }))["buttons"]) }
fn press(s: &Session, id: &str) -> bool {
    let Some(b) = buttons(s).into_iter().find(|b| b["id"] == id) else { return false };
    s.click((num(&b["x"]) + num(&b["w"]) / 2.0, num(&b["y"]) + num(&b["h"]) / 2.0));
    s.idle(1);
    true
}
/// what the dialog open says is wrong with its entry (none: no dialog, or nothing wrong); the dialog closed
fn problem(s: &Session) -> Option<String> {
    let e = s.st()["dialog"]["error"].as_str().map(String::from);
    if s.st()["dialog"].is_object() { s.dialog(json!({ "op": "close" })); }
    e
}
/// a right-click on note 2, its menus answered in turn, the dialog with `typed`
fn note_item(s: &Session, picks: &[&str], typed: &str) {
    s.type_in(typed);
    s.win(|w| w.menus = picks.iter().map(|p| Pick::Named(p.to_string())).collect());
    s.click_with(s.heads()[1], RMB);
    s.idle(1);
    s.win(|w| { w.menus.clear(); w.input = None });
}
/// the bar menu (a right-click on bar 1's staff past its note), an item picked
fn bar_item(s: &Session, pick: &str) {
    let h = s.heads();
    s.menu((h[0].0 + (h[1].0 - h[0].0) * 0.55, h[0].1), pick);
    s.idle(1);
}
const TIME_SIG: &str = "Write the time signature as two numbers, e.g. 7/8 (the lower one 1, 2, 4, 8, 16 or 32).";
const TRANS: &str = "Enter a whole number of semitones, + up or - down (a B-flat instrument: 2).";

#[test]
fn a_message_a_toast() {
    let _one = alone();
    let s = session();
    say(&s, json!({ "op": "say", "text": TIME_SIG }));
    let d = drawn(&s);
    assert!(says(&d, TIME_SIG) && !d.iter().any(|t| t == "OK") && said(&s).is_none(), "the message drawn, no OK, nothing to answer: {d:?}");
    let first = s.texts().into_iter().find(|o| TIME_SIG.starts_with(&o.s) && !o.s.is_empty()).unwrap();
    assert!(first.y > 94.0 && first.y < 94.0 + 40.0, "at the top of the score, under the toolbar: {}", first.y);
    let id = toast_of(&s, TIME_SIG);
    assert!(press(&s, &id), "clicked");
    assert!(toasts(&s).is_empty() && !says(&drawn(&s), TIME_SIG), "clicked: gone");
    s.type_in("7/8");
    bar_item(&s, "Time signature at bar 1>Other...");
    assert!(s.h.tempo_marker(0).is_some_and(|m| (m.num, m.den) == (7, 8)), "the score's clicks as before");
    say(&s, json!({ "op": "say", "text": TIME_SIG }));
    s.idle(10);
    assert_eq!(toasts(&s), [TIME_SIG], "kept a while");
    s.win(|w| w.now += 3.1);
    s.idle(1);
    assert!(toasts(&s).is_empty() && !says(&drawn(&s), TIME_SIG), "gone after 3 seconds");
}

#[test]
fn esc_the_next_message_and_the_score_under_it() {
    let _one = alone();
    let s = session();
    s.click(s.heads()[0]);
    say(&s, json!({ "op": "say", "text": "One." }));
    say(&s, json!({ "op": "say", "text": "Two." }));
    let d = drawn(&s);
    let at = |t: &str| d.iter().position(|x| x == t);
    assert!(toasts(&s) == ["One.", "Two."] && at("One.").is_some() && at("Two.") > at("One."), "one under another: {d:?}");
    let selected = |s: &Session| s.notes().iter().any(|n| n.sel);
    s.keys(&[ESC]);
    assert!(!selected(&s) && toasts(&s).len() == 2, "Esc the score's: deselected, the toasts kept");
    s.click(s.heads()[1]);
    assert!(selected(&s) && toasts(&s).len() == 2, "a note clicked under them: selected, the toasts kept");
}

#[test]
fn a_long_message_wrapped() {
    let _one = alone();
    let s = session_with(two().size(560.0, 700.0));
    let long = "This export needs a newer Score Editor extension than the one REAPER has loaded: run the install again, to its end, then restart REAPER.";
    say(&s, json!({ "op": "say", "text": long }));
    s.idle(1);
    let ops = s.texts();
    // (its lines: under the toolbar, a few words each)
    let lines: Vec<&Op> = ops.iter().filter(|o| o.y > 94.0 && o.s.contains(' ') && long.contains(&o.s)).collect();
    let ok = ops.iter().find(|o| o.s == "OK").expect("its OK: a long one a card");
    let last = lines.last().expect("its lines");
    assert!(lines.len() >= 2 && lines.iter().map(|o| o.s.as_str()).collect::<Vec<_>>().join(" ") == long && lines.iter().all(|o| o.x == lines[0].x && o.x + o.w <= 560.0)
            && ok.x + ok.w <= 560.0 && ok.y > last.y, "every word drawn, within the window, its OK at its foot: {:?}", lines.iter().map(|o| (&o.s, o.x, o.y)).collect::<Vec<_>>());
    assert!(lines[0].x > 80.0 && lines[0].y > 94.0 + 100.0 && ok.y < 700.0 - 100.0, "in the middle, not under the toolbar's left: {} {} {}", lines[0].x, lines[0].y, ok.y);
    assert!(toasts(&s).is_empty() && said(&s).as_deref() == Some(long));
    s.keys(&[ENTER]);
    assert!(said(&s).is_none(), "Enter: gone");
    say(&s, json!({ "op": "say", "text": "A path\n\nThis file already exists." }));
    let d = drawn(&s);
    let at = |t: &str| d.iter().position(|x| x == t);
    assert!(at("A path").is_some() && at("This file already exists.") > at("A path"), "its own line breaks kept: {d:?}");
}

#[test]
fn a_question_s_buttons() {
    let _one = alone();
    let s = session();
    let ask = |s: &Session| say(s, json!({ "op": "say", "text": "Replace it?", "yes": "Replace", "act": "setting", "facts": { "name": "perf_log" } }));
    let done = |s: &Session| if s.setting("perf_log") == "1" { 1 } else { 0 };
    ask(&s);
    let d = drawn(&s);
    assert!(["Replace it?", "Replace (Enter)", "Cancel (Esc)"].iter().all(|t| d.iter().any(|x| x == t)) && done(&s) == 0, "in the banner with its yes and Cancel, nothing done yet: {d:?}");
    assert_eq!(buttons(&s).iter().map(|b| str_of(&b["id"])).collect::<Vec<_>>(), ["said_yes", "said_no"]);
    assert!(press(&s, "said_no") && said(&s).is_none() && done(&s) == 0, "Cancel clicked: gone, nothing done");
    ask(&s);
    assert!(press(&s, "said_yes") && said(&s).is_none() && done(&s) == 1, "Replace clicked: gone, done once");
    ask(&s);
    s.keys(&[ESC]);
    assert!(said(&s).is_none() && done(&s) == 1, "Esc: nothing done");
    ask(&s);
    s.keys(&[ENTER]);
    assert!(said(&s).is_none() && done(&s) == 0, "Enter: done (slow frames no longer logged)");
}

#[test]
fn said_in_the_dialog() {
    let _one = alone();
    let s = session();
    note_item(&s, &["Custom marking>Add custom marking..."], &"x".repeat(121));
    assert_eq!(problem(&s).as_deref(), Some("Marking text must be 120 characters or fewer."));
    assert!(s.data("custom_markings").is_empty() && said(&s).is_none());
    note_item(&s, &["Custom marking>Add custom marking...", "Pizzicato"], "largo");
    let kept = s.data("custom_markings");
    assert!(kept.contains("largo") && said(&s).is_none() && s.st()["dialog"].is_null(), "largo added: nothing said: {kept}");
    note_item(&s, &["Custom marking>Add custom marking...", "Pizzicato"], "largo");
    assert_eq!(problem(&s).as_deref(), Some("That marking is already in the dictionary."));
    assert_eq!(s.data("custom_markings"), kept);
    let steps = s.undo().len();
    note_item(&s, &["Written marking>Fingering..."], &"1".repeat(81));
    assert_eq!(problem(&s).as_deref(), Some("Marking text must be 80 characters or fewer."));
    assert_eq!(s.undo().len(), steps, "nothing written");
    let s = session();
    let mm = s.setting("staff_mm");
    s.type_in("2|1|1");
    s.tab_menu("layout", "Page setup...");
    assert_eq!(problem(&s).as_deref(), Some("Enter staff size from 3 to 12 mm, and spacing values from 0 to 12 spaces."));
    assert!(s.setting("staff_mm") == mm && said(&s).is_none(), "the staff size unchanged");
}

fn setup_open(s: &Session) { s.tab_menu("score", "Instrument setup"); s.idle(2); assert!(!s.st()["setup"].is_null()) }

#[test]
fn over_instrument_setup() {
    let _one = alone();
    let s = session();
    setup_open(&s);
    let steps = s.undo().len();
    s.type_in("2.5");
    s.act("setup_cell", json!({ "row": 1, "col": "trans" }));
    assert_eq!(problem(&s).as_deref(), Some(TRANS), "a transposition of 2.5: said in its dialog");
    assert!(s.track_data(0, "transposition").is_empty() && s.undo().len() == steps && said(&s).is_none(), "nothing set");
    say(&s, json!({ "op": "say", "text": TRANS }));
    let order: Vec<String> = drawn(&s).into_iter().filter_map(|t| match t.as_str() {
        "Instrument Setup" => Some(t),
        _ if t.contains(' ') && TRANS.contains(t.as_str()) => Some(TRANS.to_string()),
        _ => None,
    }).collect();
    let at = |t: &str| order.iter().position(|x| x == t);
    assert!(at("Instrument Setup").is_some() && at(TRANS) > at("Instrument Setup"), "the toast over the setup: {order:?}");
    s.win(|w| { w.last_menu.clear(); w.last_input = None });
    let id = toast_of(&s, TRANS);
    assert!(press(&s, &id));
    assert!(toasts(&s).is_empty() && !s.st()["setup"].is_null() && s.win(|w| w.last_menu.is_empty() && w.last_input.is_none()) && !says(&drawn(&s), TRANS),
            "clicked: gone, the setup still open, nothing under it clicked");
    say(&s, json!({ "op": "say", "text": "Kept." }));
    let cell = list(&s.st()["setup"]["cells"]).into_iter().find(|c| c["col"] == "clef").expect("a clef cell");
    s.win(|w| w.last_menu.clear());
    s.click((num(&cell["x"]) + num(&cell["w"]) / 2.0, num(&cell["y"]) + num(&cell["h"]) / 2.0));
    let text = s.win(|w| w.last_menu.clone());
    assert!(text.contains("Treble") && toasts(&s) == ["Kept."], "a setting clicked under a toast: its menu, the toast kept: {text}");
    s.keys(&[ESC]);
    assert!(s.st()["setup"].is_null() && toasts(&s) == ["Kept."], "Esc the setup's: closed");
}

#[test]
fn midi_setup_s() {
    let _one = alone();
    let s = session();
    setup_open(&s);
    s.act("setup_cell", json!({ "row": 1, "col": "midi" }));
    s.type_in("   ");
    s.act("midi_new", json!({}));
    assert_eq!(problem(&s).as_deref(), Some("Give the profile a name."), "a blank name");
    s.act("midi_profile", json!({ "picked": 2 }));
    s.win(|w| w.last_input = None);
    s.act("midi_rename", json!({}));
    assert!(said(&s).is_none() && s.st()["dialog"].is_null(), "the editor's own profile: no rename asked");
}

#[test]
fn the_export_s() {
    let _one = alone();
    let s = session_with(two().setting("page", "1"));
    // (the Export panel's Export..., the format as it offers: SVG)
    s.type_in("");
    s.tab_menu("score", "Export...");
    s.keys(&[ENTER]);
    assert_eq!(s.notice().as_deref(), Some("Give a file to export to."));
    let gone = folder("banner-export").join("no such folder").join("Score");
    s.type_in(&gone.display().to_string());
    s.tab_menu("score", "Export...");
    s.keys(&[ENTER]);
    let t = s.notice().unwrap_or_default();
    assert!(t.starts_with("Export failed: ") && t.contains("Score.svg"), "a file that can't be written: {t}");
}

#[test]
fn the_rubato_help() {
    let _one = alone();
    let s = session();
    bar_item(&s, "Tempo (rit., accel., a tempo...)>Rubato from a recorded take (its item selected in REAPER)");
    let t = s.notice().unwrap_or_default();
    assert!(t.starts_with("No item is selected in REAPER.\n\nRubato from a recorded take gives") && t.contains("Record yourself playing"), "why, then how it goes: {t}");
    let w = s.win(|w| w.w);
    let lines: Vec<Op> = s.texts().into_iter().filter(|o| !o.s.is_empty() && t.contains(&o.s) && (94.0..400.0).contains(&o.y)).collect();
    assert!(lines.len() >= 6 && lines.iter().all(|o| o.x + o.w <= w) && lines.iter().any(|o| o.s.starts_with("1. Record yourself")) && lines.iter().any(|o| o.s.starts_with("2. Select")),
            "wrapped within the window, a line to each of its steps: {:?}", lines.iter().map(|o| &o.s).collect::<Vec<_>>());
    bar_item(&s, "Tempo (rit., accel., a tempo...)>Record rubato (play these bars on your keyboard)");
    let t = s.notice().unwrap_or_default();
    assert!(t.starts_with("These bars have fewer than two notes to follow.\n\nRecord rubato gives") && s.st()["rubato"].is_null(), "{t}");
}
