//! A marking, a beam or a stem's end, a rest, the bar numbers or a staff dragged up or down
//! (was Score Editor.lua's lift_start, lift_drag, lift_end
//! and beam_drag_flip; a staff: their twelfth, PV.gap_drag_start, PV.gap_drag and PV.gap_drag_end).
//! A marking is moved that far from where it's placed, by quarter spaces (a rest: by halves, line to
//! space, its ledger lines with it off the staff), as the mouse goes, kept
//! with its staff's track (the bar numbers' height with the project); one undo step when it's let
//! go. A beam goes whole, or one of its ends, turning it about the other. A beam dragged past its
//! notes turns their stems, staying under the mouse. Delete puts them back where the score places
//! them (deletes.rs). A staff of the bars selected, pressed between their notes: the room above it
//! on that line, by quarter spaces too, kept with the project (spacing.rs's RoomDrag).

use std::collections::BTreeMap;

use score_host::Track;
use serde_json::Value;

use crate::actions::Act;
use crate::deletes::height_keys;
use crate::desk::{Desk, Edits};
use crate::editor::Window;
use crate::layout::{free_x, mark_key, x_at, x_key, MarkRec};
use crate::press_view::Held;
use crate::profiles::{c_g, Value as V};
use crate::project;
use crate::render::Fold;
use crate::scroll;
use crate::scrollbars;
use crate::spacing::{self, Gaps, RoomDrag};
use crate::stem_acts::Which;
use crate::theory::TPQ;
use crate::track;
use crate::under::{beat_at, Under};
use crate::undo::{ITEMS, PROJECT, TRACKS};
use crate::writes;

/// the markings that can be
const LIFTABLE: &[&str] = &["dyn", "text", "artic", "orn", "pin", "pedal", "legato", "tempo", "beam", "flag", "rest"];

/// what the press drags up or down
#[derive(Clone, Debug)]
pub struct Lift {
    /// where its height is kept: its staff's track, the key there; none: the bar numbers', the
    /// project's, which was so much
    at: Result<(Track, String), f64>,
    /// the heights that move with it, each as it was
    keys: Vec<(String, f64)>,
    /// a beam across the staves on a line with its staves moved: that line's, and its ends' middles
    /// that move, as laid out and as drawn there
    ends: Option<(Fold, Vec<(f64, f64)>)>,
    /// a beam's one end (0-based)
    end: Option<usize>,
    /// where the mouse took it, how far down it has gone since (spaces), whether it has gone
    /// anywhere, turned its stems, and whether those are to be looked at (moved since)
    y: f64, v: f64, changed: bool, turned: bool, look: bool,
    /// a tempo mark dragged across instead (free_x): where the mouse took it, as laid out (v: how far across since)
    across: Option<f64>,
}

/// the drags a press leads to which change the score as they go (mouse_acts.rs; mx, my and
/// view: under.rs's): press_view.rs's press_drag, a marking's or a staff's then done here, a barline, a
/// trill line's end or a marking's note where the mouse is laid out (press_live). Its answer, and edited: the
/// score to be read again; live: laid out again as it's dragged
pub fn drag(desk: &mut dyn Desk, frame: &Value) -> Result<V, String> {
    let mut r = desk.act().ed.press_drag(frame)?;
    let V::Object(answer) = &mut r else { return Ok(r) };
    let act = match answer.get("act".as_bytes()) { Some(V::Array(a)) => a.clone(), _ => vec![] };
    let my = frame.get("my").and_then(Value::as_f64).unwrap_or(0.0);
    let is = |name: &[u8]| matches!(act.first(), Some(V::Str(n)) if n == name);
    let mut live = is(b"note") && act.get(2) == Some(&V::Bool(true));   // (the notes moved: press_drag)
    if is(b"slide") && act.get(2) == Some(&V::Bool(true)) || is(b"target") {
        live = follow(&mut desk.act(), frame)?;
    }
    if is(b"note_space") {                         // (a note sideways: the room before it, as it goes)
        let a = desk.act();
        live = a.ed.press_live(a.lay, 0.0, None)?;
    }
    if is(b"pan") {                                // (the pages dragged about)
        let by = |i: usize| match act.get(i) { Some(V::Float(x)) => *x, Some(V::Int(x)) => *x as f64, _ => 0.0 };
        let a = desk.act();
        scroll::to(a.ed, Window::of(&frame["view"], a.pages)?.as_ref(), by(1), by(2))?;
    }
    let a = desk.act();
    if a.ed.press.as_ref().is_some_and(|p| scrollbars::is(&p.kind)) {
        let mx = frame.get("mx").and_then(Value::as_f64).unwrap_or(0.0);
        if let Some(win) = Window::of(&frame["view"], a.pages)? { scrollbars::drag(a.ed, a.h, &win, mx, my)? }
    }
    answer.insert(b"live".to_vec(), V::Bool(live));
    let mut d = Edits::new(desk);
    let done = match act.first() {
        Some(V::Str(n)) if n == b"axis" => {
            let up = matches!(act.get(1), Some(V::Bool(true)));
            d.lift(None, up, frame).and_then(|held| if held { d.lift_to(frame) } else { Ok(false) })
        }
        Some(V::Str(n)) if n == b"lift" => d.lift_to(frame),
        Some(V::Str(n)) if n == b"gap_start" => d.take_staff().map(|_| false),
        Some(V::Str(n)) if n == b"gap" => d.staff_to(my),
        _ => Ok(false),
    };
    let edited = done.unwrap_or_else(|e| { d.failed(&e); true });
    answer.insert(b"edited".to_vec(), V::Bool(edited));
    Ok(r)
}

