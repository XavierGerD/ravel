//! The written layer's format (score/layer.lua's LY.decode and LY.encode, ported: docs/HOSTS.md,
//! phase 1): a take's written records as its P_EXT keeps them, "v1 start:pitch:length:velocity
//! ..." in its ppq, each record's tie-piece cuts after a bar ("s:p:len:vel|c1,c2"). The reading
//! and writing of P_EXT are the callers' (through `Host`).
//!
//! As the Lua does it, to the byte: the tokens split at C's white space; "v1" skipped; a token
//! that isn't a record skipped; the numbers read as Lua's `tonumber` reads digits (an integer, a
//! float past i64); written sorted by start, then pitch, rounded as `math.floor(x + 0.5)`, a
//! length at least 1, the cuts inside the length only. Two differences, both where the Lua's own
//! answer is an error, or up to chance:
//! - records at the same start and pitch are sorted by Lua's own quicksort (util::lua_sort), the
//!   same order to the record up to 100 records; past 100, Lua picks its pivots at random (the
//!   text reads back the same either way);
//! - a token starting with "|" is skipped (the Lua errs on it: its body is nil).

use serde_json::Value;

use crate::util::lua_sort;

/// a number as Lua's `tonumber` reads digits: an integer when it fits, else a float
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Num {
    I(i64),
    F(f64),
}
impl Num {
    fn digits(neg: bool, d: &[u8]) -> Num {
        let text = std::str::from_utf8(d).unwrap_or("0");
        let signed = if neg { format!("-{text}") } else { text.to_string() };
        match signed.parse::<i64>() {
            Ok(v) => Num::I(v),
            Err(_) => Num::F(signed.parse::<f64>().unwrap_or(0.0)),
        }
    }
}

/// a written record as LY.decode gives it
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub s: Num,
    pub p: Num,
    pub len: Num,
    pub vel: Option<Num>,
    pub cuts: Option<Vec<Num>>,
}

