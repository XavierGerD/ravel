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
const FORMATS: [(&str, &str); 5] = [("svg", "SVG"), ("pdf", "PDF"), ("png", "PNG"), ("musicxml", "MusicXML"), ("video", "Video")];

/// what the panel says: the format, what's written (Subset::of's word: shown, score, parts, chosen, all), the
/// parts chosen (by name, as parts::all gives them; kept when another subset is picked); for a video, what it
/// follows (video.rs's Follow: "page" or "system") and whether the cursor shows
#[derive(Clone, Debug, PartialEq)]
pub struct Choice { pub fmt: String, pub what: String, pub chosen: Vec<String>, pub follow: String, pub cursor: bool }

impl Default for Choice {
    fn default() -> Self { Choice { fmt: "pdf".into(), what: "shown".into(), chosen: vec![], follow: "page".into(), cursor: true } }
}

/// a video being exported, as its modal shows it: its title, what it's doing, how far the video it's on is (0 to 1;
/// none: not begun), the left button as last seen (a press on Cancel: when it goes down)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Progress { pub title: String, pub text: String, pub done: Option<f64>, pub left: bool }

/// what can be written besides SVG and MusicXML: PDF (macOS's extension and app), PNG (those, and Linux's), a
/// video (the extension in REAPER, on macOS or Windows, whose render gives its sound)
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Can { pub pdf: bool, pub png: bool, pub video: bool }

impl Can {
    /// as an act's facts say it: pdf (PDF and PNG, as macOS's write them), png (PNG alone, as Linux's), video
    pub fn of(op: &Value) -> Can {
        let on = |k: &str| op.get(k).is_some_and(|v| v == true);
        Can { pdf: on("pdf"), png: on("pdf") || on("png"), video: on("video") }
    }
    fn fmt(&self, id: &str) -> bool {
        match id { "pdf" => self.pdf, "png" => self.png, "video" => self.video, _ => true }
    }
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
    /// its format, one that can be written (else SVG)
    pub fn fmt_for(&self, can: Can) -> &str { if can.fmt(&self.fmt) { &self.fmt } else { "svg" } }
    /// a video's: what it follows, and whether the cursor shows
    pub fn follow(&self) -> crate::video::Follow { if self.follow == "system" { crate::video::Follow::System } else { crate::video::Follow::Page } }
}

/// the panel open: its table as drawn (and the left button as last seen), Cancel as drawn, what it says, what the
/// menu item told (where the project's files are, its file, what can be written), a press on a banner's button
/// over it (held: nothing under it sees it)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Panel { pub table: Table, pub cancel: Option<Cell>, pub choice: Choice, pub dir: String, pub project: String, pub can: Can,
                   pub banner_left: bool, pub banner_held: bool }