/// what's dragged sideways laid out where the mouse is: a marking's note there (none on its staff: left
/// where it was), and whether that changed
fn follow(a: &mut Act, frame: &Value) -> Result<bool, String> {
    let Some(u) = Under::of(a.h, a.ed, a.lay, a.staves, a.pages, frame)? else { return Ok(false) };
    let mark = a.ed.press.as_ref().is_some_and(|p| p.kind == "mark");
    let to = a.ed.held.as_ref().filter(|_| mark).and_then(|m| u.goal(&m.rec, m.voice));
    if mark && to.is_none() { return Ok(false) }
    let x = u.x();
    a.ed.press_live(a.lay, x, to.map(|g| g.tick))
}

/// so many pixels in spaces of sp, by quarters
fn quarters(px: f64, sp: f64) -> f64 { (px / sp * 4.0 + 0.5).floor() / 4.0 }
/// ...by halves: a rest from line to space to line
fn halves(px: f64, sp: f64) -> f64 { (px / sp * 2.0 + 0.5).floor() / 2.0 }

/// a beam's or a flag's end pressed (op lift; which: a beam's, 1-based): dragged up or down from now
pub fn start(desk: &mut dyn Desk, op: &Value) -> Result<(), String> {
    let end = op.get("which").and_then(Value::as_f64).filter(|&k| k >= 1.0).map(|k| k as usize - 1);
    Edits::new(desk).lift(end, true, op).map(|_| ())
}

/// once the score is laid out as dragged (op crossed; my): a beam past its notes turns their stems.
/// Whether it did: the score to be read again, at once
pub fn crossed(desk: &mut dyn Desk, op: &Value) -> bool {
    let mut d = Edits::new(desk);
    let my = op.get("my").and_then(Value::as_f64).unwrap_or(0.0);
    d.cross(my).unwrap_or_else(|e| { d.failed(&e); true })
}

