//! What a click, a box or a key selects
//! (was Score Editor.lua's PV.reselected, select_passage, check_passage, select_bar,
//! move_passage, move_selection, select_piece, PV.select_staves, PV.select_between, PV.page_box,
//! PV.dyn_release, PV.mark_spot, PV.gap_staff_at, PV.mouse_click, PV.band_release, toggle_focus,
//! PV.cursor_to_selection, PV.go_to_bar and score/edit.lua). The notes' selection is the takes' own
//! (the MIDI editor's too: selection.rs sets and reads it), the rest the editor's state's
//! (sel_bars.rs, sel_mark.rs, sel_other.rs). Once an act has chosen other notes (`reselected`), the
//! score is shown so, without laying it out again (`show`).
//!
//! What's under the mouse (under.rs) is given as places in the layout and layout units.

use std::collections::{HashMap, HashSet};

use score_host::Clip;
use serde_json::{json, Value};

use crate::actions::{int, need, text};
use crate::core::Core;
use crate::desk::{Desk, Edits};
use crate::editor::{Editor, Field, Window};
use crate::layout::{tick_at, Layout, Sel, StaffInfo};
use crate::model::Staff;
use crate::note_input;
use crate::pages::System;
use crate::palette;
use crate::press_view::Press;
use crate::query;
use crate::render::Fold;
use crate::sel_bars::Check;
use crate::sel_other::{Anchor, Barline, DynSpan};
use crate::theory::TPQ;

/// what a box doesn't take: what the notes are written with
const BOX_SKIP: [&str; 8] = ["rest", "clef", "keysig", "timesig", "beam", "flag", "repeat", "tie"];

fn flag(op: &Value, k: &str) -> bool { op.get(k).and_then(Value::as_bool).unwrap_or(false) }
fn num(op: &Value, k: &str) -> Result<f64, String> { op.get(k).and_then(Value::as_f64).filter(|x| x.is_finite()).ok_or_else(|| format!("act: no {k}")) }
/// a place in the layout given 1-based
fn place(op: &Value, k: &str) -> Result<usize, String> { usize::try_from(need(op, k)? - 1).map_err(|_| format!("act: no {k}")) }

/// The notes selected now shown so on the score laid out (picked: each one's take, by the name the
/// score has it by, none: one it doesn't show; and its place in it): their drawing coloured, the inputs
/// a drag is laid out from too. With notes chosen a dynamic goes on them, not in the row; one piece of
/// a tied note stays selected on its own while that note is the only one. Whether the drawing changed.
pub fn show(core: &mut Core, ed: &mut Editor, picked: &[(Option<String>, i64)]) -> Result<bool, String> {
    if !picked.is_empty() && ed.others.dyn_span.is_some() { ed.select_dyn_span(None)? }
    let piece = match picked {
        [(Some(take), index)] => ed.piece_tick.filter(|&t| query::pieces(&core.layout, &core.staves, take, *index).into_iter().any(|i| {
            let (si, r) = core.layout.hits[i].ev;
            let ev = core.staves[si].ev(r);
            t >= ev.tick as f64 && t < (ev.tick + ev.dur) as f64
        })).map(|t| (take.clone(), *index, t as i64)),
        _ => None,
    };
    if piece.is_none() { ed.change("piece_tick", Field::Nil)? }
    let set: HashSet<(String, i64)> = picked.iter().filter_map(|(t, i)| Some((t.clone()?, *i))).collect();
    core.reselect(&set);
    Ok(query::reselect(&mut core.layout, &mut core.staves, &set, piece) > 0)
}

/// a dynamic marking's place in its row, as a span of its own (its tick both ends; the row's: dyn_spot's
/// at its middle); none: not a dynamic, or no row there. Shift+click goes from it to another place in
/// that row
pub(crate) fn mark_spot(lay: &Layout, staves: &[Staff], i: usize) -> Option<DynSpan> {
    let m = lay.marks.get(i).filter(|m| m.kind == "dyn")?;
    let (staff, tick) = (m.staff?, m.tick?);
    let (_, voice, y) = query::dyn_spot(lay, staves, (m.x1 + m.x2) / 2.0, (m.y1 + m.y2) / 2.0, staff.checked_sub(1)?)?;
    Some(DynSpan { staff: staff as f64, t1: tick, t2: tick, voice: Some(voice as f64), y: Some(y) })
}
/// ...a point's on a staff (1-based; layout units)
fn dyn_at(lay: &Layout, staves: &[Staff], x: f64, y: f64, si: usize) -> Option<DynSpan> {
    let (tick, voice, row) = query::dyn_spot(lay, staves, x, y, si.checked_sub(1)?)?;
    Some(DynSpan { staff: si as f64, t1: tick as f64, t2: tick as f64, voice: Some(voice as f64), y: Some(row) })
}
/// the span a Shift+click in a dynamics row goes on from: the one chosen, else the selected dynamic's
/// place
pub fn span_before(ed: &Editor, lay: &Layout, staves: &[Staff]) -> Option<DynSpan> {
    ed.others.dyn_span.clone().or_else(|| mark_spot(lay, staves, ed.mark.as_ref()?.i.checked_sub(1)?))
}
/// the bar (0-based) at x on the score
pub(crate) fn bar_at(lay: &Layout, x: f64) -> Option<i64> { lay.measures.iter().position(|m| x >= m.x && x < m.x + m.w).map(|i| i as i64) }

/// a page line in the window: its band, and where the score's origin falls for it
pub struct LineRect { pub x: f64, pub y: f64, pub w: f64, pub h: f64, pub ox: f64, pub oy: f64 }
impl Editor {
    pub fn line_rect(&self, win: &Window, lay: &Layout, sy: &System) -> LineRect {
        let (sp, mm) = (self.sp, self.sp / win.space);
        let (left, top) = self.origin(win);
        let (pw, margin) = (win.page_w(sp), win.paper.margin * mm);
        let x = left + (sy.page as f64 - 1.0) * (pw + win.gap) + margin;
        let y = top + margin + sy.y * sp;
        let content = (sy.names_w + lay.left + sy.header_w.unwrap_or(0.0)) * sp;
        LineRect { x, y, w: pw - 2.0 * margin, h: sy.h.unwrap_or(lay.height) * sp, ox: x + content - sy.xa * sp, oy: y }
    }
}

