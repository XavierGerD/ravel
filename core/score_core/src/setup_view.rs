//! Instrument Setup and its MIDI Setup (the two table dialogs drawn over the score: setup.rs), their
//! view held by the editor's state the core owns
//! (was Score Editor.lua's PV.setup). The core keeps whether Instrument Setup is open, each
//! table's first row shown, how many show, where its cells and Done were drawn, the button's press,
//! the instrument MIDI Setup is open for; it decides the wheel, the keys (Up, Down, Page Up, Page
//! Down; Esc and Enter close) and a press (Done closes; a cell is an act's: its row and column; a
//! banner's button over it, the banner's). What the rows say and what a cell does: setup_acts.rs.

use std::rc::Rc;

use serde_json::{json, Value};

use crate::editor::Editor;
use crate::link::Rendering;
use crate::profiles::Profile;
use crate::render::Fonts;

/// a box drawn: where (x, y, w, h), and for a cell its row (1-based, of the rows drawn) and column
#[derive(Clone, Debug, PartialEq)]
pub struct Cell { pub x: f64, pub y: f64, pub w: f64, pub h: f64, pub row: usize, pub col: String }

impl Cell {
    pub fn inside(&self, x: f64, y: f64) -> bool { x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h }
    fn value(&self) -> Value { json!({ "x": self.x, "y": self.y, "w": self.w, "h": self.h, "row": self.row, "col": self.col }) }
    pub fn of(v: &Value) -> Option<Cell> {
        let n = |k: &str| v.get(k).and_then(Value::as_f64);
        Some(Cell { x: n("x")?, y: n("y")?, w: n("w")?, h: n("h")?, row: n("row").unwrap_or(0.0) as usize,
                    col: v.get("col").and_then(Value::as_str).unwrap_or("").into() })
    }
}

/// one table's view: its first row shown (0-based), how many show, the left button as last seen,
/// its cells and Done as drawn
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table { pub first: i64, pub visible: i64, pub down: bool, pub cells: Vec<Cell>, pub done: Option<Cell> }

impl Table {
    fn new(down: bool) -> Table { Table { down, ..Table::default() } }
    fn value(&self) -> Value {
        let mut v = json!({ "first": self.first, "visible": self.visible, "cells": self.cells.iter().map(Cell::value).collect::<Vec<_>>() });
        if let Some(d) = &self.done { v["done"] = d.value() }
        v
    }
}

/// MIDI Setup open: its table, its instrument (the track's GUID: its profile is the one shown), what
/// it warns of for the profile (kept until the profile changes: setup_acts.rs)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Midi { pub table: Table, pub track: String, pub warned: Option<Rc<Warned>> }
#[derive(Debug, PartialEq)]
pub struct Warned { pub profile: Profile, pub said: Value }

/// what Instrument Setup found as it opened, so that what's changed in it reaches the MIDI only once it closes
/// (setup_acts.rs's closed): each track's profile (its GUID, the profile's name) and how that renders its markings,
/// the user's profile files (their folder, each file's name and bytes)
#[derive(Clone, Debug, PartialEq)]
pub struct Base { pub tracks: Vec<(String, Option<String>, Rendering)>, pub dir: String, pub files: Vec<(String, Vec<u8>)> }

/// Instrument Setup open: its table, MIDI Setup over it, the Drum map over that (its instrument MIDI Setup's), a
/// press on a banner's button over them (held: nothing under it sees it), what it found as it opened
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Setup { pub table: Table, pub midi: Option<Midi>, pub drums: Option<Table>, pub banner_left: bool, pub banner_held: bool,
                   pub base: Option<Rc<Base>> }

/// what a key or the mouse did, or asks for (a cell: the act setup_cell; a banner's button)
#[derive(Clone, Debug, PartialEq)]
pub enum Act { None, Closed(&'static str), Cell(&'static str, usize, String), Banner(String) }

impl Act {
    fn value(&self) -> Value {
        match self {
            Act::None => json!({}),
            Act::Closed(w) => json!({ "act": "closed", "which": w }),
            Act::Cell(w, row, col) => json!({ "act": "cell", "which": w, "row": row, "col": col }),
            Act::Banner(id) => json!({ "act": "banner", "id": id }),
        }
    }
}

