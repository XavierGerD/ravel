//! How long the selected notes are (was
//! Score Editor.lua's set_value and toggle_tie and its tuplet key, and edit.lua's E.set_duration,
//! E.set_piece_duration, E.tie, E.untie, E.make_tuplet): their value (a tied note's piece's, when one
//! is selected on its own) and its dots, tied to what follows or untied, made a tuplet. Through
//! desk.rs, on the score laid out now; actions.rs calls them by their names. The edits themselves
//! are edits.rs's.

use score_host::Clip;
use serde_json::Value;

use crate::actions::{int, need, text};
use crate::deletes::part_notes;
use crate::desk::Edits;
use crate::editor::Field;
use crate::edits;
use crate::note_input;
use crate::selection::Row;
use crate::theory::TPQ;

/// a notehead of a note: where it is (ticks), whether it's tied to the next
type Head = (i64, bool);

/// what Enter does with the selected notes
#[derive(Debug, PartialEq)]
enum Tie {
    /// tied to what follows; with nothing following, held for as long again as from this tick (none:
    /// for the note's own value)
    On(Option<i64>),
    /// untied: which of the notes, each at a tick
    Off(Vec<(usize, i64)>),
}

/// Enter on notes, by their noteheads in time order. A tied note has a notehead a piece: the one
/// clicked (its note among them, its tick) decides. On its last one the note is tied on, on an
/// earlier one it's untied there, with every note tied there; with none of these notes clicked (a
/// box, a bar), the notes showing a tie are untied at their first.
fn tie_of(notes: &[Vec<Head>], clicked: Option<(usize, i64)>) -> Tie {
    let mut off = Vec::new();
    if let Some((n, tick)) = clicked {
        let Some(k) = notes[n].iter().rposition(|h| h.0 == tick) else { return Tie::On(None) };
        let Some(next) = notes[n].get(k + 1) else { return Tie::On(Some(tick)) };
        for (i, heads) in notes.iter().enumerate() {
            off.extend(heads.iter().filter(|h| h.0 == tick && h.1).map(|_| (i, next.0)));
        }
    } else {
        for (i, heads) in notes.iter().enumerate() {
            if let [(_, true), next, ..] = heads[..] { off.push((i, next.0)) }
        }
    }
    if off.is_empty() { Tie::On(None) } else { Tie::Off(off) }
}

