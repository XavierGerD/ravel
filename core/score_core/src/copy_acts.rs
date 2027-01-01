//! Copy, cut, paste and repeat (was Score
//! Editor.lua's selection_clip, copy_selection, cut_selection, paste, paste_at and repeat_selection,
//! and edit.lua's E.copy and E.paste). A copy takes the selected bars (every note starting in them,
//! with the notation lanes: articulations, techniques, slurs, dynamics, pedal), else the selected
//! notes, from the first one's start to the last one's written end. A paste goes over what is at the
//! destination: the selected bar's start, else the rest selected, else the first selected note, else
//! note input's caret; the copied staves land on that staff and the ones below it. What a copy took is
//! the editor's (Editor's clip), free of tracks and time: the notes, lanes and custom markings
//! (edits.rs's copy and paste), the clef changes and 8va lines (passage.rs), and what was laid out by
//! hand (clipboard.rs).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use score_host::{Clip, Staged, Track};
use serde_json::{json, Value};

use crate::actions::need;
use crate::clipboard::{self, Data, ProjectData};
use crate::deletes::{part_notes, Piece};
use crate::desk::Edits;
use crate::editor::Field;
use crate::edits::{self, Copied, CopiedNote, Keep, Out};
use crate::input::READ_CCS;
use crate::passage::{self, Lines};
use crate::query;
use crate::theory::TPQ;

/// the grid of a repaired item's notes, in ticks (onto_grid)
const GRID: i64 = 8;

fn qn(tick: i64) -> f64 { tick as f64 / TPQ as f64 }
fn tick(q: f64) -> i64 { (q * TPQ as f64 + 0.5).floor() as i64 }

/// a copied staff: how many staves below the first, its notes, markings and lanes, its clef changes
/// and lines, what was laid out by hand on it
#[derive(Debug)]
struct Part { off: usize, copied: Copied, lines: Lines, layout: Data }
/// what a copy took: how long it is (QN), its staves, how many bars (bars copied: they're the
/// selection once pasted), the voice (notes all of one: pasted over that voice only), the bars' own
/// formatting
#[derive(Debug)]
pub struct Taken { len: f64, parts: Vec<Part>, bars: Option<i64>, voice: Option<i64>, layout: ProjectData }
/// ...and where from: its first staff (1-based), where it ends (QN), how many notes
struct From { first: usize, end: f64, count: usize }

/// the notes a paste takes out: those of the staff's part of a grand staff, of the copy's one voice
/// (none: every note)
fn replaced(part: Option<i64>, shift: i64, voice: Option<i64>) -> Keep {
    let own = part_notes(part, shift);
    let Some(v) = voice else { return own };
    Some((0..16 * 128).map(|k| if own.as_ref().is_none_or(|o| o[k] == b'1') && crate::layer::second(k as i64 / 128) == (v == 2) { b'1' } else { b'0' }).collect())
}

/// a tied note's piece copied on its own, as a note of its own (n: the note, len: the piece's QN, the copy's
/// span): the piece's written value; played from the note's own start in its first piece, to its own
/// end in its last; its staccato and ornament its first piece's (as the note's articulations, at its start)
fn as_piece(n: &mut CopiedNote, len: f64) {
    let (first, last) = (n.dq > -1e-9, n.dq + n.len < len + 1e-9);
    let start = if first { n.off } else { 0.0 };
    let stop = if first && n.staccato { start + n.played * len / n.len } else if last && !n.staccato { n.dq + n.off + n.played } else { len };
    *n = CopiedNote { dq: 0.0, len, off: start, played: stop - start, staccato: first && n.staccato,
                      ornament: if first { n.ornament.take() } else { None }, ..n.clone() };
}

