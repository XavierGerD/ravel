//! The tempo edits (docs/HOSTS.md, phase 4, group 4; was edit.lua's E.tempo_ramp, E.tempo_from,
//! E.fermata, E.apply_rubato, E.remove_tempo_mark, E.set_tempo and E.set_time_signature), run by
//! bar_acts.rs, tempo_acts.rs and deletes.rs.
//!
//! Their plans (`build`): the markers to put in the tempo map from QN q on, sorted, and the end of a
//! gradual change kept before them, worked out from the markers there are and the tempos the map has
//! at a few places.
//!
//! And the whole of them on the host (`rewrite`, `set_tempo`, `set_time_signature`): the map read, the
//! old markers taken out, the new ones placed (secant steps on the time map, as REAPER keeps markers
//! in seconds) and every MIDI item put back on its beats. Nothing of them can run dry (each placing
//! reads the map the one before left). The tempo text and a recorded rubato's saved markers are
//! written with them (`mark`).

use score_host::{Host, ItemId};

use crate::util::lua_sort;

/// a gradual change cut short by a new marker ends this far before it (EPS_QN)
const EPS_QN: f64 = 1.0 / 64.0;

/// a marker of the tempo map: where it is and what it sets
#[derive(Clone, Debug)]
struct Marker {
    qn: f64,
    qpm: f64,
    lin: bool,
    num: f64,
    den: f64,
    flag: Option<f64>,
    basis: Option<f64>,
    bpm: Option<f64>,
    follows: bool,
}
impl Marker {
    fn at(qn: f64, qpm: f64) -> Marker {
        Marker { qn, qpm, lin: false, num: 0.0, den: 0.0, flag: None, basis: None, bpm: None, follows: false }
    }
    /// sig_of: the marker's time signature carried over to `into`
    fn sig_to(&self, into: &mut Marker) {
        into.num = self.num;
        into.den = self.den;
        into.flag = self.flag;
        into.basis = self.basis;
    }
}

fn same(a: f64, b: f64) -> bool { (a - b).abs() < 1e-6 }

fn num(op: &serde_json::Value, k: &str) -> Result<f64, String> {
    op.get(k).and_then(|v| v.as_f64()).ok_or_else(|| format!("edits: the tempo edit's {k}"))
}

/// E.tempo_ramp's build: from q1 the tempo changes gradually, reaching qpm2 at q2 (a time
/// signature on the way keeps the change going through it)
fn ramp(old: Vec<Marker>, q1: f64, q2: f64, qpm2: f64, a: f64) -> Vec<Marker> {
    let mut start = Marker { lin: true, ..Marker::at(q1, a) };
    let mut stop = Marker::at(q2, qpm2);
    let mut rest = Vec::new();
    for mk in old {
        if same(mk.qn, q1) { mk.sig_to(&mut start) }
        else if mk.qn < q2 {
            if mk.num > 0.0 {
                let mut m = Marker { lin: true, ..Marker::at(mk.qn, a + (qpm2 - a) * (mk.qn - q1) / (q2 - q1)) };
                mk.sig_to(&mut m);
                rest.push(m);
            }
        } else if same(mk.qn, q2) { mk.sig_to(&mut stop); stop.lin = mk.lin }
        else { rest.push(mk) }
    }
    let mut new = vec![start];
    new.extend(rest);
    new.push(stop);
    new
}

/// E.tempo_from's build: a tempo of qpm from q
fn from(old: Vec<Marker>, q: f64, qpm: f64) -> Vec<Marker> {
    let mut here = Marker::at(q, qpm);
    let mut new = Vec::new();
    for mk in old {
        if same(mk.qn, q) { mk.sig_to(&mut here) } else { new.push(mk) }
    }
    new.push(here);
    new
}

/// E.fermata's build: the notes from q1 to q2 last factor times as long (a fermata there already,
/// `base`: its slowing goes); at q2 the tempo comes back (inside a gradual change too)
fn fermata(old: Vec<Marker>, q1: f64, q2: f64, factor: f64, base: f64, at1: f64, at2: f64, ramp_at2: bool) -> Vec<Marker> {
    let mut first = Marker::at(q1, at1 * base / factor);
    let mut back = Marker { lin: ramp_at2, ..Marker::at(q2, at2) };
    let mut rest = Vec::new();
    for mk in old {
        if same(mk.qn, q1) { mk.sig_to(&mut first) }
        else if mk.qn < q2 {
            if mk.num > 0.0 {
                let mut m = Marker::at(mk.qn, mk.qpm * base / factor);
                mk.sig_to(&mut m);
                rest.push(m);
            }
        } else if same(mk.qn, q2) { back = mk }
        else { rest.push(mk) }
    }
    let mut new = vec![first];
    new.extend(rest);
    new.push(back);
    new
}