impl Edits<'_> {
    /// the staff pressed dragged up or down from now on, the room above it on its line (none there:
    /// nothing dragged)
    fn take_staff(&mut self) -> Result<(), String> {
        let a = self.desk.act();
        let at = a.ed.press.as_ref().and_then(|p| p.gap);
        let gaps = project::line_gaps(a.h).into_iter().map(|(k, n)| (k, n.f())).collect();
        let mut room = at.zip(a.pages.filter(|_| a.shown)).and_then(|((si, bar), pg)| RoomDrag::of(a.lay, pg, a.ids, &gaps, si, bar));
        self.ask_room(&mut room, 0.0)?;
        let ed = &mut *self.desk.act().ed;
        ed.press_facts(&serde_json::json!({ "kind": if room.is_some() { "staff_gap" } else { "none" } }))?;
        ed.room = room;
        Ok(())
    }
    /// the least room of the line dragged, where a move by so much wants it
    fn ask_room(&mut self, room: &mut Option<RoomDrag>, by: f64) -> Result<(), String> {
        if let Some(r) = room.as_mut().filter(|r| r.wants(by)) { r.give(self.desk.line_room(r.line)?) }
        Ok(())
    }
    /// ...moved to where the mouse is; whether it moved
    fn staff_to(&mut self, my: f64) -> Result<bool, String> {
        let ed = &mut *self.desk.act().ed;
        let (Some(y), sp, mut room) = (ed.press.as_ref().map(|p| p.y), ed.sp, ed.room.take()) else { return Ok(false) };
        let by = quarters(my - y, sp);
        self.ask_room(&mut room, by)?;
        let mut a = self.desk.act();
        let changed = room.as_mut().is_some_and(|r| r.to(by));
        if let Some(r) = room.as_ref().filter(|_| changed) {
            let mut gaps: Gaps = project::line_gaps(a.h).into_iter().map(|(k, n)| (k, n.f())).collect();
            r.put(&mut gaps);
            a.write(&spacing::writes_of(&gaps));
        }
        a.ed.room = room;
        Ok(changed)
    }
    /// ...let go: its undo step, if it moved
    pub(crate) fn staff_end(&mut self) {
        let mut a = self.desk.act();
        if a.ed.room.take().is_some_and(|r| r.moved()) { a.step("space between staves", PROJECT) }
    }

    /// the marking pressed dragged up or down (up; one of a beam's ends: end), a tempo mark's row's
    /// anywhere across (sideways: free), or neither (sideways to a note, or one that can't be): the
    /// press's axis. Whether it's held
    fn lift(&mut self, end: Option<usize>, up: bool, frame: &Value) -> Result<bool, String> {
        let (lift, axis) = if up { (self.take_hold(end)?, "y") } else { (self.take_across(frame)?, "free") };
        let is = lift.is_some();
        let ed = &mut *self.desk.act().ed;
        ed.lift = lift;
        ed.press_facts(&serde_json::json!({ "axis": if is { axis } else { "x" } }))?;
        Ok(is)
    }
    /// ...a tempo mark's row's, from where its start is now (pushed after what's before it, too)
    fn take_across(&mut self, frame: &Value) -> Result<Option<Lift>, String> {
        let (m, x0) = {
            let a = self.desk.act();
            let (Some(p), Some(held)) = (&a.ed.press, &a.ed.held) else { return Ok(None) };
            if !free_x(&held.rec) { return Ok(None) }
            let mut at = frame.clone();
            (at["mx"], at["my"]) = (p.x.into(), p.y.into());
            let Some(x0) = Under::of(a.h, a.ed, a.lay, a.staves, a.pages, &at)?.map(|u| u.x()) else { return Ok(None) };
            (held.rec.clone(), x0)
        };
        let (Some(tick), Some(s)) = (m.tick, self.staff(m.staff)) else { return Ok(None) };
        let was = m.x1 + 0.2 - x_at(&self.desk.act().lay.timemap, tick);
        Ok(Some(Lift { at: Ok((s.track, s.key("marks_dy"))), keys: vec![(x_key(&m), was)], ends: None, end: None, y: 0.0, v: 0.0,
                       changed: false, turned: false, look: false, across: Some(x0) }))
    }
    fn take_hold(&mut self, end: Option<usize>) -> Result<Option<Lift>, String> {
        let (m, y) = {
            let a = self.desk.act();
            let (Some(p), Some(held)) = (&a.ed.press, &a.ed.held) else { return Ok(None) };
            (held.rec.clone(), p.y)
        };
        let lift = |at, keys, ends| Some(Lift { at, keys, ends, end, y, v: 0.0, changed: false, turned: false, look: true, across: None });
        if m.kind == "barnum" {                          // (all of them, whichever is dragged)
            let was = track::tonumber(&self.desk.act().h.project_get_bytes(crate::editor::SECTION, "bar_numbers_dy").unwrap_or_default());
            return Ok(lift(Err(was.map_or(0.0, |n| n.f())), vec![], None))
        }
        if !LIFTABLE.contains(&m.kind) { return Ok(None) }
        let Some(s) = self.staff(m.staff) else { return Ok(None) };
        let which = s.key("marks_dy");
        let kept = track::mark_offsets(self.desk.act().h, s.track, &which);
        let moves = |k: usize| m.kind != "beam" || end.is_none_or(|e| e == k);
        let keys = height_keys(&m).into_iter().enumerate().filter(|(k, _)| moves(*k))
            .map(|(_, key)| { let was = kept.iter().find(|e| e.0 == key.as_bytes()).map_or(0.0, |e| e.1.f()); (key, was) }).collect();
        let ends = match (&m.bm, m.anchors.as_ref().and_then(|a| a.first())) {
            (Some(bm), Some(&x)) if m.kind == "beam" => self.drawn().fold(x).map(|f| {
                let ends = bm.iter().take(2).enumerate().filter(|(k, _)| moves(*k)).map(|(_, &mid)| (mid, mid - f.smooth(mid))).collect();
                (f, ends)
            }),
            _ => None,
        };
        Ok(lift(Ok((s.track, which)), keys, ends))
    }

    /// what's dragged moved to where the mouse is (frame: mx, my, view); whether it moved
    fn lift_to(&mut self, frame: &Value) -> Result<bool, String> {
        let my = frame.get("my").and_then(Value::as_f64).unwrap_or(0.0);
        let across = {
            let a = self.desk.act();
            match a.ed.lift.as_ref().and_then(|l| l.across) {
                Some(x0) => match Under::of(a.h, a.ed, a.lay, a.staves, a.pages, frame)? {
                    Some(u) => Some(((u.x() - x0) * 4.0 + 0.5).floor() / 4.0),   // (by quarter spaces, as laid out)
                    None => return Ok(false),
                },
                None => None,
            }
        };
        let mut a = self.desk.act();
        let sp = a.ed.sp;
        let Some(l) = a.ed.lift.as_mut() else { return Ok(false) };
        let rest = a.ed.held.as_ref().is_some_and(|m| m.rec.kind == "rest");
        let v = match across { Some(v) => v, None if rest => halves(my - l.y, sp), None => quarters(my - l.y, sp) };
        if v == l.v { return Ok(false) }
        (l.v, l.changed, l.look) = (v, true, true);
        let l = l.clone();
        match &l.at {
            Err(was) => a.write_one("bar_numbers_dy", c_g(was + v, 6).as_bytes()),
            Ok((track, which)) => for (i, (key, was)) in l.keys.iter().enumerate() {
                let by = match &l.ends { Some((f, ends)) => f.unsmooth(ends[i].1 + v) - ends[i].0, None => v };
                let plan = writes::set_mark_offset(a.h, *track, which, key.as_bytes(), Some(was + by));
                a.write_track(*track, &plan);
            },
        }
        Ok(true)
    }

    /// the rest selected a line or a space up (dir 1) or down (-1): Up, Down. Whether it moved
    pub(crate) fn move_rest(&mut self, dir: i64) -> Result<bool, String> {
        let a = self.desk.act();
        let m = a.ed.mark.as_ref().filter(|m| a.shown && m.kind == "rest").and_then(|m| Held::of(a.lay, a.staves, m.i));
        let Some(m) = m else { return Ok(false) };
        let (Some(s), [key]) = (self.staff(m.rec.staff), &height_keys(&m.rec)[..]) else { return Ok(false) };
        let mut a = self.desk.act();
        let which = s.key("marks_dy");
        let was = track::mark_offsets(a.h, s.track, &which).into_iter().find(|e| e.0 == key.as_bytes()).map_or(0.0, |e| e.1.f());
        let to = was - dir.signum() as f64 * 0.5;
        let plan = writes::set_mark_offset(a.h, s.track, &which, key.as_bytes(), (to != 0.0).then_some(to));
        a.write_track(s.track, &plan);
        a.step("move rest", TRACKS);
        Ok(true)
    }

    /// a tempo mark's row's marking dragged across let go (m: as it was taken): where its start is now, it takes
    /// effect at the note, the rest or the barline nearest (beat_at), drawn where it was left. One undo step, with
    /// the drag's. Whether anything changed
    pub(crate) fn tempo_end(&mut self, m: &Held) -> Result<bool, String> {
        let Some(l) = self.desk.act().ed.lift.take() else { return Ok(false) };
        let (Ok((track, which)), Some(tick), true) = (l.at.clone(), m.rec.tick, l.changed && l.across.is_some()) else { return Ok(false) };
        let x = m.rec.x1 + 0.2 + l.v;
        let (to, anchor) = {
            let a = self.desk.act();
            let to = beat_at(a.lay, a.staves, x).map_or(tick, |t| t as f64);
            (to, x_at(&a.lay.timemap, to))
        };
        let what = match m.rec.kind { "text" => "tempo text", _ => m.rec.label.as_deref().unwrap_or("tempo mark") };
        let name = format!("move {what}");
        let s = self.staff(m.rec.staff);
        let moves = (to - tick).abs() >= 0.5 && match (m.rec.kind, m.rec.name.as_deref()) {
            ("text", _) => s.as_ref().is_some_and(|s| self.on_takes(s, &[tick, to])),
            (_, Some("metro")) => tick > 0.5,                    // (the first tempo is the score's from its start)
            (_, Some("atempo" | "rubato")) => true,
            (_, Some("rit" | "accel")) => m.rec.t2.is_some(),
            _ => false,                                          // (a recorded rubato: by the bars it was played on)
        };
        if !moves {
            self.desk.act().step(&name, TRACKS);
            return Ok(true)
        }
        self.guarded(|d| d.step(&name, |d| {
            // (where it was put by hand goes with it: across, from its new tick's place; up or down, as it was)
            let moved = MarkRec { tick: Some(to), ..m.rec.clone() };
            let mut a = d.desk.act();
            let dy = track::mark_offsets(a.h, track, &which).into_iter().find(|e| e.0 == mark_key(&m.rec).as_bytes()).map(|e| e.1.f());
            for (key, v) in [(x_key(&m.rec), None), (mark_key(&m.rec), None), (x_key(&moved), Some(x - anchor)), (mark_key(&moved), dy)] {
                let plan = writes::set_mark_offset(a.h, track, &which, key.as_bytes(), v);
                a.write_track(track, &plan);
            }
            match (m.rec.kind, s.as_ref()) {
                ("text", Some(s)) => d.move_mark(s, m, tick, to),
                _ => d.move_tempo(&m.rec, &name, to / TPQ as f64),
            }
        }))?;
        Ok(true)
    }

    /// what was dragged let go: its undo step, if it moved
    pub(crate) fn lift_end(&mut self) {
        let mut a = self.desk.act();
        let (Some(l), Some(held)) = (a.ed.lift.take(), &a.ed.held) else { return };
        if !l.changed { return }
        let what = match held.rec.kind { "beam" => "beam", "flag" => "stem", "rest" => "rest", _ if l.at.is_err() => "bar numbers", _ => "marking" };
        a.step(&format!("move {what}"), if l.turned { ITEMS | TRACKS } else { TRACKS });
    }

    /// A beam dragged past its notes: their stems turned, the beam kept where it's drawn. On one staff
    /// it goes whole, once it's past every one of its notes; across the staves each of its chords goes
    /// by itself. Whether they turned
    fn cross(&mut self, my: f64) -> Result<bool, String> {
        let a = self.desk.act();
        let dragged = a.shown && a.ed.press.as_ref().is_some_and(|p| p.kind == "mark" && p.moved && p.axis.as_deref() == Some("y"));
        let Some(beam) = a.ed.held.as_ref().filter(|m| dragged && m.rec.kind == "beam").map(|m| Which::of(&m.rec)) else { return Ok(false) };
        let Some(l) = a.ed.lift.as_mut().filter(|l| l.look) else { return Ok(false) };
        l.look = false;
        let (end, at) = (l.end, l.at.clone());
        let Ok((track, which)) = at else { return Ok(false) };
        let (ways, was, keys) = {
            let d = self.drawn();
            let Some(m) = beam.find(d.lay).map(|i| &d.lay.marks[i]) else { return Ok(false) };
            let notes = d.notes_of(m);
            let Some(&[x1, _, x2, _]) = m.anchors.as_deref() else { return Ok(false) };
            let (y1, y2) = (d.end_y(m, 0), d.end_y(m, 1));
            let (sy, fold) = (d.line(x1), d.fold(x1));
            // (each note: whether the beam is over or under it there, a quarter space past it at least)
            let sides: Vec<(usize, bool, bool)> = notes.iter().map(|&i| {
                let y = d.note_y(i, sy, fold.as_ref());
                let t = if x2 != x1 { ((d.middle(i).0 - x1) / (x2 - x1)).clamp(0.0, 1.0) } else { 0.0 };
                let by = y1 + (y2 - y1) * t;
                (i, by < y - 0.25, by > y + 0.25)
            }).collect();
            (turns(m.bm.is_some(), &sides, &|i| d.chord(i)), [y1, y2], height_keys(m))
        };
        let Some(ways) = ways else { return Ok(false) };
        let (takes, refs) = self.refs(&ways);
        self.staged(|d| d.turn(&takes, &refs))?;
        {
            let mut a = self.desk.act();
            for key in keys {
                let plan = writes::set_mark_offset(a.h, track, &which, key.as_bytes(), None);
                a.write_track(track, &plan);
            }
        }
        self.lay_out(&[track])?;
        if let Some(i) = beam.find(self.desk.act().lay) {
            self.put_ends(i, &was)?;
            self.lay_out(&[track])?;
        }
        // (the drag goes on from there)
        let a = self.desk.act();
        let i = a.ed.mark.as_ref().map(|m| m.i).or_else(|| Some(beam.find(a.lay)? + 1));
        if let Some(held) = i.and_then(|i| Held::of(a.lay, a.staves, i)) { a.ed.held = Some(held) }
        if let Some(l) = self.take_hold(end)? { self.desk.act().ed.lift = Some(Lift { y: my, changed: true, turned: true, look: false, ..l }) }
        Ok(true)
    }
}

