//! The bar selection (Sibelius's passage), held by the editor's state the core owns (docs/HOSTS.md
//! phase 7 step 3, the selection's group; was Score Editor.lua's st.sel_bars, bar_range,
//! select_bar, move_passage and check_passage). A click on a staff between its notes selects that
//! bar of that staff, Shift+click extends it to a range of bars and staves; Left / Right move it a
//! bar (Shift: its end). Its ends are kept by staff key (the staff's track and grand-staff part, so
//! they survive the score being built again) and bar (0-based). The notes starting in it are
//! selected with it (select_acts.rs).

use serde_json::{json, Value};

use crate::editor::Editor;
use crate::layout::{Layout, StaffInfo};
use crate::model::Staff;
use crate::query;

/// one end of the passage: a staff (by key) and a bar (0-based)
#[derive(Clone, Debug, PartialEq)]
pub struct End { pub key: String, pub bar: i64 }

/// the passage: its anchor (where it was started) and its end (where it was extended to)
#[derive(Clone, Debug, PartialEq)]
pub struct Passage { pub a: End, pub b: End }

/// the passage in the score as laid out now: its first and last staff (1-based, as the script's
/// layout counts them), first and last bar (0-based), and the ticks it spans (t2 past its end)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range { pub s1: usize, pub s2: usize, pub m1: i64, pub m2: i64, pub t1: i64, pub t2: i64 }

/// what a passage's check after the score was built again says
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Check {
    /// none, or its notes are the selected ones still
    Keep,
    /// gone: its staves or bars no longer there, or the notes' selection changed some other way
    /// (undo, the MIDI editor...)
    Drop,
    /// after its edit: its notes to be selected again (select_acts.rs)
    Reselect,
}

/// staff i's key (1-based): its track and grand-staff part, else its place
pub fn staff_key(s: &StaffInfo, i: usize) -> String {
    match &s.track { Some(t) => format!("{t}:{}", s.grand_part.unwrap_or(0)), None => format!("#{i}") }
}

/// the staff a key names (1-based; the last one of that key, as the script's loop found it)
fn staff_of(lay: &Layout, key: &str) -> Option<usize> {
    lay.staves.iter().enumerate().rev().find(|(i, s)| staff_key(s, i + 1) == key).map(|(i, _)| i + 1)
}

/// staff i's end at bar `bar`, if there's such a staff
fn end_at(lay: &Layout, i: usize, bar: i64) -> Result<End, String> {
    let s = i.checked_sub(1).and_then(|k| lay.staves.get(k)).ok_or_else(|| format!("passage: no staff {i}"))?;
    Ok(End { key: staff_key(s, i), bar })
}

impl Passage {
    /// where it is in the score laid out now: none when a staff of it is gone or it starts past the
    /// last bar (its end past the last bar: cut there)
    pub fn range(&self, lay: &Layout) -> Option<Range> {
        let (i1, i2) = (staff_of(lay, &self.a.key)?, staff_of(lay, &self.b.key)?);
        let last = lay.mticks.len() as i64 - 1;
        let (lo, hi) = (self.a.bar.min(self.b.bar), self.a.bar.max(self.b.bar));
        if lo > last || lo < 0 { return None }
        let (m1, m2) = (lo, hi.min(last));
        let (first, end) = (lay.mticks[m1 as usize], lay.mticks[m2 as usize]);
        Some(Range { s1: i1.min(i2), s2: i1.max(i2), m1, m2, t1: first.0, t2: end.0 + end.1 })
    }

    /// as the script reads it: { a = { key, bar }, b = { key, bar } }
    pub fn value(&self) -> Value {
        json!({ "a": { "key": self.a.key, "bar": self.a.bar }, "b": { "key": self.b.key, "bar": self.b.bar } })
    }
}

impl Range {
    pub fn value(&self) -> Value {
        json!({ "s1": self.s1, "s2": self.s2, "m1": self.m1, "m2": self.m2, "t1": self.t1, "t2": self.t2 })
    }
}

impl Editor {
    fn put_passage(&mut self, p: Option<Passage>) {
        if self.passage != p { self.passage = p; self.version += 1 }
    }

    /// the passage where it is in the score laid out now (none: no passage, or it's gone)
    pub fn passage_range(&self, lay: &Layout) -> Option<Range> { self.passage.as_ref()?.range(lay) }

    /// bar `bar` of staff i clicked: that bar selected; extend (Shift): the passage from its anchor
    /// to there
    pub fn select_bar(&mut self, lay: &Layout, i: usize, bar: i64, extend: bool) -> Result<(), String> {
        let at = end_at(lay, i, bar)?;
        let a = match (&self.passage, extend) { (Some(p), true) => p.a.clone(), _ => at.clone() };
        self.put_passage(Some(Passage { a, b: at }));
        Ok(())
    }

