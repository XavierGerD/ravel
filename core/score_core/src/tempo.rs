//! The score's measures and tempo markings (were score/source.lua's S.measures and S.tempo_marks:
//! docs/HOSTS.md, phase 3), read from the host's tempo map and the project's stored tempo texts
//! (fermatas, rubato, recorded rubato) and beats. A rebuild reads them itself (reads.rs's `bars`:
//! phase 7 step 3). They fail on a stored number that can't be read where it's computed with, as
//! the Lua's did.

use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use score_host::Host;

use crate::layout::Tempo;
use crate::model::Measure;
use crate::profiles::{self, Value};
use crate::theory::TPQ;
use crate::track::{at, gmatch, run, tonumber, Num};

/// math.floor(x * TPQ + 0.5)
fn ticks(qn: f64) -> i64 { (qn * TPQ as f64 + 0.5).floor() as i64 }
fn float(v: f64, out: &mut String) { profiles::lua(&Value::Float(v), out) }

/// the measures covering [0, end_tick) (the music: its notes and items; at least one), as the
/// host's time map has them. The score ends with the music: Ctrl+Shift+B adds a bar, and note
/// input past the end makes its item longer.
pub fn measures(h: &dyn Host, end_tick: f64) -> Result<Vec<Measure>, String> {
    let mut out: Vec<Measure> = Vec::new();
    for i in 0..=4000 {
        let (qs, qe, num, den) = h.measure(i).ok_or("tempo: no measures from the host")?;
        let (start, stop) = (ticks(qs), ticks(qe));
        if stop <= start || (start as f64 >= end_tick && !out.is_empty()) { break }
        out.push(Measure { start, len: stop - start, num: num as i64, den: den as i64 });
    }
    Ok(out)
}

pub fn measures_lua(list: &[Measure]) -> String {
    let mut out = String::from("return {");
    for m in list { let _ = write!(out, "{{start={},len={},num={},den={}}},", m.start, m.len, m.num, m.den); }
    out.push('}');
    out
}

/// quarter notes per minute at qn (S.qpm_at)
fn qpm_at(h: &dyn Host, qn: f64) -> Result<f64, String> {
    let t1 = h.qn_time(qn).ok_or("tempo: no time map")?;
    let t2 = h.qn_time(qn + 1.0 / 4096.0).ok_or("tempo: no time map")?;
    Ok(60.0 / 4096.0 / (t2 - t1))
}

/// one of the score's own tempo texts (S.tempo_text's): its kind, where it starts and ends (QN),
/// how many times longer (a fermata); a number the Lua's tonumber can't read is None
pub struct TempoText { pub kind: Vec<u8>, pub q1: Option<Num>, pub q2: Option<Num>, pub factor: Option<Num> }

fn num_set(c: u8) -> bool { c.is_ascii_digit() || c == b'.' || c == b'-' }

/// "(%a+):([%d%.%-]+):([%d%.%-]+):([%d%.%-]+)" matched all along the text
pub fn tempo_text(text: &[u8]) -> Vec<TempoText> {
    gmatch(text, |i| {
        let k = run(text, i, |c| c.is_ascii_alphabetic())?;
        if !at(text, k, b':') { return None }
        let a = run(text, k + 1, num_set)?;
        if !at(text, a, b':') { return None }
        let b = run(text, a + 1, num_set)?;
        if !at(text, b, b':') { return None }
        let f = run(text, b + 1, num_set)?;
        Some((f, TempoText { kind: text[i..k].to_vec(), q1: tonumber(&text[k + 1..a]), q2: tonumber(&text[a + 1..b]),
                             factor: tonumber(&text[b + 1..f]) }))
    })
}

/// the beats set by hand (S.tempo_beats): "([%d%.]+):([%d%.]+);" into a Lua table by QN (the
/// later of two at one QN kept; a beat Lua can't read takes its QN's out); fails where the Lua's
/// does (a QN it can't read: a nil key)
pub fn tempo_beats(text: &[u8]) -> Result<Vec<(f64, Num)>, String> {
    let set = |c: u8| c.is_ascii_digit() || c == b'.';
    let pairs = gmatch(text, |i| {
        let a = run(text, i, set)?;
        if !at(text, a, b':') { return None }
        let b = run(text, a + 1, set)?;
        if !at(text, b, b';') { return None }
        Some((b + 1, (tonumber(&text[i..a]), tonumber(&text[a + 1..b]))))
    });
    let mut out: Vec<(f64, Num)> = Vec::new();
    for (q, b) in pairs {
        let q = q.ok_or("tempo: a beat's place isn't a number")?.f();
        let old = out.iter().position(|(k, _)| *k == q);
        match (old, b) {
            (Some(k), Some(b)) => out[k].1 = b,
            (Some(k), None) => { out.remove(k); }
            (None, Some(b)) => out.push((q, b)),
            (None, None) => {}
        }
    }
    Ok(out)
}

