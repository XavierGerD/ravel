//! What happens when the button is let go of something dragged
//! (was Score Editor.lua's PV.mouse_release's cases, PV.move_mark,
//! PV.trill_drop, commit_slur_pin, PV.commit_hairpin_pin and edit.lua's E.move_hairpin_endpoint,
//! E.set_trill_end): the notes moved up or down, a bar's width, a trill line's end, a marking put
//! on another note, a slur's and a hairpin's pin, by what the core's press holds (press_view.rs:
//! the drag's facts, the marking it found) and the score laid out now. Each its undo steps, through
//! desk.rs. A marking, a beam or a staff dragged up or down is written as it moves
//! (lifts.rs). What's still the script's: a selected click, a band and note input's click.

use serde_json::{json, Value};

use crate::desk::{kept, Desk, Edits, StaffAt};
use crate::editor::Field;
use crate::edits::{self, cc, dynamics, retime, PerNote};
use crate::layout::{mark_key, tick_at, MarkRec};
use crate::codes;
use crate::press_view::{Held, Press};
use crate::profiles::Value as V;
use crate::query;
use crate::track;
use crate::under::Under;
use crate::undo::TRACKS;
use crate::writes;

/// what a dropped articulation is written with on its new note (N.ARTICULATIONS; a tremolo by its
/// strokes): its CC and value
fn artic_state(m: &Held) -> Option<(i32, i32)> {
    Some(match m.rec.name.as_deref()? {
        "tremolo" => (codes::CC_TREMOLO as i32, m.tremolo.unwrap_or(3) as i32),
        "staccato" => (15, 3),
        "staccatissimo" => (15, 4),
        "tenuto" => (24, 1),
        "accent" => (25, 8),
        "marcato" => (25, 9),
        _ => return None,
    })
}