    /// the passage from staff a.0's bar a.1 (its anchor) to staff b.0's bar b.1 (Select more, Ctrl+A,
    /// bars pasted)
    pub fn set_passage(&mut self, lay: &Layout, a: (usize, i64), b: (usize, i64)) -> Result<(), String> {
        let p = Passage { a: end_at(lay, a.0, a.1)?, b: end_at(lay, b.0, b.1)? };
        self.put_passage(Some(p));
        Ok(())
    }

    /// its bars made m1 to m2, its staves kept (a bar inserted after it: the new bar selected); none
    /// when there's no passage
    pub fn passage_bars(&mut self, m1: i64, m2: i64) {
        if let Some(p) = &self.passage {
            let p = Passage { a: End { bar: m1, ..p.a.clone() }, b: End { bar: m2, ..p.b.clone() } };
            self.put_passage(Some(p));
        }
    }

    pub fn clear_passage(&mut self) { self.put_passage(None) }

    /// Left / Right (dir -1, 1): the passage moved a bar; extend (Shift): only its end, so it grows
    /// or shrinks. Not past the first or last bar. The tick to keep in view (where it now ends, on
    /// its side), none when it didn't move
    pub fn move_passage(&mut self, lay: &Layout, dir: i64, extend: bool) -> Option<i64> {
        let p = self.passage.clone()?;
        let last = lay.mticks.len() as i64 - 1;
        let step = |e: &End| End { key: e.key.clone(), bar: e.bar + dir };
        let moved = if extend {
            if p.b.bar + dir < 0 || p.b.bar + dir > last { return None }
            Passage { a: p.a.clone(), b: step(&p.b) }
        } else {
            let (lo, hi) = (p.a.bar.min(p.b.bar), p.a.bar.max(p.b.bar));
            if lo + dir < 0 || hi + dir > last { return None }
            Passage { a: step(&p.a), b: step(&p.b) }
        };
        let (start, len) = *lay.mticks.get(usize::try_from(moved.b.bar).ok()?)?;
        self.put_passage(Some(moved));
        Some(if dir > 0 { start + len - 1 } else { start })
    }

    /// after the score was built again: gone when it no longer fits the score; after an edit of it
    /// (reselect: asked once), its notes to be selected again; else gone when the selected notes are
    /// no longer just its own (their selection changed some other way)
    pub fn check_passage(&mut self, lay: &Layout, staves: &[Staff]) -> Check {
        if self.passage.is_none() { return Check::Keep }
        let reselect = std::mem::take(&mut self.reselect);
        if reselect { self.version += 1 }
        let Some(r) = self.passage_range(lay) else { self.clear_passage(); return Check::Drop };
        if reselect { return Check::Reselect }
        if query::selection_is(lay, staves, r.s1 as f64, r.s2 as f64, r.t1 as f64, r.t2 as f64) { return Check::Keep }
        self.clear_passage();
        Check::Drop
    }

