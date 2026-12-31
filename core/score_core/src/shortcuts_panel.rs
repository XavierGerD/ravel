//! The Shortcuts panel (View tab: Settings..., then Shortcuts...): drawn over the score as the Export panel is
//! (setup.rs's dialog, the score dimmed behind it). In REAPER its first row is REAPER's shortcut to open and close
//! the editor (REAPER keeps it: a press on it asks REAPER's own dialog for it). Then every shortcut of the score
//! (shortcuts.rs's table) in its group, with what it does, when, and its keys now (bindings.rs's: the user's, else
//! the table's). A press on a key waits for the key to put in its place: any key, Esc and Enter too, since they can
//! be given; a press anywhere else stops waiting. Reset gives a row its own keys back, Reset all every row. Each
//! change is saved as the user's setting at once. Done, or Esc and Enter when it isn't waiting, close it (opened
//! from Settings: back to it).

use score_host::Host;
use serde_json::{json, Value};

use crate::bindings::{slots, Combo};
use crate::desk::{Desk, Edits};
use crate::editor::Editor;
use crate::render::Fonts;
use crate::setup_view::{Cell, Table};
use crate::shortcuts::{Shortcut, GROUPS, SHORTCUTS};

/// the columns: what a shortcut does, when, its keys (a slot a column), Reset
const COLS: [(&str, &str, i64); 7] = [("does", "Action", 330), ("when", "When", 170), ("k1", "Keys", 112), ("k2", "", 112),
                                      ("k3", "", 112), ("k4", "", 112), ("reset", "", 64)];
const KEY_COLS: [&str; 4] = ["k1", "k2", "k3", "k4"];

const KEY_UP: i64 = 30064;
const KEY_DOWN: i64 = 1685026670;
const KEY_PGUP: i64 = 1885828464;
const KEY_PGDN: i64 = 1885824110;

/// the panel open: its table as drawn (and the left button as last seen), Reset all as drawn, the slot waiting for
/// its key (a row's id, the slot's own key), what it said of the last change (warn: a key taken from another row),
/// a press on a banner's button over it (held: nothing under it sees it), whether it was opened from Settings (its
/// Done goes back there), REAPER's shortcut for the editor as last drawn (none: not in REAPER)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Panel { pub table: Table, pub reset_all: Option<Cell>, pub waiting: Option<(&'static str, &'static str)>,
                   pub said: Option<(String, bool)>, pub banner_left: bool, pub banner_held: bool, pub back: bool,
                   pub reaper: Option<Reaper> }

/// REAPER's shortcut to open and close the editor: its keys (none: not set), whether REAPER can be asked for its
/// dialog (the editor's action has its number, and REAPER the dialog)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reaper { pub key: Option<String>, pub can: bool }

impl Reaper {
    /// as what only the script knows has it (tab_menus.rs's given: app, cmd, dialog, shortcut); none in Ravel's own
    pub fn of(given: &Value) -> Option<Reaper> {
        let told = |k: &str| given.get(k).is_some_and(|v| v == true);
        if told("app") { return None }
        Some(Reaper { key: given.get("shortcut").and_then(Value::as_str).filter(|k| !k.is_empty()).map(str::to_owned),
                      can: told("cmd") && told("dialog") })
    }
}

impl Panel {
    /// as the script reads it: { cells, done, reset_all, ids (each row's shortcut, none a group's title), waiting
    /// ("id:slot") }
    pub fn value(&self) -> Value {
        let cell = |c: &Cell| json!({ "x": c.x, "y": c.y, "w": c.w, "h": c.h, "row": c.row, "col": c.col });
        let ids: Vec<Value> = self.rows().iter().map(|r| match r {
            Row::Short(s) => json!(s.id), Row::Reaper => json!(crate::shortcuts::TOGGLE), Row::Title(_) => Value::Null,
        }).collect();
        let mut v = json!({ "cells": self.table.cells.iter().map(cell).collect::<Vec<_>>(), "ids": ids, "first": self.table.first,
                            "visible": self.table.visible });
        if let Some(d) = &self.table.done { v["done"] = cell(d) }
        if let Some(c) = &self.reset_all { v["reset_all"] = cell(c) }
        if let Some((id, slot)) = self.waiting { v["waiting"] = json!(format!("{id}:{slot}")) }
        v
    }
    /// its rows: REAPER's shortcut (in REAPER), then the score's, by group
    fn rows(&self) -> Vec<Row> {
        let mut out = Vec::new();
        if self.reaper.is_some() { out.extend([Row::Title("Opening the editor"), Row::Reaper]) }
        for g in GROUPS {
            out.push(Row::Title(g));
            out.extend(SHORTCUTS.iter().filter(|s| s.group == *g).map(Row::Short));
        }
        out
    }
}

