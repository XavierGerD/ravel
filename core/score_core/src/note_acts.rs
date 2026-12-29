//! How the selected notes are written
//! (was edit.lua's E.transpose, E.move_steps, E.set_accidental, E.respell, E.add_interval,
//! E.set_voice, E.cross, E.set_look but for the stems flipped, E.flip_articulations, and Score
//! Editor.lua's keys found for them): their pitch, accidental and spelling, an interval put on
//! them, their voice, their stems' direction and beams, the staff they're drawn on, the side their
//! articulations are on. Through desk.rs, on the score laid out now; actions.rs calls them by their
//! names. The edits themselves are edits.rs's.

use std::collections::HashMap;

use score_host::{Clip, Host};
use serde_json::Value;

use crate::actions::{need, text, int, Act};
use crate::desk::Edits;
use crate::edits::{self, Env, Out, PerNote};
use crate::layout::StaffInfo;
use crate::note_input;
use crate::selection::Row;
use crate::theory;

/// where the score shows a note: its first notehead's staff (1-based), tick, and how far it's
/// crossed to another staff
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Place { pub staff: usize, pub tick: i64, cross: i64 }

/// the staff of a staff's instrument its notes can cross to (1 the one below, -1 above, 0 none), as
/// the model allows (model.rs's cross_staves); si: 1-based
fn other_staff(staves: &[StaffInfo], si: usize) -> i64 {
    let at = |i: usize| i.checked_sub(1).and_then(|i| staves.get(i));
    let Some(me) = at(si) else { return 0 };
    let same = |o: Option<&StaffInfo>| o.is_some_and(|o| {
        (me.track.is_some() && o.track == me.track && me.grand_part.is_some() && o.grand_part.is_some())
            || (me.group.is_some() && o.group == me.group)
    });
    if same(at(si + 1)) { 1 } else if same(at(si - 1)) { -1 } else { 0 }
}

/// what an accidental's undo step is called
fn accidental_name(alter: i64) -> &'static str {
    match alter { 1 => "sharp", -1 => "flat", 0 => "natural", 2 => "double sharp", -2 => "double flat", _ => "accidental" }
}

impl Act<'_> {
    /// the key of a staff (1-based) at a tick at concert pitch, which the edits work at (a
    /// transposing instrument's in a transposed score is its written key)
    pub(crate) fn concert_key(&self, si: usize, tick: f64) -> i64 {
        let Some(s) = si.checked_sub(1).and_then(|i| self.lay.staves.get(i)) else { return 0 };
        let k = note_input::key_at(self.lay, s, tick);
        s.trans.as_ref().map_or(k, |t| theory::move_key(k, -t.fifths))
    }
}

