//! What the editor says to the user, held by the editor's state the core owns
//! (was Score Editor.lua's st.said, st.notice and st.message):
//! - a question in a card in the middle of the score's room (PV.ask: its yes, "Replace", "Delete"..., and
//!   Cancel), until it's answered (its buttons, Enter, Esc) or the next one takes its place. A question keeps
//!   the act its yes does (asks.rs). One with a title is a popup, its title over its text (dialogs.rs's
//!   popup), answered the same way.
//! - what needs no answer (PV.say, a notice, the message where the score would be: no score, an error, the
//!   font missing, a newer version installed) a toast at the top of the score's room, gone TOAST_SECS after
//!   it's first shown (by the host's clock: the frame's version call lets it go, `expire`) or when it's
//!   clicked; the newest TOASTS of them, one under another. A long message (`long`: its own line breaks, or
//!   more than LONG characters, too much to read in that time) a card with its OK, as a question is, instead;
//!   a notice (`toast`: said as something goes on, the keys still its) a toast however long.

use serde_json::{json, Value};

use crate::asks::Asked;
use crate::editor::Editor;

/// the banner's message: its text, and a question's yes (none: a message, OK only) and what it does, and what its
/// Cancel does (none: nothing); a title: shown as a popup in the middle of the score's room, not as the banner
#[derive(Clone, Debug, PartialEq)]
pub struct Said { pub text: String, pub yes: Option<String>, pub asked: Option<Asked>, pub no: Option<Asked>, pub title: Option<String> }

/// a toast: its text, its id (its click's, toast_<id>), and when it goes (the host's clock, seconds; none: not
/// shown yet, or no clock: when it's clicked)
#[derive(Clone, Debug, PartialEq)]
pub struct Toast { pub text: String, pub id: u64, pub until: Option<f64> }

/// how long a toast shows, seconds
pub const TOAST_SECS: f64 = 3.0;
/// how many toasts show at most (the oldest let go for a newer)
pub const TOASTS: usize = 3;
/// how many characters a message has at most to be a toast
pub const LONG: usize = 120;

/// whether a message is too long for a toast: its own line breaks, or more than LONG characters
pub fn long(text: &str) -> bool { text.contains('\n') || text.chars().count() > LONG }

impl Said {
    /// its buttons as the banner draws them ({ id, label }): the yes (Enter) and Cancel (Esc), or OK (a question
    /// with no yes)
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
    /// a message said: a toast; a long one in a card with its OK (Enter, Esc), in place of the one shown
    pub fn say(&mut self, text: &str) {
        if long(text) { return self.put_said(Said { text: text.into(), yes: None, asked: None, no: None, title: None }) }
        self.toast(text)
    }
    /// a notice: a toast, however long (said as something goes on, the keys still its: a hint while typing)
    /// (the same one shown: shown again, newest, its time from now)
    pub fn toast(&mut self, text: &str) {
        self.toasts.retain(|t| t.text != text);
        self.toasts.push(Toast { text: text.into(), id: self.version, until: None });
        if self.toasts.len() > TOASTS { self.toasts.remove(0); }
        self.changed();
    }
    /// a toast clicked: gone
    pub fn dismiss_toast(&mut self, id: u64) {
        let n = self.toasts.len();
        self.toasts.retain(|t| t.id != id);
        if self.toasts.len() != n { self.changed() }
    }
    pub fn clear_toasts(&mut self) { if !self.toasts.is_empty() { self.toasts.clear(); self.changed() } }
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

    /// the toasts' time: each counted from the first frame it's in (now: the host's clock; none: kept), those
    /// past it let go
    pub fn expire(&mut self, now: Option<f64>) {
        let Some(now) = now else { return };
        for t in self.toasts.iter_mut().filter(|t| t.until.is_none()) { t.until = Some(now + TOAST_SECS) }
        let n = self.toasts.len();
        self.toasts.retain(|t| t.until.is_none_or(|u| now <= u));
        if self.toasts.len() != n { self.changed() }
    }

    /// the message where the score would be (none: the score): a toast when it's another
    pub fn set_message(&mut self, text: Option<&str>) {
        let m = text.map(str::to_string);
        if self.message != m {
            self.message = m;
            if let Some(t) = text { self.say(t) }
            self.changed()
        }
    }

