//! What goes over the score's lines at each frame
//! (was Score Editor.lua's PV.cursors, draw_input_preview,
//! PV.passage_item, PV.draw_barline, PV.draw_breaks, PV.overlays, PV.mark_overlays and the lines
//! PV.nv_overlays drew them on): the edit and play cursors, note input's caret and the note a click would
//! enter, recorded rubato's place, the bars selected, a barline selected, the breaks set by hand, the
//! markings selected with their handles. Where each goes, on each page line in view; how each looks:
//! overlays.rs. Recorded in mm from its page's corner, so that it moves with the page while the view pans
//! before the next frame.

use score_host::Host;
use serde_json::{json, Value};

use crate::editor::{Editor, Window};
use crate::glyphs::glyph;
use crate::layout::{x_at, Curve, Layout, MarkRec};
use crate::model::Staff;
use crate::note_input::{self, Ghost};
use crate::overlays::Pen;
use crate::paint::paint;
use crate::pages::{Pages, System};
use crate::project;
use crate::press_view::Press;
use crate::render::{slur_outline, Fold, Fonts, Rec, BLEED};
use crate::sel_bars::Range;
use crate::sel_other::DynSpan;
use crate::stem_acts::Drawn;
use crate::theory::TPQ;
use crate::under::{owner, Under, BREAK_BOX, PLUS_ROOM};

/// how far past its line's end a line is drawn over (pixels)
const PAST: f64 = 8.0;

/// a page line drawn over: where the score's origin falls for it (ox, oy), its music from l to r, how its
/// staves are moved (none: they aren't, or a band at a time)
struct Pane<'a> { sy: &'a System, ox: f64, oy: f64, l: f64, r: f64, fold: Option<Fold> }

struct Over<'a> {
    ed: &'a Editor, lay: &'a Layout, d: Drawn<'a>, win: Window, fonts: &'a dyn Fonts,
    /// the cursors' ticks (play: while playing), the bars selected
    edit: Option<f64>, play: Option<f64>, bars: Option<Range>,
    /// the note under the mouse in note input, where across the mouse is, its line (1-based), whether it's
    /// drawn (the mouse over the score)
    note: Option<(Ghost, f64, usize, bool)>,
    /// the breaks set by hand: the bar each is after, whether it's a page's
    breaks: Vec<(f64, bool)>,
    /// a recorded rubato's tempo, a beat at a time: while its result is listened to, or its marking selected
    curve: Option<Tempo>,
}

/// each beat's tick and tempo (quarter notes a minute), where the last one ends, the slowest and the fastest
struct Tempo { beats: Vec<(f64, f64)>, end: f64, slow: f64, fast: f64 }
impl Tempo {
    fn of(h: &dyn Host, ed: &Editor, lay: &Layout) -> Option<Tempo> {
        let shown = ed.rubato_result.as_ref().map(|r| (r.q1, r.q2));
        let marked = || {
            let m = lay.marks.get(ed.mark.as_ref()?.i.checked_sub(1)?)?;
            (m.kind == "tempo" && m.name.as_deref() == Some("recorded")).then_some((m.tick? / TPQ as f64, m.t2? / TPQ as f64))
        };
        let (q1, q2) = shown.or_else(marked)?;
        let n = (q2 - q1).ceil().clamp(0.0, 4096.0) as usize;
        let beats: Vec<(f64, f64)> = (0..n).filter_map(|k| {
            let (a, b) = (q1 + k as f64, (q1 + k as f64 + 1.0).min(q2));
            let dt = h.qn_time(b)? - h.qn_time(a)?;
            (dt > 0.0).then_some((a * TPQ as f64, 60.0 * (b - a) / dt))
        }).collect();
        let (slow, fast) = beats.iter().fold((f64::MAX, 0f64), |(l, m), b| (l.min(b.1), m.max(b.1)));
        (!beats.is_empty()).then_some(Tempo { beats, end: q2 * TPQ as f64, slow, fast })
    }
}

/// what goes over the lines in view (op: view the window as the pages are in it, PV.view's; mx, my
/// the mouse): { lines = { { at, the line's place (1-based), text, what's recorded, x, y its page's corner } },
/// hint = the name of the note a click would enter, drag = what follows the mouse in a drag (at_mouse) }; nothing without a score shown on pages
pub fn run(op: &Value, ed: &Editor, h: &dyn Host, lay: &Layout, staves: &[Staff], pages: Option<&Pages>, fonts: &dyn Fonts) -> Result<Value, String> {
    let mut out = json!({ "lines": [] });
    let (Some(u), Some(pages)) = (Under::of(h, ed, lay, staves, pages, op)?, pages) else { return Ok(out) };
    let Some(win) = Window::of(&op["view"], Some(pages))? else { return Ok(out) };
    let num = |k: &str| op.get(k).and_then(Value::as_f64).ok_or_else(|| format!("overlays: no {k}"));
    let (mx, my) = (num("mx")?, num("my")?);
    if let Some(p) = ed.press.as_ref().filter(|p| p.moved) { out["drag"] = Value::Array(at_mouse(p, mx, my, win.ui)) }
    let over_score = mx >= win.gutter && my >= win.toolbar && u.scrollbar().is_none();
    let qn = |t: Option<f64>| t.and_then(|t| h.time_qn(t)).map(|q| q * TPQ as f64);
    let place = u.place();
    let o = Over {
        ed, lay, d: Drawn { lay, staves, pages: Some(pages) }, win, fonts,
        edit: qn(h.edit_cursor()),
        play: qn(h.play_state().filter(|s| s & 1 == 1).and_then(|_| h.play_cursor())),
        bars: ed.passage_range(lay),
        note: if ed.input && ed.press.is_none() { note_input::ghost(ed, lay, place.staff, place.x, place.y).map(|g| (g, place.x, place.line, over_score)) } else { None },
        // (Focus on staves: its lines laid out without the breaks, none shown)
        breaks: project::breaks(h).into_iter().filter(|(_, k)| ed.focus.is_none() && k != b"keep").map(|(n, k)| (n.f(), k == b"page")).collect(),
        curve: Tempo::of(h, ed, lay),
    };
    if let Some((g, ..)) = o.note.as_ref().filter(|n| n.3) { out["hint"] = json!(g.name) }
    let spans = o.spans(pages);
    let mut lines = Vec::new();
    for (i, sy) in pages.systems.iter().enumerate() {
        if spans.as_ref().is_none_or(|s| s.iter().any(|&(a, b)| b >= sy.xa - 1.0 && a <= sy.xb + 1.0)) {
            if let Some(l) = o.line(i + 1, sy)? { lines.push(l) }
        }
    }
    out["lines"] = Value::Array(lines);
    Ok(out)
}

/// what follows the mouse in a drag, as shapes in the window's pixels: a rubber band's box, a dragged
/// note's new name. Over the view, not on each line: there it was cut to the line and moved with its staves
fn at_mouse(p: &Press, mx: f64, my: f64, ui: f64) -> Vec<Value> {
    let mut pen = Pen::new(ui);
    if p.kind == "band" { pen.band((p.x, p.y), (mx, my)) }
    if let Some(name) = p.label() { pen.name(mx, my, &name) }
    pen.out
}

