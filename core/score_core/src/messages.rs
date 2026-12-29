//! What the editor says to the user, held by the editor's state the core owns
//! (was Score Editor.lua's st.said, st.notice and st.message):
//! - a message in a card in the middle of the score's room (PV.say: OK only), or a question (PV.ask: its
//!   yes, "Replace", "Delete"..., and Cancel), until it's answered (its buttons, Enter, Esc) or the next
//!   one takes its place. A question keeps the act its yes does (asks.rs). One with a title is a popup,
//!   its title over its text (dialogs.rs's popup), answered the same way.
//! - a short notice in a card there too, gone after a few seconds (by the host's clock: the frame's
//!   version call lets it go, `expire`) or by its OK;
//! - a message where the score would be (no score, an error, the font missing), in a card there, until
//!   its OK (`dismiss_message`) or another.

use serde_json::{json, Value};

use crate::asks::Asked;
use crate::editor::Editor;

/// the banner's message: its text, and a question's yes (none: a message, OK only) and what it does, and what its
/// Cancel does (none: nothing); a title: shown as a popup in the middle of the score's room, not as the banner
#[derive(Clone, Debug, PartialEq)]
pub struct Said { pub text: String, pub yes: Option<String>, pub asked: Option<Asked>, pub no: Option<Asked>, pub title: Option<String> }

/// a notice: its text, and when it goes (the host's clock, seconds; none: when the next one comes)
#[derive(Clone, Debug, PartialEq)]
pub struct Notice { pub text: String, pub until: Option<f64> }

impl Said {
    /// its buttons as the banner draws them ({ id, label }): OK, or the yes (Enter) and Cancel (Esc)
    pub fn buttons(&self) -> Value {
        match &self.yes {
            Some(y) => json!([["said_yes", format!("{y} (Enter)")], ["said_no", "Cancel (Esc)"]]),
            None => json!([["said_ok", "OK"]]),
        }
    }
}

impl Editor {
    fn changed(&mut self) { self.version += 1 }

    fn put_said(&mut self, s: Said) { if self.said.as_ref() != Some(&s) { self.said = Some(s); self.changed() } }
    /// a message said, in place of the one shown
    pub fn say(&mut self, text: &str) { self.put_said(Said { text: text.into(), yes: None, asked: None, no: None, title: None }) }
    /// a question asked, in place of the one shown: its yes, and the act that does
    pub fn ask(&mut self, text: &str, yes: &str, asked: Option<Asked>) { self.ask_or(text, yes, asked, None) }
    /// ...and the act its Cancel does
    pub fn ask_or(&mut self, text: &str, yes: &str, asked: Option<Asked>, no: Option<Asked>) {
        self.put_said(Said { text: text.into(), yes: Some(yes.into()), asked, no, title: None })
    }
    /// ...the same question as a popup with its title, in the middle of the score's room
    pub fn ask_popup(&mut self, title: &str, text: &str, yes: &str, asked: Option<Asked>) {
        self.put_said(Said { text: text.into(), yes: Some(yes.into()), asked, no: None, title: Some(title.into()) })
    }

    /// the message shown answered (yes: its OK, a question's yes, Enter; no: Cancel, Esc): gone; what a
    /// question's yes, or its Cancel, does, to be done
    pub fn answer(&mut self, yes: bool) -> Option<Asked> {
        let s = self.said.take()?;
        self.changed();
        if yes { s.asked } else { s.no }
    }

    /// a notice, gone `secs` seconds from `now` (none: no clock, kept until the next)
    pub fn notice(&mut self, text: &str, secs: f64, now: Option<f64>) {
        self.notice = Some(Notice { text: text.into(), until: now.map(|t| t + secs) });
        self.changed();
    }
    pub fn clear_notice(&mut self) { if self.notice.take().is_some() { self.changed() } }

    /// the notice let go once its time is past
    pub fn expire(&mut self, now: Option<f64>) {
        if let (Some(n), Some(now)) = (&self.notice, now) {
            if n.until.map_or(false, |u| now > u) { self.clear_notice() }
        }
    }

    /// the message where the score would be (none: the score); another shown again after an OK let one go
    pub fn set_message(&mut self, text: Option<&str>) {
        let m = text.map(str::to_string);
        if self.message != m { self.message = m; self.message_seen = false; self.changed() }
    }
    /// ...let go by its OK, until another is said (the same said again stays gone)
    pub fn dismiss_message(&mut self) { if !self.message_seen { self.message_seen = true; self.changed() } }
    /// the notice that a newer version was installed let go by its OK, for as long as the editor is open
    pub fn dismiss_updated(&mut self) { if !self.updated_seen { self.updated_seen = true; self.changed() } }

