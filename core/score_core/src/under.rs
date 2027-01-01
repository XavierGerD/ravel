//! What's under the mouse (was Score
//! Editor.lua's hit tests: PV.line_point, to_score, PV.fold_hit, hit_note, hit_mark, PV.staff_point,
//! PV.staff_at, slur_pin_at, PV.hairpin_pin_at, PV.anchor_at, PV.trill_handle_at, PV.break_at,
//! PV.barline_at, bar_at, PV.mark_target and PV.mouse_fact, which answered mouse.rs's questions one
//! at a time). A point of the window on the page line nearest it, then what's drawn there: on a line
//! with staves hidden or spaced by hand, where that line draws it, not where it was laid out.

use score_host::Host;
use serde_json::Value;

use crate::editor::{Editor, Window};
use crate::layout::{Layout, MarkRec};
use crate::model::Staff;
use crate::pages::{Pages, System};
use crate::project;
use crate::scrollbars;
use crate::query;
use crate::render::Fold;
use crate::select_acts::bar_at;
use crate::stem_acts::Drawn;
use crate::theory::TPQ;

/// how near a marking's handle the mouse has to be, in points: a slur's or a hairpin's pin (around
/// it), a beam's or a stem's end and a trill line's (each way); a break's mark (past its edges)
const PIN: f64 = 8.0;
const ANCHOR: f64 = 6.0;
const TRILL: f64 = 7.0;
const BREAK: f64 = 3.0;
/// a break's mark: its box's side, how far left of its line's end and over the first staff's top it starts
/// (spaces; drawn there: over.rs)
pub(crate) const BREAK_BOX: (f64, f64, f64) = (1.6, 2.2, 3.4);
/// ...a barline (either side), a slur's or a beam's line across the staves: in spaces
const BARLINE: f64 = 0.35;
/// ...and a barline at the least, in points (either side: at most zooms 0.35 spaces is a pixel or two)
const BARLINE_PT: f64 = 5.0;
const SLUR: f64 = 0.7;
/// how far from its middle a staff's name is still clicked (spaces)
const NAME: f64 = 4.0;

/// how far left of its line a name's + may go (the longest name's), in staff spaces: the names' size twice
pub(crate) const PLUS_ROOM: f64 = 2.0 * crate::pages::NAME_SIZE;
/// how far either side of a velocity's bar it's taken hold of (spaces): less than a chord's bars are apart
const LANE_HALF: f64 = 0.3;

/// the mouse on a page line: the line (its place among the pages', 0-based), and where that is on it,
/// in layout units, as the line is drawn (its hidden staves left out, its spaced ones moved)
struct OnLine<'a> { at: usize, sy: &'a System, x: f64, y: f64, fold: Option<Fold> }

/// the mouse on a staff: the nearest shown on its line (1-based), and where that is as laid out
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place { pub x: f64, pub y: f64, pub staff: usize, /** its line, 1-based */ pub line: usize }

/// a note or a rest a marking dragged sideways goes to: its tick, its middle
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Goal { pub tick: i64, pub x: f64, pub y: f64 }

/// the score under the mouse, in the window as the pages are in it
pub struct Under<'a> {
    pub lay: &'a Layout, pub staves: &'a [Staff], h: &'a dyn Host, ed: &'a Editor, win: Window, pages: &'a Pages,
    mx: f64, my: f64, on: OnLine<'a>,
}

/// where the barline ending bar m (0-based) is drawn across, as layout.rs draws it: the score's last and a repeat's end
/// a thin and a thick line, 0.9 spaces, others one thin line
pub(crate) fn drawn_barline(lay: &Layout, m: usize) -> Option<(f64, f64)> {
    let b = lay.measures.get(m)?;
    let ends = m + 1 == lay.measures.len() || lay.marks.iter().any(|k| k.kind == "repeat" && k.name.as_deref() == Some("end") && k.bar == Some(m as i64));
    let x2 = b.x + b.w;
    Some((x2 - if ends { 0.9 } else { crate::layout::BARLINE }, x2))
}
/// where a barline through staff i (0-based) is drawn down, as layout.rs draws it: from the top line of the first staff
/// it goes through (a grand staff's, a bracket's: layout.rs's bar_spans) to the bottom line of the last
pub(crate) fn barline_span(lay: &Layout, i: usize) -> Option<(f64, f64)> {
    let (a, b) = barline_staves(lay, i)?;
    Some((lay.staves.get(a)?.top, lay.staves.get(b)?.top + 4.0))
}
/// the staves (0-based, first and last) a barline through staff i goes through
pub(crate) fn barline_staves(lay: &Layout, i: usize) -> Option<(usize, usize)> {
    crate::layout::bar_spans(&lay.staves).into_iter().find(|&(a, b)| i >= a && i <= b).filter(|&(_, b)| b < lay.staves.len())
}

/// how far c is out of a to a + len
fn off(c: f64, a: f64, len: f64) -> f64 { if c < a { a - c } else if c > a + len { c - a - len } else { 0.0 } }