const KEY_UP: i64 = 30064;
const KEY_DOWN: i64 = 1685026670;
const KEY_PGUP: i64 = 1885828464;
const KEY_PGDN: i64 = 1885824110;

impl Setup {
    fn value(&self) -> Value {
        let mut v = self.table.value();
        if let Some(m) = &self.midi { v["midi"] = m.table.value() }
        if let Some(d) = &self.drums { v["drums"] = d.value() }
        v
    }
    fn top(&mut self) -> (&'static str, &mut Table) {
        match (&mut self.drums, &mut self.midi) {
            (Some(d), _) => ("drums", d),
            (None, Some(m)) => ("midi", &mut m.table),
            (None, None) => ("setup", &mut self.table),
        }
    }
    /// the table on top closed (which: drums, midi; Instrument Setup's closes it all: false)
    fn close_top(&mut self, which: &str) -> bool {
        match which { "drums" => self.drums = None, "midi" => { self.midi = None; self.drums = None } _ => return false }
        true
    }
}

impl Editor {
    fn put_setup(&mut self, s: Option<Setup>) {
        if self.setup != s { self.setup = s; self.version += 1 }
    }

    /// Instrument Setup opened (left: the button down as it opens, the press that opened it)
    pub fn open_setup(&mut self, left: bool) { self.put_setup(Some(Setup { table: Table::new(left), ..Setup::default() })) }
    pub fn close_setup(&mut self) { self.put_setup(None) }
    /// ...open again as it was (closed, it asks first: setup_acts.rs's closed)
    pub fn reopen_setup(&mut self, s: Setup) { self.put_setup(Some(s)) }
    /// what it found as it opened, kept
    pub fn setup_base(&mut self, b: Base) { self.with_setup(|s| s.base = Some(Rc::new(b))) }
    /// what's kept of it changed so (nothing, when it isn't open)
    fn with_setup(&mut self, f: impl FnOnce(&mut Setup)) {
        let Some(mut s) = self.setup.clone() else { return };
        f(&mut s);
        self.put_setup(Some(s));
    }
    /// MIDI Setup opened over it for an instrument (its track's GUID), the press that opened it held
    pub fn open_midi_setup(&mut self, track: String) { self.with_setup(|s| { s.midi = Some(Midi { table: Table::new(true), track, warned: None }); s.drums = None }) }
    /// ...closed (its instrument gone)
    pub fn close_midi_setup(&mut self) { self.with_setup(|s| { s.midi = None; s.drums = None }) }
    /// the Drum map opened over MIDI Setup, for its instrument, the press that opened it held
    pub fn open_drum_map(&mut self) { self.with_setup(|s| if s.midi.is_some() { s.drums = Some(Table::new(true)) }) }
    /// ...shown from its first row
    pub fn midi_setup_top(&mut self) { self.with_setup(|s| if let Some(m) = &mut s.midi { m.table.first = 0 }) }
    /// ...what it warns of, kept
    pub fn midi_setup_warned(&mut self, w: Rc<Warned>) { self.with_setup(|s| if let Some(m) = &mut s.midi { m.warned = Some(w) }) }

    /// a key while it's open: Up, Down, Page Up, Page Down scroll the table on top; Esc and Enter
    /// close it (MIDI Setup: back to Instrument Setup)
    pub fn setup_key(&mut self, c: i64) -> Act {
        let Some(mut s) = self.setup.clone() else { return Act::None };
        let (which, t) = s.top();
        let act = match c {
            27 | 13 => {
                if !s.close_top(which) { self.close_setup(); return Act::Closed("setup") }
                Act::Closed(which)
            }
            KEY_UP | KEY_DOWN => { t.first += if c == KEY_UP { -1 } else { 1 }; Act::None }
            KEY_PGUP | KEY_PGDN => { t.first += if c == KEY_PGUP { -1 } else { 1 } * t.visible.max(1); Act::None }
            _ => Act::None,
        };
        self.put_setup(Some(s));
        act
    }