/// E.apply_rubato's build: from q1 to q2 the tempo follows the points (qn, qpm); at q2 the tempo the
/// music had there comes back; time signatures inside stay, at the rubato's tempo
fn rubato(old: Vec<Marker>, q2: f64, points: &[(f64, f64)], at2: f64) -> Result<Vec<Marker>, String> {
    let first_qpm = points.first().ok_or("edits: a recorded rubato without points")?.1;
    let (mut new, mut back, mut sigs) = (Vec::new(), Marker::at(q2, at2), Vec::new());
    for mk in old {
        if mk.qn < q2 - 1e-6 {
            if mk.num > 0.0 { sigs.push(mk) }
        } else if same(mk.qn, q2) {
            back = mk;
            back.follows = false;                         // (its own tempo, the one after the section)
        } else { new.push(mk) }
    }
    for &(qn, qpm) in points {
        if qn < q2 - 1e-6 { new.push(Marker::at(qn, qpm)) }
    }
    for mk in sigs {
        let mut qpm = first_qpm;
        for &(pq, pqpm) in points { if pq <= mk.qn + 1e-6 { qpm = pqpm } }
        match new.iter().rposition(|m| same(m.qn, mk.qn)) {
            Some(i) => mk.sig_to(&mut new[i]),
            None => {
                let mut m = Marker::at(mk.qn, qpm);
                mk.sig_to(&mut m);
                new.push(m);
            }
        }
    }
    new.push(back);
    Ok(new)
}

/// E.remove_tempo_mark's build for a recorded rubato: the markers it replaced (`saved`, as
/// apply_rubato kept them: "qn,qpm,lin,num,den;...") back, the ones after it kept
fn restore(old: Vec<Marker>, stop: f64, saved: &str) -> Vec<Marker> {
    let mut new: Vec<Marker> = old.into_iter().filter(|mk| mk.qn > stop + 1e-6).collect();
    for rec in saved.split(';').filter(|r| !r.is_empty()) {
        // ("^([%d%.%-]+),([%d%.]+),(%d),(%d+),(%d+)$")
        let f: Vec<&str> = rec.split(',').collect();
        let ok = f.len() == 5
            && !f[0].is_empty() && f[0].bytes().all(|c| c.is_ascii_digit() || c == b'.' || c == b'-')
            && !f[1].is_empty() && f[1].bytes().all(|c| c.is_ascii_digit() || c == b'.')
            && f[2].len() == 1 && f[2].bytes().all(|c| c.is_ascii_digit())
            && f[3..].iter().all(|x| !x.is_empty() && x.bytes().all(|c| c.is_ascii_digit()));
        if !ok { continue }
        // (a field that isn't a number: no marker)
        let (Ok(qn), Ok(qpm)) = (f[0].parse::<f64>(), f[1].parse::<f64>()) else { continue };
        let (Ok(num), Ok(den)) = (f[3].parse::<f64>(), f[4].parse::<f64>()) else { continue };
        new.push(Marker { lin: f[2] == "1", num, den, ..Marker::at(qn, qpm) });
    }
    new
}

/// E.remove_tempo_mark's build for a rit., accel., fermata, tempo or change of tempo from q1 (to q2)
fn remove(old: Vec<Marker>, kind: &str, q1: f64, q2: Option<f64>, factor: f64, before: f64) -> Vec<Marker> {
    let mut start_qpm = before;
    for mk in &old { if same(mk.qn, q1) { start_qpm = mk.qpm } }
    let mut new = Vec::new();
    for mut mk in old {
        let start = same(mk.qn, q1);
        let stop = q2.is_some_and(|q2| same(mk.qn, q2));
        let inside = q2.is_some_and(|q2| mk.qn > q1 && mk.qn < q2) && !stop;
        let mut keep = mk.num > 0.0;
        match kind {
            "rit" | "accel" => {                          // (the gradual change goes: the tempo it started from)
                if start {
                    mk.lin = false;
                    keep = keep || (mk.qpm - before).abs() > 0.05;
                } else if inside || stop {
                    (mk.qpm, mk.bpm, mk.follows) = (start_qpm, None, false);
                    if inside { mk.lin = false }
                    keep = keep || (stop && mk.lin);
                } else { keep = true }
            }
            "fermata" => {
                if start || inside {
                    (mk.qpm, mk.bpm, mk.follows) = (mk.qpm * factor, None, false);
                    keep = keep || (start && mk.lin);
                } else if stop { keep = keep || mk.lin || (mk.qpm - before).abs() > 0.05 }
                else { keep = true }
            }
            _ => {                                        // (a tempo, or a change of tempo)
                if start {
                    (mk.qpm, mk.bpm, mk.follows) = (before, None, false);
                    keep = keep || mk.lin;
                } else { keep = true }
            }
        }
        if keep { new.push(mk) }
    }
    new
}

