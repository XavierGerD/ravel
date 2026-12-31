//! The dialog in the view (Score Editor.lua's PV.input: a title, fields to type into, OK and
//! Cancel, drawn under the toolbar), held by the editor's state the core owns
//! (was the script's st.dialog, PV.dialog_key and
//! PV.dialog_mouse). The core keeps its fields (field.rs's: the text, the caret, the selection),
//! which one has the focus, the problem said in it, the mouse's press and drag; it decides a key
//! (typed into the focused field, Tab to the next, Enter, Esc, the clipboard's) and the mouse (OK,
//! Cancel, the caret put and a selection dragged in a field), and draws it (dialogs.rs). OK closes
//! it and gives the values to the act it was opened for (asks.rs); what's wrong with them opens it
//! again, the problem said in it (reopen_dialog).

use serde_json::{json, Value};

use crate::asks::Asked;
use crate::dialogs;
use crate::editor::Editor;
use crate::field::{self, Field};
use crate::render::Fonts;

/// a field of the dialog: its label, what's typed in it, the room it's given past the usual; a slider's
/// stops (its text: the stop it's at, from 0)
#[derive(Clone, Debug, PartialEq)]
pub struct DField { pub label: String, pub field: Field, pub extra: f64, pub stops: Option<Vec<String>> }

impl DField {
    /// a slider's stop
    fn stop(&self) -> usize { self.field.string().trim().parse().unwrap_or(0) }
    /// a slider put at a stop (one it has)
    fn set_stop(&mut self, k: usize) {
        let Some(n) = self.stops.as_ref().map(Vec::len).filter(|&n| n > 0) else { return };
        let t = k.min(n - 1).to_string();
        let c = t.chars().count();
        self.field = Field::new(&t, c, 0);
    }
}

/// where the dialog was drawn: OK, Cancel and the fields (k: 1-based; tx: where its text starts; a
/// slider's: where its track starts, as far in from the hit's edges as the track's end from them)
#[derive(Clone, Debug, PartialEq)]
pub struct Hit { pub id: String, pub k: usize, pub x: f64, pub y: f64, pub w: f64, pub h: f64, pub tx: f64 }

impl Hit {
    fn inside(&self, x: f64, y: f64) -> bool { x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h }
    /// a slider's stop nearest x (n stops along its track)
    fn stop_at(&self, x: f64, n: usize) -> usize {
        let (from, w) = (self.tx, self.w - 2.0 * (self.tx - self.x));
        if n < 2 || w <= 0.0 { return 0 }
        (((x - from) / w * (n - 1) as f64).round().max(0.0) as usize).min(n - 1)
    }
}

