//! The mouse's press, held by the editor's state the core owns
//! (was Score Editor.lua's st.mouse_down's plain facts and what a drag
//! and a release did to them). The core keeps a left or middle press: the drag it starts (kind),
//! where it was pressed and the scroll then, its buttons and modifiers, whether it has moved, and
//! what the drag has come to (a note's steps up or down and its key, a barline's or trill's slide,
//! a mark's axis, a pin's delta from where it was pressed and the mouse's last place, a slur left
//! out of the score while dragged, a note that was selected). It runs mouse.rs's drag and release
//! on them, changing them there (and the notes dragged up or down: drag_steps, drag_fifths), and
//! gives the script the act to run. A barline, a trill line's end or a marking being dragged is laid
//! out where it goes (press_live: Editor::drag, which the core's rebuild takes; asked by lifts.rs, was
//! PV.drag_live), until it's let go. The marking a press took hold of is kept as the layout had it
//! then (Held: the score is laid out again while it's dragged); one dragged up or down, or a staff:
//! lifts.rs. What the script keeps with the press for its drawing is in score/editor.lua (st.mouse_down
//! reads both). What letting go does with what was dragged: drops.rs.

use serde_json::{json, Value};

use crate::core::{Drag, DragMark};
use crate::drums::DrumMap;
use crate::editor::{Editor, Field};
use crate::layout::{tick_at, Layout, MarkRec};
use crate::model::Staff;
use crate::note_input::name_of_pitch;
use crate::profiles::{self, Value as V};
use crate::sel_other::DynSpan;

/// a press: its kind (the drag it starts), where and the scroll then, gfx's cap, moved, the drag's
/// facts so far (f: a bar's stretch, end_tick: a trill line's end, as laid out), and what the press
/// found: a barline's bar (0-based) and its stretchable width (w0), a hairpin's end (which: 1 its
/// start, 2 its end), the pins of a slur that move (moves: 1 to 4), a note's pitch, a staff of the
/// bars selected and the bar there, dragged up or down (gap: [staff, 1-based, bar, 0-based]). A note
/// goes one way only, as it first moves: up or down its pitch (axis y), sideways the room before it (x)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Press {
    pub kind: String, pub x: f64, pub y: f64, pub sx: f64, pub sy: f64, pub cap: i64, pub moved: bool,
    pub axis: Option<String>, pub steps: f64, pub fifths: Option<f64>, pub dx: f64,
    pub delta: Option<(f64, f64)>, pub lx: f64, pub ly: f64, pub skipped: bool, pub was_sel: bool,
    pub f: Option<f64>, pub end_tick: Option<f64>,
    pub bar: Option<i64>, pub w0: Option<f64>, pub which: Option<i64>, pub moves: Vec<i64>, pub pitch: Option<f64>,
    pub gap: Option<(usize, i64)>,
    /// how far a note's staff is written from what sounds (semitones), a drum set's drum map; in a staff's dynamics row: the place
    /// pressed there, the span chosen before
    pub shift: i64, pub drums: Option<DrumMap>, pub dyn_at: Option<DynSpan>, pub old_span: Option<DynSpan>,
    /// a velocity dragged in a MIDI lane (steps: by how much): its staff (0-based), the velocity of the note pressed
    pub lane: Option<usize>, pub vel: Option<i64>,
    /// a curve drawn across a MIDI lane
    pub pencil: Option<Pencil>,
    /// a controller's point dragged in a MIDI lane: the controller (vel: its value; which: its place among the lane's points)
    pub cc: Option<i64>,
    /// a note's column (dragged sideways, dx: by how much, in spaces): its tick, the room by hand before it
    pub col: Option<(i64, f64)>,
    /// a barline on the pages (bar: the bar it ends, or a line's first bar for its first barline): which one, how far
    /// it can go left and right (barline_drag.rs's reach); none: its bar made wider or narrower instead (f)
    pub room: Option<(crate::barline_drag::Side, f64, f64)>,
}