impl Panel {
    /// as the script reads it: { fmt, what, chosen, follow, cursor, cells, done, cancel }
    pub fn value(&self) -> Value {
        let cell = |c: &Cell| json!({ "x": c.x, "y": c.y, "w": c.w, "h": c.h, "row": c.row, "col": c.col });
        let mut v = json!({ "fmt": self.choice.fmt, "what": self.choice.what, "chosen": self.choice.chosen, "follow": self.choice.follow,
                            "cursor": self.choice.cursor,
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
    pub fn open_export(&mut self, left: bool, what: Option<&str>, dir: &str, project: &str, can: Can) {
        let mut choice = self.export_choice.clone();
        if let Some(w) = what { choice.what = w.into() }
        choice.fmt = choice.fmt_for(can).into();
        let table = Table { down: left, ..Table::default() };
        self.put_export(Some(Panel { table, choice, dir: dir.into(), project: project.into(), can, ..Panel::default() }));
    }
    pub fn close_export(&mut self) { self.put_export(None) }
    /// a video being exported: how far it is, as its modal shows it (none: it's done)
    pub fn video_progress(&mut self, p: Option<Progress>) {
        let left = self.video.as_ref().is_some_and(|v| v.left);
        let p = p.map(|p| Progress { left, ..p });
        if self.video != p { self.video = p; self.version += 1 }
    }
    /// ...its modal (at: above.rs's place: the window's scale, its size and the mouse), over everything: the window
    /// dimmed, in its middle what's being exported, how far, Cancel
    pub fn video_modal(&self, at: &Value, fonts: &dyn Fonts) -> Option<Value> {
        let p = self.video.as_ref()?;
        let n = |k: &str| at.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let mut box_at = at.clone();
        box_at["x"] = json!(0);
        box_at["y"] = json!(0);
        box_at["title"] = json!(p.title);
        box_at["text"] = json!(p.text);
        box_at["progress"] = json!(p.done.unwrap_or(0.0));
        box_at["buttons"] = json!([["video_cancel", "Cancel"]]);
        let mut r = crate::dialogs::popup(&box_at, fonts);
        let mut draw = vec![json!(["rect", 0, 0, n("w"), n("h"), "black", 0.45])];
        draw.extend(r["draw"].as_array().cloned().unwrap_or_default());
        r["draw"] = json!(draw);
        Some(r)
    }
    /// ...the mouse while it shows (nothing under it sees it): a press on Cancel cancels it (the act video_cancel)
    pub fn video_mouse(&mut self, x: f64, y: f64, left: bool) -> Act {
        let Some(p) = self.video.as_mut() else { return Act::None };
        let pressed = left && !p.left;
        p.left = left;
        match self.banner.iter().find(|(id, b)| id == "video_cancel" && b.inside(x, y)) {
            Some(_) if pressed => Act::Banner("video_cancel".into()),
            _ => Act::None,
        }
    }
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

/// what a cell picks: a format, a subset (Subset::of's word), a part chosen or not, what a video follows, its
/// cursor shown or not
#[derive(Clone, Debug, PartialEq)]
enum Pick { Fmt(&'static str), What(&'static str), Part(String), Follow(&'static str), Cursor }

/// one row: its cells (setup.rs's), and what a press on each picks
type Row = (Value, Vec<Option<Pick>>);

fn label(t: &str) -> Value { json!({ "text": t, "ink": "name" }) }

/// the panel's rows (part: the name of the part shown; parts: every part's name)
fn rows(c: &Choice, can: Can, part: Option<&str>, parts: &[String]) -> Vec<Row> {
    let mut out = Vec::new();
    let fmt = c.fmt_for(can);
    let mut cells = vec![label("Format")];
    let mut picks = vec![None];
    for (id, name) in FORMATS {
        let on = can.fmt(id);
        cells.push(json!({ "text": name, "radio": fmt == id, "enabled": on, "ink": if on { "" } else { "off" } }));
        picks.push(on.then_some(Pick::Fmt(id)));
    }
    out.push((json!({ "cells": cells }), picks));
    // (a video's: the page or the line it's on, filling the picture; the cursor over it)
    if fmt == "video" {
        let page = c.follow != "system";
        out.push((json!({ "cells": [label("Follow"), { "text": "Page", "radio": page, "enabled": true }, { "text": "System", "radio": !page, "enabled": true }] }),
                  vec![None, Some(Pick::Follow("page")), Some(Pick::Follow("system"))]));
        out.push((json!({ "cells": [label("Cursor"), { "text": "Show the cursor", "check": c.cursor, "enabled": true }] }), vec![None, Some(Pick::Cursor)]));
    }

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
fn hint(c: &Choice, can: Can, part: bool, name: &str) -> String {
    let s = c.subset(part);
    let fmt = c.fmt_for(can);
    if matches!(s, Subset::Chosen(ref l) if l.is_empty()) { return "Check the parts to export.".into() }
    if s.per_part() {
        let each = format!("Each part's name is added to the file's: {name} - Flute.{}", crate::export::ext(fmt));
        return if fmt == "video" { format!("{each}. Each part's video has its sound alone.") } else { each }
    }
    if fmt == "video" { return "A 4K video of the pages as the music plays, its sound rendered by REAPER.".into() }
    if !can.png { return "PDF needs macOS; PNG, macOS or Linux.".into() }
    if !can.pdf { return "PDF needs macOS.".into() }
    if !can.video { return "Video needs REAPER's extension, on macOS or Windows.".into() }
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
        let rows: Vec<Value> = rows(&p.choice, p.can, part.as_deref(), &all).into_iter().map(|r| r.0).collect();
        let name = crate::export::name_for(None, &p.project);
        let cols: Vec<Value> = COLS.iter().map(|&(id, w)| json!([id, "", w])).collect();
        Ok(json!({ "title": "Export", "cols": cols, "rows": rows, "dim": 0.45, "margin": 12, "row_h": 28, "head_h": 52, "foot_h": 52,
                   "hint": hint(&p.choice, p.can, part.is_some(), &name), "done": "Export...", "cancel": "Cancel" }))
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
                let list = rows(&p.choice, p.can, part.as_deref(), &all);
                let Some(pick) = row.and_then(|r| list.into_iter().nth(r)).and_then(|r| r.1.into_iter().nth(k?).flatten()) else { return Some(Ok(false)) };
                self.desk.act().ed.export_choose(|c| match pick {
                    Pick::Fmt(f) => c.fmt = f.into(),
                    Pick::What(w) => c.what = w.into(),
                    Pick::Follow(f) => c.follow = f.into(),
                    Pick::Cursor => c.cursor = !c.cursor,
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
                    if let Some(f) = text(op, "follow") { c.follow = f.into() }
                    if let Some(b) = op.get("cursor").and_then(Value::as_bool) { c.cursor = b }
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
                self.export_ask(&subset, p.choice.fmt_for(p.can), p.can, &p.dir, &p.project);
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
    const SVG: Can = Can { pdf: false, png: false, video: false };
    const PDF: Can = Can { pdf: true, png: true, video: false };
    const PNG: Can = Can { pdf: false, png: true, video: false };
    const ALL: Can = Can { pdf: true, png: true, video: true };
    fn picks(c: &Choice, can: Can, part: Option<&str>, parts: &[&str]) -> Vec<Vec<Option<Pick>>> {
        rows(c, can, part, &parts.iter().map(|s| s.to_string()).collect::<Vec<_>>()).into_iter().map(|r| r.1).collect()
    }

    #[test]
    fn what_a_choice_writes() {
        let c = |what: &str| Choice { what: what.into(), chosen: vec!["Oboe".into()], ..Choice::default() };
        assert_eq!([c("shown").subset(true), c("shown").subset(false)], [Subset::Shown, Subset::Score], "no part shown: the full score");
        assert_eq!([c("parts").subset(false), c("chosen").subset(false), c("all").subset(true)], [Subset::Parts, Subset::Chosen(vec!["Oboe".into()]), Subset::All]);
        assert_eq!((c("score").fmt_for(SVG), c("score").fmt_for(PDF)), ("svg", "pdf"), "PDF only with the extension");
        let video = Choice { fmt: "video".into(), ..Choice::default() };
        assert_eq!((video.fmt_for(PDF), video.fmt_for(ALL)), ("svg", "video"), "a video only in REAPER, with the extension");
        let png = Choice { fmt: "png".into(), ..Choice::default() };
        assert_eq!((c("score").fmt_for(PNG), png.fmt_for(PNG), png.fmt_for(SVG)), ("svg", "png", "svg"), "Linux's: PNG, not PDF");
    }

    #[test]
    fn what_a_host_can_write() {
        assert_eq!(Can::of(&json!({ "pdf": true, "video": true })), ALL, "macOS's: PDF, and PNG with it");
        assert_eq!(Can::of(&json!({ "png": true })), PNG, "Linux's: PNG alone");
        assert_eq!(Can::of(&json!({})), SVG);
        let (c, png) = (Choice::default(), Choice { fmt: "png".into(), ..Choice::default() });
        assert_eq!([hint(&c, SVG, false, "Trio"), hint(&png, PNG, false, "Trio")], ["PDF needs macOS; PNG, macOS or Linux.", "PDF needs macOS."]);
        assert_eq!(picks(&c, PNG, None, &[])[0], vec![None, Some(Pick::Fmt("svg")), None, Some(Pick::Fmt("png")), Some(Pick::Fmt("musicxml")), None], "PDF and Video greyed");
    }

    #[test]
    fn its_rows() {
        let c = Choice::default();
        let p = picks(&c, SVG, None, &["Flute", "Oboe"]);
        assert_eq!(p.len(), 2, "no parts listed unless they're to be chosen");
        assert_eq!(p[0], vec![None, Some(Pick::Fmt("svg")), None, None, Some(Pick::Fmt("musicxml")), None], "PDF, PNG and Video greyed");
        assert_eq!(p[1][1], Some(Pick::What("score")), "no part shown: no choice of it");
        let p = picks(&c, PDF, Some("Oboe"), &[]);
        assert_eq!((p[0][2].clone(), p[1][1].clone(), p[1].len()), (Some(Pick::Fmt("pdf")), Some(Pick::What("shown")), 6));
        let names: Vec<String> = (1..=7).map(|k| format!("P{k}")).collect();
        let chosen = Choice { what: "chosen".into(), chosen: vec!["P2".into()], ..c };
        let r = rows(&chosen, PDF, None, &names);
        assert_eq!(r.len(), 2 + 1 + 2, "a title, then five parts a row");
        assert_eq!((r[3].0["cells"][2]["check"].clone(), r[3].0["cells"][1]["check"].clone()), (json!(true), json!(false)));
        assert_eq!(r[4].1[2], Some(Pick::Part("P7".into())));
        assert_eq!(hint(&chosen, PDF, false, "Trio"), "Each part's name is added to the file's: Trio - Flute.pdf");
        assert_eq!(hint(&Choice { chosen: vec![], ..chosen.clone() }, PDF, false, "Trio"), "Check the parts to export.");
        // (a video: what it follows, its cursor)
        let video = Choice { fmt: "video".into(), what: "score".into(), follow: "system".into(), ..Choice::default() };
        let r = rows(&video, ALL, None, &names);
        assert_eq!(r.len(), 4, "Format, Follow, Cursor, Export");
        assert_eq!((r[1].1[2].clone(), r[1].0["cells"][2]["radio"].clone()), (Some(Pick::Follow("system")), json!(true)));
        assert_eq!((r[2].1[1].clone(), r[2].0["cells"][1]["check"].clone()), (Some(Pick::Cursor), json!(true)));
        assert_eq!(rows(&video, PDF, None, &names).len(), 2, "no video here: no rows of its own");
        assert_eq!(hint(&Choice { what: "parts".into(), ..video }, ALL, false, "Trio"),
                   "Each part's name is added to the file's: Trio - Flute.mp4. Each part's video has its sound alone.");
    }

    #[test]
    fn opened_pressed_and_closed() {
        let mut e = Editor::default();
        e.open_export(true, Some("parts"), "/x", "/x/Trio.rpp", SVG);
        assert_eq!((e.export.as_ref().unwrap().choice.what.as_str(), e.export.as_ref().unwrap().choice.fmt.as_str()), ("parts", "svg"));
        let spec = |c: &Choice| {
            let cols: Vec<Value> = COLS.iter().map(|&(id, w)| json!([id, "", w])).collect();
            let rows: Vec<Value> = rows(c, SVG, None, &["Flute".into()]).into_iter().map(|r| r.0).collect();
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
        e.open_export(false, None, "/x", "", PDF);
        assert_eq!(e.export.as_ref().unwrap().choice, Choice { fmt: "musicxml".into(), what: "parts".into(), ..Choice::default() }, "as it was last");
        assert_eq!((e.export_key(13), e.export_key(27)), (Act::Go, Act::Closed));
        assert!(e.export.is_none() && e.draw_export(&json!({}), &MockFonts).is_err());
    }
}
