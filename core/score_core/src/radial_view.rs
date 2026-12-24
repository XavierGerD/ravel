//! The radial note menu while it's open, held by the editor's state the core owns (docs/HOSTS.md
//! phase 7 step 3, the radial menu's group; was Score Editor.lua's PV.radial and its menu's page,
//! group and hover, PV.radial_update's state and PV.mouse_radial's decisions). The core keeps the
//! menu (radial.rs's: its arrangement), what each choice does (score_menus.rs opens it) and what it
//! shows (its page, the group chosen, what the mouse is over), where the press opened it and whether
//! the mouse has moved since; it decides the mouse while it's open: the page by the modifiers held
//! with the button (let go with it: the page that was being chosen), nothing under the mouse until it
//! moves, the choice made when the button is let go (left as the one item to pick: menu_item), the
//! menu closed when the score changed under it.

use serde_json::{json, Value};

use crate::editor::Editor;
use crate::radial::{self, Group, Hover, Menu, State};
use crate::render::Fonts;

/// the menu open: radial.rs's menu and state, what each group's choices do (as they were given: a group
/// of no choices, what it does itself), the press that opened it (where), moved since;
/// aim: where the mouse was last seen going;
/// at: the score as laid out and the window when it opened (mouse_acts.rs's window; none: not looked at)
#[derive(Clone, Debug)]
pub struct Radial { pub menu: Menu, pub acts: Vec<Vec<Value>>, pub state: State, pub x: f64, pub y: f64, pub moved: bool, pub aim: Option<Aim>, pub at: Option<(u64, f64, f64)> }

/// the mouse's way: where it was when last looked at (every few points: a shorter move has no sure
/// direction), when, and whether it was heading for the choices of the group chosen (radial.rs's towards)
#[derive(Clone, Copy, Debug)]
pub struct Aim { x: f64, y: f64, t: f64, heading: bool }
/// how far the mouse goes between two looks, in points, and how long it rests before the group it's over is
/// taken, in seconds
const LOOK: f64 = 3.0;
const REST: f64 = 0.15;

/// what the mouse did: the menu closed (the score changed under it), or let go of
/// (whether a choice was made, then the item to pick)
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act { None, Closed, Released(bool) }

fn hover_num(h: Hover) -> usize { match h { Hover::Group => 0, Hover::Choice(p) => p } }

impl Radial {
    fn value(&self) -> Value {
        let m = &self.menu;
        let s = &self.state;
        let mut v = json!({ "page": s.page, "x": m.x, "y": m.y, "scale": m.scale, "inner": m.inner, "middle": m.middle, "outer": m.outer,
                            "moved": self.moved });
        if let Some(g) = s.group { v["group"] = json!(g + 1) }
        if let (Some(_), Some(h)) = (s.group, s.hover) { v["hover"] = json!(hover_num(h)) }
        v
    }
    /// what the choice the mouse is over does (a group with choices, itself: nothing)
    fn choice(&self) -> Option<&Value> {
        let g = self.state.group?;
        let k = match self.state.hover? {
            Hover::Choice(p) => *self.menu.order[g].get(p.checked_sub(1)?)?,
            Hover::Group if self.menu.groups[g].children.is_none() => 0,
            Hover::Group => return None,
        };
        self.acts.get(g)?.get(k)
    }
    /// what it shows, and its groups as they're arranged: each page's (i: its number), with its choices in
    /// their order and its default, and the direction each is in (angle)
    fn arranged(&self) -> Value {
        let m = &self.menu;
        let group = |gi: usize| {
            let g: &Group = &m.groups[gi];
            let mut v = json!({ "i": gi + 1, "id": g.id, "label": g.label, "angle": m.group_angle(gi) });
            if let Some(c) = &g.children {
                v["children"] = m.order[gi].iter().enumerate()
                    .map(|(p, &k)| json!({ "id": c[k].id, "label": c[k].label, "angle": m.choice_angle(gi, p + 1) })).collect();
                if let Some(d) = m.default[gi] { v["default"] = json!(d) }
            }
            v
        };
        let mut v = self.value();
        v["pages"] = m.pages.iter().map(|p| p.iter().map(|&gi| group(gi)).collect::<Vec<_>>()).collect();
        v
    }
}

impl Editor {
    fn radial_changed(&mut self) { self.version += 1 }

    /// the menu opened (acts: what each group's choices do) where the right button was pressed, its page by
    /// the modifiers held then (Ctrl, Shift), nothing under the mouse yet
    pub fn open_radial(&mut self, menu: Menu, acts: Vec<Vec<Value>>, (x, y, ctrl, shift): (f64, f64, bool, bool)) {
        let page = radial::update(&menu, State { page: 1, group: None, hover: None }, x, y, ctrl, shift, false).page;
        self.radial = Some(Radial { menu, acts, state: State { page, group: None, hover: None }, x, y, moved: false, aim: None, at: None });
        self.radial_changed();
    }