/// a curve drawn across a MIDI lane, pressed where it has no bar: its staff (0-based), where it was pressed
/// (spaces across, the lane's velocity there), its line's span across, and the points drawn, in order (across,
/// velocity from 1 to 127)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pencil { pub si: usize, pub x0: f64, pub v0: f64, pub xa: f64, pub xb: f64, pub pts: Vec<(f64, f64)> }
impl Pencil {
    /// a point drawn: the mouse at (dx, dy) pixels from the press, sp pixels a space
    pub fn draw(&mut self, dx: f64, dy: f64, sp: f64) {
        let per = (crate::layout::LANE_H - 2.0 * crate::layout::LANE_IN) * sp / 127.0;
        self.pts.push((self.x0 + dx / sp, (self.v0 - dy / per).clamp(0.0, 127.0)));
    }
    /// the value drawn at x (0 to 127): the latest stroke across it; none: not drawn there, or past its line
    pub fn at(&self, x: f64) -> Option<i64> {
        if x < self.xa || x > self.xb { return None }
        let mut got = None;
        for w in self.pts.windows(2) {
            let ((x1, v1), (x2, v2)) = (w[0], w[1]);
            if x < x1.min(x2) || x > x1.max(x2) { continue }
            got = Some(if (x2 - x1).abs() < 1e-9 { v2 } else { v1 + (v2 - v1) * (x - x1) / (x2 - x1) });
        }
        got.map(|v| (v.round() as i64).clamp(0, 127))
    }
}

/// the marking a press took hold of, as the layout had it then: its record, its voice, a tremolo's
/// strokes
#[derive(Clone, Debug)]
pub struct Held { pub rec: MarkRec, pub voice: i64, pub tremolo: Option<i64> }
impl Held {
    /// the layout's marking at place i (1-based)
    pub fn of(lay: &Layout, staves: &[Staff], i: usize) -> Option<Held> {
        let rec = lay.marks.get(i.checked_sub(1)?)?.clone();
        let ev = rec.ev.and_then(|(si, r)| Some(staves.get(si)?.ev(r)));
        Some(Held { voice: rec.voice.or(ev.and_then(|e| e.voice)).unwrap_or(1), tremolo: ev.and_then(|e| e.tremolo), rec })
    }
}

/// the plain facts as the script reads and writes them
pub const PLAIN: &[&str] = &["kind", "x", "y", "sx", "sy", "cap", "moved", "axis", "steps", "fifths", "dx", "delta", "lx", "ly", "skipped", "was_sel", "f", "end_tick",
                               "bar", "w0", "which", "moves", "pitch", "gap"];

