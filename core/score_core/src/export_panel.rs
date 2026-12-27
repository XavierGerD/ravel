//! The Export panel (Export..., Export every part...): drawn over the score as Instrument Setup is (setup.rs's
//! dialog, the score dimmed behind it), it picks an export's format and what it writes (export.rs's Subset: the
//! part shown, the full score, every part, the parts chosen by a check box each, or the score and every part).
//! Its Export... button asks for the file (REAPER's dialog: export.rs's export_ask) and closes it; Cancel or Esc
//! close it. The editor keeps it while it's open (where its cells and buttons were drawn, the press that
//! opened it held), and what it said last, to open with next time.

use serde_json::{json, Value};

use crate::actions::{int, text};
use crate::desk::{Desk, Edits};
use crate::editor::Editor;
use crate::export::Subset;
use crate::parts;
use crate::render::Fonts;
use crate::setup_view::{Cell, Table};

/// the columns: what a row is for, then its choices
const COLS: [(&str, i64); 6] = [("label", 96), ("a", 150), ("b", 150), ("c", 150), ("d", 150), ("e", 150)];
/// the formats, as the dialog's answer names them, and as the panel does
const FORMATS: [(&str, &str); 4] = [("svg", "SVG"), ("pdf", "PDF"), ("png", "PNG"), ("musicxml", "MusicXML")];

/// what the panel says: the format, what's written (Subset::of's word: shown, score, parts, chosen, all), the
/// parts chosen (by name, as parts::all gives them; kept when another subset is picked)
#[derive(Clone, Debug, PartialEq)]
pub struct Choice { pub fmt: String, pub what: String, pub chosen: Vec<String> }

impl Default for Choice {
    fn default() -> Self { Choice { fmt: "pdf".into(), what: "shown".into(), chosen: vec![] } }
}

impl Choice {
    /// the subset it writes (part: whether a part is shown; none shown, the view shown is the full score)
    pub fn subset(&self, part: bool) -> Subset {
        match self.what.as_str() {
            "score" => Subset::Score,
            "parts" => Subset::Parts,
            "chosen" => Subset::Chosen(self.chosen.clone()),
            "all" => Subset::All,
            _ if part => Subset::Shown,
            _ => Subset::Score,
        }
    }
    /// its format, one that can be written (pdf: the macOS extension can write PDF and PNG)
    fn fmt_for(&self, pdf: bool) -> &str { if !pdf && matches!(self.fmt.as_str(), "pdf" | "png") { "svg" } else { &self.fmt } }
}

/// the panel open: its table as drawn (and the left button as last seen), Cancel as drawn, what it says, what the
/// menu item told (where the project's files are, its file, whether PDF and PNG can be written), a press on a
/// banner's button over it (held: nothing under it sees it)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Panel { pub table: Table, pub cancel: Option<Cell>, pub choice: Choice, pub dir: String, pub project: String, pub pdf: bool,
                   pub banner_left: bool, pub banner_held: bool }

impl Panel {
    /// as the script reads it: { fmt, what, chosen, cells, done, cancel }
    pub fn value(&self) -> Value {
        let cell = |c: &Cell| json!({ "x": c.x, "y": c.y, "w": c.w, "h": c.h, "row": c.row, "col": c.col });
        let mut v = json!({ "fmt": self.choice.fmt, "what": self.choice.what, "chosen": self.choice.chosen,
                            "cells": self.table.cells.iter().map(cell).collect::<Vec<_>>() });
        if let Some(d) = &self.table.done { v["done"] = cell(d) }
        if let Some(c) = &self.cancel { v["cancel"] = cell(c) }
        v
    }
}

/// what a key or the mouse did, or asks for (a cell: the act export_cell; Export...: export_go; a banner's button)
#[derive(Clone, Debug, PartialEq)]
pub enum Act { None, Closed, Go, Cell(usize, String), Banner(String) }

const KEY_UP: i64 = 30064;
const KEY_DOWN: i64 = 1685026670;

