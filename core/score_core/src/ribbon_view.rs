//! The ribbon toolbar's state, held by the editor's state the core owns (docs/HOSTS.md phase 7
//! step 3, the ribbon's group; was Score Editor.lua's st.ribbon_tab, read from and saved to the
//! user's settings there, and the ribbon's boxes kept in st.buttons). The core keeps the tab shown (the
//! user's setting "ribbon_tab", Layout to start with), where the ribbon's tabs and buttons were drawn and
//! its height, and its drawing (the same frame: the same text, not laid out again); it lays the ribbon out
//! (ribbon.rs's bar), records it with the window's drawing (above.rs) and decides a press on a tab (that
//! tab shown, saved). The items' state each frame and what a press on one does: tab_menus.rs.

use serde_json::{json, Value};

use crate::editor::{Editor, SECTION};
use crate::menus;
use crate::paint::recorded;
use crate::render::Fonts;
use crate::ribbon::{self, Bar, Frame, Press, State, ICON_FONT};
use score_host::Host;

/// a tab or a button where it was drawn: its id (tabs as "tab:<id>"), x, y, w, h
#[derive(Clone, Debug, PartialEq)]
pub struct Boxed { pub id: String, pub x: f64, pub y: f64, pub w: f64, pub h: f64 }

/// the ribbon as last drawn: its height and boxes, and its state then with its drawing as text
#[derive(Clone, Debug, Default)]
pub struct Ribbon { pub h: f64, pub boxes: Vec<Boxed>, last: Option<(String, String)> }

impl PartialEq for Ribbon {
    fn eq(&self, o: &Ribbon) -> bool { self.h == o.h && self.boxes == o.boxes }
}

/// the tab a new editor shows: the user's saved one, else Layout
pub fn saved_tab(h: &dyn Host) -> String {
    h.setting_get(SECTION, "ribbon_tab").filter(|t| !t.is_empty()).unwrap_or_else(|| "layout".into())
}

/// ribbon.rs's frame in an editor's window (op: the window, view, and the mouse in it, mx, my; what the items'
/// state and the first row's go in: tab_menus.rs's fill). Its icons where their font is there (without it
/// each would be an empty box), the music's too
pub fn frame(op: &Value, fonts: &dyn Fonts) -> Value {
    let v = &op["view"];
    let n = |x: &Value, d: f64| x.as_f64().unwrap_or(d);
    let (mx, my, w) = (n(&op["mx"], -1.0), n(&op["my"], -1.0), n(&v["w"], 0.0));
    let over = my < n(&v["toolbar"], 0.0) && mx >= 0.0 && mx < w;                        // (elsewhere: no hover to draw)
    json!({ "w": w, "scale": n(&v["ui"], 1.0), "icons": fonts.has(ICON_FONT), "music": fonts.has("Leland"),
            "mouse": if over { json!({ "x": mx, "y": my }) } else { json!({ "x": -1, "y": -1 }) },
            "row": { "docked": v["docked"] == true } })
}

impl Editor {
    /// the tab shown (saved as the user's setting when a host is given)
    pub fn set_ribbon_tab(&mut self, tab: &str, h: Option<&dyn Host>) {
        if self.ribbon_tab != tab {
            self.ribbon_tab = tab.into();
            self.version += 1;
        }
        if let Some(h) = h { h.setting_set(SECTION, "ribbon_tab", tab); }
    }

    /// the ribbon laid out in a state (frame's, the items' put in), its height and boxes kept. (Its own drawing:
    /// nothing more to show for it. Its height, when it changed, is the window's toolbar's: frame.rs)
    fn lay_ribbon(&mut self, state: &Value, fonts: &dyn Fonts) -> (Frame, State, Bar) {
        let (mut f, s) = (Frame::from_json(state), State::from_json(state));
        f.set_tab(&self.ribbon_tab);
        let b = ribbon::bar(&f, &s, fonts);
        self.ribbon.h = b.h;
        self.ribbon.boxes = b.boxes.iter().map(|x| Boxed { id: x.hit.id(), x: x.x, y: x.y, w: x.w, h: x.h }).collect();
        (f, s, b)
    }

    /// the ribbon at this frame (state: frame's, the items' put in), recorded at the window's pixels (the
    /// same as the last one: its text again)
    pub fn draw_ribbon(&mut self, state: &Value, fonts: &dyn Fonts) -> Result<&str, String> {
        let key = format!("{}{state}", self.ribbon_tab);
        if self.ribbon.last.as_ref().is_none_or(|l| l.0 != key) {
            let (f, _, b) = self.lay_ribbon(state, fonts);
            self.ribbon.last = Some((key, recorded(&b.draw, 0.0, 0.0, f.w, b.h)?));
        }
        Ok(self.ribbon.last.as_ref().map_or("", |l| &l.1))
    }

