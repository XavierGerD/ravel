//! The mouse at a frame of an editor, done whole (ScoreCore_EditorMouse;
//! was Score Editor.lua's PV.handle_mouse and what it ran: PV.mouse_press, PV.mouse_drag,
//! PV.mouse_release, PV.mouse_right, PV.mouse_wheel, PV.mouse_radial, PV.dialog_mouse, PV.setup_mouse,
//! PV.palette_click, PV.ribbon_click, banner_click). The script gives where the mouse is, its buttons and
//! modifiers (gfx.mouse_cap: 1 left, 2 right, 4 Ctrl, 8 Shift, 16 Alt, 64 middle), its wheel and the window.
//! What's open over the score takes the mouse first: the dialog, Instrument Setup, the radial menu; else the
//! wheel, a press, a drag, a release, a right press, as mouse.rs decides them by what's under the mouse
//! (under.rs). Each is done here: the acts (actions.rs), what's dragged (lifts.rs, drops.rs), the banner's
//! buttons, the ribbon and the palette.
//!
//! The answer: what's left to the script. acts: the answers of the acts done that have something for it (its
//! PV.acted: a command to run, a menu to pick from, a tick to show); menu: the ribbon's, to pick from ({
//! menu, x, y }: what's picked, the act menu_item does).

use serde_json::{json, Value};

use crate::asks;
use crate::desk::Desk;
use crate::editor::{Editor, Field, Window};
use crate::frame;
use crate::lifts;
use crate::mouse;
use crate::press_view::{Held, Press};
use crate::profiles::Value as V;
use crate::radial_view;
use crate::scrollbars;
use crate::select_acts;
use crate::setup_view;
use crate::setup_acts;
use crate::export_panel;

/// whether an act's answer has something for the window's side to do: the score read again or laid out,
/// a tick shown, a command run, a menu to pick from
pub(crate) fn left_to_do(r: &Value) -> bool {
    ["edited", "laid", "to", "run", "pick"].iter().any(|k| r.get(*k).is_some_and(|v| !matches!(v, Value::Null | Value::Bool(false))))
}

fn json_of(v: &V) -> Value {
    match v {
        V::Bool(b) => json!(b),
        V::Int(i) => json!(i),
        V::Float(x) => json!(x),
        V::Str(s) => json!(String::from_utf8_lossy(s)),
        V::Array(a) => a.iter().map(json_of).collect(),
        V::Object(m) => Value::Object(m.iter().map(|(k, x)| (String::from_utf8_lossy(k).into_owned(), json_of(x))).collect()),
    }
}

struct Mouse<'a> { desk: &'a mut dyn Desk, op: Value, x: f64, y: f64, cap: i64, acts: Vec<Value>, menu: Option<Value> }

/// a frame's mouse (op: mx, my, cap, wheel, hwheel, view: the window (Score Editor.lua's PV.view); native: the
/// pages are the view's, which pans them itself; focus: the window has the keyboard; given: what only the
/// script knows of the ribbon's items, on a press there)
pub fn frame(desk: &mut dyn Desk, op: &Value) -> Result<Value, String> {
    let num = |k: &str| op.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let (x, y, cap, view) = (num("mx"), num("my"), num("cap") as i64, &op["view"]);
    let mut op = op.clone();
    // (as mouse.rs and lifts.rs have the window)
    for (k, v) in [("ui", &view["ui"]), ("toolbar_h", &view["toolbar"]), ("palette_w", &view["gutter"]), ("gutter_w", &view["gutter"])] { op[k] = v.clone() }
    let a = desk.act();
    op["sp"] = json!(a.ed.sp);
    op["layout"] = json!(a.shown);
    op["view"]["layout"] = json!(a.shown);
    let mut m = Mouse { desk, op, x, y, cap, acts: vec![], menu: None };
    m.frame()?;
    let mut r = json!({});
    if !m.acts.is_empty() { r["acts"] = json!(m.acts) }
    if let Some(menu) = m.menu { r["menu"] = menu }
    Ok(r)
}

