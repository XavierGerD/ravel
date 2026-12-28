//! Recorded rubato as the editor shows it, held by the editor's state the core owns (docs/HOSTS.md
//! phase 7 step 3, recording rubato's group; was Score Editor.lua's st.rubato, st.rubato_result,
//! rubato_banner and the banners' choice in PV.notices). The recording itself is live.rs's (the
//! MIDI input, the match, the tempo found); the editor keeps where it got to as last answered
//! (tempo_acts.rs tells it), the result shown after (to listen to: Keep, or Retry: the bars played
//! again), and words the banner: while recording, where the playing got to in bars; after, the
//! result with Keep and Retry.

use serde_json::{json, Value};

use crate::editor::Editor;
use crate::layout::Layout;
use crate::rubato::LEVELS;

/// a recording going on: its bars q1..q2 (quarter notes), the last note's tick, how many played
#[derive(Clone, Debug, PartialEq)]
pub struct Rec { pub q1: f64, pub q2: f64, pub at: Option<f64>, pub count: i64 }

/// a recording's result, shown to listen to: its bars and what it says; live: played just now, not a take's (it
/// can be played again); level: how smooth its tempo is (rubato.rs's levels); timing: its fine timing and
/// velocities are the notes' too
#[derive(Clone, Debug, PartialEq)]
pub struct RResult { pub q1: f64, pub q2: f64, pub text: String, pub live: bool, pub level: usize, pub timing: bool }

const TPQ: f64 = 960.0;

impl Rec {
    fn value(&self) -> Value {
        let mut v = json!({ "q1": self.q1, "q2": self.q2, "count": self.count });
        if let Some(at) = self.at { v["at"] = json!(at) }
        v
    }
    /// where the playing got to: its last note's tick, else the bars' start
    pub fn tick(&self) -> f64 { self.at.unwrap_or((self.q1 * TPQ + 0.5).floor()) }
}

impl Editor {
    fn put_rubato(&mut self, rec: Option<Rec>, res: Option<RResult>) {
        if self.recording != rec || self.rubato_result != res {
            self.recording = rec;
            self.rubato_result = res;
            self.version += 1;
        }
    }

    /// a step of the live MIDI done: the recording as it now is (none: none), its result to show once its
    /// tempo is written (a recording started again: the last result gone)
    pub fn live_answered(&mut self, rec: Option<Rec>, res: Option<RResult>) {
        let res = res.or_else(|| if rec.is_some() { None } else { self.rubato_result.clone() });
        self.put_rubato(rec, res);
    }

    /// the result kept (Keep, or Enter / Esc): its banner gone
    pub fn keep_rubato(&mut self) { self.put_rubato(self.recording.clone(), None) }

    /// Retry after a result: its bars, the result gone (none shown: none)
    pub fn rubato_again(&mut self) -> Option<(f64, f64)> {
        let r = self.rubato_result.clone()?;
        self.put_rubato(self.recording.clone(), None);
        Some((r.q1, r.q2))
    }

    /// the result shown changed: its smoothing's level, its timing taken
    pub fn rubato_now(&mut self, level: usize, timing: bool) {
        if let Some(r) = self.rubato_result.clone() { self.put_rubato(self.recording.clone(), Some(RResult { level, timing, ..r })) }
    }

    /// the recording let go (its step failed)
    pub fn drop_recording(&mut self) { self.put_rubato(None, self.rubato_result.clone()) }