/// the time signatures from q1 to q2 as given (sigs: each its QN, over what), the one after going on (after),
/// unless it sets its own; the tempos as they are. tempo: the map's at a place, going on changing from there
fn signatures(old: Vec<Marker>, q1: f64, q2: f64, sigs: &[(f64, f64, f64)], after: (f64, f64), tempo: &dyn Fn(f64) -> Result<(f64, bool), String>) -> Result<Vec<Marker>, String> {
    let mut new = Vec::new();
    for mut mk in old {
        if mk.qn < q2 - 1e-6 && mk.num > 0.0 {
            (mk.num, mk.den, mk.flag, mk.basis) = (0.0, 0.0, None, None);
            if mk.follows && !mk.lin { continue }           // (it was there for its time signature alone)
        }
        new.push(mk);
    }
    for &(q, num, den) in sigs.iter().chain([&(q2, after.0, after.1)]) {
        let i = match new.iter().position(|m| same(m.qn, q)) {
            Some(i) if same(q, q2) && new[i].num > 0.0 => continue,
            Some(i) => i,
            None => {
                let (qpm, lin) = tempo(q)?;
                new.push(Marker { lin, follows: !lin && q > q1 + 1e-6, ..Marker::at(q, qpm) });
                new.len() - 1
            }
        };
        (new[i].num, new[i].den) = (num, den);
    }
    Ok(new)
}

/// the tempos the map has where a build reads them (rewrite_tempo's `at`): at q1, at q2 (None: no
/// q2), just before q1; and EPS_QN before a place (the first new marker)
struct At<'a> {
    q1: f64,
    q2: Option<f64>,
    before: f64,
    eps: &'a dyn Fn(f64) -> Result<f64, String>,
}