impl Editor {
    fn put_export(&mut self, p: Option<Panel>) {
        if self.export != p {
            if let Some(p) = &p { self.export_choice = p.choice.clone() }
            self.export = p;
            self.version += 1;
        }
    }
    /// the panel opened (left: the button down as it opens, the press that opened it; what: the subset it's for,
    /// else as it was last), with what the menu item told
    pub fn open_export(&mut self, left: bool, what: Option<&str>, dir: &str, project: &str, pdf: bool) {
        let mut choice = self.export_choice.clone();
        if let Some(w) = what { choice.what = w.into() }
        if !pdf && matches!(choice.fmt.as_str(), "pdf" | "png") { choice.fmt = "svg".into() }
        let table = Table { down: left, ..Table::default() };
        self.put_export(Some(Panel { table, choice, dir: dir.into(), project: project.into(), pdf, ..Panel::default() }));
    }
    pub fn close_export(&mut self) { self.put_export(None) }
    /// what it says, changed so (nothing, when it isn't open)
    pub fn export_choose(&mut self, f: impl FnOnce(&mut Choice)) {
        let Some(mut p) = self.export.clone() else { return };
        f(&mut p.choice);
        self.put_export(Some(p));
    }

    /// a key while it's open: Up and Down scroll it; Enter is Export..., Esc closes it
    pub fn export_key(&mut self, c: i64) -> Act {
        let Some(mut p) = self.export.clone() else { return Act::None };
        match c {
            27 => { self.close_export(); return Act::Closed }
            13 => return Act::Go,
            KEY_UP | KEY_DOWN => p.table.first += if c == KEY_UP { -1 } else { 1 },
            _ => {}
        }
        self.put_export(Some(p));
        Act::None
    }

    /// the mouse while it's open (wheel: gfx's, 120 a notch): a press on a button of the banner drawn over it is
    /// the banner's (held until let go); the wheel scrolls it; a press on Cancel closes it, on Export... is
    /// export_go's, on a cell export_cell's
    pub fn export_mouse(&mut self, x: f64, y: f64, left: bool, wheel: f64) -> Act {
        let Some(mut p) = self.export.clone() else { return Act::None };
        let pressed = left && !p.banner_left;
        p.banner_left = left;
        if p.banner_held {
            if !left { p.banner_held = false }
            self.put_export(Some(p));
            return Act::None;
        }
        if pressed {
            if let Some(id) = self.banner.iter().find(|(_, b)| b.inside(x, y)).map(|b| b.0.clone()) {
                p.banner_held = true;
                self.put_export(Some(p));
                return Act::Banner(id);
            }
        }
        if wheel != 0.0 { p.table.first -= wheel.signum() as i64 * ((wheel.abs() / 120.0 + 0.5).floor() as i64).max(1) }
        let mut act = Act::None;
        if left && !p.table.down {
            p.table.down = true;
            if p.cancel.as_ref().is_some_and(|c| c.inside(x, y)) { self.close_export(); return Act::Closed }
            if p.table.done.as_ref().is_some_and(|d| d.inside(x, y)) { act = Act::Go }
            else if let Some(c) = p.table.cells.iter().find(|c| c.inside(x, y)) { act = Act::Cell(c.row, c.col.clone()) }
        } else if !left {
            p.table.down = false;
        }
        self.put_export(Some(p));
        act
    }

    /// the panel drawn (spec: setup.rs's dialog, without its first row): its first row and how many show, its
    /// cells, Export... and Cancel kept; setup.rs's answer
    pub fn draw_export(&mut self, spec: &Value, fonts: &dyn Fonts) -> Result<Value, String> {
        let mut p = self.export.clone().ok_or("export: the panel isn't open")?;
        let mut spec = spec.clone();
        spec["first"] = json!(p.table.first);
        let r = crate::setup::dialog(&spec, fonts);
        let n = |k: &str| r.get(k).and_then(Value::as_f64).unwrap_or(0.0) as i64;
        p.table.first = n("first");
        p.table.visible = n("visible");
        p.table.cells = r["cells"].as_array().map_or(vec![], |a| a.iter().filter_map(Cell::of).collect());
        p.table.done = r.get("done").and_then(Cell::of);
        p.cancel = r.get("cancel").and_then(Cell::of);
        self.put_export(Some(p));
        Ok(r)
    }
}

/// what a cell picks: a format, a subset (Subset::of's word), a part chosen or not
#[derive(Clone, Debug, PartialEq)]
enum Pick { Fmt(&'static str), What(&'static str), Part(String) }

/// one row: its cells (setup.rs's), and what a press on each picks
type Row = (Value, Vec<Option<Pick>>);

fn label(t: &str) -> Value { json!({ "text": t, "ink": "name" }) }

