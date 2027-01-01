//! The mouse (was Score Editor.lua's): what a press, a drag, a release, the wheel and a right
//! press do, by the editor's state. An op has the mouse (where it is, gfx.mouse_cap: 1 left, 2 right, 4
//! Ctrl, 8 Shift, 16 Alt, 64 middle), the toolbar's and palette's sizes and the window as the pages are in
//! it (view); what's under the mouse is under.rs's. The
//! answer is what to run, as acts: a name and its arguments, with the kind of drag a press starts, whether
//! a drag moved; a click's and a menu's facts are those its act takes (select_acts.rs, score_menus.rs).
//! mouse_acts.rs runs them, press_view.rs the drag's and the release's.

use std::collections::BTreeMap;

use score_host::Host;
use serde_json::{json, Value};

use crate::editor::{Editor, Field::Num, Window};
use crate::layout::Layout;
use crate::model::Staff;
use crate::pages::Pages;
use crate::profiles::Value as V;
use crate::scroll;
use crate::select_acts::{mark_spot, span_before};
use crate::under::Under;

fn obj(fields: Vec<(&str, V)>) -> V {
    V::Object(fields.into_iter().map(|(k, v)| (k.as_bytes().to_vec(), v)).collect::<BTreeMap<_, _>>())
}
fn s(x: &str) -> V { V::Str(x.as_bytes().to_vec()) }
fn act(name: &str, args: Vec<V>) -> V {
    let mut v = vec![s(name)];
    v.extend(args);
    V::Array(v)
}
fn none() -> V { act("none", vec![]) }
/// an act of the core's with its facts
fn with(name: &str, facts: Value) -> V { act(name, vec![lua_of(&facts)]) }

fn num(v: &Value, k: &str) -> f64 { v.get(k).and_then(Value::as_f64).unwrap_or(0.0) }
fn int(v: &Value, k: &str) -> i64 {
    v.get(k).and_then(|x| x.as_i64().or_else(|| x.as_f64().map(|f| f as i64))).unwrap_or(0)
}
fn flag(v: &Value, k: &str) -> bool { v.get(k).map(truthy).unwrap_or(false) }
fn text<'a>(v: &'a Value, k: &str) -> Option<&'a str> { v.get(k).and_then(Value::as_str) }
/// Lua's truth: all but nil and false
fn truthy(v: &Value) -> bool { !matches!(v, Value::Null | Value::Bool(false)) }
/// a number as Lua's math.floor gives it: an integer where one fits
fn floor(x: f64) -> V {
    let f = x.floor();
    if f >= -9.2e18 && f <= 9.2e18 { V::Int(f as i64) } else { V::Float(f) }
}
/// px(v) (the UI's scale): math.floor(v * UI + 0.5)
fn px(v: f64, ui: f64) -> f64 { (v * ui + 0.5).floor() }

/// a JSON value as the Lua value it came from
pub(crate) fn lua_of(v: &Value) -> V {
    match v {
        Value::Null => V::Bool(false),
        Value::Bool(b) => V::Bool(*b),
        Value::Number(n) => n.as_i64().map(V::Int).unwrap_or_else(|| V::Float(n.as_f64().unwrap_or(0.0))),
        Value::String(t) => s(t),
        Value::Array(a) => V::Array(a.iter().map(lua_of).collect()),
        Value::Object(m) => V::Object(m.iter().map(|(k, x)| (k.as_bytes().to_vec(), lua_of(x))).collect()),
    }
}

/// a barline's facts (i: the repeat sign there, if it has one)
fn at_barline(u: &Under, m: i64, staff: usize, start: bool) -> Value {
    let mut v = json!({ "m": m, "staff": staff });
    if start { v["start"] = json!(true); return v }       // (a line's first: its system's barline, dragged only)
    if let Some(i) = u.mark().filter(|&i| u.lay.marks[i].kind == "repeat") { v["i"] = json!(i + 1) }
    v
}

