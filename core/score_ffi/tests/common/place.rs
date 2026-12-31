//! Where the score's things are in the window, worked out from its layout and its pages, for the tests to point at.
use super::*;

/// the score laid out, as it's asked of the core once
pub struct Placed { pub lay: Value, pub pages: Value, pub st: Value, pub view: Value, pub sp: f64 }
impl Session {
    pub fn placed(&self) -> Placed {
        let (lay, pages, st, view) = (self.layout(), self.pages(), self.st(), self.view());
        Placed { sp: num(&st["sp"]), lay, pages, st, view }
    }
    /// a point in bar b (from 1) on a staff (from 1): `at` of the way along it, dy spaces under the staff's top line
    pub fn bar_point_at(&self, b: usize, at: f64, staff: usize, dy: f64) -> P {
        let p = self.placed();
        let m = &p.lay["measures"][b - 1];
        p.screen(num(&m["x"]) + num(&m["w"]) * at, num(&p.lay["staves"][staff - 1]["top"]) + dy)
    }
    pub fn bar_point(&self, b: usize) -> P { self.bar_point_at(b, 0.75, 1, 2.0) }
    /// the noteheads drawn, in reading order: their middles
    pub fn heads(&self) -> Vec<P> {
        self.idle(2);
        let heads = self.ops().iter().filter(|o| o.is_head()).map(|o| o.center()).collect();
        self.reading_order(heads)
    }
    pub fn reading_order(&self, pts: Vec<P>) -> Vec<P> {
        let p = self.placed();
        let mut v: Vec<(usize, P)> = pts.into_iter().map(|q| (p.system_at(q), q)).collect();
        v.sort_by(|a, b| a.0.cmp(&b.0).then(a.1 .0.total_cmp(&b.1 .0)).then(a.1 .1.total_cmp(&b.1 .1)));
        v.into_iter().map(|q| q.1).collect()
    }
    /// each staff's top line, on the first line of bars
    pub fn staff_tops(&self) -> Vec<f64> {
        let p = self.placed();
        let x = p.lay["measures"][0]["x"].as_f64().unwrap_or(0.0) + 1.0;
        list(&p.lay["staves"]).iter().map(|s| p.screen(x, num(&s["top"])).1).collect()
    }
    /// a height between staff i (from 1) and the next
    pub fn staff_cut(&self, i: usize) -> f64 { let t = self.staff_tops(); (t[i - 1] + 4.0 * num(&self.st()["sp"]) + t[i]) / 2.0 }
    /// a place on the first line's names, left of its music
    pub fn names_x(&self) -> f64 { let p = self.placed(); p.system_rect(&p.pages["systems"][0]).0 + 4.0 }
    /// a marking's middle in the window
    pub fn mark_center(&self, m: &Value) -> P {
        let v = |k: &str| num(&m[k]);
        self.placed().mark_screen(m, (v("x1") + v("x2")) / 2.0, (v("y1") + v("y2")) / 2.0)
    }
    /// a note of the score's (`find`'s) as it's drawn: its head's middle
    pub fn hit_center(&self, n: &Value) -> P { self.mark_center(n) }
    /// a place on a staff (from 1), on its middle line, between the first two notes it has on a line of the page (from 1)
    pub fn staff_spot(&self, line: usize, staff: usize) -> P {
        let p = self.placed();
        let sy = &p.systems()[line - 1];
        let mut xs: Vec<f64> = self.find(json!({})).iter().filter(|h| h["staff"] == staff).map(|h| (num(&h["x1"]) + num(&h["x2"])) / 2.0).filter(|&x| x >= num(&sy["xa"]) && x < num(&sy["xb"])).collect();
        xs.sort_by(f64::total_cmp);
        xs.dedup();
        let r = p.system_rect(sy);
        (r.4 + (xs[0] + xs[1]) / 2.0 * p.sp, r.5 + (num(&p.lay["staves"][staff - 1]["top"]) + 2.0 - p.staff_dy(sy, staff).unwrap()) * p.sp)
    }

    // ---- the ribbon ----