impl<'a> Under<'a> {
    /// the mouse of an op (mx, my; view: the window, as PV.view gives it: editor::Window); none: no score there
    pub fn of(h: &'a dyn Host, ed: &'a Editor, lay: &'a Layout, staves: &'a [Staff], pages: Option<&'a Pages>, op: &Value) -> Result<Option<Under<'a>>, String> {
        let win = Window::of(op.get("view").unwrap_or(&Value::Null), pages)?;
        let (Some(win), Some(pages)) = (win, pages) else { return Ok(None) };
        let num = |k: &str| op.get(k).and_then(Value::as_f64).ok_or_else(|| format!("mouse: no {k}"));
        let (mx, my) = (num("mx")?, num("my")?);
        let mut near: Option<(f64, usize, f64, f64)> = None;
        for (at, sy) in pages.systems.iter().enumerate() {
            let r = ed.line_rect(&win, lay, sy);
            let d = off(mx, r.x, r.w) + off(my, r.y, r.h);
            if near.is_none_or(|n| d < n.0) { near = Some((d, at, r.ox, r.oy)) }
        }
        Ok(near.map(|(_, at, ox, oy)| {
            let sy = &pages.systems[at];
            let on = OnLine { at, sy, x: (mx - ox) / ed.sp, y: (my - oy) / ed.sp, fold: Fold::of(sy, lay) };
            Under { h, ed, win, lay, staves, pages, mx, my, on }
        }))
    }

    /// the scrollbar under the mouse
    pub(crate) fn scrollbar(&self) -> Option<scrollbars::Bar> { scrollbars::at(self.ed, &self.win, self.mx, self.my) }
    fn px(&self, v: f64) -> f64 { (v * self.win.ui + 0.5).floor() }
    fn drawn(&self) -> Drawn<'a> { Drawn { lay: self.lay, staves: self.staves, pages: Some(self.pages) } }
    fn hides(&self, i: usize) -> bool { self.on.sy.hidden.as_ref().and_then(|h| h.get(i).copied()).unwrap_or(false) }
    /// how far across the score the mouse is (layout units)
    pub fn x(&self) -> f64 { self.on.x }
    /// how far down it is as laid out (its line's bands turned back)
    fn y(&self) -> f64 { self.on.sy.unfolded(self.on.y) }

    /// the staff the mouse is on, the nearest its line shows, and where that is there
    pub fn place(&self) -> Place {
        let up = |i: usize| self.on.fold.as_ref().and_then(|f| f.staff_dy(i)).unwrap_or(0.0);
        let mut best = (0, f64::INFINITY);
        for (i, s) in self.lay.staves.iter().enumerate().filter(|&(i, _)| !self.hides(i)) {
            let d = (self.on.y - (s.top + 2.0 - up(i))).abs();
            if d < best.1 { best = (i, d) }
        }
        Place { x: self.on.x, y: self.on.y + up(best.0), staff: best.0 + 1, line: self.on.at + 1 }
    }

    /// What find finds under the mouse. On a line with its staves moved each staff's drawing goes with
    /// it, past its own band, so the mouse is tried as each shown staff's (the nearest first: a dynamic
    /// under a staff of high notes can be far from its middle), a hit taken only from the staff it's drawn
    /// on (drawn), or one that moved as much; one of no staff (a tempo marking) where the bands have it.
    fn moved(&self, find: impl Fn(f64, f64) -> Option<usize>, drawn: impl Fn(usize) -> Option<usize>) -> Option<usize> {
        let on = &self.on;
        let Some(f) = &on.fold else { return find(on.x, on.y) };
        let mut near: Vec<(f64, f64)> = self.lay.staves.iter().enumerate()
            .filter_map(|(i, s)| f.staff_dy(i).map(|up| ((on.y - (s.top + 2.0 - up)).abs(), up))).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.iter().find_map(|&(_, up)| find(on.x, on.y + up).filter(|&h| drawn(h).and_then(|i| f.staff_dy(i)) == Some(up)))
            .or_else(|| find(on.x, self.y()).filter(|&h| drawn(h).is_none()))
    }
    /// the notehead under the mouse (its place in the layout, 0-based)
    pub fn note(&self) -> Option<usize> {
        self.moved(|x, y| query::note_at(self.lay, self.staves, x, y), |i| {
            let h = &self.lay.hits[i];                   // (a crossed chord: on the other staff)
            usize::try_from(h.staff as i64 + self.staves[h.ev.0].ev(h.ev.1).cross.unwrap_or(0) - 1).ok()
        })
    }
    pub fn note_selected(&self, i: usize) -> bool { query::is_selected(&self.lay.hits[i], self.staves) }
    /// the marking under the mouse (its place in the layout, 0-based). On a line with its staves moved a
    /// slur across the staves is where its curve is made again (B54), a beam across them where the room
    /// puts it (B56)
    pub fn mark(&self) -> Option<usize> {
        if let Some(f) = &self.on.fold {
            let of = |kind: &'static str| self.lay.marks.iter().enumerate()
                .filter(move |(_, m)| m.kind == kind && m.staff.is_none_or(|s| !self.hides(s.wrapping_sub(1)))).map(|(i, m)| (i, m));
            if let Some((i, _)) = of("slur").find(|(_, m)| self.on_slur(m, f)) { return Some(i) }
            if let Some((i, _)) = of("beam").find(|(_, m)| self.on_beam(m, f)) { return Some(i) }
        }
        let d = self.drawn();
        // (those across the staves of a line with its staves moved: where it draws them, just looked at)
        let folded = self.on.fold.is_some();
        let across = |m: &MarkRec| m.kind == "slur" && m.curve.as_ref().is_some_and(|c| c.fold.is_some()) || m.kind == "beam" && m.bm.is_some();
        self.moved(|x, y| query::mark_at_of(self.lay, x, y, |m| !(folded && across(m))), |i| d.mark_staff(&self.lay.marks[i]))
    }
    fn on_slur(&self, m: &MarkRec, f: &Fold) -> bool {
        let (x, y) = (self.on.x, self.on.y);
        let Some((c, s)) = m.curve.as_ref().and_then(|c| Some((c, c.fold.as_ref()?))) else { return false };
        if x < m.x1 - 1.0 || x > m.x2 + 1.0 { return false }
        let made = m.staff.and_then(|o| f.slur(s, o.checked_sub(1)?));
        let q = made.as_ref().unwrap_or(&c.pts);         // (an end on a hidden staff: as laid out)
        (0..=32).any(|i| { let (a, b) = query::bezier(q, i as f64 / 32.0); (a - x).powi(2) + (b - y).powi(2) <= SLUR * SLUR })
    }
    fn on_beam(&self, m: &MarkRec, f: &Fold) -> bool {
        let (Some(&[a, b, ..]), Some(&[x1, y1, x2, y2, near, ..])) = (m.bm.as_deref(), m.hit.as_deref()) else { return false };
        if x2 <= x1 { return false }
        let t = (self.on.x - x1) / (x2 - x1);
        let (a, b) = (f.smooth(a), f.smooth(b));
        (0.0..=1.0).contains(&t) && (self.on.y + a + (b - a) * t - (y1 + (y2 - y1) * t)).abs() <= near
    }

    /// where a point (x, how far down the pages it's drawn: spaces) is in the window
    fn window(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let sy = self.drawn().line(x)?;
        let r = self.ed.line_rect(&self.win, self.lay, sy);
        Some((r.ox + x * self.ed.sp, r.oy + (y - sy.y) * self.ed.sp))
    }
    /// ...a marking's, laid out at (x, y)
    fn window_of(&self, m: &MarkRec, x: f64, y: f64) -> Option<(f64, f64)> { self.window(x, self.drawn().mark_y(m, x, y)) }
    /// the nearest of these points (from 1) within so many points of the mouse
    fn nearest(&self, points: impl Iterator<Item = Option<(f64, f64)>>) -> Option<usize> {
        let mut best: Option<(usize, f64)> = None;
        for (k, p) in points.enumerate() {
            let Some((x, y)) = p else { continue };
            let d = ((x - self.mx).powi(2) + (y - self.my).powi(2)).sqrt();
            if d <= self.px(PIN) && best.is_none_or(|b| d < b.1) { best = Some((k + 1, d)) }
        }
        best.map(|b| b.0)
    }
    /// whether the mouse is within so many points of one, each way
    fn at(&self, p: Option<(f64, f64)>, near: f64) -> bool {
        p.is_some_and(|(x, y)| (x - self.mx).abs() <= self.px(near) && (y - self.my).abs() <= self.px(near))
    }

    /// the marking selected
    pub fn selected(&self) -> Option<&'a MarkRec> { self.lay.marks.get(self.ed.mark.as_ref()?.i.checked_sub(1)?) }
    /// the selected slur's pin under the mouse: 1 its start, 2 and 3 its handles, 4 its end
    pub fn slur_pin(&self) -> Option<usize> {
        let m = self.selected()?;
        let c = m.curve.as_ref()?;
        // (across the staves, on a line with them moved: its curve made again there)
        let made = c.fold.as_ref().and_then(|s| {
            let sy = self.drawn().line((c.pts[0] + c.pts[6]) / 2.0)?;
            let r = self.ed.line_rect(&self.win, self.lay, sy);
            Some((r, Fold::of(sy, self.lay)?.slur(s, m.staff?.checked_sub(1)?)?))
        });
        self.nearest((0..4).map(|k| match &made {
            Some((r, q)) => Some((r.ox + q[2 * k] * self.ed.sp, r.oy + q[2 * k + 1] * self.ed.sp)),
            None => self.window_of(m, c.pts[2 * k], c.pts[2 * k + 1]),
        }))
    }
    /// the selected hairpin's end under the mouse: 1 its start, 2 its end
    pub fn hairpin_end(&self) -> Option<usize> {
        let m = self.selected().filter(|m| m.kind == "pin")?;
        let a = m.anchors.as_deref().filter(|a| a.len() >= 4)?;
        self.nearest((0..2).map(|k| self.window_of(m, a[2 * k], a[2 * k + 1])))
    }
    /// the selected beam's end under the mouse (1 or 2), or the selected flag's stem tip (1)
    pub fn anchor(&self) -> Option<usize> {
        let m = self.selected()?;
        let a = m.anchors.as_deref()?;
        let d = self.drawn();
        (0..a.len() / 2).find(|&k| self.at(self.window(a[2 * k], d.end_y(m, k)), ANCHOR)).map(|k| k + 1)
    }
    /// whether the mouse is on the selected trill line's end
    pub fn trill_end(&self) -> bool {
        self.selected().filter(|m| m.name.as_deref() == Some("tl")).and_then(|m| Some((m, m.hx?, m.hy?)))
            .is_some_and(|(m, x, y)| self.at(self.window_of(m, x, y), TRILL))
    }

    /// the bar (0-based) whose break's mark is under the mouse: over the first staff, at the end of the line
    /// a break by hand ends
    pub fn a_break(&self) -> Option<i64> {
        if self.ed.focus.is_some() { return None }      // (Focus on staves: none shown)
        let breaks = project::breaks(self.h);
        let (side, left, over) = BREAK_BOX;
        let top = self.lay.staves.first()?.top - over;
        self.pages.systems.iter().find(|sy| {
            if !breaks.iter().any(|(n, k)| n.f() == sy.m2 as f64 - 1.0 && k != b"keep") { return false }
            let r = self.ed.line_rect(&self.win, self.lay, sy);
            let (x, y, size, more) = (r.ox + (sy.xb - left) * self.ed.sp, r.oy + top * self.ed.sp, side * self.ed.sp, self.px(BREAK));
            off(self.mx, x, size) <= more && off(self.my, y, size) <= more
        }).map(|sy| sy.m2 as i64 - 1)
    }
    /// the velocity's bar under the mouse in a MIDI lane: its note's hit (0-based), from its foot up past its cap,
    /// half a space either side of it
    pub fn lane_note(&self) -> Option<usize> {
        let on = &self.on;
        self.lay.lanes.iter().enumerate().filter_map(|(si, at)| Some((si, (*at)?))).filter(|&(si, _)| !self.hides(si) && self.cc_of(si).is_none()).find_map(|(si, at)| {
            let up = on.fold.as_ref().and_then(|f| f.staff_dy(si)).unwrap_or(0.0);
            let (y, top) = (on.y + up, self.lay.staves[si].top + at);
            if y < top || y > top + crate::layout::LANE_H { return None }
            crate::layout::lane_bars(&self.lay.hits, self.staves, si).into_iter()
                .filter(|b| (b.x - on.x).abs() <= LANE_HALF)
                .min_by(|a, b| (a.x - on.x).abs().total_cmp(&(b.x - on.x).abs())).map(|b| b.hit)
        })
    }
    /// staff si's lane's controller (none: the velocities', or no lane)
    fn cc_of(&self, si: usize) -> Option<i64> { self.lay.lane_ccs.get(si).copied().flatten() }
    /// a controller's point under the mouse in a MIDI lane: its staff (0-based), its place among the lane's points
    pub fn lane_point(&self) -> Option<(usize, usize)> {
        let on = &self.on;
        self.lay.lanes.iter().enumerate().filter_map(|(si, at)| Some((si, (*at)?))).filter(|&(si, _)| !self.hides(si) && self.cc_of(si).is_some()).find_map(|(si, at)| {
            let up = on.fold.as_ref().and_then(|f| f.staff_dy(si)).unwrap_or(0.0);
            let (y, top) = (on.y + up, self.lay.staves[si].top + at);
            if y < top || y > top + crate::layout::LANE_H { return None }
            self.lay.lane_pts.get(si)?.iter().enumerate()
                .filter(|(_, p)| (p.x - on.x).abs() <= LANE_HALF && (crate::layout::lane_y(top, p.pt.v).0 - y).abs() <= 0.6)
                .min_by(|a, b| (a.1.x - on.x).abs().total_cmp(&(b.1.x - on.x).abs())).map(|(k, _)| (si, k))
        })
    }
    /// a MIDI lane under the mouse, its line's part of it: its staff (0-based), where across (spaces), its velocity
    /// there (not kept to 0..127), and its line's span across
    pub fn lane_at(&self) -> Option<(usize, f64, f64, f64, f64)> {
        let on = &self.on;
        if on.x < on.sy.xa || on.x > on.sy.xb { return None }
        self.lay.lanes.iter().enumerate().filter_map(|(si, at)| Some((si, (*at)?))).filter(|&(si, _)| !self.hides(si)).find_map(|(si, at)| {
            let up = on.fold.as_ref().and_then(|f| f.staff_dy(si)).unwrap_or(0.0);
            let (y, top) = (on.y + up, self.lay.staves[si].top + at);
            (y >= top && y <= top + crate::layout::LANE_H).then(|| (si, on.x, crate::layout::lane_vel(top, y), on.sy.xa, on.sy.xb))
        })
    }
    /// the MIDI tab shown, the staff (1-based) whose MIDI lane's picker is at the mouse: left of where its line's
    /// staves start, beside its lane
    pub(crate) fn lane_picker(&self) -> Option<usize> {
        if self.ed.ribbon_tab != "midi" { return None }
        let (sp, on) = (self.ed.sp, &self.on);
        let r = self.ed.line_rect(&self.win, self.lay, on.sy);
        if on.sy.names_w <= 0.0 || self.mx < r.x - PLUS_ROOM * sp || self.mx >= r.x + (on.sy.names_w + self.lay.left) * sp { return None }
        self.lay.lanes.iter().enumerate().filter_map(|(si, at)| Some((si, (*at)?))).filter(|&(si, _)| !self.hides(si)).find_map(|(si, at)| {
            let up = on.fold.as_ref().and_then(|f| f.staff_dy(si)).unwrap_or(0.0);
            let (y, top) = (on.y + up, self.lay.staves[si].top + at);
            (y >= top && y <= top + crate::layout::LANE_H).then_some(si + 1)
        })
    }
    /// the MIDI tab shown, the staff (1-based) whose instrument's name is at the mouse, from its + to where its line's
    /// staves start: the whole name opens or closes its lane
    pub(crate) fn midi_name(&self) -> Option<usize> {
        if self.ed.ribbon_tab != "midi" { return None }
        let sp = self.ed.sp;
        let r = self.pages.systems.iter().map(|sy| (sy, self.ed.line_rect(&self.win, self.lay, sy)))
            .find(|(_, r)| self.my >= r.y - NAME * sp && self.my <= r.y + r.h + NAME * sp)
            .filter(|(sy, r)| sy.names_w > 0.0 && self.mx >= r.x - PLUS_ROOM * sp && self.mx < r.x + (sy.names_w + self.lay.left) * sp);
        r?;
        self.named().filter(|&si| self.staves.get(si - 1).is_some_and(|s| s.track.is_some()))
    }
    /// the barline under the mouse: the bar it ends (0-based), the staff there (1-based), and whether it's the line's
    /// first (its system's barline; the bar: the line's first)
    pub fn barline(&self) -> Option<(i64, usize, bool)> { self.barline_within(BARLINE) }
    /// ...or near it, as near as a handle's taken hold of: 5 points either side at the least (over nothing
    /// else: a marking across the barline, a tie's or a slur's, is found first)
    pub fn barline_near(&self) -> Option<(i64, usize, bool)> { self.barline_within(BARLINE.max(self.px(BARLINE_PT) / self.ed.sp)) }
    /// the barline the mouse is within reach (spaces) of, either side of it as it's drawn: the nearest
    fn barline_within(&self, reach: f64) -> Option<(i64, usize, bool)> {
        let p = self.place();
        // (on a staff, or between two a barline goes down through: a grand staff's, a bracket's)
        let (top, bottom) = barline_span(self.lay, p.staff - 1)?;
        if p.y < top - 0.5 || p.y > bottom + 0.5 { return None }
        let sy = self.on.sy;
        let off = |x1: f64, x2: f64| (x1 - p.x).max(p.x - x2).max(0.0);
        // (its line's bars only: the last bar's end on the line before is where this one starts, across)
        let bars = self.lay.measures.iter().enumerate().filter(|&(i, _)| i + 1 >= sy.m1 && i < sy.m2).filter_map(|(i, _)| {
            let (x1, x2) = drawn_barline(self.lay, i)?;
            Some(((i as i64, false), off(x1, x2)))
        });
        // (the line's first: where its staves start, before its clef)
        let x0 = sy.xa - sy.header_w.unwrap_or(0.0);
        let first = (sy.m1 >= 1 && self.ed.page && self.ed.focus.is_none()).then(|| ((sy.m1 as i64 - 1, true), off(x0, x0 + crate::layout::BARLINE)));
        let ((m, start), _) = bars.chain(first).filter(|&(_, d)| d <= reach).min_by(|a, b| a.1.total_cmp(&b.1))?;
        Some((m, p.staff, start))
    }
    /// the bar (0-based) the mouse is over
    pub fn bar(&self) -> Option<i64> { bar_at(self.lay, self.on.x) }
    /// the bars (0-based, first and last) of the line the mouse is on
    pub fn line_bars(&self) -> (i64, i64) { (self.on.sy.m1 as i64 - 1, self.on.sy.m2 as i64 - 1) }

    /// where the music starts across, at the mouse's height: right of its line's names
    pub fn names_end(&self) -> f64 {
        self.pages.systems.iter().find_map(|sy| {
            let r = self.ed.line_rect(&self.win, self.lay, sy);
            (self.my >= r.y && self.my <= r.y + r.h).then(|| (r.x + (sy.names_w + self.lay.left) * self.ed.sp).max(self.win.gutter))
        }).unwrap_or(self.win.gutter)
    }
    /// the staff (1-based) whose name is at the mouse's height, each of a group or a grand staff its own
    pub fn named(&self) -> Option<usize> {
        let sp = self.ed.sp;
        let (sy, r) = self.pages.systems.iter().map(|sy| (sy, self.ed.line_rect(&self.win, self.lay, sy)))
            .find(|(_, r)| self.my >= r.y - NAME * sp && self.my <= r.y + r.h + NAME * sp)?;
        let mut best: Option<(usize, f64)> = None;
        for (i, s) in self.lay.staves.iter().enumerate() {
            let d = (self.my - (r.oy + (sy.folded(s.top) + 2.0) * sp)).abs();
            if d <= NAME * sp && best.is_none_or(|b| d < b.1) { best = Some((i + 1, d)) }
        }
        best.map(|b| b.0)
    }
    /// whether a page is in view from top to bottom
    pub fn page_fits(&self) -> bool { self.win.page_h(self.ed.sp) + 2.0 * self.win.pad <= self.win.h - self.win.toolbar }

    /// the note or the rest a marking dragged sideways goes to: the nearest across, on its staff, of its
    /// voice (a rest of any)
    pub fn goal(&self, m: &MarkRec, voice: i64) -> Option<Goal> {
        nearest_across(heads(self.lay, self.staves, m, voice), self.on.x)
    }
}

/// the first of the nearest to x across
fn nearest_across(heads: impl Iterator<Item = Goal>, x: f64) -> Option<Goal> {
    let mut best: Option<(Goal, f64)> = None;
    for g in heads {
        let d = (g.x - x).abs();
        if best.is_none_or(|b| d < b.1) { best = Some((g, d)) }
    }
    best.map(|b| b.0)
}
/// the noteheads and the rests a marking can belong to: on its staff, of its voice (a rest of any)
fn heads<'a>(lay: &'a Layout, staves: &'a [Staff], m: &MarkRec, voice: i64) -> impl Iterator<Item = Goal> + 'a {
    let staff = m.staff;
    let notes = query::notes(lay, staves, &serde_json::json!({ "staff": staff, "voice": voice })).into_iter().map(move |i| {
        let h = &lay.hits[i];
        Goal { tick: staves[h.ev.0].ev(h.ev.1).tick, x: (h.x1 + h.x2) / 2.0, y: (h.y1 + h.y2) / 2.0 }
    });
    notes.chain(lay.marks.iter().filter(move |r| r.kind == "rest" && r.staff == staff)
        .filter_map(|r| Some(Goal { tick: r.tick? as i64, x: (r.x1 + r.x2) / 2.0, y: (r.y1 + r.y2) / 2.0 })))
}
/// where a tempo mark across x takes effect: the tick of the notehead, the rest or the barline nearest it, of any
/// staff (a barline: its bar's start)
pub(crate) fn beat_at(lay: &Layout, staves: &[Staff], x: f64) -> Option<i64> {
    let heads = lay.hits.iter().filter_map(|h| Some((staves.get(h.ev.0)?.ev(h.ev.1).tick, (h.x1 + h.x2) / 2.0)));
    let rests = lay.marks.iter().filter(|r| r.kind == "rest").filter_map(|r| Some((r.tick? as i64, (r.x1 + r.x2) / 2.0)));
    let bars = lay.measures.iter().zip(&lay.mticks).map(|(b, t)| (t.0, b.x));
    nearest_across(heads.chain(rests).chain(bars).map(|(tick, x)| Goal { tick, x, y: 0.0 }), x).map(|g| g.tick)
}
/// the note or the rest a marking belongs to: at its tick, the nearest its middle
pub(crate) fn owner(lay: &Layout, staves: &[Staff], m: &MarkRec) -> Option<Goal> {
    let voice = m.voice.or_else(|| m.ev.and_then(|(si, r)| staves.get(si)?.ev(r).voice)).unwrap_or(1);
    let tick = m.tick?;
    nearest_across(heads(lay, staves, m, voice).filter(|g| (g.tick as f64 - tick).abs() <= (TPQ / 16) as f64), (m.x1 + m.x2) / 2.0)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::layout::{Curve, SlurFold};
    use crate::pages::Band;
    use score_host::{Cc, Clip};
    use serde_json::json;

    /// a project of nothing but its breaks
    pub(crate) struct Breaks(pub &'static str);
    impl Host for Breaks {
        fn clip_get(&self, _: Clip, _: &str) -> Option<String> { None }
        fn clip_set(&self, _: Clip, _: &str, _: &str) -> bool { false }
        fn midi_hash(&self, _: Clip) -> Option<String> { None }
        fn ccs(&self, _: Clip) -> Vec<Cc> { Vec::new() }
        fn cc_insert(&self, _: Clip, _: &Cc) -> bool { false }
        fn cc_delete(&self, _: Clip, _: i32) -> bool { false }
        fn cc_set_shape(&self, _: Clip, _: i32, _: i32, _: f64) -> bool { false }
        fn cc_sort(&self, _: Clip) {}
        fn project_get_bytes(&self, _: &str, k: &str) -> Option<Vec<u8>> { (k == "breaks").then(|| self.0.as_bytes().to_vec()) }
    }
    /// select_acts.rs's two staves of two bars on one page line (its music from 174 across and 96 down the
    /// window, 4 pixels a space), a barline's staff at 0 and one at 10
    pub(crate) struct Sheet { pub h: Breaks, pub ed: Editor, pub lay: Layout, pub staves: Vec<Staff>, pub pages: Pages }
    impl Sheet {
        pub(crate) fn new() -> Sheet {
            let (lay, staves) = crate::select_acts::tests::score();
            let sy = System { m1: 1, m2: 2, page: 1, y: 5.0, xa: 0.0, xb: 80.0, names_w: 4.0, h: Some(14.0), ..System::default() };
            Sheet { h: Breaks(""), ed: Editor { sp: 4.0, ..Editor::default() }, lay, staves, pages: Pages { systems: vec![sy], space: 2.0, count: 1, ..Pages::default() } }
        }
        /// the first staff hidden, the second drawn 8 spaces higher
        pub(crate) fn hide_first(&mut self) {
            let sy = &mut self.pages.systems[0];
            sy.hidden = Some(vec![true, false]);
            sy.bands = Some(vec![Band { y1: 0.0, y2: 7.0, dy: 0.0 }, Band { y1: 7.0, y2: 14.0, dy: 8.0 }]);
        }
        /// an op of the mouse where the line draws (x, y), its own spaces
        pub(crate) fn op(&self, x: f64, y: f64) -> Value {
            let view = json!({ "layout": true, "w": 1000, "h": 800, "gutter": 0, "toolbar": 30, "ui": 1 });
            let r = self.ed.line_rect(&Window::of(&view, Some(&self.pages)).unwrap().unwrap(), &self.lay, &self.pages.systems[0]);
            json!({ "mx": r.ox + x * 4.0, "my": r.oy + y * 4.0, "view": view, "toolbar_h": 30, "palette_w": 80 })
        }
        fn at<T>(&self, x: f64, y: f64, f: impl FnOnce(&Under) -> T) -> T {
            f(&Under::of(&self.h, &self.ed, &self.lay, &self.staves, Some(&self.pages), &self.op(x, y)).unwrap().unwrap())
        }
    }
    fn near(a: f64, b: f64) -> bool { (a - b).abs() < 1e-9 }

    #[test]
    fn on_a_page_line() {
        let s = Sheet::new();
        assert_eq!(s.at(13.6, 2.2, |u| (u.note(), u.mark(), u.bar(), u.barline())), (Some(1), None, Some(0), None));
        assert_eq!(s.at(13.6, 12.2, |u| (u.note(), u.place().staff)), (Some(5), 2));
        assert_eq!(s.at(13.4, 8.1, |u| (u.note(), u.mark())), (None, Some(0)), "the dynamic");
        assert_eq!(s.at(40.3, 11.0, |u| u.barline()), Some((0, 2, false)));
        assert_eq!(s.at(40.3, 6.0, |u| u.barline()), None, "between the staves");
        assert_eq!(s.at(40.4, 11.0, |u| (u.barline(), u.barline_near())), (None, Some((0, 2, false))));
        assert_eq!(s.at(41.2, 11.0, |u| u.barline_near()), Some((0, 2, false)), "5 points off it (4 pixels a space)");
        assert_eq!(s.at(41.3, 11.0, |u| u.barline_near()), None);
        let p = s.at(20.0, 6.5, |u| u.place());
        assert!(near(p.x, 20.0) && near(p.y, 6.5) && (p.staff, p.line) == (1, 1), "{p:?}");
        // (its names: 4 spaces of them and the 2.5 before the first barline, left of the music)
        assert!(s.at(-0.1, 2.0, |u| u.mx < u.names_end()) && s.at(0.1, 2.0, |u| u.mx >= u.names_end()));
        assert_eq!([-1.9, 2.0, 6.5, 12.0, 15.9, 16.1].map(|y| s.at(-3.0, y, |u| u.named())), [Some(1), Some(1), None, Some(2), Some(2), None]);
        // no score, or no pages yet: nothing there
        let mut op = s.op(0.0, 0.0);
        assert!(Under::of(&s.h, &s.ed, &s.lay, &s.staves, None, &op).unwrap().is_none());
        op["view"] = json!({ "layout": false });
        assert!(Under::of(&s.h, &s.ed, &s.lay, &s.staves, Some(&s.pages), &op).unwrap().is_none());
    }

    #[test]
    fn a_velocitys_bar_in_a_lane() {
        let mut s = Sheet::new();
        for h in s.lay.hits.clone() {
            if let crate::layout::Sel::Note(si, r, k) = h.note { s.staves[si].ev_mut(r).notes[k].vel = Some(64) }
        }
        let bars = crate::layout::lane_bars(&s.lay.hits, &s.staves, 0);
        let b = &bars[0];
        assert!(bars.len() > 1 && bars[1].x - b.x > 1.0, "{bars:?}");
        assert_eq!(s.at(b.x, 6.5, |u| u.lane_note()), None, "no lane");
        s.lay.lanes = vec![Some(5.0), None];        // (from 5 to 11 spaces down)
        assert_eq!([b.x, b.x - 0.29, b.x + 0.29].map(|x| s.at(x, 6.5, |u| u.lane_note())), [Some(b.hit); 3], "on its bar, or half a space by it");
        assert_eq!([b.x + 0.32, b.x - 0.32].map(|x| s.at(x, 6.5, |u| u.lane_note())), [None, None]);
        assert_eq!([4.9, 5.1, 10.9, 11.1].map(|y| s.at(b.x, y, |u| u.lane_note())), [None, Some(b.hit), Some(b.hit), None], "from the lane's top to its foot");
        assert_eq!(bars.iter().map(|b| s.at(b.x, 7.0, |u| u.lane_note())).collect::<Vec<_>>(), bars.iter().map(|b| Some(b.hit)).collect::<Vec<_>>());
        s.hide_first();
        assert_eq!(s.at(b.x, 6.5, |u| u.lane_note()), None, "its staff hidden there: no lane");
    }

    #[test]
    fn an_instruments_name_opens_its_midi_lane() {
        let mut s = Sheet::new();
        for (st, t) in s.staves.iter_mut().zip(["Flute", "Cello"]) { st.track = Some(t.into()) }
        // (its names: 4 spaces of them and the 2.5 before the first barline; the + up to 3.2 left of them)
        let name = |s: &Sheet, x: f64, y: f64| s.at(x, y, |u| u.midi_name());
        assert_eq!(name(&s, -3.0, 2.0), None, "another tab shown: the name's own menu only");
        s.ed.ribbon_tab = "midi".into();
        assert_eq!([2.0, 12.0].map(|y| name(&s, -3.0, y)), [Some(1), Some(2)], "anywhere on the name");
        assert_eq!([-6.5 - 3.1, -0.1].map(|x| name(&s, x, 2.0)), [Some(1), Some(1)], "from its + to the staves");
        assert_eq!([-6.5 - 3.3, 0.1].map(|x| name(&s, x, 2.0)), [None, None], "past the +; the music");
        assert_eq!(name(&s, -3.0, 6.5), None, "between the names");
        s.staves[1].track = None;
        assert_eq!(name(&s, -3.0, 12.0), None, "a staff of no track: no lane");
    }

    #[test]
    fn the_nearest_line() {
        let mut s = Sheet::new();
        let mut second = s.pages.systems[0].clone();
        (second.xa, second.xb, second.y, second.m1, second.m2) = (80.0, 160.0, 40.0, 3, 4);
        s.pages.systems.push(second);
        let p = |y: f64| s.at(10.0, y, |u| u.place());
        assert_eq!((p(20.0).line, p(26.0).line), (1, 2), "14 to 35 between them");
        assert!(near(p(37.0).x, 90.0) && near(p(37.0).y, 2.0), "{:?}", p(37.0));
    }

    #[test]
    fn where_a_line_hiding_a_staff_draws_it() {
        let mut s = Sheet::new();
        s.hide_first();
        assert_eq!(s.at(13.6, 4.2, |u| (u.note(), u.place().staff)), (Some(5), 2), "the second staff's, 8 spaces up");
        assert_eq!(s.at(13.6, 12.2, |u| u.note()), None);
        let p = s.at(20.0, 4.0, |u| u.place());
        assert!(near(p.y, 12.0), "{p:?}");
        assert_eq!(s.at(40.0, 3.0, |u| u.barline()), Some((0, 2, false)));
        assert_eq!(s.at(13.4, 8.1, |u| u.mark()), None, "the hidden staff's dynamic");
        // a tempo marking, of no staff: where the bands have it
        s.lay.marks.push(MarkRec { kind: "tempo", x1: 5.0, x2: 9.0, y1: -3.0, y2: -1.0, staff: Some(1), ..MarkRec::default() });
        assert_eq!(s.at(6.0, -2.0, |u| u.mark()), Some(3));
        // a slur and a beam across the staves: where the line draws them, not where they were laid out
        s.pages.systems[0].hidden = None;                    // (both shown, the second 8 spaces up)
        let pts = vec![5.0, 1.0, 10.0, -1.0, 20.0, 9.0, 25.0, 11.0];
        let q = vec![5.0, 1.0, 0.0, 0.0, 25.0, 11.0, 1.0, 0.0];
        s.lay.marks = vec![MarkRec { kind: "slur", staff: Some(1), x1: 5.0, x2: 25.0, y1: -1.0, y2: 11.0,
                                     curve: Some(Curve { pts, fold: Some(SlurFold { dir: -1.0, q, off: None }), ..Curve::default() }), ..MarkRec::default() }];
        assert_eq!(s.at(25.0, 3.0, |u| u.mark()), Some(0), "its end on the second staff as drawn");
        assert_eq!(s.at(25.0, 11.0, |u| u.mark()), None, "...not where it was laid out");
        s.ed.select_mark(&s.lay, Some(1)).unwrap();
        assert_eq!((s.at(25.0, 3.0, |u| u.slur_pin()), s.at(5.0, 1.0, |u| u.slur_pin()), s.at(25.0, 11.0, |u| u.slur_pin())), (Some(4), Some(1), None));
        s.lay.marks = vec![MarkRec { kind: "beam", staff: Some(1), x1: 5.0, x2: 25.0, y1: 6.0, y2: 8.0, bm: Some(vec![2.0, 12.0]),
                                     hit: Some(vec![5.0, 7.0, 25.0, 7.0, 0.5]), anchors: Some(vec![5.0, 7.0, 25.0, 7.0]), ..MarkRec::default() }];
        assert_eq!([(5.0, 7.0), (15.0, 3.0), (25.0, -1.0), (25.0, 1.0), (25.0, 7.0)].map(|(x, y)| s.at(x, y, |u| u.mark())), [Some(0), Some(0), Some(0), None, None]);
        s.ed.select_mark(&s.lay, Some(1)).unwrap();
        assert_eq!([(5.0, 7.0), (25.0, -1.0), (25.0, 7.0)].map(|(x, y)| s.at(x, y, |u| u.anchor())), [Some(1), Some(2), None]);
    }

    #[test]
    fn the_selected_markings_handles() {
        let mut s = Sheet::new();
        s.hide_first();
        let m = MarkRec { staff: Some(2), x1: 5.0, x2: 20.0, y1: 8.0, y2: 9.0, ..MarkRec::default() };
        s.lay.marks = vec![
            MarkRec { kind: "slur", curve: Some(Curve { pts: vec![5.0, 9.0, 10.0, 7.0, 15.0, 7.0, 20.0, 9.0], ..Curve::default() }), ..m.clone() },
            MarkRec { kind: "pin", anchors: Some(vec![5.0, 16.0, 20.0, 16.0]), ..m.clone() },
            MarkRec { kind: "orn", name: Some("tl".into()), hx: Some(20.0), hy: Some(8.5), ..m },
        ];
        let handles = |s: &Sheet, x: f64, y: f64| s.at(x, y, |u| (u.slur_pin(), u.hairpin_end(), u.trill_end()));
        assert_eq!(handles(&s, 5.0, 1.0), (None, None, false), "none selected");
        s.ed.select_mark(&s.lay, Some(1)).unwrap();
        assert_eq!([(5.0, 1.0), (10.5, -1.0), (15.0, 0.9), (20.0, 3.1), (20.0, 9.0)].map(|(x, y)| handles(&s, x, y).0), [Some(1), Some(2), Some(3), None, None], "2 spaces round each");
        s.ed.select_mark(&s.lay, Some(2)).unwrap();
        assert_eq!((handles(&s, 5.0, 8.0).1, handles(&s, 19.0, 8.0).1, handles(&s, 12.0, 8.0).1), (Some(1), Some(2), None));
        s.ed.select_mark(&s.lay, Some(3)).unwrap();
        assert!(handles(&s, 21.7, 0.5).2 && !handles(&s, 21.8, 0.5).2, "7 points each way");
    }

    #[test]
    fn a_breaks_mark() {
        let mut s = Sheet::new();
        assert_eq!(s.at(78.5, -2.5, |u| u.a_break()), None);
        s.h = Breaks("0:line 1:page");
        assert_eq!((s.at(78.5, -2.5, |u| u.a_break()), s.at(78.5, -0.9, |u| u.a_break()), s.at(75.0, -2.5, |u| u.a_break())), (Some(1), None, None));
        s.h = Breaks("1:keep");
        assert_eq!(s.at(78.5, -2.5, |u| u.a_break()), None);
    }

    #[test]
    fn where_a_marking_goes() {
        let s = Sheet::new();
        let goal = |x: f64, i: usize, voice: i64| s.at(x, 3.0, |u| u.goal(&u.lay.marks[i], voice)).map(|g| (g.tick, g.x));
        assert_eq!((goal(7.0, 0, 1), goal(70.0, 0, 1)), (Some((0, 5.6)), Some((2880, 29.6))));
        assert_eq!(goal(20.9, 0, 1), Some((960, 21.0)), "the rest there, nearer than the note");
        assert_eq!(goal(7.0, 0, 2), Some((960, 21.0)), "no note of that voice: the rest");
        assert!(s.at(7.0, 3.0, |u| u.page_fits()));
    }
}