fn space(c: u8) -> bool { matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r') }

/// "^(%-?%d+):(%d+):(%d+):?(%d*)$" on a token's body
fn body(b: &[u8]) -> Option<(Num, Num, Num, Option<Num>)> {
    let mut i = 0;
    let digits = |i: &mut usize| { let a = *i; while *i < b.len() && b[*i].is_ascii_digit() { *i += 1; } (a, *i) };
    let neg = b.first() == Some(&b'-');
    if neg { i += 1; }
    let (a, e) = digits(&mut i);
    if a == e || b.get(i) != Some(&b':') { return None; }
    let s = Num::digits(neg, &b[a..e]);
    i += 1;
    let (a, e) = digits(&mut i);
    if a == e || b.get(i) != Some(&b':') { return None; }
    let p = Num::digits(false, &b[a..e]);
    i += 1;
    let (a, e) = digits(&mut i);
    if a == e { return None; }
    let len = Num::digits(false, &b[a..e]);
    if b.get(i) == Some(&b':') { i += 1; }
    let (a, e) = digits(&mut i);
    if i != b.len() { return None; }
    let vel = (a < e).then(|| Num::digits(false, &b[a..e]));
    Some((s, p, len, vel))
}

/// LY.decode: a take's layer text read
pub fn decode(text: &[u8]) -> Vec<Record> {
    let mut out = Vec::new();
    for tok in text.split(|&c| space(c)).filter(|t| !t.is_empty()) {
        if tok == b"v1" { continue; }
        // "^([^|]+)|?(.*)$": the body up to the first "|" (none before it: skipped), the cuts after
        let bar = tok.iter().position(|&c| c == b'|');
        let (b, rest) = match bar { Some(0) => continue, Some(k) => (&tok[..k], &tok[k + 1..]), None => (tok, &tok[tok.len()..]) };
        let Some((s, p, len, vel)) = body(b) else { continue };
        // (every run of digits after the bar, as gmatch("%d+") finds them)
        let mut cuts: Option<Vec<Num>> = None;
        let mut i = 0;
        while i < rest.len() {
            if rest[i].is_ascii_digit() {
                let a = i;
                while i < rest.len() && rest[i].is_ascii_digit() { i += 1; }
                cuts.get_or_insert_with(Vec::new).push(Num::digits(false, &rest[a..i]));
            } else {
                i += 1;
            }
        }
        out.push(Record { s, p, len, vel, cuts });
    }
    out
}

/// a record as LY.encode takes it (numbers as the Lua has them: integers, or floats)
#[derive(Clone, Debug)]
pub struct Entry {
    pub s: Num,
    pub p: Num,
    pub len: Num,
    pub vel: Option<Num>,
    pub cuts: Vec<Num>,
}

fn f(n: Num) -> f64 { match n { Num::I(v) => v as f64, Num::F(v) => v } }
fn eq(a: Num, b: Num) -> bool {
    match (a, b) { (Num::I(x), Num::I(y)) => x == y, _ => f(a) == f(b) }
}
fn lt(a: Num, b: Num) -> bool {
    match (a, b) { (Num::I(x), Num::I(y)) => x < y, _ => f(a) < f(b) }
}
/// math.floor(x + 0.5), as Lua 5.4 gives it: an integer where the float fits one, else the float
fn round(n: Num) -> Num {
    // (an integer plus 0.5 is a float: past 2^53 it loses its last digits, as in the Lua)
    let r = (f(n) + 0.5).floor();
    if r >= -(2f64.powi(63)) && r < 2f64.powi(63) { Num::I(r as i64) } else { Num::F(r) }
}
/// "%d" of a number (the Lua errs on a float with a fraction)
fn int(n: Num) -> Result<i64, String> {
    match n {
        Num::I(v) => Ok(v),
        Num::F(v) if v.fract() == 0.0 && v.is_finite() && v >= -(2f64.powi(63)) && v < 2f64.powi(63) => Ok(v as i64),
        Num::F(v) => Err(format!("layer: {v} has no integer representation")),
    }
}
/// tostring of a number, as Lua 5.4 writes it ("%.14g"; a float that looks like an integer: ".0")
pub fn lua_tostring(n: Num) -> String {
    match n {
        Num::I(v) => v.to_string(),
        Num::F(v) => {
            if v.is_nan() { return if v.is_sign_negative() { "-nan".into() } else { "nan".into() }; }
            if v.is_infinite() { return if v > 0.0 { "inf".into() } else { "-inf".into() }; }
            let s = g14(v);
            if s.bytes().all(|c| c.is_ascii_digit() || c == b'-') { format!("{s}.0") } else { s }
        }
    }
}
/// C's "%.14g"
fn g14(v: f64) -> String {
    if v == 0.0 { return if v.is_sign_negative() { "-0".into() } else { "0".into() }; }
    let e = format!("{:.13e}", v);                         // d.ddddddddddddde±x
    let (mant, exp) = e.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    let strip = |s: &str| -> String {
        if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s.to_string() }
    };
    if exp < -4 || exp >= 14 {
        format!("{}e{}{:02}", strip(mant), if exp < 0 { '-' } else { '+' }, exp.abs())
    } else {
        strip(&format!("{:.*}", (13 - exp).max(0) as usize, v))
    }
}

/// LY.encode: the records as the take's layer text
pub fn encode(entries: &[Entry]) -> Result<String, String> {
    // (Lua's own sort: equal starts and pitches left in the order its quicksort leaves them)
    let mut list: Vec<&Entry> = entries.iter().collect();
    lua_sort(&mut list, |a, b| if !eq(a.s, b.s) { lt(a.s, b.s) } else { lt(a.p, b.p) });
    let mut out = String::from("v1");
    for e in list {
        // (math.max(1, ...): the larger, as it is; "%d" errs on a float past an integer)
        let len = match round(e.len) { Num::I(v) => Num::I(v.max(1)), r if lt(Num::I(1), r) => r, _ => Num::I(1) };
        out.push(' ');
        out.push_str(&format!("{}:{}:{}", int(round(e.s))?, int(e.p)?, int(len)?));
        if let Some(v) = e.vel { out.push(':'); out.push_str(&lua_tostring(v)); }
        let mut first = true;
        for &c in &e.cuts {
            let c = round(c);
            if lt(Num::I(0), c) && lt(c, e.len) {
                out.push(if first { '|' } else { ',' });
                out.push_str(&lua_tostring(c));
                first = false;
            }
        }
    }
    Ok(out)
}