impl Press {
    /// a note dragged up or down: its new name, as written
    pub(crate) fn label(&self) -> Option<String> {
        if self.kind == "pencil" {               // (a curve drawn: the velocity at the mouse)
            let what = self.cc.map_or("Velocity".to_string(), |n| format!("CC{n}"));
            return self.pencil.as_ref().filter(|_| self.moved).and_then(|c| c.pts.last()).map(|&(_, v)| format!("{what} {}", (v.round() as i64).max(if self.cc.is_some() { 0 } else { 1 })));
        }
        if self.kind == "cc_point" {             // (a controller's point dragged: its value, and by how much)
            let by = self.steps as i64;
            return self.vel.zip(self.cc).filter(|_| self.moved).map(|(v, n)| format!("CC{n} {} ({by:+})", (v + by).clamp(0, 127)));
        }
        if self.kind == "velocity" {             // (a velocity dragged: the pressed note's, and by how much)
            let by = self.steps as i64;
            return self.vel.filter(|_| self.moved).map(|v| format!("Velocity {} ({by:+})", (v + by).clamp(1, 127)));
        }
        let p = self.pitch.filter(|_| self.kind == "note" && self.moved && self.steps != 0.0)? as i64;
        if let Some(m) = &self.drums { return Some(m.name(m.stepped(p, self.steps as i64))) }
        let key = self.fifths.unwrap_or(0.0) as i64;
        Some(name_of_pitch(crate::edits::pitch_after_steps(p, self.steps as i64, key) + self.shift, key))
    }
    fn value(&self) -> Value {
        let mut v = json!({ "kind": self.kind, "x": self.x, "y": self.y, "sx": self.sx, "sy": self.sy, "cap": self.cap,
                            "moved": self.moved, "steps": self.steps, "dx": self.dx, "lx": self.lx, "ly": self.ly,
                            "skipped": self.skipped, "was_sel": self.was_sel });
        if let Some(a) = &self.axis { v["axis"] = json!(a) }
        if let Some(f) = self.fifths { v["fifths"] = json!(f) }
        if let Some((a, b)) = self.delta { v["delta"] = json!([a, b]) }
        if let Some(f) = self.f { v["f"] = json!(f) }
        if let Some(t) = self.end_tick { v["end_tick"] = json!(t) }
        if let Some(b) = self.bar { v["bar"] = json!(b) }
        if let Some(w) = self.w0 { v["w0"] = json!(w) }
        if let Some(k) = self.which { v["which"] = json!(k) }
        if !self.moves.is_empty() { v["moves"] = json!(self.moves) }
        if let Some(p) = self.pitch { v["pitch"] = json!(p) }
        if let Some((s, b)) = self.gap { v["gap"] = json!([s, b]) }
        v
    }
    /// one fact set (none: as at a press)
    fn set(&mut self, k: &str, v: &Value) -> Result<(), String> {
        let n = || v.as_f64().ok_or_else(|| format!("press: {k} isn't a number"));
        match k {
            "kind" => self.kind = v.as_str().unwrap_or("").into(),
            "x" => self.x = n()?, "y" => self.y = n()?, "sx" => self.sx = n()?, "sy" => self.sy = n()?,
            "cap" => self.cap = n()? as i64,
            "moved" => self.moved = v.as_bool().unwrap_or(false),
            "axis" => self.axis = v.as_str().map(str::to_string),
            "steps" => self.steps = v.as_f64().unwrap_or(0.0),
            "fifths" => self.fifths = v.as_f64(),
            "dx" => self.dx = v.as_f64().unwrap_or(0.0),
            "delta" => self.delta = v.as_array().filter(|a| a.len() >= 2).map(|a| (a[0].as_f64().unwrap_or(0.0), a[1].as_f64().unwrap_or(0.0))),
            "lx" => self.lx = v.as_f64().unwrap_or(0.0), "ly" => self.ly = v.as_f64().unwrap_or(0.0),
            "skipped" => self.skipped = v.as_bool().unwrap_or(false),
            "was_sel" => self.was_sel = v.as_bool().unwrap_or(false),
            "f" => self.f = v.as_f64(), "end_tick" => self.end_tick = v.as_f64(),
            "bar" => self.bar = v.as_f64().map(|b| b as i64), "w0" => self.w0 = v.as_f64(),
            "which" => self.which = v.as_f64().map(|k| k as i64),
            "moves" => self.moves = v.as_array().map_or(vec![], |a| a.iter().filter_map(Value::as_f64).map(|k| k as i64).collect()),
            "pitch" => self.pitch = v.as_f64(),
            "gap" => self.gap = v.as_array().filter(|a| a.len() >= 2).and_then(|a| Some((a[0].as_f64()? as usize, a[1].as_f64()? as i64))),
            other => return Err(format!("press: no fact {other:?}")),
        }
        Ok(())
    }
}

fn num_of(v: Option<&V>) -> Option<f64> { match v { Some(V::Int(i)) => Some(*i as f64), Some(V::Float(f)) => Some(*f), _ => None } }
fn flag_of(v: Option<&V>) -> bool { matches!(v, Some(V::Bool(true))) }
fn name_of(a: &[V]) -> Vec<u8> { match a.first() { Some(V::Str(x)) => x.clone(), _ => vec![] } }

impl Editor {
    pub(crate) fn put_press(&mut self, p: Option<Press>) {
        if self.press != p { self.press = p; self.version += 1 }
    }

    /// a press begun (facts: the plain ones, PLAIN's), or ended (none)
    pub fn set_press(&mut self, facts: Option<&Value>) -> Result<(), String> {
        let p = match facts {
            Some(f) => {
                let mut p = Press::default();
                if let Some(o) = f.as_object() { for (k, v) in o { if PLAIN.contains(&k.as_str()) { p.set(k, v)? } } }
                Some(p)
            }
            None => None,
        };
        self.begin_press(p);
        Ok(())
    }
    /// ...as it is, nothing taken hold of yet
    pub(crate) fn begin_press(&mut self, p: Option<Press>) {
        self.held = None;
        self.lift = None;
        self.room = None;
        self.put_press(p);
    }

    /// facts of the press changed (by the script: an axis, a note's key, a selected note...)
    pub fn press_facts(&mut self, facts: &Value) -> Result<(), String> {
        let Some(mut p) = self.press.clone() else { return Ok(()) };
        if let Some(o) = facts.as_object() { for (k, v) in o { p.set(k, v)? } }
        self.put_press(Some(p));
        Ok(())
    }

