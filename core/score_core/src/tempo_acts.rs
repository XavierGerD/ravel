//! The tempo markings
//! (was Score Editor.lua's tempo_span, ramp_tool, PV.tempo_fn and recorded rubato's rubato_from_take,
//! rubato_record, rubato_finish and rubato_again, and edit.lua's E.tempo_ramp, E.tempo_from,
//! E.fermata, E.rubato, E.apply_rubato and E.remove_tempo_mark): rit. and accel., a tempo, fermatas,
//! rubato as text, and rubato recorded (live.rs hears it and finds its tempo; here the bars it's on,
//! the track heard and the tempo written). On the bars or the notes selected, or a bar. Written in
//! the project's tempo map (edits/tempo.rs), one undo step each, the notes kept on their beats; the
//! score reads them back from there (tempo.rs). Through desk.rs; actions.rs calls them by their
//! names.

use serde_json::{json, Value};

use crate::actions::{int, need};
use crate::bar_acts::typed;
use crate::bars;
use crate::desk::Edits;
use crate::edits::{humanize, tempo};
use crate::layout::MarkRec;
use crate::live;
use crate::project;
use crate::rubato;
use crate::rubato_view::RResult;
use crate::theory::TPQ;

/// what a tempo marking is on, in quarter notes; held: the notes a fermata holds (none: no note
/// selected)
#[derive(Clone, Copy, Debug, PartialEq)]
struct Span { q1: f64, q2: f64, held: Option<(f64, f64)> }

/// notes, each { its start, its end as written }, in time order: the first one's start, and the last
/// end of those starting with it (a chord); the last end of all of them
fn held(notes: &[(f64, f64)]) -> Option<((f64, f64), f64)> {
    let start = notes.first()?.0;
    let last = |chord: bool| notes.iter().filter(|n| !chord || (n.0 - start).abs() < 1e-6).fold(start, |m, n| m.max(n.1));
    Some(((start, last(true)), last(false)))
}

/// what writes a recorded rubato's tempo (edits/tempo.rs's mark)
fn recorded(q1: f64, q2: f64, points: &[(f64, f64)]) -> Value {
    let points: Vec<Value> = points.iter().map(|p| json!({ "qn": p.0, "qpm": p.1 })).collect();
    json!({ "kind": "recorded", "q1": q1, "q2": q2, "points": points })
}