fn num(v: &Value) -> Result<Num, String> {
    if let Some(i) = v.as_i64() { return Ok(Num::I(i)); }
    v.as_f64().map(Num::F).ok_or_else(|| format!("layer: {v} is not a number"))
}
/// LY.encode's input as the Lua sends it: [[s, p, len, vel or null, [cuts]], ...]
pub fn entries_json(json: &[u8]) -> Result<Vec<Entry>, String> {
    let v: Value = serde_json::from_slice(json).map_err(|e| format!("layer: {e}"))?;
    let list = v.as_array().ok_or("layer: not a list")?;
    list.iter().map(|e| {
        let a = e.as_array().ok_or("layer: an entry is not a list")?;
        let at = |k: usize| a.get(k).unwrap_or(&Value::Null);
        Ok(Entry {
            s: num(at(0))?,
            p: num(at(1))?,
            len: num(at(2))?,
            vel: if at(3).is_null() { None } else { Some(num(at(3))?) },
            cuts: match at(4) { Value::Array(c) => c.iter().map(num).collect::<Result<_, _>>()?, _ => Vec::new() },
        })
    }).collect()
}

// ---- matching records with notes (LY.kp, LY.match) ----

/// Two notes of one pitch sounding at once in one voice: MIDI can't tell them apart on one channel, so the
/// second is on a channel of its own: voice 1's on MIDI channel 15, voice 2's on 16 (from 0 here).
pub const TWIN: i64 = 14;
pub const TWIN2: i64 = 15;
/// whether a note on this channel is voice 2's
pub fn second(chan: i64) -> bool { chan == 1 || chan == TWIN2 }
/// whether it's on the channel of a voice's second note of a pitch
pub fn twin(chan: i64) -> bool { chan == TWIN || chan == TWIN2 }
/// where the second of two notes of a pitch goes in a voice whose notes are on `home`
pub fn beside(home: i64) -> i64 { match home { TWIN => 0, TWIN2 => 1, h if second(h) => TWIN2, _ => TWIN } }

/// a note's pitch as its records know it: a voice-2 note (MIDI channel 2) counts as pitch + 128, the
/// second of two of a pitch as 256 more
pub fn kp(pitch: i64, chan: i64) -> i64 { pitch + if second(chan) { 128 } else { 0 } + if twin(chan) { 256 } else { 0 } }