    /// the mouse dragged (mouse.rs's drag on the press; frame: mx, my, cap, ui, sp, native, gutter_w,
    /// toolbar_h): moved, a note's steps (and the notes laid out so: drag_steps, drag_fifths), a slide, a pin's delta
    /// (a slur left out: skipped) changed here; the act, for the script
    pub fn press_drag(&mut self, frame: &Value) -> Result<V, String> {
        let Some(mut p) = self.press.clone() else { return Ok(V::Bool(false)) };
        let mut op = frame.clone();
        op["op"] = json!("drag");
        op["drag_steps"] = json!(self.drag_steps.unwrap_or(0.0));
        let mut d = p.value();
        d["mark"] = self.held.as_ref().map_or(json!(false), |m| json!(m.rec.kind));
        d["gap"] = json!(p.gap.is_some());
        d["axis"] = p.axis.as_ref().map_or(json!(false), |a| json!(a));
        d["delta"] = p.delta.map_or(json!(false), |(a, b)| json!([a, b]));
        op["d"] = d;
        let r = crate::mouse::drag(&op)?;
        p.moved = flag_of(r.get("moved"));
        let a = match r.get("act") { Some(V::Array(a)) => a.clone(), _ => vec![] };
        let (mx, my) = (frame.get("mx").and_then(Value::as_f64).unwrap_or(0.0), frame.get("my").and_then(Value::as_f64).unwrap_or(0.0));
        match name_of(&a).as_slice() {
            b"note" => {
                if p.axis.is_none() { p.axis = Some("y".into()) }
                p.steps = num_of(a.get(1)).unwrap_or(0.0);
                if flag_of(a.get(2)) {
                    self.change("drag_steps", Field::Num(p.steps))?;
                    self.change("drag_fifths", p.fifths.map_or(Field::Nil, Field::Num))?;
                }
            }
            b"slide" => p.dx = num_of(a.get(1)).unwrap_or(0.0),
            b"note_space" => {
                p.axis = Some("x".into());
                p.dx = num_of(a.get(1)).unwrap_or(0.0);
            }
            b"velocity" => p.steps = num_of(a.get(1)).unwrap_or(0.0),
            b"pencil" => {
                let sp = frame.get("sp").and_then(Value::as_f64).unwrap_or(1.0);
                let (x, y) = (p.x, p.y);
                if let Some(c) = p.pencil.as_mut() { c.draw(mx - x, my - y, sp) }
            }
            b"slur_pin" | b"hairpin_pin" => {
                if flag_of(a.get(1)) { p.skipped = true }
                p.delta = Some((num_of(a.get(2)).unwrap_or(0.0), num_of(a.get(3)).unwrap_or(0.0)));
                p.lx = mx;
                p.ly = my;
            }
            _ => {}
        }
        self.put_press(Some(p));
        Ok(r)
    }

    /// what's being dragged laid out where it goes as it moves (lifts.rs's drag): the score is built again only when
    /// that place changes. A barline on the pages: the rooms it moves, in tenths of a space (barline_drag.rs);
    /// elsewhere its bar wider or narrower, in 2 % steps (the press's f); a trill
    /// line's end (x: the mouse in score units): on the grid of the value being entered (its
    /// end_tick), none before the trill; a marking: on the note it goes to (target, its tick); a note
    /// dragged sideways: the room before its column, by quarter spaces.
    /// Whether that changed
    pub fn press_live(&mut self, lay: &Layout, x: f64, target: Option<i64>) -> Result<bool, String> {
        let Some(mut p) = self.press.clone() else { return Ok(false) };
        let held = || self.held.as_ref().ok_or_else(|| format!("press: a {} dragged, no marking held", p.kind));
        let new = match p.kind.as_str() {
            "barline" if p.room.is_some() => {
                let bar = p.bar.ok_or("press: a barline dragged, no bar held")?;
                let (side, lo, hi) = p.room.unwrap();
                let by = crate::barline_drag::kept(p.dx, lo, hi);
                p.f = Some(by);
                lay.mticks.get(bar.max(0) as usize).map(|mt| Drag { kind: side.drag_kind().into(), tick: Some(mt.0), f: Some(by), ..Drag::default() })
            }
            "barline" => {
                let bar = p.bar.ok_or("press: a barline dragged, no bar held")?;
                let w0 = p.w0.unwrap_or(1.0);
                let f = (((w0 + p.dx) / w0).max(0.1) * 50.0 + 0.5).floor() / 50.0;
                p.f = Some(f);
                lay.mticks.get(bar.max(0) as usize).map(|mt| Drag { kind: "bar".into(), tick: Some(mt.0), f: Some(f), ..Drag::default() })
            }
            "trill_end" => {
                let m = &held()?.rec;
                let (from, staff) = (m.tick.ok_or("press: a trill line of no tick")?, m.staff);
                let t = crate::note_input::snapped(self, tick_at(&lay.timemap, x + 0.6));
                (t as f64 > from).then(|| {
                    p.end_tick = Some(t as f64);
                    Drag { kind: "trill".into(), staff, tick: Some(from as i64), e: Some(t), ..Drag::default() }
                })
            }
            "note" => p.col.filter(|_| p.axis.as_deref() == Some("x"))
                .map(|(tick, was)| Drag { kind: "space".into(), tick: Some(tick), f: Some(was + p.dx), ..Drag::default() }),
            "mark" => {
                let m = held()?;
                let mark = DragMark { kind: m.rec.kind.to_string(), label: m.rec.label.clone(), name: m.rec.name.clone() };
                Some(Drag { kind: "mark".into(), mark: Some(mark), from: Some(m.rec.tick.ok_or("press: a marking of no tick")? as i64),
                            tick: Some(target.ok_or("press: a marking dragged to no note")?), staff: m.rec.staff, voice: Some(m.voice), ..Drag::default() })
            }
            _ => None,
        };
        self.put_press(Some(p));
        if new.is_none() || new == self.drag { return Ok(false) }
        self.drag = new;
        self.version += 1;
        Ok(true)
    }

