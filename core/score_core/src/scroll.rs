//! The view's scroll and zoom, made on the editor's state (editor.rs): the play position followed while
//! playing, the play or edit cursor shown on open, a tick kept in view (note input's caret...), once the
//! score is laid out again after what put it there (frame.rs: a note entered can move its bar to another
//! line, another page), the scroll kept within the pages, the zoom about the mouse or the view's middle,
//! the view as it was moved in the native one. The script gives its window alone (editor::Window: its size,
//! where the score's area starts, its density); the pages, a tick's line, the play position and the clock
//! are asked here. (Was follow.rs, which decided from what the script worked out: PV.follow_view,
//! PV.follow_fact, PV.system_rect...)
//!
//! Following brings the line playing into view, just as far as it takes. It waits while the view is being
//! moved by hand (it took the view back each frame, the two fighting: a flicker): a pan drag held (the
//! middle button, Alt + the left; over the native view too) or a scrollbar's thumb is, and a moment after the last wheel step or move
//! there (the wheel has no end of its own). Let go, it follows again.

use score_host::Host;
use serde_json::Value;

use crate::editor::{Editor, Field::Num, Window, SECTION};
use crate::layer::{lua_tostring, Num as LuaNum};
use crate::layout::{x_at, Layout};
use crate::pages::Pages;
use crate::scrollbars;
use crate::theory::TPQ;

/// how long following waits after the view was moved by hand (seconds)
const HAND_WAIT: f64 = 0.4;

/// Lua's math.max(a, b) and math.min(a, b) (the first one when equal)
fn lmax(a: f64, b: f64) -> f64 { if a < b { b } else { a } }
fn lmin(a: f64, b: f64) -> f64 { if b < a { b } else { a } }

/// how far the pages scroll at zoom sp, across and down: past the window with their padding (0: all in view)
pub(crate) fn reach(w: &Window, sp: f64) -> (f64, f64) {
    (lmax(0.0, w.row_w(sp) + 2.0 * w.pad - (w.w - w.gutter)), lmax(0.0, w.page_h(sp) + 2.0 * w.pad - (w.h - w.toolbar)))
}

/// the scroll taken to (x, y), kept within the row of pages and its padding, on whole pixels; without a
/// score shown (win: none), none
pub(crate) fn to(ed: &mut Editor, win: Option<&Window>, x: f64, y: f64) -> Result<(), String> {
    let (x, y) = win.map_or((0.0, 0.0), |w| {
        let within = |v: f64, max: f64| (lmax(0.0, lmin(v, max)) + 0.5).floor();
        let (across, down) = reach(w, ed.sp);
        (within(x, across), within(y, down))
    });
    if x != ed.scroll_x { ed.change("scroll_x", Num(x))? }
    if y != ed.scroll_y { ed.change("scroll_y", Num(y))? }
    Ok(())
}
/// the scroll as it is, kept within the pages
pub(crate) fn clamp(ed: &mut Editor, win: Option<&Window>) -> Result<(), String> { to(ed, win, ed.scroll_x, ed.scroll_y) }

/// the view moved by hand now: following waits
pub(crate) fn by_hand(ed: &mut Editor, h: &dyn Host) { ed.hand = h.now() }

/// a band [a, a + n) brought into the view's [lo, hi): the scroll change (nothing while it's in view,
/// or while part of a band larger than the view is; else just as far as it takes)
fn into(a: f64, n: f64, lo: f64, hi: f64) -> f64 {
    if a >= lo && a + n <= hi { return 0.0 }
    if n > hi - lo && a < hi && a + n > lo { return 0.0 }
    if a < lo { return a - lo }
    lmin(a - lo, a + n - hi)
}

/// how far either side of a tick is kept in view with it, when its line is wider than the view (spaces)
const ROOM: f64 = 6.0;