/// LY.match: records (start, pitch) paired with notes (start, key pitch): each record with the note
/// of its pitch starting nearest to it within `tol` (the nearest pairs first); then a record left
/// over and a note left over that are each other's only one near that start (a pitch changed in
/// place). match[i]: the record of note i. (Pairs as near as each other: in the records' order,
/// then the notes', where the Lua's sort leaves them to chance.)
pub fn match_records(recs: &[(f64, i64)], notes: &[(f64, i64)], tol: f64) -> Vec<Option<usize>> {
    use std::collections::HashMap;
    let mut by_pitch: HashMap<i64, Vec<usize>> = HashMap::new();
    for (i, n) in notes.iter().enumerate() { by_pitch.entry(n.1).or_default().push(i); }
    let mut cands: Vec<(f64, usize, usize)> = Vec::new();
    for (ei, e) in recs.iter().enumerate() {
        for &ni in by_pitch.get(&e.1).map(Vec::as_slice).unwrap_or(&[]) {
            let d = (notes[ni].0 - e.0).abs();
            if d <= tol { cands.push((d, ei, ni)); }
        }
    }
    cands.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let mut out: Vec<Option<usize>> = vec![None; notes.len()];
    let mut used = vec![false; recs.len()];
    for (_, ei, ni) in cands {
        if out[ni].is_none() && !used[ei] { out[ni] = Some(ei); used[ei] = true; }
    }
    // (a pitch changed in place)
    let mut near_e: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut near_n: HashMap<usize, Vec<usize>> = HashMap::new();
    for (ei, e) in recs.iter().enumerate() {
        if used[ei] { continue; }
        for (ni, n) in notes.iter().enumerate() {
            if out[ni].is_none() && (n.0 - e.0).abs() <= tol {
                near_e.entry(ei).or_default().push(ni);
                near_n.entry(ni).or_default().push(ei);
            }
        }
    }
    for (ei, list) in &near_e {
        let ni = list[0];
        if list.len() == 1 && near_n.get(&ni).is_some_and(|v| v.len() == 1) { out[ni] = Some(*ei); }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use Num::*;

    #[test]
    fn reads_as_the_lua() {
        let r = decode(b"v1 0:60:240:90 -10:188:120|30,60 5:61:7: junk 1:2 |3 7:8:9:10:11 99999999999999999999:1:1");
        assert_eq!(r.len(), 4);
        assert_eq!(r[0], Record { s: I(0), p: I(60), len: I(240), vel: Some(I(90)), cuts: None });
        assert_eq!(r[1], Record { s: I(-10), p: I(188), len: I(120), vel: None, cuts: Some(vec![I(30), I(60)]) });
        assert_eq!(r[2].vel, None);
        assert_eq!(r[3].s, F(1e20));
        assert_eq!(decode(b"v1 1:2:3:4|x-5y6"), [Record { s: I(1), p: I(2), len: I(3), vel: Some(I(4)), cuts: Some(vec![I(5), I(6)]) }]);
    }

    #[test]
    fn writes_as_the_lua() {
        let e = |s, p, len, vel: Option<Num>, cuts: Vec<Num>| Entry { s, p, len, vel, cuts };
        let t = encode(&[
            e(F(10.5), I(62), F(0.2), None, vec![]),
            e(I(0), I(64), I(240), Some(I(90)), vec![I(0), F(59.6), I(240), I(120)]),
            e(I(0), I(60), I(480), Some(F(64.5)), vec![]),
        ]).unwrap();
        assert_eq!(t, "v1 0:60:480:64.5 0:64:240:90|60,120 11:62:1");
        assert_eq!(encode(&[]).unwrap(), "v1");
        assert!(encode(&[e(I(0), F(60.5), I(1), None, vec![])]).is_err());
    }

    #[test]
    fn matched_as_the_lua() {
        // the nearest of a pitch; a note moved further than tol not; a pitch changed in place
        let recs = [(0.0, 60), (480.0, 62), (960.0, 64), (2000.0, 67)];
        let notes = [(10.0, 60), (490.0, 62), (950.0, 65), (5000.0, 67)];
        assert_eq!(match_records(&recs, &notes, 120.0), vec![Some(0), Some(1), Some(2), None]);
        // two records near one note: the nearer
        assert_eq!(match_records(&[(0.0, 60), (100.0, 60)], &[(90.0, 60)], 120.0), vec![Some(1)]);
        assert_eq!(kp(60, 1), 188);
        assert_eq!(kp(60, 0), 60);
        assert_eq!((kp(60, TWIN), kp(60, TWIN2), kp(60, 9)), (316, 444, 60));
    }

    #[test]
    fn tostring_as_lua() {
        assert_eq!(lua_tostring(F(64.0)), "64.0");
        assert_eq!(lua_tostring(F(0.1)), "0.1");
        assert_eq!(lua_tostring(F(1e20)), "1e+20");
        assert_eq!(lua_tostring(F(123456789012345.0)), "1.2345678901234e+14");
        assert_eq!(lua_tostring(F(1.0 / 3.0)), "0.33333333333333");
        assert_eq!(lua_tostring(F(0.0001)), "0.0001");
        assert_eq!(lua_tostring(F(0.00001)), "1e-05");
    }
}