/// rewrite_tempo's plan: the build of `op` from q on, on the markers there are (`all`, in order),
/// sorted, a gradual change from before q that ran past the first new marker kept up to just
/// before it
fn build(op: &serde_json::Value, q: f64, all: &[Marker], at: &At) -> Result<Vec<Marker>, String> {
    let at_q2 = || at.q2.ok_or_else(|| "edits: the tempo at q2".to_string());
    let (mut old, mut prev) = (Vec::new(), None);
    for mk in all {
        if mk.qn >= q - 1e-6 { old.push(mk.clone()) } else { prev = Some(mk.clone()) }
    }
    let first_old = old.first().map(|m| m.qn);
    let kind = op.get("kind").and_then(|v| v.as_str()).unwrap_or("");
    let mut new = match kind {
        "ramp" => ramp(old, num(op, "q1")?, num(op, "q2")?, num(op, "qpm2")?, at.q1),
        "from" => from(old, q, num(op, "qpm")?),
        "fermata" => {
            let q2 = num(op, "q2")?;
            // (in_ramp(q2): inside a gradual change of the map as it is)
            let (mut before, mut after) = (None, None);
            for mk in all {
                if mk.qn < q2 - 1e-6 { before = Some(mk) } else if mk.qn > q2 + 1e-6 && after.is_none() { after = Some(mk) }
            }
            let in_ramp = before.is_some_and(|b| b.lin) && after.is_some();
            fermata(old, num(op, "q1")?, q2, num(op, "factor")?, num(op, "base")?, at.q1, at_q2()?, in_ramp)
        }
        "rubato" => {
            let points: Vec<(f64, f64)> = op.get("points").and_then(|v| v.as_array()).map(|a| {
                a.iter().filter_map(|p| Some((p.get("qn")?.as_f64()?, p.get("qpm")?.as_f64()?))).collect()
            }).unwrap_or_default();
            rubato(old, num(op, "q2")?, &points, at_q2()?)?
        }
        "signatures" => {
            let list = |k: &str| op.get(k).and_then(|v| v.as_array()).cloned().unwrap_or_default();
            let n = |v: &serde_json::Value, k: usize| v.get(k).and_then(|x| x.as_f64()).unwrap_or(4.0);
            let sigs: Vec<(f64, f64, f64)> = list("sigs").iter().map(|s| (n(s, 0), n(s, 1), n(s, 2))).collect();
            let after = op.get("after").map_or((4.0, 4.0), |v| (n(v, 0), n(v, 1)));
            let tempo = |q: f64| -> Result<(f64, bool), String> {
                let (before, next) = (all.iter().rfind(|m| m.qn < q - 1e-6), all.iter().any(|m| m.qn > q + 1e-6));
                Ok(((at.eps)(q + EPS_QN)?, before.is_some_and(|b| b.lin) && next))
            };
            signatures(old, num(op, "q1")?, num(op, "q2")?, &sigs, after, &tempo)?
        }
        "restore" => restore(old, num(op, "stop")?, op.get("saved").and_then(|v| v.as_str()).unwrap_or("")),
        "remove" => remove(old, op.get("mark").and_then(|v| v.as_str()).unwrap_or(""), num(op, "q1")?,
                           op.get("q2").and_then(|v| v.as_f64()), op.get("factor").and_then(|v| v.as_f64()).unwrap_or(1.0),
                           at.before),
        _ => return Err(format!("edits: no tempo edit {kind}")),
    };
    lua_sort(&mut new, |a, b| a.qn < b.qn);
    // (a gradual change from before q that ran past the first new marker keeps its course up to
    // just before it)
    if let (Some(prev), Some(first), Some(fo)) = (&prev, new.first(), first_old) {
        if prev.lin && first.qn < fo - 1e-6 && first.qn - EPS_QN > prev.qn + 1e-6 {
            let was = (at.eps)(first.qn)?;
            if (was - first.qpm).abs() > 0.01 { new.insert(0, Marker::at(first.qn - EPS_QN, was)) }
        }
    }
    Ok(new)
}

// ---- the tempo map on the host: read, the markers placed, the items kept on their beats ----

const NO_MAP: &str = "edits: no tempo map";

/// E.qpm_at: quarter notes per minute at QN qn (REAPER's bpm may count another beat)
pub(crate) fn qpm_at(h: &dyn Host, qn: f64) -> Result<f64, String> {
    let t1 = h.qn_time(qn).ok_or(NO_MAP)?;
    let t2 = h.qn_time(qn + 1.0 / 4096.0).ok_or(NO_MAP)?;
    Ok(60.0 / 4096.0 / (t2 - t1))
}

/// edit.lua's marker(i): where it is (seconds and QN), its bpm, its time signature where it sets
/// one (else 0), whether a gradual change starts there, its flags (None: the host has none)
struct Read {
    time: f64,
    qn: f64,
    bpm: f64,
    num: f64,
    den: f64,
    lin: bool,
    flag: Option<f64>,
}
fn marker(h: &dyn Host, i: i32) -> Result<Read, String> {
    let m = h.tempo_marker(i).ok_or("edits: no tempo marker there")?;
    let flag = h.tempo_flag(i, None);
    // (the Lua's `flag and (flag & 1 == 1) or (num or 0) > 0`)
    let sig = flag.is_some_and(|f| f & 1 == 1) || m.num > 0;
    Ok(Read {
        time: m.time,
        qn: h.time_qn(m.time).ok_or(NO_MAP)?,
        bpm: m.bpm,
        num: if sig { m.num as f64 } else { 0.0 },
        den: if sig { m.den as f64 } else { 0.0 },
        lin: m.lin,
        flag: flag.map(f64::from),
    })
}

/// all_markers(): every marker as marker() reads it, with its beat basis and the tempo after it; one
/// that changes nothing (a time signature's, not a gradual change's end) `follows`: put back after
/// an edit before it, it takes the tempo the music then has there
fn all_markers(h: &dyn Host) -> Result<Vec<Marker>, String> {
    let mut out: Vec<Marker> = Vec::new();
    for i in 0..h.tempo_count().ok_or(NO_MAP)? {
        let r = marker(h, i)?;
        let qpm = qpm_at(h, r.qn)?;
        let prev_lin = out.last().is_some_and(|p| p.lin);
        let follows = r.qn > 1e-6 && !prev_lin && (qpm - qpm_at(h, r.qn - 2.0 / 4096.0)?).abs() < 0.01;
        out.push(Marker { qn: r.qn, qpm, lin: r.lin, num: r.num, den: r.den, flag: r.flag, basis: h.tempo_basis(i, None),
                          bpm: Some(r.bpm), follows });
    }
    Ok(out)
}