/// a tempo marking: "metro" (q = 120: the starting tempo and each marker that changes it), "rit" /
/// "accel" (a gradual change, up to t2), "atempo" (back to the tempo before the last gradual
/// change), "fermata" (t2 the end of the held note), "rubato", "recorded" (up to t2)
pub struct Mark {
    pub tick: i64,
    pub qn: Num,
    pub qpm: Option<f64>,
    pub kind: &'static str,
    pub t2: Option<i64>,
    pub q2: Option<Num>,
    pub factor: Option<Num>,
    pub beat: Option<Num>,
    pub cont: bool,
    pub seq: usize,
}
impl Mark {
    fn new(tick: i64, qn: Num, kind: &'static str) -> Mark {
        Mark { tick, qn, qpm: None, kind, t2: None, q2: None, factor: None, beat: None, cont: false, seq: 0 }
    }
    /// as the layout draws it (a number that isn't finite: none)
    pub fn drawn(&self) -> Tempo {
        let num = |n: Option<Num>| n.map(|n| n.f()).filter(|v| v.is_finite());
        Tempo {
            tick: self.tick as f64,
            beat: num(self.beat),
            qpm: self.qpm.filter(|v| v.is_finite()),
            kind: Some(self.kind.to_string()),
            qn: num(Some(self.qn)),
            t2: self.t2.map(|t| t as f64),
            q2: num(self.q2),
            cont: self.cont.then_some(true),
        }
    }
}

struct Marker { qn: f64, tick: i64, qpm: f64, lin: bool }
struct Recorded { q1: f64, q2: f64, after: f64, before: Option<f64>, done: bool }

/// the tempo markings up to last_tick: the starting tempo and each marker changing it ("metro"),
/// gradual changes ("rit", "accel"), back to the tempo before one ("atempo"), and the stored
/// fermatas, rubato and recorded rubato
pub fn tempo_marks(h: &dyn Host, last_tick: f64) -> Result<Vec<Mark>, String> {
    let markers = h.tempo_markers().ok_or("tempo: no tempo map")?;
    let mut mk = Vec::with_capacity(markers.len());
    for (time, lin) in markers {
        let qn = h.time_qn(time).ok_or("tempo: no time map")?;
        mk.push(Marker { qn, tick: ticks(qn), qpm: qpm_at(h, qn)?, lin });
    }
    let mut first = Mark::new(0, Num::I(0), "metro");
    first.qpm = Some(qpm_at(h, 0.0)?);
    let mut out = vec![first];
    let mut fermata_at: HashMap<usize, f64> = HashMap::new();       // (marker -> its fermata's end)
    let mut recorded: Vec<Recorded> = Vec::new();
    let text = h.project_get("ScoreEditor", "tempo_text").unwrap_or_default();
    for t in tempo_text(text.as_bytes()) {
        let q1 = t.q1.ok_or("tempo: a tempo text's start isn't a number")?;
        let tick = ticks(q1.f());
        let q2 = || t.q2.ok_or("tempo: a tempo text's end isn't a number");
        match t.kind.as_slice() {
            b"fermata" => for (i, m) in mk.iter().enumerate() {
                if (m.qn - q1.f()).abs() < 1e-4 {
                    let q2 = q2()?;
                    fermata_at.insert(i, q2.f());
                    out.push(Mark { t2: Some(ticks(q2.f())), q2: Some(q2), factor: t.factor, ..Mark::new(tick, q1, "fermata") });
                }
            },
            b"rubato" if (tick as f64) < last_tick => out.push(Mark::new(tick, q1, "rubato")),
            b"recorded" if (tick as f64) < last_tick => {
                let q2 = q2()?;
                out.push(Mark { t2: Some(ticks(q2.f())), q2: Some(q2), ..Mark::new(tick, q1, "recorded") });
                let after = qpm_at(h, q2.f())?;
                recorded.push(Recorded { q1: q1.f(), q2: q2.f(), after, before: None, done: false });
                if q1.f() < 1e-6 { out[0].qpm = Some(after) }
            }
            _ => {}
        }
    }
    // (a gradual change cut short by a fermata carries on after it: the Lua's comments)
    let mut cur = out[0].qpm.unwrap_or(0.0);
    let mut ramp_from: Option<f64> = None;
    let mut ramp_end: HashSet<usize> = HashSet::new();
    let mut last_ramp: Option<(f64, f64)> = None;                  // (its end's QN, its direction)
    let mut cont_at: Option<(f64, f64, f64)> = None;               // (q, dir, cut)
    for (i, m) in mk.iter().enumerate() {
        if m.tick as f64 >= last_tick { break }
        let f = fermata_at.get(&i).copied();
        let rsec = recorded.iter().position(|r| m.qn >= r.q1 - 1e-4 && m.qn < r.q2 - 1e-4);
        for r in recorded.iter_mut() {
            if let Some(before) = r.before {
                if !r.done && m.qn >= r.q2 - 1e-4 { cur = before; r.done = true }
            }
        }
        if let Some(k) = rsec {
            let r = &mut recorded[k];
            r.before = Some(r.before.unwrap_or(r.after));
            cur = m.qpm;
        } else if let Some(fq2) = f {
            if let Some((q2, dir)) = last_ramp {
                if m.qn - q2 < 1.0 / 32.0 + 1e-6 && m.qn >= q2 - 1e-6 { cont_at = Some((fq2, dir, cur)) }
            }
        } else {
            let cont = cont_at.is_some_and(|(q, dir, cut)| (m.qn - q).abs() < 1e-4 && (m.lin || (m.qpm - cut) * dir >= -0.05));
            if cont_at.is_some_and(|(q, _, _)| m.qn > q - 1e-4) { cont_at = None }
            if !ramp_end.contains(&i) && !cont && (m.qpm - cur).abs() > 0.05 {
                if ramp_from.is_some_and(|r| (m.qpm - r).abs() < 0.05) {
                    out.push(Mark { qpm: Some(m.qpm), ..Mark::new(m.tick, Num::F(m.qn), "atempo") });
                } else if m.tick == 0 {
                    out[0].qpm = Some(m.qpm);
                } else {
                    out.push(Mark { qpm: Some(m.qpm), ..Mark::new(m.tick, Num::F(m.qn), "metro") });
                }
                ramp_from = None;
            }
            cur = m.qpm;
            if let Some(nxt) = mk.get(i + 1) {
                if m.lin && (nxt.qpm - m.qpm).abs() > 0.05 {
                    let down = nxt.qpm < m.qpm;
                    out.push(Mark { t2: Some(nxt.tick), q2: Some(Num::F(nxt.qn)), qpm: Some(m.qpm), cont,
                                    ..Mark::new(m.tick, Num::F(m.qn), if down { "rit" } else { "accel" }) });
                    ramp_from = Some(ramp_from.unwrap_or(m.qpm));
                    ramp_end.insert(i + 1);
                    last_ramp = Some((nxt.qn, if down { -1.0 } else { 1.0 }));
                }
            }
        }
    }
    let beats = tempo_beats(h.project_get("ScoreEditor", "tempo_beats").unwrap_or_default().as_bytes())?;
    for e in out.iter_mut() {
        if e.kind == "metro" {
            let qn = e.qn.f();
            e.beat = beats.iter().find(|(q, _)| (q - qn).abs() < 1e-4).map(|&(_, b)| b);
        }
    }
    for (k, e) in out.iter_mut().enumerate() { e.seq = k + 1 }
    out.sort_by_key(|e| e.tick);                                    // (stable: by seq at one tick)
    Ok(out)
}

