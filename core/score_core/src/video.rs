//! Video export's timeline: what the video shows at each moment. The score's lines in written order (repeats
//! not unrolled: each line once), each a segment with its time in the project (seconds) and the cursor's way
//! across it: knots at the layout's time map's points (the notes' onsets), straight between them, as the play
//! cursor goes. Worked out once from the layout, the pages and the project's tempo (tick to seconds), it needs
//! nothing else after: a frame at a time is the page shown, the part of it in view (the page, or the line
//! followed) and the cursor, in mm on the page, as the export's pages draw it (render.rs's geo).
//!
//! Kept as segments so that repeats can be unrolled later: a segment a pass, the same line again.

use score_host::Host;
use serde_json::{json, Value};

use crate::layout::Layout;
use crate::pages::{Pages, System};
use crate::render::Fold;
use crate::theory::TPQ;

/// how far past the last bar the video goes (seconds): the sound's tail, the last frame held
pub const TAIL: f64 = 2.0;

/// what the video keeps in view: a page at a time (the whole page), or the line being played
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Follow { Page, System }

/// a box on a page (mm, from its top left corner)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect { pub x: f64, pub y: f64, pub w: f64, pub h: f64 }

/// the cursor: across the line's staves at x, from y1 down to y2 (mm on the page)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cursor { pub x: f64, pub y1: f64, pub y2: f64 }

/// one line of the score as the video plays it: its place among the pages' lines (0-based), its page
/// (1-based), when it starts and ends (seconds, the project's), the cursor's knots (seconds, x on the page
/// in mm; the first at its start, the last at its end), the line's box and the cursor's height on the page
#[derive(Clone, Debug, PartialEq)]
pub struct Segment { pub system: usize, pub page: usize, pub t0: f64, pub t1: f64, pub knots: Vec<(f64, f64)>, pub line: Rect, pub y1: f64, pub y2: f64 }

/// what a frame shows: its drawing in the video's list (1-based: `Timeline::drawing`), the part of the page in
/// view, the cursor (none: hidden)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame { pub page: usize, pub view: Rect, pub cursor: Option<Cursor> }

/// the video's timeline: its lines in order, the paper, how many pages, when it starts and ends (seconds, the
/// project's: the first bar's start, the last's end and the tail)
#[derive(Clone, Debug, PartialEq)]
pub struct Timeline { pub segments: Vec<Segment>, pub paper: (f64, f64), pub pages: usize, pub start: f64, pub end: f64 }

/// where a line's bars start on its page (mm), less its first x: as render.rs's geo places it, past its names, the
/// indent and its header as drawn (the clefs and key at a line's start but the first's; not pages' estimate of it)
fn page_x0(lay: &Layout, pg: &Pages, sy: &System) -> f64 {
    let header = if sy.m1 > 1 { crate::layout::margin(lay, sy.m1, sy.hidden.as_deref()).1 } else { 0.0 };
    pg.paper.margin + (sy.names_w + lay.left + header - sy.xa) * pg.space
}
/// ...and its y for a y of the layout
fn page_y(pg: &Pages, sy: &System, y: f64) -> f64 { pg.paper.margin + (sy.y + y) * pg.space }

/// the cursor's top and bottom on a line (layout spaces): from over its first staff shown to under its last,
/// as the editor's play cursor (over.rs's cursor)
fn cursor_span(lay: &Layout, sy: &System) -> (f64, f64) {
    let (Some(first), Some(last)) = (lay.staves.first(), lay.staves.last()) else { return (0.0, 0.0) };
    let (mut y1, mut y2) = (first.top - 2.0, last.top + 6.0);
    if let Some(f) = Fold::of(sy, lay) {
        let mut shown = lay.staves.iter().enumerate().filter_map(|(i, s)| Some((s.top, f.staff_dy(i)?)));
        let first = shown.next();
        if let (Some((t1, up1)), Some((t2, up2))) = (first, shown.next_back().or(first)) { (y1, y2) = (t1 - 2.0 - up1, t2 + 6.0 - up2) }
    }
    (y1, y2)
}

/// the room kept over a line's first staff for what's written above it (staff spaces: a tempo mark, a bar number)
const ABOVE: f64 = 5.0;