    /// the banner shown over the score (dialogs.rs's notices' banner: text, bg, fg, buttons):
    /// while recording, where the playing got to (in the layout's bars); its result after
    pub fn rubato_banner(&self, lay: Option<&Layout>) -> Option<Value> {
        if let Some(r) = &self.recording {
            let text = if r.count == 0 {
                "\u{25CF} Record rubato: play the selected bars in your own time (the first note starts it).".to_string()
            } else {
                let at = r.tick();
                let bar = lay.map_or(1, |l| l.mticks.iter().rposition(|m| (m.0 as f64) <= at).map_or(1, |i| i + 1));
                format!("\u{25CF} Record rubato: {} note{}, at bar {}.", r.count, if r.count == 1 { "" } else { "s" }, bar)
            };
            return Some(json!({ "text": text, "bg": "red_900", "fg": "red", "edge": "mix:red_900:red:0.5",
                                "buttons": [["rb_retry", "Retry"], ["rb_done", "Done (Enter)"], ["rb_cancel", "Cancel (Esc)"]] }));
        }
        self.rubato_result.as_ref().map(|r| {
            let mut buttons = vec![["rb_keep", "Keep"]];
            if r.live { buttons.push(["rb_again", "Retry"]) }
            if r.level > 0 { buttons.push(["rb_closer", "Closer"]) }
            if r.level + 1 < LEVELS { buttons.push(["rb_smoother", "Smoother"]) }
            if !r.timing { buttons.push(["rb_timing", "Take timing and velocity too"]) }
            json!({ "text": format!("{} Listen, then:", r.text), "bg": "accent_900", "fg": "accent_100", "buttons": buttons })
        })
    }

    /// as the script reads them: rubato = { q1, q2, at, count }, rubato_result = { q1, q2, text }
    pub fn rubato_value(&self) -> Value {
        let mut v = json!({});
        if let Some(r) = &self.recording { v["rubato"] = r.value() }
        if let Some(r) = &self.rubato_result { v["rubato_result"] = json!({ "q1": r.q1, "q2": r.q2, "text": r.text }) }
        v
    }

    /// a call (ScoreCore_EditorRubato): op "keep", "drop"
    pub fn rubato_call(&mut self, op: &Value) -> Result<Value, String> {
        Ok(match op.get("op").and_then(Value::as_str).unwrap_or("") {
            "keep" => { self.keep_rubato(); json!({}) }
            "drop" => { self.drop_recording(); json!({}) }
            other => return Err(format!("rubato: no op {other:?}")),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recorded_then_kept() {
        let mut e = Editor::default();
        let lay = Layout { mticks: vec![(0, 3840), (3840, 3840), (7680, 3840)], ..Layout::default() };
        let rec = |count, at| Some(Rec { q1: 0.0, q2: 8.0, at, count });
        let done = |text: &str| Some(RResult { q1: 0.0, q2: 8.0, text: text.into(), live: true, level: 1, timing: false });
        e.live_answered(rec(0, None), None);
        let b = e.rubato_banner(Some(&lay)).unwrap();
        assert!(b["text"].as_str().unwrap().contains("the first note starts it"));
        assert_eq!(b["buttons"][1][0], "rb_done");
        e.live_answered(rec(5, Some(4000.0)), None);
        assert_eq!(e.rubato_banner(Some(&lay)).unwrap()["text"], "\u{25CF} Record rubato: 5 notes, at bar 2.");
        let v0 = e.version;
        e.live_answered(rec(5, Some(4000.0)), None);
        assert_eq!(e.version, v0, "the same: no change");
        e.live_answered(None, done("Rubato from your playing: 8 of 8 notes placed."));
        assert!(e.recording.is_none());
        let b = e.rubato_banner(Some(&lay)).unwrap();
        assert_eq!(b["text"], "Rubato from your playing: 8 of 8 notes placed. Listen, then:");
        assert_eq!(e.rubato_value()["rubato_result"]["q2"], 8.0);
        let ids = |e: &Editor| e.rubato_banner(None).unwrap()["buttons"].as_array().unwrap().iter().map(|b| b[0].as_str().unwrap()[3..].to_string()).collect::<Vec<_>>().join(" ");
        assert_eq!(ids(&e), "keep again closer smoother timing");
        e.rubato_now(LEVELS - 1, true);
        assert_eq!(ids(&e), "keep again closer");
        e.rubato_now(0, false);
        assert_eq!(ids(&e), "keep again smoother timing");
        e.live_answered(None, None);
        assert!(e.rubato_result.is_some(), "a frame's step: the result kept");
        assert_eq!(e.rubato_again(), Some((0.0, 8.0)));
        assert!(e.rubato_banner(None).is_none());
        e.live_answered(None, done("Again."));
        e.keep_rubato();
        assert_eq!(e.rubato_value(), json!({}));
    }
}
