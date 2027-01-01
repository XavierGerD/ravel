//! Clefs, 8va lines, time signatures, keys and the tempo
//! (was Score Editor.lua's set_clef_change, move_clef, PV.ottava, set_key,
//! other_time_signature and tempo_tool, and edit.lua's E.set_time_signature and E.set_tempo): a clef
//! change put at a tick, taken away, or moved to the next note; an 8va or 8vb line over the notes or
//! the bars selected; a bar's time signature, key and tempo. Through desk.rs; actions.rs calls them
//! by their names. What has to be typed first is asked: the act answers with the dialog, whose OK is
//! the same act with what was typed (bars.rs has the dialogs, and reads them).

use std::collections::BTreeMap;

use serde_json::{json, Value};

use crate::actions::{int, need, text};
use crate::bars;
use crate::desk::{Edits, StaffAt};
use crate::edits::tempo;
use crate::project;
use crate::query;
use crate::theory::TPQ;
use crate::time_symbols::{self, Sym};
use crate::track::Num;
use crate::writes;

/// what was typed in the act's dialog, a string a field (none: not asked yet)
pub(crate) fn typed(op: &Value) -> Option<Vec<&str>> { op.get("typed")?.as_array()?.iter().map(Value::as_str).collect() }

/// the nearest of a staff's notes after a clef change (dir 1) or before it (-1), never the very start
fn next_note(notes: impl Iterator<Item = i64>, at: i64, dir: i64) -> Option<i64> {
    let notes = notes.filter(|&t| t > 0);
    if dir > 0 { notes.filter(|&t| t > at).min() } else { notes.filter(|&t| t < at).max() }
}