    /// the mouse while it's open (wheel: gfx's, 120 a notch): a press on a button of the banner drawn
    /// over it (above.rs) is the banner's (held until let go);
    /// the wheel scrolls the table on top; a press on Done closes it, on a cell is setup_cell's
    pub fn setup_mouse(&mut self, x: f64, y: f64, left: bool, wheel: f64) -> Act {
        let Some(mut s) = self.setup.clone() else { return Act::None };
        let pressed = left && !s.banner_left;
        s.banner_left = left;
        if s.banner_held {
            if !left { s.banner_held = false }
            self.put_setup(Some(s));
            return Act::None;
        }
        if pressed {
            if let Some(id) = self.banner.iter().find(|(_, b)| b.inside(x, y)).map(|b| b.0.clone()) {
                s.banner_held = true;
                self.put_setup(Some(s));
                return Act::Banner(id);
            }
        }
        let (which, t) = s.top();
        if wheel != 0.0 {
            t.first -= wheel.signum() as i64 * ((wheel.abs() / 120.0 + 0.5).floor() as i64).max(1);
        }
        let mut act = Act::None;
        if left && !t.down {
            t.down = true;
            if t.done.as_ref().map_or(false, |d| d.inside(x, y)) {
                act = Act::Closed(which);
                if !s.close_top(which) { self.close_setup(); return act }
            } else if let Some(c) = t.cells.iter().find(|c| c.inside(x, y)) {
                act = Act::Cell(which, c.row, c.col.clone());
            }
        } else if !left {
            t.down = false;
        }
        self.put_setup(Some(s));
        act
    }

    /// a table drawn (which: setup or midi; spec: setup.rs's dialog, without its first row): its
    /// first row and how many show, its cells (MIDI Setup's profile button first, column
    /// "profile") and Done kept; setup.rs's answer
    pub fn draw_setup(&mut self, which: &str, spec: &Value, fonts: &dyn Fonts) -> Result<Value, String> {
        let mut s = self.setup.clone().ok_or("setup: not open")?;
        let t = match which {
            "midi" => &mut s.midi.as_mut().ok_or("setup: MIDI Setup not open")?.table,
            "drums" => s.drums.as_mut().ok_or("setup: the Drum map not open")?,
            _ => &mut s.table,
        };
        let mut spec = spec.clone();
        spec["first"] = json!(t.first);
        let r = crate::setup::dialog(&spec, fonts);
        let n = |k: &str| r.get(k).and_then(Value::as_f64).unwrap_or(0.0) as i64;
        t.first = n("first");
        t.visible = n("visible");
        t.cells = r["cells"].as_array().map_or(vec![], |a| a.iter().filter_map(Cell::of).collect());
        if let Some(b) = r.get("button").and_then(Cell::of) { t.cells.insert(0, Cell { col: "profile".into(), ..b }) }
        t.done = r.get("done").and_then(Cell::of);
        self.put_setup(Some(s));
        Ok(r)
    }

    /// as the script reads it: { first, visible, cells, done, midi = { ... }, drums = { ... } }
    pub fn setup_value(&self) -> Option<Value> { self.setup.as_ref().map(Setup::value) }