    /// as the script reads them: said = { text, yes, buttons }, notice = { text }, message, video = { title, text, done } (its modal's)
    pub fn messages_value(&self) -> Value {
        let mut v = json!({});
        if let Some(s) = &self.said {
            v["said"] = json!({ "text": s.text, "buttons": s.buttons() });
            if let Some(y) = &s.yes { v["said"]["yes"] = json!(y) }
            if let Some(t) = &s.title { v["said"]["title"] = json!(t) }
        }
        if let Some(n) = &self.notice { v["notice"] = json!({ "text": n.text }) }
        if let Some(m) = &self.message { v["message"] = json!(m) }
        if let Some(p) = &self.video { v["video"] = json!({ "title": p.title, "text": p.text, "done": p.done }) }
        v
    }

    /// a call (ScoreCore_EditorSay; its "answer": asks.rs's said): op "say" (text; yes: a question's, act
    /// and facts: what that does), "notice" (text, secs), "clear_notice",
    /// "message" (text, none: none), "buttons" (the tests': { buttons }, the banner's as last drawn, { id,
    /// x, y, w, h }). now: the host's clock
    pub fn say_call(&mut self, op: &Value, now: Option<f64>) -> Result<Value, String> {
        let s = |k: &str| op.get(k).and_then(Value::as_str);
        match s("op").unwrap_or("") {
            "say" => {
                let text = s("text").ok_or("say: no text")?;
                match s("yes") { Some(yes) => self.ask(text, yes, Asked::of(op)), None => self.say(text) }
            }
            "notice" => self.notice(s("text").ok_or("notice: no text")?, op.get("secs").and_then(Value::as_f64).unwrap_or(4.0), now),
            "clear_notice" => self.clear_notice(),
            "message" => self.set_message(s("text")),
            "buttons" => return Ok(json!({ "buttons": self.banner.iter().map(|(id, b)| json!({ "id": id, "x": b.x, "y": b.y, "w": b.w, "h": b.h })).collect::<Vec<_>>() })),
            other => return Err(format!("say: no op {other:?}")),
        }
        Ok(json!({}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn said_and_answered() {
        let mut e = Editor::default();
        let q = json!({ "op": "say", "text": "Replace the tempo?", "yes": "Replace", "act": "tempo", "facts": { "m": 2 } });
        e.say_call(&q, None).unwrap();
        assert_eq!(e.said.as_ref().unwrap().buttons(), json!([["said_yes", "Replace (Enter)"], ["said_no", "Cancel (Esc)"]]));
        e.say("No score.");
        assert_eq!(e.said.as_ref().unwrap().buttons(), json!([["said_ok", "OK"]]), "the next takes its place");
        assert_eq!(e.answer(true), None, "a message's OK: nothing to do");
        assert_eq!(e.said, None);
        e.say_call(&q, None).unwrap();
        assert_eq!(e.answer(false), None, "Cancel");
        assert_eq!(e.said, None);
        e.say_call(&q, None).unwrap();
        assert_eq!(e.answer(true), Some(Asked { act: "tempo".into(), facts: json!({ "m": 2 }) }), "its yes: the act it was for");
        assert_eq!(e.answer(true), None, "none shown");
    }

    #[test]
    fn notices_go_in_time() {
        let mut e = Editor::default();
        e.say_call(&json!({ "op": "notice", "text": "Exported." }), Some(10.0)).unwrap();
        let v = e.version;
        e.expire(Some(13.9));
        assert!(e.notice.is_some() && e.version == v);
        e.expire(Some(14.1));
        assert_eq!(e.notice, None);
        e.notice("No clock.", 4.0, None);
        e.expire(Some(1e9));
        assert!(e.notice.is_some(), "no clock when said: kept");
        e.set_message(Some("No score."));
        e.say("One.");
        let t = e.lua();
        assert!(t.contains(r#"message="No score.""#) && t.contains(r#"notice={text="No clock."}"#)
                && t.contains(r#"said={buttons={{"said_ok","OK"}},text="One."}"#), "{t}");
        assert!(e.say_call(&json!({ "op": "x" }), None).is_err());
    }
}