/// which way the stems of a dragged beam's notes go (each: whether the beam is over it, under it;
/// chord: its tick and its stem now), each note's "u" or "d"; none: as they are
fn turns(across: bool, notes: &[(usize, bool, bool)], chord: &dyn Fn(usize) -> (i64, Option<&'static str>)) -> Option<Vec<(usize, &'static str)>> {
    if !across {
        let any = |way: &str| notes.iter().any(|n| chord(n.0).1 == Some(way));
        let way = if notes.iter().all(|n| n.1) && any("down") { "u" } else if notes.iter().all(|n| n.2) && any("up") { "d" } else { return None };
        return Some(notes.iter().map(|n| (n.0, way)).collect())
    }
    let mut chords: BTreeMap<i64, (bool, bool, &str, Vec<usize>)> = BTreeMap::new();
    for &(i, over, under) in notes {
        let (tick, stem) = chord(i);
        let c = chords.entry(tick).or_insert((true, true, if stem == Some("up") { "u" } else { "d" }, vec![]));
        (c.0, c.1) = (c.0 && over, c.1 && under);
        c.3.push(i);
    }
    let want = |c: &(bool, bool, &str, Vec<usize>)| if c.0 { "u" } else if c.1 { "d" } else if c.2 == "u" { "u" } else { "d" };
    if chords.values().all(|c| want(c) == c.2) { return None }
    Some(chords.values().flat_map(|c| c.3.iter().map(|&i| (i, want(c)))).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stems_turned_by_a_beam_past_its_notes() {
        let chord = |stems: [&'static str; 2]| move |i: usize| ((i / 2) as i64 * 480, Some(stems[i / 2]));
        let at = |over: [bool; 4], under: [bool; 4]| -> Vec<(usize, bool, bool)> { (0..4).map(|i| (i, over[i], under[i])).collect() };
        let (all, none) = ([true; 4], [false; 4]);
        // one staff's: once it's past every note
        assert_eq!(turns(false, &at(none, [true, true, true, false]), &chord(["up", "up"])), None);
        assert_eq!(turns(false, &at(none, all), &chord(["up", "up"])), Some(vec![(0, "d"), (1, "d"), (2, "d"), (3, "d")]));
        assert_eq!(turns(false, &at(none, all), &chord(["down", "down"])), None, "there already");
        assert_eq!(turns(false, &at(all, none), &chord(["up", "down"])), Some(vec![(0, "u"), (1, "u"), (2, "u"), (3, "u")]));
        // across the staves: a chord by itself, one it's among the notes of as it was
        let part = at([true, true, false, false], [false, false, true, false]);
        assert_eq!(turns(true, &part, &chord(["down", "up"])), Some(vec![(0, "u"), (1, "u"), (2, "u"), (3, "u")]));
        assert_eq!(turns(true, &part, &chord(["up", "down"])), None);
        assert_eq!(turns(true, &at([true, true, false, false], [false, false, true, true]), &chord(["up", "up"])), Some(vec![(0, "u"), (1, "u"), (2, "d"), (3, "d")]));
    }
}