/// what the mouse did: nothing for the script, a press on a banner's button, an act to do (REAPER's shortcut
/// dialog: tab_menus.rs's own)
#[derive(Clone, Debug, PartialEq)]
pub enum Act { None, Banner(String), Do(Value) }

/// a row of the panel: a group's title, REAPER's shortcut for the editor, or a shortcut of the score
enum Row { Title(&'static str), Reaper, Short(&'static Shortcut) }

/// a shortcut's words, quoted
fn quoted(s: &Shortcut) -> String { format!("\u{201C}{}\u{201D}", s.does) }

impl Editor {
    fn put_shortcuts(&mut self, p: Option<Panel>) {
        if self.shortcuts != p { self.shortcuts = p; self.version += 1 }
    }
    /// the panel opened (left: the button down as it opens, the press that opened it)
    pub fn open_shortcuts(&mut self, left: bool) {
        self.put_shortcuts(Some(Panel { table: Table { down: left, ..Table::default() }, ..Panel::default() }))
    }
    pub fn close_shortcuts(&mut self) { self.put_shortcuts(None) }
    /// ...by its Done, Esc or Enter: back to Settings when it was opened there (left: the button down)
    fn leave_shortcuts(&mut self, left: bool) {
        let back = self.shortcuts.as_ref().is_some_and(|p| p.back);
        self.close_shortcuts();
        if back { self.open_settings(left) }
    }

    /// a slot given a key, saved as the user's (h), and said in the panel
    fn give(&mut self, h: &dyn Host, id: &'static str, slot: &'static str, c: Combo) {
        let Some(mut p) = self.shortcuts.clone() else { return };
        let Some(s) = SHORTCUTS.iter().find(|s| s.id == id) else { return };
        let taken = self.keys.takes_from(id, slot, &c);
        self.keys.set(id, slot, c.clone());
        self.keys.save(h);
        p.waiting = None;
        p.said = Some(if taken.is_empty() {
            (format!("{} is now {}.", quoted(s), self.keys.keys(s)), false)
        } else {
            let was: Vec<String> = taken.iter().map(|t| quoted(t)).collect();
            (format!("{} is now {}, which no longer does {}.", quoted(s), c.name(), was.join(", ")), true)
        });
        self.put_shortcuts(Some(p));
    }

    /// a key while it's open (c, cap: gfx's): the key for the slot waiting for one, given it; else Esc or Enter
    /// close it, Up, Down, Page Up and Page Down scroll it
    pub fn shortcuts_key(&mut self, h: &dyn Host, c: i64, cap: i64) {
        let Some(mut p) = self.shortcuts.clone() else { return };
        if let Some((id, slot)) = p.waiting {
            if let Some(combo) = Combo::of_press(c, cap) { self.give(h, id, slot, combo) }
            return;
        }
        match c {
            27 | 13 => return self.leave_shortcuts(false),
            KEY_UP | KEY_DOWN => p.table.first += if c == KEY_UP { -1 } else { 1 },
            KEY_PGUP | KEY_PGDN => p.table.first += if c == KEY_PGUP { -1 } else { 1 } * p.table.visible.max(1),
            _ => return,
        }
        self.put_shortcuts(Some(p));
    }