    /// the button let go (mouse.rs's release on the press; frame: layout; target: whether a marking
    /// goes to another note): what was dragged laid out as it is again (undrag, when it was where it
    /// went), the notes dragged up or down too; the act (drops.rs's release does it, or the script),
    /// the press kept until the script ends it (set_press(None))
    pub fn press_release(&mut self, frame: &Value, target: bool) -> Result<V, String> {
        let Some(p) = self.press.clone() else { return Ok(V::Bool(false)) };
        let mut op = frame.clone();
        op["op"] = json!("release");
        op["drag_steps"] = json!(self.drag_steps.is_some());
        op["drag"] = json!(self.drag.is_some());
        let mut d = p.value();
        d["axis"] = p.axis.as_ref().map_or(json!(false), |a| json!(a));
        d["target"] = json!(target);
        d["dyn"] = json!(p.dyn_at.is_some());
        op["d"] = d;
        let r = crate::mouse::release(&op)?;
        if let Some(V::Array(a)) = r.get("act") {
            if name_of(a) == b"note" && flag_of(a.get(1)) {
                self.change("drag_steps", Field::Nil)?;
                self.change("drag_fifths", Field::Nil)?;
            }
        }
        if self.drag.take().is_some() { self.version += 1 }
        Ok(r)
    }

    /// as the script reads it: the press's plain facts
    pub fn press_value(&self) -> Option<Value> { self.press.as_ref().map(Press::value) }