/// the noteheads touching a box on a page line, and the markings whose middle is in it (their places,
/// 0-based), where the line draws them: its hidden staves' left out, its spaced ones' moved.
/// b: the box in the window
fn line_box(lay: &Layout, staves: &[Staff], sy: &System, r: &LineRect, sp: f64, b: [f64; 4]) -> (Vec<usize>, Vec<usize>) {
    let [x1, y1, x2, y2] = b;
    if !(r.x <= x2 && r.x + r.w >= x1 && r.y <= y2 && r.y + r.h >= y1) { return (vec![], vec![]) }
    let fold = Fold::of(sy, lay);
    let (a, z) = (sy.xa.max((x1 - r.ox) / sp), sy.xb.min((x2 - r.ox) / sp));
    if a > z { return (vec![], vec![]) }
    let hidden = |si: usize| si.checked_sub(1).and_then(|i| sy.hidden.as_ref()?.get(i).copied()).unwrap_or(false);
    let dy = |si: usize| si.checked_sub(1).and_then(|i| fold.as_ref()?.staff_dy(i));
    let far = 1e300;
    let notes = query::notes(lay, staves, &json!({ "ids": true, "box": { "x1": a, "x2": z, "y1": -far, "y2": far } })).into_iter().filter(|&i| {
        let h = &lay.hits[i];
        let si = (h.staff as i64 + staves[h.ev.0].ev(h.ev.1).cross.unwrap_or(0)) as usize;   // (a crossed chord: on the other staff)
        let d = dy(si).unwrap_or(0.0);
        !hidden(si) && r.oy + (h.y2 - d) * sp >= y1 && r.oy + (h.y1 - d) * sp <= y2
    }).collect();
    let marks = query::marks(lay, &json!({ "skip": BOX_SKIP })).into_iter().filter(|&i| {
        let m = &lay.marks[i];
        if m.staff.is_some_and(hidden) { return false }
        let (x, y) = ((m.x1 + m.x2) / 2.0, (m.y1 + m.y2) / 2.0);
        let d = fold.as_ref().map_or(0.0, |f| m.staff.and_then(dy).unwrap_or_else(|| f.smooth(y)));
        let at = r.oy + (y - d) * sp;
        x >= a && x <= z && at >= y1 && at <= y2
    }).collect();
    (notes, marks)
}

