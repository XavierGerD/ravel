//! The other selections, held by the editor's state the core owns (docs/HOSTS.md phase 7 step 3,
//! the other selections' group; was Score Editor.lua's PV.sel_marks, PV.sel_break, PV.sel_barline,
//! PV.dyn_span and PV.anchor): markings selected with a box (each kept as sel_mark.rs keeps one,
//! found again after the score is laid out again), a break's mark, a barline, the place or span
//! chosen in a dynamics row, the note Shift+click selects from, the notehead last clicked (Enter's,
//! on a tied note: not read by the script). The core decides what one selected
//! lets go of: a box's markings the marking selected; a barline the marking and the bars; a span in
//! a dynamics row the bars, a tied note's piece and the markings; a press on the score the box's
//! markings, the barline and the span (a break's mark: selected or not); Esc all but the anchor.

use serde_json::{json, Value};

use crate::editor::{Editor, Field};
use crate::layout::Layout;
use crate::model::Staff;
use crate::query;
use crate::sel_mark::Mark;

/// a barline selected: the bar it ends (0-based), its staff (1-based, the layout's)
#[derive(Clone, Debug, PartialEq)]
pub struct Barline { pub m: f64, pub staff: f64 }

/// the place or span chosen in a dynamics row: its staff (the layout's), ticks, voice, the row's y
#[derive(Clone, Debug, PartialEq)]
pub struct DynSpan { pub staff: f64, pub t1: f64, pub t2: f64, pub voice: Option<f64>, pub y: Option<f64> }

/// the note Shift+click selects from: its staff and tick
#[derive(Clone, Debug, PartialEq)]
pub struct Anchor { pub staff: f64, pub tick: f64 }

/// the notehead last clicked, or whose menu was opened: its note (its take's name, its place in it)
/// and its tick. Enter ties a tied note on, or unties it, there (value_acts.rs)
#[derive(Clone, Debug, PartialEq)]
pub struct Head { pub take: String, pub index: i64, pub tick: i64 }

/// the other selections together (none of each: empty)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Others { pub marks: Vec<Mark>, pub brk: Option<f64>, pub barline: Option<Barline>, pub dyn_span: Option<DynSpan>, pub anchor: Option<Anchor>,
                    pub head: Option<Head> }

impl Others {
    fn value(&self) -> Value {
        let mut v = json!({});
        if !self.marks.is_empty() { v["sel_marks"] = json!(self.marks.iter().map(|m| m.i).collect::<Vec<_>>()) }
        if let Some(b) = self.brk { v["sel_break"] = json!(b) }
        if let Some(b) = &self.barline { v["sel_barline"] = json!({ "m": b.m, "staff": b.staff }) }
        if let Some(d) = &self.dyn_span {
            let mut o = json!({ "staff": d.staff, "t1": d.t1, "t2": d.t2 });
            if let Some(x) = d.voice { o["voice"] = json!(x) }
            if let Some(x) = d.y { o["y"] = json!(x) }
            v["dyn_span"] = o;
        }
        if let Some(a) = &self.anchor { v["anchor"] = json!({ "staff": a.staff, "tick": a.tick }) }
        v
    }
}

impl Editor {
    fn put_others(&mut self, o: Others) {
        if self.others != o { self.others = o; self.version += 1 }
    }
    fn let_go(&mut self, passage: bool, mark: bool, piece: bool) -> Result<(), String> {
        if passage && self.passage.is_some() { self.passage = None; self.version += 1 }
        if mark && self.mark.is_some() { self.mark = None; self.version += 1 }
        if piece { self.change("piece_tick", Field::Nil)? }
        Ok(())
    }

    /// markings selected with a box or a filter (the layout's places, 1-based); some: the marking selected let go
    pub fn select_marks(&mut self, lay: &Layout, is: &[usize]) -> Result<(), String> {
        let marks = is.iter().map(|&i| Mark::of(lay, i).ok_or_else(|| format!("sel: no marking {i} in the layout"))).collect::<Result<Vec<_>, _>>()?;
        if !marks.is_empty() { self.let_go(false, true, false)? }
        let mut o = self.others.clone();
        o.marks = marks;
        self.put_others(o);
        Ok(())
    }

    /// after the score was laid out again: the box's markings found again (those gone let go)
    pub fn marks_rebuilt(&mut self, lay: &Layout) {
        if self.others.marks.is_empty() { return }
        let mut o = self.others.clone();
        o.marks = o.marks.iter().filter_map(|old| {
            let k = lay.marks.iter().rposition(|m| m.kind == old.kind && m.staff == old.staff
                                                   && m.tick == old.tick && m.label == old.label)?;
            Mark::of(lay, k + 1)
        }).collect();
        self.put_others(o);
    }

    /// the notehead clicked (its place among the layout's hits, 1-based)
    pub fn click_head(&mut self, lay: &Layout, staves: &[Staff], hit: usize) {
        let Some(i) = hit.checked_sub(1) else { return };
        let Some(id) = query::note_id(lay, staves, i) else { return };
        let (si, r) = lay.hits[i].ev;
        self.others.head = Some(Head { take: id.take.to_string(), index: id.index, tick: staves[si].ev(r).tick });
    }

    /// the note Shift+click selects from
    pub fn set_anchor(&mut self, a: Option<Anchor>) { let mut o = self.others.clone(); o.anchor = a; self.put_others(o) }