    /// as the script reads them: said = { text, yes, buttons }, toasts = { text... } (oldest first), message, video = { title, text, done } (its modal's)
    pub fn messages_value(&self) -> Value {
        let mut v = json!({});
        if let Some(s) = &self.said {
            v["said"] = json!({ "text": s.text, "buttons": s.buttons() });
            if let Some(y) = &s.yes { v["said"]["yes"] = json!(y) }
            if let Some(t) = &s.title { v["said"]["title"] = json!(t) }
        }
        if !self.toasts.is_empty() { v["toasts"] = json!(self.toasts.iter().map(|t| &t.text).collect::<Vec<_>>()) }
        if let Some(m) = &self.message { v["message"] = json!(m) }
        if let Some(p) = &self.video { v["video"] = json!({ "title": p.title, "text": p.text, "done": p.done }) }
        v
    }

    /// a call (ScoreCore_EditorSay; its "answer": asks.rs's said): op "say" (text; yes: a question's, act
    /// and facts: what that does; none: a toast), "notice" (text: a toast), "clear_notice" (the toasts gone),
    /// "message" (text, none: none), "buttons" (the tests': { buttons }, the banner's as last drawn, { id,
    /// x, y, w, h }). now: the host's clock
    pub fn say_call(&mut self, op: &Value) -> Result<Value, String> {
        let s = |k: &str| op.get(k).and_then(Value::as_str);
        match s("op").unwrap_or("") {
            "say" => {
                let text = s("text").ok_or("say: no text")?;
                match s("yes") { Some(yes) => self.ask(text, yes, Asked::of(op)), None => self.say(text) }
            }
            "notice" => self.toast(s("text").ok_or("notice: no text")?),
            "clear_notice" => self.clear_toasts(),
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
        e.say_call(&q).unwrap();
        assert_eq!(e.said.as_ref().unwrap().buttons(), json!([["said_yes", "Replace (Enter)"], ["said_no", "Cancel (Esc)"]]));
        e.say("No score.");
        assert!(e.said.is_some() && e.toasts[0].text == "No score.", "a message a toast: the question kept");
        assert_eq!(e.answer(false), None, "Cancel");
        assert_eq!(e.said, None);
        e.say_call(&q).unwrap();
        assert_eq!(e.answer(true), Some(Asked { act: "tempo".into(), facts: json!({ "m": 2 }) }), "its yes: the act it was for");
        assert_eq!(e.answer(true), None, "none shown");
    }

    #[test]
    fn toasts_go_in_time_or_clicked() {
        let mut e = Editor::default();
        e.say_call(&json!({ "op": "notice", "text": "Exported." })).unwrap();
        e.expire(Some(10.0));
        let v = e.version;
        e.expire(Some(12.9));
        assert!(e.toasts.len() == 1 && e.version == v, "its time from the first frame it's in");
        e.expire(Some(13.1));
        assert!(e.toasts.is_empty() && e.version > v, "gone after 3 seconds");
        e.say("No clock.");
        e.expire(None);
        assert_eq!(e.toasts.len(), 1, "no clock: kept");
        // the same again: shown again, newest; no more than TOASTS
        for t in ["One.", "Two.", "No clock.", "Three."] { e.say(t) }
        assert_eq!(e.toasts.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), ["Two.", "No clock.", "Three."]);
        let id = e.toasts[1].id;
        e.dismiss_toast(id);
        assert_eq!(e.toasts.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), ["Two.", "Three."], "clicked: gone");
        // the message where the score would be: a toast when it's another
        e.clear_toasts();
        e.set_message(Some("No score."));
        e.set_message(Some("No score."));
        assert_eq!(e.toasts.len(), 1);
        e.set_message(None);
        let t = e.lua();
        assert!(t.contains(r#"toasts={"No score."}"#) && !t.contains("message="), "{t}");
        assert!(e.say_call(&json!({ "op": "x" })).is_err());
    }

    #[test]
    fn a_long_one_a_card() {
        let mut e = Editor::default();
        for t in ["Why.\n\nHow it goes.", &"x".repeat(LONG + 1)] {
            e.say(t);
            assert!(e.toasts.is_empty() && e.said.as_ref().is_some_and(|s| s.text == t), "{t}");
            assert_eq!(e.said.as_ref().unwrap().buttons(), json!([["said_ok", "OK"]]));
            assert_eq!(e.answer(true), None, "its OK: nothing to do");
        }
        e.say(&"x".repeat(LONG));
        assert!(e.said.is_none() && e.toasts.len() == 1, "as long as it can be: a toast");
        e.toast(&"y".repeat(LONG + 1));
        assert!(e.said.is_none() && e.toasts.len() == 2, "a notice: a toast however long");
    }
}