    /// the mouse while it's open (wheel: gfx's, 120 a notch): a press on a button of the banner drawn over it is the
    /// banner's (held until let go); the wheel scrolls it; a press on Done closes it, on Reset all gives every row
    /// its own keys back, on a key waits for its new one (on the one waiting: stops), on Reset gives the row its
    /// own; anywhere else, stops waiting
    pub fn shortcuts_mouse(&mut self, h: &dyn Host, x: f64, y: f64, left: bool, wheel: f64) -> Act {
        let Some(mut p) = self.shortcuts.clone() else { return Act::None };
        let pressed = left && !p.banner_left;
        p.banner_left = left;
        if p.banner_held {
            if !left { p.banner_held = false }
            self.put_shortcuts(Some(p));
            return Act::None;
        }
        if pressed {
            if let Some(id) = self.banner.iter().find(|(_, b)| b.inside(x, y)).map(|b| b.0.clone()) {
                p.banner_held = true;
                self.put_shortcuts(Some(p));
                return Act::Banner(id);
            }
        }
        if wheel != 0.0 { p.table.first -= wheel.signum() as i64 * ((wheel.abs() / 120.0 + 0.5).floor() as i64).max(1) }
        if left && !p.table.down {
            p.table.down = true;
            if p.table.done.as_ref().is_some_and(|d| d.inside(x, y)) { self.leave_shortcuts(true); return Act::None }
            let was = p.waiting.take();
            let list = p.rows();
            let row = p.table.cells.iter().find(|c| c.inside(x, y)).and_then(|c| list.get(c.row.checked_sub(1)?));
            if matches!(row, Some(Row::Reaper)) {
                self.put_shortcuts(Some(p));
                return crate::tab_menus::act_of("shortcut").map_or(Act::None, Act::Do);
            }
            if p.reset_all.as_ref().is_some_and(|c| c.inside(x, y)) {
                self.keys.reset_all();
                self.keys.save(h);
                p.said = Some(("All keys reset.".into(), false));
            } else if let Some(c) = p.table.cells.iter().find(|c| c.inside(x, y)) {
                if let Some(Row::Short(s)) = c.row.checked_sub(1).and_then(|r| list.get(r)) {
                    if let Some(k) = KEY_COLS.iter().position(|col| *col == c.col) {
                        let slot = slots(s).get(k).copied();
                        if let Some(slot) = slot.filter(|sl| was != Some((s.id, *sl))) { p.waiting = Some((s.id, slot)) }
                    } else if c.col == "reset" {
                        self.keys.reset(s.id);
                        self.keys.save(h);
                        p.said = Some((format!("{} is back to {}.", quoted(s), s.keys), false));
                    }
                }
            }
        } else if !left {
            p.table.down = false;
        }
        self.put_shortcuts(Some(p));
        Act::None
    }

    /// the panel drawn (spec: setup.rs's dialog): its first row and how many show, its cells, Done and Reset all
    /// kept; setup.rs's answer
    pub fn draw_shortcuts(&mut self, spec: &Value, fonts: &dyn Fonts) -> Result<Value, String> {
        let mut p = self.shortcuts.clone().ok_or("shortcuts: the panel isn't open")?;
        let mut spec = spec.clone();
        spec["first"] = json!(p.table.first);
        let r = crate::setup::dialog(&spec, fonts);
        let n = |k: &str| r.get(k).and_then(Value::as_f64).unwrap_or(0.0) as i64;
        p.table.first = n("first");
        p.table.visible = n("visible");
        p.table.cells = r["cells"].as_array().map_or(vec![], |a| a.iter().filter_map(Cell::of).collect());
        p.table.done = r.get("done").and_then(Cell::of);
        p.reset_all = r.get("cancel").and_then(Cell::of);
        self.put_shortcuts(Some(p));
        Ok(r)
    }

