//! Note input (was Score Editor.lua's
//! start_input, input_letter, input_rest, PV.input_run and the caret's keys, its audition (AU.play,
//! AU.notes), and edit.lua's E.insert_note, E.insert_rest and E.insert_grace): where it starts, a
//! letter's note, a rest, a click's note, a grace note, the caret; a note entered, clicked or moved
//! heard; a chord played on a MIDI keyboard entered (live.rs's steps). Through desk.rs, on the score laid out now; actions.rs calls them by their names. Where
//! the notes go and how long they are: note_input.rs. The edits themselves are edits.rs's.

use score_host::{Clip, Track};
use serde_json::{json, Value};

use crate::actions::{need, text};
use crate::deletes::part_notes;
use crate::desk::Edits;
use crate::editor::Field;
use crate::edits::{self, cc, dynamics, Out, GRACE_QN};
use crate::model::value_of;
use crate::note_input;
use crate::codes;
use crate::selection::Row;
use crate::theory::TPQ;

/// the lanes a note heard is played with, beside its dynamic (its articulations, techniques, mute,
/// tremolo)
const HEARD: [i64; 8] = [codes::CC_LENGTH, 16, 18, codes::CC_LEGATO, 20, 24, 25, codes::CC_TREMOLO];
/// how loud a note entered is
const VELOCITY: i64 = 90;

fn qn(tick: i64) -> f64 { tick as f64 / TPQ as f64 }
fn flag(op: &Value, k: &str) -> bool { op.get(k).and_then(Value::as_bool).unwrap_or(false) }