impl Edits<'_> {
    /// where the score shows these notes, by their take and place in it (one it doesn't show:
    /// left out)
    pub(crate) fn places(&mut self, takes: &[Clip], notes: &[Row]) -> HashMap<(usize, usize), Place> {
        let heads = self.heads(takes, notes);
        let a = self.desk.act();
        heads.into_iter().map(|(k, v)| {                       // (a tied note's first piece)
            let hit = &a.lay.hits[v[0]];
            let ev = a.staves[hit.ev.0].ev(hit.ev.1);
            (k, Place { staff: hit.staff, tick: ev.tick, cross: ev.cross.unwrap_or(0) })
        }).collect()
    }
    /// each of these notes' key at concert pitch (one the score doesn't show: C major)
    pub(crate) fn keys(&mut self, takes: &[Clip], notes: &[Row]) -> PerNote {
        let at = self.places(takes, notes);
        let a = self.desk.act();
        notes.iter().map(|n| {
            let k = at.get(&(n.t, n.index)).map_or(0, |p| a.concert_key(p.staff, p.tick as f64));
            ((n.t, n.index), Some(k as f64))
        }).collect()
    }

    /// the drums these notes go to moved by staff positions, those of them on a drum set's staff
    pub(crate) fn drum_steps(&mut self, takes: &[Clip], notes: &[Row], steps: i64) -> PerNote {
        let at = self.places(takes, notes);
        let a = self.desk.act();
        notes.iter().filter_map(|n| {
            let m = note_input::drums(a.lay.staves.get(at.get(&(n.t, n.index))?.staff.checked_sub(1)?)?)?;
            Some(((n.t, n.index), Some(m.stepped(n.pitch as i64, steps) as f64)))
        }).collect()
    }
    /// a drum set's staff (1-based) in two voices, its feet's notes the second, or all in one
    fn drum_voices(&mut self, si: usize, two: bool) -> Result<bool, String> {
        if !self.desk.act().shown { return Ok(false) }
        self.guarded(|d| {
            let a = d.desk.act();
            let Some((s, map)) = si.checked_sub(1).and_then(|i| a.lay.staves.get(i)).and_then(|s| Some((s, note_input::drums(s)?))) else { return Ok(()) };
            let mut ids: Vec<(String, usize, i64)> = a.staves[si - 1].measures.iter().flat_map(|m| &m.events).flat_map(|e| &e.notes)
                .filter_map(|n| { let id = n.id.as_ref()?; Some((id.take.to_string(), usize::try_from(id.index).ok()?, 1 + i64::from(two && map.at(n.pitch - s.shift).foot))) }).collect();
            ids.sort();
            ids.dedup();                                       // (a tied note's pieces)
            let (mut takes, mut notes): (Vec<Clip>, Vec<(usize, usize, i64)>) = Default::default();
            for (name, index, v) in ids {
                let Some(t) = d.desk.take_named(&name) else { continue };
                let k = takes.iter().position(|x| *x == t).unwrap_or_else(|| { takes.push(t); takes.len() - 1 });
                notes.push((k, index, v));
            }
            if notes.is_empty() { return Ok(()) }
            d.undo(if two { "drums in two voices" } else { "drums in one voice" }, |d| d.edit(&takes, &[], |h, env, _| edits::into_voices(h, env, &takes, &notes))).map(|_| ())
        })?;
        Ok(true)
    }
    /// whether a selected note is a drum set's: it has no accidental, no spelling
    fn on_drums(&mut self) -> bool {
        let takes = self.takes();
        let notes = self.selected(&takes);
        !self.drum_steps(&takes, &notes, 0).is_empty()
    }

    /// an edit of the selected notes in a step of its own (none selected: nothing done); of: what it
    /// needs of them, worked out before it
    fn on_selected<P>(&mut self, name: &str, of: impl FnOnce(&mut Self, &[Clip], &[Row]) -> P,
                      f: impl Fn(&dyn Host, &mut dyn Env, &[Clip], &P) -> Result<Out, String>) -> Result<bool, String> {
        self.on_notes(|d, takes, notes| {
            let p = of(d, takes, notes);
            d.undo(name, |d| d.edit(takes, &[], |h, env, _| f(h, env, takes, &p))).map(|_| ())
        })
    }

    /// the staff and tick an accidental or a spelling goes by: those given (a note's menu: the note
    /// clicked), else the first selected note's; the key there, and what a transposing instrument
    /// shown at written pitch is written up by
    fn written_at(&mut self, op: &Value) -> (i64, Option<(i64, i64)>) {
        let at = match int(op, "staff").zip(int(op, "tick")) {
            Some((s, t)) => usize::try_from(s).ok().map(|s| (s, t)),
            None => {
                let takes = self.takes();
                let first: Vec<Row> = self.selected(&takes).into_iter().take(1).collect();
                self.places(&takes, &first).into_values().next().map(|p| (p.staff, p.tick))
            }
        };
        let Some((si, tick)) = at else { return (0, None) };
        let a = self.desk.act();
        let tr = si.checked_sub(1).and_then(|i| a.lay.staves.get(i)).and_then(|s| s.trans.as_ref()).map(|t| (t.semis, t.steps));
        (a.concert_key(si, tick as f64), tr)
    }

    /// the notes whose articulations change sides: the marking's selected (mark), else the selected
    /// notes; by their takes
    fn flip_articulations(&mut self, mark: bool) -> Result<bool, String> {
        if !self.desk.act().shown { return Ok(false) }
        self.guarded(|d| {
            let refs: Vec<(Clip, usize)> = if mark {
                let ids: Vec<(String, i64)> = {
                    let a = d.desk.act();
                    let ev = a.ed.mark.as_ref().and_then(|m| a.lay.marks.get(m.i.checked_sub(1)?)?.ev);
                    // (only those struck there: one held from a chord before is that chord's)
                    ev.map_or(vec![], |(si, r)| a.staves[si].ev(r).notes.iter().filter(|n| !n.tie_end).filter_map(|n| n.id.as_ref()).map(|id| (id.take.to_string(), id.index)).collect())
                };
                ids.into_iter().filter_map(|(n, i)| Some((d.desk.take_named(&n)?, usize::try_from(i).ok()?))).collect()
            } else {
                let takes = d.takes();
                d.selected(&takes).iter().map(|n| (takes[n.t], n.index)).collect()
            };
            if refs.is_empty() { return Ok(()) }
            let mut takes: Vec<Clip> = Vec::new();
            for (t, _) in &refs { if !takes.contains(t) { takes.push(*t) } }
            let refs: Vec<(usize, usize)> = refs.iter().filter_map(|(t, i)| Some((takes.iter().position(|o| o == t)?, *i))).collect();
            d.undo("flip articulations", |d| d.edit(&takes, &[], |h, env, _| edits::flip_articulations(h, env, &takes, &refs))).map(|_| ())
        })?;
        Ok(true)
    }

    /// an act of this file's by its name (None: not one of them): whether the score is to be read
    /// again
    pub(crate) fn note_act(&mut self, act: &str, op: &Value) -> Option<Result<bool, String>> {
        Some(self.of_notes(act, op).transpose()?)
    }
    fn of_notes(&mut self, act: &str, op: &Value) -> Result<Option<bool>, String> {
        let none = |_: &mut Self, _: &[Clip], _: &[Row]| ();
        Ok(Some(match act {
            // by semitones
            "transpose" => { let by = need(op, "by")?; self.on_selected("transpose", none, |h, env, t, _| edits::transpose(h, env, t, by))? }
            // by staff positions, onto the notes of each one's key
            "steps" => {
                let by = need(op, "by")?;
                self.on_selected("move notes", |d, t, n| (d.keys(t, n), d.drum_steps(t, n, by)), |h, env, t, (keys, to)| edits::move_steps(h, env, t, by, None, keys, to))?
            }
            // a note put above (dir 1) or below (-1) each chord, n: 2 a second... 8 an octave
            "interval" => {
                let (n, dir) = (need(op, "n")?, need(op, "dir")?);
                if n < 2 { return Ok(Some(false)) }        // (the key 1: no interval)
                self.on_selected(if dir > 0 { "add interval above" } else { "add interval below" }, |d, t, l| (d.keys(t, l), d.drum_steps(t, l, (n - 1) * dir)),
                                 |h, env, t, (keys, to)| edits::add_interval(h, env, t, n, dir, None, keys, to))?
            }
            // the selected notes made another drum (pitch: the MIDI note that plays it)
            "drum_sound" => {
                let to = need(op, "pitch")?;
                self.on_selected("change drum", |_, _, l: &[Row]| l.iter().map(|n| ((n.t, n.index), Some(to as f64))).collect::<PerNote>(),
                                 |h, env, t, to| edits::to_pitches(h, env, t, to))?
            }
            "drum_map" => {
                let s = self.staff(Some(need(op, "staff")? as usize)).ok_or("act: no such staff")?;
                self.keep(&[s.track], "drum_map", text(op, "map").ok_or("act: no map")?.as_bytes());
                true
            }
            // the selected drums ghost notes, in brackets, or not any more
            "ghost" => if self.on_drums() { self.on_selected("ghost notes", none, |h, env, t, _| edits::ghost(h, env, t))? } else { false },
            "drum_voices" => self.drum_voices(need(op, "staff")? as usize, op.get("two").and_then(Value::as_bool) == Some(true))?,
            "accidental" | "respell" if self.desk.act().shown && self.on_drums() => false,
            "accidental" => {
                let alter = need(op, "alter")?;
                let (fifths, tr) = self.written_at(op);
                self.on_selected(accidental_name(alter), none, |h, env, t, _| edits::set_accidental(h, env, t, alter, fifths, tr))?
            }
            "respell" => {
                let (fifths, _) = self.written_at(op);
                self.on_selected("respell", none, |h, env, t, _| edits::respell(h, env, t, fifths))?
            }
            "voice" => { let v = need(op, "v")?; self.on_selected(&format!("voice {v}"), none, |h, env, t, _| edits::set_voice(h, env, t, v))? }
            // a staff down (dir 1) or up (-1) from where they're drawn; no dir: to the other staff of
            // their instrument, or back
            "cross" => match int(op, "dir") {
                Some(dir) => self.on_selected(if dir > 0 { "cross to the staff below" } else { "cross to the staff above" }, none,
                                              |h, env, t, _| edits::cross(h, env, t, Some(dir), &PerNote::new()))?,
                None => self.on_selected("cross to the other staff", Self::crossings, |h, env, t, dirs| edits::cross(h, env, t, None, dirs))?,
            },
            // the stems' direction ("u", "d"), the beams ("b", "j", "n", "together", "rests"); no
            // value: as the score puts them
            // (the selected notes under one beam: by the beams the score has, across barlines too)
            "look" if text(op, "kind") == Some("beam") && text(op, "value") == Some("together") => self.beam_together()?,
            "look" => {
                let kind = text(op, "kind").filter(|k| matches!(*k, "stem" | "beam")).ok_or("act: a look is the stems' or the beams'")?;
                let value = text(op, "value").map(str::as_bytes);
                self.on_selected(if kind == "stem" { "stem direction" } else { "beaming" }, none,
                                 |h, env, t, _| edits::set_look(h, env, t, kind.as_bytes(), value, &[]))?
            }
            "flip_articulations" => self.flip_articulations(op.get("mark").and_then(Value::as_bool) == Some(true))?,
            _ => return Ok(None),
        }))
    }
    /// where each of these notes crosses to: its instrument's other staff, or its own again
    fn crossings(&mut self, takes: &[Clip], notes: &[Row]) -> PerNote {
        let at = self.places(takes, notes);
        let a = self.desk.act();
        notes.iter().map(|n| {
            let to = at.get(&(n.t, n.index)).filter(|p| p.cross == 0).map_or(0, |p| other_staff(&a.lay.staves, p.staff));
            ((n.t, n.index), Some(to as f64))
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Editor;
    use crate::layout::Layout;
    use crate::live::Live;
    use crate::theory::Trans;
    use crate::undo::Undo;

    #[test]
    fn the_other_staff_of_an_instrument() {
        let s = |track: &str, part: Option<i64>, group: Option<&str>| StaffInfo { track: Some(track.into()), grand_part: part, group: group.map(str::to_string), ..Default::default() };
        // (a flute; a piano, one track; a harp, two tracks of a folder; a celesta in its own)
        let l = [s("f", None, None), s("p", Some(1), None), s("p", Some(2), None), s("h1", None, Some("folder:h")), s("h2", None, Some("folder:h")), s("c", None, None)];
        assert_eq!((0..=7).map(|i| other_staff(&l, i)).collect::<Vec<_>>(), [0, 0, 1, -1, 1, -1, 0, 0]);
    }

    #[test]
    fn a_staffs_key_at_concert_pitch() {
        struct Nothing;
        impl Host for Nothing {
            fn clip_get(&self, _: Clip, _: &str) -> Option<String> { None }
            fn clip_set(&self, _: Clip, _: &str, _: &str) -> bool { false }
            fn midi_hash(&self, _: Clip) -> Option<String> { None }
            fn ccs(&self, _: Clip) -> Vec<score_host::Cc> { Vec::new() }
            fn cc_insert(&self, _: Clip, _: &score_host::Cc) -> bool { false }
            fn cc_delete(&self, _: Clip, _: i32) -> bool { false }
            fn cc_set_shape(&self, _: Clip, _: i32, _: i32, _: f64) -> bool { false }
            fn cc_sort(&self, _: Clip) {}
        }
        // (bars 1 and 2 in one key, 3 in another; a clarinet in B flat written two fifths up)
        let staff = |trans| StaffInfo { key: 2, keys: vec![2, 2, 6], trans, ..Default::default() };
        let lay = Layout { staves: vec![staff(None), staff(Some(Trans { semis: 2, fifths: 2, steps: 1 }))], mticks: (0..3).map(|m| (m * 3840, 3840)).collect(), ..Default::default() };
        let (mut undo, mut live, mut ed) = (Undo::default(), Live::default(), Editor::default());
        let a = Act { h: &Nothing, undo: &mut undo, live: &mut live, ed: &mut ed, lay: &lay, staves: &[], pages: None, ids: &[], shown: true };
        assert_eq!([(1, 0.0), (1, 7679.0), (1, 7680.0), (2, 0.0), (2, 9000.0), (3, 0.0), (0, 0.0)].map(|(s, t)| a.concert_key(s, t)), [2, 2, 6, 0, 4, 0, 0]);
    }
}