impl Over<'_> {
    fn bar(&self, m: f64) -> Option<&crate::layout::BarPlace> { (m >= 0.0).then(|| self.lay.measures.get(m as usize)).flatten() }
    fn staff(&self, i: f64) -> Option<&crate::layout::StaffInfo> { (i >= 1.0).then(|| self.lay.staves.get(i as usize - 1)).flatten() }
    fn mark(&self, i: usize) -> Option<&MarkRec> { self.lay.marks.get(i.checked_sub(1)?) }
    /// the break at the end of a line: whether it's a page's
    fn break_of(&self, sy: &System) -> Option<bool> { self.breaks.iter().find(|(bar, _)| *bar == sy.m2 as f64 - 1.0).map(|b| b.1) }

    /// where across the score something may be drawn (x from, to), so that no other line is drawn over;
    /// none: anywhere (a mouse button down, rubato being recorded)
    fn spans(&self, pages: &Pages) -> Option<Vec<(f64, f64)>> {
        let ed = self.ed;
        if ed.press.is_some() || ed.recording.is_some() { return None }
        let x = |t: f64| x_at(&self.lay.timemap, t);
        let mut out: Vec<(f64, f64)> = [self.edit, self.play, ed.caret.filter(|_| ed.input)].into_iter().flatten().map(|t| (x(t), x(t))).collect();
        if let Some((_, at, ..)) = &self.note { out.push((at - 4.0, at + 4.0)) }
        if let Some(r) = &self.bars {
            if let (Some(a), Some(b)) = (self.bar(r.m1 as f64), self.bar(r.m2 as f64)) { out.push((a.x, b.x + b.w)) }
        }
        if let Some(m) = ed.others.barline.as_ref().and_then(|b| self.bar(b.m)) { out.push((m.x + m.w, m.x + m.w)) }
        // (the one selected with its link to its note and a trill line's handle)
        out.extend(ed.others.marks.iter().filter_map(|m| self.mark(m.i)).map(|m| (m.x1, m.x2)));
        if let Some(c) = &self.curve { out.push((x(c.beats[0].0), x(c.end))) }
        if let Some(d) = &ed.others.dyn_span { out.push((x(d.t1) - 1.0, x(d.t2) + 1.0)) }
        if let Some(m) = ed.mark.as_ref().and_then(|m| self.mark(m.i)) {
            out.push((m.x1.min(m.hx.unwrap_or(m.x1)) - 4.0, m.x2.max(m.hx.unwrap_or(m.x2)) + 4.0));
        }
        out.extend(pages.systems.iter().filter(|sy| self.break_of(sy).is_some()).map(|sy| (sy.xb - 3.0, sy.xb)));
        if ed.ribbon_tab == "midi" { out.extend(pages.systems.iter().map(|sy| (sy.xa, sy.xa))) }     // (every line's names' +)
        Some(out)
    }

    /// a line drawn over (its place, 1-based); none: out of view
    fn line(&self, at: usize, sy: &System) -> Result<Option<Value>, String> {
        let (sp, lay, win) = (self.ed.sp, self.lay, &self.win);
        let r = self.ed.line_rect(win, lay, sy);
        if !(r.y < win.h && r.y + r.h > win.toolbar && r.x < win.w && r.x + r.w > win.gutter) { return Ok(None) }
        let (left, top) = self.ed.origin(win);
        let (px, py) = ((left + (sy.page as f64 - 1.0) * (win.page_w(sp) + win.gap)).floor(), top.floor());
        let (bx, by) = (r.x.floor(), r.y.floor());
        // (its music: after its names and its header, to its end; over what it draws past its box)
        let names = (sy.names_w * sp).floor();
        let content = sy.header_w.map_or(names, |w| ((sy.names_w + self.lay.left + w) * sp).floor());
        let end = sy.m2.checked_sub(1).and_then(|m| lay.measures.get(m)).map_or(sy.xb, |m| sy.xb.max(m.x + m.w));
        // (past it a space at the most, short of the next page: a line's last barline selected shown whole)
        let past = PAST.max(sp.ceil()).min(win.gap.max(PAST));
        let end = (r.w.ceil() + past).min((r.ox - bx + end * sp).floor() + past);
        let bleed = (BLEED * sp).ceil();
        let mut pane = Pane { sy, ox: r.ox, oy: r.oy, l: bx + content, r: bx + end, fold: None };
        let (top, height) = (by - bleed, sy.h.unwrap_or(lay.height) * sp + 2.0 * bleed);
        let mut rec = Rec::new(sp / win.space);
        // (l: from where across the line: its music, or left of its names for their +)
        let mut draw = |up: f64, y: f64, h: f64, l: f64, what: &dyn Fn(&mut Pen)| {
            let mut pen = Pen::new(win.ui);
            what(&mut pen);
            rec.offset(-px, -py - up);
            rec.clip(bx + l, y, end - l, h);
            let done = paint(&mut rec, &pen.out);
            rec.unclip();
            done
        };
        let midi = self.ed.ribbon_tab == "midi";
        match &sy.bands {
            // (staves hidden or moved: what belongs to a staff a band at a time, moved with it; what's across
            // them once, as the line is drawn)
            Some(bands) => {
                for (k, b) in bands.iter().enumerate() {
                    let y1 = by + b.y1 * sp - if k == 0 { bleed } else { 0.0 };
                    let y2 = by + b.y2 * sp + if k + 1 == bands.len() { bleed } else { 0.0 };
                    draw(b.dy * sp, y1, y2 - y1, content, &|pen| {
                        self.entering(pen, &pane);
                        self.at_ends(pen, &pane);
                    })?;
                }
                pane.fold = Fold::of(sy, lay);
                // (the caret and the note a click would enter: once, moved with their own staff, not cut at its
                // band's edge, nor drawn again in the band of the staff next to it)
                let up = |si: usize| pane.fold.as_ref().and_then(|f| f.staff_dy(si.checked_sub(1)?));
                if let Some(dy) = self.ed.caret.filter(|_| self.ed.input).and_then(|_| up(self.ed.caret_staff as usize)) {
                    draw(dy * sp, top, height, content, &|pen| self.caret(pen, &pane))?;
                }
                if let Some(dy) = self.note.as_ref().filter(|n| n.3 && n.2 == at).and_then(|n| up(n.0.si)) {
                    draw(dy * sp, top, height, content, &|pen| self.ghost(pen, &pane, at))?;
                }
                draw(0.0, top, height, content, &|pen| {
                    self.tempo(pen, &pane);
                    self.cursors(pen, &pane);
                    self.passage(pen, &pane);
                    self.barline_sel(pen, &pane);
                    // (a lane: once, moved with its staff as the score moves it, not a band at a time: a band's
                    // edge can cross it, drawing it twice)
                    self.velocities(pen, &pane);
                    self.marks(pen, &pane);
                })?;
            }
            None => {
                draw(0.0, top, height, content, &|pen| {
                    self.tempo(pen, &pane);
                    self.cursors(pen, &pane);
                    self.entering(pen, &pane);
                    self.caret(pen, &pane);
                    self.passage(pen, &pane);
                    self.at_ends(pen, &pane);
                    self.barline_sel(pen, &pane);
                    self.ghost(pen, &pane, at);
                    self.velocities(pen, &pane);
                    self.marks(pen, &pane);
                })?;
            }
        }
        if midi { draw(0.0, top, height, -(PLUS_ROOM * sp).ceil(), &|pen| self.pluses(pen, sy, r.x, r.oy))? }
        Ok(Some(json!({ "at": at, "text": format!("P {}\n{}", sy.page, rec.out), "x": px, "y": py })))
    }

    /// the MIDI tab shown: a + before each of the line's instrument names (a − when its lane is open), as
    /// render.rs's names places them: right-aligned before the staves, centred on them, with them where the line
    /// moves them (x, y: the line's corner)
    fn pluses(&self, pen: &mut Pen, sy: &System, x: f64, y: f64) {
        let (Some(pages), sp) = (self.d.pages, self.ed.sp) else { return };
        if sy.names_w <= 0.0 { return }
        let fold = Fold::of(sy, self.lay);
        let size = (crate::pages::NAME_SIZE * sp).max(6.0);
        let right = x + (sy.names_w - crate::pages::NAME_GAP / 2.0) * sp;
        for n in &pages.names {
            let (Some(a), Some(b)) = (self.lay.staves.get(n.first - 1), self.lay.staves.get(n.last - 1)) else { continue };
            if !(n.first - 1..n.last).any(|k| self.d.staves.get(k).is_some_and(|s| s.track.is_some())) { continue }
            let (da, db) = match &fold {
                Some(f) => match (f.staff_dy(n.first - 1), f.staff_dy(n.last - 1)) { (Some(da), Some(db)) => (da, db), _ => continue },
                None => (0.0, 0.0),
            };
            let text = if sy.full { &n.full } else { &n.short };
            let (w, _) = self.fonts.measure("Arial", size, false, false, text);
            let (pw, ph) = self.fonts.measure("Arial", size, false, false, "+");
            let open = (n.first - 1..n.last).any(|k| self.lay.lanes.get(k).is_some_and(Option::is_some));
            let yc = y + (a.top - da + b.top - db + 4.0) / 2.0 * sp;
            pen.plus(right - w - 0.4 * size - pw, yc - ph / 2.0, size, open);
        }
        // each open lane's picker, beside it: what it shows
        let small = (0.8 * crate::pages::NAME_SIZE * sp).max(6.0);
        for (si, at) in self.lay.lanes.iter().enumerate().filter_map(|(si, at)| Some((si, (*at)?))) {
            let Some(up) = fold.as_ref().map_or(Some(0.0), |f| f.staff_dy(si)) else { continue };
            let lane = self.lay.lane_ccs.get(si).copied().flatten().map_or(crate::rebuild_opts::Lane::Velocity, crate::rebuild_opts::Lane::Cc);
            let text = lane.short();
            let (w, h) = self.fonts.measure("Arial", small, false, false, &text);
            pen.lane_picker(right, y + (self.lay.staves[si].top - up + at + crate::layout::LANE_H / 2.0) * sp, w, h, small, &text);
        }
    }
    /// a MIDI lane being edited (a velocity dragged, a curve drawn): drawn again on this line as it would be let go,
    /// each bar at its new velocity (the selected notes' by as much; those under the curve, the curve's), none where
    /// it was
    fn velocities(&self, pen: &mut Pen, p: &Pane) {
        use crate::layout::{LANE_H, LANE_IN, LANE_RULE};
        let Some(press) = self.ed.press.as_ref().filter(|p| p.moved && matches!(p.kind.as_str(), "velocity" | "pencil" | "cc_point")) else { return };
        let pencil = press.pencil.as_ref().filter(|_| press.kind == "pencil");
        let Some(si) = pencil.map(|c| c.si).or(press.lane) else { return };
        let Some(at) = self.lay.lanes.get(si).copied().flatten() else { return };
        let Some(up) = p.fold.as_ref().map_or(Some(0.0), |f| f.staff_dy(si)) else { return };
        let sp = self.ed.sp;
        let top = self.lay.staves[si].top - up + at;
        let (px, py) = (|x: f64| p.ox + x * sp, |y: f64| p.oy + y * sp);
        // its ground, bar by bar (the first bar's from where its music starts)
        let rules = [top + LANE_IN, top + LANE_H / 2.0, top + LANE_H - LANE_IN].map(py);
        for mi in p.sy.m1.saturating_sub(1)..p.sy.m2.min(self.lay.measures.len()) {
            let m = &self.lay.measures[mi];
            let (x1, x2) = (px(if mi == 0 { m.x.max(m.first_x - 1.0) } else { m.x }).max(p.l), px(m.x + m.w).min(p.r));
            if x2 > x1 { pen.lane_ground(x1, x2, py(top), py(top + LANE_H), rules, LANE_RULE * sp) }
        }
        // the barlines through it (a section's, a group's), as the page put over it covered them
        let (y1, y2) = (self.lay.staves[si].top + at, self.lay.staves[si].top + at + LANE_H);   // (the lane, not moved)
        for mi in p.sy.m1.saturating_sub(1)..p.sy.m2.min(self.lay.by_bar.len()) {
            for run in self.lay.by_bar[mi].chunks(2) {
                let [a, b] = run else { continue };
                for q in self.lay.prims.get(*a..=*b).unwrap_or(&[]) {
                    if q.k != crate::layout::K::Rect || q.skip || q.w > 1.0 || q.y > y1 || q.y + q.h < y2 { continue }
                    let (x1, x2) = (px(q.x).max(p.l), px(q.x + q.w).min(p.r));
                    if x2 > x1 { pen.lane_barline(x1, x2 - x1, py(top) - 1.0, LANE_H * sp + 2.0, q.alpha.unwrap_or(1.0)) }
                }
            }
        }
        if self.lay.lane_ccs.get(si).copied().flatten().is_some() {
            self.cc_line(pen, p, si, top, press);
        } else {
            self.velocity_bars(pen, p, si, top, press);
        }
        if let Some(c) = pencil {
            let pts: Vec<(f64, f64)> = c.pts.iter().map(|&(x, v)| (px(x), py(top + LANE_H - LANE_IN - v / 127.0 * (LANE_H - 2.0 * LANE_IN)))).collect();
            pen.drawn(&pts);
        }
    }
    /// a lane being edited, its controller's line as it would be let go (top: the lane's, moved with its staff): its
    /// point dragged moved, or the curve drawn in place of the points under it
    fn cc_line(&self, pen: &mut Pen, p: &Pane, si: usize, top: f64, press: &crate::press_view::Press) {
        use crate::layout::{cc_pieces, lane_y, LANE_DOT};
        let sp = self.ed.sp;
        let (px, py) = (|x: f64| p.ox + x * sp, |y: f64| p.oy + y * sp);
        let mut pts: Vec<(f64, i64, i64, bool)> = self.lay.lane_pts.get(si).map_or(vec![], |l| l.iter().map(|q| (q.x, q.pt.v, q.pt.shape, false)).collect());
        match press.pencil.as_ref().filter(|_| press.kind == "pencil") {
            Some(c) => {
                let (lo, hi) = c.pts.iter().fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q.0), b.max(q.0)));
                let (lo, hi) = (lo.max(c.xa), hi.min(c.xb));
                pts.retain(|q| q.0 < lo || q.0 > hi);
                let mut x = lo;
                while x <= hi { if let Some(v) = c.at(x) { pts.push((x, v, 1, true)) } x += 0.25 }
                if let Some(v) = c.at(hi) { pts.push((hi, v, 0, true)) }
                pts.sort_by(|a, b| a.0.total_cmp(&b.0));
            }
            None => if let Some(q) = press.which.and_then(|k| pts.get_mut(k as usize)) { (q.1, q.3) = ((q.1 + press.steps as i64).clamp(0, 127), true) },
        }
        let end = self.lay.measures.last().map_or(0.0, |m| m.x + m.w);
        let (l, r) = (px(p.sy.xa).max(p.l), px(p.sy.xb).min(p.r));
        let vy = |v: f64| py(lane_y(top, 0).1 - (lane_y(top, 0).1 - lane_y(top, 127).0) * v / 127.0);
        let line: Vec<(f64, i64, i64)> = pts.iter().map(|q| (q.0, q.1, q.2)).collect();
        for (x1, v1, x2, v2) in cc_pieces(&line, end) {
            let (a, b) = (px(x1).max(l), px(x2).min(r));
            if b < a { continue }
            let at = |x: f64| if x2 > x1 { v1 + (v2 - v1) * ((x - p.ox) / sp - x1) / (x2 - x1) } else { v1 };
            let (ya, yb) = if x1 == x2 { (vy(v1), vy(v2)) } else { (vy(at(a)), vy(at(b))) };
            pen.lane_line(a, ya, b, yb, false);
        }
        for q in pts.iter().filter(|q| !q.3 || press.kind != "pencil") {
            let x = px(q.0);
            if x >= l && x <= r { pen.lane_dot(x, vy(q.1 as f64), LANE_DOT / 2.0 * sp, q.3) }
        }
    }
    /// a lane being edited, its notes' velocities as they would be let go
    fn velocity_bars(&self, pen: &mut Pen, p: &Pane, si: usize, top: f64, press: &crate::press_view::Press) {
        use crate::layout::{lane_bars, lane_y};
        let pencil = press.pencil.as_ref().filter(|_| press.kind == "pencil");
        let (sp, by) = (self.ed.sp, press.steps as i64);
        let (px, py) = (|x: f64| p.ox + x * sp, |y: f64| p.oy + y * sp);
        let (xa, xb) = (p.sy.xa, p.sy.xb);
        for b in lane_bars(&self.lay.hits, self.d.staves, si).into_iter().filter(|b| b.x >= xa && b.x <= xb) {
            let x = px(b.x);
            if x < p.l || x > p.r { continue }
            let now = match pencil {
                Some(c) => c.at(b.x).map(|v| v.max(1)),
                None => (b.sel == Some(true)).then(|| (b.vel + by).clamp(1, 127)),   // (as the drop writes it)
            };
            let (vy, foot) = lane_y(top, now.unwrap_or(b.vel));
            pen.velocity(x, py(vy), py(foot), sp, now.is_some_and(|v| v != b.vel), if b.sel == Some(true) { "sel" } else { "black" });
        }
    }
    /// where a tick is across a line; none: not on it
    fn on(&self, p: &Pane, tick: f64) -> Option<f64> {
        let x = p.ox + x_at(&self.lay.timemap, tick) * self.ed.sp;
        (x >= p.l && x <= p.r).then_some(x)
    }
    /// a cursor across the staves (those the line shows, where it has them)
    fn cursor(&self, pen: &mut Pen, p: &Pane, tick: f64, width: f64, rgb: Value, a: f64) {
        let (Some(x), [first, .., last] | [first @ last]) = (self.on(p, tick), &self.lay.staves[..]) else { return };
        let (mut y1, mut y2) = (first.top - 2.0, last.top + 6.0);
        if let Some(f) = &p.fold {
            let shown = || self.lay.staves.iter().enumerate().filter_map(|(i, s)| Some((s.top, f.staff_dy(i)?)));
            if let (Some((t1, up1)), Some((t2, up2))) = (shown().next(), shown().last()) { (y1, y2) = (t1 - 2.0 - up1, t2 + 6.0 - up2) }
        }
        pen.cursor(x, p.oy + y1 * self.ed.sp, p.oy + y2 * self.ed.sp, width, rgb, a);
    }
    /// a recorded rubato's tempo over its bars, above the line's first staff
    fn tempo(&self, pen: &mut Pen, p: &Pane) {
        let Some(c) = &self.curve else { return };
        let shown = |(i, s): (usize, &crate::layout::StaffInfo)| Some(s.top - match &p.fold { Some(f) => f.staff_dy(i)?, None => 0.0 });
        let Some(top) = self.lay.staves.iter().enumerate().find_map(shown) else { return };
        let (sp, span) = (self.ed.sp, (c.fast.ln() - c.slow.ln()).max(0.02));
        let x = |t: f64| p.ox + x_at(&self.lay.timemap, t) * sp;
        let steps: Vec<(f64, f64)> = c.beats.iter().map(|b| (x(b.0), (b.1.ln() - c.slow.ln()) / span)).collect();
        pen.tempo_curve(&steps, x(c.end), (p.oy + (top - 8.0) * sp, p.oy + (top - 2.5) * sp), (p.l, p.r),
                        (&format!("{:.0}", c.slow), &format!("{:.0}", c.fast)));
    }
    /// the edit cursor, and the play cursor over it
    fn cursors(&self, pen: &mut Pen, p: &Pane) {
        if let Some(t) = self.edit { self.cursor(pen, p, t, 1.0, json!([0.5, 0.5, 0.5]), 0.8) }
        if let Some(t) = self.play { self.cursor(pen, p, t, 2.0, json!("accent"), 0.95) }
    }
    /// note input's caret, on its staff
    fn caret(&self, pen: &mut Pen, p: &Pane) {
        let (ed, sp) = (self.ed, self.ed.sp);
        if let (true, Some(t), Some(s)) = (ed.input, ed.caret, self.staff(ed.caret_staff)) {
            if let Some(x) = self.on(p, t) { pen.caret(x, p.oy + (s.top - 1.6) * sp, 7.2 * sp) }
        }
    }
    /// recording rubato, where the playing got to (faint before it starts)
    fn entering(&self, pen: &mut Pen, p: &Pane) {
        let ed = self.ed;
        if let Some(r) = &ed.recording { self.cursor(pen, p, r.tick(), 2.0, json!([0.85, 0.15, 0.15]), if r.at.is_some() { 0.9 } else { 0.4 }) }
    }
    /// the bars selected: a box from their first staff the line shows to their last
    fn passage(&self, pen: &mut Pen, p: &Pane) {
        let Some(r) = &self.bars else { return };
        let (Some(a), Some(b)) = (self.bar(r.m1 as f64), self.bar(r.m2 as f64)) else { return };
        let sp = self.ed.sp;
        let (x1, x2) = ((p.ox + a.x * sp).floor(), (p.ox + (b.x + b.w) * sp).floor());
        if x2 <= p.l || x1 >= p.r { return }
        let shown = || (r.s1..=r.s2).filter_map(|i| Some((self.lay.staves.get(i.checked_sub(1)?)?.top, match &p.fold { Some(f) => f.staff_dy(i - 1)?, None => 0.0 })));
        let (Some((t1, up1)), Some((t2, up2))) = (shown().next(), shown().last()) else { return };
        pen.boxed(x1, (p.oy + (t1 - 1.0 - up1) * sp).floor(), x2, (p.oy + (t2 + 5.0 - up2) * sp).floor(), 0.1, 0.9);
    }
    /// the note a click would enter, on the mouse's line
    fn ghost(&self, pen: &mut Pen, p: &Pane, at: usize) {
        let sp = self.ed.sp;
        if let Some((g, ..)) = self.note.as_ref().filter(|n| n.3 && n.2 == at) {
            let top = self.staff(g.si as f64).map_or(0.0, |s| s.top);
            let x = p.ox + x_at(&self.lay.timemap, g.tick as f64) * sp;
            let y = |pos: i64| p.oy + (top + (8 - pos) as f64 * 0.5) * sp;
            let ledgers: Vec<f64> = g.ledgers.iter().map(|&l| y(l)).collect();
            // (its dots: a line's in the space above it)
            let dots: Vec<(f64, f64)> = (0..g.dots).map(|k| (x + (glyph(g.head).x1 + 0.35 + k as f64 * 0.9) * sp,
                                                             p.oy + (top + (8 - g.dot_pos) as f64 * 0.5 - 0.05) * sp)).collect();
            pen.ghost(x, y(g.pos), sp, g.head, &ledgers, &dots);
        }
    }
    /// the barline selected, once over the whole of it: across, its thin line or its thin and thick ones; down, from
    /// the first staff it goes through to the last (a grand staff's two and the line joining them), each where its
    /// line moved it (p.fold)
    fn barline_sel(&self, pen: &mut Pen, p: &Pane) {
        let sp = self.ed.sp;
        // (on its bar's line only: the line after it starts at the same place across)
        let Some(b) = self.ed.others.barline.as_ref().filter(|b| b.m as usize + 1 >= p.sy.m1 && (b.m as usize) < p.sy.m2) else { return };
        let Some((x1, x2)) = crate::under::drawn_barline(self.lay, b.m as usize) else { return };
        let Some((a, z)) = (b.staff as usize).checked_sub(1).and_then(|i| crate::under::barline_staves(self.lay, i)) else { return };
        // (its staves the line shows: a hidden one has no place on it)
        let shown = || (a..=z).filter_map(|i| Some((i, match &p.fold { Some(f) => f.staff_dy(i)?, None => 0.0 })));
        let (Some((a, up_a)), Some((z, up_z))) = (shown().next(), shown().last()) else { return };
        let (top, bottom) = (self.lay.staves[a].top - up_a, self.lay.staves[z].top + 4.0 - up_z);
        let (x1, x2) = (p.ox + x1 * sp, p.ox + x2 * sp);
        // (down, the staves' own height: their top line to their bottom one, not past)
        if x2 >= p.l && x1 <= p.r { pen.barline(x1, x2, p.oy + top * sp, (bottom - top) * sp, sp) }
    }
    /// the line's own break set by hand, a faint mark over its end
    fn at_ends(&self, pen: &mut Pen, p: &Pane) {
        let sp = self.ed.sp;
        if let (Some(page), Some(s)) = (self.break_of(p.sy), self.lay.staves.first()) {
            let (side, left, over) = BREAK_BOX;
            pen.break_mark(p.ox + (p.sy.xb - left) * sp, p.oy + (s.top - over) * sp, side * sp, page, self.ed.others.brk == Some(p.sy.m2 as f64 - 1.0));
        }
    }

    /// the markings selected, each moved with its staff: the place or the span in a dynamics row; the one
    /// selected's link to its note and a trill line's handle; the boxes of those selected with a box; then the
    /// one selected: a slur drawn over with its pins, a beam or a stem's ends, a hairpin's pins, else its box
    fn marks(&self, pen: &mut Pen, p: &Pane) {
        let (ed, sp, fold) = (self.ed, self.ed.sp, p.fold.as_ref());
        if let Some(d) = &ed.others.dyn_span { self.dyn_span(pen, p, d) }
        let one = ed.mark.as_ref().and_then(|m| self.mark(m.i));
        let up = one.map_or(0.0, |m| self.d.up(m, fold));
        if let Some(m) = one {
            let oy = p.oy - up * sp;
            if matches!(m.kind, "dyn" | "text" | "artic" | "clef") {
                if let Some(to) = owner(self.lay, self.d.staves, m) {
                    // (from its edge facing the note)
                    let from = if to.y >= m.y1 && to.y <= m.y2 { (m.y1 + m.y2) / 2.0 } else if to.y < m.y1 { m.y1 } else { m.y2 };
                    pen.link(p.ox + (m.x1 + m.x2) / 2.0 * sp, oy + from * sp, p.ox + to.x * sp, oy + to.y * sp, sp);
                }
            }
            if let (Some("tl"), Some(x), Some(y)) = (m.name.as_deref(), m.hx, m.hy) { pen.ring(p.ox + x * sp, oy + y * sp) }
        }
        let on = |m: &&MarkRec| p.ox + m.x2 * sp > p.l && p.ox + m.x1 * sp < p.r;
        let boxed = |pen: &mut Pen, m: &MarkRec, up: f64, shaded: bool| {
            // (a repeat's barline, down all the staves: from where the first is drawn to where the last is)
            let (y1, y2) = if m.kind == "repeat" && m.staff.is_none() { (p.sy.folded(m.y1), p.sy.folded(m.y2)) } else { (m.y1 - up, m.y2 - up) };
            pen.mark_box(p.ox + m.x1 * sp, p.oy + y1 * sp, (m.x2 - m.x1) * sp, (y2 - y1) * sp, shaded)
        };
        for m in ed.others.marks.iter().filter_map(|m| self.mark(m.i)).filter(on) { boxed(pen, m, self.d.up(m, fold), true) }
        let Some(m) = one.filter(on) else { return };
        match (&m.curve, m.anchors.as_deref()) {
            (Some(c), _) => self.slur(pen, p, m, c, up),
            (_, Some(a)) if m.kind == "pin" && a.len() >= 4 => {
                boxed(pen, m, up, false);
                for k in 0..2 {
                    let (dx, dy) = self.pulled("hairpin_pin").filter(|d| d.which == Some(k as i64 + 1)).and_then(|d| d.delta).unwrap_or_default();
                    let (x, y) = (a[2 * k] + dx, a[2 * k + 1] + dy);
                    let Some(sy) = self.d.line(x) else { continue };   // (dragged onto another line: there)
                    let r = ed.line_rect(&self.win, self.lay, sy);
                    pen.square(r.ox + x * sp, r.oy + (y - self.d.up(m, Fold::of(sy, self.lay).as_ref())) * sp);
                }
            }
            (_, Some(a)) if m.kind != "pin" => {
                for (k, e) in a.chunks_exact(2).enumerate() {
                    let more = if m.bm.is_some() { self.d.end_up(m, k, fold) - up } else { 0.0 };   // (across the staves: where its end goes)
                    pen.square(p.ox + e[0] * sp, p.oy - up * sp + (e[1] - more) * sp);
                }
            }
            _ => boxed(pen, m, up, true),
        }
    }
    /// the press pulling a pin of the marking selected, when it's of this kind
    fn pulled(&self, kind: &str) -> Option<&Press> { self.ed.press.as_ref().filter(|p| p.kind == kind && self.ed.held.is_some()) }
    /// the slur selected, its pins dragged moved: across the staves, on a line with them moved, its curve made
    /// again there, as the line draws it
    fn slur(&self, pen: &mut Pen, p: &Pane, m: &MarkRec, c: &Curve, up: f64) {
        let (sp, fold) = (self.ed.sp, p.fold.as_ref());
        let made = fold.and_then(|f| f.slur(c.fold.as_ref()?, m.staff?.checked_sub(1)?));
        let (mut q, oy) = match made { Some(q) => (q, p.oy), None => (c.pts.clone(), p.oy - up * sp) };
        if q.len() < 8 { return }
        if let Some(d) = self.pulled("slur_pin") {
            let (dx, dy) = d.delta.unwrap_or_default();
            for k in d.moves.iter().filter(|k| (1..=4).contains(*k)).map(|&k| k as usize) { q[2 * k - 2] += dx; q[2 * k - 1] += dy }
        }
        pen.slur(slur_outline(&q, p.ox, oy, sp), [0, 1, 2, 3].map(|k| (p.ox + q[2 * k] * sp, oy + q[2 * k + 1] * sp)));
    }
    /// the place or the span chosen in a dynamics row, along the row (none on a line hiding its staff)
    fn dyn_span(&self, pen: &mut Pen, p: &Pane, d: &DynSpan) {
        let (Some(y), Some(_)) = (d.y, self.staff(d.staff)) else { return };
        let Some(up) = p.fold.as_ref().map_or(Some(0.0), |f| f.staff_dy(d.staff as usize - 1)) else { return };
        let (sp, oy) = (self.ed.sp, p.oy - up * self.ed.sp);
        let x = |t: f64| p.ox + x_at(&self.lay.timemap, t) * sp;
        pen.dyn_span(x(d.t1), x(d.t2), oy + (y - 2.0) * sp, oy + (y + 0.9) * sp, p.l, p.r, d.t2 > d.t1);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::render::MockFonts;
    use crate::editor::Field;
    use crate::pages::Band;
    use crate::sel_other::Barline;
    use crate::under::tests::Sheet;
    use score_host::{Cc, Clip};

    /// a project of its breaks and its cursors (seconds: beats; play: while playing)
    pub struct Project { pub breaks: &'static str, pub edit: f64, pub play: Option<f64> }
    impl Host for Project {
        fn clip_get(&self, _: Clip, _: &str) -> Option<String> { None }
        fn clip_set(&self, _: Clip, _: &str, _: &str) -> bool { false }
        fn midi_hash(&self, _: Clip) -> Option<String> { None }
        fn ccs(&self, _: Clip) -> Vec<Cc> { Vec::new() }
        fn cc_insert(&self, _: Clip, _: &Cc) -> bool { false }
        fn cc_delete(&self, _: Clip, _: i32) -> bool { false }
        fn cc_set_shape(&self, _: Clip, _: i32, _: i32, _: f64) -> bool { false }
        fn cc_sort(&self, _: Clip) {}
        fn project_get_bytes(&self, _: &str, k: &str) -> Option<Vec<u8>> { (k == "breaks").then(|| self.breaks.as_bytes().to_vec()) }
        fn time_qn(&self, t: f64) -> Option<f64> { Some(t) }
        fn edit_cursor(&self) -> Option<f64> { Some(self.edit) }
        fn play_state(&self) -> Option<i32> { Some(self.play.is_some() as i32) }
        fn play_cursor(&self) -> Option<f64> { self.play }
    }
    /// the edit cursor on the second beat, nothing else
    const STILL: Project = Project { breaks: "", edit: 1.0, play: None };

    /// where the score's origin falls for a sheet's line
    fn origin(s: &Sheet) -> (f64, f64) {
        let r = s.ed.line_rect(&Window::of(&s.op(0.0, 0.0)["view"], Some(&s.pages)).unwrap().unwrap(), &s.lay, &s.pages.systems[0]);
        (r.ox, r.oy)
    }
    /// what's drawn over a sheet with the mouse where its line draws (x, y): each line's place, and its ops in
    /// pixels of the window (its page's corner put back)
    fn over(s: &Sheet, h: &Project, x: f64, y: f64) -> (Value, Vec<(i64, Vec<String>)>) {
        let v = run(&s.op(x, y), &s.ed, h, &s.lay, &s.staves, Some(&s.pages), &MockFonts).unwrap();
        let k = s.ed.sp / 2.0;
        let lines = v["lines"].as_array().unwrap().iter().map(|l| {
            let (px, py) = (l["x"].as_f64().unwrap(), l["y"].as_f64().unwrap());
            let ops = l["text"].as_str().unwrap().lines().filter(|o| !o.starts_with(['C', 'P', 'U'])).map(|o| {
                let t: Vec<&str> = o.split(' ').collect();
                let n = |i: usize| t[i].parse::<f64>().unwrap() * k;
                match t[0] {
                    "R" | "K" => format!("{} {:.0} {:.0} {:.0} {:.0}", t[0], n(1) + px, n(2) + py, n(3), n(4)),
                    "E" => format!("E {:.0} {:.0}", n(5) + px, n(6) + py),
                    _ => t[0].into(),
                }
            }).collect();
            (l["at"].as_i64().unwrap(), ops)
        }).collect();
        (v, lines)
    }

    // (the sheet: its line's music from 174 across and 96 down the window, 4 pixels a space; staves at 0 and
    // 10; beats at 5, 13, 21, 29, 45... across)

    #[test]
    fn an_instruments_plus_on_the_midi_tab() {
        let mut s = Sheet::new();
        for (st, t) in s.staves.iter_mut().zip(["Flute", "Cello"]) { st.track = Some(t.into()) }
        s.pages.names = ["Flute", "Cello"].iter().enumerate()
            .map(|(i, n)| crate::pages::Name { first: i + 1, last: i + 1, full: n.to_string(), short: n.to_string() }).collect();
        // (each + or −: its text's x, y in the line's recording)
        let signs = |s: &Sheet| -> Vec<(String, f64, f64)> {
            let v = run(&s.op(0.0, 0.0), &s.ed, &STILL, &s.lay, &s.staves, Some(&s.pages), &MockFonts).unwrap();
            v["lines"].as_array().unwrap().iter().flat_map(|l| l["text"].as_str().unwrap().lines().map(str::to_owned).collect::<Vec<_>>())
                .filter_map(|o| {
                    let t: Vec<&str> = o.split(' ').collect();
                    let sign = match (t[0], t.last().copied()) { ("T", Some("2b")) => "+", ("T", Some("e28892")) => "-", _ => return None };
                    Some((sign.to_string(), t[5].parse().unwrap(), t[6].parse().unwrap()))
                }).collect()
        };
        assert!(signs(&s).is_empty(), "another tab shown: none");
        s.ed.ribbon_tab = "midi".into();
        let got = signs(&s);
        assert_eq!(got.iter().map(|g| g.0.as_str()).collect::<Vec<_>>(), ["+", "+"], "one before each name");
        assert!(got[0].2 < got[1].2 && got[0].1 == got[1].1, "each by its own staff, as far left as names of one length");
        s.lay.lanes = vec![None, Some(6.0)];
        assert_eq!(signs(&s).iter().map(|g| g.0.as_str()).collect::<Vec<_>>(), ["+", "-"], "an open lane's a −");
        s.pages.names[0].full = "Piccolo flute".into();
        s.pages.names[0].short = "Piccolo flute".into();
        assert!(signs(&s)[0].1 < got[0].1, "a longer name's further left: before the name, right-aligned");
    }

    #[test]
    fn the_cursors_and_the_bars_selected() {
        let mut s = Sheet::new();
        let (_, lines) = over(&s, &STILL, 0.0, 0.0);
        let (ox, oy) = origin(&s);
        let (x, y) = (|x: f64| (ox + x * 4.0).floor() as i64, |y: f64| (oy + y * 4.0).floor() as i64);
        let cursor = |at: f64, w: i64, y1: f64, y2: f64| format!("R {} {} {w} {:.0}", x(at), y(y1), (y2 - y1) * 4.0);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].1[1..], [cursor(13.0, 1, -2.0, 16.0)], "the edit cursor alone, across both staves");
        let (_, lines) = over(&s, &Project { play: Some(2.0), ..STILL }, 0.0, 0.0);
        assert_eq!(lines[0].1[1..], [cursor(13.0, 1, -2.0, 16.0), cursor(21.0, 2, -2.0, 16.0)]);
        s.ed.set_passage(&s.lay, (2, 1), (2, 1)).unwrap();
        let (_, lines) = over(&s, &STILL, 0.0, 0.0);
        let bars = format!("R {} {} 160 24", x(40.0), y(9.0));
        assert_eq!(lines[0].1[2..], [bars, "L".into(), "L".into(), "L".into(), "L".into()], "the second bar of the second staff, over the cursor");
    }

    #[test]
    fn a_line_with_a_staff_hidden() {
        let mut s = Sheet::new();
        s.pages.systems[0].hidden = Some(vec![true, false]);
        s.pages.systems[0].bands = Some(vec![Band { y1: 0.0, y2: 7.0, dy: 0.0 }, Band { y1: 7.0, y2: 14.0, dy: 8.0 }]);
        s.ed.set_passage(&s.lay, (1, 0), (2, 0)).unwrap();
        s.ed.set("input", Field::Bool(true)).unwrap();
        s.ed.set("caret", Field::Num(960.0)).unwrap();
        s.ed.set("caret_staff", Field::Num(2.0)).unwrap();
        s.ed.set_press(Some(&json!({ "kind": "score", "x": 0, "y": 0, "sx": 0, "sy": 0, "cap": 1 }))).unwrap();   // (no note under the mouse)
        let (_, lines) = over(&s, &STILL, 0.0, 0.0);
        let oy = origin(&s).1;
        let at = |o: &str| { let n: Vec<f64> = o[2..].split(' ').map(|t| t.parse().unwrap()).collect(); ((n[1] - oy) / 4.0, n[3] / 4.0) };
        let ops = &lines[0].1;
        let clips: Vec<usize> = ops.iter().enumerate().filter(|(_, o)| o.starts_with('K')).map(|(i, _)| i).collect();
        assert_eq!(clips.len(), 4, "each band, the caret, then across them: {ops:?}");
        // (the caret, laid out 8.4 to 15.6 down: once, its staff's 8 spaces up, in no band)
        let near = |(a, b): (f64, f64), y: f64, h: f64| (a - y).abs() <= 0.3 && (b - h).abs() <= 0.3;
        assert!(clips[1] == clips[0] + 1 && clips[2] == clips[1] + 1 && near(at(&ops[clips[3] - 1]), 0.4, 7.2), "{ops:?}");
        // (the cursor and the bars: from the staff shown, where it's drawn, 2 spaces down)
        assert!(near(at(&ops[clips[3] + 1]), 0.0, 8.0) && near(at(&ops[clips[3] + 2]), 1.0, 6.0), "{ops:?}");
    }

    #[test]
    fn the_note_a_click_would_enter() {
        let mut s = Sheet::new();
        s.lay.staves[0].clef = "treble".into();
        s.ed.set("input", Field::Bool(true)).unwrap();
        s.ed.set("dots", Field::Num(1.0)).unwrap();
        let glyphs = |l: &[(i64, Vec<String>)]| l.iter().flat_map(|l| &l.1).filter(|o| o.starts_with('E')).count();
        let (v, lines) = over(&s, &STILL, 21.0, -1.0);
        assert_eq!((v["hint"].as_str(), glyphs(&lines)), (Some("A5"), 2), "its head and its dot");
        assert_eq!(lines[0].1.iter().filter(|o| o.starts_with('R') && o.ends_with(" 6 1")).count(), 1, "a ledger line: {lines:?}");
        // (the mouse over the toolbar: no note)
        let mut op = s.op(21.0, -1.0);
        op["my"] = json!(20);
        let v = run(&op, &s.ed, &STILL, &s.lay, &s.staves, Some(&s.pages), &MockFonts).unwrap();
        assert!(v.get("hint").is_none() && !v["lines"][0]["text"].as_str().unwrap().contains("\nE "));
        s.ed.set("input", Field::Bool(false)).unwrap();
        let (v, lines) = over(&s, &STILL, 21.0, -1.0);
        assert_eq!((v.get("hint"), glyphs(&lines)), (None, 0));
    }

    #[test]
    fn the_note_a_click_would_enter_on_a_grand_staff_spaced_by_hand() {
        // (the bass brought 4 spaces closer by hand: its band from 9 down, drawn 4 up; the treble's ends at 5)
        let mut s = Sheet::new();
        s.lay.staves[0].clef = "treble".into();
        let (b, ..) = crate::pages::hide_bands(&[0.0, 10.0], 14.0, &|_| false, &|_| 1, &|j| if j == 1 { -4.0 } else { 0.0 }, 0.0, &[]);
        let bands = b.unwrap().0;
        assert_eq!((bands[1].y2, bands[2].y1, bands[2].dy), (5.0, 9.0, 4.0));
        s.pages.systems[0].bands = Some(bands);
        s.ed.set("input", Field::Bool(true)).unwrap();
        // (under the treble, its middle C: on its band's edge, still nearer the treble's middle than the bass's)
        let (v, lines) = over(&s, &STILL, 21.0, 4.9);
        let ops = &lines[0].1;
        let heads: Vec<usize> = ops.iter().enumerate().filter(|(_, o)| o.starts_with('E')).map(|(i, _)| i).collect();
        assert_eq!((v["hint"].as_str(), heads.len()), (Some("C4"), 1), "one head, the treble's, none in the bass's band: {ops:?}");
        // (drawn where the mouse is, in the line's clip, not its band's)
        let oy = origin(&s).1;
        let y: f64 = ops[heads[0]].split(' ').nth(2).unwrap().parse().unwrap();
        let clip = ops[..heads[0]].iter().rev().find(|o| o.starts_with('K')).unwrap();
        let k: Vec<f64> = clip[2..].split(' ').map(|t| t.parse().unwrap()).collect();
        assert!(((y - oy) / 4.0 - 5.0).abs() < 0.3 && k[1] < y - 4.0 && k[1] + k[3] > y + 4.0, "{ops:?}");
    }

    #[test]
    fn at_the_mouse_in_a_drag() {
        let mut s = Sheet::new();
        let drag = |s: &Sheet| run(&s.op(6.0, 3.0), &s.ed, &STILL, &s.lay, &s.staves, Some(&s.pages), &MockFonts).unwrap()["drag"].clone();
        assert_eq!(drag(&s), Value::Null);
        s.ed.press = Some(Press { kind: "band".into(), x: 5000.0, y: 1.0, ..Press::default() });
        assert_eq!(drag(&s), Value::Null, "a press that hasn't moved");
        s.ed.press.as_mut().unwrap().moved = true;
        let (d, op) = (drag(&s), s.op(6.0, 3.0));
        let (x, y) = (op["mx"].as_f64().unwrap(), op["my"].as_f64().unwrap());
        assert_eq!(d[0], json!(["rect", x, 1.0, 5000.0 - x, y - 1.0, "sel", 0.12]), "to the mouse, whichever way it went");
        s.ed.press = Some(Press { kind: "note".into(), pitch: Some(60.0), steps: 1.0, moved: true, ..Press::default() });
        assert_eq!((drag(&s)[0][0].as_str(), drag(&s)[0][3].as_str()), (Some("text"), Some("D4")));
        s.ed.press.as_mut().unwrap().steps = 0.0;
        assert_eq!(drag(&s), json!([]), "back where it was");
    }

    #[test]
    fn the_markings_selected() {
        let mut s = Sheet::new();
        s.hide_first();
        let m = MarkRec { staff: Some(2), tick: Some(960.0), x1: 5.0, x2: 20.0, y1: 8.0, y2: 9.0, ..MarkRec::default() };
        let slur = Curve { pts: vec![5.0, 9.0, 10.0, 7.0, 15.0, 7.0, 20.0, 9.0], ..Curve::default() };
        s.lay.marks = vec![
            MarkRec { kind: "slur", curve: Some(slur), ..m.clone() },
            MarkRec { kind: "pin", anchors: Some(vec![5.0, 16.0, 20.0, 16.0]), ..m.clone() },
            MarkRec { kind: "orn", name: Some("tl".into()), hx: Some(20.0), hy: Some(8.5), ..m.clone() },
            MarkRec { kind: "dyn", x1: 12.0, x2: 14.0, y1: 16.0, y2: 18.0, ..m.clone() },
            MarkRec { kind: "beam", anchors: Some(vec![5.0, 6.0, 20.0, 7.0]), bm: Some(vec![2.0, 12.0]), ..m },
        ];
        let (ox, oy) = origin(&s);
        // (a handle's square, a box, at a place of the line's)
        let square = |x: f64, y: f64| format!("R {:.0} {:.0} 9 9", (ox + x * 4.0 + 0.5).floor() - 4.0, (oy + y * 4.0 + 0.5).floor() - 4.0);
        let boxed = |x: f64, y: f64, w: f64, h: f64| format!("R {:.0} {:.0} {:.0} {:.0}", (ox + x * 4.0).floor(), (oy + y * 4.0).floor(), w * 4.0, h * 4.0);
        let drawn = |s: &Sheet| { let l = over(s, &STILL, 0.0, 0.0).1; let k = l[0].1.iter().rposition(|o| o.starts_with('K')).unwrap(); l[0].1[k + 2..].to_vec() };   // (after the cursor)
        let of = |ops: &[String], k: &str| ops.iter().filter(|o| o.starts_with(k)).cloned().collect::<Vec<_>>();
        assert!(drawn(&s).is_empty());
        let select = |s: &mut Sheet, i: usize| s.ed.select_mark(&s.lay, Some(i)).unwrap();
        select(&mut s, 1);
        let ops = drawn(&s);
        assert_eq!((ops[0].as_str(), of(&ops, "R")), ("G", vec![square(5.0, 1.0), square(20.0, 1.0)]), "the slur, its ends' pins, 8 spaces up with their staff");
        assert_eq!(of(&ops, "G").len(), 1 + 2, "and its handles' rings");
        s.ed.set_press(Some(&json!({ "kind": "slur_pin", "x": 50, "y": 50, "sx": 0, "sy": 0, "cap": 1, "moves": [1, 2], "delta": [1, 0.5] }))).unwrap();
        s.ed.held = crate::press_view::Held::of(&s.lay, &s.staves, 1);
        assert_eq!(of(&drawn(&s), "R"), [square(6.0, 1.5), square(20.0, 1.0)], "its start pulled");
        s.ed.set_press(None).unwrap();
        select(&mut s, 2);
        assert_eq!(of(&drawn(&s), "R"), [square(5.0, 8.0), square(20.0, 8.0)], "a hairpin's ends (its box an outline)");
        assert_eq!(of(&drawn(&s), "L").len(), 4 + 8);
        s.ed.set_press(Some(&json!({ "kind": "hairpin_pin", "x": 50, "y": 50, "sx": 0, "sy": 0, "cap": 1, "which": 2, "delta": [-2, 0] }))).unwrap();
        s.ed.held = crate::press_view::Held::of(&s.lay, &s.staves, 2);
        assert_eq!(of(&drawn(&s), "R"), [square(5.0, 8.0), square(18.0, 8.0)]);
        s.ed.set_press(None).unwrap();
        select(&mut s, 3);
        assert_eq!((of(&drawn(&s), "G").len(), of(&drawn(&s), "R")), (1, vec![boxed(5.0, 0.0, 15.0, 1.0)]), "a trill line's ring, its box");
        select(&mut s, 4);
        assert_eq!((of(&drawn(&s), "G").len(), of(&drawn(&s), "R")), (1, vec![boxed(12.0, 8.0, 2.0, 2.0)]), "a dynamic's arrow to its note, its box");
        s.lay.marks[3].tick = Some(1000.0 + 960.0 / 8.0);
        assert_eq!(of(&drawn(&s), "G").len(), 0, "none when no note is at its tick");
        select(&mut s, 5);
        // (across the staves: its first end's middle over the first staff shown (none up), its second's on it)
        let up = Fold::of(&s.pages.systems[0], &s.lay).unwrap();
        assert_eq!(of(&drawn(&s), "R"), [square(5.0, 6.0 - up.smooth(2.0)), square(20.0, 7.0 - 8.0)]);
        // (several, with a box; one off its line's music; a span in the second staff's dynamics row)
        s.ed.select_mark(&s.lay, None).unwrap();
        s.lay.marks[2].x1 = 200.0;
        s.lay.marks[2].x2 = 210.0;
        s.ed.sel_call(&s.lay, &json!({ "op": "marks", "is": [1, 3, 4] })).unwrap();
        assert_eq!(of(&drawn(&s), "R"), [boxed(5.0, 0.0, 15.0, 1.0), boxed(12.0, 8.0, 2.0, 2.0)]);
        s.ed.select_dyn_span(Some(DynSpan { staff: 2.0, t1: 960.0, t2: 1920.0, voice: Some(1.0), y: Some(17.0) })).unwrap();
        assert_eq!(of(&drawn(&s), "R").len(), 3, "a span shaded, a mark at each end");
        s.ed.select_dyn_span(Some(DynSpan { staff: 1.0, t1: 960.0, t2: 1920.0, voice: Some(1.0), y: Some(7.0) })).unwrap();
        assert_eq!(drawn(&s), Vec::<String>::new(), "none on a line hiding its staff");
    }

    #[test]
    fn only_the_lines_with_something_on_them() {
        let mut s = Sheet::new();
        let mut second = s.pages.systems[0].clone();
        (second.xa, second.xb, second.y, second.m1, second.m2) = (80.0, 160.0, 40.0, 3, 4);
        s.pages.systems.push(second);
        let places = |s: &Sheet, h: &Project| over(s, h, 0.0, 0.0).1.into_iter().map(|l| (l.0, l.1.len())).collect::<Vec<_>>();
        assert_eq!(places(&s, &STILL), [(1, 2)], "the cursor's");
        assert_eq!(places(&s, &Project { breaks: "3:line 1:keep", ..STILL }), [(1, 2), (2, 1 + 4)], "and the second's break (an arrow's 4 lines), not one kept");
        assert_eq!(places(&s, &Project { breaks: "1:page", ..STILL }), [(1, 2 + 7), (2, 1)], "(the line after it from a space before its start: nothing on it)");
        s.ed.select_barline(Some(Barline { m: 0.0, staff: 2.0 })).unwrap();
        assert_eq!(places(&s, &STILL), [(1, 4)], "the barline selected: its box and its line");
        s.ed.set_press(Some(&json!({ "kind": "score", "x": 0, "y": 0, "sx": 0, "sy": 0, "cap": 1 }))).unwrap();
        assert_eq!(places(&s, &STILL), [(1, 4), (2, 1)], "a button down: every line in view");
        assert_eq!(run(&json!({ "view": { "layout": false }, "mx": 0, "my": 0 }), &s.ed, &STILL, &s.lay, &s.staves, Some(&s.pages), &MockFonts).unwrap(), json!({ "lines": [] }));
    }
}