    /// its spec for setup.rs's dialog (without the window's: scale, area, mouse)
    fn shortcuts_spec(&self) -> Option<Value> {
        let p = self.shortcuts.as_ref()?;
        let row = |s: &Shortcut| {
            let mut cells = vec![json!({ "text": s.does, "ink": "name" }), json!({ "text": s.when.text() })];
            let sl = slots(s);
            if sl.is_empty() { cells.push(json!({ "text": s.keys, "ink": "off" })) }
            for slot in sl {
                let mine = self.keys.get(s.id, slot);
                cells.push(if p.waiting == Some((s.id, slot)) {
                    json!({ "text": "Press a key...", "ink": "warn", "enabled": true })
                } else {
                    let name = self.keys.key(s.id, slot).map_or_else(|| slot.to_owned(), |c| c.name());
                    json!({ "text": name, "ink": if mine.is_some() { "name" } else { "" }, "enabled": true })
                });
            }
            while cells.len() < COLS.len() - 1 { cells.push(json!({})) }
            cells.push(if self.keys.changed(s.id) { json!({ "text": "Reset", "enabled": true }) } else { json!({}) });
            json!({ "cells": cells })
        };
        let reaper = |r: &Reaper| {
            let key = json!({ "text": r.key.as_deref().unwrap_or("None set"), "ink": if r.can { "" } else { "off" }, "enabled": r.can });
            json!({ "cells": [{ "text": "Open or close the editor", "ink": "name" }, { "text": "Set in REAPER" }, key] })
        };
        let list: Vec<Value> = p.rows().into_iter().map(|r| match r {
            Row::Title(t) => json!({ "title": t }),
            Row::Reaper => p.reaper.as_ref().map_or(json!({}), reaper),
            Row::Short(s) => row(s),
        }).collect();
        let (hint, warn) = match (p.waiting, &p.said) {
            (Some((id, _)), _) => {
                let s = SHORTCUTS.iter().find(|s| s.id == id)?;
                (format!("Press a new key for {}, or click elsewhere to cancel.", quoted(s)), false)
            }
            (None, Some((said, warn))) => (said.clone(), *warn),
            (None, None) => ("Click a key to change it.".into(), false),
        };
        let cols: Vec<Value> = COLS.iter().map(|&(id, label, w)| json!([id, label, w])).collect();
        Some(json!({ "title": "Shortcuts", "cols": cols, "rows": list, "dim": 0.45, "margin": 12, "row_h": 26,
                     "head_h": 52, "foot_h": 52, "hint": hint, "warn": warn, "done": "Done", "cancel": "Reset all" }))
    }
}

impl Edits<'_> {
    /// these acts by their names (None: another's): shortcuts (held: the press on its item), the panel opened
    pub(crate) fn shortcuts_act(&mut self, act: &str, op: &Value) -> Option<Result<bool, String>> {
        if act != "shortcuts" { return None }
        let ed = self.desk.act().ed;
        ed.open_shortcuts(op.get("held").is_some_and(|v| v == true));
        ed.begin_press(None);                               // (the toolbar press that opened it is over)
        Some(Ok(false))
    }
}

/// the panel to draw (op: above.rs's: view the window, mx, my the mouse, given what only the script knows: REAPER's
/// shortcut for the editor): ("shortcuts", setup.rs's dialog)
pub fn tables(desk: &mut dyn Desk, op: &Value) -> Result<Vec<(&'static str, Value)>, String> {
    let ed = desk.act().ed;
    if let Some(p) = ed.shortcuts.as_mut() { p.reaper = Reaper::of(&op["given"]) }
    let ed = &*ed;
    let n = |k: &str| op["view"].get(k).and_then(Value::as_f64).ok_or_else(|| format!("shortcuts: the view has no {k}"));
    let (scale, x, y) = (n("ui")?, n("gutter")?, n("toolbar")?);
    let mut t = ed.shortcuts_spec().ok_or("shortcuts: the panel isn't open")?;
    t["scale"] = json!(scale);
    t["area"] = json!({ "x": x, "y": y, "w": n("w")? - x, "h": n("h")? - y });
    t["mouse"] = json!({ "x": op["mx"], "y": op["my"] });
    Ok(vec![("shortcuts", t)])
}