/// the panel's rows (part: the name of the part shown; parts: every part's name)
fn rows(c: &Choice, pdf: bool, part: Option<&str>, parts: &[String]) -> Vec<Row> {
    let mut out = Vec::new();
    let fmt = c.fmt_for(pdf);
    let mut cells = vec![label("Format")];
    let mut picks = vec![None];
    for (id, name) in FORMATS {
        let can = pdf || !matches!(id, "pdf" | "png");
        cells.push(json!({ "text": name, "radio": fmt == id, "enabled": can, "ink": if can { "" } else { "off" } }));
        picks.push(can.then_some(Pick::Fmt(id)));
    }
    out.push((json!({ "cells": cells }), picks));

    let what = match c.subset(part.is_some()) { Subset::Shown => "shown", Subset::Score => "score", Subset::Parts => "parts", Subset::Chosen(_) => "chosen", Subset::All => "all" };
    let mut choices: Vec<(&'static str, String)> = vec![];
    if let Some(p) = part { choices.push(("shown", format!("This part ({p})"))) }
    choices.extend([("score", "Full score".to_string()), ("parts", "Every part".into()), ("chosen", "Parts chosen".into()), ("all", "Score and parts".into())]);
    // (five choices with a part shown: a row; four, the last column empty)
    let mut cells = vec![label("Export")];
    let mut picks = vec![None];
    for (id, name) in choices {
        cells.push(json!({ "text": name, "radio": what == id, "enabled": true }));
        picks.push(Some(Pick::What(id)));
    }
    out.push((json!({ "cells": cells }), picks));

    if what == "chosen" {
        out.push((json!({ "title": "Parts" }), vec![]));
        if parts.is_empty() { out.push((json!({ "cells": [{}, { "text": "No instruments in the score.", "ink": "off" }] }), vec![])) }
        for row in parts.chunks(COLS.len() - 1) {
            let mut cells = vec![json!({})];
            let mut picks = vec![None];
            for name in row {
                cells.push(json!({ "text": name, "check": c.chosen.contains(name), "enabled": true, "ink": "name" }));
                picks.push(Some(Pick::Part(name.clone())));
            }
            out.push((json!({ "cells": cells }), picks));
        }
    }
    out
}

/// what the panel says under its rows
fn hint(c: &Choice, pdf: bool, part: bool, name: &str) -> String {
    let s = c.subset(part);
    if matches!(s, Subset::Chosen(ref l) if l.is_empty()) { return "Check the parts to export.".into() }
    if s.per_part() { return format!("Each part's name is added to the file's: {name} - Flute.{}", c.fmt_for(pdf)) }
    if !pdf { return "PDF and PNG need the macOS extension.".into() }
    "Export... asks where the file goes.".into()
}

impl Edits<'_> {
    /// every part's name and the part shown's (none: the score is)
    fn panel_parts(&mut self) -> (Vec<String>, Option<String>) {
        let h = self.desk.act().h;
        let all = parts::all(h, &crate::export::in_a_file).map(|l| l.into_iter().map(|e| e.0).collect()).unwrap_or_default();
        (all, parts::name(h))
    }

    /// its spec for setup.rs's dialog (scale: the window's)
    fn panel_table(&mut self) -> Result<Value, String> {
        let p = self.desk.act().ed.export.clone().ok_or("export: the panel isn't open")?;
        let (all, part) = self.panel_parts();
        let rows: Vec<Value> = rows(&p.choice, p.pdf, part.as_deref(), &all).into_iter().map(|r| r.0).collect();
        let name = crate::export::name_for(None, &p.project);
        let cols: Vec<Value> = COLS.iter().map(|&(id, w)| json!([id, "", w])).collect();
        Ok(json!({ "title": "Export", "cols": cols, "rows": rows, "dim": 0.45, "margin": 12, "row_h": 28, "head_h": 52, "foot_h": 52,
                   "hint": hint(&p.choice, p.pdf, part.is_some(), &name), "done": "Export...", "cancel": "Cancel" }))
    }

    /// these acts by their names (None: another's):
    /// - export_cell (row, from 1; col): what it picks, picked (a part: checked or not)
    /// - export_go (fmt, subset, only: set first, as the panel would): the file asked for, the panel closed (the
    ///   parts chosen and none checked: it says so, and stays)
    pub(crate) fn panel_act(&mut self, act: &str, op: &Value) -> Option<Result<bool, String>> {
        match act {
            "export_cell" => {
                let p = self.desk.act().ed.export.clone()?;
                let (all, part) = self.panel_parts();
                let (row, col) = (int(op, "row").and_then(|r| usize::try_from(r - 1).ok()), text(op, "col").unwrap_or(""));
                let k = COLS.iter().position(|c| c.0 == col);
                let list = rows(&p.choice, p.pdf, part.as_deref(), &all);
                let Some(pick) = row.and_then(|r| list.into_iter().nth(r)).and_then(|r| r.1.into_iter().nth(k?).flatten()) else { return Some(Ok(false)) };
                self.desk.act().ed.export_choose(|c| match pick {
                    Pick::Fmt(f) => c.fmt = f.into(),
                    Pick::What(w) => c.what = w.into(),
                    Pick::Part(name) => match c.chosen.iter().position(|n| *n == name) {
                        Some(i) => { c.chosen.remove(i); }
                        None => {
                            c.chosen.push(name);
                            c.chosen.sort_by_key(|n| all.iter().position(|a| a == n));   // (in the score's order)
                        }
                    },
                });
            }
            "export_go" => {
                if self.desk.act().ed.export.is_none() { return Some(Err("export: the panel isn't open".into())) }
                self.desk.act().ed.export_choose(|c| {
                    if let Some(f) = text(op, "fmt") { c.fmt = f.into() }
                    if op.get("subset").is_some() {
                        let s = Subset::of(op);
                        c.what = s.facts()["subset"].as_str().unwrap_or("shown").into();
                        if let Subset::Chosen(l) = s { c.chosen = l }
                    }
                });
                let p = self.desk.act().ed.export.clone()?;
                let part = parts::name(self.desk.act().h).is_some();
                let subset = p.choice.subset(part);
                if matches!(subset, Subset::Chosen(ref l) if l.is_empty()) {
                    self.desk.act().ed.say("Check the parts to export first.");
                    return Some(Ok(false))
                }
                self.desk.act().ed.close_export();
                self.export_ask(&subset, p.choice.fmt_for(p.pdf), p.pdf, &p.dir, &p.project);
            }
            _ => return None,
        }
        Some(Ok(false))
    }
}