/// the line showing a tick brought into view; exact: across, where the tick is on it when the line is wider
/// than the view (a note entered at its far end)
fn show(ed: &mut Editor, win: &Window, lay: &Layout, pages: &Pages, tick: f64, exact: bool) -> Result<(), String> {
    let x = x_at(&lay.timemap, tick);
    let Some(sy) = pages.systems.iter().find(|s| x < s.xb).or(pages.systems.last()) else { return Ok(()) };
    let r = ed.line_rect(win, lay, sy);
    let (lo, hi) = (win.gutter + win.pad, win.w - win.pad);
    let (a, n) = if exact && r.w > hi - lo {
        let room = lmin(ROOM * ed.sp, (hi - lo) / 2.0);
        (r.ox + x.clamp(sy.xa, sy.xb) * ed.sp - room, 2.0 * room)
    } else { (r.x, r.w) };
    let sx = ed.scroll_x + into(a, n, lo, hi);
    let sy = ed.scroll_y + into(r.y, r.h, win.toolbar + win.pad, win.h - win.pad);
    to(ed, Some(win), sx, sy)
}

/// a place in the project (seconds), as a tick
fn tick(h: &dyn Host, t: Option<f64>) -> Option<f64> { h.time_qn(t?).map(|q| q * TPQ as f64) }

