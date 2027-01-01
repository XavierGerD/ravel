//! What's deleted (was Score Editor.lua's
//! delete_notes, PV.clear_passage_clefs, delete_mark, PV.delete_marks, PV.delete_signature,
//! and edit.lua's E.delete_piece, E.close_gap, E.remove_mark,
//! E.remove_ornament_at, E.remove_tempo_mark): the notes selected (or a tied note's piece selected
//! on its own; with bars selected, their clef changes too), a marking, a box's markings (or
//! Filter by's). Through desk.rs, on the score laid out now; actions.rs
//! calls them by their names.

use serde_json::json;

use crate::desk::{Edits, StaffAt, SLUR_OVERLAP};
use crate::editor::Field;
use crate::edits::{self, dynamics, retime, Keep};
use crate::edits::tempo;
use crate::layout::{free_x, mark_key, rest_key, x_key, MarkRec};
use crate::press_view::Held;
use crate::theory::TPQ;
use crate::track;
use crate::undo::TRACKS;
use crate::writes;

/// a piece of a tied note selected on its own (a notehead of it clicked): its note (the take, its
/// place), the note's first piece's tick, where the piece starts and ends, where each of the note's
/// pieces starts (as drawn: what the other pieces keep)
pub(crate) struct Piece { pub take: score_host::Clip, pub index: usize, pub first: f64, pub from: f64, pub to: f64, pub heads: Vec<f64> }

/// what a tempo marking's removal is called
fn tempo_label(kind: &str) -> &str {
    match kind { "rit" => "rit.", "accel" => "accel.", "atempo" => "a tempo", "metro" => "tempo change", "recorded" => "recorded rubato", k => k }
}

/// the notes of a grand staff's part as the score shares them (the upper staff's: written from
/// middle C up); none: a staff of its own, every note
pub(crate) fn part_notes(part: Option<i64>, shift: i64) -> Keep {
    let upper = part? == 1;
    Some((0..16 * 128).map(|k| if (k % 128 + shift >= 60) == upper { b'1' } else { b'0' }).collect())
}

/// a beam's ends, a stem or a marking as its height moved by hand is kept
pub(crate) fn height_keys(m: &MarkRec) -> Vec<String> {
    let at = |kind: &str| format!("{kind}:{}:{}", (m.tick.unwrap_or(0.0) + 0.5).floor() as i64, m.name.as_deref().unwrap_or("1"));
    match m.kind {
        "beam" => vec![format!("{}.1", at("beam")), format!("{}.2", at("beam"))],
        "flag" => vec![at("stem")],
        "rest" => vec![rest_key((m.tick.unwrap_or(0.0) + 0.5).floor() as i64, m.voice.unwrap_or(1))],
        _ => vec![mark_key(m)],
    }
}