/// marker_at_measure(): the marker at the start of measure m (from 0)
fn marker_at_measure(h: &dyn Host, m: i32) -> Result<Option<i32>, String> {
    let (qs, ..) = h.measure(m).ok_or(NO_MAP)?;
    for i in 0..h.tempo_count().ok_or(NO_MAP)? {
        if (marker(h, i)?.qn - qs).abs() < 1e-6 { return Ok(Some(i)) }
    }
    Ok(None)
}

/// item_beats(): every MIDI item and the QN span it covers, track by track
fn item_beats(h: &dyn Host) -> Result<Vec<(ItemId, f64, f64)>, String> {
    let mut out = Vec::new();
    for t in 0..h.track_count().ok_or("edits: no tracks")? {
        let Some(track) = h.track_at(t) else { continue };
        for it in h.items(track).ok_or("edits: no items")? {
            if !it.take.is_some_and(|(_, midi)| midi) { continue }
            out.push((it.id, h.time_qn(it.pos).ok_or(NO_MAP)?, h.time_qn(it.pos + it.len).ok_or(NO_MAP)?));
        }
    }
    Ok(out)
}

/// restore_items(): the items back on their beats
fn restore_items(h: &dyn Host, items: &[(ItemId, f64, f64)]) -> Result<(), String> {
    for &(item, q1, q2) in items {
        let (s, e) = (h.qn_time(q1).ok_or(NO_MAP)?, h.qn_time(q2).ok_or(NO_MAP)?);
        h.item_set(item, "D_POSITION", s);
        h.item_set(item, "D_LENGTH", e - s);
    }
    h.update_timeline();
    Ok(())
}

/// the markers past QN q (at_too: from q on) taken out, the last first
fn delete_from(h: &dyn Host, q: f64, at_too: bool) -> Result<(), String> {
    let n = h.tempo_count().ok_or(NO_MAP)?;
    for i in (0..n).rev() {
        let qn = marker(h, i)?.qn;
        if (at_too && qn >= q - 1e-6) || (!at_too && qn > q + 1e-6) { h.tempo_delete(i); }
    }
    Ok(())
}

/// place_marker(): a marker put in at its beat (REAPER anchors markers in seconds, and a gradual
/// change before it moves where its beat falls: its time found by secant steps on the time map; its
/// bpm, which may count another beat than the quarter, by measuring). In order: the ones before it
/// are in place already.
fn place(h: &dyn Host, mk: &Marker) -> Result<(), String> {
    let (num, den, lin) = (mk.num as i32, mk.den as i32, mk.lin);
    let (mut qpm, mut bpm_of) = (mk.qpm, mk.bpm);
    if mk.follows { (qpm, bpm_of) = (qpm_at(h, mk.qn - 2.0 / 4096.0)?, None) }
    let mut bpm = bpm_of.unwrap_or(qpm);
    let mut t = h.qn_time(mk.qn).ok_or(NO_MAP)?;
    h.tempo_set(-1, t, -1, -1.0, bpm, num, den, lin);
    let idx = h.tempo_find(t + 1e-9).ok_or(NO_MAP)?;
    let flag = mk.flag.map(|f| f as i32);
    if let Some(f) = flag { h.tempo_flag(idx, Some(f)); }
    if let Some(b) = mk.basis.filter(|&b| b > 0.0) { h.tempo_basis(idx, Some(b)); }
    let set = |t: f64, bpm: f64| {
        h.tempo_set(idx, t, -1, -1.0, bpm, num, den, lin);
        if let Some(f) = flag { h.tempo_flag(idx, Some(f)); }
    };
    let actual = qpm_at(h, h.time_qn(t).ok_or(NO_MAP)?)?;
    if (actual - qpm).abs() > 1e-6 { bpm = bpm * qpm / actual; set(t, bpm) }
    let mut last: Option<(f64, f64)> = None;
    for _ in 0..30 {
        let err = h.time_qn(t).ok_or(NO_MAP)? - mk.qn;
        if err.abs() < 1e-9 { break }
        let nt = match last {
            Some((pt, perr)) if err != perr => t - err * (t - pt) / (err - perr),
            _ => t - err * 60.0 / qpm,
        };
        last = Some((t, err));
        t = nt;
        set(t, bpm);
    }
    Ok(())
}