/// a line's box on its page (mm), what system mode frames: from the margin (its names) to its last barline
/// (`end`), from above its layout's top (`ABOVE`: a tempo mark there may reach into the page's margin, or toward the
/// line before, which isn't drawn: the line is drawn alone) to its layout's bottom. With `credits` (the first line,
/// drawn with page 1's credits over it: render.rs's export_lines), from the page's margin and across it, to take
/// them in: a title centred on the page, a composer at its right
fn line_box(pg: &Pages, sy: &System, height: f64, end: f64, credits: bool) -> Rect {
    let (top, bottom) = (page_y(pg, sy, 0.0), page_y(pg, sy, sy.h.unwrap_or(height)));
    let mut above = top - ABOVE * pg.space;
    let (left, mut right) = (pg.paper.margin, (end + pg.space).min(pg.paper.w - pg.paper.margin).max(pg.paper.margin + 1.0));
    if credits { (above, right) = (above.min(pg.paper.margin), right.max(pg.paper.w - pg.paper.margin)) }
    Rect { x: left, y: above, w: right - left, h: bottom - above }
}

/// the timeline of a score laid out on pages (secs: a tick's time in the project, seconds); none: no bars
pub fn timeline(lay: &Layout, pg: &Pages, secs: &dyn Fn(f64) -> f64) -> Option<Timeline> {
    let mut segments = Vec::new();
    for (k, sy) in pg.systems.iter().enumerate() {
        let (Some(&(a, _)), Some(&(b, len))) = (lay.mticks.get(sy.m1.checked_sub(1)?), lay.mticks.get(sy.m2.checked_sub(1)?)) else { continue };
        let (tick0, tick1) = (a as f64, (b + len) as f64);
        if tick1 <= tick0 { continue }
        let x0 = page_x0(lay, pg, sy);
        let x = |x: f64| x0 + x * pg.space;
        // (its start, the onsets within it, its end at the last bar's barline: the time map's next point is the
        // next line's)
        let start = lay.measures.get(sy.m1 - 1).map_or(sy.xa, |m| m.x);
        let end = lay.measures.get(sy.m2 - 1).map_or(sy.xb, |m| m.x + m.w);
        let mut knots = vec![(secs(tick0), x(crate::layout::x_at(&lay.timemap, tick0).max(start)))];
        knots.extend(lay.timemap.iter().filter(|p| p.0 > tick0 && p.0 < tick1).map(|p| (secs(p.0), x(p.1))));
        knots.push((secs(tick1), x(end)));
        // (time and place both forward: a point out of order, as a grace note's, left out)
        knots.dedup_by(|b, a| b.0 <= a.0 || b.1 < a.1);
        let (y1, y2) = cursor_span(lay, sy);
        let credits = k == 0 && sy.page == 1 && !pg.credit_lines.is_empty();
        let line = line_box(pg, sy, lay.height, knots[knots.len() - 1].1, credits);
        segments.push(Segment { system: k, page: sy.page, t0: knots[0].0, t1: knots[knots.len() - 1].0, knots, line,
                                y1: page_y(pg, sy, y1), y2: page_y(pg, sy, y2) });
    }
    let (start, end) = (segments.first()?.t0, segments.last()?.t1 + TAIL);
    Some(Timeline { segments, paper: (pg.paper.w, pg.paper.h), pages: pg.count, start, end })
}

/// ...with the project's tempo (a project whose tempo can't be read: 120 a quarter)
pub fn of_host(h: &dyn Host, lay: &Layout, pg: &Pages) -> Option<Timeline> {
    let tpq = TPQ as f64;
    timeline(lay, pg, &|tick| h.qn_time(tick / tpq).unwrap_or(tick / tpq * 0.5))
}

impl Rect {
    fn value(&self) -> Value { json!({ "x": self.x, "y": self.y, "w": self.w, "h": self.h }) }
}

