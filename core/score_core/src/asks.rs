//! What an action asks before it's done (was Score
//! Editor.lua's PV.act's ask and confirm, PV.input's on_ok and PV.ask's on_yes): something typed (its
//! answer's ask: the dialog in the view, view_dialog.rs) or a yes (its confirm: the banner's question,
//! messages.rs). The core puts it to the user and keeps with it the act it's for and that act's facts;
//! OK, or the yes, does it. What was typed wrong is said in the dialog, opened again.
//!
//! The answer to OK or a yes: { done = the act's answer }, for the script to do its part of (a menu
//! shown, a command run: PV.acted).

use serde_json::{json, Value};

use crate::desk::Desk;
use crate::frame;

/// the act a dialog or a question is for, and its facts
#[derive(Clone, Debug, PartialEq)]
pub struct Asked { pub act: String, pub facts: Value }

impl Asked {
    /// (none: a dialog or a message for no act)
    pub fn of(v: &Value) -> Option<Asked> {
        let act = v.get("act").and_then(Value::as_str)?.to_string();
        Some(Asked { act, facts: v.get("facts").filter(|f| f.is_object()).cloned().unwrap_or(json!({})) })
    }
}

/// an action done (frame.rs's act), and what it asks first put to the user (asked in the answer: a
/// dialog is open for it). held: the left button is down (its release isn't a press in the dialog)
pub fn act(desk: &mut dyn Desk, op: &Value) -> Result<Value, String> {
    let mut r = frame::act(desk, op)?;
    let Some(map) = r.as_object_mut() else { return Ok(r) };
    let (ask, confirm) = (map.remove("ask"), map.remove("confirm"));
    let ed = desk.act().ed;
    if let Some(d) = ask {
        let text = |v: &Value| v.as_str().unwrap_or("").to_string();
        let fields = d["fields"].as_array().into_iter().flatten().map(|f| (text(&f[0]), text(&f[1]), f[2].as_f64().unwrap_or(0.0))).collect();
        ed.open_dialog(&text(&d["title"]), fields, op.get("held").is_some_and(|v| v == true), Asked::of(&d));
        // (a field with stops after its room: a slider)
        for (k, f) in d["fields"].as_array().into_iter().flatten().enumerate() {
            if let Some(s) = f[3].as_array() { ed.dialog_slider(k + 1, s.iter().map(text).collect()) }
        }
        map.insert("asked".into(), json!(true));
    }
    // (with a title: a popup in the middle of the score's room)
    if let Some(q) = confirm {
        let (text, yes) = (q["text"].as_str().unwrap_or(""), q["yes"].as_str().unwrap_or("OK"));
        match q["title"].as_str() { Some(t) => ed.ask_popup(t, text, yes, Asked::of(&q)), None => ed.ask(text, yes, Asked::of(&q)) }
    }
    // (what was typed for it, or picked after that, can't be: said in its dialog)
    if let Some(e) = map.get("problem").and_then(Value::as_str) { ed.reopen_dialog(e) }
    Ok(r)
}

/// a dialog's OK, or a question's yes: what it was for, done (typed: the dialog's values)
fn done(desk: &mut dyn Desk, q: Asked, typed: Option<Value>, held: bool) -> Result<Value, String> {
    let mut op = q.facts;
    op["act"] = json!(q.act);
    op["held"] = json!(held);
    if let Some(t) = typed { op["typed"] = t }
    let mut r = act(desk, &op)?;
    if r.get("did").is_none() { r["did"] = json!(q.act) }
    Ok(json!({ "done": r }))
}

/// the dialog's answer (view_dialog.rs's dialog_call) to a key or the mouse: its OK done, when the
/// dialog is for an act; any other as it is
pub fn dialog(desk: &mut dyn Desk, op: &Value) -> Result<Value, String> {
    let answer = desk.dialog(op)?;
    if answer["act"] != "ok" { return Ok(answer) }
    let Some(q) = desk.act().ed.last_dialog.as_ref().and_then(|d| d.asked.clone()) else { return Ok(answer) };
    let held = op["left"] == true || op["cap"].as_i64().unwrap_or(0) & 1 == 1;
    let r = done(desk, q, Some(answer["values"].clone()), held)?;
    // (a menu may come after it, or a command of the script's: what's wrong then still said in the dialog)
    if r["done"].get("pick").is_none() && r["done"].get("run").is_none() { desk.act().ed.last_dialog = None }
    Ok(r)
}

/// the banner's message answered: yes (its OK, a question's yes, Enter) or no (Cancel, Esc)
pub fn said(desk: &mut dyn Desk, yes: bool, held: bool) -> Result<Value, String> {
    match desk.act().ed.answer(yes) { Some(q) => done(desk, q, None, held), None => Ok(json!({})) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Editor;

    #[test]
    fn what_each_is_for() {
        let q = Asked::of(&json!({ "act": "tempo", "facts": { "m": 2 }, "title": "Tempo" })).unwrap();
        assert_eq!((q.act.as_str(), &q.facts), ("tempo", &json!({ "m": 2 })));
        assert_eq!(Asked::of(&json!({ "act": "credits" })).unwrap().facts, json!({}), "no facts: none");
        assert_eq!(Asked::of(&json!({ "title": "x" })), None);
        // (kept with the dialog: closed by OK, opened again to fix)
        let mut e = Editor::default();
        e.say("Said.");
        e.open_dialog("Tempo", vec![("BPM".into(), "120".into(), 0.0)], false, Some(q.clone()));
        assert_eq!(e.said, None, "a message shown: let go");
        e.dialog_key(13, 0);
        assert_eq!(e.last_dialog.as_ref().unwrap().asked, Some(q.clone()));
        e.reopen_dialog("BPM: more than 0.");
        assert_eq!(e.dialog.as_ref().unwrap().asked, Some(q));
        e.dialog_key(27, 0);
        assert_eq!((&e.dialog, &e.last_dialog), (&None, &None), "Esc: nothing done, nothing kept");
    }
}