    pub fn close_radial(&mut self) {
        if self.radial.take().is_some() { self.radial_changed() }
    }

    /// the mouse at x, y with Ctrl and Shift (radial.rs's update): its page, group and choice; now: the
    /// host's clock (none: the group under the mouse taken at once)
    fn update_radial(&mut self, x: f64, y: f64, ctrl: bool, shift: bool, now: Option<f64>) {
        let Some(r) = self.radial.as_mut() else { return };
        r.aim = now.map(|t| match r.aim {
            Some(a) if (x - a.x).hypot(y - a.y) < LOOK * r.menu.scale => Aim { heading: a.heading && t - a.t < REST, ..a },
            Some(a) => Aim { x, y, t, heading: r.state.group.is_some_and(|g| r.menu.towards(g, (a.x, a.y), (x, y))) },
            None => Aim { x, y, t, heading: false },
        });
        let s = radial::update(&r.menu, r.state, x, y, ctrl, shift, r.aim.is_some_and(|a| a.heading));
        if s != r.state { r.state = s; self.radial_changed() }
    }

    /// a frame's mouse while it's open (cap: gfx's; stale: the score, the window changed under it;
    /// ui: the scale): closed when stale; else its page by the modifiers held with the button (let
    /// go with it: the page being chosen), nothing under the mouse until it moves 4 points, the
    /// choice made when the button is let go (the menu closed); now: the host's clock
    pub fn radial_mouse(&mut self, cap: i64, mx: f64, my: f64, stale: bool, ui: f64, now: Option<f64>) -> Act {
        if self.radial.is_none() { return Act::None }
        if stale { self.close_radial(); return Act::Closed }
        let r = self.radial.as_ref().unwrap();
        let held = cap & 2 == 2;
        let page = r.state.page;
        let ctrl = held && cap & 4 == 4 || !held && page == 2;
        let shift = held && cap & 8 == 8 || !held && page == 3;
        let still = !r.moved && ((mx - r.x).abs() + (my - r.y).abs()) < 4.0 * ui;
        self.update_radial(mx, my, ctrl, shift, now);
        let r = self.radial.as_mut().unwrap();
        if still {
            if r.state.group.is_some() || r.state.hover.is_some() { r.state.group = None; r.state.hover = None; self.radial_changed() }
        } else if !r.moved {
            r.moved = true;
            self.radial_changed();
        }
        if !held {
            self.menu = self.radial.as_ref().and_then(Radial::choice).cloned().into_iter().collect();
            self.close_radial();
            return Act::Released(!self.menu.is_empty());
        }
        Act::None
    }

    /// the menu drawn (radial.rs's draw: shapes; none open: none)
    pub fn draw_radial(&self, fonts: &dyn Fonts) -> Vec<Value> { self.radial.as_ref().map_or(vec![], |r| radial::draw(&r.menu, r.state, fonts)) }

    /// as the script reads it: { page, group, hover, x, y, scale, inner, middle, outer, moved }
    pub fn radial_value(&self) -> Option<Value> { self.radial.as_ref().map(Radial::value) }