/// key c in a slider: Left and Down a stop down, Right and Up one up, Home and End to the ends; Enter,
/// Esc and Tab as in a field (field.rs's answers)
fn slider_key(f: &mut DField, c: i64, cap: i64) -> (&'static str, Option<String>) {
    use crate::keys::{KEY_DOWN, KEY_HOME, KEY_LEFT, KEY_RIGHT, KEY_UP};
    let k = f.stop();
    match c {
        13 => ("ok", None),
        27 => ("cancel", None),
        9 => (if cap & 8 == 8 { "prev" } else { "next" }, None),
        KEY_LEFT | KEY_DOWN => { f.set_stop(k.saturating_sub(1)); ("edit", None) }
        KEY_RIGHT | KEY_UP => { f.set_stop(k + 1); ("edit", None) }
        KEY_HOME => { f.set_stop(0); ("edit", None) }
        field::KEY_END => { f.set_stop(usize::MAX); ("edit", None) }
        _ => ("none", None),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dialog {
    pub title: String,
    pub fields: Vec<DField>,
    /// the field typed into (1-based)
    pub focus: usize,
    /// the problem OK's answer said, under the fields
    pub error: Option<String>,
    /// the left button as last seen (a press: down now, up before); the field a press is dragging in
    pub left: bool,
    pub drag: Option<usize>,
    pub hits: Vec<Hit>,
    /// the act its OK does (none: the tests' own)
    pub asked: Option<Asked>,
}

/// what a key or the mouse did that the opener does: OK (the values: the dialog closed), Cancel
/// (closed), the clipboard's (copy and cut: the text to put on it; paste: its text wanted, op
/// "paste")
#[derive(Clone, Debug, PartialEq)]
pub enum Act { None, Ok(Vec<String>), Cancel, Copy(String), Paste }

impl Act {
    fn value(&self) -> Value {
        match self {
            Act::None => json!({}),
            Act::Ok(v) => json!({ "act": "ok", "values": v }),
            Act::Cancel => json!({ "act": "cancel" }),
            Act::Copy(t) => json!({ "act": "copy", "copied": t }),
            Act::Paste => json!({ "act": "paste" }),
        }
    }
}

impl Dialog {
    /// a field given the focus, all its text selected (as Tab into it does)
    fn focus_on(&mut self, k: isize) {
        let n = self.fields.len() as isize;
        if n == 0 { return }
        self.focus = ((k - 1).rem_euclid(n) + 1) as usize;
        let f = &mut self.fields[self.focus - 1].field;
        f.anchor = 0;
        f.caret = f.text.len();
    }
    fn values(&self) -> Vec<String> { self.fields.iter().map(|f| f.field.string()).collect() }

    /// as the script reads it (st.dialog): { title, focus, error, fields = { { label, text, caret,
    /// anchor, extra } }, hits = { { id, k, x, y, w, h, tx } } }
    pub fn value(&self) -> Value {
        let fields: Vec<Value> = self.fields.iter().map(|f| json!({ "label": f.label, "text": f.field.string(), "caret": f.field.caret,
                                                                   "anchor": f.field.anchor, "extra": f.extra })).collect();
        let hits: Vec<Value> = self.hits.iter().map(|h| {
            let mut v = json!({ "id": h.id, "x": h.x, "y": h.y, "w": h.w, "h": h.h });
            if h.id == "field" || h.id == "slider" { v["k"] = json!(h.k); v["tx"] = json!(h.tx) }
            v
        }).collect();
        let mut v = json!({ "title": self.title, "focus": self.focus, "fields": fields, "hits": hits });
        for (k, f) in self.fields.iter().enumerate() { if let Some(s) = &f.stops { v["fields"][k]["stops"] = json!(s) } }
        if let Some(e) = &self.error { v["error"] = json!(e) }
        v
    }
}

/// a field's text as the script sends it (its UTF-8 as hex, any text: field.rs's)
fn hex_text(v: &Value, k: &str) -> Result<String, String> { field::unhex(v.get(k).and_then(Value::as_str).unwrap_or("")) }

impl Editor {
    fn put_dialog(&mut self, d: Option<Dialog>) {
        if self.dialog != d { self.dialog = d; self.version += 1 }
    }
    /// the dialog changed in place (f), the version moved when it did
    fn with_dialog<T>(&mut self, f: impl FnOnce(&mut Dialog) -> T) -> Option<T> {
        let mut d = self.dialog.clone()?;
        let r = f(&mut d);
        self.put_dialog(Some(d));
        Some(r)
    }

    /// a dialog opened: its title, its fields (label, value, extra room), each value selected, the
    /// first field typed into; left: the left button down as it opens (its release isn't a press);
    /// asked: the act its OK does. A message shown is let go
    pub fn open_dialog(&mut self, title: &str, fields: Vec<(String, String, f64)>, left: bool, asked: Option<Asked>) {
        let fields = fields.into_iter().map(|(label, value, extra)| {
            let n = value.chars().count();
            DField { label, field: Field::new(&value, n, 0), extra, stops: None }
        }).collect();
        self.answer(false);
        self.last_dialog = None;
        self.put_dialog(Some(Dialog { title: title.into(), fields, focus: 1, error: None, left, drag: None, hits: Vec::new(), asked }));
    }

    /// OK: the values, the dialog closed (kept, to be opened again with a problem: reopen)
    fn dialog_ok(&mut self) -> Act {
        let Some(d) = self.dialog.clone() else { return Act::None };
        let v = d.values();
        self.last_dialog = Some(d);
        self.put_dialog(None);
        Act::Ok(v)
    }

    /// a field of the dialog opened made a slider with these stops (k: 1-based), at the stop its value
    /// names (none: the first)
    pub fn dialog_slider(&mut self, k: usize, stops: Vec<String>) {
        self.with_dialog(|d| if let Some(f) = d.fields.get_mut(k.wrapping_sub(1)) {
            let at = f.stop();
            f.stops = Some(stops);
            f.set_stop(at);
        });
    }

    pub fn close_dialog(&mut self) { self.last_dialog = None; self.put_dialog(None) }

    /// the dialog OK closed opened again, the problem OK's answer said in it (a dialog opened since:
    /// left as it is)
    pub fn reopen_dialog(&mut self, error: &str) {
        if self.dialog.is_some() { return }
        if let Some(mut d) = self.last_dialog.take() {
            d.error = Some(error.into());
            self.put_dialog(Some(d));
        }
    }

    /// key c (gfx.getchar's code, cap the modifiers) in the dialog: typed into the field with the
    /// focus (field.rs), Tab and Shift+Tab to the next and the previous field, Enter OK, Esc Cancel
    pub fn dialog_key(&mut self, c: i64, cap: i64) -> Act {
        let Some(r) = self.with_dialog(|d| {
            let Some(f) = d.fields.get_mut(d.focus.wrapping_sub(1)) else { return ("none", None) };
            if f.stops.is_some() { return slider_key(f, c, cap) }
            field::key(&mut f.field, c, cap)
        }) else { return Act::None };
        match r {
            ("copy" | "cut", Some(t)) => Act::Copy(t),
            ("paste", _) => Act::Paste,
            ("ok", _) => self.dialog_ok(),
            ("cancel", _) => { self.close_dialog(); Act::Cancel }
            ("next", _) => { self.with_dialog(|d| d.focus_on(d.focus as isize + 1)); Act::None }
            ("prev", _) => { self.with_dialog(|d| d.focus_on(d.focus as isize - 1)); Act::None }
            _ => Act::None,
        }
    }

    /// the clipboard's text pasted into the field with the focus (in place of its selection, on one line)
    pub fn dialog_paste(&mut self, text: &str) {
        self.with_dialog(|d| if let Some(f) = d.fields.get_mut(d.focus.wrapping_sub(1)) { f.field.paste(text) });
    }

    /// the fields' texts given (a host's own dialog answering it: the tests' fake REAPER), each
    /// caret at its end, all selected
    pub fn fill_dialog(&mut self, values: &[String]) {
        self.with_dialog(|d| for (f, v) in d.fields.iter_mut().zip(values) {
            let n = v.chars().count();
            f.field = Field::new(v, n, 0);
        });
    }

    /// the mouse at (x, y), the left button down or not, Shift held: a press on OK or Cancel, or in
    /// a field (the caret there, the focus on it; Shift: the selection to there), a drag selecting
    /// in it. The press that closes it is held (dialog_held: nothing under it gets it). scale: the
    /// screen's density, as the dialog was drawn (where the caret goes)
    pub fn dialog_mouse(&mut self, x: f64, y: f64, left: bool, shift: bool, scale: f64, fonts: &dyn Fonts) -> Act {
        let Some(d0) = self.dialog.clone() else { return Act::None };
        let caret_at = |text: &str, tx: f64| dialogs::caret_at(&json!({ "scale": scale, "text": text, "tx": tx, "at": x }), fonts);
        let mut d = d0;
        let pressed = left && !d.left;
        d.left = left;
        if let Some(k) = d.drag {
            if left {
                if let Some(h) = d.hits.iter().find(|h| h.id == "slider" && h.k == k).cloned() {
                    if let Some(f) = d.fields.get_mut(k - 1) { f.set_stop(h.stop_at(x, f.stops.as_ref().map_or(1, Vec::len))) }
                } else if let (Some(f), Some(h)) = (d.fields.get(k - 1), d.hits.iter().find(|h| h.id == "field" && h.k == k)) {
                    let at = caret_at(&f.field.string(), h.tx);
                    d.fields[k - 1].field.caret = at;
                }
            } else {
                d.drag = None;
            }
            self.put_dialog(Some(d));
            return Act::None;
        }
        if !pressed { self.put_dialog(Some(d)); return Act::None }
        let Some(h) = d.hits.iter().find(|h| h.inside(x, y)).cloned() else { self.put_dialog(Some(d)); return Act::None };
        match h.id.as_str() {
            "ok" => { self.dialog_held = true; self.put_dialog(Some(d)); self.dialog_ok() }
            "cancel" => { self.dialog_held = true; self.close_dialog(); Act::Cancel }
            "slider" => {
                if let Some(f) = d.fields.get_mut(h.k.wrapping_sub(1)) {
                    f.set_stop(h.stop_at(x, f.stops.as_ref().map_or(1, Vec::len)));
                    d.focus = h.k;
                    d.drag = Some(h.k);
                }
                self.put_dialog(Some(d));
                Act::None
            }
            _ => {
                if let Some(f) = d.fields.get_mut(h.k.wrapping_sub(1)) {
                    f.field.caret = caret_at(&f.field.string(), h.tx);
                    if !shift { f.field.anchor = f.field.caret }
                    d.focus = h.k;
                    d.drag = Some(h.k);
                }
                self.put_dialog(Some(d));
                Act::None
            }
        }
    }

    /// the dialog drawn (JSON: scale, x, y: its corner, w: the window's width, mouse; dialogs.rs's
    /// dialog): { draw, hits }, the hits kept for the mouse; none open: nothing to draw
    pub fn draw_dialog(&mut self, v: &Value, fonts: &dyn Fonts) -> Value {
        let Some(d) = &self.dialog else { return json!({ "draw": [] }) };
        let mut spec = v.clone();
        let fields: Vec<Value> = d.fields.iter().map(|f| {
            let mut v = json!({ "label": f.label, "text": f.field.string(), "caret": f.field.caret, "anchor": f.field.anchor, "extra": f.extra });
            if let Some(s) = &f.stops { v["stops"] = json!(s) }
            v
        }).collect();
        spec["title"] = json!(d.title);
        spec["fields"] = json!(fields);
        spec["focus"] = json!(d.focus);
        if let Some(e) = &d.error { spec["error"] = json!(e) }
        let r = dialogs::dialog(&spec, fonts);
        let n = |h: &Value, k: &str| h.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let hits = r["hits"].as_array().map_or(vec![], |a| a.iter().map(|h| Hit {
            id: h["id"].as_str().unwrap_or("").into(), k: n(h, "k") as usize, x: n(h, "x"), y: n(h, "y"), w: n(h, "w"), h: n(h, "h"), tx: n(h, "tx"),
        }).collect());
        self.with_dialog(|d| d.hits = hits);
        r
    }

    /// a dialog call (ScoreCore_EditorDialog): op "open" (title, fields = { { label, value (hex),
    /// extra } }, left; act, facts: what its OK does), "close", "reopen" (error: the tests'), "key" (c, cap), "paste" (text, hex), "fill"
    /// (values, hex), "mouse" (x, y, left, shift, scale). The answer: { act, values, copied } (what the
    /// opener does); "ok": OK pressed
    pub fn dialog_call(&mut self, op: &Value, fonts: &dyn Fonts) -> Result<Value, String> {
        let num = |k: &str| op.get(k).and_then(Value::as_f64).filter(|x| x.is_finite());
        let flag = |k: &str| op.get(k).and_then(Value::as_bool).unwrap_or(false);
        let act = match op.get("op").and_then(Value::as_str).unwrap_or("") {
            "open" => {
                let mut fields = Vec::new();
                for f in op.get("fields").and_then(Value::as_array).ok_or("dialog: no fields")? {
                    let label = f.get("label").and_then(Value::as_str).unwrap_or("").to_string();
                    fields.push((label, hex_text(f, "value")?, f.get("extra").and_then(Value::as_f64).unwrap_or(0.0)));
                }
                self.open_dialog(op.get("title").and_then(Value::as_str).unwrap_or(""), fields, flag("left"), Asked::of(op));
                Act::None
            }
            "ok" => self.dialog_ok(),
            "close" => { self.close_dialog(); Act::None }
            "reopen" => { self.reopen_dialog(op.get("error").and_then(Value::as_str).unwrap_or("")); Act::None }
            "key" => self.dialog_key(num("c").ok_or("dialog: no key")? as i64, num("cap").unwrap_or(0.0) as i64),
            "paste" => { self.dialog_paste(&hex_text(op, "text")?); Act::None }
            "fill" => {
                let vs = op.get("values").and_then(Value::as_array).ok_or("dialog: no values")?;
                let vs = vs.iter().map(|v| field::unhex(v.as_str().unwrap_or(""))).collect::<Result<Vec<_>, _>>()?;
                self.fill_dialog(&vs);
                Act::None
            }
            "mouse" => {
                let (x, y) = (num("x").ok_or("dialog: no x")?, num("y").ok_or("dialog: no y")?);
                self.dialog_mouse(x, y, flag("left"), flag("shift"), num("scale").unwrap_or(1.0), fonts)
            }
            other => return Err(format!("dialog: no op {other:?}")),
        };
        Ok(act.value())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::MockFonts;

    fn hex(s: &str) -> String { s.bytes().map(|b| format!("{b:02x}")).collect() }

    fn open(e: &mut Editor) {
        let op = json!({ "op": "open", "title": "Time signature", "fields": [{ "label": "Beats", "value": hex("3") }, { "label": "Unit", "value": hex("4") }] });
        e.dialog_call(&op, &MockFonts).unwrap();
    }

    #[test]
    fn typed_into_and_answered() {
        let mut e = Editor::default();
        open(&mut e);
        let d = e.dialog.as_ref().unwrap();
        assert_eq!((d.focus, d.fields[0].field.caret, d.fields[0].field.anchor), (1, 1, 0), "its value selected");
        assert_eq!(e.dialog_key('6' as i64, 0), Act::None);
        assert_eq!(e.dialog_key(9, 0), Act::None, "Tab: the next field");
        assert_eq!(e.dialog_key('8' as i64, 0), Act::None);
        assert_eq!(e.dialog_key(9, 8), Act::None, "Shift+Tab: back, all of it selected");
        assert_eq!(e.dialog_key(3, 4), Act::Copy("6".into()), "Ctrl+C");
        assert_eq!(e.dialog_key(22, 4), Act::Paste, "Ctrl+V: its text wanted");
        e.dialog_call(&json!({ "op": "paste", "text": hex("12\n") }), &MockFonts).unwrap();
        assert_eq!(e.dialog_key(13, 0), Act::Ok(vec!["12 ".into(), "8".into()]));
        assert_eq!(e.dialog, None, "OK closed it");
        e.reopen_dialog("Beats: 1 to 32.");
        let d = e.dialog.as_ref().unwrap();
        assert_eq!((d.error.as_deref(), d.fields[0].field.string()), (Some("Beats: 1 to 32."), "12 ".into()), "opened again to fix");
        assert_eq!(e.dialog_key(27, 0), Act::Cancel);
        e.reopen_dialog("x");
        assert_eq!(e.dialog, None, "Cancel: nothing to open again");
    }

    #[test]
    fn the_mouse_on_it() {
        let mut e = Editor::default();
        open(&mut e);
        let view = json!({ "scale": 1.0, "x": 0.0, "y": 0.0, "w": 800.0, "mouse": { "x": -1, "y": -1 } });
        let r = e.draw_dialog(&view, &MockFonts);
        assert!(r["draw"].as_array().map_or(false, |d| !d.is_empty()));
        let hits = e.dialog.as_ref().unwrap().hits.clone();
        let unit = hits.iter().find(|h| h.id == "field" && h.k == 2).unwrap().clone();
        let mid = unit.y + unit.h / 2.0;
        assert_eq!(e.dialog_mouse(unit.x + unit.w - 2.0, mid, true, false, 1.0, &MockFonts), Act::None);
        let d = e.dialog.as_ref().unwrap();
        assert_eq!((d.focus, d.fields[1].field.caret, d.fields[1].field.anchor, d.drag), (2, 1, 1, Some(2)), "the caret at its end, dragging");
        e.dialog_mouse(unit.tx, mid, true, false, 1.0, &MockFonts);
        assert_eq!((e.dialog.as_ref().unwrap().fields[1].field.caret, e.dialog.as_ref().unwrap().fields[1].field.anchor), (0, 1), "dragged: selected");
        e.dialog_mouse(unit.tx, mid, false, false, 1.0, &MockFonts);
        assert_eq!(e.dialog.as_ref().unwrap().drag, None, "let go");
        let ok = hits.iter().find(|h| h.id == "ok").unwrap();
        assert_eq!(e.dialog_mouse(ok.x + 1.0, ok.y + 1.0, true, false, 1.0, &MockFonts), Act::Ok(vec!["3".into(), "4".into()]));
        assert!(e.lua().find("dialog=").is_none());
    }

    #[test]
    fn a_slider() {
        use crate::keys::{KEY_LEFT, KEY_RIGHT};
        let mut e = Editor::default();
        e.open_dialog("Quantize", vec![("Reach".into(), "4".into(), 0.0)], false, None);
        e.dialog_slider(1, ["none", "64th", "32nd", "dotted 32nd", "16th"].map(String::from).to_vec());
        let stop = |e: &Editor| e.dialog.as_ref().unwrap().fields[0].field.string();
        assert_eq!(stop(&e), "4");
        assert_eq!(e.dialog_key(KEY_RIGHT, 0), Act::None);
        assert_eq!(stop(&e), "4", "the last stop: no further");
        e.dialog_key(KEY_LEFT, 0);
        e.dialog_key(KEY_LEFT, 0);
        assert_eq!(stop(&e), "2");
        assert_eq!(e.dialog_key('7' as i64, 0), Act::None);
        assert_eq!(stop(&e), "2", "nothing typed into it");
        e.dialog_key(field::KEY_END, 0);
        assert_eq!(stop(&e), "4");
        let r = e.draw_dialog(&json!({ "scale": 1.0, "x": 0.0, "y": 0.0, "w": 800.0, "mouse": { "x": -1, "y": -1 } }), &MockFonts);
        assert!(r["draw"].as_array().unwrap().iter().any(|o| o[0] == "text" && o[3] == "16th"), "the stop's name shown");
        let h = e.dialog.as_ref().unwrap().hits.iter().find(|h| h.id == "slider").unwrap().clone();
        let w = h.w - 2.0 * (h.tx - h.x);
        let mid = h.y + h.h / 2.0;
        e.dialog_mouse(h.tx + w * 0.26, mid, true, false, 1.0, &MockFonts);
        assert_eq!(stop(&e), "1", "pressed on the track: the stop nearest");
        e.dialog_mouse(h.tx + w * 0.70, mid, true, false, 1.0, &MockFonts);
        assert_eq!(stop(&e), "3", "dragged");
        e.dialog_mouse(-500.0, mid, true, false, 1.0, &MockFonts);
        assert_eq!(stop(&e), "0", "past its start: the first");
        e.dialog_mouse(-500.0, mid, false, false, 1.0, &MockFonts);
        assert_eq!(e.dialog_key(13, 0), Act::Ok(vec!["0".into()]), "OK: the stop");
    }

    #[test]
    fn its_copy_for_the_script() {
        let mut e = Editor::default();
        open(&mut e);
        e.fill_dialog(&["7".into(), "8".into()]);
        let t = e.lua();
        assert!(t.contains(r#"dialog={fields={{anchor=0,caret=1,extra=0,label="Beats",text="7"},"#), "{t}");
        assert!(e.dialog_call(&json!({ "op": "key" }), &MockFonts).is_err());
    }
}