/// The whole of a tempo edit `op` ("q", its build in "kind" and the build's arguments) on the host:
/// the map and the items read, the markers from q on taken out, the plan's placed, the items put back
/// on their beats
pub fn rewrite(h: &dyn Host, op: &serde_json::Value) -> Result<super::Out, String> {
    let q = num(op, "q")?;
    let items = item_beats(h)?;
    let all = all_markers(h)?;
    let q1 = op.get("q1").and_then(|v| v.as_f64()).unwrap_or(q);
    let q2 = match op.get("q2").and_then(|v| v.as_f64()) { Some(x) => Some(qpm_at(h, x)?), None => None };
    let eps = |x: f64| qpm_at(h, x - EPS_QN);
    let at = At { q1: qpm_at(h, q1)?, q2, before: qpm_at(h, q1 - 2.0 / 4096.0)?, eps: &eps };
    let new = build(op, q, &all, &at)?;
    delete_from(h, q, true)?;
    for mk in &new { place(h, mk)? }
    restore_items(h, &items)?;
    Ok(super::Out::default())
}

/// A whole tempo map in place of the project's (an import's): time signatures (where from, in QN) and tempos
/// (from where, how many quarter notes a minute, whether it goes gradually to the next one), each in order
pub(crate) fn write_map(h: &dyn Host, sigs: &[(f64, i64, i64)], tempos: &[(f64, f64, bool)]) -> Result<(), String> {
    let mut list: Vec<Marker> = tempos.iter().map(|&(q, qpm, lin)| Marker { lin, ..Marker::at(q, qpm) }).collect();
    if list.first().is_none_or(|m| m.qn > 1e-6) { list.insert(0, Marker::at(0.0, 120.0)) }
    for &(q, num, den) in sigs {
        let i = list.partition_point(|m| m.qn < q - 1e-6);
        if !list.get(i).is_some_and(|m| same(m.qn, q)) {
            // (in the middle of a gradual change: it goes on through it)
            let m = match (&list[i - 1], list.get(i)) {
                (a, Some(b)) if a.lin => Marker { lin: true, ..Marker::at(q, a.qpm + (b.qpm - a.qpm) * (q - a.qn) / (b.qn - a.qn)) },
                (a, _) => Marker::at(q, a.qpm),
            };
            list.insert(i, m);
        }
        (list[i].num, list[i].den) = (num as f64, den as f64);
    }
    delete_from(h, 0.0, true)?;
    for m in &list { place(h, m)? }
    h.update_timeline();
    Ok(())
}

// ---- the tempo markings (E.fermata, E.rubato, E.apply_rubato, E.remove_tempo_mark) ----

/// the project's section the score's data is kept in
const SECTION: &str = "ScoreEditor";

/// a tempo text as S.set_tempo_text takes it (kind, q1, q2, factor)
type Text = (Vec<u8>, f64, Option<f64>, Option<f64>);

/// take_text(): the score's tempo texts (S.tempo_text) without the one of `kind` at q1, and that one
fn take_text(h: &dyn Host, kind: &str, q1: f64) -> (Vec<Text>, Option<Text>) {
    let (mut keep, mut found) = (Vec::new(), None);
    for t in crate::project::tempo_text(h) {
        let Some(tq1) = t.q1.map(|n| n.f()) else { continue };   // (one without a place: not written back)
        let x = (t.kind, tq1, t.q2.map(|n| n.f()), t.factor.map(|n| n.f()));
        if x.0 == kind.as_bytes() && (tq1 - q1).abs() < 1e-4 { found = Some(x) } else { keep.push(x) }
    }
    (keep, found)
}
/// S.set_tempo_text: the texts written (staged: the edit makes the project's writes)
fn put_text(h: &dyn Host, list: &[Text]) {
    for (k, v) in crate::project::set_tempo_text(list) { h.project_set_bytes(SECTION, &k, &v); }
}
/// rubato_key(): where the markers a recorded rubato from q1 replaced are kept
fn rubato_key(q1: f64) -> String { format!("rubato_old_{}", crate::project::c_f(q1, 4)) }

