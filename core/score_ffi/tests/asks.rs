//! What an act asks before it's done (asks.rs), held by the core with the act: a dialog's OK and a question's yes do it
//! there; what was typed wrong said in the dialog, opened again; opened by a press, its release isn't a press in it; a
//! dialog then a menu; a question answered no, or another message in its place: nothing done.
use crate::common;
use common::*;

fn session(p: Project) -> Session {
    let s = Session::new(p.setting("page", "1").size(1100.0, 700.0));
    s.idle(3);
    s.win(|w| { w.input = None; w.by_hand = true });
    s
}
fn four() -> Project { flute(8.0, &[n(0, Q, 72), n(Q, 2 * Q, 74), n(2 * Q, 3 * Q, 76), n(4 * Q, 5 * Q, 77)]) }
fn dialog(s: &Session) -> Value { s.st()["dialog"].clone() }
/// what's in the dialog's field replaced by this
fn typed(s: &Session, text: &str) { s.keys_with(&[1], CTRL); s.typed(text) }

#[test]
fn a_dialog_s_ok_does_its_act() {
    let _one = alone();
    let s = session(four());
    say_it(&s, "Said.");
    let r = s.act("time_signature", json!({ "m": 1 }));
    let d = dialog(&s);
    assert!(r["asked"] == true && r["ask"].is_null() && d["title"] == "Time signature at bar 2" && s.st()["said"].is_null() && s.undo().is_empty(),
            "its dialog open, the message gone, nothing done yet: {r} {d}");
    typed(&s, "7/7");
    s.keys(&[ENTER]);
    let d = dialog(&s);
    assert!(!str_of(&d["error"]).is_empty() && d["fields"][0]["text"] == "7/7" && s.undo().is_empty(), "typed wrong: said in it, opened again with what was typed: {d}");
    typed(&s, "3/4");
    s.keys(&[ENTER]);
    assert!(s.undo() == ["time signature 3/4"] && dialog(&s).is_null(), "set right: done, closed");
    s.idle(1);
    assert_eq!(list(&s.layout()["measures"]).len(), 5, "the score read again with it: five bars, not four");
    // (opened by a press where its OK is: the press isn't one on it; pressed again: closed, the press held gets nothing
    // under it till it's let go)
    s.idle(2);
    s.act("page_setup", json!({}));
    s.idle(2);
    let ok = list(&dialog(&s)["hits"]).into_iter().find(|h| h["id"] == "ok").unwrap();
    s.keys(&[ESC]);
    let at = (num(&ok["x"]) + 5.0, num(&ok["y"]) + 5.0);
    s.win(|w| (w.mx, w.my, w.cap) = (at.0, at.1, LMB));
    s.act("page_setup", json!({}));
    s.frame();
    s.frame();
    s.mouse(at, 0);
    assert!(dialog(&s).is_object() && s.undo() == ["time signature 3/4"], "{}", dialog(&s));
    s.mouse(at, LMB);
    let held = s.st()["dialog_held"].clone();
    s.frame();
    s.mouse(at, 0);
    assert!(dialog(&s).is_null() && held == true && s.st()["dialog_held"] != true, "its OK pressed: closed, the press held till let go: {} {held}", dialog(&s));
}
fn say_it(s: &Session, text: &str) { call!(ScoreCore_EditorSay, json!({ "id": s.id, "op": "say", "text": text })); }

#[test]
fn a_dialog_then_a_menu() {
    let _one = alone();
    let s = session(four());
    s.win(|w| w.menu = Pick::At(1));
    s.act("add_marking", json!({ "apply": false }));
    typed(&s, "sul G");
    s.keys(&[ENTER]);
    assert!(s.data("custom_markings") == "sul G|none" && dialog(&s).is_null(), "typed, then picked in a menu: in the dictionary: {:?}", s.data("custom_markings"));
    s.act("add_marking", json!({ "apply": false }));
    typed(&s, "sul G");
    s.keys(&[ENTER]);
    assert_eq!(dialog(&s)["error"], "That marking is already in the dictionary.", "the same again: said in its dialog");
    s.keys(&[ESC]);
}

#[test]
fn a_question_s_yes_does_what_it_asks() {
    let _one = alone();
    let dir = folder("asks");
    let s = Session::with(four().setting("page", "1"), |w, _| w.resources = dir.to_str().unwrap().into());
    s.idle(3);
    s.win(|w| { w.input = None; w.by_hand = true });
    s.tab_menu("score", "Instrument setup");
    s.act("setup_cell", json!({ "row": 1, "col": "midi" }));
    s.act("midi_new", json!({}));
    typed(&s, "Mine");
    s.keys(&[ENTER]);
    let path = dir.join("ScoreEditor/MIDI Profiles/Mine.json");
    let made = path.exists();
    let ask = |s: &Session| { s.act("midi_delete", json!({})); };
    ask(&s);
    let q = s.st()["said"].clone();
    assert!(made && q["yes"] == "Delete" && str_of(&q["text"]).contains("\"Mine\"") && path.exists(), "made, then to be deleted: asked, not done yet: {made} {q}");
    s.keys(&[ESC]);
    assert!(path.exists() && s.st()["said"].is_null(), "Esc: kept");
    ask(&s);
    say_it(&s, "Another.");
    assert!(s.st()["said"]["yes"] == "Delete" && s.notice().as_deref() == Some("Another."), "another message a toast: the question kept");
    s.keys(&[ESC]);
    assert!(path.exists() && s.st()["said"].is_null(), "Esc: kept");
    ask(&s);
    s.keys(&[ENTER]);
    assert!(!path.exists() && s.st()["said"].is_null(), "Enter: deleted");
}
