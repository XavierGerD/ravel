//! The Settings window (View tab: Settings...): drawn over the score as the Export panel is (setup.rs's dialog, the
//! score dimmed behind it). In REAPER it has the editor's own settings there: open at startup, a button in REAPER's
//! main toolbar (tab_menus.rs's SETTINGS, saved as the user's; the button only where the extension can make one).
//! Shortcuts... opens the Shortcuts panel (shortcuts_panel.rs), whose Done comes back here. Done, Esc or Enter close it.

use score_host::Host;
use serde_json::{json, Value};

use crate::desk::{Desk, Edits};
use crate::editor::Editor;
use crate::render::Fonts;
use crate::setup_view::{Cell, Table};
use crate::tab_menus::setting_on;

const KEY_UP: i64 = 30064;
const KEY_DOWN: i64 = 1685026670;

/// a row of the window: a group's title, a setting (tab_menus.rs's SETTINGS: checked, whether it can be turned),
/// Shortcuts...
#[derive(Clone, Debug, PartialEq)]
pub enum Item { Title(&'static str), Setting { name: &'static str, label: &'static str, on: bool, can: bool }, Shortcuts }

/// the window open: its table as drawn (and the left button as last seen), its rows as last drawn, a press on a
/// banner's button over it (held: nothing under it sees it)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Panel { pub table: Table, pub rows: Vec<Item>, pub banner_left: bool, pub banner_held: bool }

/// what the mouse did: nothing for the script, a press on a banner's button, an act to do (a setting turned)
#[derive(Clone, Debug, PartialEq)]
pub enum Act { None, Banner(String), Do(Value) }

impl Panel {
    /// as the script reads it: { cells, done, items (each row's: a setting's name, "shortcuts", none a title) }
    pub fn value(&self) -> Value {
        let cell = |c: &Cell| json!({ "x": c.x, "y": c.y, "w": c.w, "h": c.h, "row": c.row, "col": c.col });
        let items: Vec<Value> = self.rows.iter().map(|r| match r {
            Item::Setting { name, .. } => json!(name), Item::Shortcuts => json!("shortcuts"), Item::Title(_) => Value::Null,
        }).collect();
        let mut v = json!({ "cells": self.table.cells.iter().map(cell).collect::<Vec<_>>(), "items": items });
        if let Some(d) = &self.table.done { v["done"] = cell(d) }
        v
    }
}

/// its rows now (given: what only the script knows, as tab_menus.rs has it: app, Ravel's own, has none of REAPER's
/// settings; button, REAPER's toolbar can be given one; cmd, the editor's action has its number)
pub fn rows(h: &dyn Host, given: &Value) -> Vec<Item> {
    let told = |k: &str| given.get(k).is_some_and(|v| v == true);
    let mut out = Vec::new();
    if !told("app") {
        out.push(Item::Title("REAPER"));
        out.push(Item::Setting { name: "autostart", label: "Open at startup", on: setting_on(h, "autostart") == Some(true), can: true });
        if told("button") {
            out.push(Item::Setting { name: "toolbar_button", label: "Button in REAPER's main toolbar",
                                     on: setting_on(h, "toolbar_button") == Some(true), can: told("cmd") });
        }
    }
    out.push(Item::Title("Keyboard"));
    out.push(Item::Shortcuts);
    out
}

impl Editor {
    fn put_settings(&mut self, p: Option<Panel>) {
        if self.settings != p { self.settings = p; self.version += 1 }
    }
    /// the window opened (left: the button down as it opens, the press that opened it)
    pub fn open_settings(&mut self, left: bool) {
        self.put_settings(Some(Panel { table: Table { down: left, ..Table::default() }, ..Panel::default() }))
    }
    pub fn close_settings(&mut self) { self.put_settings(None) }

    /// a key while it's open: Esc and Enter close it, Up and Down scroll it
    pub fn settings_key(&mut self, c: i64) {
        let Some(mut p) = self.settings.clone() else { return };
        match c {
            27 | 13 => return self.close_settings(),
            KEY_UP | KEY_DOWN => p.table.first += if c == KEY_UP { -1 } else { 1 },
            _ => return,
        }
        self.put_settings(Some(p));
    }

    /// the mouse while it's open (wheel: gfx's, 120 a notch): a press on a button of the banner drawn over it is the
    /// banner's (held until let go); the wheel scrolls it; a press on Done closes it, on a setting turns it (the
    /// act setting), on Shortcuts... opens the Shortcuts panel in its place
    pub fn settings_mouse(&mut self, x: f64, y: f64, left: bool, wheel: f64) -> Act {
        let Some(mut p) = self.settings.clone() else { return Act::None };
        let pressed = left && !p.banner_left;
        p.banner_left = left;
        if p.banner_held {
            if !left { p.banner_held = false }
            self.put_settings(Some(p));
            return Act::None;
        }
        if pressed {
            if let Some(id) = self.banner.iter().find(|(_, b)| b.inside(x, y)).map(|b| b.0.clone()) {
                p.banner_held = true;
                self.put_settings(Some(p));
                return Act::Banner(id);
            }
        }
        if wheel != 0.0 { p.table.first -= wheel.signum() as i64 * ((wheel.abs() / 120.0 + 0.5).floor() as i64).max(1) }
        let mut act = Act::None;
        if left && !p.table.down {
            p.table.down = true;
            if p.table.done.as_ref().is_some_and(|d| d.inside(x, y)) { self.close_settings(); return Act::None }
            let row = p.table.cells.iter().find(|c| c.inside(x, y)).and_then(|c| p.rows.get(c.row.checked_sub(1)?)).cloned();
            match row {
                Some(Item::Setting { name, can: true, .. }) => act = Act::Do(json!({ "act": "setting", "name": name })),
                Some(Item::Shortcuts) => {
                    self.close_settings();
                    self.open_shortcuts(true);
                    if let Some(s) = self.shortcuts.as_mut() { s.back = true }
                    return Act::None;
                }
                _ => {}
            }
        } else if !left {
            p.table.down = false;
        }
        self.put_settings(Some(p));
        act
    }

    /// the window drawn (spec: setup.rs's dialog; rows: what it shows, kept for the mouse): its cells and Done kept;
    /// setup.rs's answer
    pub fn draw_settings(&mut self, spec: &Value, fonts: &dyn Fonts) -> Result<Value, String> {
        let mut p = self.settings.clone().ok_or("settings: the window isn't open")?;
        let mut spec = spec.clone();
        spec["first"] = json!(p.table.first);
        let r = crate::setup::dialog(&spec, fonts);
        let n = |k: &str| r.get(k).and_then(Value::as_f64).unwrap_or(0.0) as i64;
        p.table.first = n("first");
        p.table.visible = n("visible");
        p.table.cells = r["cells"].as_array().map_or(vec![], |a| a.iter().filter_map(Cell::of).collect());
        p.table.done = r.get("done").and_then(Cell::of);
        self.put_settings(Some(p));
        Ok(r)
    }
}

/// its spec for setup.rs's dialog (without the window's: scale, area, mouse)
fn spec(rows: &[Item]) -> Value {
    let list: Vec<Value> = rows.iter().map(|r| match r {
        Item::Title(t) => json!({ "title": t }),
        Item::Setting { label, on, can, .. } => json!({ "cells": [{ "text": label, "check": on, "enabled": can, "ink": if *can { "name" } else { "off" } }] }),
        Item::Shortcuts => json!({ "cells": [{ "text": "Shortcuts...", "enabled": true, "ink": "name" }] }),
    }).collect();
    json!({ "title": "Settings", "cols": [["item", "", 360]], "rows": list, "dim": 0.45, "margin": 12, "row_h": 28,
            "head_h": 44, "foot_h": 52, "hint": "", "done": "Done" })
}

impl Edits<'_> {
    /// these acts by their names (None: another's): settings (held: the press on its item), the window opened
    pub(crate) fn settings_act(&mut self, act: &str, op: &Value) -> Option<Result<bool, String>> {
        if act != "settings" { return None }
        let ed = self.desk.act().ed;
        ed.open_settings(op.get("held").is_some_and(|v| v == true));
        ed.begin_press(None);                               // (the toolbar press that opened it is over)
        Some(Ok(false))
    }
}

/// the window to draw (op: above.rs's: view the window, mx, my the mouse, given what only the script knows):
/// ("settings", setup.rs's dialog)
pub fn tables(desk: &mut dyn Desk, op: &Value) -> Result<Vec<(&'static str, Value)>, String> {
    let a = desk.act();
    let n = |k: &str| op["view"].get(k).and_then(Value::as_f64).ok_or_else(|| format!("settings: the view has no {k}"));
    let (scale, x, y) = (n("ui")?, n("gutter")?, n("toolbar")?);
    let list = rows(a.h, &op["given"]);
    let mut t = spec(&list);
    if let Some(p) = a.ed.settings.as_mut() { p.rows = list }
    t["scale"] = json!(scale);
    t["area"] = json!({ "x": x, "y": y, "w": n("w")? - x, "h": n("h")? - y });
    t["mouse"] = json!({ "x": op["mx"], "y": op["my"] });
    Ok(vec![("settings", t)])
}

/// a key while the window is open (c: gfx's)
pub fn key(desk: &mut dyn Desk, c: i64) { desk.act().ed.settings_key(c) }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::MockFonts;
    use score_host::NoHost;