impl Edits<'_> {
    /// other notes are selected: shown so at the act's end, answered for the script
    pub(crate) fn reselected(&mut self) { self.answer.insert("reselected".into(), json!(true)); }
    /// a tick to be kept in view
    fn keep_in_view(&mut self, tick: i64) { self.answer.insert("to".into(), json!(tick)); }

    /// whether a note is selected in the takes shown
    pub(crate) fn any_selected(&mut self) -> bool {
        let takes = self.takes();
        self.desk.picks().any(&takes)
    }
    /// no note selected (the takes' other events neither)
    fn clear_notes(&mut self) {
        let takes = self.takes();
        if self.desk.picks().any(&takes) { self.desk.picks().clear(&takes) }
        self.reselected();
    }
    /// these noteheads' notes, each once (a tied note's pieces are one note)
    fn head_refs(&mut self, heads: &[usize]) -> Vec<(Clip, i64)> {
        let mut seen = HashSet::new();
        let ids: Vec<(String, i64)> = {
            let a = self.desk.act();
            heads.iter().filter_map(|&i| query::note_id(a.lay, a.staves, i)).map(|id| (id.take.to_string(), id.index)).filter(|r| seen.insert(r.clone())).collect()
        };
        let mut takes: HashMap<String, Option<Clip>> = HashMap::new();
        ids.into_iter().filter_map(|(name, i)| {
            let take = *takes.entry(name).or_insert_with_key(|n| self.desk.take_named(n));
            Some((take?, i))
        }).collect()
    }
    /// these noteheads' notes selected, and only them (add: with those already); how many changed
    fn pick(&mut self, heads: &[usize], add: bool) -> usize {
        let (refs, takes) = (self.head_refs(heads), self.takes());
        self.desk.picks().select(&takes, &refs, add)
    }

    /// the passage's notes selected, and only them (a tied note's later pieces don't start in it): how
    /// many changed
    fn pick_passage(&mut self) -> Result<usize, String> {
        let a = self.desk.act();
        let Some(r) = a.passage() else { return Ok(0) };
        let heads = query::notes(a.lay, a.staves, &json!({ "ids": true, "starts": true, "s1": r.s1, "s2": r.s2, "t1": r.t1, "t2": r.t2 }));
        a.ed.change("piece_tick", Field::Nil)?;
        Ok(self.pick(&heads, false))
    }
    /// After the score is built again: an edit of the passage selects its notes again (shown again only
    /// if that changed them: the score just built from the MIDI shows it as it is); a note selection
    /// changed some other way (undo, the MIDI editor...) ends it
    fn check_passage(&mut self) -> Result<(), String> {
        let a = self.desk.act();
        if a.shown && a.ed.check_passage(a.lay, a.staves) == Check::Reselect && self.pick_passage()? > 0 { self.reselected() }
        Ok(())
    }
    /// every bar of staves s1 to s2 (1-based) as the passage, their notes too: Ctrl+A, every staff
    fn select_staves(&mut self, op: &Value) -> Result<(), String> {
        let a = self.desk.act();
        let (n, bars) = (a.lay.staves.len(), a.lay.measures.len() as i64);
        let at = |k: &str, d: usize| int(op, k).map_or(Some(d), |i| usize::try_from(i).ok()).filter(|&i| i >= 1 && i <= n);
        let (Some(s1), Some(s2)) = (at("s1", 1), at("s2", n)) else { return Ok(()) };
        if !a.shown || bars == 0 { return Ok(()) }
        self.select_block((s1, 0), (s2, bars - 1))
    }
    /// Select the entire page, the entire system, the instrument's bars (what: page, system,
    /// instrument): every bar of every staff on the pages, or the lines, the passage is on (as laid
    /// out now: Focus on staves' own pages; none in a scroll view), else every bar of its instruments.
    /// Nothing selected: nothing done
    fn select_around(&mut self, what: &str) -> Result<(), String> {
        let a = self.desk.act();
        let Some(r) = a.passage() else { return Ok(()) };
        let (n, last) = (a.lay.staves.len(), a.lay.measures.len() as i64 - 1);
        let (from, to) = match what {
            "instrument" => { let (s1, s2) = instruments_of(&a.lay.staves, r.s1, r.s2); ((s1, 0), (s2, last)) }
            _ => {
                let pages = a.pages.filter(|_| a.ed.page);
                let Some((m1, m2)) = pages.and_then(|pg| lines_around(&pg.systems, r.m1, r.m2, what == "page")) else { return Ok(()) };
                ((1, m1), (n, m2.min(last)))
            }
        };
        self.select_block(from, to)
    }
    /// staff a.0's bar a.1 to staff b.0's bar b.1 as the passage, its notes selected, nothing else
    fn select_block(&mut self, from: (usize, i64), to: (usize, i64)) -> Result<(), String> {
        let a = self.desk.act();
        a.ed.set_passage(a.lay, from, to)?;
        a.ed.select_mark(a.lay, None)?;
        a.ed.change("input", Field::Bool(false))?;
        self.pick_passage()?;
        self.reselected();
        Ok(())
    }
    /// Filter by: every marking of a kind selected, in the bars selected, else in the score, as a box selects
    /// them (Delete, Ctrl+Shift+H then act on them all), and nothing else. In time order: delete_marks
    /// goes from the last
    fn filter(&mut self, op: &Value) -> Result<(), String> {
        let mut a = self.desk.act();
        let (label, place, mut list) = a.of_kind(op)?;
        if list.is_empty() { a.say(&format!("No {label} in {place}.")); return Ok(()) }
        list.sort_by(|&x, &y| a.lay.marks[x].tick.unwrap_or(0.0).total_cmp(&a.lay.marks[y].tick.unwrap_or(0.0)));
        a.say(&format!("Selected {} {label} in {place}.", list.len()));
        a.ed.score_pressed(None);
        a.ed.clear_passage();
        a.ed.change("piece_tick", Field::Nil)?;
        a.ed.change("input", Field::Bool(false))?;
        a.ed.select_marks(a.lay, &list.iter().map(|i| i + 1).collect::<Vec<_>>())?;
        self.clear_notes();
        Ok(())
    }
    /// Left / Right with bars selected: the passage a bar on (extend, Shift: its end)
    fn move_passage(&mut self, dir: i64, extend: bool) -> Result<(), String> {
        let a = self.desk.act();
        let Some(to) = a.ed.move_passage(a.lay, dir.signum(), extend) else { return Ok(()) };
        self.pick_passage()?;
        self.reselected();
        self.keep_in_view(to);
        Ok(())
    }
    /// Left / Right with notes selected: the nearest note before the first of them, or after the last, on
    /// the same staff (its chord's top one), in its voice past any gap in it; none left in that voice that
    /// way: in any voice
    fn move_selection(&mut self, dir: i64) -> Result<(), String> {
        let takes = self.takes();
        let rows = self.selected(&takes);
        let Some(from) = (if dir > 0 { rows.last() } else { rows.first() }).cloned() else { return Ok(()) };
        self.desk.act().ed.clear_passage();
        let Some(cur) = self.heads(&takes, std::slice::from_ref(&from)).get(&(from.t, from.index)).and_then(|v| v.first().copied()) else { return Ok(()) };
        let a = self.desk.act();
        let tick = |i: usize| { let (si, r) = a.lay.hits[i].ev; a.staves[si].ev(r).tick };
        let pos = |i: usize| match &a.lay.hits[i].note {
            Sel::Note(si, r, k) => a.staves[*si].ev(*r).notes[*k].pos,
            Sel::Grace(si, r, k) => a.staves[*si].ev(*r).graces.as_ref().map_or(0, |g| g[*k].pos),
            _ => 0,
        };
        let voice = |i: usize| { let (si, r) = a.lay.hits[i].ev; a.staves[si].ev(r).voice.unwrap_or(1) };
        // (the nearest in its voice, and in any)
        let (mut own, mut any): (Option<usize>, Option<usize>) = (None, None);
        for i in query::notes(a.lay, a.staves, &json!({ "staff": a.lay.hits[cur].staff, "ids": true, "starts": true })) {
            if (tick(i) - tick(cur)) * dir <= 0 { continue }
            let nearer = |b: Option<usize>| b.is_none_or(|b| (tick(i) - tick(b)) * dir < 0 || tick(i) == tick(b) && pos(i) > pos(b));
            if nearer(any) { any = Some(i) }
            if voice(i) == voice(cur) && nearer(own) { own = Some(i) }
        }
        let Some(best) = own.or(any) else { return Ok(()) };
        let to = tick(best);
        self.pick(&[best], false);
        self.reselected();
        self.keep_in_view(to);
        Ok(())
    }
    /// of each chord selected, only its k-th note from the top (a passage: its notes chosen, no longer
    /// it)
    fn keep_chord_note(&mut self, k: i64) -> Result<(), String> {
        let takes = self.takes();
        self.desk.picks().keep_chord_note(&takes, k);
        let ed = self.desk.act().ed;
        ed.clear_passage();
        ed.change("piece_tick", Field::Nil)?;
        self.reselected();
        Ok(())
    }
    /// Esc: nothing selected (but Shift+click's anchor)
    fn deselect(&mut self) -> Result<(), String> {
        self.desk.act().ed.deselect()?;
        self.clear_notes();
        Ok(())
    }
    /// a notehead clicked: a piece of a tied note is selected on its own (a note value, a dynamic, Delete
    /// then act on that piece), any other note as a whole
    fn take_piece(&mut self, head: usize) -> Result<(), String> {
        let a = self.desk.act();
        let Some(id) = query::note_id(a.lay, a.staves, head) else { return Ok(()) };
        let tied = query::pieces(a.lay, a.staves, &id.take, id.index).len() > 1;
        let (si, r) = a.lay.hits[head].ev;
        let tick = if tied { Field::Num(a.staves[si].ev(r).tick as f64) } else { Field::Nil };
        a.ed.change("piece_tick", tick)
    }
    /// the note a menu is opened on (its notehead): selected alone when it isn't already
    pub(crate) fn select_head(&mut self, op: &Value) -> Result<(), String> {
        let i = place(op, "i")?;
        let a = self.desk.act();
        a.ed.click_head(a.lay, a.staves, i + 1);
        if a.lay.hits.get(i).is_none_or(|h| query::is_selected(h, a.staves)) { return Ok(()) }
        a.ed.clear_passage();
        self.pick(&[i], false);
        self.take_piece(i)?;
        self.reselected();
        Ok(())
    }

    /// the press on the score, with what it found under the mouse kept for its drag and its release
    fn press_with(&mut self, f: impl FnOnce(&mut Press)) {
        let ed = self.desk.act().ed;
        if let Some(mut p) = ed.press.clone() { f(&mut p); ed.put_press(Some(p)) }
    }
    /// A press on the score (mouse.rs's click_...: a break's mark, a note, a barline, a marking or a band)
    /// selects what it's on
    fn press_on(&mut self, what: &str, op: &Value) -> Result<(), String> {
        let a = self.desk.act();
        let before = span_before(a.ed, a.lay, a.staves);
        a.ed.score_pressed(op.get("brk").and_then(Value::as_f64));
        self.press_with(|p| p.old_span = before);
        match what {
            "click_break" => {
                let a = self.desk.act();
                a.ed.select_mark(a.lay, None)?;
                a.ed.clear_passage();
                self.clear_notes();
            }
            "click_note" => self.press_note(op)?,
            // a barline: selected; dragged, the bar's width: its stretchable part, from its first note to its
            // end (the marking and the bars let go: sel_other.rs)
            "click_barline" => {
                let (m, staff) = (need(op, "m")?, num(op, "staff")?);
                let start = op.get("start").is_some_and(|v| v == true);
                let a = self.desk.act();
                let mi = usize::try_from(m).map_err(|_| "act: no m")?;
                let ml = a.lay.measures.get(mi).ok_or("act: no such bar")?;
                let w0 = ml.x + ml.w - ml.first_x;
                // (on the pages, as formatted: the rooms it moves, barline_drag.rs; a line's first isn't selected)
                let room = a.pages.filter(|_| a.ed.page && a.ed.focus.is_none()).and_then(|pg| crate::barline_drag::reach(a.lay, pg, mi, start));
                if start && room.is_none() { return Ok(()) }
                a.ed.select_barline((!start).then(|| Barline { m: m as f64, staff }))?;
                // (a repeat's: its sign selected too)
                if op.get("i").is_some() { let i = place(op, "i")?; a.ed.select_mark(a.lay, Some(i + 1))? }
                self.press_with(|p| { p.bar = Some(m); p.w0 = Some(w0); p.room = room });
                self.clear_notes();
            }
            // (a dynamic in the row of the span: the span to it)
            "click_row" => {
                let i = place(op, "i")?;
                let a = self.desk.act();
                let at = mark_spot(a.lay, a.staves, i);
                a.ed.select_mark(a.lay, None)?;
                self.press_with(|p| p.dyn_at = at);
            }
            // a marking (Delete removes it; dragged: moved)
            "click_mark" => {
                let i = place(op, "i")?;
                let a = self.desk.act();
                a.ed.select_mark(a.lay, Some(i + 1))?;
                a.ed.clear_passage();
                self.clear_notes();
            }
            // elsewhere: a selected staff (dragged up or down, the room above it). Under a staff, nothing is picked in
            // its dynamics row: a dynamic goes on a note clicked, a span runs from one dynamic to another (click_row)
            "click_band" => {
                let (x, y, si) = (num(op, "x")?, num(op, "y")?, need(op, "staff")? as usize);
                let a = self.desk.act();
                a.ed.select_mark(a.lay, None)?;
                let on = si.checked_sub(1).and_then(|i| a.lay.staves.get(i)).is_some_and(|s| y >= s.top - 1.0 && y <= s.top + 5.0);
                let gap = a.passage().zip(bar_at(a.lay, x)).filter(|(r, bar)| on && si >= r.s1 && si <= r.s2 && *bar >= r.m1 && *bar <= r.m2)
                    .map(|(_, bar)| (si, bar));
                self.press_with(|p| p.gap = gap);
            }
            other => return Err(format!("act: no {other:?}")),
        }
        Ok(())
    }
    /// ...a note (i: its notehead): alone, taken in or out (how: toggle), with those already (add), or those
    /// from the last one clicked to it (between: on their staves and the staves between, from the earlier
    /// one's time to the later's); one already selected stays so until it's let go. Heard, and the next
    /// Shift+click's anchor (anchor). piece: a tied note's piece on its own
    fn press_note(&mut self, op: &Value) -> Result<(), String> {
        let i = place(op, "i")?;
        let a = self.desk.act();
        let hit = a.lay.hits.get(i).ok_or("act: no such note")?;
        let (staff, tick) = (hit.staff, a.staves[hit.ev.0].ev(hit.ev.1).tick);
        let pitch = query::pitch_of(hit, a.staves).ok_or("act: a note of no pitch")?;
        let was = query::is_selected(hit, a.staves);
        let at = staff.checked_sub(1).and_then(|k| a.lay.staves.get(k));
        let (fifths, shift) = at.map_or((0, 0), |s| (note_input::key_at(a.lay, s, tick as f64), s.shift));
        a.ed.click_head(a.lay, a.staves, i + 1);
        a.ed.select_mark(a.lay, None)?;
        a.ed.clear_passage();
        let drums = at.and_then(note_input::drums).cloned();
        // (its column, as the layout places it: its bar's start and its place there; the room by hand before it)
        let col = a.lay.mticks.get(hit.ev.1.mi).map(|m| m.0 + a.staves[hit.ev.0].ev(hit.ev.1).t)
            .map(|t| (t, crate::project::note_space(a.h).into_iter().find(|e| e.0 == t).map_or(0.0, |e| e.1)));
        self.press_with(|p| { p.steps = 0.0; p.was_sel = was; p.pitch = Some(pitch as f64); p.fifths = Some(fifths as f64); p.shift = shift; p.drums = drums; p.col = col });
        if flag(op, "piece") { self.take_piece(i)? } else { self.desk.act().ed.change("piece_tick", Field::Nil)? }
        match text(op, "how").unwrap_or("") {
            "toggle" => for (take, index) in self.head_refs(&[i]) { self.desk.picks().toggle(take, index) },
            "between" => {
                let a = self.desk.act();
                if let Some(from) = a.ed.others.anchor.clone() {
                    let (s, t) = (staff as f64, tick as f64);
                    let heads = query::notes(a.lay, a.staves, &json!({ "ids": true, "s1": s.min(from.staff), "s2": s.max(from.staff),
                                                                       "t1": t.min(from.tick), "t2": t.max(from.tick), "t2_in": true }));
                    self.pick(&heads, false);
                }
            }
            "add" => { self.pick(&[i], true); }
            "only" => { self.pick(&[i], false); }
            _ => {}
        }
        self.hear_at(i)?;
        let ed = self.desk.act().ed;
        if flag(op, "anchor") { ed.set_anchor(Some(Anchor { staff: staff as f64, tick: tick as f64 })) }
        ed.change("last_pitch", Field::Num(pitch as f64))?;
        self.reselected();
        Ok(())
    }

    /// a click on one of the notes selected, let go: just that note
    pub(crate) fn just_the_note(&mut self) {
        let Some(head) = self.desk.act().ed.others.head.clone() else { return };
        let Some(take) = self.desk.take_named(&head.take) else { return };
        let takes = self.takes();
        self.desk.picks().select(&takes, &[(take, head.index)], false);
        self.reselected();
    }
    /// A band let go: a span chosen in a staff's dynamics row (from a dynamic: click_row), else (dragged) the notes in it, or
    /// with none its markings (dynamics, hairpins, techniques, articulations, slurs, pedal...: Delete deletes
    /// them, Ctrl+Shift+H hides or shows them), else (a click) the bar on the staff there, or between a grand staff's
    /// two staves on both (Shift: the passage up to it), or nothing. A click takes the edit cursor there. at: the mouse (mx, my) and what's there
    /// (staff, x, y), the window as the pages are in it (view)
    pub(crate) fn band_end(&mut self, p: &Press, at: &Value, moved: bool, shift: bool) -> Result<(), String> {
        let (x, y, si) = (num(at, "x")?, num(at, "y")?, need(at, "staff")? as usize);
        let (mx, my) = (num(at, "mx")?, num(at, "my")?);
        if let Some(from) = &p.dyn_at {
            if self.span_end(p, from, (mx - p.x, my - p.y), (x, y, si), moved, shift)? { return Ok(()) }
        }
        if moved { return self.boxed(p, at, (mx, my), (x, y), shift) }
        let a = self.desk.act();
        let on = si.checked_sub(1).and_then(|i| a.lay.staves.get(i)).is_some_and(|s| y >= s.top - 1.0 && y <= s.top + 5.0);
        // (between a grand staff's two staves, or two of one instrument's: the bar on both, however close they are)
        let both = between_staves(&a.lay.staves, y);
        let tick = tick_at(&a.lay.timemap, x);
        // (its line's bars only: past a line's last barline is the margin, not the next line's first bar)
        let line = at["line"].as_array().and_then(|l| Some((l.first()?.as_i64()?, l.get(1)?.as_i64()?)));
        match bar_at(a.lay, x).filter(|_| on || both.is_some()).filter(|b| line.is_none_or(|(m1, m2)| *b >= m1 && *b <= m2)) {
            Some(bar) => {
                match both {
                    Some((s1, s2)) if !shift => a.ed.set_passage(a.lay, (s1, bar), (s2, bar))?,
                    Some((_, s2)) => a.ed.select_bar(a.lay, s2, bar, true)?,
                    None => a.ed.select_bar(a.lay, si, bar, shift)?,
                }
                a.ed.select_mark(a.lay, None)?;
                self.pick_passage()?;
                self.reselected();
            }
            None => {
                a.ed.clear_passage();
                if !shift && self.any_selected() { self.clear_notes() }
            }
        }
        self.cursor_to(tick / TPQ as f64, false);
        Ok(())
    }
    /// A Shift+press on a dynamic in a staff's dynamics row let go: a click chooses the span from the span or dynamic
    /// chosen before in that row to it, a drag along the row the span it covers
    /// (where a dynamic or a hairpin goes next: mark_acts.rs). The notes' selection goes, the edit cursor goes
    /// to its start. False for a drag off the row, or up or down (a box, as elsewhere). from: where it was
    /// pressed; by: how far the mouse went since; to: where it is
    fn span_end(&mut self, p: &Press, from: &DynSpan, by: (f64, f64), to: (f64, f64, usize), moved: bool, shift: bool) -> Result<bool, String> {
        let a = self.desk.act();
        let mut end = from.t1;
        if moved {
            if by.1.abs() > by.0.abs() || to.2 as f64 != from.staff { return Ok(false) }
            match dyn_at(a.lay, a.staves, to.0, to.1, to.2) { Some(b) if b.voice == from.voice => end = b.t1, _ => return Ok(false) }
        }
        if (from.staff as usize).checked_sub(1).and_then(|i| a.lay.staves.get(i)).is_none_or(|s| s.track.is_none()) { return Ok(false) }
        let (mut t1, mut t2) = (from.t1.min(end), from.t1.max(end));
        if let Some(old) = p.old_span.as_ref().filter(|o| shift && !moved && o.staff == from.staff && o.voice == from.voice) {
            (t1, t2) = if end >= old.t1 { (old.t1, end) } else { (end, old.t2) };
        }
        a.ed.select_dyn_span(Some(DynSpan { t1, t2, ..from.clone() }))?;
        self.clear_notes();
        self.cursor_to(t1 / TPQ as f64, false);
        Ok(true)
    }
    /// a box let go: from where the press was to the mouse
    fn boxed(&mut self, p: &Press, at: &Value, m: (f64, f64), here: (f64, f64), shift: bool) -> Result<(), String> {
        let a = self.desk.act();
        let sp = a.ed.sp;
        let (mut notes, mut marks) = (vec![], vec![]);
        match a.pages.filter(|_| a.ed.page) {
            Some(pages) => {
                let win = Window::of(&at["view"], Some(pages))?.ok_or("act: a box with no view")?;
                let b = [p.x.min(m.0), p.y.min(m.1), p.x.max(m.0), p.y.max(m.1)];
                for sy in &pages.systems {
                    let (n, k) = line_box(a.lay, a.staves, sy, &a.ed.line_rect(&win, a.lay, sy), sp, b);
                    notes.extend(n);
                    for i in k { if !marks.contains(&i) { marks.push(i) } }
                }
            }
            None => {
                let from = (here.0 - (m.0 - p.x) / sp, here.1 - (m.1 - p.y) / sp);
                let b = json!({ "x1": from.0.min(here.0), "y1": from.1.min(here.1), "x2": from.0.max(here.0), "y2": from.1.max(here.1) });
                notes = query::notes(a.lay, a.staves, &json!({ "ids": true, "box": b }));
                marks = query::marks(a.lay, &json!({ "skip": BOX_SKIP, "centre": b }));
            }
        }
        a.ed.clear_passage();
        a.ed.change("piece_tick", Field::Nil)?;
        // (its markings only with no note in it: the marking selected let go, sel_other.rs)
        let marks: Vec<usize> = if notes.is_empty() && !shift { marks.into_iter().map(|i| i + 1).collect() } else { vec![] };
        a.ed.select_marks(a.lay, &marks)?;
        self.pick(&notes, shift);
        self.reselected();
        Ok(())
    }

    /// the edit cursor to a place in quarter notes (play: playback goes on from there)
    fn cursor_to(&mut self, q: f64, play: bool) {
        let h = self.desk.act().h;
        if let Some(t) = h.qn_time(q) { h.set_edit_cursor(t, false, play) }
    }
    /// Y: the edit cursor (while playing, playback jumps there) to the start of the bars selected, else of
    /// the earliest note selected
    fn cursor_to_selection(&mut self) {
        let a = self.desk.act();
        let q = match a.passage() {
            Some(r) => Some(r.t1 as f64 / TPQ as f64),
            None => { let takes = self.takes(); self.selected(&takes).first().map(|n| n.qs) }
        };
        let Some(q) = q else { self.desk.act().say("Y: select notes or bars first."); return };
        self.cursor_to(q, true);
        self.keep_in_view((q * TPQ as f64 + 0.5).floor() as i64);
    }
    /// Go to bar: the edit cursor to the start of the bar typed
    fn go_to_bar(&mut self, op: &Value) -> Result<(), String> {
        let bars = self.desk.act().lay.mticks.len();
        let Some(typed) = op.get("typed") else {
            self.ask(json!({ "act": "go_to_bar", "facts": {}, "title": "Go to bar", "fields": [[format!("Bar number (1-{bars})"), ""]] }))?;
            return Ok(());
        };
        let typed = typed.get(0).and_then(Value::as_str).unwrap_or("");
        let digits: String = typed.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).collect();
        if digits.is_empty() || bars == 0 { return Ok(()) }
        let start = self.desk.act().lay.mticks[digits.parse().unwrap_or(usize::MAX).clamp(1, bars) - 1].0;
        self.cursor_to(start as f64 / TPQ as f64, false);
        self.keep_in_view(start);
        Ok(())
    }

    /// Focus on staves turned off, or on: the instruments with selected bars, else with selected notes
    /// (shown.rs); whether others are to be shown
    fn focus(&mut self) -> bool {
        let a = self.desk.act();
        if a.ed.focus.is_none() && !a.shown { return false }
        let takes = self.takes();
        let rows = self.selected(&takes);
        let a = self.desk.act();
        let mut notes: Vec<String> = Vec::new();
        for g in rows.iter().filter_map(|n| a.h.track_guid(a.h.clip_track(takes[n.t])?)) { if !notes.contains(&g) { notes.push(g) } }
        a.ed.toggle_focus(a.lay, a.ids, notes)
    }
    /// where the score shows the earliest note selected: its staff (1-based) and tick (none: no note is
    /// selected, or it's one the score doesn't show)
    pub(crate) fn first_drawn(&mut self) -> Option<(usize, i64)> {
        let takes = self.takes();
        let n = self.selected(&takes).into_iter().next()?;
        let head = *self.heads(&takes, std::slice::from_ref(&n)).get(&(n.t, n.index))?.first()?;
        let a = self.desk.act();
        let hit = &a.lay.hits[head];
        Some((hit.staff, a.staves[hit.ev.0].ev(hit.ev.1).tick))
    }

    /// an act of this file's by its name (None: not one of them): whether the score is to be read again
    pub(crate) fn select_act(&mut self, act: &str, op: &Value) -> Option<Result<bool, String>> {
        // (its own acts only: nothing done with no score shown)
        let on = |d: &mut Self, f: &mut dyn FnMut(&mut Self) -> Result<(), String>| Some(if d.desk.act().shown { f(d).map(|_| false) } else { Ok(false) });
        match act {
            "select_staves" => on(self, &mut |d| d.select_staves(op)),
            "select_page" | "select_system" | "select_instrument" => on(self, &mut |d| d.select_around(&act["select_".len()..])),
            "filter" => on(self, &mut |d| d.filter(op)),
            "check_passage" => on(self, &mut |d| d.check_passage()),
            "move_passage" => on(self, &mut |d| d.move_passage(need(op, "dir")?, flag(op, "extend"))),
            "move_selection" => on(self, &mut |d| d.move_selection(need(op, "dir")?)),
            "keep_chord_note" => on(self, &mut |d| d.keep_chord_note(need(op, "k")?)),
            "deselect" => on(self, &mut |d| d.deselect()),
            "click_break" | "click_note" | "click_barline" | "click_row" | "click_mark" | "click_band" => on(self, &mut |d| d.press_on(act, op)),
            "cursor_to_selection" => on(self, &mut |d| { d.cursor_to_selection(); Ok(()) }),
            "go_to_bar" => on(self, &mut |d| d.go_to_bar(op)),
            "focus" => Some(Ok(self.focus())),
            "unfocus" => { let ed = self.desk.act().ed; let was = ed.focus.is_some(); ed.set_focus(None); Some(Ok(was)) }
            _ => None,
        }
    }
}