    /// a call (ScoreCore_EditorPress; lay, staves: the score laid out now): op "press" (facts),
    /// "end", "set" (facts; unset: those made none); "drag" and a marking's
    /// height are lifts.rs's, "release" is drops.rs's. mark, with facts: the place of the marking the press took hold of (1-based).
    /// The answer, a Lua chunk: {}
    pub fn press_call(&mut self, lay: &Layout, staves: &[Staff], op: &Value) -> Result<String, String> {
        let v = match op.get("op").and_then(Value::as_str).unwrap_or("") {
            "press" => { self.set_press(Some(op.get("facts").unwrap_or(&json!({}))))?; V::Object(Default::default()) }
            "end" => { self.set_press(None)?; V::Object(Default::default()) }
            "set" => {
                self.press_facts(op.get("facts").unwrap_or(&json!({})))?;
                let unset: serde_json::Map<String, Value> = op.get("unset").and_then(Value::as_array).map_or(Default::default(), |a| {
                    a.iter().filter_map(Value::as_str).map(|k| (k.to_string(), Value::Null)).collect()
                });
                if !unset.is_empty() { self.press_facts(&Value::Object(unset))? }
                if let (Some(i), true) = (op.get("mark").and_then(Value::as_f64), self.press.is_some()) {
                    self.held = Some(Held::of(lay, staves, i as usize).ok_or_else(|| format!("press: no marking {i}"))?);
                }
                V::Object(Default::default())
            }
            other => return Err(format!("press: no op {other:?}")),
        };
        let mut out = String::from("return ");
        profiles::lua(&v, &mut out);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(mx: f64, my: f64, cap: i64) -> Value {
        json!({ "mx": mx, "my": my, "cap": cap, "ui": 1.0, "sp": 10.0, "native": false, "gutter_w": 0, "toolbar_h": 30 })
    }

    #[test]
    fn a_curve_drawn_across_a_lane() {
        // pressed at 10 spaces across, velocity 20; its line from 5 to 40 spaces; 10 pixels a space (the lane's 4.8
        // spaces: 48 pixels for 127)
        let mut e = Editor::default();
        let c = Pencil { si: 0, x0: 10.0, v0: 20.0, xa: 5.0, xb: 40.0, pts: vec![(10.0, 20.0)] };
        e.put_press(Some(Press { kind: "pencil".into(), x: 100.0, y: 200.0, cap: 1, pencil: Some(c), ..Press::default() }));
        e.press_drag(&frame(200.0, 200.0 - 48.0 * 100.0 / 127.0, 1)).unwrap();    // (to 20 spaces, velocity 120)
        let p = e.press.clone().unwrap();
        let c = p.pencil.as_ref().unwrap();
        assert!(p.moved && c.pts.len() == 2 && (c.pts[1].0 - 20.0).abs() < 1e-9 && (c.pts[1].1 - 120.0).abs() < 1e-6, "{c:?}");
        assert_eq!([9.0, 10.0, 15.0, 20.0, 21.0].map(|x| c.at(x)), [None, Some(20), Some(70), Some(120), None], "between its ends only");
        assert_eq!(p.label().as_deref(), Some("Velocity 120"));
        // back over itself, and past the top: the latest stroke across a place, kept to 127
        e.press_drag(&frame(150.0, 100.0, 1)).unwrap();
        let c = e.press.clone().unwrap().pencil.unwrap();
        assert_eq!([12.0, 15.0, 18.0].map(|x| c.at(x)), [Some(40), Some(127), Some(123)]);   // (18: on the way back, 120 to 127)
        // past its line: not drawn there
        let c = Pencil { pts: vec![(30.0, 64.0), (50.0, 64.0)], ..c };
        assert_eq!([35.0, 40.0, 45.0].map(|x| c.at(x)), [Some(64), Some(64), None]);
    }

    #[test]
    fn a_note_dragged_up_then_let_go() {
        let mut e = Editor::default();
        e.set_press(Some(&json!({ "kind": "note", "x": 100, "y": 200, "cap": 1, "steps": 0, "fifths": 2 }))).unwrap();
        e.press_drag(&frame(101.0, 201.0, 1)).unwrap();
        assert!(!e.press.as_ref().unwrap().moved, "not 3 pixels yet");
        let r = e.press_drag(&frame(100.0, 180.0, 1)).unwrap();
        let mut t = String::new();
        profiles::lua(&r, &mut t);
        assert!(t.contains("\"note\",4,true"), "{t}");
        let p = e.press.clone().unwrap();
        assert!(p.moved && p.steps == 4.0);
        assert_eq!((e.drag_steps, e.drag_fifths), (Some(4.0), Some(2.0)), "laid out with the notes moved");
        let r = e.press_release(&json!({ "layout": true }), false).unwrap();
        let mut t = String::new();
        profiles::lua(&r, &mut t);
        assert!(t.contains("\"note\",true,\"move\""), "{t}");
        assert_eq!(e.drag_steps, None, "laid out as they are again");
        assert!(e.press.is_some(), "kept until the script ends it");
        e.set_press(None).unwrap();
        assert!(e.press.is_none() && e.press_value().is_none());
    }

    #[test]
    fn what_is_dragged_laid_out_where_it_goes() {
        let mark = |kind: &'static str, label: &str, staff: usize, tick: f64| MarkRec { kind, label: Some(label.into()), staff: Some(staff), tick: Some(tick), ..MarkRec::default() };
        let lay = Layout { mticks: vec![(0, 3840), (3840, 3840)], timemap: vec![(0.0, 0.0), (3840.0, 40.0), (7680.0, 80.0)],
                           marks: vec![mark("orn", "tr", 1, 960.0), mark("dyn", "p", 2, 0.0)], ..Layout::default() };
        let mut e = Editor::default();
        // a barline: the bar's width in 2 % steps
        e.set_press(Some(&json!({ "kind": "barline", "x": 0, "y": 0, "cap": 1, "dx": 2.04, "bar": 1, "w0": 10 }))).unwrap();
        assert!(e.press_live(&lay, 0.0, None).unwrap());
        assert_eq!(e.drag, Some(Drag { kind: "bar".into(), tick: Some(3840), f: Some(1.2), ..Drag::default() }));
        assert_eq!(e.press.as_ref().unwrap().f, Some(1.2), "kept for the bar's width when let go");
        assert!(e.lua().contains("drag=true,"));
        e.press_facts(&json!({ "dx": 2.06 })).unwrap();
        assert!(!e.press_live(&lay, 0.0, None).unwrap(), "the same step: not built again");
        e.press_facts(&json!({ "dx": -30 })).unwrap();
        assert!(e.press_live(&lay, 0.0, None).unwrap());
        assert_eq!(e.press.as_ref().unwrap().f, Some(0.1), "a tenth at least");
        e.press_facts(&json!({ "bar": 2 })).unwrap();
        assert!(!e.press_live(&lay, 0.0, None).unwrap(), "no such bar: as it was");
        let mut t = String::new();
        profiles::lua(&e.press_release(&json!({ "layout": true }), false).unwrap(), &mut t);
        assert!(t.contains("[\"undrag\"]=true") || t.contains("undrag=true"), "{t}");
        assert!(e.drag.is_none() && !e.lua().contains("drag=true"));
        // a trill line's end: on the grid of the value being entered, after the trill's start
        e.set_press(Some(&json!({ "kind": "trill_end", "x": 0, "y": 0, "cap": 1 }))).unwrap();
        assert!(e.press_live(&lay, 30.0, None).is_err(), "no marking held");
        e.press_call(&lay, &[], &json!({ "op": "set", "mark": 1 })).unwrap();
        assert!(e.press_call(&lay, &[], &json!({ "op": "set", "mark": 3 })).is_err(), "no third marking");
        assert!(e.press_live(&lay, 30.0, None).unwrap());
        assert_eq!(e.drag, Some(Drag { kind: "trill".into(), staff: Some(1), tick: Some(960), e: Some(2880), ..Drag::default() }));
        assert!(!e.press_live(&lay, 31.0, None).unwrap() && !e.press_live(&lay, 5.0, None).unwrap(), "the same place; before the trill: none");
        assert_eq!(e.press.as_ref().unwrap().end_tick, Some(2880.0));
        // a marking on another note
        e.press_release(&json!({ "layout": true }), false).unwrap();
        e.set_press(Some(&json!({ "kind": "mark", "x": 0, "y": 0, "cap": 1 }))).unwrap();
        assert!(e.held.is_none(), "the trill let go");
        e.press_call(&lay, &[], &json!({ "op": "set", "mark": 2 })).unwrap();
        assert!(e.press_live(&lay, 0.0, Some(960)).unwrap() && !e.press_live(&lay, 0.0, Some(960)).unwrap() && e.press_live(&lay, 0.0, Some(1920)).unwrap());
        let g = e.drag.clone().unwrap();
        assert_eq!((g.from, g.tick, g.staff, g.mark.unwrap().label.as_deref()), (Some(0), Some(1920), Some(2), Some("p")));
        assert!(e.press_live(&lay, 0.0, None).is_err(), "no note to go to");
        e.set_press(None).unwrap();
        assert!(!e.press_live(&lay, 0.0, Some(960)).unwrap(), "no press: nothing dragged");
    }

    #[test]
    fn a_slur_pin_dragged() {
        let mut e = Editor::default();
        e.set_press(Some(&json!({ "kind": "slur_pin", "x": 50, "y": 50, "cap": 1, "delta": [0, 0], "lx": 50, "ly": 50 }))).unwrap();
        let r = e.press_drag(&frame(70.0, 50.0, 1)).unwrap();
        let mut t = String::new();
        profiles::lua(&r, &mut t);
        assert!(t.contains("\"slur_pin\",true,2"), "{t}");
        let p = e.press.clone().unwrap();
        assert!(p.skipped && p.delta == Some((2.0, 0.0)) && p.lx == 70.0);
        e.press_drag(&frame(80.0, 50.0, 1 | 8)).unwrap();
        assert_eq!(e.press.as_ref().unwrap().delta, Some((2.25, 0.0)), "Shift: a quarter as far");
        assert!(e.press_facts(&json!({ "nope": 1 })).is_err());
    }
}