impl Edits<'_> {
    /// what a tempo marking is on: the span given (q1, q2: a dialog's, found when it was asked), a bar
    /// (m), else the bars selected, else the notes selected, from the first one's start to the last
    /// written end
    fn tempo_span(&mut self, op: &Value) -> Result<Option<Span>, String> {
        let num = |k: &str| op.get(k).and_then(Value::as_f64);
        if let Some((q1, q2)) = num("q1").zip(num("q2")) { return Ok(Some(Span { q1, q2, held: Some((q1, q2)) })) }
        let qn = |tick: i64| tick as f64 / TPQ as f64;
        let a = self.desk.act();
        if let Some(m) = int(op, "m") {
            let bar = usize::try_from(m).ok().and_then(|m| a.lay.mticks.get(m));
            return Ok(bar.map(|b| Span { q1: qn(b.0), q2: qn(b.0 + b.1), held: None }))
        }
        let bars = a.passage().map(|r| (qn(r.t1), qn(r.t2)));
        let takes = self.takes();
        let mut notes = Vec::new();
        for n in self.selected(&takes) { notes.push((n.qs, self.desk.written_end(takes[n.t], n.index as i64)?)) }
        let found = held(&notes);
        let span = bars.or(found.map(|((start, _), end)| (start, end)));
        Ok(span.map(|(q1, q2)| Span { q1, q2, held: found.map(|f| f.0) }))
    }

    /// a rit. (dir below 0) or an accel.: the tempo changes gradually over the span, reaching the one
    /// typed at its end
    fn ramp(&mut self, op: &Value) -> Result<bool, String> {
        let dir = need(op, "dir")?;
        let Some(Span { q1, q2, .. }) = self.tempo_span(op)? else { return Ok(false) };
        let a = self.desk.act();
        let r = bars::Ramp::at(a.h, a.score_end(), dir, q1)?;
        let Some(t) = typed(op) else { return self.ask(r.dialog(q1, q2)) };
        let Some(qpm) = r.reached(t.first().unwrap_or(&"")) else { return self.problem(&r.problem()) };
        self.guarded(|d| {
            if q2 <= q1 + 1e-6 { return Ok(()) }
            let name = if qpm < tempo::qpm_at(d.desk.act().h, q1)? { "rit." } else { "accel." };
            d.on_tempo_map(name, &mut |h| tempo::rewrite(h, &json!({ "q": q1, "kind": "ramp", "q1": q1, "q2": q2, "qpm2": qpm })))
        })?;
        Ok(true)
    }
    /// a tempo: back to the one before the last rit. or accel.
    fn a_tempo(&mut self, op: &Value) -> Result<bool, String> {
        let Some(s) = self.tempo_span(op)? else { return Ok(false) };
        let a = self.desk.act();
        let Some(qpm) = bars::a_tempo(a.h, a.score_end(), s.q1)? else {
            self.desk.act().say("a tempo: there is no rit. or accel. before it to come back from.");
            return Ok(false)
        };
        self.guarded(|d| d.on_tempo_map("a tempo", &mut |h| tempo::rewrite(h, &json!({ "q": s.q1, "kind": "from", "qpm": qpm }))))?;
        Ok(true)
    }
    /// a fermata on the first note selected and its chord: they last `factor` times as long (the
    /// tempo drops for them and comes back after, also in the middle of a gradual change)
    fn fermata(&mut self, op: &Value) -> Result<bool, String> {
        let factor = op.get("factor").and_then(Value::as_f64).ok_or("act: no factor")?;
        let Some((q1, q2)) = self.tempo_span(op)?.and_then(|s| s.held) else { return Ok(false) };
        self.guarded(|d| d.on_tempo_map("fermata", &mut |h| tempo::mark(h, &json!({ "kind": "fermata", "q1": q1, "q2": q2, "factor": factor }))))?;
        Ok(true)
    }
    /// rubato: its text alone, kept with the score's
    fn rubato(&mut self, op: &Value) -> Result<bool, String> {
        let Some(s) = self.tempo_span(op)? else { return Ok(false) };
        self.guarded(|d| d.on_tempo_map("rubato", &mut |h| tempo::mark(h, &json!({ "kind": "rubato", "q1": s.q1 }))))?;
        Ok(true)
    }
    /// a tempo marking taken away (its kind as the score's have it: tempo.rs), from QN q1 (to q2), in a
    /// step of that name
    pub(crate) fn remove_tempo_mark(&mut self, step: &str, kind: &str, q1: f64, q2: Option<f64>) -> Result<(), String> {
        self.on_tempo_map(step, &mut |h| tempo::mark(h, &json!({ "kind": "remove", "mark": kind, "q1": q1, "q2": q2 })))
    }

    /// a tempo mark (as laid out) moved to start at QN q, in a step of that name: a change of tempo and a tempo
    /// keep their tempo (and its beat), a rit. or an accel. its length and the tempo it reaches, rubato its text
    pub(crate) fn move_tempo(&mut self, m: &MarkRec, step: &str, q: f64) -> Result<(), String> {
        let name = m.name.clone().unwrap_or_default();
        let q1 = m.q1.unwrap_or(m.tick.unwrap_or(0.0) / TPQ as f64);
        let h = self.desk.act().h;
        let op = match name.as_str() {
            "metro" | "atempo" => json!({ "q": q, "kind": "from", "qpm": tempo::qpm_at(h, q1)? }),
            "rit" | "accel" => {
                let q2 = m.q2.or(m.t2.map(|t| t / TPQ as f64)).ok_or("tempo: a gradual change of no end")?;
                json!({ "q": q, "kind": "ramp", "q1": q, "q2": q + (q2 - q1), "qpm2": tempo::qpm_at(h, q2)? })
            }
            "rubato" => json!(null),
            _ => return Ok(()),
        };
        let beat = project::move_tempo_beat(h, q1, q)?;
        let q2 = m.q2.or(m.t2.map(|t| t / TPQ as f64));
        self.on_tempo_map_with(step, &mut |d| { if let Some(w) = &beat { d.desk.act().write(w) } Ok(()) }, &mut |h| {
            tempo::mark(h, &json!({ "kind": "remove", "mark": name, "q1": q1, "q2": q2 }))?;
            if op.is_null() { tempo::mark(h, &json!({ "kind": "rubato", "q1": q })) } else { tempo::rewrite(h, &op) }
        })
    }

    // ---- recorded rubato ----

    /// What a step of the live MIDI leaves to do: the recording as it now is shown, why it can't be
    /// done said (and how it goes), the tempo found written, a notice; a recording's result shown, to
    /// listen to. Whether the score is to be read again
    pub(crate) fn live_step(&mut self, out: live::Out) -> Result<bool, String> { self.rubato_step(out, true) }
    /// (heard: played live, not a take's)
    fn rubato_step(&mut self, out: live::Out, heard: bool) -> Result<bool, String> {
        let a = self.desk.act();
        let result = out.result.zip(out.apply.as_ref()).map(|(text, &(q1, q2, _))| RResult { q1, q2, text, live: heard, level: rubato::LEVEL, timing: false });
        a.ed.live_answered(a.live.recording(), result);
        if let Some(text) = &out.say { a.ed.say(text) }
        let edited = out.apply.is_some();
        if let Some((q1, q2, points)) = out.apply {
            let op = recorded(q1, q2, &points);
            self.guarded(|d| {
                if points.is_empty() || q2 <= q1 { return Ok(()) }
                d.on_tempo_map("recorded rubato", &mut |h| tempo::mark(h, &op))
            })?;
        }
        if let Some(text) = &out.notice { self.desk.act().say(text) }
        Ok(edited)
    }
    /// Rubato from a recorded take: the MIDI item selected in REAPER, played in free time, gives the
    /// bars their tempo
    fn rubato_take(&mut self, op: &Value) -> Result<bool, String> {
        let Some(s) = self.tempo_span(op)? else { return Ok(false) };
        let notes = self.desk.score_notes(s.q1, s.q2);
        let a = self.desk.act();
        let out = a.live.from_take(a.h, s.q1, s.q2, &notes);
        self.rubato_step(out, false)
    }
    /// the result shown made closer to the playing (by: -1) or smoother (1), its notes' timing with it where they
    /// have it
    fn rubato_smooth(&mut self, op: &Value) -> Result<bool, String> {
        let by = need(op, "by")?;
        let a = self.desk.act();
        let Some(r) = a.ed.rubato_result.clone() else { return Ok(false) };
        let level = (r.level as i64 + by).clamp(0, rubato::LEVELS as i64 - 1) as usize;
        let Some((q1, q2, points)) = a.live.again_at(level).filter(|p| level != r.level && (p.0, p.1) == (r.q1, r.q2)) else { return Ok(false) };
        let op = recorded(q1, q2, &points);
        self.guarded(|d| {
            d.undo("recorded rubato", |d| {
                d.edit(&[], &[], |h, _, _| tempo::mark(h, &op))?;
                d.desk.act().undo.touch(crate::undo::TRACKS);
                if r.timing { d.play_as_recorded(q1, q2)?; }
                Ok(())
            })
        })?;
        self.desk.act().ed.rubato_now(level, r.timing);
        Ok(true)
    }
    /// the notes played take the recording's fine timing and velocities, in their played layer: the score stays as
    /// written. How many
    fn play_as_recorded(&mut self, q1: f64, q2: f64) -> Result<usize, String> {
        let notes = self.desk.score_notes(q1, q2);
        let a = self.desk.act();
        let touches: Vec<_> = a.live.touches(&notes).into_iter().filter_map(|t| {
            let (track, n) = &notes[t.note];
            Some(((*track)?, n.tick, n.p, t.late * 1000.0, t.vel))
        }).collect();
        let mut tracks: Vec<score_host::Track> = Vec::new();
        for t in &touches { if !tracks.contains(&t.0) { tracks.push(t.0) } }
        let takes = self.takes_of(&tracks);
        // (the written layer leads, as when it's pushed: what's written here is performance)
        let was = std::mem::replace(&mut self.restoring, true);
        let r = self.edit(&takes, &[], |h, env, _| humanize::as_played(h, env, &takes, &touches));
        self.restoring = was;
        Ok(r?.cut as usize)
    }
    fn rubato_timing(&mut self) -> Result<bool, String> {
        let Some(r) = self.desk.act().ed.rubato_result.clone() else { return Ok(false) };
        let mut count = 0;
        self.guarded(|d| d.undo("recorded timing", |d| { count = d.play_as_recorded(r.q1, r.q2)?; Ok(()) }))?;
        self.desk.act().ed.rubato_now(r.level, true);
        self.desk.act().say(&format!("Applied your timing to {}", crate::copy_acts::many(count, "note")));
        Ok(true)
    }
    /// Record rubato: the bars q1 to q2 played now, heard on the first selected staff's track, else on
    /// the first selected note's (again: on the last recording's)
    fn record(&mut self, q1: f64, q2: f64, again: bool) -> Result<bool, String> {
        let a = self.desk.act();
        if a.ed.recording.is_some() { return Ok(false) }
        a.ed.keep_rubato();
        let staff = a.passage().map(|r| r.s1);
        let mut track = self.staff(staff).map(|s| s.track);
        if track.is_none() {
            let takes = self.takes();
            let first = self.selected(&takes).first().map(|n| takes[n.t]);
            track = first.and_then(|t| self.desk.act().h.clip_track(t));
        }
        let notes = self.desk.score_notes(q1, q2).into_iter().map(|(_, n)| n).collect();
        let a = self.desk.act();
        let out = a.live.record(a.h, q1, q2, notes, track, again);
        self.live_step(out)
    }
    /// Retry once it's written: the tempo it replaced back, the bars played again
    fn rubato_again(&mut self) -> Result<bool, String> {
        let Some((q1, q2)) = self.desk.act().ed.rubato_again() else { return Ok(false) };
        self.guarded(|d| d.remove_tempo_mark("clear recorded rubato", "recorded", q1, Some(q2)))?;
        self.record(q1, q2, true)?;
        Ok(true)
    }

    /// these acts by their names (None: another's)
    pub(crate) fn tempo_mark_act(&mut self, act: &str, op: &Value) -> Option<Result<bool, String>> {
        Some((|| match act {
            "ramp" => self.ramp(op).map(Some),
            "a_tempo" => self.a_tempo(op).map(Some),
            "fermata" => self.fermata(op).map(Some),
            "rubato" => self.rubato(op).map(Some),
            "rubato_take" => self.rubato_take(op).map(Some),
            "rubato_record" => match self.tempo_span(op)? { Some(s) => self.record(s.q1, s.q2, false), None => Ok(false) }.map(Some),
            "rubato_finish" => {                     // (done, its tempo written: apply; else cancelled, the bars as they were)
                let a = self.desk.act();
                let out = a.live.finish(a.h, op.get("apply").and_then(Value::as_bool) == Some(true));
                self.live_step(out).map(Some)
            }
            "rubato_restart" => {                    // (Retry while playing: from the bars' first note)
                let a = self.desk.act();
                a.live.restart(a.h);
                self.live_step(live::Out::default()).map(Some)
            }
            "rubato_smooth" => self.rubato_smooth(op).map(Some),
            "rubato_timing" => self.rubato_timing().map(Some),
            "rubato_again" => self.rubato_again().map(Some),
            _ => Ok(None),
        })().transpose()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_fermata_holds() {
        // a chord of a quarter and a half, then an eighth: held to the half's end; the marking ends with
        // the last end
        assert_eq!(held(&[(4.0, 5.0), (4.0, 6.0), (5.0, 5.5)]), Some(((4.0, 6.0), 6.0)));
        assert_eq!(held(&[(4.0, 5.0), (5.0, 7.0)]), Some(((4.0, 5.0), 7.0)));
        assert_eq!(held(&[]), None);
    }
}