    pub fn ribbon_boxes(&self) -> Vec<Value> {
        let (mx, my) = self.win(|w| (w.mx, w.my));
        let view = self.view();
        list(&call!(ScoreCore_EditorRibbon, json!({ "id": self.id, "op": "frame", "mx": mx, "my": my, "view": view }))["boxes"])
    }
    /// a button's middle, or a tab's ("tab:score"), None when it isn't on the tab shown
    pub fn button(&self, id: &str) -> Option<P> {
        self.ribbon_boxes().iter().find(|b| b["id"] == id).map(|b| (num(&b["x"]) + num(&b["w"]) / 2.0, num(&b["y"]) + num(&b["h"]) / 2.0))
    }
    pub fn tab(&self, tab: &str) { call!(ScoreCore_EditorRibbon, json!({ "id": self.id, "op": "tab", "tab": tab })); }
    /// a button pressed as the user does (its tab shown for it, then the one that was)
    pub fn press(&self, name: &str) {
        let (was, mouse) = (str_of(&self.st()["ribbon_tab"]), self.win(|w| (w.mx, w.my)));
        let at = [was.as_str(), "view", "score", "layout", "filter", "midi"].into_iter().find_map(|t| { self.tab(t); self.button(name) }).unwrap_or_else(|| panic!("no {name} on the ribbon"));
        self.press_at(at, LMB);
        self.tab(&was);
        self.win(|w| (w.mx, w.my) = mouse);
    }
    /// a tab's menu (a right-click on it), an item picked
    pub fn tab_menu(&self, tab: &str, pick: impl Into<Pick>) {
        let mouse = self.win(|w| (w.mx, w.my));
        self.win(|w| w.menu = pick.into());
        self.press_at(self.button(&format!("tab:{tab}")).unwrap(), RMB);
        self.win(|w| { w.menu = Pick::None; (w.mx, w.my) = mouse });
    }
    /// Settings opened from the View tab's menu, unless it's open
    pub fn settings(&self) { if self.st()["settings"].is_null() { self.tab_menu("view", "Settings"); self.idle(2) } }
    /// ...an item of it clicked: a setting's name, or "shortcuts" (the Shortcuts panel in its place)
    pub fn settings_click(&self, item: &str) {
        self.settings();
        let st = self.st()["settings"].clone();
        let row = list(&st["items"]).iter().position(|i| i == item).unwrap_or_else(|| panic!("no {item} in Settings: {st}")) as u64 + 1;
        let c = list(&st["cells"]).into_iter().find(|c| c["row"] == row).unwrap_or_else(|| panic!("{item}: not to be clicked"));
        self.click((num(&c["x"]) + num(&c["w"]) / 2.0, num(&c["y"]) + num(&c["h"]) / 2.0));
    }
    fn press_at(&self, at: P, cap: i64) {
        for cap in [cap, 0] { self.win(|w| (w.mx, w.my, w.cap) = (at.0, at.1, cap)); self.ask(json!({ "op": "mouse" }), true); }
    }
}

