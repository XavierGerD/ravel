//! The page view's scrollbars: one along the bottom, one down the right, each there while the pages go past
//! the window that way. Over the pages, at the score area's edges (under the toolbar, past the palette), in
//! the window's pixels. The thumb is dragged; a press on the track brings it there, held from then on.
//! Drawn by above.rs; pressed in mouse.rs and mouse_acts.rs, dragged in lifts.rs. The scroll they set is
//! kept within the pages by scroll.rs, whose reach they show.

use score_host::Host;
use serde_json::{json, Value};

use crate::editor::{Editor, Window};
use crate::scroll;

/// a bar's width, the room around its thumb, the shortest thumb (points)
const WIDTH: f64 = 14.0;
const ROOM: f64 = 3.0;
const SHORTEST: f64 = 28.0;

/// the drags they start (Press::kind)
pub(crate) const ACROSS: &str = "scrollbar_x";
pub(crate) const DOWN: &str = "scrollbar_y";
/// whether a press's drag is one of theirs
pub(crate) fn is(kind: &str) -> bool { kind == ACROSS || kind == DOWN }

/// a bar: its box, whether it's the one across; its thumb, along it (at, len); how far the pages scroll
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Bar { pub x: f64, pub y: f64, pub w: f64, pub h: f64, across: bool, at: f64, len: f64, reach: f64 }

impl Bar {
    pub(crate) fn kind(&self) -> &'static str { if self.across { ACROSS } else { DOWN } }
    fn inside(&self, x: f64, y: f64) -> bool { x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h }
    /// a point of the window, how far along the bar
    fn along(&self, x: f64, y: f64) -> f64 { if self.across { x - self.x } else { y - self.y } }
    /// how far the thumb goes
    fn free(&self) -> f64 { (if self.across { self.w } else { self.h }) - self.len }
    /// the scroll for the thumb moved by so many pixels
    fn scroll(&self, by: f64) -> f64 { if self.free() > 0.0 { by * self.reach / self.free() } else { 0.0 } }
}

fn px(win: &Window, points: f64) -> f64 { (points * win.ui + 0.5).floor() }

/// the bars there now, the one across first
pub(crate) fn bars(ed: &Editor, win: &Window) -> Vec<Bar> {
    let (rx, ry) = scroll::reach(win, ed.sp);
    let thick = px(win, WIDTH);
    let (w, h) = (win.w - win.gutter, win.h - win.toolbar);
    // (the corner is neither's while both are there)
    let (over_x, over_y) = (rx >= 1.0, ry >= 1.0);
    let corner = if over_x && over_y { thick } else { 0.0 };
    let bar = |across: bool, view: f64, reach: f64, scroll: f64| {
        let track = view - corner;
        if track < 2.0 * thick || w < 2.0 * thick || h < 2.0 * thick { return None }   // (no room for one)
        let len = (track * view / (view + reach)).max(px(win, SHORTEST).min(track / 2.0)).floor();
        let at = (scroll.clamp(0.0, reach) / reach * (track - len) + 0.5).floor();
        let (x, y, w, h) = if across { (win.gutter, win.h - thick, track, thick) } else { (win.w - thick, win.toolbar, thick, track) };
        Some(Bar { x, y, w, h, across, at, len, reach })
    };
    [over_x.then(|| bar(true, w, rx, ed.scroll_x)), over_y.then(|| bar(false, h, ry, ed.scroll_y))].into_iter().flatten().flatten().collect()
}

/// the bar under (x, y)
pub(crate) fn at(ed: &Editor, win: &Window, x: f64, y: f64) -> Option<Bar> { bars(ed, win).into_iter().find(|b| b.inside(x, y)) }

/// what they take of the score area's right and bottom edges
pub(crate) fn edges(ed: &Editor, win: &Window) -> (f64, f64) {
    let b = bars(ed, win);
    let of = |across: bool| if b.iter().any(|b| b.across == across) { px(win, WIDTH) } else { 0.0 };
    (of(false), of(true))
}

/// the bar pressed at the press's place: on its track, the thumb brought there, its middle under the mouse.
/// The drag goes on from the scroll it leaves
pub(crate) fn press(ed: &mut Editor, h: &dyn Host, win: &Window) -> Result<(), String> {
    let Some(mut p) = ed.press.clone() else { return Ok(()) };
    let Some(b) = at(ed, win, p.x, p.y) else { return Ok(()) };
    scroll::by_hand(ed, h);
    let on = b.along(p.x, p.y);
    if on < b.at || on >= b.at + b.len {
        let to = b.scroll(on - b.len / 2.0);
        let (x, y) = if b.across { (to, ed.scroll_y) } else { (ed.scroll_x, to) };
        scroll::to(ed, Some(win), x, y)?;
    }
    (p.sx, p.sy) = (ed.scroll_x, ed.scroll_y);
    ed.put_press(Some(p));
    Ok(())
}