/// A left or middle press (u: what's under it, none: no score there): { kind (the drag it starts), act }
fn press(op: &Value, ed: &Editor, u: Option<&Under>) -> V {
    let (mx, my, cap) = (num(op, "mx"), num(op, "my"), int(op, "cap"));
    let (left, middle) = (cap & 1 == 1, cap & 64 == 64);
    let (shift, ctrl, alt) = (cap & 8 == 8, cap & 4 == 4, cap & 16 == 16);
    let answer = |kind: &str, a: V| obj(vec![("kind", s(kind)), ("act", a)]);
    // a banner's button (the last one there), the toolbar, the palette, the gutter
    if let Some((id, _)) = ed.banner.iter().rfind(|(_, b)| b.inside(mx, my)) {
        return answer("banner", if left { act("banner", vec![s(id)]) } else { none() });
    }
    if my < num(op, "toolbar_h") {
        return answer("toolbar", if left { act("ribbon", vec![]) } else { none() });
    }
    if ed.palette && mx < num(op, "palette_w") {
        return answer("palette", if left { act("palette", vec![]) } else { none() });
    }
    if let Some(b) = u.filter(|_| left && !alt).and_then(Under::scrollbar) { return answer(b.kind(), act("scrollbar", vec![])) }
    if let Some(si) = u.filter(|_| left).and_then(Under::lane_picker) { return answer("gutter", with("lane_menu", json!({ "staff": si }))) }
    if let Some(si) = u.filter(|_| left).and_then(Under::midi_name) { return answer("gutter", with("midi_lane", json!({ "staff": si }))) }
    // (a line's first barline, just left of it: where the names end)
    if let Some((m, staff, true)) = u.filter(|_| left && !alt && !middle && !ed.input).and_then(Under::barline_near) {
        return answer("barline", with("click_barline", at_barline(u.unwrap(), m, staff, true)));
    }
    if u.is_some_and(|u| mx < u.names_end()) { return answer("gutter", none()) }
    // the selected marking's handles: a hairpin's ends, an anchor (a beam's end, a flag's stem tip),
    // a slur's pins
    if let Some(u) = u.filter(|_| left && !alt) {
        if let Some(k) = u.hairpin_end() { return answer("hairpin_pin", act("hairpin_pin", vec![V::Int(k as i64)])) }
        if let Some(k) = u.anchor() {
            let end = if u.selected().is_some_and(|m| m.kind == "beam") { V::Int(k as i64) } else { V::Bool(false) };
            return answer("mark", act("lift", vec![end]));
        }
        if let Some(k) = u.slur_pin() {                // (an end pin: the control point next to it moves with it)
            let moves = match k { 1 => vec![1, 2], 4 => vec![4, 3], k => vec![k as i64] };
            return answer("slur_pin", act("slur_pin", vec![V::Array(moves.into_iter().map(V::Int).collect())]));
        }
    }
    let Some(u) = u.filter(|_| !middle && !alt) else { return answer("pan", none()) };
    // a velocity's bar in a MIDI lane: its note picked as its head would be, its velocity dragged up or down
    if let Some(i) = u.lane_note() {
        let how = if ctrl { "toggle" } else if shift { "add" } else if !u.note_selected(i) { "only" } else { "none" };
        return answer("velocity", with("click_note", json!({ "i": i + 1, "piece": !(shift || ctrl), "how": how, "anchor": true })));
    }
    // a controller's point in a MIDI lane: its value dragged up or down
    if let Some((si, k)) = u.lane_point() {
        return answer("cc_point", with("cc_point", json!({ "staff": si, "k": k })));
    }
    // elsewhere in a lane: a curve drawn across it, from here
    if let Some((si, x, v, xa, xb)) = u.lane_at() {
        return answer("pencil", with("pencil", json!({ "staff": si, "x": x, "v": v, "xa": xa, "xb": xb })));
    }
    if ed.input { return answer("input", none()) }
    if u.trill_end() { return answer("trill_end", act("trill_end", vec![])) }
    // the score: a break's mark, a note, a barline, a marking, near a barline, else a band
    if let Some(bar) = u.a_break() { return answer("break", with("click_break", json!({ "brk": bar }))) }
    if let Some(i) = u.note() {
        let between = shift && ed.others.anchor.is_some();
        let how = if ctrl { "toggle" } else if between { "between" } else if shift { "add" }
                  else if !u.note_selected(i) { "only" } else { "none" };
        return answer("note", with("click_note", json!({ "i": i + 1, "piece": !(shift || ctrl), "how": how, "anchor": !between })));
    }
    if let Some((m, staff, start)) = u.barline() { return answer("barline", with("click_barline", at_barline(u, m, staff, start))) }
    // (Shift or Ctrl+click on a rest: the passage grows, not the rest picked)
    if let Some(i) = u.mark().filter(|&i| !(u.lay.marks[i].kind == "rest" && (shift || ctrl))) {
        // (Shift+click on a dynamic in the row of the span chosen or of a selected one: the span to it)
        if shift && span_before(ed, u.lay, u.staves).is_some() && mark_spot(u.lay, u.staves, i).is_some() {
            return answer("band", with("click_row", json!({ "i": i + 1 })));
        }
        return answer("mark", with("click_mark", json!({ "i": i + 1 })));
    }
    // (near a barline, over nothing else: it, not its bar; with Shift or Ctrl the passage grows)
    if let Some((m, staff, start)) = u.barline_near().filter(|_| !(shift || ctrl)) { return answer("barline", with("click_barline", at_barline(u, m, staff, start))) }
    let p = u.place();
    answer("band", with("click_band", json!({ "x": p.x, "y": p.y, "staff": p.staff })))
}