    /// a call (ScoreCore_EditorRadial): op "close", "menu" (the tests': what it shows and its groups as
    /// arranged, radial_value and pages; none open: {})
    pub fn radial_call(&mut self, op: &Value) -> Result<Value, String> {
        Ok(match op.get("op").and_then(Value::as_str).unwrap_or("") {
            "close" => { self.close_radial(); json!({}) }
            "menu" => self.radial.as_ref().map_or_else(|| json!({}), Radial::arranged),
            other => return Err(format!("radial: no op {other:?}")),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::radial::{Bounds, Entry};
    use crate::render::MockFonts;

    /// Dynamic (pp, ff) and Delete, opened at 400, 300 (Ctrl held or not)
    fn open(e: &mut Editor, ctrl: bool) {
        let named = |l: &str| Entry { id: Some(l.into()), label: l.into() };
        let groups = vec![Group { id: Some("Dynamic".into()), label: "Dynamic".into(), children: Some(vec![named("pp"), named("ff")]) },
                          Group { id: Some("Delete".into()), label: "Delete".into(), children: None }];
        let menu = Menu::open(groups, 400.0, 300.0, Some(1.0), Bounds { left: 0.0, top: 0.0, right: 800.0, bottom: 600.0 });
        e.open_radial(menu, vec![vec![json!("pp"), json!("ff")], vec![json!("delete")]], (400.0, 300.0, ctrl, false));
    }

    #[test]
    fn opened_aimed_and_chosen() {
        let mut e = Editor::default();
        open(&mut e, false);
        let a = e.radial_call(&json!({ "op": "menu" })).unwrap();
        assert_eq!((&a["pages"][0][0]["label"], &a["pages"][0][0]["default"], &a["pages"][2][0]["label"]), (&json!("Dynamic"), &json!(2), &json!("Delete")));
        let (x, y, inner, middle, outer) = { let m = &e.radial.as_ref().unwrap().menu; (m.x, m.y, m.inner, m.middle, m.outer) };
        assert_eq!(e.radial_mouse(2, x + 1.0, y, false, 1.0, None), Act::None);
        assert!(e.radial.as_ref().unwrap().state.group.is_none() && !e.radial.as_ref().unwrap().moved, "not moved yet: nothing under it");
        let r = (inner + middle) / 2.0;
        e.radial_mouse(2, x, y - r, false, 1.0, None);
        let v = e.radial_value().unwrap();
        assert_eq!((v["group"].clone(), v["moved"].clone()), (json!(1), json!(true)), "aimed at Dynamic (straight up)");
        e.radial_mouse(2, x - 10.0, y - (middle + outer) / 2.0, false, 1.0, None);
        assert_eq!(e.radial_value().unwrap()["hover"], 1, "its first choice under the mouse");
        assert_eq!(e.radial_mouse(0, x - 10.0, y - (middle + outer) / 2.0, false, 1.0, None), Act::Released(true));
        assert!(e.radial.is_none() && e.menu == [json!("pp")], "closed, that choice left to pick");
        open(&mut e, false);
        e.radial_mouse(10, x, y - r, false, 1.0, None);
        assert_eq!((e.radial_mouse(0, x, y - r, false, 1.0, None), e.menu.clone()), (Act::Released(true), vec![json!("delete")]), "Shift's page: a choice of its own");
        open(&mut e, false);
        assert_eq!((e.radial_mouse(0, x + 50.0, y + 500.0, false, 1.0, None), e.menu.len()), (Act::Released(false), 0), "let go elsewhere: nothing");
    }

    #[test]
    fn another_group_crossed_on_the_way() {
        let mut e = Editor::default();
        let named = |l: &str| Entry { id: Some(l.into()), label: l.into() };
        let of = |id: &str, n: usize| Group { id: Some(id.into()), label: id.into(), children: Some((0..n).map(|k| named(&k.to_string())).collect()) };
        let groups = vec![of("Dynamic", 7), of("Stem", 3), of("Technique", 3), of("Articulation", 3), of("Alterations", 3)];
        let b = Bounds { left: 0.0, top: 0.0, right: 800.0, bottom: 600.0 };
        let menu = Menu::open(groups, 400.0, 300.0, Some(1.0), b);
        let acts = [7, 3, 3, 3, 3].iter().map(|&n| (0..n).map(|k| json!(k)).collect()).collect();
        e.open_radial(menu, acts, (400.0, 300.0, false, false));
        let mut go = |x: f64, y: f64, t: f64| { e.radial_mouse(2, x, y, false, 1.0, Some(t)); let s = e.radial.as_ref().unwrap().state; (s.group, s.hover.is_some()) };
        assert_eq!(go(400.0, 255.0, 0.0), (Some(0), true));
        go(420.0, 252.0, 0.03);
        assert_eq!(go(445.0, 262.0, 0.06), (Some(0), false), "over Stem, on the way out: Dynamic kept, nothing under the mouse");
        assert_eq!(go(446.0, 262.0, 0.1), (Some(0), false), "slowly on");
        assert_eq!(go(446.0, 262.0, 0.3), (Some(1), true), "at rest there: Stem");
    }

    #[test]
    fn its_pages_and_closing() {
        let mut e = Editor::default();
        open(&mut e, true);
        assert_eq!(e.radial.as_ref().unwrap().state.page, 2, "Ctrl held as it opened");
        e.radial_mouse(2 | 8, 450.0, 300.0, false, 1.0, None);
        assert_eq!(e.radial.as_ref().unwrap().state.page, 3, "Shift held with the button");
        e.radial_mouse(2, 450.0, 300.0, false, 1.0, None);
        assert_eq!(e.radial.as_ref().unwrap().state.page, 1);
        assert!(!e.draw_radial(&MockFonts).is_empty());
        assert_eq!(e.radial_mouse(2, 450.0, 300.0, true, 1.0, None), Act::Closed);
        assert!(e.radial.is_none() && e.draw_radial(&MockFonts).is_empty());
    }
}