/// A tempo marking ("kind": "fermata" q1, q2, factor; "rubato" q1 (text only);
/// "recorded" q1, q2, points [{qn, qpm}...]; "remove" mark, q1, q2), on the host: the score's tempo
/// text and a recorded rubato's saved markers (project writes, made by the edit), the tempo map
/// rewritten from q1 (`rewrite`).
pub fn mark(h: &dyn Host, op: &serde_json::Value) -> Result<super::Out, String> {
    use serde_json::json;
    let q1 = num(op, "q1")?;
    let q2 = op.get("q2").and_then(|v| v.as_f64());
    match op.get("kind").and_then(|v| v.as_str()).unwrap_or("") {
        "fermata" => {
            let (q2, factor) = (num(op, "q2")?, num(op, "factor")?);
            let (mut list, was) = take_text(h, "fermata", q1);
            let base = was.and_then(|w| w.3).unwrap_or(1.0);    // (a fermata there already: its slowing goes)
            list.push((b"fermata".to_vec(), q1, Some(q2), Some(factor)));
            put_text(h, &list);
            rewrite(h, &json!({ "q": q1, "kind": "fermata", "q1": q1, "q2": q2, "factor": factor, "base": base }))
        }
        "rubato" => {
            let (mut list, _) = take_text(h, "rubato", q1);
            list.push((b"rubato".to_vec(), q1, Some(q1), Some(1.0)));
            put_text(h, &list);
            Ok(super::Out::default())
        }
        "recorded" => {
            let q2 = num(op, "q2")?;
            let (mut list, was) = take_text(h, "recorded", q1);
            if was.is_none() {                               // (once: another take over the same bars keeps the first ones)
                let saved: Vec<String> = all_markers(h)?.iter().filter(|mk| mk.qn >= q1 - 1e-6 && mk.qn <= q2 + 1e-6).map(|mk| {
                    use crate::project::c_f;
                    format!("{},{},{},{},{}", c_f(mk.qn, 6), c_f(mk.qpm, 6), mk.lin as i32, mk.num as i64, mk.den as i64)
                }).collect();
                h.project_set_bytes(SECTION, &rubato_key(q1), saved.join(";").as_bytes());
            }
            list.push((b"recorded".to_vec(), q1, Some(q2), Some(1.0)));
            put_text(h, &list);
            let points = op.get("points").cloned().unwrap_or(json!([]));
            rewrite(h, &json!({ "q": q1, "kind": "rubato", "q1": q1, "q2": q2, "points": points }))
        }
        "remove" => {
            let mark = op.get("mark").and_then(|v| v.as_str()).unwrap_or("");
            if mark == "recorded" {                          // (the tempo map it replaced comes back)
                let (list, was) = take_text(h, "recorded", q1);
                put_text(h, &list);
                let stop = was.and_then(|w| w.2).or(q2).unwrap_or(q1);
                let key = rubato_key(q1);
                let saved = h.project_get(SECTION, &key).unwrap_or_default();
                h.project_set_bytes(SECTION, &key, b"");
                return rewrite(h, &json!({ "q": q1, "kind": "restore", "stop": stop, "saved": saved }))
            }
            let (mut factor, mut q2) = (Some(1.0), q2);
            if mark == "fermata" || mark == "rubato" {
                let (list, was) = take_text(h, mark, q1);
                put_text(h, &list);
                let Some(was) = was.filter(|_| mark == "fermata") else { return Ok(super::Out::default()) };
                (factor, q2) = (was.3, was.2);
            }
            rewrite(h, &json!({ "q": q1, "kind": "remove", "mark": mark, "q1": q1, "q2": q2, "factor": factor }))
        }
        k => Err(format!("edits: no tempo marking {k}")),
    }
}

/// set_marker_qpm(): the marker at measure m made to set qpm quarter notes a minute (whatever its
/// beat basis)
fn set_marker_qpm(h: &dyn Host, m: i32, qpm: f64) -> Result<(), String> {
    let idx = marker_at_measure(h, m)?.ok_or("edits: no tempo marker at the measure")?;
    let mk = marker(h, idx)?;
    let actual = qpm_at(h, mk.qn)?;
    if (actual - qpm).abs() > 1e-3 {
        h.tempo_set(idx, mk.time, -1, -1.0, mk.bpm * qpm / actual, mk.num as i32, mk.den as i32, mk.lin);
        if let Some(f) = mk.flag { h.tempo_flag(idx, Some(f as i32)); }
    }
    Ok(())
}