    /// a break's mark selected (its bar; none: none)
    pub fn select_break(&mut self, bar: Option<f64>) { let mut o = self.others.clone(); o.brk = bar; self.put_others(o) }

    /// a barline selected (none: none): the marking and the bars let go
    pub fn select_barline(&mut self, b: Option<Barline>) -> Result<(), String> {
        if b.is_some() { self.let_go(true, true, false)? }
        let mut o = self.others.clone();
        o.barline = b;
        self.put_others(o);
        Ok(())
    }

    /// a place or span chosen in a dynamics row (none: none): the bars, a tied note's piece, the
    /// marking and the box's markings let go
    pub fn select_dyn_span(&mut self, d: Option<DynSpan>) -> Result<(), String> {
        let mut o = self.others.clone();
        if d.is_some() { self.let_go(true, true, true)?; o.marks.clear() }
        o.dyn_span = d;
        self.put_others(o);
        Ok(())
    }

    /// a press on the score: the box's markings, the barline and the span let go; a break's mark
    /// selected (its bar) or none
    pub fn score_pressed(&mut self, brk: Option<f64>) {
        let o = Others { marks: vec![], barline: None, dyn_span: None, brk, ..self.others.clone() };
        self.put_others(o);
    }

    /// Esc (keys.rs's deselect): the bars, the marking, the box's markings, the barline, the span
    pub fn deselect(&mut self) -> Result<(), String> {
        self.let_go(true, true, false)?;
        let mut o = self.others.clone();
        o.marks.clear();
        o.barline = None;
        o.dyn_span = None;
        self.put_others(o);
        Ok(())
    }

    /// as the script reads them: sel_marks (places), sel_break, sel_barline, dyn_span, anchor
    pub fn others_value(&self) -> Value { self.others.value() }

    /// a call (ScoreCore_EditorSel): op "marks" (is), "break" (bar), "barline" (m, staff), "dyn_span"
    /// (staff, t1, t2, voice, y), "anchor" (staff, tick): none of them given, none selected
    pub fn sel_call(&mut self, lay: &Layout, op: &Value) -> Result<Value, String> {
        let num = |k: &str| op.get(k).and_then(Value::as_f64).filter(|x| x.is_finite());
        match op.get("op").and_then(Value::as_str).unwrap_or("") {
            "marks" => {
                let is: Vec<usize> = op.get("is").and_then(Value::as_array).map_or(vec![], |a| a.iter().filter_map(Value::as_f64).map(|i| i as usize).collect());
                self.select_marks(lay, &is)?
            }
            "break" => self.select_break(num("bar")),
            "barline" => self.select_barline(num("m").map(|m| Barline { m, staff: num("staff").unwrap_or(1.0) }))?,
            "dyn_span" => {
                let d = match (num("staff"), num("t1"), num("t2")) {
                    (Some(staff), Some(t1), Some(t2)) => Some(DynSpan { staff, t1, t2, voice: num("voice"), y: num("y") }),
                    _ => None,
                };
                self.select_dyn_span(d)?
            }
            "anchor" => self.set_anchor(num("staff").zip(num("tick")).map(|(staff, tick)| Anchor { staff, tick })),
            other => return Err(format!("sel: no op {other:?}")),
        }
        Ok(json!({}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::MarkRec;

    fn lay() -> Layout {
        let mark = |kind: &'static str, tick: f64| MarkRec { kind, staff: Some(1), tick: Some(tick), ..MarkRec::default() };
        Layout { marks: vec![mark("dyn", 0.0), mark("slur", 0.0), mark("dyn", 960.0)], ..Layout::default() }
    }

    #[test]
    fn what_each_lets_go_of() {
        let mut lay = lay();
        let mut e = Editor::default();
        e.select_mark(&lay, Some(1)).unwrap();
        e.select_marks(&lay, &[2, 3]).unwrap();
        assert!(e.mark.is_none(), "a box's markings: the marking let go");
        assert_eq!(e.others_value()["sel_marks"], json!([2, 3]));
        lay.marks.insert(0, MarkRec { kind: "clef", staff: Some(1), tick: Some(0.0), ..MarkRec::default() });
        e.marks_rebuilt(&lay);
        assert_eq!(e.others_value()["sel_marks"], json!([3, 4]), "found again after a rebuild");
        lay.marks.remove(3);
        e.marks_rebuilt(&lay);
        assert_eq!(e.others_value()["sel_marks"], json!([3]), "one gone: let go");
        e.select_dyn_span(Some(DynSpan { staff: 1.0, t1: 0.0, t2: 960.0, voice: Some(1.0), y: None })).unwrap();
        assert!(e.others.marks.is_empty() && e.others.dyn_span.is_some());
        e.sel_call(&lay, &json!({ "op": "anchor", "staff": 1, "tick": 480 })).unwrap();
        e.score_pressed(Some(4.0));
        assert_eq!(e.others_value(), json!({ "sel_break": 4.0, "anchor": { "staff": 1.0, "tick": 480.0 } }), "a press: the span gone, the break's mark selected");
        e.sel_call(&lay, &json!({ "op": "barline", "m": 2, "staff": 1 })).unwrap();
        e.select_mark(&lay, Some(1)).unwrap();
        e.deselect().unwrap();
        assert!(e.mark.is_none() && e.others.barline.is_none() && e.others.anchor.is_some(), "Esc: all but the anchor");
        assert!(e.sel_call(&lay, &json!({ "op": "marks", "is": [9] })).is_err());
    }
}