impl Timeline {
    /// as JSON: { start, end, paper = { w, h }, pages, segments = { { system (1-based), page, t0, t1, knots = { { t, x } },
    /// line, y1, y2 } } }
    pub fn value(&self) -> Value {
        let segments: Vec<Value> = self.segments.iter().map(|s| json!({
            "system": s.system + 1, "page": s.page, "t0": s.t0, "t1": s.t1, "knots": s.knots.iter().map(|k| json!([k.0, k.1])).collect::<Vec<_>>(),
            "line": s.line.value(), "y1": s.y1, "y2": s.y2,
        })).collect();
        json!({ "start": self.start, "end": self.end, "paper": { "w": self.paper.0, "h": self.paper.1 }, "pages": self.pages, "segments": segments })
    }

    /// ...read back (value's)
    pub fn of_value(v: &Value) -> Option<Timeline> {
        let n = |v: &Value| v.as_f64();
        let rect = |v: &Value| Some(Rect { x: n(&v["x"])?, y: n(&v["y"])?, w: n(&v["w"])?, h: n(&v["h"])? });
        let segments = v["segments"].as_array()?.iter().map(|g| Some(Segment {
            system: (g["system"].as_u64()? as usize).checked_sub(1)?, page: g["page"].as_u64()? as usize, t0: n(&g["t0"])?, t1: n(&g["t1"])?,
            knots: g["knots"].as_array()?.iter().map(|k| Some((n(&k[0])?, n(&k[1])?))).collect::<Option<Vec<_>>>()?,
            line: rect(&g["line"])?, y1: n(&g["y1"])?, y2: n(&g["y2"])?,
        })).collect::<Option<Vec<_>>>()?;
        if segments.is_empty() || segments.iter().any(|s| s.knots.is_empty()) { return None }
        Some(Timeline { segments, paper: (n(&v["paper"]["w"])?, n(&v["paper"]["h"])?), pages: v["pages"].as_u64()? as usize, start: n(&v["start"])?,
                        end: n(&v["end"])? })
    }

    /// how long the video is (seconds)
    pub fn duration(&self) -> f64 { self.end - self.start }

    /// where segment s is drawn in the video's list (1-based; export.rs's write, "video": the pages, then each line
    /// alone): a page at a time, its page; following the lines, its line alone, none of the lines above and below it
    fn drawing(&self, s: &Segment, follow: Follow) -> usize {
        match follow { Follow::Page => s.page, Follow::System => self.pages + s.system + 1 }
    }

    /// the segment playing at t (seconds, the project's): the last one started; before the first, the first
    fn at(&self, t: f64) -> &Segment {
        let k = self.segments.partition_point(|s| s.t0 <= t);
        &self.segments[k.saturating_sub(1)]
    }

    /// what's shown t seconds into the video (follow: the page or the line; cursor: whether it's drawn). Past
    /// the last bar the cursor stays at its end
    pub fn frame(&self, t: f64, follow: Follow, cursor: bool) -> Frame {
        let t = self.start + t;
        let s = self.at(t);
        let k = s.knots.partition_point(|n| n.0 <= t);
        let x = match (k.checked_sub(1).and_then(|i| s.knots.get(i)), s.knots.get(k)) {
            (Some(a), Some(b)) if b.0 > a.0 => a.1 + (b.1 - a.1) * (t - a.0) / (b.0 - a.0),
            (Some(a), _) => a.1,
            (None, _) => s.knots[0].1,
        };
        let view = match follow {
            Follow::Page => Rect { x: 0.0, y: 0.0, w: self.paper.0, h: self.paper.1 },
            Follow::System => s.line,
        };
        Frame { page: self.drawing(s, follow), view, cursor: cursor.then_some(Cursor { x, y1: s.y1, y2: s.y2 }) }
    }

    /// the moments the picture changes other than by the cursor: each segment's start (seconds into the video).
    /// Without the cursor, a frame need only be drawn again there
    pub fn cuts(&self, follow: Follow) -> Vec<f64> {
        let mut out = vec![0.0];
        for w in self.segments.windows(2) {
            if follow == Follow::System || w[1].page != w[0].page { out.push(w[1].t0 - self.start) }
        }
        out
    }
}