/// A drag (the button held; op.d: the press, press_view.rs's): { moved, act }
pub(crate) fn drag(op: &Value) -> Result<V, String> {
    let d = op.get("d").ok_or("mouse: no drag")?;
    let (mx, my, cap, sp, ui) = (num(op, "mx"), num(op, "my"), int(op, "cap"), num(op, "sp"), num(op, "ui"));
    let (dx, dy) = (num(d, "x"), num(d, "y"));
    let mut moved = flag(d, "moved");
    if (mx - dx).abs() + (my - dy).abs() > px(3.0, ui) { moved = true }
    let answer = |a: V| Ok(obj(vec![("moved", V::Bool(moved)), ("act", a)]));
    let kind = text(d, "kind").unwrap_or("");
    let mark = text(d, "mark");
    let axis = text(d, "axis");
    if moved && kind == "pan" && !(flag(op, "native") && dx >= num(op, "gutter_w") && dy >= num(op, "toolbar_h")) {
        // (the native view pans itself)
        return answer(act("pan", vec![V::Float(num(d, "sx") - (mx - dx)), V::Float(num(d, "sy") - (my - dy))]));
    }
    if moved && kind == "band" && flag(d, "gap") && (my - dy).abs() > (mx - dx).abs() { return answer(act("gap_start", vec![])) }
    if kind == "staff_gap" { return answer(act("gap", vec![])) }
    if moved && kind == "note" {                     // up / down: its pitch, in steps; sideways: the room before it
        let sideways = match axis { Some(a) => a == "x", None => (mx - dx).abs() > (my - dy).abs() };
        if sideways { return answer(act("note_space", vec![V::Float(((mx - dx) / sp * 4.0 + 0.5).floor() / 4.0)])) }
        let steps = (dy - my) / (sp / 2.0) + 0.5;
        let st = floor(steps);
        let changed = match &st { V::Int(i) => (*i as f64) != num(op, "drag_steps"), _ => true };
        return answer(act("note", vec![st, V::Bool(changed)]));
    }
    if kind == "pencil" { return answer(act("pencil", vec![])) }   // (each point drawn: press_view.rs's)
    if kind == "velocity" || kind == "cc_point" {   // up / down: its velocity (a controller's value), the lane's height 127 of it
        let per = (crate::layout::LANE_H - 2.0 * crate::layout::LANE_IN) * sp / 127.0;
        return answer(act("velocity", vec![floor((dy - my) / per + 0.5)]));
    }
    if kind == "barline" || kind == "trill_end" { return answer(act("slide", vec![V::Float((mx - dx) / sp), V::Bool(moved)])) }
    if matches!(mark, Some("repeat" | "tie")) && kind == "mark" { return answer(none()) }   // (kept by bar, by its notes: it stays there)
    if kind == "mark" && moved && axis.is_none() {   // up or down: moved by hand; sideways: to a note
        let vertical = mark == Some("beam") || mark == Some("flag") || (my - dy).abs() > (mx - dx).abs();
        return answer(act("axis", vec![V::Bool(mark != Some("clef") && vertical)]));
    }
    if kind == "mark" && matches!(axis, Some("y" | "free")) { return answer(act("lift", vec![])) }   // (free: a tempo mark across)
    if kind == "mark" && moved && matches!(mark, Some("dyn" | "text" | "artic" | "clef")) { return answer(act("target", vec![])) }
    if kind == "slur_pin" || kind == "hairpin_pin" {  // (in steps, so that Shift can come and go mid-drag)
        let f = (if cap & 8 == 8 { 0.25 } else { 1.0 }) / sp;
        let delta = d.get("delta").and_then(Value::as_array);
        let (d1, d2) = match delta { Some(a) if a.len() >= 2 => (a[0].as_f64().unwrap_or(0.0), a[1].as_f64().unwrap_or(0.0)), _ => (0.0, 0.0) };
        let skip = kind == "slur_pin" && moved && !flag(d, "skipped");
        return answer(act(kind, vec![V::Bool(skip), V::Float(d1 + (mx - num(d, "lx")) * f), V::Float(d2 + (my - num(d, "ly")) * f)]));
    }
    answer(none())
}