/// the thumb held, the mouse at (x, y): the pages scrolled by as much of their reach as it went of its own
pub(crate) fn drag(ed: &mut Editor, h: &dyn Host, win: &Window, x: f64, y: f64) -> Result<(), String> {
    let Some(p) = ed.press.clone() else { return Ok(()) };
    let Some(b) = bars(ed, win).into_iter().find(|b| b.kind() == p.kind) else { return Ok(()) };
    scroll::by_hand(ed, h);
    let (x, y) = if b.across { (p.sx + b.scroll(x - p.x), ed.scroll_y) } else { (ed.scroll_x, p.sy + b.scroll(y - p.y)) };
    scroll::to(ed, Some(win), x, y)
}

/// the bars as shapes (paint.rs): the track, its thumb, lighter while it's held
pub(crate) fn draw(ed: &Editor, win: &Window) -> Vec<Value> {
    let bars = bars(ed, win);
    let room = px(win, ROOM);
    let mut out = Vec::new();
    for b in &bars {
        let held = ed.press.as_ref().is_some_and(|p| p.kind == b.kind());
        let (x, y, w, h) = if b.across { (b.x + b.at, b.y, b.len, b.h) } else { (b.x, b.y + b.at, b.w, b.len) };
        let (x, y, w, h) = (x + room, y + room, w - 2.0 * room, h - 2.0 * room);
        let round = ((w.min(h) - 1.0) / 2.0).floor();            // (paint.rs's corners fill their edge pixels: half would bulge)
        out.push(json!(["rect", b.x, b.y, b.w, b.h, "surface", 0.94]));
        out.push(json!(["rrect", x, y, w, h, round, if held { "neutral_400" } else { "neutral_600" }, true]));
    }
    if let [a, d] = bars[..] { out.push(json!(["rect", d.x, a.y, d.w, a.h, "surface", 0.94])) }   // (the corner)
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::press_view::Press;
    use crate::under::tests::Breaks;

    /// two pages of 420 by 594 pixels in a score area of 520 by 306: 384 across and 328 down to scroll
    fn view() -> (Editor, Window) {
        (Editor { sp: 4.0, ..Editor::default() },
         Window { w: 600.0, h: 400.0, gutter: 80.0, toolbar: 94.0, pad: 20.0, gap: 24.0, ui: 1.0, count: 2.0, space: 2.0, ..Default::default() })
    }
    fn hold(ed: &mut Editor, win: &Window, x: f64, y: f64) {
        let kind = at(ed, win, x, y).unwrap().kind().to_string();
        ed.press = Some(Press { kind, x, y, sx: ed.scroll_x, sy: ed.scroll_y, cap: 1, ..Press::default() });
        press(ed, &Breaks(""), win).unwrap();
    }

    #[test]
    fn there_while_the_pages_go_past_the_window() {
        let (mut ed, win) = view();
        let b = bars(&ed, &win);
        assert_eq!((b[0].x, b[0].y, b[0].w, b[0].h, b[0].at), (80.0, 386.0, 506.0, 14.0, 0.0));
        assert_eq!((b[1].x, b[1].y, b[1].w, b[1].h, b[1].at), (586.0, 94.0, 14.0, 292.0, 0.0));
        assert_eq!(edges(&ed, &win), (14.0, 14.0));
        (ed.scroll_x, ed.scroll_y) = (384.0, 328.0);
        for b in bars(&ed, &win) { assert_eq!(b.at, b.free(), "scrolled to the end: the thumb at its end") }
        ed.sp = 1.5;
        assert!(bars(&ed, &win).is_empty() && draw(&ed, &win).is_empty(), "all of the pages in view: none");
        assert_eq!(edges(&ed, &win), (0.0, 0.0));
        // a long score far in: the thumb still long enough to take hold of
        let long = Window { count: 400.0, ..win };
        ed.sp = 9.0;
        assert_eq!(bars(&ed, &long)[0].len, 28.0);
    }

    #[test]
    fn the_thumb_dragged() {
        let (mut ed, win) = view();
        hold(&mut ed, &win, 100.0, 390.0);
        assert_eq!((ed.scroll_x, ed.scroll_y), (0.0, 0.0), "taken hold of: nothing moves");
        let free = bars(&ed, &win)[0].free();
        drag(&mut ed, &Breaks(""), &win, 100.0 + free / 2.0, 200.0).unwrap();
        assert_eq!((ed.scroll_x, ed.scroll_y), (192.0, 0.0), "half its way, half the pages'; the mouse off the bar");
        drag(&mut ed, &Breaks(""), &win, 5000.0, 390.0).unwrap();
        assert_eq!(ed.scroll_x, 384.0, "to the end, no further");
        drag(&mut ed, &Breaks(""), &win, 100.0, 390.0).unwrap();
        assert_eq!(ed.scroll_x, 0.0, "back where it was taken");
    }

    #[test]
    fn a_press_on_the_track() {
        let (mut ed, win) = view();
        hold(&mut ed, &win, 590.0, 380.0);
        assert_eq!((ed.scroll_x, ed.scroll_y), (0.0, 328.0), "past the thumb: brought there");
        drag(&mut ed, &Breaks(""), &win, 590.0, 370.0).unwrap();
        assert!(ed.scroll_y < 328.0 && ed.scroll_y > 290.0, "...and held: {}", ed.scroll_y);
        assert!(at(&ed, &win, 590.0, 390.0).is_none(), "the corner is neither's");
    }
}