/// the video's picture (pixels) and frame rate: YouTube's 4K, 16:9 (VIDEO_EXPORT_PLAN.txt says why)
pub const SIZE: (u32, u32) = (3840, 2160);
pub const FPS: u32 = 30;
/// the room left around a line followed (a share of the frame's each side)
const LINE_ROOM: f64 = 0.04;
/// the cursor's width in the frame (pixels: as the editor's, the same at any size) and colour (the play cursor's:
/// palette's accent), and what's around the page in page mode
const CURSOR_PX: f64 = 6.0;
const CURSOR_RGBA: [f64; 4] = [0x91 as f64 / 255.0, 0x84 as f64 / 255.0, 0xd9 as f64 / 255.0, 0.95];
const SURROUND: [f64; 3] = [0.30, 0.31, 0.34];

/// what one stretch of frames shows: a drawing of the video's list (1-based: a page, or a line alone) placed in the
/// frame (a page's mm to pixels: x · scale + dx, y down from the frame's top), drawn within `clip` (pixels: x, y,
/// w, h) on white, `around` filling the rest
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot { pub page: usize, pub scale: f64, pub dx: f64, pub dy: f64, pub clip: Rect, pub around: [f64; 3] }

/// every frame of a video: the shots, and each frame's shot and cursor (pixels: x, top, bottom; none hidden)
#[derive(Clone, Debug, PartialEq)]
pub struct Film { pub size: (u32, u32), pub fps: u32, pub shots: Vec<Shot>, pub frames: Vec<(usize, Option<Cursor>)> }

/// a view (mm) placed in a frame w × h: page mode, the page as tall as the frame and centred, on the surround;
/// system mode, the line as big as fits within the room kept, centred, on white: the whole frame, since its drawing
/// is the line alone (what it draws past its box, as its lowest notes, there too)
fn shot(page: usize, view: Rect, follow: Follow, (w, h): (f64, f64)) -> Shot {
    let (scale, around) = match follow {
        Follow::Page => (h / view.h, SURROUND),
        Follow::System => (((w * (1.0 - 2.0 * LINE_ROOM)) / view.w).min((h * (1.0 - 2.0 * LINE_ROOM)) / view.h), [1.0; 3]),
    };
    let (dx, dy) = ((w - view.w * scale) / 2.0 - view.x * scale, (h - view.h * scale) / 2.0 - view.y * scale);
    let clip = match follow {
        Follow::Page => Rect { x: dx + view.x * scale, y: dy + view.y * scale, w: view.w * scale, h: view.h * scale },
        Follow::System => Rect { x: 0.0, y: 0.0, w, h },
    };
    Shot { page, scale, dx, dy, clip, around }
}

impl Timeline {
    /// the video's frames, at `fps` from its start to its end, in a picture `size` (pixels)
    pub fn film(&self, follow: Follow, cursor: bool, size: (u32, u32), fps: u32) -> Film {
        let n = (self.duration() * fps as f64).ceil().max(1.0) as usize;
        let (mut shots, mut frames) = (Vec::<Shot>::new(), Vec::with_capacity(n));
        let wh = (size.0 as f64, size.1 as f64);
        for k in 0..n {
            let f = self.frame(k as f64 / fps as f64, follow, cursor);
            let sh = shot(f.page, f.view, follow, wh);
            if shots.last() != Some(&sh) { shots.push(sh) }
            let c = f.cursor.map(|c| Cursor { x: c.x * sh.scale + sh.dx, y1: c.y1 * sh.scale + sh.dy, y2: c.y2 * sh.scale + sh.dy });
            frames.push((shots.len() - 1, c));
        }
        Film { size, fps, shots, frames }
    }
}