impl Edits<'_> {
    /// an act that needs something typed: its dialog, asked
    pub(crate) fn ask(&mut self, dialog: Value) -> Result<bool, String> { self.answer.insert("ask".into(), dialog); Ok(false) }
    /// what's wrong with what was typed, said in the dialog
    pub(crate) fn problem(&mut self, what: &str) -> Result<bool, String> { self.answer.insert("problem".into(), json!(what)); Ok(false) }

    /// a staff's clef change at a tick, or none there (in the step open)
    pub(crate) fn put_clef(&mut self, s: &StaffAt, tick: i64, clef: Option<&str>) {
        let mut a = self.desk.act();
        let plan = writes::set_clef_change(a.h, s.track, &s.key("clefs"), tick, clef);
        a.write_track(s.track, &plan);
    }
    fn clef(&mut self, staff: usize, tick: i64, clef: Option<&str>) -> Result<bool, String> {
        let Some(s) = self.staff(Some(staff)) else { return Ok(false) };
        self.step(if clef.is_some() { "clef change" } else { "remove clef change" }, |d| { d.put_clef(&s, tick, clef); Ok(true) })
    }

    /// Left / Right on a clef change selected: it moves to the previous or next note drawn on its staff
    /// (also one crossed in from the instrument's other staff), and stays the marking selected. Where
    /// it went: answered, to be scrolled to
    fn move_selected_clef(&mut self, dir: i64) -> Result<bool, String> {
        let a = self.desk.act();
        let m = a.ed.mark.as_ref().filter(|m| a.shown && m.kind == "clef").and_then(|m| m.staff.zip(m.tick));
        let Some((staff, at)) = m.map(|(s, t)| (s, t as i64)) else { return Ok(false) };
        let notes = query::notes(a.lay, a.staves, &json!({ "shown": staff }));
        let to = next_note(notes.into_iter().map(|i| { let (si, r) = a.lay.hits[i].ev; a.staves[si].ev(r).tick }), at, dir);
        let (Some(to), Some(s)) = (to, self.staff(Some(staff))) else { return Ok(false) };
        if !self.move_clef(&s, at, to)? { return Ok(false) }
        self.desk.act().ed.mark_moved(to as f64);
        self.answer.insert("to".into(), json!(to));
        Ok(true)
    }

    /// An 8va (dir 1; 15ma: 2) or 8vb (-1; 15mb: -2) line, or none (0), over the bars selected on each of their staves,
    /// else on each staff from its first selected note to its last one's end as written. The notes
    /// under one are written an octave lower (8vb: higher) than they sound; their MIDI stays
    fn ottava(&mut self, dir: i64) -> Result<bool, String> {
        let a = self.desk.act();
        if !a.shown { return Ok(false) }
        let mut spans: BTreeMap<usize, (i64, i64)> = BTreeMap::new();
        if let Some(r) = a.passage() { spans.extend((r.s1..=r.s2).map(|si| (si, (r.t1, r.t2)))) }
        else {
            let takes = self.takes();
            let notes = self.selected(&takes);
            let heads = self.heads(&takes, &notes);
            for n in &notes {
                let Some(&i) = heads.get(&(n.t, n.index)).and_then(|l| l.first()) else { continue };
                let end = (self.desk.written_end(takes[n.t], n.index as i64)? * TPQ as f64 + 0.5).floor() as i64;
                let a = self.desk.act();
                let h = &a.lay.hits[i];
                let start = a.staves[h.ev.0].ev(h.ev.1).tick;
                let sp = spans.entry(h.staff).or_insert((start, end));
                *sp = (sp.0.min(start), sp.1.max(end));
            }
        }
        if spans.is_empty() { self.desk.act().say("8va / 8vb: select notes or bars first."); return Ok(false) }
        self.step(match dir { 2.. => "15ma", 1 => "8va", 0 => "remove 8va / 8vb", -1 => "8vb", _ => "15mb" }, |d| {
            for (&si, &(t1, t2)) in &spans {
                let Some(s) = d.staff(Some(si)) else { continue };
                let mut a = d.desk.act();
                let plan = writes::set_ottava(a.h, s.track, &s.key("ottava"), t1, t2, dir);
                a.write_track(s.track, &plan);
            }
            Ok(true)
        })
    }

    /// a key signature at a bar, or none there: the score's, every staff's
    pub(crate) fn key(&mut self, name: &str, bar: i64, fifths: Option<i64>) -> Result<bool, String> {
        self.step(name, |d| {
            let mut a = d.desk.act();
            let w = project::set_key_change(a.h, Num::I(bar), fifths.map(Num::I));
            a.write(&w);
            Ok(true)
        })
    }

    /// a time signature from a bar on, the tempo as it was
    /// (drawn as C or ¢ where `sym` is one and the time signature its own: time_symbols.rs)
    pub(crate) fn time_signature(&mut self, bar: i32, num: i32, den: i32, sym: Option<Sym>) -> Result<bool, String> {
        let sym = sym.filter(|s| s.sig() == (num as i64, den as i64));
        let name = match sym { Some(Sym::Common) => "common time".to_string(), Some(Sym::Cut) => "cut time".to_string(), None => format!("time signature {num}/{den}") };
        let kept = time_symbols::set(self.desk.act().h, bar as i64, num as i64, den as i64, sym);
        self.guarded(|d| d.on_tempo_map_with(&name, &mut |d| {
            if let Some(k) = &kept { d.desk.act().write_one(time_symbols::KEY, k.as_bytes()) }
            Ok(())
        }, &mut |h| tempo::set_time_signature(h, bar, num, den)))?;
        Ok(true)
    }
    /// ...the one given (num, den; sym "common" or "cut": drawn as C or ¢), else typed
    fn time_act(&mut self, op: &Value) -> Result<bool, String> {
        let bar = need(op, "m")?;
        let sym = op.get("sym").and_then(Value::as_str).and_then(Sym::of);
        if let Some((num, den)) = int(op, "num").zip(int(op, "den")) { return self.time_signature(bar as i32, num as i32, den as i32, sym) }
        if let Some(s) = sym { let (num, den) = s.sig(); return self.time_signature(bar as i32, num as i32, den as i32, Some(s)) }
        let Some(t) = typed(op) else { let d = bars::time_dialog(self.desk.act().h, bar)?; return self.ask(d) };
        match bars::time_typed(t.first().unwrap_or(&"").as_bytes()) {
            Some((num, den, sym)) => self.time_signature(bar as i32, num as i32, den as i32, sym),
            None => self.problem(bars::TIME_PROBLEM),
        }
    }

    /// the tempo from a bar on, typed: its beat (kept with the score where it isn't the one the time
    /// signature gives) and how many a minute
    fn tempo_act(&mut self, op: &Value) -> Result<bool, String> {
        let bar = need(op, "m")?;
        let a = self.desk.act();
        let Some(t) = typed(op) else { let d = bars::tempo_dialog(a.h, a.score_end(), bar)?; return self.ask(d) };
        let field = |k: usize| t.get(k).copied().unwrap_or("");
        let Some(t) = bars::tempo_input(a.h, bar, &format!("{},{}", field(0), field(1)))? else { return self.problem(bars::TEMPO_PROBLEM) };
        self.guarded(|d| {
            let w = project::set_tempo_beat(d.desk.act().h, Num::F(t.start), t.store)?;
            d.on_tempo_map_with(&format!("tempo {}", project::lua_tostring(t.qpm)), &mut |d| { d.desk.act().write(&w); Ok(()) }, &mut |h| tempo::set_tempo(h, bar as i32, t.qpm.f()))
        })?;
        Ok(true)
    }

    /// these acts by their names (None: another's)
    pub(crate) fn bar_act(&mut self, act: &str, op: &Value) -> Option<Result<bool, String>> {
        Some((|| match act {
            "clef" => self.clef(need(op, "staff")?.max(0) as usize, need(op, "tick")?, text(op, "clef")).map(Some),
            "move_clef" => self.move_selected_clef(need(op, "dir")?).map(Some),
            "ottava" => self.ottava(need(op, "dir")?.clamp(-2, 2)).map(Some),
            "key" => self.key("key signature", need(op, "m")?, int(op, "fifths")).map(Some),
            "time_signature" => self.time_act(op).map(Some),
            "tempo" => self.tempo_act(op).map(Some),
            _ => Ok(None),
        })().transpose()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn where_a_clef_goes() {
        let notes = [0, 480, 960, 960, 1920];
        let go = |at, dir| next_note(notes.into_iter(), at, dir);
        assert_eq!((go(960, 1), go(960, -1), go(700, 1)), (Some(1920), Some(480), Some(960)));
        assert_eq!((go(1920, 1), go(480, -1)), (None, None), "nothing after it; not to the very start");
    }

    #[test]
    fn what_was_typed() {
        assert_eq!(typed(&json!({ "typed": ["q.", "60"] })), Some(vec!["q.", "60"]));
        assert_eq!(typed(&json!({ "m": 3 })), None);
    }
}