impl Placed {
    fn px(&self, v: f64) -> f64 { (v * num(&self.view["ui"]) + 0.5).floor() }
    /// the first page's left edge and the pages' top; pixels a mm
    pub fn origin(&self) -> (f64, f64, f64) {
        let (v, mm) = (|k: &str| num(&self.view[k]), self.sp / num(&self.pages["space"]));
        let count = num(&self.pages["count"]);
        let row = count * 210.0 * mm + (count - 1.0) * self.px(24.0);
        (v("gutter") + self.px(20.0).max((v("w") - v("gutter") - row) / 2.0) - num(&self.st["scroll_x"]), v("toolbar") + self.px(20.0) - num(&self.st["scroll_y"]), mm)
    }
    pub fn systems(&self) -> Vec<Value> { list(&self.pages["systems"]) }
    /// a line's band x, y, w, h, and where the score's origin falls for it
    pub fn system_rect(&self, sy: &Value) -> (f64, f64, f64, f64, f64, f64) {
        let (left, top, mm) = self.origin();
        let or0 = |v: &Value| v.as_f64().unwrap_or(0.0);
        let x = left + (num(&sy["page"]) - 1.0) * (210.0 * mm + self.px(24.0)) + 12.0 * mm;
        let y = top + 12.0 * mm + num(&sy["y"]) * self.sp;
        let content = (or0(&sy["names_w"]) + num(&self.lay["left"]) + or0(&sy["header"]["width"])) * self.sp;
        (x, y, (210.0 - 24.0) * mm, sy["h"].as_f64().unwrap_or_else(|| num(&self.lay["height"])) * self.sp, x + content - num(&sy["xa"]) * self.sp, y)
    }
    /// the line showing score x
    pub fn system_of(&self, x: f64) -> Value { let l = self.systems(); l.iter().find(|s| x < num(&s["xb"])).unwrap_or(l.last().unwrap()).clone() }
    /// the line a point of the window is on, from 1 (0: none)
    pub fn system_at(&self, (x, y): P) -> usize {
        let m = 4.0 * self.sp;
        self.systems().iter().position(|s| { let r = self.system_rect(s); x >= r.0 - m && x <= r.0 + r.2 + m && y >= r.1 - m && y <= r.1 + r.3 + m }).map_or(0, |i| i + 1)
    }
    /// how far down its line a height of the score is drawn (staves hidden, or moved by hand)
    fn folded(sy: &Value, y: f64) -> f64 {
        let bands = list(&sy["bands"]);
        let Some(last) = bands.last() else { return y };
        match bands.iter().find(|b| y < num(&b["y2"])) { Some(b) => y.max(num(&b["y1"])) - num(&b["dy"]), None => num(&last["y2"]) - num(&last["dy"]) }
    }
    /// a point of the score in the window
    pub fn screen(&self, x: f64, y: f64) -> P {
        let sy = self.system_of(x);
        let r = self.system_rect(&sy);
        (r.4 + x * self.sp, r.5 + Self::folded(&sy, y) * self.sp)
    }
    /// how far up staff i (from 1) is drawn on a line (None: hidden)
    pub fn staff_dy(&self, sy: &Value, i: usize) -> Option<f64> {
        let bands = list(&sy["bands"]);
        if bands.is_empty() { return Some(0.0) }
        let hidden = &sy["hidden"];
        if hidden[i.to_string()] == true || hidden[i - 1] == true { return None }
        let top = num(&self.lay["staves"][i - 1]["top"]);
        Some(num(&bands.iter().find(|b| top + 2.0 < num(&b["y2"])).unwrap_or(bands.last().unwrap())["dy"]))
    }
    /// a point of a marking's: moved with its staff
    pub fn mark_screen(&self, m: &Value, x: f64, y: f64) -> P {
        let sy = self.system_of(x);
        let r = self.system_rect(&sy);
        let up = match m["staff"].as_u64() { Some(i) if m["kind"] != "tempo" => self.staff_dy(&sy, i as usize).unwrap_or(0.0), _ => 0.0 };
        (r.4 + x * self.sp, r.5 + (y - up) * self.sp)
    }
    /// where a line draws what's across its staves (a beam): staff i's dy from its top to its foot, in between from
    /// one shown staff's to the next's (render.rs's Fold)
    pub fn across(&self, sy: &Value, y: f64) -> f64 {
        let staves = list(&self.lay["staves"]);
        let (mut ax, mut ad) = (vec![num(&staves[0]["top"]) - 0.25], vec![0.0]);
        for (i, st) in staves.iter().enumerate() {
            let Some(d) = self.staff_dy(sy, i + 1) else { continue };
            let top = num(&st["top"]);
            ax.extend([top - 0.25, top + 4.25]);
            ad.extend([d, d]);
        }
        if y <= ax[0] { return ad[0] }
        (1..ax.len()).find(|&k| y < ax[k]).map_or(*ad.last().unwrap(), |k| ad[k - 1] + (ad[k] - ad[k - 1]) * (y - ax[k - 1]) / (ax[k] - ax[k - 1]))
    }
    /// a point of a beam's or a flag's as it's drawn, with this staff (from 1; its notes all crossed: the other one),
    /// at t of the way along a beam across the staves (its bm)
    pub fn beam_screen(&self, m: &Value, staff: usize, x: f64, y: f64, t: f64) -> P {
        let sy = self.system_of(x);
        let r = self.system_rect(&sy);
        let up = if m["bm"].is_null() { self.staff_dy(&sy, staff).unwrap_or(0.0) } else {
            let (a, b) = (self.across(&sy, num(&m["bm"][0])), self.across(&sy, num(&m["bm"][1])));
            a + (b - a) * t
        };
        (r.4 + x * self.sp, r.5 + (y - up) * self.sp)
    }
}
impl Session {
    /// the staff a beam or flag is drawn with (from 1): those whose notes all cross, the other one
    pub fn drawn_staff(&self, m: &Value) -> usize {
        let staff = num(&m["staff"]) as usize;
        if !m["bm"].is_null() { return staff }
        let first = self.find(json!({ "staff": staff, "tick": m["tick"] })).into_iter().next();
        (staff as i64 + first.map_or(0, |h| h["ev"]["cross"].as_i64().unwrap_or(0))) as usize
    }
    /// a beam's or flag's end (from 1) in the window, as it's drawn
    pub fn anchor_screen(&self, m: &Value, k: usize) -> P {
        let a: Vec<f64> = list(&m["anchors"]).iter().map(num).collect();
        self.placed().beam_screen(m, self.drawn_staff(m), a[2 * k - 2], a[2 * k - 1], (k - 1) as f64 / ((a.len() / 2).max(2) - 1) as f64)
    }
    /// its middle, where it's hit, as it's drawn
    pub fn beam_middle(&self, m: &Value) -> P {
        let h: Vec<f64> = list(&m["hit"]).iter().map(num).collect();
        let (x, y) = if h.len() == 4 { ((h[0] + h[2]) / 2.0, (h[1] + h[3]) / 2.0) } else { ((num(&m["x1"]) + num(&m["x2"])) / 2.0, (num(&m["y1"]) + num(&m["y2"])) / 2.0) };
        self.placed().beam_screen(m, self.drawn_staff(m), x, y, 0.5)
    }
}
/// the staves a line hides (from 1)
pub fn hidden(sy: &Value) -> Vec<usize> {
    match &sy["hidden"] {
        Value::Object(m) => { let mut l: Vec<usize> = m.iter().filter(|e| e.1 == true).map(|e| e.0.parse().unwrap()).collect(); l.sort(); l }
        Value::Array(a) => a.iter().enumerate().filter(|e| e.1 == true).map(|e| e.0 + 1).collect(),
        _ => vec![],
    }
}