/// the bars (0-based, first and last) of the lines bars m1 to m2 are on, or of the pages those lines
/// are on (page). None: no line has them
pub(crate) fn lines_around(systems: &[System], m1: i64, m2: i64, page: bool) -> Option<(i64, i64)> {
    let bars = |sy: &System| (sy.m1 as i64 - 1, sy.m2 as i64 - 1);
    let mut on = systems.iter().filter(|sy| { let (a, b) = bars(sy); a <= m2 && b >= m1 });
    let first = on.next()?;
    let last = on.last().unwrap_or(first);
    let (p1, p2) = (first.page, last.page);
    let (first, last) = if page {
        (systems.iter().find(|sy| sy.page == p1)?, systems.iter().rfind(|sy| sy.page == p2)?)
    } else { (first, last) };
    Some((bars(first).0, bars(last).1))
}

/// the two staves (1-based) of one instrument (instruments_of's: a grand staff's) that layout y falls between, in the
/// room between the one's bottom line and the other's top line, half a space from each (the staff's own there)
fn between_staves(staves: &[StaffInfo], y: f64) -> Option<(usize, usize)> {
    let i = staves.windows(2).position(|w| y > w[0].top + 4.5 && y < w[1].top - 0.5)? + 1;
    (instruments_of(staves, i, i).1 > i).then_some((i, i + 1))
}