impl Mouse<'_> {
    fn ed(&mut self) -> &mut Editor { self.desk.act().ed }
    fn left(&self) -> bool { self.cap & 1 == 1 }
    fn num(&self, k: &str) -> f64 { self.op.get(k).and_then(Value::as_f64).unwrap_or(0.0) }

    fn frame(&mut self) -> Result<(), String> {
        let (left, held, right) = (self.left(), self.cap & (1 | 64) != 0, self.cap & 2 == 2);
        // (a video being exported: its modal's, nothing under it)
        if self.ed().video.is_some() {
            let (x, y) = (self.num("mx"), self.num("my"));
            if let export_panel::Act::Banner(id) = self.ed().video_mouse(x, y, left) { return self.banner(&id) }
            return Ok(())
        }
        let ed = self.ed();
        if ed.dialog.is_some() || ed.dialog_held {
            // (a press that opened it is let go first, as it would be)
            if ed.press.is_some() && !held { self.release()? }
            if self.ed().dialog.is_some() { return self.dialog() }
            if !left { self.ed().change("dialog_held", Field::Bool(false))? }   // (the press that closed it, let go)
            return Ok(())
        }
        if ed.setup.is_some() || ed.export.is_some() || ed.shortcuts.is_some() || ed.settings.is_some() {
            // (the right button let go meanwhile, as the score would have it: the right press that opened one isn't
            // still down when it closes)
            if !right && ed.right_down { self.ed().change("right_down", Field::Bool(false))? }
            let ed = self.ed();
            return if ed.setup.is_some() { self.setup() } else if ed.export.is_some() { self.export_panel() }
                   else if ed.shortcuts.is_some() { self.shortcuts_panel() } else { self.settings_panel() }
        }
        if ed.radial.is_some() { return self.radial() }
        if self.num("wheel") != 0.0 || self.num("hwheel") != 0.0 { self.decide("wheel")?; }
        match (held, self.ed().press.is_some()) {
            (true, false) => self.press()?,
            (true, true) => self.drag()?,
            (false, true) => self.release()?,
            _ => {}
        }
        let was = self.ed().right_down;
        // (both in one frame: the right press waits for the next, the script's part of the first done and the
        // score as it leaves it)
        if right && !was && (!self.acts.is_empty() || self.menu.is_some()) { return Ok(()) }
        if right != was { self.ed().change("right_down", Field::Bool(right))? }
        if right && !was { self.right()? }
        Ok(())
    }

    /// mouse.rs's answer to op (press, right, wheel)
    fn decide(&mut self, op: &str) -> Result<Value, String> {
        self.op["op"] = json!(op);
        let a = self.desk.act();
        mouse::run(&self.op, a.ed, a.h, a.lay, a.staves, a.pages).map(|v| json_of(&v))
    }
    /// an act's answer kept, when there's something in it for the script
    fn left_to_do(&mut self, r: Value) {
        if left_to_do(&r) { self.acts.push(r) }
    }
    /// an act done, with its facts
    fn act(&mut self, name: &str, mut facts: Value) -> Result<(), String> {
        if !facts.is_object() { facts = json!({}) }
        facts["act"] = json!(name);
        facts["held"] = json!(self.left());
        let mut r = asks::act(self.desk, &facts)?;
        if r.get("did").is_none() { r["did"] = json!(name) }
        self.left_to_do(r);
        Ok(())
    }
    /// ...by a dialog's OK or a question's yes (asks.rs)
    fn done(&mut self, mut r: Value) { if let Some(d) = r.get_mut("done") { let d = d.take(); self.left_to_do(d) } }

    /// the dialog in the view: its buttons, the caret, a selection dragged
    fn dialog(&mut self) -> Result<(), String> {
        let op = json!({ "op": "mouse", "x": self.x, "y": self.y, "left": self.left(), "shift": self.cap & 8 == 8, "scale": self.op["ui"] });
        let r = asks::dialog(self.desk, &op)?;
        self.done(r);
        Ok(())
    }
    /// Instrument Setup, MIDI Setup over it: a cell, a button of the banner over them
    fn setup(&mut self) -> Result<(), String> {
        let (x, y, left, wheel) = (self.x, self.y, self.left(), self.num("wheel"));
        let was = self.ed().setup.clone();
        match self.ed().setup_mouse(x, y, left, wheel) {
            setup_view::Act::Banner(id) => self.banner(&id),
            setup_view::Act::Cell(which, row, col) => self.act("setup_cell", json!({ "which": which, "row": row, "col": col })),
            // (Done: what was changed in it may ask first)
            setup_view::Act::Closed("setup") => setup_acts::closed(self.desk, was).map(|_| ()),
            _ => Ok(()),
        }
    }
    /// the Export panel: a cell, Export..., a button of the banner over it
    fn export_panel(&mut self) -> Result<(), String> {
        let (x, y, left, wheel) = (self.x, self.y, self.left(), self.num("wheel"));
        match self.ed().export_mouse(x, y, left, wheel) {
            export_panel::Act::Banner(id) => self.banner(&id),
            export_panel::Act::Cell(row, col) => self.act("export_cell", json!({ "row": row, "col": col })),
            export_panel::Act::Go => self.act("export_go", json!({})),
            _ => Ok(()),
        }
    }
    /// the Shortcuts panel: a key, Reset, Reset all, Done, REAPER's shortcut (its dialog), a button of the banner
    /// over it
    fn shortcuts_panel(&mut self) -> Result<(), String> {
        let (x, y, left, wheel) = (self.x, self.y, self.left(), self.num("wheel"));
        let a = self.desk.act();
        match a.ed.shortcuts_mouse(a.h, x, y, left, wheel) {
            crate::shortcuts_panel::Act::Banner(id) => self.banner(&id),
            crate::shortcuts_panel::Act::Do(v) => { let name = v["act"].as_str().unwrap_or("").to_owned(); self.act(&name, v) }
            crate::shortcuts_panel::Act::None => Ok(()),
        }
    }
    /// Settings: a setting turned, Shortcuts..., Done, a button of the banner over it
    fn settings_panel(&mut self) -> Result<(), String> {
        let (x, y, left, wheel) = (self.x, self.y, self.left(), self.num("wheel"));
        match self.ed().settings_mouse(x, y, left, wheel) {
            crate::settings_panel::Act::Banner(id) => self.banner(&id),
            crate::settings_panel::Act::Do(v) => { let name = v["act"].as_str().unwrap_or("").to_owned(); self.act(&name, v) }
            crate::settings_panel::Act::None => Ok(()),
        }
    }
    /// the radial menu: closed when the score or the window changed under it (its note no longer the
    /// score's); the choice the button is let go on done, as an item picked in a menu
    fn radial(&mut self) -> Result<(), String> {
        let (x, y, cap, ui, now) = (self.x, self.y, self.cap, self.num("ui"), self.window());
        let focus = self.op["focus"] != false;
        let clock = self.desk.act().h.now();
        let ed = self.ed();
        let stale = !focus || ed.radial.as_ref().and_then(|r| r.at).is_some_and(|at| at != now);
        if let radial_view::Act::Released(pick) = ed.radial_mouse(cap, x, y, stale, ui, clock) {
            ed.change("right_down", Field::Bool(false))?;
            if pick { return self.act("menu_item", json!({ "picked": 1 })) }
        }
        Ok(())
    }
    /// the score as laid out now (how many times it was), and the window's size
    fn window(&mut self) -> (u64, f64, f64) {
        let size = |k: &str| self.op["view"][k].as_f64().unwrap_or(0.0);
        let (w, h) = (size("w"), size("h"));
        (self.ed().frame.count, w, h)
    }

    /// a left or middle press: what it takes hold of (the drag it starts), and what it does
    fn press(&mut self) -> Result<(), String> {
        let (x, y, cap) = (self.x, self.y, self.cap);
        let ed = self.ed();
        let begun = Press { kind: "score".into(), x, y, sx: ed.scroll_x, sy: ed.scroll_y, cap, ..Press::default() };
        ed.begin_press(Some(begun.clone()));
        let r = self.decide("press")?;
        let kind = r["kind"].as_str().unwrap_or("").to_string();
        let mut p = Press { kind, ..begun };
        let (name, fact) = (r["act"][0].as_str().unwrap_or("").to_string(), &r["act"][1]);
        if p.kind == "pencil" {                         // (a curve begun: where)
            let n = |k: &str| fact[k].as_f64().unwrap_or(0.0);
            let (x0, v0) = (n("x"), n("v").clamp(1.0, 127.0));
            p.pencil = Some(crate::press_view::Pencil { si: n("staff") as usize, x0, v0, xa: n("xa"), xb: n("xb"), pts: vec![(x0, v0)] });
            p.cc = self.desk.act().lay.lane_ccs.get(n("staff") as usize).copied().flatten();
        }
        if p.kind == "cc_point" {                       // (a controller's point: its staff, its place, its value)
            let a = self.desk.act();
            let (si, k) = (fact["staff"].as_u64().unwrap_or(0) as usize, fact["k"].as_u64().unwrap_or(0) as usize);
            if let Some(pt) = a.lay.lane_pts.get(si).and_then(|l| l.get(k)) {
                (p.lane, p.which, p.vel, p.cc) = (Some(si), Some(k as i64), Some(pt.pt.v), a.lay.lane_ccs.get(si).copied().flatten());
            }
        }
        if p.kind == "velocity" {                       // (a velocity's bar: its staff, its note's velocity)
            let a = self.desk.act();
            let hit = fact["i"].as_u64().and_then(|i| a.lay.hits.get((i as usize).checked_sub(1)?));
            if let Some(crate::layout::Sel::Note(si, r, k)) = hit.map(|h| h.note.clone()) {
                p.lane = Some(si);
                p.vel = a.staves.get(si).and_then(|s| s.ev(r).notes.get(k)).and_then(|n| n.vel);
            }
        }
        // (the lane's MIDI written only in the Link modes that send the score's changes to it: else its note is
        // picked, nothing dragged)
        let mode = crate::link::mode_of(self.desk.act().h);
        if matches!(p.kind.as_str(), "velocity" | "pencil" | "cc_point") && !mode.pushes() {
            p.kind = "lane_held".into();
            p.pencil = None;
            let now = if mode == crate::link::Mode::Pull { "Pull" } else { "Off" };
            self.desk.act().say(&format!("Link is {now}: the score doesn't write to the MIDI. Set Link to Push or Bidirectional to edit a MIDI lane."));
        }
        if name == "hairpin_pin" || name == "slur_pin" {
            (p.delta, p.lx, p.ly) = (Some((0.0, 0.0)), x, y);
            if name == "hairpin_pin" { p.which = fact.as_i64() } else { p.moves = fact.as_array().map_or(vec![], |a| a.iter().filter_map(Value::as_i64).collect()) }
        }
        self.ed().put_press(Some(p));
        if matches!(name.as_str(), "hairpin_pin" | "lift" | "slur_pin" | "trill_end") { self.hold() }
        match name.as_str() {
            "banner" => self.banner(fact.as_str().unwrap_or("")),
            "ribbon" => self.ribbon("left"),
            "scrollbar" => {
                let a = self.desk.act();
                match Window::of(&self.op["view"], a.pages)? { Some(win) => scrollbars::press(a.ed, a.h, &win), None => Ok(()) }
            }
            "palette" => {
                let r = select_acts::palette_press(self.desk, &self.op)?;
                match r["act"].as_str().map(str::to_string) { Some(name) => self.act(&name, r), None => Ok(()) }
            }
            "lift" => lifts::start(self.desk, &json!({ "which": fact })),
            "midi_lane" => self.act("midi_lane", fact.clone()),
            "lane_menu" => self.act("lane_menu", fact.clone()),
            // (a break's mark, a note, a barline, a marking: each selected; a band begun: select_acts.rs)
            n if n.starts_with("click_") => {
                self.act(n, fact.clone())?;
                if n == "click_mark" { self.hold() }
                Ok(())
            }
            _ => Ok(()),
        }
    }
    /// the marking selected taken hold of by the press, as the layout has it now
    fn hold(&mut self) {
        let a = self.desk.act();
        a.ed.held = a.ed.mark.as_ref().and_then(|m| Held::of(a.lay, a.staves, m.i));
    }

    /// the mouse moved, the button down
    fn drag(&mut self) -> Result<(), String> {
        let r = json_of(&frame::press(self.desk, "drag", &self.op)?);
        // (a slur being reshaped: left out of the score where it was, until it's laid out again)
        if r["act"][0] == "slur_pin" && r["act"][1] == true {
            let i = self.ed().mark.as_ref().map_or(0, |m| m.i);
            self.desk.skip(i);
        }
        Ok(())
    }
    /// the button let go: what was dragged done with
    fn release(&mut self) -> Result<(), String> {
        let mut r = json_of(&frame::press(self.desk, "release", &self.op)?);
        self.ed().begin_press(None);
        if r.is_object() { r["did"] = json!("what was dragged, let go"); self.left_to_do(r) }
        Ok(())
    }

    /// a right press: the ribbon's menu, a staff's, the slur's, a barline's, a marking's, a note's (or the
    /// radial one), a bar's
    fn right(&mut self) -> Result<(), String> {
        let r = self.decide("right")?;
        let (name, mut f) = (r["act"][0].as_str().unwrap_or("none"), r["act"][1].clone());
        match name {
            "none" => Ok(()),
            "ribbon" => self.ribbon("right"),
            "note_radial" => {                     // (its page by the modifiers held)
                let v = &self.op["view"];
                let left = if self.op["native"] == true { v["gutter"].clone() } else { json!(0) };
                f["bounds"] = json!({ "left": left, "top": v["toolbar"], "right": v["w"], "bottom": v["h"] });
                (f["x"], f["y"], f["ui"]) = (json!(self.x), json!(self.y), v["ui"].clone());
                (f["ctrl"], f["shift"]) = (json!(self.cap & 4 == 4), json!(self.cap & 8 == 8));
                self.act(name, f)?;
                let now = self.window();
                if let Some(r) = self.ed().radial.as_mut() { r.at = Some(now) }
                Ok(())
            }
            _ => self.act(name, f),
        }
    }

    /// a press on the ribbon (click: left, right): a tab (shown by it), a button, or a menu to pick from (a
    /// button's own, a tab's, the » list)
    fn ribbon(&mut self, click: &str) -> Result<(), String> {
        (self.op["op"], self.op["click"]) = (json!("click"), json!(click));
        let r = self.desk.ribbon(&self.op)?;
        match r.get("event") {
            None => Ok(()),
            Some(e) if e.get("menu").is_some() => { self.menu = Some(e.clone()); Ok(()) }
            Some(_) => self.act("menu_item", json!({ "picked": 1 })),
        }
    }
    /// a button of the banners
    fn banner(&mut self, id: &str) -> Result<(), String> {
        match id {
            "rb_retry" => self.act("rubato_restart", json!({})),
            "rb_done" | "rb_cancel" => self.act("rubato_finish", json!({ "apply": id == "rb_done" })),
            "rb_again" => self.act("rubato_again", json!({})),
            "rb_closer" | "rb_smoother" => self.act("rubato_smooth", json!({ "by": if id == "rb_closer" { -1 } else { 1 } })),
            "rb_timing" => self.act("rubato_timing", json!({})),
            "rb_keep" => { self.ed().keep_rubato(); Ok(()) }
            "video_cancel" => self.act("video_cancel", json!({})),
            // (a toast clicked: gone)
            t if t.starts_with("toast_") => { if let Ok(n) = t["toast_".len()..].parse() { self.ed().dismiss_toast(n) } Ok(()) }
            "said_ok" | "said_yes" | "said_no" => {
                let held = self.left();
                let r = asks::said(self.desk, id != "said_no", held)?;
                self.done(r);
                Ok(())
            }
            _ => Ok(()),
        }
    }
}