impl Edits<'_> {
    /// the selected notes moved by the drag's steps onto the notes of the key; the next note's
    /// octave is by the one dragged
    fn drop_notes(&mut self, p: &Press) -> Result<(), String> {
        let (steps, fifths) = (p.steps as i64, p.fifths.map(|f| f as i64));
        self.guarded(|d| {
            let takes = d.takes();
            if steps == 0 || d.selected(&takes).is_empty() { return Ok(()) }
            let notes = d.selected(&takes);
            let to = d.drum_steps(&takes, &notes, steps);
            d.undo("move notes", |d| d.edit(&takes, &[], |h, env, _| edits::move_steps(h, env, &takes, steps, fifths, &PerNote::new(), &to))).map(|_| ())
        })?;
        if let Some(pitch) = p.pitch {
            let next = edits::pitch_after_steps(pitch as i64, steps, fifths.unwrap_or(0));
            self.desk.act().ed.change("last_pitch", Field::Num(next as f64))?;
        }
        Ok(())
    }

    /// a velocity dragged in a MIDI lane: its instrument's selected notes' velocities up or down by as much, as one step
    fn drop_velocities(&mut self, p: &Press) -> Result<(), String> {
        let (Some(si), by) = (p.lane, p.steps as i64) else { return Ok(()) };
        let Some(s) = self.staff(Some(si + 1)) else { return Ok(()) };
        let takes = self.desk.act().h.track_clips(s.track);
        self.guarded(|d| {
            if by == 0 || d.selected(&takes).is_empty() { return Ok(()) }
            d.undo("note velocity", |d| d.edit(&takes, &[], |h, env, _| edits::nudge_velocity(h, env, &takes, by))).map(|_| ())
        })
    }

    /// a curve drawn across a MIDI lane: each of its instrument's notes under it given the curve's velocity there, as
    /// one step
    fn drop_drawn(&mut self, p: &Press) -> Result<(), String> {
        let Some(c) = p.pencil.as_ref() else { return Ok(()) };
        let Some(s) = self.staff(Some(c.si + 1)) else { return Ok(()) };
        let named: Vec<(String, i64, i64)> = {
            let a = self.desk.act();
            crate::layout::lane_bars(&a.lay.hits, a.staves, c.si).into_iter().filter_map(|b| {
                let v = c.at(b.x).map(|v| v.max(1)).filter(|&v| v != b.vel)?;
                let crate::layout::Sel::Note(si, r, k) = a.lay.hits.get(b.hit)?.note else { return None };
                let id = a.staves.get(si)?.ev(r).notes.get(k)?.id.as_ref()?;
                Some((id.take.to_string(), id.index, v))
            }).collect()
        };
        let takes = self.desk.act().h.track_clips(s.track);
        let notes: Vec<(score_host::Clip, usize, i64)> = named.into_iter()
            .filter_map(|(t, i, v)| Some((self.desk.take_named(&t).filter(|c| takes.contains(c))?, usize::try_from(i).ok()?, v))).collect();
        if notes.is_empty() { return Ok(()) }
        self.guarded(|d| d.undo("note velocity", |d| d.edit(&takes, &[], |_, env, _| edits::set_velocities(env, &notes))).map(|_| ()))
    }

    /// a controller's point dragged in a MIDI lane: its value up or down by as much, written to the MIDI, as one step
    fn drop_cc_point(&mut self, p: &Press) -> Result<(), String> {
        let (Some(si), Some(k), Some(cc), by) = (p.lane, p.which, p.cc, p.steps as i64) else { return Ok(()) };
        let Some(pt) = self.desk.act().lay.lane_pts.get(si).and_then(|l| l.get(k as usize)).map(|p| p.pt.clone()) else { return Ok(()) };
        let Some(s) = self.staff(Some(si + 1)) else { return Ok(()) };
        let h = self.desk.act().h;
        let Some(clip) = h.track_clips(s.track).into_iter().find(|c| c.0 as usize == pt.clip) else { return Ok(()) };
        let Some(e) = h.ccs(clip).into_iter().find(|c| c.index == pt.index) else { return Ok(()) };
        let v = (pt.v + by).clamp(0, 127) as i32;
        if by == 0 || v == e.msg3 { return Ok(()) }
        self.step(&format!("CC{cc}"), |d| {
            edits::write_cc_points(d.desk.act().h, clip, cc as i32, e.chan, e.ppq, e.ppq, &[(e.ppq, v, e.shape)]);
            Ok(())
        })
    }
    /// a curve drawn across a controller's MIDI lane: its points from where it starts to where it ends put in place of
    /// those there, a sixteenth apart, written to the MIDI as one step
    fn drop_cc_drawn(&mut self, p: &Press, cc: i64) -> Result<(), String> {
        let Some(c) = p.pencil.as_ref() else { return Ok(()) };
        let Some(s) = self.staff(Some(c.si + 1)) else { return Ok(()) };
        let (lo, hi) = c.pts.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.0), b.max(p.0)));
        let (lo, hi) = (lo.max(c.xa), hi.min(c.xb));
        if hi <= lo { return Ok(()) }
        let tm = self.desk.act().lay.timemap.clone();
        let (t1, t2) = (crate::layout::tick_at(&tm, lo), crate::layout::tick_at(&tm, hi));
        let step = crate::theory::TPQ as f64 / 4.0;
        let h = self.desk.act().h;
        let mut writes = Vec::new();
        for clip in h.track_clips(s.track) {
            let Some((qs, qe)) = h.clip_span(clip) else { continue };
            let tpq = crate::theory::TPQ as f64;
            let (a, b) = (t1.max(qs * tpq), t2.min(qe * tpq - 1.0));
            if b < a { continue }
            // (its points: on each sixteenth between, and at its ends; a value as the one before left out)
            let mut ticks: Vec<f64> = vec![a];
            let mut t = (a / step).floor() * step + step;
            while t < b { ticks.push(t); t += step }
            ticks.push(b);
            let mut pts: Vec<(f64, i32, i32)> = Vec::new();
            for (k, &t) in ticks.iter().enumerate() {
                let Some(v) = c.at(crate::layout::x_at(&tm, t)) else { continue };
                let Some(ppq) = h.clip_ppq(clip, t / tpq) else { continue };
                if pts.last().is_some_and(|l| l.1 == v as i32) && k + 1 < ticks.len() { continue }
                pts.push((ppq, v as i32, 1));
            }
            if let Some(last) = pts.last_mut() { last.2 = 0 }   // (its last held, as drawn, until the next point after it)
            let (Some(pa), Some(pb)) = (h.clip_ppq(clip, a / tpq), h.clip_ppq(clip, b / tpq)) else { continue };
            if !pts.is_empty() { writes.push((clip, pa, pb, pts)) }
        }
        if writes.is_empty() { return Ok(()) }
        self.step(&format!("CC{cc}"), |d| {
            for (clip, a, b, pts) in &writes { edits::write_cc_points(d.desk.act().h, *clip, cc as i32, 0, *a, *b, pts) }
            Ok(())
        })
    }

    /// a barline's bar as wide as it was laid out
    fn drop_barline(&mut self, p: &Press) -> Result<bool, String> {
        let (Some(bar), Some(f)) = (p.bar, p.f) else { return Ok(false) };
        let op = match p.room {
            Some((side, ..)) => json!({ "act": "barline", "bar": bar, "room": f, "side": side.name() }),
            None => json!({ "act": "barline", "bar": bar, "by": f }),
        };
        self.guarded(|d| d.desk.act().run(&op).map(|_| ()))?;
        Ok(true)
    }

    /// a note let go after it was dragged sideways: the room before its column as it was laid out
    fn drop_space(&mut self, p: &Press) -> Result<bool, String> {
        let Some((tick, was)) = p.col else { return Ok(false) };
        self.guarded(|d| d.desk.act().run(&json!({ "act": "note_space", "tick": tick, "spaces": was + p.dx })).map(|_| ()))?;
        Ok(true)
    }

    /// a trill line ends where its handle was let go
    fn drop_trill(&mut self, p: &Press, m: &Held) -> Result<bool, String> {
        let (Some(s), Some(end), Some(tick)) = (self.staff(m.rec.staff), p.end_tick, m.rec.tick) else { return Ok(false) };
        let takes = self.desk.act().h.track_clips(s.track);
        self.guarded(|d| {
            d.use_voice(m.voice);
            d.undo("trill line length", |d| d.edit(&takes, &[], |h, env, v2| retime::set_trill_end(h, env, &takes, tick, end, v2))).map(|_| ())
        })?;
        Ok(true)
    }

    /// a marking on another note: a clef change, a dynamic or a text there; an articulation off its
    /// notes, onto the chord there (then selected). It's selected no more
    fn drop_mark(&mut self, m: &Held, to: i64) -> Result<bool, String> {
        let (Some(s), Some(tick)) = (self.staff(m.rec.staff), m.rec.tick) else { return Ok(false) };
        let done = match m.rec.kind {
            "clef" => self.move_clef(&s, tick as i64, to)?,
            "artic" => self.move_artic(&s, m, to)?,
            _ => {
                self.guarded(|d| { d.use_voice(m.voice); d.move_mark(&s, m, tick, to as f64) })?;
                true
            }
        };
        if done { let a = self.desk.act(); a.ed.select_mark(a.lay, None)? }
        Ok(done)
    }

    /// a staff's clef change at a tick moved to another (none there: nothing done)
    pub(crate) fn move_clef(&mut self, s: &StaffAt, tick: i64, to: i64) -> Result<bool, String> {
        let now = track::clef_changes(self.desk.act().h, s.track, &s.key("clefs"));
        let Some(clef) = now.into_iter().rev().find(|c| c.0 == tick).map(|c| c.1).filter(|_| to != tick) else { return Ok(false) };
        self.step("move clef change", |d| {
            d.put_clef(s, tick, None);
            d.put_clef(s, to, Some(&clef));
            Ok(true)
        })
    }

    pub(crate) fn move_mark(&mut self, s: &StaffAt, m: &Held, tick: f64, to: f64) -> Result<(), String> {
        if to == tick || !self.on_takes(s, &[tick, to]) { return Ok(()) }
        let e = self.mark_edit(s, m, s.part_text());
        let name = format!("move {}", m.rec.label.as_deref().unwrap_or(m.rec.kind));
        self.undo(&name, |d| d.edit(&e.takes, &e.tracks, |h, env, v2| dynamics::move_mark(h, env, &e.ctx, &e.takes, &e.tracks, &e.mark, to, v2))).map(|_| ())
    }

    fn move_artic(&mut self, s: &StaffAt, m: &Held, to: i64) -> Result<bool, String> {
        let Some(state) = artic_state(m) else { return Ok(false) };
        let names: Vec<(String, i64)> = {
            let a = self.desk.act();
            query::notes(a.lay, a.staves, &json!({ "ids": true, "staff": m.rec.staff, "tick": to, "voice": m.voice })).into_iter()
                .filter_map(|i| query::note_id(a.lay, a.staves, i)).map(|id| (id.take.to_string(), id.index)).collect()
        };
        if names.is_empty() { return Ok(false) }
        let refs = names.into_iter().map(|(t, i)| Ok((self.desk.take_named(&t).ok_or("drop: a note's take not found")?, i))).collect::<Result<Vec<_>, String>>()?;
        let what = m.rec.label.clone().or_else(|| m.rec.name.clone()).unwrap_or_default();
        self.step(&format!("move {what}"), |d| d.guarded(|d| {
            d.use_voice(m.voice);
            d.remove_mark(s, m)?;
            let takes = d.takes();
            d.desk.select(&takes, &refs);
            if d.selected(&takes).is_empty() { return Ok(()) }
            d.undo(&what, |d| d.edit(&takes, &[], |h, env, _| cc::articulate(h, env, &takes, &[state]))).map(|_| ())
        }))?;
        Ok(true)
    }

    /// whether each of these ticks is in a take of the staff's track
    pub(crate) fn on_takes(&mut self, s: &StaffAt, ticks: &[f64]) -> bool {
        let a = self.desk.act();
        let spans: Vec<(f64, f64)> = a.h.track_clips(s.track).into_iter().filter_map(|c| a.h.clip_span(c)).collect();
        ticks.iter().all(|t| { let q = t / crate::theory::TPQ as f64; spans.iter().any(|&(b, e)| q >= b - 1e-9 && q < e) })
    }

    /// a marking of staff s as an edit takes it (dynamics.rs), with the takes and tracks it reaches:
    /// the staff's, then a keyboard's other hands'
    pub(crate) fn mark_edit(&mut self, s: &StaffAt, m: &Held, target: Option<String>) -> dynamics::MarkEdit {
        let mut e = {
            let a = self.desk.act();
            dynamics::MarkEdit::new(a.h, s.track, &s.hands, &m.rec, m.rec.custom_marks.as_ref().map(|l| l.iter().map(kept).collect()), s.part_text(), target)
        };
        let vel = e.takes.iter().map(|&t| self.desk.follows_velocity(t)).collect();
        e.ctx.follow(vel);
        e
    }

    /// a slur's shape by its pins as they were left
    fn drop_slur(&mut self, p: &Press, m: &Held) -> Result<(), String> {
        self.guarded(|d| {
            let (Some(s), Some(c), Some(tick)) = (d.staff(m.rec.staff), &m.rec.curve, m.rec.tick) else { return Ok(()) };
            let mut off: Vec<f64> = c.pts.iter().zip(&c.base).map(|(a, b)| a - b).collect();
            let (dx, dy) = p.delta.unwrap_or_default();
            for &k in &p.moves {
                let Some(at) = usize::try_from(k - 1).ok().and_then(|k| off.get_mut(2 * k..2 * k + 2)) else { return Err(format!("no pin {k}")) };
                at[0] += dx;
                at[1] += dy;
            }
            d.step("reshape slur", |d| {
                let mut a = d.desk.act();
                let plan = writes::set_slur_shape(a.h, s.track, &s.key("slurs"), tick as i64, Some(&off))?;
                a.write_track(s.track, &plan);
                Ok(())
            })
        })
    }

    /// a hairpin's end where its pin was left: sideways its tick moved, up or down that end drawn so
    fn drop_hairpin(&mut self, p: &Press, m: &Held) -> Result<(), String> {
        self.guarded(|d| {
            let (Some(s), Some(at), Some(which)) = (d.staff(m.rec.staff), &m.rec.anchors, p.which) else { return Ok(()) };
            let (Some(t1), Some(t2), Some(&x)) = (m.rec.tick, m.rec.t2, at.get(if which == 1 { 0 } else { 2 })) else { return Ok(()) };
            let (dx, dy) = p.delta.unwrap_or_default();
            let mut tick = (tick_at(&d.desk.act().lay.timemap, x + dx) + 0.5).floor();
            tick = if which == 1 { tick.min(t2 - 1.0).max(0.0) } else { tick.max(t1 + 1.0) };
            let old = if which == 1 { t1 } else { t2 };
            let mut start = t1;
            if tick != old && d.on_takes(&s, &[old, tick]) {
                let (new_s, new_e) = if which == 1 { (tick, t2) } else { (t1, tick) };
                let e = d.mark_edit(&s, m, None);
                d.use_voice(m.voice);
                d.undo("move hairpin endpoint", |d| d.edit(&e.takes, &e.tracks, |h, env, v2| {
                    dynamics::move_hairpin_end(h, env, &e.ctx, &e.takes, &e.tracks, &e.mark, which, tick, old, new_s, new_e, v2)
                }))?;
                start = new_s;
            }
            // (its ends' heights kept by where it starts)
            let mut a = d.desk.act();
            let list = s.key("marks_dy");
            let (was, now) = (mark_key(&m.rec), mark_key(&MarkRec { kind: "pin", tick: Some(start), label: m.rec.label.clone(), ..Default::default() }));
            let kept = track::mark_offsets(a.h, s.track, &list);
            let of = |k: &str| kept.iter().find(|e| e.0 == k.as_bytes()).map(|e| e.1.f());
            let mut set = |k: &str, v: Option<f64>| {
                let plan = writes::set_mark_offset(a.h, s.track, &list, k.as_bytes(), v.filter(|v| v.abs() >= 1e-4));
                a.write_track(s.track, &plan);
            };
            if now != was {
                for end in ["", ".1", ".2"] {
                    let k = format!("{was}{end}");
                    if let Some(v) = of(&k) { set(&format!("{now}{end}"), Some(v)); set(&k, None) }
                }
            }
            set(&format!("{now}.{which}"), Some(of(&format!("{was}.{which}")).unwrap_or(0.0) + dy));
            if dy.abs() > 1e-4 { a.step("move hairpin endpoint", TRACKS) }
            Ok(())
        })
    }
}