    /// a call (ScoreCore_EditorRibbon): op "click" (click: "left", "right"; state: frame's, with every tab's
    /// items): a press on a tab: that tab shown and saved (drawn with it next frame), {}; on anything else,
    /// { event }: { menu, x, y } (a menu to pick from, there), or {} (one thing to do: the item 1 of none
    /// shown); what's picked, menu_item does (score_menus.rs). "tab" (tab): that tab shown, saved. "frame"
    /// (the tests'): { h, hint, tab, boxes = { { id, x, y, w, h } } }
    pub fn ribbon_call(&mut self, op: &Value, state: &Value, h: Option<&dyn Host>, fonts: &dyn Fonts) -> Result<Value, String> {
        let t = |k: &str| op.get(k).and_then(Value::as_str);
        Ok(match t("op").unwrap_or("") {
            "frame" => {
                let (f, _, b) = self.lay_ribbon(state, fonts);
                let boxes: Vec<Value> = self.ribbon.boxes.iter().map(|b| json!({ "id": b.id, "x": b.x, "y": b.y, "w": b.w, "h": b.h })).collect();
                json!({ "h": b.h, "hint": b.hint, "tab": f.tab, "boxes": boxes })
            }
            "click" => {
                let (mut f, s, b) = self.lay_ribbon(state, fonts);
                f.click = Some(t("click").ok_or("ribbon: a click of no button")?.to_string());
                match ribbon::press(&f, &s, &b) {
                    None => json!({}),
                    Some(Press::Tab(tab)) => { self.set_ribbon_tab(&tab, h); json!({}) }
                    Some(Press::Do(act)) => { self.menu = vec![act]; json!({ "event": {} }) }
                    Some(Press::Menu { x, y, items }) => {
                        let (text, acts) = menus::shown(&items);
                        self.menu = acts;
                        json!({ "event": { "menu": text, "x": x, "y": y } })
                    }
                }
            }
            "tab" => { self.set_ribbon_tab(t("tab").ok_or("ribbon: no tab")?, h); json!({}) }
            other => return Err(format!("ribbon: no op {other:?}")),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::MockFonts;

    fn state(mx: f64, my: f64) -> Value { frame(&json!({ "mx": mx, "my": my, "view": { "w": 1400, "h": 800, "ui": 1, "toolbar": 94 } }), &MockFonts) }

    #[test]
    fn drawn_kept_and_a_tab_pressed() {
        let mut e = Editor::default();
        assert_eq!(e.ribbon_tab, "layout");
        let text = e.draw_ribbon(&state(-1.0, -1.0), &MockFonts).unwrap().to_string();
        assert!(text.starts_with("K 0.000 0.000 1400.000 94.000\nC ") && text.ends_with("U\n"), "kept to its place: {text}");
        assert!(e.ribbon.h == 94.0 && e.ribbon.boxes.iter().any(|b| b.id == "tab:view"));
        let (v, last) = (e.version, e.ribbon.last.clone());
        assert_eq!(e.draw_ribbon(&state(700.0, 300.0), &MockFonts).unwrap(), text, "the mouse elsewhere: the same");
        assert_eq!((e.version, &e.ribbon.last), (v, &last), "nothing changed");
        let view = e.ribbon.boxes.iter().find(|b| b.id == "tab:view").unwrap().clone();
        let at = state(view.x + 2.0, view.y + 2.0);
        let press = |e: &mut Editor, click: &str, at: &Value| e.ribbon_call(&json!({ "op": "click", "click": click }), at, None, &MockFonts).unwrap();
        let r = press(&mut e, "left", &at);
        assert_eq!((r.get("event"), e.ribbon_tab.as_str()), (None, "view"), "the tab pressed shown");
        assert_ne!(e.draw_ribbon(&at, &MockFonts).unwrap(), text, "drawn with it");
        let r = press(&mut e, "right", &at);
        assert!(r["event"]["menu"].as_str().unwrap().starts_with("Radial note menu"), "a right-click: its menu");
        assert_eq!((e.menu[1].clone(), e.ribbon_tab.as_str()), (json!({ "act": "switch", "name": "palette" }), "view"), "what each item does, the tab kept");
        let play = e.ribbon.boxes.iter().find(|b| b.id == "t_play").unwrap().clone();
        let r = press(&mut e, "left", &state(play.x + 2.0, play.y + 2.0));
        assert_eq!((r["event"].clone(), e.menu.clone()), (json!({}), vec![json!({ "act": "own", "run": "t_play" })]), "a button: what it does left to pick");
        let r = e.ribbon_call(&json!({ "op": "frame" }), &state(-1.0, -1.0), None, &MockFonts).unwrap();
        assert!(r["tab"] == "view" && r["boxes"].as_array().unwrap().len() == e.ribbon.boxes.len());
    }

    #[test]
    fn its_window_and_the_mouse_over_it() {
        let f = |mx: f64, my: f64| frame(&json!({ "mx": mx, "my": my, "view": { "w": 900, "ui": 1.5, "toolbar": 141, "docked": true } }), &MockFonts);
        assert_eq!(f(20.0, 140.0)["mouse"], json!({ "x": 20.0, "y": 140.0 }));
        assert_eq!([f(20.0, 141.0), f(900.0, 20.0), f(-3.0, 20.0)].map(|f| f["mouse"]["x"].clone()), [json!(-1), json!(-1), json!(-1)]);
        let s = f(0.0, 0.0);
        assert!(s["row"]["docked"] == true && s["scale"] == 1.5 && s["icons"] == true);
    }
}