/// keep_beats(): `change` made to the map at measure m, the markers after it and the MIDI items
/// keeping their beats (the markers after it out, and back in at their beats, in order)
fn keep_beats(h: &dyn Host, m: i32, change: impl FnOnce() -> Result<(), String>) -> Result<super::Out, String> {
    let (qs, ..) = h.measure(m).ok_or(NO_MAP)?;
    let items = item_beats(h)?;
    let later: Vec<Marker> = all_markers(h)?.into_iter().filter(|mk| mk.qn > qs + 1e-6).collect();
    delete_from(h, qs, false)?;
    change()?;
    for mk in &later { place(h, mk)? }
    restore_items(h, &items)?;
    Ok(super::Out::default())
}

/// A marker put at bar m where a gradual change ends or goes through: `here` makes it of the one there (none:
/// one the change goes through, at its tempo there). The change is led to it no more than it was: where the
/// tempo jumps there now, it ends just before the bar. None: no gradual change before the bar, nothing done
fn after_change(h: &dyn Host, m: i32, here: impl FnOnce(Option<&Marker>, f64) -> Marker) -> Result<Option<super::Out>, String> {
    let (qs, ..) = h.measure(m).ok_or(NO_MAP)?;
    let all = all_markers(h)?;
    let Some(prev) = all.iter().rfind(|k| k.qn < qs - 1e-6).filter(|p| p.lin) else { return Ok(None) };
    let there = all.iter().find(|k| same(k.qn, qs));
    let (qpm, before) = (qpm_at(h, qs)?, qpm_at(h, qs - EPS_QN)?);
    let new = here(there, qpm);
    let mut list = Vec::new();
    if (new.qpm - qpm).abs() > 0.01 && qs - EPS_QN > prev.qn + 1e-6 { list.push(Marker::at(qs - EPS_QN, before)) }
    list.push(new);
    list.extend(all.iter().filter(|k| k.qn > qs + 1e-6).cloned());
    let items = item_beats(h)?;
    delete_from(h, qs, true)?;
    for mk in &list { place(h, mk)? }
    restore_items(h, &items)?;
    Ok(Some(super::Out::default()))
}

/// E.set_tempo: qpm quarter notes a minute from measure m (from 0) on
pub fn set_tempo(h: &dyn Host, m: i32, qpm: f64) -> Result<super::Out, String> {
    let new = |there: Option<&Marker>, _| match there {
        Some(k) => Marker { qpm, bpm: None, follows: false, ..k.clone() },
        None => Marker::at(h.measure(m).map_or(0.0, |x| x.0), qpm),
    };
    if let Some(out) = after_change(h, m, new)? { return Ok(out) }
    keep_beats(h, m, || {
        if marker_at_measure(h, m)?.is_none() {
            let bpm = h.measure_tempo(m).ok_or(NO_MAP)?;
            h.tempo_set(-1, -1.0, m, 0.0, bpm, 0, 0, false);
        }
        set_marker_qpm(h, m, qpm)
    })
}

/// E.set_time_signature: num/den from measure m (from 0) on, the tempo as it was
pub fn set_time_signature(h: &dyn Host, m: i32, num: i32, den: i32) -> Result<super::Out, String> {
    let (n, d) = (num as f64, den as f64);
    let new = |there: Option<&Marker>, at: f64| match there {
        Some(k) => Marker { num: n, den: d, flag: k.flag.map(|f| (f as i64 | 1) as f64), bpm: None, follows: false, ..k.clone() },
        // (the change goes on through it)
        None => Marker { lin: true, num: n, den: d, ..Marker::at(h.measure(m).map_or(0.0, |x| x.0), at) },
    };
    if let Some(out) = after_change(h, m, new)? { return Ok(out) }
    keep_beats(h, m, || {
        let (qs, ..) = h.measure(m).ok_or(NO_MAP)?;
        let bpm = h.measure_tempo(m).ok_or(NO_MAP)?;
        let qpm = qpm_at(h, qs)?;
        match marker_at_measure(h, m)? {
            Some(idx) => {
                let mk = marker(h, idx)?;
                h.tempo_set(idx, mk.time, -1, -1.0, mk.bpm, num, den, mk.lin);
            }
            None => { h.tempo_set(-1, -1.0, m, 0.0, bpm, num, den, false); }
        }
        set_marker_qpm(h, m, qpm)
    })
}