/// the panel to draw (op: above.rs's: view the window, mx, my the mouse): ("export", setup.rs's dialog)
pub fn tables(desk: &mut dyn Desk, op: &Value) -> Result<Vec<(&'static str, Value)>, String> {
    let mut d = Edits::new(desk);
    let n = |k: &str| op["view"].get(k).and_then(Value::as_f64).ok_or_else(|| format!("export: the view has no {k}"));
    let (scale, x, y) = (n("ui")?, n("gutter")?, n("toolbar")?);
    let mut t = d.panel_table()?;
    t["scale"] = json!(scale);
    t["area"] = json!({ "x": x, "y": y, "w": n("w")? - x, "h": n("h")? - y });
    t["mouse"] = json!({ "x": op["mx"], "y": op["my"] });
    Ok(vec![("export", t)])
}

/// a key while the panel is open (c: gfx's): Enter is Export... (the act export_go, its answer), Esc closes it
pub fn key(desk: &mut dyn Desk, c: i64) -> Result<Value, String> {
    match desk.act().ed.export_key(c) {
        Act::Go => crate::asks::act(desk, &json!({ "act": "export_go" })).map(|mut r| { r["did"] = json!("export_go"); r }),
        _ => Ok(json!({})),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::MockFonts;

    fn texts(r: &Value) -> Vec<String> { r["draw"].as_array().unwrap().iter().filter(|o| o[0] == "text").filter_map(|o| o[3].as_str().map(String::from)).collect() }
    fn picks(c: &Choice, pdf: bool, part: Option<&str>, parts: &[&str]) -> Vec<Vec<Option<Pick>>> {
        rows(c, pdf, part, &parts.iter().map(|s| s.to_string()).collect::<Vec<_>>()).into_iter().map(|r| r.1).collect()
    }

    #[test]
    fn what_a_choice_writes() {
        let c = |what: &str| Choice { what: what.into(), chosen: vec!["Oboe".into()], ..Choice::default() };
        assert_eq!([c("shown").subset(true), c("shown").subset(false)], [Subset::Shown, Subset::Score], "no part shown: the full score");
        assert_eq!([c("parts").subset(false), c("chosen").subset(false), c("all").subset(true)], [Subset::Parts, Subset::Chosen(vec!["Oboe".into()]), Subset::All]);
        assert_eq!((c("score").fmt_for(false), c("score").fmt_for(true)), ("svg", "pdf"), "PDF only with the extension");
    }

    #[test]
    fn its_rows() {
        let c = Choice::default();
        let p = picks(&c, false, None, &["Flute", "Oboe"]);
        assert_eq!(p.len(), 2, "no parts listed unless they're to be chosen");
        assert_eq!(p[0], vec![None, Some(Pick::Fmt("svg")), None, None, Some(Pick::Fmt("musicxml"))], "PDF and PNG greyed");
        assert_eq!(p[1][1], Some(Pick::What("score")), "no part shown: no choice of it");
        let p = picks(&c, true, Some("Oboe"), &[]);
        assert_eq!((p[0][2].clone(), p[1][1].clone(), p[1].len()), (Some(Pick::Fmt("pdf")), Some(Pick::What("shown")), 6));
        let names: Vec<String> = (1..=7).map(|k| format!("P{k}")).collect();
        let chosen = Choice { what: "chosen".into(), chosen: vec!["P2".into()], ..c };
        let r = rows(&chosen, true, None, &names);
        assert_eq!(r.len(), 2 + 1 + 2, "a title, then five parts a row");
        assert_eq!((r[3].0["cells"][2]["check"].clone(), r[3].0["cells"][1]["check"].clone()), (json!(true), json!(false)));
        assert_eq!(r[4].1[2], Some(Pick::Part("P7".into())));
        assert_eq!(hint(&chosen, true, false, "Trio"), "Each part's name is added to the file's: Trio - Flute.pdf");
        assert_eq!(hint(&Choice { chosen: vec![], ..chosen }, true, false, "Trio"), "Check the parts to export.");
    }

    #[test]
    fn opened_pressed_and_closed() {
        let mut e = Editor::default();
        e.open_export(true, Some("parts"), "/x", "/x/Trio.rpp", false);
        assert_eq!((e.export.as_ref().unwrap().choice.what.as_str(), e.export.as_ref().unwrap().choice.fmt.as_str()), ("parts", "svg"));
        let spec = |c: &Choice| {
            let cols: Vec<Value> = COLS.iter().map(|&(id, w)| json!([id, "", w])).collect();
            let rows: Vec<Value> = rows(c, false, None, &["Flute".into()]).into_iter().map(|r| r.0).collect();
            json!({ "scale": 1, "area": { "x": 0, "y": 30, "w": 1000, "h": 500 }, "title": "Export", "cols": cols, "rows": rows,
                    "done": "Export...", "cancel": "Cancel", "hint": "h" })
        };
        let r = e.draw_export(&spec(&e.export.as_ref().unwrap().choice.clone()), &MockFonts).unwrap();
        assert!(texts(&r).iter().any(|t| t == "Export...") && texts(&r).iter().any(|t| t == "Cancel"));
        let p = e.export.clone().unwrap();
        let (go, cancel) = (p.table.done.clone().unwrap(), p.cancel.clone().unwrap());
        assert!(cancel.x + cancel.w <= go.x, "Cancel before Export...");
        let cell = p.table.cells.iter().find(|c| c.row == 1 && c.col == "d").unwrap().clone();
        assert_eq!(e.export_mouse(cell.x + 1.0, cell.y + 1.0, true, 0.0), Act::None, "the press that opened it: held");
        e.export_mouse(0.0, 0.0, false, 0.0);
        assert_eq!(e.export_mouse(cell.x + 1.0, cell.y + 1.0, true, 0.0), Act::Cell(1, "d".into()));
        e.export_mouse(0.0, 0.0, false, 0.0);
        assert_eq!(e.export_mouse(go.x + 1.0, go.y + 1.0, true, 0.0), Act::Go);
        e.export_mouse(0.0, 0.0, false, 0.0);
        e.export_choose(|c| c.fmt = "musicxml".into());
        assert_eq!(e.export_mouse(cancel.x + 1.0, cancel.y + 1.0, true, 0.0), Act::Closed);
        assert!(e.export.is_none());
        e.open_export(false, None, "/x", "", true);
        assert_eq!(e.export.as_ref().unwrap().choice, Choice { fmt: "musicxml".into(), what: "parts".into(), chosen: vec![] }, "as it was last");
        assert_eq!((e.export_key(13), e.export_key(27)), (Act::Go, Act::Closed));
        assert!(e.export.is_none() && e.draw_export(&json!({}), &MockFonts).is_err());
    }
}
