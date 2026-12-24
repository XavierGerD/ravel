//! The marking selected (a dynamic, a slur, a clef change, a beam...: one of the layout's marks),
//! held by the editor's state the core owns (docs/HOSTS.md phase 7 step 3, the selection's
//! group; was Score Editor.lua's st.sel_mark and the rebuild's finding it again). Kept as its place
//! among the layout's marks (1-based, as the script's records number them: `i`) and what it is
//! (kind, staff, tick, label, voice), so that after the score is laid out again the same marking is found
//! (the last that matches: query.rs's marks with a match) or none is selected. The script reads it
//! as the layout's record of that place (score/editor.lua).

use serde_json::{json, Value};

use crate::editor::Editor;
use crate::layout::Layout;
use crate::query;

/// the marking selected: its place among the layout's marks (1-based) and what it is
#[derive(Clone, Debug, PartialEq)]
pub struct Mark { pub i: usize, pub kind: String, pub staff: Option<usize>, pub tick: Option<f64>, pub label: Option<String>, pub voice: Option<i64> }

impl Mark {
    /// the layout's marking at place i (1-based)
    pub fn of(lay: &Layout, i: usize) -> Option<Mark> {
        let m = lay.marks.get(i.checked_sub(1)?)?;
        Some(Mark { i, kind: m.kind.to_string(), staff: m.staff, tick: m.tick, label: m.label.clone(), voice: m.voice })
    }
}

impl Editor {
    fn put_mark(&mut self, m: Option<Mark>) {
        if self.mark != m { self.mark = m; self.version += 1 }
    }

    /// the layout's marking at place i (1-based) selected; none: none
    pub fn select_mark(&mut self, lay: &Layout, i: Option<usize>) -> Result<(), String> {
        let m = match i {
            Some(i) => Some(Mark::of(lay, i).ok_or_else(|| format!("mark: no marking {i} in the layout"))?),
            None => None,
        };
        self.put_mark(m);
        Ok(())
    }

    /// after the score was laid out again: the marking selected found again (the last of its kind,
    /// staff and label at its tick; while a marking of its kind is dragged, at the drag's tick:
    /// `drag`), else none selected
    pub fn mark_rebuilt(&mut self, lay: &Layout, drag: Option<(&str, Option<f64>)>) {
        let Some(old) = self.mark.clone() else { return };
        let tick = match drag { Some((kind, Some(t))) if kind == old.kind => Some(t), _ => old.tick };
        let mut w = json!({ "kind": old.kind });
        if let Some(s) = old.staff { w["staff"] = json!(s) }
        if let Some(t) = tick { w["tick"] = json!(t) }
        if let Some(l) = &old.label { w["label"] = json!(l) }
        let found = query::marks(lay, &json!({ "match": w }));
        // (two voices' beams at one tick)
        self.put_mark(found.iter().rfind(|&&k| lay.marks[k].voice == old.voice).and_then(|&k| Mark::of(lay, k + 1)));
    }

    /// the marking selected moved to tick (a clef change moved to the next note: Right): found
    /// there once the score is laid out again
    pub fn mark_moved(&mut self, tick: f64) {
        if let Some(mut m) = self.mark.clone() { m.tick = Some(tick); self.put_mark(Some(m)) }
    }