impl Edits<'_> {
    /// Note input starts: from a selected bar's start (the passage let go), else after the last
    /// selected note (its pitch the one letters go near), else at the edit cursor on the grid (the
    /// staff it was on); rest: rests entered at the mouse (the palette's rest), else notes
    fn input_start(&mut self, op: &Value) -> Result<(), String> {
        let a = self.desk.act();
        let (caret, staff) = if let Some(r) = a.passage() {
            a.ed.clear_passage();
            (a.lay.mticks[r.m1 as usize].0, r.s1)
        } else {
            let takes = self.takes();
            if let Some(last) = self.selected(&takes).pop() {
                let head = self.heads(&takes, std::slice::from_ref(&last)).into_values().next().and_then(|v| v.first().copied());
                let a = self.desk.act();
                a.ed.change("last_pitch", Field::Num(last.pitch as f64))?;
                ((last.qe * TPQ as f64 + 0.5).floor() as i64, head.map_or(1, |i| a.lay.hits[i].staff))
            } else {
                let a = self.desk.act();
                let q = a.h.edit_cursor().and_then(|t| a.h.time_qn(t)).ok_or("note input: no cursor")?;
                (note_input::snapped(a.ed, q * TPQ as f64), (a.ed.caret_staff as usize).min(a.lay.staves.len()))
            }
        };
        let ed = self.desk.act().ed;
        ed.change("input", Field::Bool(true))?;
        ed.change("rest_next", Field::Bool(flag(op, "rest")))?;
        ed.change("caret", Field::Num(caret as f64))?;
        ed.change("caret_staff", Field::Num(staff as f64))
    }

    /// the caret put at a tick, to be kept in view
    fn caret_to(&mut self, tick: i64) -> Result<(), String> {
        self.desk.act().ed.change("caret", Field::Num(tick as f64))?;
        self.answer.insert("to".into(), json!(tick));
        Ok(())
    }

    /// a rest on a track from QN q1 to q2, over what its notes `keep` lets it take: of one voice's notes
    /// (voice2: voice 2's, else voice 1's; none: every voice's)
    pub(crate) fn clear(&mut self, track: Track, q1: f64, q2: f64, keep: &edits::Keep, voice2: Option<bool>) -> Result<(), String> {
        let takes = self.desk.act().h.track_clips(track);
        self.edit(&takes, &[], |h, env, _| edits::clear_voice_span(h, env, &takes, q1, q2, keep, voice2)).map(|_| ())
    }
    /// the take a note from QN q1 to q2 goes in on a track: an item of its made longer where it
    /// must be (what its end hid of its take gone: edits::uncover), or one made
    pub(crate) fn take_for(&mut self, track: Track, q1: f64, q2: f64) -> Result<Clip, String> {
        let h = self.desk.act().h;
        let (i, longer) = edits::take_make(h, track, q1, q2)?;
        let take = h.track_items(track).into_iter().find(|e| e.0 == i).map(|e| e.1).ok_or("edits: the item made not found")?;
        if let Some((from, to)) = longer {
            self.edit(&[take], &[], |h, env, _| edits::uncover(h, env, take, from, to, false).map(|_| Out::default()))?;
        }
        Ok(take)
    }

    /// Notes put in on staff si (1-based) at a tick, as one chord: with a grace note asked for ("/"), that, before
    /// the caret (which stays); else of the value being entered, heard, the caret after it. over:
    /// it takes the place of what's there (a letter's), but for voice 2's; else it joins the chord
    /// there (a click's). On a drum set in two voices the feet's drums go to the second.
    fn enter(&mut self, si: usize, tick: i64, pitches: &[i64], over: bool) -> Result<(), String> {
        let Some(&last) = pitches.last() else { return Ok(()) };
        let Some(s) = self.staff(Some(si)) else { return Ok(()) };
        let a = self.desk.act();
        if a.ed.grace_next {
            a.ed.change("grace_next", Field::Bool(false))?;
            let q = qn(tick);
            self.undo("grace note", |d| {
                let take = d.take_for(s.track, q - GRACE_QN, q)?;
                for &p in pitches { d.edit(&[take], &[], |h, env, _| edits::insert_grace(h, env, &[take], q, p, b"a"))?; }
                Ok(())
            })?;
            return self.desk.act().ed.change("last_pitch", Field::Num(last as f64));
        }
        let end = tick + note_input::entered_at(a.ed, tick);
        let v2 = a.ed.voice == Some(2.0);
        let second = a.staves[si - 1].measures.iter().flat_map(|m| &m.events).any(|e| e.chord && e.voice == Some(2));
        let map = note_input::drums(&a.lay.staves[si - 1]).filter(|_| second);
        let voices: Vec<bool> = pitches.iter().map(|&p| v2 || map.is_some_and(|m| m.at(p).foot)).collect();
        let keep = (over && voices.contains(&false)).then(|| part_notes(s.part, a.lay.staves[si - 1].shift));
        let (q1, q2) = (qn(tick), qn(end));
        let mut takes = self.takes();
        self.undo("insert note", |d| {
            if let Some(keep) = &keep { d.clear(s.track, q1, q2, keep, None)? }
            let take = d.take_for(s.track, q1, q2)?;
            takes.push(take);                                // (the one it goes in: last)
            for (&p, &v2) in pitches.iter().zip(&voices) { d.edit(&takes, &[], |h, env, _| edits::insert_note(h, env, &takes, q1, q2, p, VELOCITY, v2 as i64))?; }
            // (plain in the lanes of the voice each is in)
            for v2 in [false, true] {
                let new = voices.iter().filter(|&&v| v == v2).count();
                if new > 0 { d.edit(&[take], &[], |h, env, _| cc::plain_note(h, env, &[take], h.clip_ppq(take, q1).ok_or("edits: no time map")?, new, v2))?; }
            }
            Ok(())
        })?;
        let heard: Vec<i32> = pitches.iter().map(|&p| p as i32).collect();
        self.hear(s.track, &heard, q1, qn(end - tick), !voices.contains(&false))?;
        let ed = self.desk.act().ed;
        ed.change("last_pitch", Field::Num(last as f64))?;
        ed.change("caret_staff", Field::Num(si as f64))?;
        self.caret_to(end)
    }

    /// the caret, its staff (none: not entering notes)
    fn caret(&mut self) -> Result<(i64, usize), String> {
        let ed = self.desk.act().ed;
        Ok((ed.caret.ok_or("note input: no caret")? as i64, ed.caret_staff as usize))
    }
    /// a letter typed: its note at the caret, over what's there (start: note input starts first)
    fn letter(&mut self, op: &Value) -> Result<bool, String> {
        if !self.desk.act().shown { return Ok(false) }
        if flag(op, "start") { self.input_start(op)? }
        self.guarded(|d| {
            let (tick, si) = d.caret()?;
            let a = d.desk.act();
            let staff = si.checked_sub(1).and_then(|i| a.lay.staves.get(i));
            let letter = text(op, "letter").ok_or("note input: no letter")?;
            match staff.and_then(|s| note_input::letter_pitch(a.lay, s, letter, tick, a.ed.last_pitch as i64)) {
                Some(pitch) => d.enter(si, tick, &[pitch], true),
                None => Ok(()),
            }
        })?;
        Ok(true)
    }
    /// a chord played on a MIDI keyboard (pitches: as they sound, low to high): at the caret, over what's
    /// there; on a percussion staff of one line, its one note
    fn played(&mut self, op: &Value) -> Result<bool, String> {
        if !self.desk.act().shown { return Ok(false) }
        let pitches: Vec<i64> = op.get("pitches").and_then(Value::as_array).ok_or("note input: no pitches")?.iter().filter_map(Value::as_i64).collect();
        self.guarded(|d| {
            let (tick, si) = d.caret()?;
            let one = si.checked_sub(1).and_then(|i| d.desk.act().lay.staves.get(i)).and_then(note_input::one_note);
            match one { Some(p) => d.enter(si, tick, &[p], true), None => d.enter(si, tick, &pitches, true) }
        })?;
        Ok(true)
    }
    /// a click in note input: the note there (x, y: layout units, on the staff given); entering rests,
    /// a rest there, as the caret's
    pub(crate) fn click(&mut self, op: &Value) -> Result<bool, String> {
        if !self.desk.act().shown { return Ok(false) }
        self.guarded(|d| {
            let num = |k: &str| op.get(k).and_then(Value::as_f64).ok_or_else(|| format!("act: no {k}"));
            let (si, x, y) = (need(op, "staff")? as usize, num("x")?, num("y")?);
            let a = d.desk.act();
            let at = note_input::spot(a.ed, a.lay, si, x, y).ok_or("note input: no staff")?;
            if a.ed.rest_next { d.rest_at(si, at.tick) } else { d.enter(si, at.tick, &[at.pitch], false) }
        })?;
        Ok(true)
    }
    /// a rest of the value being entered at the caret, the caret after it
    fn rest(&mut self) -> Result<bool, String> {
        if !self.desk.act().shown { return Ok(false) }
        self.guarded(|d| { let (tick, si) = d.caret()?; d.rest_at(si, tick) })?;
        Ok(true)
    }
    /// a rest of the value being entered on staff si (1-based) at a tick, in the voice being entered (it clears
    /// that voice's notes there, the other's kept; on a grand staff's staff, only its own), the caret after it, on that staff. Of one value (no tuplet's) and in
    /// its bar, the rest's value is kept (as a rest given one by hand): written so, where there was rest
    /// already (an empty bar's one rest cut at it)
    fn rest_at(&mut self, si: usize, tick: i64) -> Result<(), String> {
        let a = self.desk.act();
        let len = note_input::entered_at(a.ed, tick);
        let end = tick + len;
        let voice = if a.ed.voice == Some(2.0) { 2 } else { 1 };
        let in_bar = a.lay.mticks.iter().any(|&(t, l)| t <= tick && end <= t + l);
        let kept = (a.ed.tuplet.is_none() && in_bar && value_of(len).is_some()).then_some(len);
        if let Some(s) = self.staff(Some(si)) {
            let keep = part_notes(s.part, self.desk.act().lay.staves[si - 1].shift);
            self.undo("rest", |d| {
                d.clear(s.track, qn(tick), qn(end), &keep, Some(voice == 2))?;
                if let Some(len) = kept { d.keep_rest_value(&s, tick, voice, len) }
                Ok(())
            })?;
            self.desk.act().ed.change("caret_staff", Field::Num(si as f64))?;
        }
        self.caret_to(end)
    }
    /// Pitches heard on a track's instrument (live.rs: nothing while REAPER plays), as from QN q for
    /// `len` quarter notes: with the articulations, technique, mute and dynamic in force there
    fn hear(&mut self, track: Track, pitches: &[i32], q: f64, len: f64, v2: bool) -> Result<(), String> {
        let h = self.desk.act().h;
        let (takes, dynamic) = (h.track_clips(track), Some(codes::CC_DYNAMICS));
        let mut states = Vec::new();
        self.edit(&takes, &[], |h, env, _| { states = dynamics::states_at(h, env, &takes, q, &HEARD, dynamic, v2)?; Ok(Out::default()) })?;
        let a = self.desk.act();
        a.live.play(a.h, track, pitches, q, len, &states);
        Ok(())
    }
    /// notes heard: those starting with the first of them, on its track, for its written value;
    /// chord: every note of its take starting there (an interval just added)
    fn hear_notes(&mut self, notes: &[(Clip, i64)], chord: bool) -> Result<(), String> {
        let Some(&(take, index)) = notes.first() else { return Ok(()) };
        let h = self.desk.act().h;
        let all = h.notes(take);
        let Some(first) = usize::try_from(index).ok().and_then(|i| all.get(i)).cloned() else { return Ok(()) };
        let there = |i: usize| if chord { !all[i].muted } else { notes.contains(&(take, i as i64)) };
        let pitches: Vec<i32> = (0..all.len()).filter(|&i| there(i) && (all[i].start - first.start).abs() < 0.5).map(|i| all[i].pitch).collect();
        let (Some(track), Some(q)) = (h.clip_track(take), h.clip_qn(take, first.start)) else { return Ok(()) };
        let end = self.desk.written_end(take, index)?;
        self.hear(track, &pitches, q, end - q, crate::layer::second(first.chan as i64))
    }
    /// the selected notes heard, as when clicked (chord: with every note of the first one's chord)
    pub(crate) fn hear_selected(&mut self, chord: bool) -> Result<(), String> {
        let takes = self.takes();
        let notes: Vec<Row> = self.selected(&takes);
        let notes: Vec<(Clip, i64)> = notes.iter().map(|n| (takes[n.t], n.index as i64)).collect();
        self.hear_notes(&notes, chord)
    }
    /// the note of a notehead (its place in the layout, 0-based) heard
    pub(crate) fn hear_at(&mut self, i: usize) -> Result<(), String> {
        let a = self.desk.act();
        let Some((name, index)) = crate::query::note_id(a.lay, a.staves, i).map(|id| (id.take.to_string(), id.index)) else { return Ok(()) };
        if let Some(take) = self.desk.take_named(&name) { self.hear_notes(&[(take, index)], false)? }
        Ok(())
    }

    /// an act of this file's by its name (None: not one of them): whether the score is to be read
    /// again
    pub(crate) fn input_act(&mut self, act: &str, op: &Value) -> Option<Result<bool, String>> {
        Some(match act {
            "input" => if self.desk.act().shown { self.input_start(op).map(|_| false) } else { Ok(false) },
            "letter" => self.letter(op),
            "played" => self.played(op),
            "rest" => self.rest(),
            "input_note" => self.click(op),
            "caret" => need(op, "dir").and_then(|dir| {
                let ed = self.desk.act().ed;
                let to = note_input::stepped(ed, ed.caret.ok_or("note input: no caret")?, dir);
                self.caret_to(to).map(|_| false)
            }),
            _ => return None,
        })
    }
}