/// A release (op.d: the press): { undrag (the live layout let go), act }
pub(crate) fn release(op: &Value) -> Result<V, String> {
    let d = op.get("d").ok_or("mouse: no drag")?;
    let cap = int(d, "cap");
    let (shift, ctrl) = (cap & 8 == 8, cap & 4 == 4);
    let moved = flag(d, "moved");
    let kind = text(d, "kind").unwrap_or("");
    let a = if kind == "input" && !moved && flag(op, "layout") { act("add_note", vec![]) }
    else if kind == "barline" { if moved && num(d, "dx").abs() >= 0.1 { act("barline_drop", vec![]) } else { none() } }
    else if kind == "trill_end" { if moved { act("trill_drop", vec![]) } else { none() } }
    else if kind == "mark" && text(d, "axis") == Some("y") { act("lift_end", vec![]) }
    else if kind == "mark" && text(d, "axis") == Some("free") { act("tempo_drop", vec![]) }
    else if kind == "mark" && flag(d, "target") { act("move_mark", vec![]) }
    else if kind == "slur_pin" { act("slur_pin", vec![V::Bool(moved), V::Bool(flag(d, "skipped"))]) }
    else if kind == "hairpin_pin" { if moved { act("hairpin_pin", vec![]) } else { none() } }
    else if kind == "note" && text(d, "axis") == Some("x") {
        if moved && num(d, "dx") != 0.0 { act("note_space_drop", vec![]) } else { none() }
    }
    else if kind == "note" {
        let mode = if moved && num(d, "steps") != 0.0 { "move" }
                   else if !moved && flag(d, "was_sel") && !(shift || ctrl) { "select" } else { "none" };
        act("note", vec![V::Bool(flag(op, "drag_steps")), s(mode)])
    }
    else if kind == "velocity" {
        if moved && num(d, "steps") != 0.0 { act("velocity_drop", vec![]) }
        else if !moved && flag(d, "was_sel") && !(shift || ctrl) { act("note", vec![V::Bool(false), s("select")]) } else { none() }
    }
    else if kind == "pencil" { if moved { act("lane_draw", vec![]) } else { none() } }
    else if kind == "cc_point" { if moved && num(d, "steps") != 0.0 { act("cc_drop", vec![]) } else { none() } }
    else if kind == "staff_gap" { act("gap_end", vec![]) }
    else if kind == "band" && flag(op, "layout") { act("band", vec![V::Bool(flag(d, "dyn")), V::Bool(moved), V::Bool(shift)]) }
    else { none() };
    Ok(obj(vec![("undrag", V::Bool(flag(op, "drag"))), ("act", a)]))
}