    /// a marking call (ScoreCore_EditorMark): op "set" (i: its place, none: none selected).
    /// The answer: { i } of the marking selected after it (none: none)
    pub fn mark_call(&mut self, lay: &Layout, op: &Value) -> Result<Value, String> {
        let num = |k: &str| op.get(k).and_then(Value::as_f64).filter(|x| x.is_finite());
        match op.get("op").and_then(Value::as_str).unwrap_or("") {
            "set" => {
                let i = match num("i") { Some(i) if i >= 1.0 => Some(i as usize), Some(i) => return Err(format!("mark: no marking {i}")), None => None };
                self.select_mark(lay, i)?
            }
            other => return Err(format!("mark: no op {other:?}")),
        }
        Ok(self.mark.as_ref().map_or(json!({}), |m| json!({ "i": m.i })))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::MarkRec;

    fn mark(kind: &'static str, staff: usize, tick: f64, label: Option<&str>) -> MarkRec {
        MarkRec { kind, staff: Some(staff), tick: Some(tick), label: label.map(str::to_string), ..MarkRec::default() }
    }

    #[test]
    fn found_again_after_a_rebuild() {
        let mut lay = Layout { marks: vec![mark("dyn", 1, 0.0, Some("p")), mark("dyn", 1, 960.0, Some("f")), mark("slur", 2, 0.0, None)], ..Layout::default() };
        let mut e = Editor::default();
        e.select_mark(&lay, Some(2)).unwrap();
        assert_eq!(e.mark.as_ref().map(|m| (m.i, m.label.as_deref())), Some((2, Some("f"))));
        assert_eq!(e.version, 1);
        assert!(e.select_mark(&lay, Some(4)).is_err(), "no fourth marking");
        lay.marks.insert(0, mark("clef", 1, 0.0, None));            // (laid out again: a marking before it)
        e.mark_rebuilt(&lay, None);
        assert_eq!(e.mark.as_ref().map(|m| m.i), Some(3));
        lay.marks[2].tick = Some(1920.0);                           // (dragged a beat on)
        e.mark_rebuilt(&lay, Some(("dyn", Some(1920.0))));
        assert_eq!(e.mark.as_ref().map(|m| (m.i, m.tick)), Some((3, Some(1920.0))), "found at the drag's tick");
        e.mark_rebuilt(&lay, Some(("slur", Some(0.0))));
        assert_eq!(e.mark.as_ref().map(|m| m.i), Some(3), "another kind dragged: at its own tick");
        e.mark_moved(2880.0);
        lay.marks[2].tick = Some(2880.0);                           // (moved by the editor: Right)
        e.mark_rebuilt(&lay, None);
        assert_eq!(e.mark.as_ref().map(|m| (m.i, m.tick)), Some((3, Some(2880.0))), "found where it was moved");
        lay.marks.remove(2);
        e.mark_rebuilt(&lay, None);
        assert_eq!(e.mark, None, "gone: none selected");
    }

    #[test]
    fn two_voices_beams_at_one_tick() {
        let beam = |voice| MarkRec { voice: Some(voice), ..mark("beam", 1, 0.0, Some("beam")) };
        let lay = Layout { marks: vec![beam(1), beam(2)], ..Layout::default() };
        let mut e = Editor::default();
        for i in [1, 2] {
            e.select_mark(&lay, Some(i)).unwrap();
            e.mark_rebuilt(&lay, Some(("beam", Some(0.0))));
            assert_eq!(e.mark.as_ref().map(|m| m.i), Some(i), "the one selected");
        }
    }

    #[test]
    fn its_calls_and_its_copy() {
        let lay = Layout { marks: vec![mark("dyn", 1, 0.0, Some("p")), mark("slur", 2, 0.0, None)], ..Layout::default() };
        let mut e = Editor::default();
        assert_eq!(e.mark_call(&lay, &json!({ "op": "set", "i": 2 })).unwrap(), json!({ "i": 2 }));
        assert!(e.lua().contains("sel_mark=2,"), "{}", e.lua());
        e.mark_rebuilt(&lay, None);
        assert_eq!(e.mark.as_ref().map(|m| m.i), Some(2), "a slur with no label found again");
        assert_eq!(e.mark_call(&lay, &json!({ "op": "set" })).unwrap(), json!({}));
        assert!(!e.lua().contains("sel_mark"));
        assert!(e.mark_call(&lay, &json!({ "op": "set", "i": 0 })).is_err());
        assert!(e.mark_call(&lay, &json!({ "op": "x" })).is_err());
    }
}