/// staves s1 to s2 (1-based) widened to the whole of the instruments they are staves of: a grand
/// staff's two (one track), a keyboard written as a folder's (its tracks grouped so); a brace the
/// user put over several instruments doesn't make them one
pub(crate) fn instruments_of(staves: &[StaffInfo], s1: usize, s2: usize) -> (usize, usize) {
    fn folder(s: &StaffInfo) -> Option<&str> { s.group.as_deref().filter(|g| g.starts_with("folder:")) }
    let one = |i: usize, j: usize| {
        let (x, y) = (&staves[i - 1], &staves[j - 1]);
        x.track.is_some() && x.track == y.track || folder(x).is_some() && folder(x) == folder(y)
    };
    let (mut a, mut b) = (s1.clamp(1, staves.len().max(1)), s2.min(staves.len()));
    while a > 1 && one(a - 1, a) { a -= 1 }
    while b >= 1 && b < staves.len() && one(b, b + 1) { b += 1 }
    (a, b)
}

/// A left press on the note palette (palette.rs's press; op: the window and the mouse in it), on a score
/// shown: what it does, an act's op, or null. A rest selected takes a value or dots as a note selected does
pub fn palette_press(desk: &mut dyn Desk, op: &Value) -> Result<Value, String> {
    let a = desk.act();
    if !a.shown { return Ok(Value::Null) }
    let Some(item) = palette::hit(&palette::Frame::of(op, a.ed)) else { return Ok(Value::Null) };
    let valued = matches!(item.kind, palette::Kind::Value(_) | palette::Kind::Dot | palette::Kind::DoubleDot);
    let mut e = Edits::new(desk);
    let selection = e.any_selected() || valued && e.rest_picked().is_some();
    let a = desk.act();
    let in_dynamics = a.ed.others.dyn_span.is_some();
    palette::press(item, selection, in_dynamics, a.ed)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::layout::{BarPlace, Hit, MarkRec, StaffInfo};
    use crate::model::{Bar, Event, EvRef, Note, NoteId};
    use crate::pages::Band;

    /// two staves of two bars of 4/4 (a bar 40 spaces wide), a quarter note on each beat of the first bar
    /// (its place in take "t1" or "t2"); a dynamic under the first staff, a rest, a slur over both
    pub(crate) fn score() -> (Layout, Vec<Staff>) {
        let mut staves = Vec::new();
        let mut hits = Vec::new();
        for s in 0..2 {
            let events: Vec<Event> = (0..4).map(|b| Event {
                tick: b * 960, dur: 960, chord: true,
                notes: vec![Note { id: Some(NoteId { take: format!("t{}", s + 1).into(), index: b }), pitch: 60 + b, sel: Some(false), ..Note::default() }],
                ..Event::default()
            }).collect();
            for b in 0..4usize {
                let (x, y) = (5.0 + 8.0 * b as f64, 10.0 * s as f64 + 2.0);
                let r = EvRef { mi: 0, ei: b };
                hits.push(Hit { x1: x, y1: y - 0.5, x2: x + 1.2, y2: y + 0.5, staff: s + 1, note: Sel::Note(s, r, 0), ev: (s, r) });
            }
            staves.push(Staff { measures: vec![Bar { events, ..Bar::default() }], dyn_row: 5.0, ..Staff::default() });
        }
        let staff = |t: &str, top: f64| StaffInfo { track: Some(t.into()), top, ..StaffInfo::default() };
        let mark = |kind: &'static str, staff: Option<usize>, x: f64, y: f64| MarkRec { kind, staff, tick: Some(960.0), x1: x - 0.5, x2: x + 0.5, y1: y - 0.5, y2: y + 0.5, ..MarkRec::default() };
        let bar = |x: f64| BarPlace { x, w: 40.0, num: 4, den: 4, ..BarPlace::default() };
        let lay = Layout { left: 2.5,
            staves: vec![staff("p1", 0.0), staff("p2", 10.0)], hits, height: 14.0,
            measures: vec![bar(0.0), bar(40.0)], mticks: vec![(0, 3840), (3840, 3840)],
            timemap: vec![(0.0, 5.0), (960.0, 13.0), (1920.0, 21.0), (2880.0, 29.0), (3840.0, 45.0), (7680.0, 85.0)],
            marks: vec![mark("dyn", Some(1), 13.5, 8.0), mark("rest", Some(1), 21.0, 2.0), mark("slur", None, 25.0, 6.0)],
            ..Layout::default()
        };
        (lay, staves)
    }

    #[test]
    fn a_place_in_a_dynamics_row() {
        let (lay, staves) = score();
        let at = dyn_at(&lay, &staves, 21.4, 8.5, 1).unwrap();
        assert_eq!((at.staff, at.t1, at.t2, at.voice, at.y), (1.0, 1920.0, 1920.0, Some(1.0), Some(9.0)), "the third beat");
        assert!(dyn_at(&lay, &staves, 21.4, 2.0, 1).is_none(), "in the staff: none");
        assert!(dyn_at(&lay, &staves, 21.4, 8.5, 0).is_none());
        let m = mark_spot(&lay, &staves, 0).unwrap();
        assert_eq!((m.staff, m.t1, m.y), (1.0, 960.0, Some(9.0)), "a dynamic's own tick, its row's height");
        assert!(mark_spot(&lay, &staves, 1).is_none(), "a rest has none");
        let mut ed = Editor::default();
        assert!(span_before(&ed, &lay, &staves).is_none());
        ed.select_mark(&lay, Some(1)).unwrap();
        assert_eq!(span_before(&ed, &lay, &staves).unwrap().t1, 960.0, "the dynamic selected");
    }

    #[test]
    fn a_box_on_a_page_line() {
        let (lay, staves) = score();
        let win = Window { w: 1000.0, h: 800.0, gutter: 100.0, toolbar: 30.0, pad: 20.0, gap: 24.0, ui: 1.0, count: 1.0, space: 2.0, ..Default::default() };
        let ed = Editor { sp: 4.0, scroll_x: 7.0, scroll_y: 3.0, ..Editor::default() };
        let mut sy = System { m1: 1, m2: 2, page: 1, y: 5.0, xa: 0.0, xb: 80.0, names_w: 4.0, h: Some(14.0), ..System::default() };
        let r = ed.line_rect(&win, &lay, &sy);
        // (a page 420 wide centred in 900: 340 less the scroll; 12 mm of margin at 2 pixels a mm; the names
        // and the indent before its first bar)
        assert_eq!((r.x, r.y, r.w, r.h), (333.0 + 24.0, 47.0 + 24.0 + 20.0, 420.0 - 48.0, 56.0));
        assert_eq!((r.ox, r.oy), (r.x + 26.0, r.y));
        let win_box = |x1: f64, y1: f64, x2: f64, y2: f64| [r.ox + x1 * 4.0, r.oy + y1 * 4.0, r.ox + x2 * 4.0, r.oy + y2 * 4.0];
        assert_eq!(line_box(&lay, &staves, &sy, &r, 4.0, win_box(4.0, 0.0, 15.0, 4.0)), (vec![0, 1], vec![]));
        assert_eq!(line_box(&lay, &staves, &sy, &r, 4.0, win_box(10.0, 5.5, 30.0, 9.5)), (vec![], vec![0, 2]), "the rest isn't taken");
        assert_eq!(line_box(&lay, &staves, &sy, &r, 4.0, win_box(4.0, 200.0, 15.0, 210.0)), (vec![], vec![]), "off the line");
        // the first staff hidden, the second drawn 8 spaces higher
        sy.hidden = Some(vec![true, false]);
        sy.bands = Some(vec![Band { y1: 0.0, y2: 7.0, dy: 0.0 }, Band { y1: 7.0, y2: 14.0, dy: 8.0 }]);
        assert_eq!(line_box(&lay, &staves, &sy, &r, 4.0, win_box(4.0, 3.0, 15.0, 5.0)), (vec![4, 5], vec![]));
        assert!(line_box(&lay, &staves, &sy, &r, 4.0, win_box(4.0, 0.0, 15.0, 2.0)).0.is_empty(), "a hidden staff's: none");
    }

    #[test]
    fn the_lines_and_pages_around_bars() {
        // (bars 1-3 and 4-6 on page 1, 7-8 and 9-12 on page 2; 0-based from here on)
        let line = |m1, m2, page| System { m1, m2, page, ..System::default() };
        let lines = [line(1, 3, 1), line(4, 6, 1), line(7, 8, 2), line(9, 12, 2)];
        let around = |m1, m2, page| lines_around(&lines, m1, m2, page);
        assert_eq!(around(4, 4, false), Some((3, 5)), "a bar: its line");
        assert_eq!(around(4, 4, true), Some((0, 5)), "...its page");
        assert_eq!(around(5, 6, false), Some((3, 7)), "bars across two lines: both");
        assert_eq!(around(5, 6, true), Some((0, 11)), "...across two pages: both");
        assert_eq!(around(7, 7, true), Some((6, 11)));
        assert_eq!(around(11, 11, false), Some((8, 11)), "the last bar");
        assert_eq!(around(12, 12, false), None, "past the last line");
        assert_eq!(lines_around(&[], 0, 0, true), None, "no lines");
    }

    #[test]
    fn the_instruments_of_staves() {
        let on = |track: &str, group: Option<&str>| StaffInfo { track: Some(track.into()), group: group.map(String::from), ..StaffInfo::default() };
        // flute; a piano's grand staff (one track); a harp written as a folder (two tracks); violins I and II under a brace
        let staves = [on("fl", None), on("pno", None), on("pno", None), on("hp1", Some("folder:harp")), on("hp2", Some("folder:harp")),
                      on("v1", Some("strings")), on("v2", Some("strings"))];
        let of = |s1, s2| instruments_of(&staves, s1, s2);
        assert_eq!(of(1, 1), (1, 1), "a staff of its own");
        assert_eq!((of(2, 2), of(3, 3)), ((2, 3), (2, 3)), "either staff of a grand staff: both");
        assert_eq!(of(5, 5), (4, 5), "a folder's: its staves");
        assert_eq!(of(6, 6), (6, 6), "a brace over instruments: not one");
        assert_eq!(of(1, 4), (1, 5), "from the first's first staff to the last's last");
        assert_eq!(of(3, 7), (2, 7));
        let untracked = [StaffInfo::default(), StaffInfo::default()];
        assert_eq!(instruments_of(&untracked, 1, 1), (1, 1), "staves with no track: each its own");
    }

    #[test]
    fn bars_by_place() {
        let (lay, _) = score();
        assert_eq!((bar_at(&lay, -0.1), bar_at(&lay, 0.0), bar_at(&lay, 40.0), bar_at(&lay, 80.0)), (None, Some(0), Some(1), None));
    }

    #[test]
    fn the_notes_selected_shown() {
        let (lay, staves) = score();
        let mut core = Core::new();
        (core.layout, core.staves) = (lay, staves);
        let mut ed = Editor { piece_tick: Some(960.0), ..Editor::default() };
        ed.select_dyn_span(Some(DynSpan { staff: 1.0, t1: 0.0, t2: 0.0, voice: Some(1.0), y: None })).unwrap();
        ed.piece_tick = Some(960.0);
        let sel = |c: &Core| c.layout.hits.iter().enumerate().filter(|(_, h)| query::is_selected(h, &c.staves)).map(|(i, _)| i).collect::<Vec<_>>();
        show(&mut core, &mut ed, &[]).unwrap();
        assert!(ed.others.dyn_span.is_some() && ed.piece_tick.is_none(), "no note: the span stays");
        ed.piece_tick = Some(960.0);
        show(&mut core, &mut ed, &[(Some("t1".into()), 1)]).unwrap();
        assert_eq!((sel(&core), ed.piece_tick, ed.others.dyn_span.is_some()), (vec![1], Some(960.0), false), "its piece kept, the span let go");
        show(&mut core, &mut ed, &[(Some("t1".into()), 2), (None, 5)]).unwrap();
        assert_eq!((sel(&core), ed.piece_tick), (vec![2], None), "another note too (one the score doesn't show): no piece");
        ed.piece_tick = Some(960.0);
        show(&mut core, &mut ed, &[(Some("t2".into()), 3)]).unwrap();
        assert_eq!((sel(&core), ed.piece_tick), (vec![7], None), "not that note's");
    }
}