/// A right press (u: what's under it, none: no score there): { act }: the menu it opens
fn right(op: &Value, ed: &Editor, u: Option<&Under>) -> V {
    let (mx, my) = (num(op, "mx"), num(op, "my"));
    let top = num(op, "toolbar_h");
    if my < top { return act("ribbon", vec![]) }
    let left = if ed.palette { num(op, "palette_w") } else { 0.0 };
    let Some(u) = u.filter(|u| my > top && u.scrollbar().is_none()) else { return none() };
    if mx < u.names_end() && mx >= left {             // a staff's name: its menu
        return u.named().map_or(none(), |si| with("staff_menu", json!({ "staff": si })));
    }
    // the selected slur, on its pins or itself: its menu
    let mark = u.mark();
    if u.selected().is_some_and(|m| m.curve.is_some()) && (u.slur_pin().is_some() || mark.is_some() && mark.map(|i| i + 1) == ed.mark.as_ref().map(|m| m.i)) {
        return act("slur_menu", vec![]);
    }
    if let Some(i) = u.note() { return with(if ed.radial_menu { "note_radial" } else { "note_menu" }, json!({ "i": i + 1 })) }
    if let Some((m, staff, false)) = u.barline() { return with("barline_menu", at_barline(u, m, staff, false)) }
    if let Some(i) = mark.filter(|&i| u.lay.marks[i].kind != "rest") { return with("mark_menu", json!({ "i": i + 1 })) }
    if let Some((m, staff, false)) = u.barline_near() { return with("barline_menu", at_barline(u, m, staff, false)) }
    let p = u.place();
    u.bar().map_or(none(), |m| with("bar_menu", json!({ "m": m, "x": p.x, "staff": p.staff })))
}

/// The wheel (fits: a page in view top to bottom, win: the pages in the window), done on the editor's state: the pages
/// zoomed about the mouse (Ctrl, by 1.1 to the power), else scrolled (the plain wheel down them, or across
/// while a page is in view top to bottom; Shift across; a sideways wheel), kept within them; following waits
fn wheel(op: &Value, ed: &mut Editor, h: &dyn Host, fits: bool, win: Option<&Window>) -> Result<(), String> {
    let cap = int(op, "cap");
    let (n, across) = (num(op, "wheel") / 120.0, num(op, "hwheel") / 120.0 * 8.0);
    if n == 0.0 && across == 0.0 { return Ok(()) }
    scroll::by_hand(ed, h);
    let sideways = if ed.page { cap & 8 == 8 || fits } else { cap & 8 == 0 };
    if n != 0.0 && cap & 4 == 4 {
        if let Some(win) = win { ed.zoom(h, ed.sp * 1.1f64.powf(n), Some((num(op, "mx"), num(op, "my"))), win)? }
    } else if n != 0.0 && sideways {
        ed.change("scroll_x", Num(ed.scroll_x - n * 8.0 * ed.sp))?;
    } else if n != 0.0 {
        ed.change("scroll_y", Num(ed.scroll_y - n * 4.0 * ed.sp))?;
    }
    if across != 0.0 { ed.change("scroll_x", Num(ed.scroll_x + across * ed.sp))? }
    scroll::clamp(ed, win)
}