impl Edits<'_> {
    /// Delete on notes: a tied note's piece selected on its own (a rest in its place), else the
    /// selected notes, with the clef changes of the bars selected
    pub(crate) fn delete_notes(&mut self) -> Result<bool, String> {
        self.guarded(|d| {
            let takes = d.takes();
            let piece = d.piece(&takes)?;
            d.desk.act().ed.change("piece_tick", Field::Nil)?;
            match piece {
                Some(p) => d.undo("delete notes", |d| d.edit(&[p.take], &[], |h, env, v2| {
                    edits::delete_piece(h, env, &[p.take], p.index, &p.heads, p.from, p.to, v2)
                })).map(|_| ()),
                None => d.delete_selected(true),
            }
        })?;
        Ok(true)
    }
    /// the selected notes alone (cut: they're on the clipboard)
    pub(crate) fn cut_notes(&mut self) -> Result<bool, String> { self.guarded(|d| d.delete_selected(false)).map(|_| true) }

    fn delete_selected(&mut self, clefs: bool) -> Result<(), String> {
        let takes = self.takes();
        let bars = clefs && self.desk.act().ed.passage.is_some();
        if self.selected(&takes).is_empty() && !bars { return Ok(()) }
        self.undo("delete notes", |d| {
            d.edit(&takes, &[], |h, env, _| edits::delete(h, env, &takes))?;
            if bars { d.clear_clefs() }
            Ok(())
        })
    }
    /// the clef changes kept in the bars selected, on their staves
    fn clear_clefs(&mut self) {
        let Some(r) = self.desk.act().passage() else { return };
        for si in r.s1..=r.s2 {
            let Some(s) = self.staff(Some(si)) else { continue };
            for (at, _) in track::clef_changes(self.desk.act().h, s.track, &s.key("clefs")) {
                if at >= r.t1 && at < r.t2 { self.put_clef(&s, at, None) }
            }
        }
    }

    /// the piece of a tied note selected on its own, while its note is the only one selected
    pub(crate) fn piece(&mut self, takes: &[score_host::Clip]) -> Result<Option<Piece>, String> {
        let a = self.desk.act();
        let Some(at) = a.ed.piece_tick.filter(|_| a.shown) else { return Ok(None) };
        let rows = self.selected(takes);
        let [n] = &rows[..] else { return Ok(None) };
        let (take, index) = (takes[n.t], n.index);
        let heads = self.heads(takes, &rows).into_values().next().unwrap_or_default();
        let a = self.desk.act();
        let ticks: Vec<f64> = heads.iter().map(|&i| { let (si, r) = a.lay.hits[i].ev; a.staves[si].ev(r).tick as f64 }).collect();
        if ticks.len() < 2 { return Ok(None) }
        let end = (self.desk.written_end(take, index as i64)? * TPQ as f64 + 0.5).floor();
        Ok(ticks.iter().enumerate().map(|(k, &from)| (from, ticks.get(k + 1).copied().unwrap_or(end)))
            .find(|&(from, to)| from <= at && at < to).map(|(from, to)| Piece { take, index, first: ticks[0], from, to, heads: ticks.clone() }))
    }

    /// The marking selected deleted: a change made there taken away (what was in force before it
    /// goes on), a signature, a tempo marking; a beam or a stem moved by hand, the bar numbers and the
    /// first tempo back where the score puts them (those stay selected, not the tempo); a rest: the
    /// notes after it in its bar move back (a rest of voice 2: voice 2 out of its bar)
    pub(crate) fn delete_selected_mark(&mut self) -> Result<bool, String> {
        let a = self.desk.act();
        let m = a.ed.mark.as_ref().filter(|_| a.shown).and_then(|m| Held::of(a.lay, a.staves, m.i));
        let Some(m) = m else { return Ok(false) };
        let edited = self.delete_mark(&m)?;
        let gone = match m.rec.kind { "beam" | "flag" | "barnum" => false, "tempo" | "keysig" => true, _ => edited };
        if gone { let a = self.desk.act(); a.ed.select_mark(a.lay, None)? }
        Ok(edited)
    }

    /// a box's markings (or a filter's) deleted, one undo step (the last first: the earlier ones' places stay)
    pub(crate) fn delete_marks(&mut self) -> Result<bool, String> {
        let a = self.desk.act();
        let is: Vec<usize> = a.ed.others.marks.iter().rev().map(|m| m.i).collect();
        if is.is_empty() || !a.shown { return Ok(false) }
        a.ed.select_marks(a.lay, &[])?;
        let name = format!("delete {} markings", is.len());
        self.delete_each(&name, &is)
    }

    /// the layout's markings at these places (1-based) deleted in one undo step, none selected after
    fn delete_each(&mut self, name: &str, is: &[usize]) -> Result<bool, String> {
        let a = self.desk.act();
        let list: Vec<Held> = is.iter().filter_map(|&i| Held::of(a.lay, a.staves, i)).collect();
        self.step(name, |d| list.iter().try_for_each(|m| d.delete_mark(m).map(|_| ())))?;
        let a = self.desk.act();
        a.ed.select_mark(a.lay, None)?;
        Ok(true)
    }

    /// a marking of the score deleted: whether anything was done
    fn delete_mark(&mut self, m: &Held) -> Result<bool, String> {
        let r = &m.rec;
        match r.kind {
            "keysig" | "timesig" => return self.delete_signature(r),
            "barnum" => return self.desk.act().run(&json!({ "act": "numbers_height" })),
            "tempo" => return self.delete_tempo(r),
            "repeat" => return Ok(self.delete_sign(r)),
            "tie" => return Ok(false),     // (untied from its notes: Enter)
            _ => {}
        }
        let (Some(s), Some(tick)) = (self.staff(r.staff), r.tick) else { return Ok(false) };
        match r.kind {
            "clef" => self.step("remove clef change", |d| { d.put_clef(&s, tick as i64, None); Ok(()) })?,
            "beam" | "flag" => self.as_placed(&s, r, if r.kind == "beam" { "beam" } else { "stem" }),
            "orn" => self.guarded(|d| {
                let takes = d.desk.act().h.track_clips(s.track);
                d.undo("remove ornament", |d| d.edit(&takes, &[], |h, env, _| retime::remove_ornament_at(h, env, &takes, tick))).map(|_| ())
            })?,
            "rest" if m.voice == 2 => self.guarded(|d| d.delete_voice2(&s, r, tick))?,
            "rest" => self.guarded(|d| d.close_gap(&s, r, tick))?,
            _ => self.guarded(|d| { d.use_voice(m.voice); d.remove_mark(&s, m) })?,
        }
        Ok(true)
    }

    /// what was moved up or down by hand, back where the score puts it
    fn as_placed(&mut self, s: &StaffAt, m: &MarkRec, what: &str) {
        let mut a = self.desk.act();
        for k in height_keys(m).into_iter().chain(free_x(m).then(|| x_key(m))) {
            let plan = writes::set_mark_offset(a.h, s.track, &s.key("marks_dy"), k.as_bytes(), None);
            a.write_track(s.track, &plan);
        }
        a.step(&format!("{what} as placed"), TRACKS)
    }

    /// A rest deleted (as Dorico's insert mode does): the notes after it in its bar, on its staff,
    /// move back by its length, the bar ending with that much rest instead. One staff of a grand
    /// staff moves its notes alone (the two share their CC lanes, which stay)
    fn close_gap(&mut self, s: &StaffAt, m: &MarkRec, t1: f64) -> Result<(), String> {
        let (Some(t2), Some(end)) = (m.t2, m.bar_end.map(|t| t as f64)) else { return Err("no end of the rest or its bar".into()) };
        if t2 <= t1 || t2 >= end { return Ok(()) }
        let shift = { let a = self.desk.act(); m.staff.and_then(|i| a.lay.staves.get(i - 1)).map_or(0, |s| s.shift) };
        let keep = part_notes(s.part, shift);
        let takes = self.desk.act().h.track_clips(s.track);
        self.undo("delete rest", |d| {
            d.edit(&takes, &[], |h, env, _| edits::close_gap(h, env, &takes, t1, t2, end, &keep))?;
            // (where it was moved up or down to goes with it; its value given by hand too, and those after it in
            // the bar go back with their notes)
            let mut a = d.desk.act();
            let key = s.key("marks_dy");
            for k in height_keys(m) {
                let plan = writes::set_mark_offset(a.h, s.track, &key, k.as_bytes(), None);
                a.write_track(s.track, &plan);
            }
            let by = (t2 - t1).round() as i64;
            let (t1, end) = (t1.round() as i64, end.round() as i64);
            let valued: Vec<(Vec<u8>, i64, i64, f64)> = crate::track::mark_offsets(a.h, s.track, &key).into_iter()
                .filter_map(|(k, v)| { let (t, voice) = crate::model::rest_value_of(std::str::from_utf8(&k).ok()?)?; Some((k, t, voice, v.f())) })
                .filter(|e| e.1 >= t1 && e.1 < end).collect();
            for (k, ..) in &valued {
                let plan = writes::set_mark_offset(a.h, s.track, &key, k, None);
                a.write_track(s.track, &plan);
            }
            for (_, t, voice, len) in valued.into_iter().filter(|e| e.1 >= t1 + by) {
                let plan = writes::set_mark_offset(a.h, s.track, &key, crate::model::rest_value_key(t - by, voice).as_bytes(), Some(len));
                a.write_track(s.track, &plan);
            }
            Ok(())
        }).map(|_| ())
    }

    /// A rest of voice 2 deleted: voice 2 out of its bar, on its staff (its notes starting there gone, one tied on
    /// into the next bar whole; one sounding into the bar cut where the bar starts; its rests with them), voice 1 as it was. What was kept of its rests by hand in
    /// the bar (moved up or down, given a value) goes too. One staff of a grand staff: its own notes alone
    fn delete_voice2(&mut self, s: &StaffAt, m: &MarkRec, tick: f64) -> Result<(), String> {
        let Some(end) = m.bar_end else { return Err("no end of the rest's bar".into()) };
        let q = tick / TPQ as f64;
        let start = self.desk.act().h.qn_measure(q + 1e-6).map_or(q, |b| b.1);
        let (q1, q2) = (start, end as f64 / TPQ as f64);
        let shift = { let a = self.desk.act(); m.staff.and_then(|i| a.lay.staves.get(i - 1)).map_or(0, |s| s.shift) };
        let keep = part_notes(s.part, shift);
        let takes = self.desk.act().h.track_clips(s.track);
        self.undo("delete voice 2", |d| {
            d.edit(&takes, &[], |h, env, _| edits::clear_voice_span(h, env, &takes, q1, q2, &keep, Some(true)))?;
            let mut a = d.desk.act();
            let key = s.key("marks_dy");
            let (t1, t2) = ((q1 * TPQ as f64).round() as i64, end);
            let voice2_rest = |k: &str| {
                let (t, v) = crate::model::rest_value_of(k).or_else(|| {
                    let mut f = k.strip_prefix("rest:")?.split(':');
                    Some((f.next()?.parse().ok()?, f.next()?.parse().ok()?))
                })?;
                (v == 2 && t >= t1 && t < t2).then_some(())
            };
            let gone: Vec<Vec<u8>> = crate::track::mark_offsets(a.h, s.track, &key).into_iter().map(|(k, _)| k)
                .filter(|k| std::str::from_utf8(k).ok().and_then(voice2_rest).is_some()).collect();
            for k in &gone {
                let plan = writes::set_mark_offset(a.h, s.track, &key, k, None);
                a.write_track(s.track, &plan);
            }
            Ok(())
        }).map(|_| ())
    }

    /// A marking taken away (dynamics.rs's remove_mark): a change made there deleted, so that the
    /// setting before it goes on; an articulation from the notes struck there only; a text's own
    /// markings. Nothing where no take is under it
    pub(crate) fn remove_mark(&mut self, s: &StaffAt, m: &Held) -> Result<(), String> {
        if !m.rec.tick.is_some_and(|t| self.on_takes(s, &[t])) { return Ok(()) }
        let e = self.mark_edit(s, m, None);
        let meant = self.meant_lengths(&e.takes);
        let name = format!("remove {}", m.rec.label.as_deref().unwrap_or(m.rec.kind));
        self.undo(&name, |d| d.edit(&e.takes, &e.tracks, |h, env, v2| {
            dynamics::remove_mark(h, env, &e.ctx, &e.takes, &e.tracks, &e.mark, &meant, SLUR_OVERLAP, v2)
        })).map(|_| ())
    }

    /// a key or time signature deleted: the one before it goes on (a time signature in the first
    /// bar: 4/4). Every staff's, as they are the score's
    fn delete_signature(&mut self, m: &MarkRec) -> Result<bool, String> {
        let Some(bar) = m.bar else { return Ok(false) };
        if m.kind == "keysig" {
            return if bar < 1 { Ok(false) } else { self.key("delete key signature", bar, None) }
        }
        let bar = bar as i32;
        let (num, den) = if bar > 0 { self.desk.act().h.measure(bar - 1).map(|m| (m.2, m.3)).ok_or("no bar before it")? } else { (4, 4) };
        // (C or ¢ before it goes on too)
        let sym = if bar > 0 { crate::time_symbols::at(self.desk.act().h, bar as i64 - 1) } else { None };
        self.time_signature(bar, num, den, sym)
    }

    /// a tempo marking out of the tempo map; the first one, which stays: back where the score puts it
    fn delete_tempo(&mut self, m: &MarkRec) -> Result<bool, String> {
        let (qn, name) = (|t: f64| t / TPQ as f64, m.name.as_deref().unwrap_or(""));
        let q1 = m.q1.unwrap_or(qn(m.tick.unwrap_or(0.0)));
        if name == "metro" && q1.abs() < 1e-9 {
            let Some(s) = self.staff(m.staff) else { return Ok(false) };
            self.as_placed(&s, m, "tempo");
            return Ok(true)
        }
        let q2 = m.q2.or(m.t2.map(qn));
        let s = self.staff(m.staff);
        self.guarded(|d| {
            if name == "metro" && q1 < 1e-6 { return Ok(()) }
            let what = if name == "recorded" { "clear recorded rubato".to_string() } else { format!("remove {}", tempo_label(name)) };
            // (where it was moved across goes with it: a marking put there again starts where the score puts it)
            d.on_tempo_map_with(&what, &mut |d| {
                if let Some(s) = &s {
                    let mut a = d.desk.act();
                    let plan = writes::set_mark_offset(a.h, s.track, &s.key("marks_dy"), x_key(m).as_bytes(), None);
                    a.write_track(s.track, &plan);
                }
                Ok(())
            }, &mut |h| tempo::mark(h, &json!({ "kind": "remove", "mark": name, "q1": q1, "q2": q2 })))
        })?;
        Ok(true)
    }
    /// an undo step of an edit of the tempo map (kept with the tracks: its envelope)
    pub(crate) fn on_tempo_map(&mut self, name: &str, f: &mut dyn FnMut(&dyn score_host::Host) -> Result<edits::Out, String>) -> Result<(), String> {
        self.on_tempo_map_with(name, &mut |_| Ok(()), f)
    }
    /// ...what's kept with the project written first, in the same step
    pub(crate) fn on_tempo_map_with(&mut self, name: &str, first: &mut dyn FnMut(&mut Self) -> Result<(), String>,
                                    f: &mut dyn FnMut(&dyn score_host::Host) -> Result<edits::Out, String>) -> Result<(), String> {
        self.undo(name, |d| {
            first(d)?;
            d.edit(&[], &[], |h, _, _| f(h))?;
            d.desk.act().undo.touch(TRACKS);
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grand_staffs_notes_shared() {
        assert_eq!(part_notes(None, 0), None);
        let (up, low) = (part_notes(Some(1), -12).unwrap(), part_notes(Some(2), -12).unwrap());
        assert_eq!((up.len(), up[71], up[72], up[128 + 72]), (2048, b'0', b'1', b'1'), "written an octave higher");
        assert!(up.iter().zip(&low).all(|(a, b)| a != b), "each note on one of them");
    }

    #[test]
    fn heights_kept_by_what_they_move() {
        let m = |kind: &'static str, name: Option<&str>| MarkRec { kind, tick: Some(959.7), name: name.map(str::to_string), label: Some("p".into()), ..MarkRec::default() };
        assert_eq!(height_keys(&m("beam", Some("2"))), ["beam:960:2.1", "beam:960:2.2"]);
        assert_eq!(height_keys(&m("flag", None)), ["stem:960:1"]);
        assert_eq!(height_keys(&m("dyn", None)), ["dyn:960:p"]);
    }
}