pub(crate) fn many(n: impl TryInto<i64>, what: &str) -> String {
    let n = n.try_into().unwrap_or(0);
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

impl Edits<'_> {
    /// the staves' notes a copy takes, by staff (1-based), and the bars it takes or its notes' one voice;
    /// from and to (QN); a tied note's piece selected on its own: that piece alone. None: nothing selected
    #[allow(clippy::type_complexity)]
    fn to_take(&mut self) -> Result<Option<(BTreeMap<usize, Vec<(Clip, usize)>>, Option<i64>, Option<i64>, f64, f64, Option<Piece>)>, String> {
        // (each note's noteheads in the score, a tied note's in time order)
        let a = self.desk.act();
        if !a.shown { return Ok(None) }
        let mut drawn: Vec<(Rc<str>, i64, usize, usize)> = (0..a.lay.hits.len()).filter_map(|i| {
            let id = query::note_id(a.lay, a.staves, i)?;
            Some((id.take.clone(), id.index, i, a.lay.hits[i].staff))
        }).collect();
        drawn.sort_by_key(|d| { let (si, r) = a.lay.hits[d.2].ev; a.staves[si].ev(r).tick });
        let range = a.passage();
        let starts = range.map(|r| query::notes(a.lay, a.staves, &json!({ "ids": true, "starts": true, "s1": r.s1, "s2": r.s2, "t1": r.t1, "t2": r.t2 })));
        let mut names: HashMap<Rc<str>, Option<Clip>> = HashMap::new();
        let mut pieces: HashMap<(Clip, usize), Vec<(usize, usize)>> = HashMap::new();       // (a note: its noteheads, their staves)
        let mut note: HashMap<usize, (usize, (Clip, usize))> = HashMap::new();
        for (name, index, i, staff) in drawn {
            let take = *names.entry(name).or_insert_with_key(|n| self.desk.take_named(n));
            let (Some(take), Ok(index)) = (take, usize::try_from(index)) else { continue };
            pieces.entry((take, index)).or_default().push((i, staff));
            note.insert(i, (staff, (take, index)));
        }

        let mut by: BTreeMap<usize, Vec<(Clip, usize)>> = BTreeMap::new();
        let mut seen: HashSet<(Clip, usize)> = HashSet::new();
        let mut add = |by: &mut BTreeMap<usize, Vec<(Clip, usize)>>, staff: usize, n: (Clip, usize)| if seen.insert(n) { by.entry(staff).or_default().push(n) };
        let (bars, mut voice, mut q1, mut q2);
        let mut piece = None;
        if let (Some(r), Some(starts)) = (range, starts) {
            self.use_voice(1);
            (bars, voice, q1, q2) = (Some(r.m2 - r.m1 + 1), None, qn(r.t1), qn(r.t2));
            for i in r.s1..=r.s2 { by.insert(i, Vec::new()); }
            for i in starts { if let Some(&(staff, n)) = note.get(&i) { add(&mut by, staff, n) } }
        } else {
            let takes = self.takes();
            let rows = self.selected(&takes);
            let Some(first) = rows.first() else { return Ok(None) };
            piece = self.piece(&takes)?;
            let of = |chan: i64| if crate::layer::second(chan) { 2 } else { 1 };
            (bars, voice, q1, q2) = (None, Some(of(first.chan)), first.qs, first.qs);
            for n in &rows {
                if Some(of(n.chan)) != voice { voice = None }
                q2 = q2.max(self.desk.written_end(takes[n.t], n.index as i64)?);
                let n = (takes[n.t], n.index);
                if let Some(p) = pieces.get(&n) { add(&mut by, p[0].1, n) }
            }
            if let Some(p) = &piece { (q1, q2) = (p.from / TPQ as f64, p.to / TPQ as f64) }
        }
        // (their grace notes go with them; a piece's, its own)
        let a = self.desk.act();
        let mut graces = Vec::new();
        for (&staff, notes) in &by {
            for &(i, _) in notes.iter().filter_map(|n| pieces.get(n)).flatten() {
                let (si, r) = a.lay.hits[i].ev;
                let at = a.staves[si].ev(r).tick as f64;
                if piece.as_ref().is_some_and(|p| at < p.from || at >= p.to) { continue }
                for id in a.staves[si].ev(r).graces.iter().flatten().filter_map(|g| g.id.as_ref()) {
                    if let (Some(Some(take)), Ok(index)) = (names.get(&id.take), usize::try_from(id.index)) { graces.push((staff, (*take, index))) }
                }
            }
        }
        for (staff, n) in graces { add(&mut by, staff, n) }
        Ok((!by.is_empty()).then_some((by, bars, voice, q1, q2, piece)))
    }

    /// the selection, as a copy takes it, and where from (None: nothing selected)
    fn take_selection(&mut self) -> Result<Option<(Taken, From)>, String> {
        let Some((by, bars, voice, q1, q2, piece)) = self.to_take()? else { return Ok(None) };
        let (first, count) = (*by.keys().next().ok_or("copy: no staff")?, by.values().map(Vec::len).sum());
        let (t1, t2) = (tick(q1), tick(q2));
        let mut parts = Vec::new();
        for (si, notes) in by {
            let Some(s) = self.staff(Some(si)) else { continue };
            let mut copied = self.copied(s.track, &notes, q1, q2, voice)?;
            // (the piece's note first: its grace notes were taken after it)
            if let (Some(_), Some(n)) = (&piece, copied.notes.first_mut()) { as_piece(n, q2 - q1) }
            let a = self.desk.act();
            parts.push(Part { off: si - first, copied, lines: passage::copy(a.h, s.track, &a.lay.staves[si - 1], t1, t2),
                              layout: clipboard::copy(a.h, s.track, s.part.unwrap_or(0), t1, t2)? });
        }
        let a = self.desk.act();
        let starts: Vec<i64> = a.lay.mticks.iter().map(|m| m.0).collect();
        let layout = clipboard::project_copy(a.h, t1, t2, bars.is_some(), &starts)?;
        Ok(Some((Taken { len: q2 - q1, parts, bars, voice, layout }, From { first, end: q2, count })))
    }
    /// what a copy takes of a track from QN q1 to q2, these notes of it, this voice's lanes (none: both's)
    fn copied(&mut self, track: Track, notes: &[(Clip, usize)], q1: f64, q2: f64, voice: Option<i64>) -> Result<Copied, String> {
        let dynamics = Some(crate::codes::CC_DYNAMICS);
        let ccs: Vec<i64> = READ_CCS.iter().copied().chain(dynamics).collect();
        let voices: &[bool] = match voice { None => &[false, true], Some(2) => &[true], _ => &[false] };
        let mut out = Copied::default();
        self.desk.read_lanes(&mut |h, view| { out = edits::copy(h, view, track, notes, q1, q2, &ccs, dynamics, voices)?; Ok(()) })?;
        Ok(out)
    }

    /// Ctrl+C: whether anything was copied; it says what, or what to select
    fn copy(&mut self) -> Result<bool, String> {
        let Some((t, from)) = self.take_selection()? else {
            self.desk.act().say("Copy: select bars or notes first.");
            return Ok(false)
        };
        let what = match t.bars { Some(n) => many(n, "bar"), None => many(from.count, "note") };
        let staves = if t.parts.len() > 1 { format!(" on {} staves", t.parts.len()) } else { String::new() };
        let mut a = self.desk.act();
        a.ed.clip = Some(Rc::new(t));
        a.say(&format!("Copied {what}{staves}"));
        Ok(true)
    }

    /// Ctrl+V: the copy over the bar, rest or note selected (a rest clicked: from its beat, anywhere in
    /// a bar), else at the caret; it says what's missing
    fn paste(&mut self) -> Result<bool, String> {
        let mut a = self.desk.act();
        if !a.shown { return Ok(false) }
        let Some(clip) = a.ed.clip.clone() else { a.say("Paste: copy something first."); return Ok(false) };
        let rest = a.ed.mark.as_ref().filter(|m| m.kind == "rest").and_then(|m| Some((m.staff?, m.tick?)));
        let at = if let Some(r) = a.passage() {
            Some((r.s1, qn(r.t1), Some(r.m1)))
        } else if let Some((staff, at)) = rest {
            a.ed.select_mark(a.lay, None)?;                      // (the pasted notes are the selection)
            Some((staff, at / TPQ as f64, None))
        } else {
            let takes = self.takes();
            let first = self.selected(&takes).into_iter().next();
            let head = first.as_ref().and_then(|n| self.heads(&takes, std::slice::from_ref(n)).into_values().next()?.first().copied());
            let a = self.desk.act();
            match (first, head) {
                (Some(n), Some(i)) => Some((a.lay.hits[i].staff, n.qs, None)),
                _ => a.ed.caret.filter(|_| a.ed.input).map(|c| (a.ed.caret_staff as usize, c / TPQ as f64, None)),
            }
        };
        let Some((staff, q, bar)) = at else {
            self.desk.act().say("Paste: select the bar, note or rest to paste at.");
            return Ok(false)
        };
        self.paste_at(&clip, staff, q, bar)?;
        Ok(true)
    }

    /// R (as in Sibelius): the selection again right after itself, over what is there. Selected bars go
    /// into the next bars, which are then the selection (R again goes on); selected notes go where the
    /// last one ends, and are then the selection (in note input the caret follows). What was copied
    /// before stays to be pasted
    fn repeat(&mut self) -> Result<bool, String> {
        let Some((t, from)) = self.take_selection()? else {
            self.desk.act().say("Repeat: select bars or notes first.");
            return Ok(false)
        };
        let bar = self.desk.act().passage().map(|r| r.m2 + 1);
        self.paste_at(&t, from.first, from.end, bar)?;
        let ed = self.desk.act().ed;
        if ed.input { ed.change("caret", Field::Num(tick(from.end + t.len) as f64))? }
        Ok(true)
    }

    /// what was copied put on staff d0 (1-based) and those below it at QN q; bar: the bar q starts
    /// (bars pasted then are the selection, else their notes)
    fn paste_at(&mut self, t: &Taken, d0: usize, q: f64, bar: Option<i64>) -> Result<(), String> {
        let end = q + t.len;
        let to: Vec<_> = t.parts.iter().filter_map(|p| Some((p, d0 + p.off, self.staff(Some(d0 + p.off))?))).collect();
        self.guarded(|d| d.undo("paste", |d| {
            d.use_voice(t.voice.unwrap_or(1));               // (notes of one voice: that voice's lanes, and only its notes go)
            let takes = d.takes();
            d.unselect(&takes)?;
            for (p, si, s) in &to {
                let keep = replaced(s.part, d.desk.act().lay.staves[si - 1].shift, t.voice);
                d.put(s.track, &p.copied, q, end, &keep)?;
            }
            // (last, once the span has its items: one made or made longer for it keeps them, B51)
            let (t1, t2) = (tick(q), tick(end));
            for (p, _, s) in &to {
                let mut a = d.desk.act();
                let st = Staged::new(a.h);
                clipboard::paste(&st, s.track, s.part.unwrap_or(0), &p.layout, t1, t2)?;
                a.write_staged(st);
            }
            for (p, si, s) in &to {
                let mut a = d.desk.act();
                let st = Staged::new(a.h);
                passage::paste(&st, s.track, &a.lay.staves[si - 1], &p.lines, t1, t2);
                a.write_staged(st);
            }
            let mut a = d.desk.act();
            let starts: Vec<i64> = a.lay.mticks.iter().map(|m| m.0).collect();
            let st = Staged::new(a.h);
            clipboard::project_paste(&st, &t.layout, t1, t2, t.bars.is_some(), &starts)?;
            a.write_staged(st);
            Ok(())
        }))?;
        let a = self.desk.act();
        match (bar, t.bars) {
            (Some(bar), Some(n)) => {
                a.ed.set_passage(a.lay, (d0, bar), (to.last().map_or(d0, |x| x.1), bar + n - 1))?;
                a.ed.change("reselect", Field::Bool(true))?;
            }
            _ => a.ed.clear_passage(),
        }
        self.answer.insert("to".into(), json!((end * TPQ as f64).floor() as i64));
        Ok(())
    }
    /// the takes' notes unselected
    fn unselect(&mut self, takes: &[Clip]) -> Result<(), String> {
        self.edit(takes, &[], |_, env, _| { for &t in takes { env.select_all(t, false) } Ok(Out::default()) }).map(|_| ())
    }
    /// A copied staff put on a track from QN q1 to q2, in the undo step open: what was there (the notes
    /// `keep` keeps) goes, a note held into it cut, as by a rest; its notes come in selected, its lanes
    /// over the span's, after which the destination's own state is back
    fn put(&mut self, track: Track, copied: &Copied, q1: f64, q2: f64, keep: &Keep) -> Result<(), String> {
        let dynamics = Some(crate::codes::CC_DYNAMICS);
        self.clear(track, q1, q2, keep, None)?;
        let take = self.take_for(track, q1, q2)?;
        self.edit(&[take], &[], |h, env, _| edits::paste(h, env, take, q1, q2, copied, dynamics, keep)).map(|_| ())
    }

    /// tools/repair_tick_offsets.lua's: an item's notes (their places in its take) a tick before the
    /// grid put onto it, the item pasted over itself (what it keeps of them goes along, its lanes stay);
    /// those just before its start (2 ticks at most: silent, not in the score) deleted
    pub(crate) fn onto_grid(&mut self, op: &Value) -> Result<(), String> {
        let notes = op.get("notes").and_then(Value::as_array).into_iter().flatten().map(|v| v.as_u64().map(|i| i as usize))
            .collect::<Option<Vec<_>>>().ok_or("act: a note's place")?;
        let h = self.desk.act().h;
        let track = h.track_at(need(op, "track")? as i32).ok_or("act: no such track")?;
        let item = need(op, "item")? as i32;
        let take = h.track_items(track).into_iter().find(|e| e.0 == item).map(|e| e.1).ok_or("act: no such item")?;
        let (q1, q2) = h.clip_span(take).ok_or("act: no such item")?;
        if !notes.is_empty() {
            self.use_voice(1);
            let notes: Vec<_> = notes.into_iter().map(|i| (take, i)).collect();
            // (the item's own span, exactly: pasted over, it isn't made longer)
            let mut copied = self.copied(track, &notes, q1, q2, None)?;
            let onto = |dq: &mut f64| { let t = tick(q1 + *dq); if t.rem_euclid(GRID) == GRID - 1 { *dq = qn(t + 1) - q1 } };
            for n in &mut copied.notes { onto(&mut n.dq) }
            for m in &mut copied.marks { onto(&mut m.dq) }
            self.undo("paste", |d| { d.unselect(&[take])?; d.put(track, &copied, q1, q1 + (q2 - q1), &None) })?;
        }
        let h = self.desk.act().h;                             // (found now: the paste renumbered the notes)
        let hidden: Vec<(Clip, i64)> = h.notes(take).iter().enumerate()
            .filter(|(_, n)| h.clip_qn(take, n.start).is_some_and(|q| q < q1 - 1e-9 && q > q1 - 2.5 / TPQ as f64)).map(|(i, _)| (take, i as i64)).collect();
        if !hidden.is_empty() {
            self.desk.select(&[take], &hidden);
            self.undo("delete notes", |d| d.edit(&[take], &[], |h, env, _| edits::delete(h, env, &[take])))?;
        }
        self.desk.act().h.select_all(take, false);
        Ok(())
    }

    /// an act of this file's by its name (None: not one of them): whether the score is to be read
    /// again
    pub(crate) fn copy_act(&mut self, act: &str) -> Option<Result<bool, String>> {
        Some(match act {
            "copy" => self.copy().map(|_| false),
            "cut" => self.copy().and_then(|done| if done { self.cut_notes() } else { Ok(false) }),
            "paste" => self.paste(),
            "repeat" => self.repeat(),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_paste_takes_out() {
        let kept = |k: &Keep, pitch: usize, chan: usize| k.as_ref().is_none_or(|k| k[chan * 128 + pitch] == b'1');
        let any = replaced(None, 0, None);
        assert!(any.is_none());
        let upper = replaced(Some(1), 12, None);                    // (written an octave up: from B2 on, middle C)
        assert_eq!([(47, 0), (48, 0), (48, 1)].map(|(p, c)| kept(&upper, p, c)), [false, true, true]);
        let second = replaced(None, 0, Some(2));
        assert_eq!([(60, 0), (60, 1), (60, 2)].map(|(p, c)| kept(&second, p, c)), [false, true, false]);
        let lower_first = replaced(Some(2), 0, Some(1));
        assert_eq!([(59, 0), (59, 1), (60, 0), (59, 5)].map(|(p, c)| kept(&lower_first, p, c)), [true, false, false, true]);
    }

    #[test]
    fn counted() {
        assert_eq!((many(1usize, "note"), many(3i64, "bar")), ("1 note".into(), "3 bars".into()));
    }
}