/// The mouse in an editor (op: press, right or wheel; the drag and the release: press_view.rs's), with
/// the score laid out: what mouse_acts.rs does then. The wheel is done here, on the editor's state (nothing
/// in its answer)
pub fn run(op: &Value, ed: &mut Editor, h: &dyn Host, lay: &Layout, staves: &[Staff], pages: Option<&Pages>) -> Result<V, String> {
    let u = Under::of(h, ed, lay, staves, pages, op)?;
    Ok(match op.get("op").and_then(Value::as_str).ok_or("mouse: no op")? {
        "press" => press(op, ed, u.as_ref()),
        "right" => obj(vec![("act", right(op, ed, u.as_ref()))]),
        "wheel" => {
            let fits = u.is_some_and(|u| u.page_fits());
            wheel(op, ed, h, fits, Window::of(op.get("view").unwrap_or(&Value::Null), pages)?.as_ref())?;
            obj(vec![])
        }
        other => return Err(format!("mouse: no op {other:?}")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles;
    use serde_json::json;

    use crate::under::tests::{Breaks, Sheet};

    /// the mouse's op where the line draws (x, y), with these too
    fn at(s: &Sheet, x: f64, y: f64, more: Value) -> Value {
        let mut op = s.op(x, y);
        for (k, v) in more.as_object().unwrap() { op[k.as_str()] = v.clone() }
        op
    }
    fn ask(s: &mut Sheet, op: Value) -> String {
        let mut out = String::from("return ");
        profiles::lua(&run(&op, &mut s.ed, &s.h, &s.lay, &s.staves, Some(&s.pages)).unwrap(), &mut out);
        out
    }
    fn press_at(s: &mut Sheet, x: f64, y: f64, cap: i64) -> String { let op = at(s, x, y, json!({ "op": "press", "cap": cap })); ask(s, op) }
    fn right_at(s: &mut Sheet, x: f64, y: f64) -> String { let op = at(s, x, y, json!({ "op": "right", "cap": 2 })); ask(s, op) }
    fn assert_has(a: &str, parts: &[&str]) { for p in parts { assert!(a.contains(p), "{p} in {a}") } }

    #[test]
    fn a_press_on_the_score() {
        let mut s = Sheet::new();
        s.ed.palette = false;
        assert_has(&press_at(&mut s, 13.6, 2.0, 1), &["\"click_note\"", "[\"i\"]=2", "\"only\"", "[\"piece\"]=true", "[\"anchor\"]=true"]);
        assert_has(&press_at(&mut s, 13.6, 2.0, 1 | 8), &["\"add\"", "[\"piece\"]=false"]);
        assert_has(&press_at(&mut s, 13.6, 2.0, 1 | 4), &["\"toggle\""]);
        assert_has(&press_at(&mut s, 13.6, 2.0, 1 | 16), &["\"pan\""]);
        assert_has(&press_at(&mut s, 13.6, 2.0, 64), &["\"pan\""]);
        assert_has(&press_at(&mut s, 40.0, 2.0, 1), &["\"click_barline\"", "[\"m\"]=0", "[\"staff\"]=1"]);
        assert_has(&press_at(&mut s, 13.5, 8.0, 1), &["\"click_mark\"", "[\"i\"]=1"]);
        assert_has(&press_at(&mut s, 21.4, 2.4, 1), &["\"click_note\""]);      // (a note over the rest)
        s.lay.hits.clear();
        assert_has(&press_at(&mut s, 21.0, 2.0, 1), &["\"click_mark\"", "[\"i\"]=2"]);
        assert_has(&press_at(&mut s, 21.0, 2.0, 1 | 8), &["\"click_band\"", "[\"staff\"]=1"]);
        assert_has(&press_at(&mut s, 60.0, 12.0, 1), &["\"click_band\"", "[\"staff\"]=2"]);
        assert_has(&press_at(&mut s, -3.0, 2.0, 1), &["\"gutter\"", "\"none\""]);
        // Shift+click on a dynamic, one of its row selected already: the span between them
        s.ed.select_mark(&s.lay, Some(1)).unwrap();
        assert_has(&press_at(&mut s, 13.5, 8.0, 1 | 8), &["\"click_row\"", "\"band\""]);
        s.h = Breaks("1:line");
        assert_has(&press_at(&mut s, 78.5, -2.5, 1), &["\"click_break\"", "[\"brk\"]=1"]);
        s.ed.input = true;
        assert_has(&press_at(&mut s, 13.6, 2.0, 1), &["\"input\"", "\"none\""]);
        // no score: the message is there
        let op = json!({ "op": "press", "cap": 1, "mx": 300, "my": 200, "toolbar_h": 30, "palette_w": 80, "view": { "layout": false } });
        assert_has(&ask(&mut s, op), &["\"pan\""]);
    }

    #[test]
    fn a_press_on_a_scrollbar() {
        let mut s = Sheet::new();
        s.ed.palette = false;
        s.ed.sp = 9.0;                                           // (taller than the window: a bar down its right)
        let mut at = |op: &str, x: i64, cap: i64| {
            let op = json!({ "op": op, "cap": cap, "mx": x, "my": 300, "toolbar_h": 30, "palette_w": 80,
                             "view": { "layout": true, "w": 1000, "h": 800, "gutter": 0, "toolbar": 30, "ui": 1 } });
            ask(&mut s, op)
        };
        assert_has(&at("press", 995, 1), &["\"scrollbar_y\"", "{\"scrollbar\"}"]);
        assert_has(&at("press", 995, 1 | 16), &["\"pan\""]);
        assert_has(&at("press", 995, 64), &["\"pan\""]);
        assert_has(&at("right", 995, 2), &["\"none\""]);
        assert!(!at("press", 980, 1).contains("scrollbar"));
        s.ed.input = true;
        let op = json!({ "op": "press", "cap": 1, "mx": 995, "my": 300, "toolbar_h": 30, "palette_w": 80,
                         "view": { "layout": true, "w": 1000, "h": 800, "gutter": 0, "toolbar": 30, "ui": 1 } });
        assert_has(&ask(&mut s, op), &["\"scrollbar_y\""]);            // (note input: no note entered under it)
    }

    #[test]
    fn a_right_press() {
        let mut s = Sheet::new();
        s.ed.palette = false;
        assert_has(&right_at(&mut s, 13.6, 2.0), &["\"note_radial\"", "[\"i\"]=2"]);
        s.ed.radial_menu = false;
        assert_has(&right_at(&mut s, 13.6, 2.0), &["\"note_menu\"", "[\"i\"]=2"]);
        assert_has(&right_at(&mut s, 40.0, 12.0), &["\"barline_menu\"", "[\"m\"]=0", "[\"staff\"]=2"]);
        assert_has(&right_at(&mut s, 13.5, 8.0), &["\"mark_menu\"", "[\"i\"]=1"]);
        assert_has(&right_at(&mut s, 60.0, 2.0), &["\"bar_menu\"", "[\"m\"]=1", "[\"staff\"]=1"]);
        assert_has(&right_at(&mut s, -3.0, 12.0), &["\"staff_menu\"", "[\"staff\"]=2"]);
        assert_has(&right_at(&mut s, 90.0, 2.0), &["\"none\""]);
    }

    #[test]
    fn toolbar_and_banner() {
        let mut s = Sheet::new();
        let op = json!({ "op": "press", "mx": 15, "my": 10, "cap": 1, "toolbar_h": 30 });
        assert_has(&ask(&mut s, op), &["{\"ribbon\"}"]);
        s.ed.banner = vec![("undo".into(), crate::setup_view::Cell { x: 10.0, y: 90.0, w: 20.0, h: 20.0, row: 0, col: String::new() })];
        let op = json!({ "op": "press", "mx": 15, "my": 100, "cap": 1, "toolbar_h": 30 });
        assert_has(&ask(&mut s, op), &["{\"banner\",\"undo\"}"]);
        s.ed.banner.clear();
        let op = json!({ "op": "press", "mx": 15, "my": 100, "cap": 1, "toolbar_h": 30, "palette_w": 80 });
        assert_has(&ask(&mut s, op), &["{\"palette\"}"]);
    }

    #[test]
    fn drags_and_releases() {
        let of = |v: V| { let mut t = String::new(); profiles::lua(&v, &mut t); t };
        let op = json!({ "op": "drag", "mx": 100, "my": 80, "cap": 1, "ui": 1, "sp": 10, "drag_steps": 0,
                         "d": { "kind": "note", "x": 100, "y": 100, "moved": false } });
        assert_has(&of(drag(&op).unwrap()), &["{\"note\",4,true}"]);
        let op = json!({ "op": "release", "layout": true, "drag_steps": true,
                         "d": { "kind": "note", "moved": true, "cap": 1, "steps": 4 } });
        assert_has(&of(release(&op).unwrap()), &["{\"note\",true,\"move\"}"]);
        // a velocity: up by as much as the mouse went, the lane's 4.8 spaces of 0 to 127 (here 48 pixels)
        let vel = |my: f64| { let op = json!({ "op": "drag", "mx": 100, "my": my, "cap": 1, "ui": 1, "sp": 10, "d": { "kind": "velocity", "x": 100, "y": 100 } }); of(drag(&op).unwrap()) };
        assert_has(&vel(100.0 - 48.0 * 30.0 / 127.0), &["{\"velocity\",30}"]);
        assert_has(&vel(100.0 + 48.0), &["{\"velocity\",-127}"]);
        let drop = |moved: bool, steps: i64, was_sel: bool| of(release(&json!({ "op": "release", "d": { "kind": "velocity", "moved": moved, "cap": 1, "steps": steps, "was_sel": was_sel } })).unwrap());
        assert_has(&drop(true, 30, false), &["{\"velocity_drop\"}"]);
        assert_has(&drop(true, 0, true), &["[\"act\"]={\"none\"}"]);
        assert_has(&drop(false, 0, true), &["{\"note\",false,\"select\"}"]);
        // a curve drawn: each point (press_view.rs's), written when let go having moved
        let op = json!({ "op": "drag", "mx": 150, "my": 90, "cap": 1, "ui": 1, "sp": 10, "d": { "kind": "pencil", "x": 100, "y": 100 } });
        assert_has(&of(drag(&op).unwrap()), &["{\"pencil\"}"]);
        let drawn = |moved: bool| of(release(&json!({ "op": "release", "d": { "kind": "pencil", "moved": moved, "cap": 1 } })).unwrap());
        assert_has(&drawn(true), &["{\"lane_draw\"}"]);
        assert_has(&drawn(false), &["[\"act\"]={\"none\"}"]);
    }

    #[test]
    fn the_wheel() {
        let mut s = Sheet::new();
        let mut turn = |cap: i64, wheel: i64, sp: f64| {
            (s.ed.sp, s.ed.scroll_x, s.ed.scroll_y) = (sp, 0.0, 0.0);
            let op = at(&s, 10.0, 2.0, json!({ "op": "wheel", "wheel": wheel, "hwheel": 0, "cap": cap }));
            assert_eq!(ask(&mut s, op), "return {}");
            (s.ed.sp, s.ed.scroll_x, s.ed.scroll_y)
        };
        // (the pages' row: 210 / 2 spaces wide, 297 / 2 high, a window of 1000 by 800 under a toolbar of 30)
        assert_eq!(turn(0, -240, 4.0), (4.0, 0.0, 0.0), "a page in view top to bottom: sideways, all of it there");
        assert_eq!(turn(0, -240, 9.0), (9.0, 0.0, 72.0), "taller than the window: down it");
        assert_eq!(turn(0, 240, 9.0), (9.0, 0.0, 0.0), "...kept within the pages");
        assert_eq!(turn(8, -240, 9.6), (9.6, 48.0, 0.0), "Shift: across, to the end of the row");
        assert!(turn(4, 240, 4.0).0 > 4.8, "Ctrl: zoomed");
    }
}