/// The scroll and zoom of an editor (JSON: op and what it needs, view the window):
/// - play (each frame; cap the mouse's buttons, panning: the native view's being dragged, radial: the radial
///   menu open): the play position followed, when following is on
/// - cursor (on open): the play position, else the edit cursor, shown
/// - show (tick): a tick kept in view (where it is on its line, when the line's wider than the view)
/// - reveal (tick): ...once the score is laid out after what was just done (frame.rs's end: `reveal`)
/// - clamp: the scroll kept within the pages (the window or the score changed)
/// - zoom (dir: a step in, 1, or out, -1; or by: a factor; mouse: { x, y }, kept where it is when it's over
///   the score, else the view's middle)
/// - moved (x, y, sp): the native view scrolled or zoomed by hand, taken as it is
pub fn run(op: &Value, ed: &mut Editor, h: &dyn Host, lay: &Layout, pages: Option<&Pages>) -> Result<(), String> {
    let name = op.get("op").and_then(Value::as_str).ok_or("view: no op")?;
    let num = |k: &str| op.get(k).and_then(Value::as_f64).filter(|x| x.is_finite());
    let need = |k: &str| num(k).ok_or_else(|| format!("view: no {k}"));
    let win = Window::of(op.get("view").unwrap_or(&Value::Null), pages)?;
    let playing = || h.play_state().unwrap_or(0) & 1 == 1;
    if name == "clamp" { return clamp(ed, win.as_ref()) }
    if name == "reveal" { ed.reveal = Some(need("tick")?); return Ok(()) }
    if name == "moved" {
        let (x, y, sp) = (need("x")?, need("y")?, need("sp")?);
        by_hand(ed, h);
        if sp != ed.sp {
            ed.change("sp", Num(sp))?;                // (saved as the user's zoom, in points, as the Lua wrote it)
            let ui = op.get("view").and_then(|v| v.get("ui")).and_then(Value::as_f64).filter(|&u| u > 0.0).unwrap_or(1.0);
            h.setting_set(SECTION, "space", &lua_tostring(LuaNum::F(sp / ui)));
        }
        ed.change("scroll_x", Num(x))?;
        return ed.change("scroll_y", Num(y));
    }
    let (Some(win), Some(pages)) = (win, pages) else { return Ok(()) };
    let to_show = match name {
        "play" => {
            let on = |k: &str| op.get(k).and_then(Value::as_bool).unwrap_or(false);
            if on("radial") || !ed.follow || !playing() { return Ok(()) }
            let cap = num("cap").unwrap_or(0.0) as i64;
            let held = cap & 64 == 64 || cap & 1 == 1 && cap & 16 == 16 || on("panning") || ed.press.as_ref().is_some_and(|p| scrollbars::is(&p.kind));
            let lately = ed.hand.zip(h.now()).is_some_and(|(t, now)| now - t < HAND_WAIT);
            if held || lately { return Ok(()) }
            tick(h, h.play_cursor())
        }
        "cursor" => tick(h, if playing() { h.play_cursor() } else { h.edit_cursor() }),
        "show" => Some(need("tick")?),
        "zoom" => {
            let sp = match num("dir") { Some(d) if d > 0.0 => ed.sp * 1.15, Some(_) => ed.sp / 1.15, None => ed.sp * need("by")? };
            let at = op.get("mouse").and_then(|m| m.get("x")?.as_f64().zip(m.get("y")?.as_f64()));
            ed.zoom(h, sp, at.filter(|&(x, y)| x >= win.gutter && x < win.w && y >= win.toolbar && y < win.h), &win)?;
            return clamp(ed, Some(&win));
        }
        other => return Err(format!("view: no op {other:?}")),
    };
    to_show.map_or(Ok(()), |t| show(ed, &win, lay, pages, t, name == "show"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::under::tests::Sheet;
    use score_host::{Cc, Clip};
    use serde_json::json;
    use std::cell::{Cell, RefCell};

    /// a project playing (or not) at a beat, its edit cursor, its clock; the zoom saved
    #[derive(Default)]
    struct Project { play: Cell<Option<f64>>, edit: f64, now: Cell<f64>, saved: RefCell<String> }
    impl Host for Project {
        fn clip_get(&self, _: Clip, _: &str) -> Option<String> { None }
        fn clip_set(&self, _: Clip, _: &str, _: &str) -> bool { false }
        fn midi_hash(&self, _: Clip) -> Option<String> { None }
        fn ccs(&self, _: Clip) -> Vec<Cc> { Vec::new() }
        fn cc_insert(&self, _: Clip, _: &Cc) -> bool { false }
        fn cc_delete(&self, _: Clip, _: i32) -> bool { false }
        fn cc_set_shape(&self, _: Clip, _: i32, _: i32, _: f64) -> bool { false }
        fn cc_sort(&self, _: Clip) {}
        fn setting_set(&self, _: &str, k: &str, v: &str) -> bool { *self.saved.borrow_mut() = format!("{k}={v}"); true }
        fn time_qn(&self, t: f64) -> Option<f64> { Some(t) }
        fn edit_cursor(&self) -> Option<f64> { Some(self.edit) }
        fn play_state(&self) -> Option<i32> { Some(self.play.get().is_some() as i32) }
        fn play_cursor(&self) -> Option<f64> { self.play.get() }
        fn now(&self) -> Option<f64> { Some(self.now.get()) }
    }
    /// under.rs's sheet cut into two page lines, a bar each, the second on a second page; a window of 600 by
    /// 400, 4 pixels a space, 2 mm: a page is 420 pixels wide and 594 high
    fn sheet() -> Sheet {
        let mut s = Sheet::new();
        let first = s.pages.systems[0].clone();
        s.pages.systems = vec![crate::pages::System { xb: 40.0, ..first.clone() }, crate::pages::System { xa: 40.0, page: 2, ..first }];
        s.pages.count = 2;
        s.ed.follow = true;
        s
    }
    fn ask(s: &mut Sheet, h: &Project, op: &str, more: Value) -> (f64, f64) {
        let mut v = json!({ "op": op, "view": { "layout": true, "w": 600, "h": 400, "gutter": 80, "toolbar": 94, "ui": 1 } });
        for (k, x) in more.as_object().unwrap() { v[k.as_str()] = x.clone() }
        run(&v, &mut s.ed, h, &s.lay, Some(&s.pages)).unwrap();
        (s.ed.scroll_x, s.ed.scroll_y)
    }

    #[test]
    fn a_band_brought_into_view() {
        assert_eq!(into(100.0, 50.0, 160.0, 1080.0), -60.0);
        assert_eq!(into(1100.0, 50.0, 160.0, 1080.0), 70.0);
        assert_eq!(into(200.0, 50.0, 160.0, 1080.0), 0.0);
        assert_eq!(into(100.0, 2000.0, 160.0, 1080.0), 0.0);                   // (taller than the view, partly in)
    }

    #[test]
    fn kept_within_the_pages() {
        let (mut s, h) = (sheet(), Project::default());
        (s.ed.scroll_x, s.ed.scroll_y) = (99999.4, -3.0);
        // across: 2 * 420 + 24 + 40 - 520 = 384; down: 594 + 40 - 306 = 328
        assert_eq!(ask(&mut s, &h, "clamp", json!({})), (384.0, 0.0));
        (s.ed.scroll_x, s.ed.scroll_y) = (2.4, 99999.0);
        assert_eq!(ask(&mut s, &h, "clamp", json!({})), (2.0, 328.0));
        assert_eq!(ask(&mut s, &h, "clamp", json!({ "view": { "layout": false } })), (0.0, 0.0), "no score");
    }

    #[test]
    fn the_play_position_followed() {
        let (mut s, h) = (sheet(), Project::default());
        let second = |s: &Sheet| s.lay.measures[1].x + 1.0;
        let beat = (0..64).map(|q| q as f64 / 4.0).find(|q| x_at(&s.lay.timemap, q * TPQ as f64) > second(&s)).unwrap();
        assert_eq!(ask(&mut s, &h, "play", json!({})), (0.0, 0.0), "stopped");
        h.play.set(Some(beat));
        assert_eq!(ask(&mut s, &h, "play", json!({ "radial": true })), (0.0, 0.0));
        for held in [json!({ "cap": 64 }), json!({ "cap": 17 }), json!({ "panning": true })] {
            assert_eq!(ask(&mut s, &h, "play", held), (0.0, 0.0), "a pan held");
        }
        s.ed.press = Some(crate::press_view::Press { kind: scrollbars::ACROSS.into(), ..Default::default() });
        assert_eq!(ask(&mut s, &h, "play", json!({ "cap": 1 })), (0.0, 0.0), "a scrollbar held");
        s.ed.press = None;
        s.ed.follow = false;
        assert_eq!(ask(&mut s, &h, "play", json!({})), (0.0, 0.0), "following off");
        s.ed.follow = true;
        h.now.set(10.0);
        by_hand(&mut s.ed, &h);
        h.now.set(10.3);
        assert_eq!(ask(&mut s, &h, "play", json!({})), (0.0, 0.0), "just moved by hand");
        h.now.set(10.5);
        // the second page's line: its left at 80 + 20 + 444 + 24 = 568, 372 wide: 568 + 372 - 580 = 360 across
        assert_eq!(ask(&mut s, &h, "play", json!({ "cap": 1 })), (360.0, 0.0));
        assert_eq!(ask(&mut s, &h, "play", json!({})), (360.0, 0.0), "in view: left there");
    }

    #[test]
    fn the_cursor_and_a_tick_shown() {
        let (mut s, h) = (sheet(), Project { edit: 0.0, ..Project::default() });
        s.ed.scroll_x = 380.0;
        // the first page's line: its left at 80 + 20 - 380 + 24 = -256: back to 100
        assert_eq!(ask(&mut s, &h, "cursor", json!({})).0, 24.0);
        assert_eq!(ask(&mut s, &h, "show", json!({ "tick": 1e9 })).0, 360.0, "past the end: the last line");
        s.ed.scroll_x = 0.0;
        assert_eq!(ask(&mut s, &h, "show", json!({ "tick": 1e9, "view": { "layout": false } })), (0.0, 0.0), "no score");
    }

    #[test]
    fn zoomed_and_moved_by_hand() {
        let (mut s, h) = (sheet(), Project::default());
        ask(&mut s, &h, "zoom", json!({ "dir": 1 }));
        assert_eq!((s.ed.sp, h.saved.borrow().as_str()), (4.0 * 1.15, "space=4.6"));
        ask(&mut s, &h, "zoom", json!({ "dir": -1, "mouse": { "x": 300, "y": 200 } }));
        assert_eq!(s.ed.sp, 4.0 * 1.15 / 1.15);
        let (mut s, mut t) = (sheet(), sheet());
        let off = ask(&mut s, &h, "zoom", json!({ "by": 2.0, "mouse": { "x": 10, "y": 10 } }));
        assert_eq!(off, ask(&mut t, &h, "zoom", json!({ "by": 2.0 })), "the mouse not over the score: about its middle");
        h.now.set(3.0);
        assert_eq!(ask(&mut s, &h, "moved", json!({ "x": 12.5, "y": -4.0, "sp": 9.0 })), (12.5, -4.0), "as it is there");
        assert_eq!((s.ed.sp, s.ed.hand, h.saved.borrow().as_str()), (9.0, Some(3.0), "space=9.0"));
        assert!(run(&json!({ "op": "nope", "view": { "layout": true, "w": 1, "h": 1, "gutter": 0, "toolbar": 0, "ui": 1 } }), &mut s.ed, &h, &s.lay, Some(&s.pages)).is_err());
    }
}