/// a key while the panel is open (c, cap: gfx's)
pub fn key(desk: &mut dyn Desk, c: i64, cap: i64) {
    let a = desk.act();
    a.ed.shortcuts_key(a.h, c, cap)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::HashMap;

    use score_host::{Cc, Clip};

    use super::*;
    use crate::editor::SECTION;
    use crate::render::MockFonts;

    #[derive(Default)]
    struct Settings(RefCell<HashMap<String, String>>);
    impl Host for Settings {
        fn setting_get(&self, section: &str, key: &str) -> Option<String> { self.0.borrow().get(&format!("{section}/{key}")).cloned() }
        fn setting_set(&self, section: &str, key: &str, value: &str) -> bool {
            self.0.borrow_mut().insert(format!("{section}/{key}"), value.into());
            true
        }
        fn clip_get(&self, _: Clip, _: &str) -> Option<String> { None }
        fn clip_set(&self, _: Clip, _: &str, _: &str) -> bool { false }
        fn midi_hash(&self, _: Clip) -> Option<String> { None }
        fn ccs(&self, _: Clip) -> Vec<Cc> { Vec::new() }
        fn cc_insert(&self, _: Clip, _: &Cc) -> bool { false }
        fn cc_delete(&self, _: Clip, _: i32) -> bool { false }
        fn cc_set_shape(&self, _: Clip, _: i32, _: i32, _: f64) -> bool { false }
        fn cc_sort(&self, _: Clip) {}
    }

    fn texts(r: &Value) -> Vec<String> { r["draw"].as_array().unwrap().iter().filter(|o| o[0] == "text").filter_map(|o| o[3].as_str().map(String::from)).collect() }

    /// the panel drawn in a tall window (every row shown), as tables gives it
    fn draw(e: &mut Editor) -> Value {
        let mut t = e.shortcuts_spec().unwrap();
        t["scale"] = json!(1);
        t["area"] = json!({ "x": 0, "y": 30, "w": 1200, "h": 4000 });
        e.draw_shortcuts(&t, &MockFonts).unwrap()
    }
    fn cell(e: &Editor, id: &str, col: &str) -> Cell {
        let row = e.shortcuts.as_ref().unwrap().rows().iter().position(|r| matches!(r, Row::Short(s) if s.id == id)).unwrap() + 1;
        e.shortcuts.as_ref().unwrap().table.cells.iter().find(|c| c.row == row && c.col == col).cloned().unwrap_or_else(|| panic!("{id} {col}"))
    }
    fn click(e: &mut Editor, h: &Settings, c: &Cell) {
        let c = c.clone();
        e.shortcuts_mouse(h, c.x + 1.0, c.y + 1.0, true, 0.0);
        e.shortcuts_mouse(h, c.x + 1.0, c.y + 1.0, false, 0.0);
    }

    #[test]
    fn every_shortcut_listed_by_its_group() {
        let mut e = Editor::default();
        e.open_shortcuts(false);
        let r = draw(&mut e);
        let t = texts(&r);
        for g in GROUPS { assert!(t.iter().any(|x| x == g), "{g}") }
        for s in SHORTCUTS { assert!(t.iter().any(|x| x == s.does || s.does.starts_with(x.trim_end_matches("..."))), "{}", s.id) }
        assert!(t.iter().any(|x| x == "Reset all") && t.iter().any(|x| x == "Done"));
        // (a range of keys: shown, not to be pressed)
        let p = e.shortcuts.as_ref().unwrap();
        assert!(p.table.cells.iter().all(|c| !(c.col == "k1" && matches!(&p.rows()[c.row - 1], Row::Short(s) if s.id == "letter"))));
    }

    #[test]
    fn a_key_changed_saved_and_reset() {
        let h = Settings::default();
        let mut e = Editor::default();
        e.open_shortcuts(true);
        draw(&mut e);
        let k = cell(&e, "slur", "k1");
        e.shortcuts_mouse(&h, k.x + 1.0, k.y + 1.0, true, 0.0);
        assert_eq!(e.shortcuts.as_ref().unwrap().waiting, None, "the press that opened it: held");
        e.shortcuts_mouse(&h, 0.0, 0.0, false, 0.0);
        click(&mut e, &h, &k);
        assert_eq!(e.shortcuts.as_ref().unwrap().waiting, Some(("slur", "S")));
        assert!(texts(&draw(&mut e)).iter().any(|t| t == "Press a key..."));
        e.shortcuts_key(&h, b'j' as i64, 0);
        assert_eq!(e.keys.keys_of("slur").unwrap(), "J");
        assert_eq!(h.setting_get(SECTION, crate::bindings::SETTING).unwrap(), r#"{"slur:S":"J"}"#, "saved at once");
        assert!(e.shortcuts.as_ref().unwrap().waiting.is_none());
        // (a key another row has: said, in yellow)
        draw(&mut e);
        let c = cell(&e, "copy", "k1");
        click(&mut e, &h, &c);
        e.shortcuts_key(&h, 22, 4);
        let said = e.shortcuts.as_ref().unwrap().said.clone().unwrap();
        assert!(said.1 && said.0 == "\u{201C}Copy\u{201D} is now Ctrl+V, which no longer does \u{201C}Paste\u{201D}.", "{said:?}");
        // (Esc and Enter, waiting: given; else they close it)
        draw(&mut e);
        let c = cell(&e, "deselect", "k1");
        click(&mut e, &h, &c);
        e.shortcuts_key(&h, 13, 0);
        assert_eq!(e.keys.keys_of("deselect").unwrap(), "Enter");
        // (the same key pressed again, or anywhere else: no longer waiting)
        draw(&mut e);
        let k = cell(&e, "undo", "k1");
        click(&mut e, &h, &k);
        click(&mut e, &h, &k);
        assert!(e.shortcuts.as_ref().unwrap().waiting.is_none());
        // (Reset: the row's own; Reset all: every row's)
        draw(&mut e);
        let c = cell(&e, "slur", "reset");
        click(&mut e, &h, &c);
        assert_eq!(e.keys.keys_of("slur").unwrap(), "S");
        draw(&mut e);
        let all = e.shortcuts.as_ref().unwrap().reset_all.clone().unwrap();
        click(&mut e, &h, &all);
        assert!(e.keys.is_empty() && h.setting_get(SECTION, crate::bindings::SETTING).unwrap() == "{}");
        e.shortcuts_key(&h, 27, 0);
        assert!(e.shortcuts.is_none(), "Esc closes it");
    }

    #[test]
    fn reapers_shortcut_and_back_to_settings() {
        let h = Settings::default();
        let mut e = Editor::default();
        e.open_shortcuts(false);
        e.shortcuts.as_mut().unwrap().back = true;
        e.shortcuts.as_mut().unwrap().reaper = Reaper::of(&json!({ "cmd": true, "dialog": true, "shortcut": "Ctrl+Shift+S" }));
        let t = texts(&draw(&mut e));
        assert!(["Shortcuts", "Opening the editor", "Open or close the editor", "Ctrl+Shift+S"].iter().all(|w| t.iter().any(|x| x == w)), "{t:?}");
        let p = e.shortcuts.clone().unwrap();
        let k = p.table.cells.iter().find(|c| c.row == 2 && c.col == "k1").unwrap().clone();
        assert_eq!(e.shortcuts_mouse(&h, k.x + 1.0, k.y + 1.0, true, 0.0), Act::Do(json!({ "act": "own", "run": "shortcut" })), "REAPER's dialog");
        e.shortcuts_mouse(&h, 0.0, 0.0, false, 0.0);
        assert!(e.keys.is_empty() && e.shortcuts.as_ref().unwrap().waiting.is_none(), "not one of ours");
        let done = p.table.done.clone().unwrap();
        click(&mut e, &h, &done);
        assert!(e.shortcuts.is_none() && e.settings.is_some(), "Done: back to Settings");
        // (Ravel's own: no row of REAPER's; not set: None set)
        assert_eq!(Reaper::of(&json!({ "app": true })), None);
        assert_eq!(Reaper::of(&json!({ "cmd": true })), Some(Reaper { key: None, can: false }));
    }
}
