//! A MusicXML file imported: the act. A project without items takes the file's tempo
//! map, time signatures, keys, repeats and credits too; another one keeps its own, the file's notes in its
//! bars. One undo step.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use crate::actions::text;
use crate::desk::Edits;
use crate::editor::Field;
use crate::edits::dynamics::{self, Line};
use crate::edits::{import, tempo};
use crate::musicxml_in::{self, Score};
use crate::theory::{self, TPQ};
use crate::track::Num;
use crate::undo::TRACKS;
use crate::project::lua_tostring;
use crate::model::Measure;
use crate::{project, repeats, time_symbols, unmeasured, writes, xml};

/// a file's name without its folder
fn name_of(path: &str) -> &str { path.rsplit(['/', '\\']).next().unwrap_or(path) }

/// what was left out, for the user
fn left_out(left: &BTreeMap<&'static str, usize>) -> String {
    if left.is_empty() { return String::new() }
    format!(". Left out: {}", left.iter().map(|(k, n)| format!("{k} ({n})")).collect::<Vec<_>>().join(", "))
}

fn qn(t: i64) -> f64 { t as f64 / TPQ as f64 }

impl Edits<'_> {
    fn import_from(&mut self, path: &str) -> Result<bool, String> {
        let name = name_of(path).to_string();
        let read = std::fs::read(path).map_err(|e| e.to_string()).and_then(|b| xml::document(&b)).and_then(|d| musicxml_in::read(&d));
        let mut score = match read { Ok(s) => s, Err(e) => { self.desk.act().ed.say(&format!("{name} can't be imported: {e}.")); return Ok(false) } };
        let a = self.desk.act();
        let fresh = (0..a.h.track_count().unwrap_or(0)).filter_map(|i| a.h.track_at(i)).all(|t| a.h.items(t).is_none_or(|l| l.is_empty()));
        // (its key changes aren't the project's: every note spelled as the file has it)
        if !fresh { score.keys.clear() }
        self.guarded(|d| {
            d.keep_all = true;
            let r = d.undo("import MusicXML", |d| d.import(&score, fresh));
            d.keep_all = false;
            r
        })?;
        let n = score.parts.len();
        let kept = if fresh { "" } else { ". Kept the project's tempo and time signatures" };
        let what = format!("Imported {name}: {n} {}{kept}{}", if n == 1 { "instrument" } else { "instruments" }, left_out(&score.left));
        let a = self.desk.act();
        a.ed.toast(&what);
        Ok(true)
    }

    fn import(&mut self, score: &Score, fresh: bool) -> Result<(), String> {
        if fresh { self.import_map(score)? }
        let lanes = self.desk.lanes_on();
        let mut made = Vec::new();
        self.edit(&[], &[], |h, env, _| { made = import::tracks(h, env, score, lanes)?; Ok(Default::default()) })?;

        // what each track keeps itself
        for m in &made {
            let p = &score.parts[m.part];
            let a = self.desk.act();
            let mut set = |key: &str, v: &str| { a.undo.set_track(a.h, m.track, key, v.as_bytes(), false); };
            if !p.short.is_empty() && p.short != theory::abbreviation(&p.name) && (!m.hand || m.staves[0] == 0) { set("abbr", &p.short) }
            let pitches: Vec<i64> = p.notes.iter().filter(|n| m.staves.contains(&n.staff)).map(|n| n.pitch).collect();
            let info = theory::instrument(if m.hand { "" } else { &p.name }, &pitches);
            let two = m.staves.len() == 2;
            // (percussion on five lines, of several sounds: a drum set)
            let set_of = p.lines > 1 && pitches.iter().any(|x| *x != pitches[0]) || info.clef.as_deref() == Some("drumset");
            let clefs = |s: usize| { let mut l: Vec<_> = p.clefs.iter().filter(|c| c.staff == s).map(|c| (c.tick, if c.what == "percussion" && set_of { "drumset" } else { c.what })).collect(); l.sort_by_key(|c| c.0); l };
            if set_of && !p.drums.is_empty() { set("drum_map", &p.drums.text()) }
            for (k, &s) in m.staves.iter().enumerate() {
                let which = if two { ["_upper", "_lower"][k] } else { "" };
                let list = clefs(s);
                let Some(&(_, first)) = list.first() else { continue };
                let usual = match (two, k) { (true, 0) => Some("treble"), (true, _) => Some("bass"), _ if info.grand => None, _ => info.clef.as_deref() };
                // (a hand's goes by its name)
                if m.hand || usual != Some(first) { set(&format!("clef{which}"), first) }
            }
            if !m.hand {
                if let Some((semis, steps)) = p.transposition {
                    let (semis, steps) = (semis - info.shift, steps - 7 * info.shift / 12);
                    if semis != theory::transposition(&p.name).map_or(0, |t| t.semis) {
                        let plan = writes::set_transposition(Some(semis as f64), Some(steps as f64));
                        self.desk.act().write_track(m.track, &plan);
                    }
                }
            }
            for (k, &s) in m.staves.iter().enumerate() {
                let which = if two { ["_upper", "_lower"][k] } else { "" };
                let mut now = None;
                for (tick, clef) in clefs(s) {
                    if now.replace(clef).is_none_or(|c| c == clef) || matches!(clef, "percussion" | "drumset") { continue }
                    let a = self.desk.act();
                    let plan = writes::set_clef_change(a.h, m.track, &format!("clefs{which}"), tick, Some(clef));
                    self.desk.act().write_track(m.track, &plan);
                }
                for &(t1, t2, _, dir) in p.ottavas.iter().filter(|o| o.2 == s) {
                    let a = self.desk.act();
                    let plan = writes::set_ottava(a.h, m.track, &format!("ottava{which}"), t1, t2, dir);
                    self.desk.act().write_track(m.track, &plan);
                }
            }
            let mut words: Vec<_> = p.lyrics.iter().filter(|l| m.staves.contains(&l.staff)).collect();
            words.sort_by_key(|l| (l.tick, l.verse));
            words.dedup_by_key(|l| (l.tick, l.verse));
            for l in words {
                let a = self.desk.act();
                let plan = writes::set_lyric(a.h, m.track, l.tick as f64, l.verse, l.text.as_bytes(), l.hyphen, l.extend);
                self.desk.act().write_track(m.track, &plan);
            }
        }

        // the dynamics, a keyboard's for all its hands
        for (i, p) in score.parts.iter().enumerate() {
            if p.dynamics.is_empty() && p.hairpins.is_empty() { continue }
            let Some(m) = made.iter().find(|m| m.part == i) else { continue };
            let mut e = dynamics::DynEdit::new(self.desk.act().h, &[(m.track, m.others.clone())]);
            let vel = e.takes.iter().map(|&t| self.desk.follows_velocity(t)).collect();
            e.ctx.follow(vel);
            let mut line: Vec<(i64, Line)> = p.dynamics.iter().filter_map(|d| { let (v, fp) = import::dynamic(&d.what)?; Some((d.tick, Line::Level(v, fp))) }).collect();
            line.sort_by_key(|l| l.0);
            line.dedup_by_key(|l| l.0);
            // (a "cresc." goes on to the next dynamic)
            line.extend(p.hairpins.iter().map(|x| (x.t1, Line::Pin(x.dir, (!x.text).then_some(x.t2), x.text))));
            line.sort_by_key(|l| (l.0, matches!(l.1, Line::Pin(..))));
            line.dedup_by(|b, a| a.0 == b.0 && matches!((a.1, b.1), (Line::Pin(..), Line::Pin(..))));
            self.edit(&e.takes, &e.tracks, |h, env, _| { dynamics::write_line(h, env, &e, 0, &line)?; Ok(Default::default()) })?;
        }
        Ok(())
    }

    /// the project's own things from the file: the tempo map, the time signatures, the keys, the repeats, the credits
    fn import_map(&mut self, score: &Score) -> Result<(), String> {
        let mut sigs: Vec<(f64, i64, i64)> = Vec::new();
        for b in &score.bars { if sigs.last().is_none_or(|s| (s.1, s.2) != (b.num, b.den)) { sigs.push((qn(b.start), b.num, b.den)) } }
        let tempos: Vec<_> = score.tempos.iter().map(|t| (qn(t.tick), t.qpm, t.ramp)).collect();
        self.edit(&[], &[], |h, _, _| {
            tempo::write_map(h, &sigs, &tempos)?;
            let mut to = f64::MIN;
            for &(a, b) in &score.fermatas {
                if qn(a) < to { continue }
                to = qn(b);
                tempo::mark(h, &json!({ "kind": "fermata", "q1": qn(a), "q2": qn(b), "factor": 1.5 }))?;
            }
            for t in score.parts.iter().flat_map(|p| &p.texts).filter(|t| t.what.1 == "rubato") { tempo::mark(h, &json!({ "kind": "rubato", "q1": qn(t.tick) }))?; }
            Ok(Default::default())
        })?;
        let mut a = self.desk.act();
        a.undo.touch(TRACKS);
        // (a beat that isn't the time signature's own)
        for t in &score.tempos {
            let Some(beat) = t.beat else { continue };
            let w = project::set_tempo_beat(a.h, Num::F(qn(t.tick)), Some(Num::F(beat)))?;
            a.write(&w);
        }
        a.write_one("keys", score.keys.iter().map(|k| format!("{}:{}", k.0, k.1)).collect::<Vec<_>>().join(";").as_bytes());
        let breaks: Vec<_> = score.breaks.iter().map(|(m, k)| (Num::I(*m as i64), k.as_bytes().to_vec())).collect();
        let w = project::set_breaks(a.h, &breaks, None);
        a.write(&w);
        a.write_one(repeats::KEY, repeats::write(&score.repeats).as_bytes());
        let free: Vec<_> = score.bars.iter().filter(|b| b.free).map(|b| unmeasured::Bar { start: qn(b.start), len: qn(b.len), sigs: vec![(b.num, b.den)] }).collect();
        a.write_one(unmeasured::KEY, unmeasured::write(&free).as_bytes());
        let bars: Vec<Measure> = score.bars.iter().map(|b| Measure { start: b.start, len: b.len, num: b.num, den: b.den }).collect();
        let syms: Vec<_> = score.bars.iter().map(|b| b.sym.filter(|_| !b.free)).collect();
        a.write_one(time_symbols::KEY, time_symbols::write(&time_symbols::entries(&bars, &syms)).as_bytes());
        // (the staves' height and the paper, where the file gives them)
        let page = score.paper.map(|p| [("paper_w", p.w), ("paper_h", p.h), ("margin", p.margin)]);
        for (key, v) in score.staff_mm.map(|v| ("staff_mm", v)).into_iter().chain(page.into_iter().flatten()) {
            a.ed.change(key, Field::Num(v))?;
            a.write_one(key, lua_tostring(Num::F(v)).as_bytes());
        }
        for (k, v) in project::CREDITS.iter().zip(&score.credits) { if !v.is_empty() { a.write_one(&format!("credit_{k}"), v.as_bytes()) } }
        if score.parts.iter().any(|p| p.transposition.is_some_and(|t| t.0 % 12 != 0)) { a.write_one("written", b"1") }
        Ok(())
    }

    /// an act of this file's by its name (None: not one of them)
    pub(crate) fn import_act(&mut self, act: &str, op: &Value) -> Option<Result<bool, String>> {
        (act == "import_from").then(|| self.import_from(text(op, "path").unwrap_or("")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_user_is_told() {
        assert_eq!((name_of("/a/b.mxl"), name_of("C:\\a\\b.xml"), name_of("b")), ("b.mxl", "b.xml", "b"));
        assert_eq!(left_out(&BTreeMap::new()), "");
        assert_eq!(left_out(&[("cue notes", 2), ("15ma lines", 1)].into()), ". Left out: 15ma lines (1), cue notes (2)");
    }
}