pub fn marks_lua(list: &[Mark]) -> String {
    let mut out = String::from("return {");
    for m in list {
        let _ = write!(out, "{{tick={},qn=", m.tick);
        m.qn.lua(&mut out);
        if let Some(v) = m.qpm { out.push_str(",qpm="); float(v, &mut out) }
        let _ = write!(out, ",kind=\"{}\"", m.kind);
        if let Some(v) = m.t2 { let _ = write!(out, ",t2={v}"); }
        for (k, v) in [("q2", m.q2), ("factor", m.factor), ("beat", m.beat)] {
            if let Some(v) = v { let _ = write!(out, ",{k}="); v.lua(&mut out) }
        }
        if m.cont { out.push_str(",cont=true") }
        let _ = write!(out, ",seq={}}},", m.seq);
    }
    out.push('}');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_marking_as_the_layout_draws_it() {
        let m = Mark { qpm: Some(90.0), t2: Some(3840), q2: Some(Num::I(4)), cont: true, ..Mark::new(960, Num::F(1.0), "rit") };
        assert_eq!(m.drawn(), Tempo { tick: 960.0, beat: None, qpm: Some(90.0), kind: Some("rit".into()), qn: Some(1.0),
                                      t2: Some(3840.0), q2: Some(4.0), cont: Some(true) });
        let m = Mark { qpm: Some(f64::INFINITY), beat: Some(Num::F(1.5)), ..Mark::new(0, Num::I(0), "metro") };
        assert_eq!((m.drawn().qpm, m.drawn().beat, m.drawn().cont), (None, Some(1.5), None));
    }

    #[test]
    fn stored_texts_read_as_the_lua_patterns_do() {
        let t = tempo_text(b"fermata:4.000000:5.000000:2.0000;x rubato:1:2:3; bad:1:2; recorded:-:1:1;");
        assert_eq!(t.len(), 3);
        assert_eq!(t[0].kind, b"fermata");
        assert_eq!(t[0].q1, Some(Num::F(4.0)));
        assert_eq!(t[1].q1, Some(Num::I(1)), "integers kept apart");
        assert!(t[2].q1.is_none(), "'-' isn't a number");
        let b = tempo_beats(b"1.000000:1.5000;2:3;1:2;3:.;").unwrap();
        assert_eq!(b, vec![(1.0, Num::I(2)), (2.0, Num::I(3))], "the later at one place; an unreadable beat takes its place out");
        assert!(tempo_beats(b".:1;").is_err(), "a place that isn't a number fails, as the Lua's nil key does");
    }
}