    /// a call (ScoreCore_EditorSetup): op "open" (left), "close", "key" (c), "mouse" (x, y, left,
    /// wheel). The answer: { act = closed
    /// (which) / cell (which, row, col) / banner (id) }
    pub fn setup_call(&mut self, op: &Value) -> Result<Value, String> {
        let num = |k: &str| op.get(k).and_then(Value::as_f64).filter(|x| x.is_finite());
        let flag = |k: &str| op.get(k).and_then(Value::as_bool).unwrap_or(false);
        let act = match op.get("op").and_then(Value::as_str).unwrap_or("") {
            "open" => { self.open_setup(flag("left")); Act::None }
            "close" => { self.close_setup(); Act::None }
            "key" => self.setup_key(num("c").ok_or("setup: no key")? as i64),
            "mouse" => {
                self.setup_mouse(num("x").ok_or("setup: no x")?, num("y").ok_or("setup: no y")?, flag("left"), num("wheel").unwrap_or(0.0))
            }
            other => return Err(format!("setup: no op {other:?}")),
        };
        Ok(act.value())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::MockFonts;

    fn spec(n: usize) -> Value {
        let rows: Vec<Value> = (0..n).map(|i| json!({ "cells": [{ "check": true, "enabled": true }, { "text": format!("Track {i}"), "enabled": true }] })).collect();
        json!({ "scale": 1.0, "area": { "x": 0, "y": 0, "w": 900, "h": 500 }, "title": "Instrument Setup", "cols": [["shown", "Shown", 56], ["name", "Instrument", 180]],
                "rows": rows, "margin": 12, "row_h": 26, "head_h": 64, "foot_h": 48 })
    }

    #[test]
    fn scrolled_pressed_and_closed() {
        let mut e = Editor::default();
        e.open_setup(true);
        e.draw_setup("setup", &spec(40), &MockFonts).unwrap();
        let t = e.setup.as_ref().unwrap().table.clone();
        assert!(t.visible > 0 && t.visible < 40 && t.first == 0 && t.done.is_some());
        let c = t.cells.iter().find(|c| c.row == 2 && c.col == "name").unwrap().clone();
        assert_eq!(e.setup_mouse(c.x + 1.0, c.y + 1.0, true, 0.0), Act::None, "the press that opened it: held");
        e.setup_mouse(0.0, 0.0, false, 0.0);
        assert_eq!(e.setup_mouse(c.x + 1.0, c.y + 1.0, true, 0.0), Act::Cell("setup", 2, "name".into()));
        e.setup_mouse(0.0, 0.0, false, -240.0);
        assert_eq!(e.setup.as_ref().unwrap().table.first, 2, "the wheel down two notches");
        e.setup_key(KEY_PGDN);
        assert_eq!(e.setup.as_ref().unwrap().table.first, 2 + t.visible);
        e.draw_setup("setup", &spec(40), &MockFonts).unwrap();
        assert!(e.setup.as_ref().unwrap().table.first <= 40 - t.visible, "kept within the rows when drawn");
        e.open_midi_setup("{A}".into());
        assert_eq!(e.setup_key(KEY_DOWN), Act::None);
        assert_eq!(e.setup.as_ref().unwrap().midi.as_ref().map(|m| (m.table.first, m.table.down)), Some((1, true)), "the press that opened it: held");
        e.midi_setup_top();
        assert_eq!(e.setup.as_ref().unwrap().midi.as_ref().map(|m| (m.table.first, m.track.as_str())), Some((0, "{A}")));
        e.open_drum_map();
        assert_eq!(e.setup_key(KEY_DOWN), Act::None);
        assert_eq!(e.setup.as_ref().unwrap().drums.as_ref().map(|d| d.first), Some(1), "the Drum map on top: it scrolls");
        assert_eq!(e.setup_key(27), Act::Closed("drums"));
        assert!(e.setup.as_ref().unwrap().drums.is_none() && e.setup.as_ref().unwrap().midi.is_some(), "back to MIDI Setup");
        e.open_drum_map();
        assert_eq!(e.setup_key(27), Act::Closed("drums"));
        assert_eq!(e.setup_key(27), Act::Closed("midi"));
        assert!(e.setup.is_some() && e.setup.as_ref().unwrap().midi.is_none(), "back to Instrument Setup");
        let done = e.setup.as_ref().unwrap().table.done.clone().unwrap();
        assert_eq!(e.setup_mouse(done.x + 1.0, done.y + 1.0, true, 0.0), Act::Closed("setup"));
        assert_eq!(e.setup, None);
    }

    #[test]
    fn a_banner_over_it() {
        let mut e = Editor::default();
        e.open_setup(false);
        let ok = ("said_ok".to_string(), Cell { x: 10.0, y: 10.0, w: 30.0, h: 20.0, row: 0, col: String::new() });
        e.banner = vec![ok];
        assert_eq!(e.setup_mouse(15.0, 15.0, true, 0.0), Act::Banner("said_ok".into()));
        assert_eq!(e.setup_mouse(15.0, 15.0, true, 0.0), Act::None, "held");
        e.setup_mouse(15.0, 15.0, false, 0.0);
        assert!(!e.setup.as_ref().unwrap().banner_held);
        let call = e.setup_call(&json!({ "op": "key", "c": 13 })).unwrap();
        assert_eq!(call, json!({ "act": "closed", "which": "setup" }));
        assert!(e.draw_setup("setup", &json!({}), &MockFonts).is_err(), "not open");
    }
}