impl Edits<'_> {
    /// The selected notes given a value: the one being entered, a menu's (dur: it's entered then),
    /// or the first one's own with other dots (dots: "dot" the next of none, one and two,
    /// "single-dot", "double-dot"; a tied note's, the one entered; toggle: none if it has those already). A piece of a tied note selected on
    /// its own: that piece alone (its own value dotted), the others keeping theirs. In a tuplet, a value of the tuplet's (an 8th of a quintuplet made a
    /// 16th: a 16th of it), unless one is being entered.
    fn set_value(&mut self, op: &Value) -> Result<bool, String> {
        let a = self.desk.act();
        if !a.shown { return Ok(false) }
        let dots = match text(op, "dots") {
            None => None,
            Some("dot") => Some(None),
            Some("single-dot") => Some(Some(1.0)),
            Some("double-dot") => Some(Some(2.0)),
            Some(other) => return Err(format!("act: no dots {other:?}")),
        };
        let toggle = op["toggle"].as_bool().unwrap_or(false);
        if let Some(dur) = int(op, "dur") {
            a.ed.change("dur", Field::Num(dur as f64))?;
            a.ed.change("dots", Field::Num(0.0))?;
        }
        self.guarded(|d| {
            let takes = d.takes();
            let notes = d.selected(&takes);
            let piece = if notes.is_empty() { None } else { d.piece(&takes)? };
            let heads = d.heads(&takes, &notes[..notes.len().min(1)]).into_values().next().unwrap_or_default();
            let a = d.desk.act();
            let evs: Vec<_> = heads.iter().map(|&i| { let (si, r) = a.lay.hits[i].ev; a.staves[si].ev(r) }).collect();
            // (the note's own value: a piece's, when one is selected on its own)
            let first = match &piece {
                Some(p) => evs.iter().copied().find(|ev| ev.tick as f64 == p.from),
                None => evs.first().copied(),
            };
            if let Some(to) = dots {
                let next = |now: f64| match to {
                    None => (now + 1.0) % 3.0,
                    Some(n) if toggle && now == n => 0.0,
                    Some(n) => n,
                };
                let (dur, dots) = match first.filter(|_| heads.len() == 1 || piece.is_some()) {
                    Some(ev) => (ev.base as f64, next(ev.dots as f64)),
                    None => (a.ed.dur, next(a.ed.dots)),
                };
                a.ed.change("dur", Field::Num(dur))?;
                a.ed.change("dots", Field::Num(dots))?;
            }
            let mut ticks = note_input::entered(a.ed) as f64;
            if let Some(tp) = first.and_then(|ev| ev.tuplet).filter(|_| a.ed.tuplet.is_none()) { ticks = ticks * tp.normal as f64 / tp.num as f64 }
            if notes.is_empty() { return Ok(()) }
            let out = d.undo("note value", |d| match &piece {
                Some(p) => d.edit(&[p.take], &[], |h, env, v2| edits::piece_duration(h, env, &[p.take], p.index, &p.heads, p.from, p.to, ticks, v2)),
                None => d.edit(&takes, &[], |h, env, v2| edits::set_duration(h, env, &takes, ticks, v2)),
            })?;
            if out.cut > 0 {
                d.desk.act().say("The new value runs into the next item on the track: it's cut where that item starts (REAPER plays nothing past an item's end).")
            }
            Ok(())
        })?;
        Ok(true)
    }

    /// Enter: the selected notes tied to what follows, or untied (tie_of)
    fn toggle_tie(&mut self) -> Result<bool, String> {
        if !self.desk.act().shown { return Ok(false) }
        self.guarded(|d| {
            let takes = d.takes();
            let notes = d.selected(&takes);
            if notes.is_empty() { return Ok(()) }
            let clicked = d.clicked(&takes, &notes);
            let at = d.heads(&takes, &notes);
            let a = d.desk.act();
            let head = |i: &usize| {
                let (si, r) = a.lay.hits[*i].ev;
                (a.staves[si].ev(r).tick, crate::query::ties(a.lay, a.staves, *i))
            };
            let heads: Vec<Vec<Head>> = notes.iter().map(|n| at.get(&(n.t, n.index)).map_or(vec![], |v| v.iter().map(head).collect())).collect();
            match tie_of(&heads, clicked) {
                Tie::Off(at) => {
                    let mut own: Vec<Clip> = Vec::new();
                    let splits: Vec<(usize, usize, f64, Vec<f64>)> = at.iter().map(|&(i, tick)| {
                        let take = takes[notes[i].t];
                        let t = own.iter().position(|o| *o == take).unwrap_or_else(|| { own.push(take); own.len() - 1 });
                        let pieces = heads[i].iter().skip(1).map(|h| h.0 as f64 / TPQ as f64).collect();
                        (t, notes[i].index, tick as f64 / TPQ as f64, pieces)
                    }).collect();
                    d.undo("untie", |d| d.edit(&own, &[], |h, env, _| edits::untie(h, env, &own, &splits)))
                }
                Tie::On(from) => {
                    let hold = match from.zip(clicked) {
                        Some((from, (i, _))) => {
                            let end = d.desk.written_end(takes[notes[i].t], notes[i].index as i64)?;
                            Some((end * TPQ as f64 + 0.5).floor() - from as f64).filter(|&hold| hold > 0.0)
                        }
                        None => None,
                    };
                    d.undo("tie", |d| d.edit(&takes, &[], |h, env, _| edits::tie(h, env, &takes, takes.len(), hold)))
                }
            }.map(|_| ())
        })?;
        Ok(true)
    }
    /// which of these notes has the notehead last clicked, and its tick
    fn clicked(&mut self, takes: &[Clip], notes: &[Row]) -> Option<(usize, i64)> {
        let head = self.desk.act().ed.others.head.clone()?;
        let take = self.desk.take_named(&head.take)?;
        let n = notes.iter().position(|n| takes[n.t] == take && n.index as i64 == head.index)?;
        Some((n, head.tick))
    }

    /// The selected notes (in note input: the one just entered) made a tuplet of n; what it no longer
    /// takes is a rest, on the first one's staff only. What's entered next goes after it.
    fn make_tuplet(&mut self, n: i64) -> Result<bool, String> {
        if !self.desk.act().shown { return Ok(false) }
        self.guarded(|d| {
            let takes = d.takes();
            let notes = d.selected(&takes);
            if notes.is_empty() { return Ok(()) }
            let first = d.heads(&takes, &notes[..1]).into_values().next().and_then(|v| v.first().copied());
            let a = d.desk.act();
            let staff = first.and_then(|i| a.lay.staves.get(a.lay.hits[i].staff.checked_sub(1)?));
            let keep = staff.and_then(|s| part_notes(s.grand_part, s.shift));
            let out = d.undo("tuplet", |d| d.edit(&takes, &[], |h, env, _| edits::tuplet(h, env, &takes, takes.len(), n, &keep)))?;
            let ed = d.desk.act().ed;
            if let Some(end) = out.end.filter(|_| ed.input) { ed.change("caret", Field::Num(end))? }
            Ok(())
        })?;
        Ok(true)
    }

    /// an act of this file's by its name (None: not one of them): whether the score is to be read
    /// again
    pub(crate) fn value_act(&mut self, act: &str, op: &Value) -> Option<Result<bool, String>> {
        Some(match act {
            "value" => self.set_value(op),
            "tie" => self.toggle_tie(),
            "tuplet" => need(op, "n").and_then(|n| self.make_tuplet(n)),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enter_ties_or_unties() {
        // (a note in three pieces, one in two from the second's place, one alone)
        let a = vec![(0, true), (3840, true), (7680, false)];
        let b = vec![(3840, true), (7680, false)];
        let c = vec![(3840, false)];
        let notes = [a.clone(), b, c.clone()];
        assert_eq!(tie_of(&notes, Some((0, 0))), Tie::Off(vec![(0, 3840)]), "the first notehead: untied there");
        assert_eq!(tie_of(&notes, Some((0, 3840))), Tie::Off(vec![(0, 7680), (1, 7680)]), "the second: with every note tied there");
        assert_eq!(tie_of(&notes, Some((0, 7680))), Tie::On(Some(7680)), "the last: tied on, or held for that piece again");
        assert_eq!(tie_of(&notes, Some((2, 3840))), Tie::On(Some(3840)));
        assert_eq!(tie_of(&notes, None), Tie::Off(vec![(0, 3840), (1, 7680)]), "none clicked: those tied, at their first");
        assert_eq!(tie_of(&[c, vec![]], None), Tie::On(None));
        assert_eq!(tie_of(&[a], Some((0, 960))), Tie::On(None), "the notehead gone since: tied on");
    }
}