    fn texts(r: &Value) -> Vec<String> { r["draw"].as_array().unwrap().iter().filter(|o| o[0] == "text").filter_map(|o| o[3].as_str().map(String::from)).collect() }
    fn draw(e: &mut Editor, given: Value) -> Value {
        let list = rows(&NoHost, &given);
        let mut t = spec(&list);
        e.settings.as_mut().unwrap().rows = list;
        t["scale"] = json!(1);
        t["area"] = json!({ "x": 0, "y": 30, "w": 1000, "h": 600 });
        e.draw_settings(&t, &MockFonts).unwrap()
    }
    fn press(e: &mut Editor, c: &Cell) -> Act {
        let a = e.settings_mouse(c.x + 1.0, c.y + 1.0, true, 0.0);
        e.settings_mouse(c.x + 1.0, c.y + 1.0, false, 0.0);
        a
    }

    #[test]
    fn reapers_settings_and_shortcuts() {
        let mut e = Editor::default();
        e.open_settings(false);
        let t = texts(&draw(&mut e, json!({ "cmd": true, "button": true })));
        for w in ["Settings", "REAPER", "Open at startup", "Button in REAPER's main toolbar", "Keyboard", "Shortcuts...", "Done"] {
            assert!(t.iter().any(|x| x == w), "{w}: {t:?}")
        }
        let cells = e.settings.as_ref().unwrap().table.cells.clone();
        assert_eq!(press(&mut e, &cells[0]), Act::Do(json!({ "act": "setting", "name": "autostart" })));
        assert_eq!(press(&mut e, &cells[1]), Act::Do(json!({ "act": "setting", "name": "toolbar_button" })));
        press(&mut e, &cells[2]);
        assert!(e.settings.is_none() && e.shortcuts.as_ref().is_some_and(|s| s.back), "Shortcuts...: the panel in its place");
        // (no toolbar button to be had: not listed; Ravel's own: only Shortcuts...)
        e.open_settings(false);
        let t = texts(&draw(&mut e, json!({ "cmd": true })));
        assert!(t.iter().any(|x| x == "Open at startup") && !t.iter().any(|x| x.starts_with("Button in")));
        let t = texts(&draw(&mut e, json!({ "app": true })));
        assert!(!t.iter().any(|x| x == "REAPER" || x == "Open at startup") && t.iter().any(|x| x == "Shortcuts..."));
        // (the action not known yet: the toolbar's button greyed, not to be pressed)
        draw(&mut e, json!({ "button": true }));
        assert_eq!(e.settings.as_ref().unwrap().table.cells.len(), 2);
        e.settings_key(27);
        assert!(e.settings.is_none());
    }
}