impl Film {
    /// as the per-OS encoders read it, a line each:
    /// "V w h fps frames", "C r g b a width" (the cursor: its colour, its width in pixels),
    /// "S page scale dx dy clipx clipy clipw cliph r g b" a shot (page 1-based, the colour around it), then
    /// "F shot x y1 y2" a frame (shot 0-based; "F shot": no cursor)
    pub fn text(&self) -> String {
        use std::fmt::Write;
        let mut t = String::with_capacity(self.frames.len() * 24 + self.shots.len() * 80);
        let [r, g, b, a] = CURSOR_RGBA;
        let _ = writeln!(t, "V {} {} {} {}", self.size.0, self.size.1, self.fps, self.frames.len());
        let _ = writeln!(t, "C {r:.4} {g:.4} {b:.4} {a:.4} {CURSOR_PX}");
        for s in &self.shots {
            let ([r, g, b], c) = (s.around, &s.clip);
            let _ = writeln!(t, "S {} {:.6} {:.3} {:.3} {:.3} {:.3} {:.3} {:.3} {r:.4} {g:.4} {b:.4}", s.page, s.scale, s.dx, s.dy, c.x, c.y, c.w, c.h);
        }
        for (k, c) in &self.frames {
            let _ = match c { Some(c) => writeln!(t, "F {k} {:.2} {:.2} {:.2}", c.x, c.y1, c.y2), None => writeln!(t, "F {k}") };
        }
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{BarPlace, StaffInfo};
    use crate::pages::Paper;

    /// four bars of 4/4 (960 a quarter), 20 spaces wide each, a note on each beat; two lines of two bars, the
    /// second on page 2 unless `one_page`; two staves 10 spaces apart
    fn score(one_page: bool) -> (Layout, Pages) {
        let measures: Vec<BarPlace> = (0..4).map(|m| BarPlace { x: 10.0 + 20.0 * m as f64, w: 20.0, ..BarPlace::default() }).collect();
        let timemap: Vec<(f64, f64)> = (0..16).map(|q| (q as f64 * 960.0, 12.0 + 5.0 * q as f64)).collect();
        let staff = |top: f64| StaffInfo { top, clef: "treble".into(), ..StaffInfo::default() };
        let lay = Layout { measures, timemap, mticks: (0..4).map(|m| (m * 3840, 3840)).collect(), staves: vec![staff(0.0), staff(10.0)],
                           left: 2.0, height: 16.0, ..Layout::default() };
        let line = |m1: usize, page: usize, y: f64, xa: f64| System { m1, m2: m1 + 1, page, y, xa, xb: xa + 40.0, names_w: 3.0, ..System::default() };
        let systems = vec![line(1, 1, 5.0, 10.0), line(3, if one_page { 1 } else { 2 }, if one_page { 30.0 } else { 0.0 }, 50.0)];
        (lay, Pages { paper: Paper::default(), systems, space: 1.75, count: 2, ..Pages::default() })
    }
    /// 120 a quarter: half a second a beat, the score starting 1 s into the project
    fn secs(tick: f64) -> f64 { 1.0 + tick / 960.0 * 0.5 }
    fn close(a: f64, b: f64) -> bool { (a - b).abs() < 1e-9 }

    #[test]
    fn its_segments_in_written_order() {
        let (lay, pg) = score(false);
        let tl = timeline(&lay, &pg, &secs).unwrap();
        assert_eq!(tl.segments.len(), 2);
        assert!(close(tl.start, 1.0) && close(tl.end, 1.0 + 8.0 + TAIL) && close(tl.duration(), 8.0 + TAIL), "{} {}", tl.start, tl.end);
        let (a, b) = (&tl.segments[0], &tl.segments[1]);
        assert_eq!((a.page, b.page, a.system, b.system), (1, 2, 0, 1));
        assert!(close(a.t0, 1.0) && close(a.t1, 5.0) && close(b.t0, 5.0) && close(b.t1, 9.0));
        assert_eq!(a.knots.len(), 1 + 7 + 1, "its start, the onsets within it, its end");
        // (x on the page: margin + (names + indent + no header - xa + x) * space)
        let px = |x: f64| 12.0 + (3.0 + 2.0 - 10.0 + x) * 1.75;
        assert!(close(a.knots[0].1, px(12.0)) && close(a.knots[1].1, px(17.0)) && close(a.knots[8].1, px(50.0)), "{:?}", a.knots);
        assert!(close(a.y1, 12.0 + (5.0 - 2.0) * 1.75) && close(a.y2, 12.0 + (5.0 + 16.0) * 1.75), "over the first staff, under the last");
        // (its box: from the margin to a space past its last barline at 90.75 mm; from 5 spaces over its top (into the
        // page's margin: nothing above it) to its layout's bottom)
        let r = a.line;
        assert!(close(r.x, 12.0) && close(r.y, 12.0) && close(r.w, 90.75 + 1.75 - 12.0) && close(r.h, 16.0 * 1.75 + 5.0 * 1.75), "{r:?}");
    }

    #[test]
    fn a_frame_at_a_time() {
        let (lay, pg) = score(false);
        let tl = timeline(&lay, &pg, &secs).unwrap();
        let px = |x: f64| 12.0 + (3.0 + 2.0 - 10.0 + x) * 1.75;
        let f = tl.frame(0.0, Follow::Page, true);
        assert_eq!((f.page, f.view), (1, Rect { x: 0.0, y: 0.0, w: 210.0, h: 297.0 }));
        assert!(close(f.cursor.unwrap().x, px(12.0)));
        let f = tl.frame(0.25, Follow::Page, true);
        assert!(close(f.cursor.unwrap().x, px(14.5)), "halfway to the second beat: {:?}", f.cursor);
        // (following the lines: each one's own drawing, after the two pages)
        let f = tl.frame(3.75, Follow::System, true);
        assert!(close(f.cursor.unwrap().x, (px(47.0) + px(50.0)) / 2.0) && f.page == 3, "the last beat, toward the barline: {:?}", f.cursor);
        let f = tl.frame(4.0, Follow::System, false);
        assert_eq!((f.page, f.view, f.cursor), (4, tl.segments[1].line, None), "the next line, drawn alone; no cursor");
        let f = tl.frame(9.5, Follow::Page, true);
        assert!(f.page == 2 && close(f.cursor.unwrap().x, tl.segments[1].knots.last().unwrap().1), "in the tail: held at the end");
        assert_eq!(tl.frame(-1.0, Follow::Page, true), tl.frame(0.0, Follow::Page, true), "before it: its first frame");
    }

    #[test]
    fn where_the_picture_changes() {
        let (lay, pg) = score(false);
        let tl = timeline(&lay, &pg, &secs).unwrap();
        assert_eq!((tl.cuts(Follow::Page), tl.cuts(Follow::System)), (vec![0.0, 4.0], vec![0.0, 4.0]));
        let (lay, pg) = score(true);
        let tl = timeline(&lay, &pg, &secs).unwrap();
        assert_eq!((tl.cuts(Follow::Page), tl.cuts(Follow::System)), (vec![0.0], vec![0.0, 4.0]), "both lines on one page");
    }

    #[test]
    fn a_tempo_change_and_no_bars() {
        let (lay, pg) = score(true);
        // (twice as slow from bar 3)
        let slow = |tick: f64| if tick <= 7680.0 { tick / 1920.0 } else { 4.0 + (tick - 7680.0) / 960.0 };
        let tl = timeline(&lay, &pg, &slow).unwrap();
        assert!(close(tl.segments[1].t0, 4.0) && close(tl.segments[1].t1, 12.0) && close(tl.end, 12.0 + TAIL));
        let f = tl.frame(5.0, Follow::Page, true);
        let s = &tl.segments[1];
        assert!(close(f.cursor.unwrap().x, s.knots[1].1), "a beat (a second) into the slow line: its second onset");
        assert!(timeline(&Layout::default(), &Pages::default(), &secs).is_none());
    }

    #[test]
    fn a_film_of_shots_and_frames() {
        let (lay, pg) = score(false);
        let tl = timeline(&lay, &pg, &secs).unwrap();
        // (8 s of music and the tail: 10 s, 300 frames at 30)
        let pages = tl.film(Follow::Page, true, SIZE, FPS);
        assert_eq!((pages.frames.len(), pages.shots.len()), (300, 2), "a shot a page");
        let s = pages.shots[0];
        assert!(close(s.scale * 297.0, 2160.0) && close(s.clip.h, 2160.0) && close(s.clip.x * 2.0 + s.clip.w, 3840.0), "as tall as the frame, centred: {s:?}");
        assert_eq!(pages.frames[0].0, 0);
        assert_eq!(pages.frames[4 * 30].0, 1, "page 2 from the second line's start, 4 s in");
        let (f0, f1) = (pages.frames[0].1.unwrap(), pages.frames[15].1.unwrap());
        assert!(f1.x > f0.x && close(f0.y1, tl.segments[0].y1 * s.scale + s.dy), "the cursor in pixels, moving on");
        assert!(pages.frames.iter().all(|f| f.1.is_some_and(|c| c.x >= s.clip.x && c.x <= s.clip.x + s.clip.w)));

        let (lay, pg) = score(true);
        let tl = timeline(&lay, &pg, &secs).unwrap();
        let lines = tl.film(Follow::System, false, SIZE, FPS);
        assert_eq!(lines.shots.len(), 2, "a shot a line, though on one page");
        let (l, v) = (lines.shots[0], tl.segments[0].line);
        let (w, h) = (v.w * l.scale, v.h * l.scale);
        assert!(close(w, 3840.0 * 0.92) || close(h, 2160.0 * 0.92), "as big as fits: {w} {h}");
        assert!(w <= 3840.0 * 0.92 + 1e-6 && h <= 2160.0 * 0.92 + 1e-6);
        assert!(close(v.x * l.scale + l.dx + w / 2.0, 1920.0) && close(v.y * l.scale + l.dy + h / 2.0, 1080.0), "centred");
        assert_eq!((l.page, lines.shots[1].page), (3, 4), "each line's own drawing, after the pages: none of the lines above and below it");
        assert!(l.clip == Rect { x: 0.0, y: 0.0, w: 3840.0, h: 2160.0 } && l.around == [1.0; 3], "on white, nothing of it cut: {:?}", l.clip);
        assert!(lines.frames.iter().all(|f| f.1.is_none()), "the cursor hidden");

        let t = pages.text();
        let ls: Vec<&str> = t.lines().collect();
        assert_eq!((ls[0], ls.len()), ("V 3840 2160 30 300", 2 + 2 + 300));
        assert!(ls[1] == "C 0.5686 0.5176 0.8510 0.9500 6" && ls[2].starts_with("S 1 ") && ls[4].starts_with("F 0 "));
        assert_eq!(lines.text().lines().nth(4), Some("F 0"));
        assert_eq!(Timeline::of_value(&tl.value()), Some(tl.clone()), "read back as written");
        assert_eq!(Timeline::of_value(&json!({ "segments": [] })), None);
    }

    #[test]
    fn a_line_framed_alone() {
        // (a title on page 1, its baseline 3 spaces under the margin, the first line 5 spaces under it; the second
        // line on page 1 too, its top 3 spaces under the first's cursor)
        let (lay, mut pg) = score(true);
        pg.credit_lines = vec![("title", 3.0, 3.0, "center", true)];
        pg.systems[0].y = 8.0;
        pg.systems[1].y = 8.0 + 16.0 + 3.0;
        let tl = timeline(&lay, &pg, &secs).unwrap();
        let (a, b) = (&tl.segments[0], &tl.segments[1]);
        // (the first drawn with the title over it, its box from the page's margin and across it, to the margin
        // on its right: the title centred on the page, though the line ends short of it)
        assert!(close(a.line.y, 12.0) && close(a.line.x, 12.0) && close(a.line.w, 210.0 - 24.0), "the title in it: {:?}", a.line);
        assert!(close(a.line.h, (8.0 + 16.0) * 1.75), "to the line's bottom: {:?}", a.line);
        // (the next 5 spaces over its top, whatever is over it: the line before, not drawn with it)
        assert!(close(b.line.y, 12.0 + (27.0 - 5.0) * 1.75) && b.line.y < a.y2, "over the line before's cursor: {:?} {}", b.line, a.y2);
        assert!(b.line.w < 210.0 - 24.0, "to its own end: {:?}", b.line);
        // (no credits: the first as any other, 5 spaces over its top)
        pg.credit_lines.clear();
        let a = timeline(&lay, &pg, &secs).unwrap().segments[0].line;
        assert!(close(a.y, 12.0 + (8.0 - 5.0) * 1.75) && a.w < 210.0 - 24.0, "{a:?}");
        assert_eq!(Timeline::of_value(&tl.value()).map(|t| t.pages), Some(2), "its pages kept: where its lines' own drawings start");
    }
}