    /// a passage call (ScoreCore_EditorBars): op "range" (where it is), "select" (staff, bar, extend:
    /// a bar clicked), "set" (a = { staff, bar }, b = { staff, bar }), "bars" (m1, m2: its staves
    /// kept), "clear". The answer: { range } after it
    pub fn passage_call(&mut self, lay: &Layout, op: &Value) -> Result<Value, String> {
        let num = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64).filter(|x| x.is_finite());
        let int = |v: &Value, k: &str| num(v, k).map(|x| x as i64).ok_or_else(|| format!("passage: no {k}"));
        let staff = |v: &Value| num(v, "staff").filter(|&x| x >= 1.0).map(|x| x as usize).ok_or_else(|| "passage: no staff".to_string());
        let flag = |k: &str| op.get(k).and_then(Value::as_bool).unwrap_or(false);
        let mut out = serde_json::Map::new();
        match op.get("op").and_then(Value::as_str).unwrap_or("") {
            "range" => {}
            "select" => self.select_bar(lay, staff(op)?, int(op, "bar")?, flag("extend"))?,
            "set" => {
                let end = |k: &str| -> Result<(usize, i64), String> {
                    let e = op.get(k).ok_or_else(|| format!("passage: no {k}"))?;
                    Ok((staff(e)?, int(e, "bar")?))
                };
                self.set_passage(lay, end("a")?, end("b")?)?
            }
            "bars" => self.passage_bars(int(op, "m1")?, int(op, "m2")?),
            "clear" => self.clear_passage(),
            other => return Err(format!("passage: no op {other:?}")),
        }
        if let Some(r) = self.passage_range(lay) { out.insert("range".into(), r.value()); }
        Ok(Value::Object(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// two staves (a piano's hands) and a flute, four bars of 4/4
    fn layout() -> Layout {
        let st = |track: &str, part: Option<i64>| StaffInfo { track: Some(track.into()), grand_part: part, ..StaffInfo::default() };
        Layout {
            staves: vec![st("p1", None), st("p2", Some(1)), st("p2", Some(2))],
            mticks: (0..4).map(|m| (m * 3840, 3840)).collect(),
            ..Layout::default()
        }
    }

    #[test]
    fn a_bar_clicked_and_extended() {
        let lay = layout();
        let mut e = Editor::default();
        assert_eq!(e.passage_range(&lay), None);
        e.select_bar(&lay, 3, 2, true).unwrap();
        assert_eq!(e.passage.as_ref().unwrap().a, End { key: "p2:2".into(), bar: 2 }, "Shift with none: starts there");
        e.select_bar(&lay, 1, 0, true).unwrap();
        assert_eq!(e.passage_range(&lay), Some(Range { s1: 1, s2: 3, m1: 0, m2: 2, t1: 0, t2: 3 * 3840 }));
        assert_eq!(e.version, 2);
        e.select_bar(&lay, 2, 1, false).unwrap();
        assert_eq!(e.passage_range(&lay), Some(Range { s1: 2, s2: 2, m1: 1, m2: 1, t1: 3840, t2: 7680 }));
        assert!(e.select_bar(&lay, 4, 0, false).is_err(), "no fourth staff");
        let v = e.version;
        e.select_bar(&lay, 2, 1, false).unwrap();
        assert_eq!(e.version, v, "the same passage: nothing changed");
    }

    #[test]
    fn moved_by_the_arrows() {
        let lay = layout();
        let mut e = Editor::default();
        assert_eq!(e.move_passage(&lay, 1, false), None, "no passage");
        e.set_passage(&lay, (1, 1), (2, 2)).unwrap();
        assert_eq!(e.move_passage(&lay, 1, false), Some(3 * 3840 + 3839));
        assert_eq!(e.passage_range(&lay).map(|r| (r.m1, r.m2)), Some((2, 3)));
        assert_eq!(e.move_passage(&lay, 1, false), None, "not past the last bar");
        assert_eq!(e.move_passage(&lay, -1, true), Some(2 * 3840), "Shift: its end");
        assert_eq!(e.move_passage(&lay, -1, true), Some(3840));
        assert_eq!(e.passage_range(&lay).map(|r| (r.m1, r.m2)), Some((1, 2)), "past its anchor: before it");
        assert_eq!(e.move_passage(&lay, -1, true), Some(0));
        assert_eq!(e.move_passage(&lay, -1, true), None, "not before the first");
    }

    #[test]
    fn kept_by_staff_through_a_rebuild() {
        let mut lay = layout();
        let mut e = Editor::default();
        e.set_passage(&lay, (2, 0), (3, 9)).unwrap();
        assert_eq!(e.passage_range(&lay).map(|r| (r.m2, r.t2)), Some((3, 4 * 3840)), "cut at the last bar");
        lay.staves.remove(0);                       // (the flute hidden: the piano's staves move up)
        assert_eq!(e.passage_range(&lay).map(|r| (r.s1, r.s2)), Some((1, 2)));
        e.passage_bars(1, 1);
        assert_eq!(e.passage_range(&lay).map(|r| (r.s1, r.s2, r.m1, r.m2)), Some((1, 2, 1, 1)));
        lay.staves.pop();
        assert_eq!(e.passage_range(&lay), None, "a staff of it gone");
        assert_eq!(e.check_passage(&lay, &[]), Check::Drop);
        assert_eq!(e.passage, None);
        assert_eq!(e.check_passage(&lay, &[]), Check::Keep, "none");
    }

    #[test]
    fn its_calls_and_its_copy() {
        let lay = layout();
        let mut e = Editor::default();
        let call = |e: &mut Editor, op: Value| e.passage_call(&lay, &op).unwrap();
        assert_eq!(call(&mut e, json!({ "op": "range" })), json!({}));
        let r = call(&mut e, json!({ "op": "select", "staff": 1, "bar": 3 }));
        assert_eq!(r, json!({ "range": { "s1": 1, "s2": 1, "m1": 3, "m2": 3, "t1": 3 * 3840, "t2": 4 * 3840 } }));
        assert_eq!(call(&mut e, json!({ "op": "range" })), r);
        assert_eq!(e.move_passage(&lay, 1, false), None, "the last bar: not moved, no tick");
        assert_eq!(e.move_passage(&lay, -1, false), Some(2 * 3840));
        e.reselect = true;                          // (its bars edited)
        assert_eq!(e.check_passage(&lay, &[]), Check::Reselect);
        assert!(!e.reselect, "asked once");
        assert!(e.lua().contains(r#"sel_bars={a={bar=2,key="p1:0"},b={bar=2,key="p1:0"}}"#), "{}", e.lua());
        call(&mut e, json!({ "op": "clear" }));
        assert!(!e.lua().contains("sel_bars"));
        assert!(e.passage_call(&lay, &json!({ "op": "set", "a": { "staff": 1, "bar": 0 } })).is_err());
        assert!(e.passage_call(&lay, &json!({ "op": "nothing" })).is_err());
    }
}