/// The button let go in an editor (mouse_acts.rs; frame: layout, whether a
/// score is shown; mx, my and view: under.rs's): what was dragged done with.
/// The answer: press_release's { undrag, act } and edited, whether the score is to be read again;
/// the acts the core doesn't do are the script's
pub fn release(desk: &mut dyn Desk, frame: &Value) -> Result<V, String> {
    let mut frame = frame.clone();
    let (mut r, p, held) = {
        let a = desk.act();
        // (the staff it's let go on, and where)
        if let Some(u) = Under::of(a.h, a.ed, a.lay, a.staves, a.pages, &frame)? {
            let at = u.place();
            (frame["x"], frame["y"], frame["staff"], frame["line"]) = (json!(at.x), json!(at.y), json!(at.staff), json!(u.line_bars()));
        }
        let frame = &frame;
        let (p, held) = (a.ed.press.clone(), a.ed.held.clone());
        // (a marking goes to another note: where it's laid out now)
        let to = a.ed.drag.as_ref().filter(|g| g.kind == "mark").and_then(|g| g.tick);
        let to = to.filter(|&t| held.as_ref().is_some_and(|m| m.rec.tick != Some(t as f64)));
        (a.ed.press_release(frame, to.is_some())?, p, held.map(|m| (m, to)))
    };
    let V::Object(answer) = &mut r else { return Ok(r) };
    let Some(p) = p else { return Ok(r) };
    let act = match answer.get("act".as_bytes()) { Some(V::Array(a)) => a.clone(), _ => vec![] };
    let name = match act.first() { Some(V::Str(n)) => String::from_utf8_lossy(n).into_owned(), _ => String::new() };
    let yes = |i: usize| matches!(act.get(i), Some(V::Bool(true)));
    let mut d = Edits::new(desk);
    let done = match (name.as_str(), &held) {
        ("note", _) if matches!(act.get(2), Some(V::Str(m)) if m == b"move") => d.drop_notes(&p).map(|_| true),
        ("note", _) if matches!(act.get(2), Some(V::Str(m)) if m == b"select") => { d.just_the_note(); Ok(false) }
        ("band", _) => d.band_end(&p, &frame, yes(2), yes(3)).map(|_| false),
        ("add_note", _) => d.click(&frame),
        ("velocity_drop", _) => d.drop_velocities(&p).map(|_| true),
        ("lane_draw", _) => match p.cc {
            Some(cc) => d.drop_cc_drawn(&p, cc).map(|_| true),
            None => d.drop_drawn(&p).map(|_| true),
        },
        ("cc_drop", _) => d.drop_cc_point(&p).map(|_| true),
        ("barline_drop", _) => d.drop_barline(&p),
        ("note_space_drop", _) => d.drop_space(&p),
        ("trill_drop", Some((m, _))) => d.drop_trill(&p, m),
        ("move_mark", Some((m, Some(to)))) => d.drop_mark(m, *to),
        ("slur_pin", Some((m, _))) if yes(1) => d.drop_slur(&p, m).map(|_| true),
        ("hairpin_pin", Some((m, _))) => d.drop_hairpin(&p, m).map(|_| true),
        ("lift_end", _) => { d.lift_end(); Ok(false) }   // (the score is laid out so already)
        ("tempo_drop", Some((m, _))) => d.tempo_end(m),
        ("gap_end", _) => { d.staff_end(); Ok(false) }
        _ => Ok(false),
    };
    // (the press is let go already: what fails outside guarded is said the same way)
    let edited = done.unwrap_or_else(|e| { d.failed(&e); true });
    answer.extend(d.answered(edited)?.iter().map(|(k, v)| (k.clone().into_bytes(), crate::mouse::lua_of(v))));
    Ok(r)
}
