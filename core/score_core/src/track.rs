//! What a track keeps for the score (score/source.lua's readers, ported: docs/HOSTS.md, phase
//! 3): clef changes and ottava lines (kept with each item's take by ppq, or the track's own by QN),
//! lyrics, markings moved by hand, hairpins written as text, reshaped and flipped slurs, the
//! transposition. Read through the host, as the Lua's patterns read them (`string.gmatch` in the C
//! locale) and its `tonumber` (integers apart from floats): tests/test_track_core.py compared them
//! until the Lua's went (2026-12-11: docs/HOSTS.md phase 6 step 7).
//! An entry whose number the Lua can't read (where it would fail) is left out.

use std::fmt::Write;

use score_host::{Clip, Host, Track};

use crate::profiles::{self, Value};
use crate::theory::{self, TPQ};

const EXT: &str = "ScoreEditor.";

/// a number as Lua's `tonumber` reads text: an integer when it is one and fits, else a float
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Num { I(i64), F(f64) }
impl Num {
    pub fn f(self) -> f64 { match self { Num::I(v) => v as f64, Num::F(v) => v } }
    pub(crate) fn lua(self, out: &mut String) {
        match self {
            Num::I(i64::MIN) => out.push_str("(-9223372036854775807-1)"),
            Num::I(v) => { let _ = write!(out, "{v}"); }
            Num::F(v) => profiles::lua(&Value::Float(v), out),
        }
    }
}

fn space(c: u8) -> bool { matches!(c, b' ' | 9..=13) }
/// Lua 5.4's tonumber of a string (lobject.c's l_str2int, then l_str2d): white space around it,
/// a decimal or hex integer (hex wraps around; a decimal past i64 is a float), else a decimal
/// float as C's strtod reads it ("inf" and "nan" not: Lua refuses an 'n'). Hex floats: not read.
pub fn tonumber(t: &[u8]) -> Option<Num> {
    let a = t.iter().position(|&c| !space(c))?;
    let b = t.iter().rposition(|&c| !space(c))? + 1;
    let t = &t[a..b];
    let (neg, body) = match t.first() { Some(b'-') => (true, &t[1..]), Some(b'+') => (false, &t[1..]), _ => (false, t) };
    if body.len() > 2 && (body.starts_with(b"0x") || body.starts_with(b"0X")) && body[2..].iter().all(u8::is_ascii_hexdigit) {
        let v = body[2..].iter().fold(0u64, |v, &c| v.wrapping_mul(16).wrapping_add((c as char).to_digit(16).unwrap() as u64)) as i64;
        return Some(Num::I(if neg { v.wrapping_neg() } else { v }))
    }
    if !body.is_empty() && body.iter().all(u8::is_ascii_digit) {
        if let Ok(v) = std::str::from_utf8(t).ok()?.trim_start_matches('+').parse::<i64>() { return Some(Num::I(v)) }
    }
    if t.iter().any(|&c| matches!(c, b'n' | b'N' | b'x' | b'X')) { return None }
    let s = std::str::from_utf8(t).ok()?;
    // (Rust reads what strtod does here, but for a lone sign before an exponent: neither reads "e5")
    s.parse::<f64>().ok().filter(|_| body.first().is_some_and(|c| c.is_ascii_digit() || *c == b'.')).map(Num::F)
}

/// math.floor(x * TPQ + 0.5): a QN as ticks
fn ticks(qn: f64) -> i64 { (qn * TPQ as f64 + 0.5).floor() as i64 }

// ---- gmatch over the few patterns these use ----

/// the run of bytes from i that `class` takes (at least one, else None): its end
pub(crate) fn run(b: &[u8], i: usize, class: impl Fn(u8) -> bool) -> Option<usize> {
    let n = b[i.min(b.len())..].iter().take_while(|&&c| class(c)).count();
    (n > 0).then_some(i + n)
}
pub(crate) fn at(b: &[u8], i: usize, c: u8) -> bool { b.get(i) == Some(&c) }
fn num_class(c: u8) -> bool { c.is_ascii_digit() || c == b'.' }
/// "%-?[%d%.]+" at i (or "[%d%.]+" with `sign` false): its end
fn number_at(b: &[u8], i: usize, sign: bool) -> Option<usize> {
    let j = i + usize::from(sign && at(b, i, b'-'));
    run(b, j, num_class)
}
/// each match of `m` tried at every place, from a match's end on
pub(crate) fn gmatch<T>(b: &[u8], mut m: impl FnMut(usize) -> Option<(usize, T)>) -> Vec<T> {
    let (mut i, mut out) = (0, Vec::new());
    while i <= b.len() {
        match m(i) {
            Some((end, v)) => { out.push(v); i = if end > i { end } else { i + 1 } }
            None => i += 1,
        }
    }
    out
}

// ---- the readers ----

/// a track's MIDI items: their take and where they start and end, in ticks (midi_items)
fn items(h: &dyn Host, track: Track) -> Vec<(Clip, i64, i64)> {
    h.track_items(track).into_iter().filter_map(|(_, c)| { let (a, b) = h.clip_span(c)?; Some((c, ticks(a), ticks(b))) }).collect()
}
fn track_text(h: &dyn Host, track: Track, key: &str) -> Vec<u8> { h.track_get_bytes(track, &format!("{EXT}{key}")).unwrap_or_default() }
fn take_text(h: &dyn Host, clip: Clip, key: &str) -> Vec<u8> { h.clip_get_bytes(clip, &format!("{EXT}{key}")).unwrap_or_default() }
/// a take's ppq as ticks (ppq_tick)
fn ppq_tick(h: &dyn Host, clip: Clip, ppq: f64) -> i64 { ticks(h.clip_qn(clip, ppq).unwrap_or(0.0)) }
fn letters(b: &[u8], i: usize) -> Option<usize> { run(b, i, |c| c.is_ascii_alphabetic()) }
fn text(b: &[u8]) -> String { String::from_utf8_lossy(b).into_owned() }

/// a staff's clef changes (S.clef_changes): { tick, clef } by tick, the first at a tick kept
pub fn clef_changes(h: &dyn Host, track: Track, which: &str) -> Vec<(i64, String)> {
    let mut out: Vec<(i64, String)> = Vec::new();
    let mut add = |tick: i64, c: String| {
        if theory::CLEF_NAMES.contains(&c.as_str()) && !theory::clef(&c).one_line && !out.iter().any(|o| o.0 == tick) { out.push((tick, c)) }
    };
    for (clip, t1, t2) in items(h, track) {
        let v = take_text(h, clip, which);
        // "(%-?[%d%.]+):(%a+);"
        for (p, c) in gmatch(&v, |i| {
            let a = number_at(&v, i, true)?;
            if !at(&v, a, b':') { return None }
            let e = letters(&v, a + 1)?;
            at(&v, e, b';').then(|| (e + 1, (tonumber(&v[i..a]), text(&v[a + 1..e]))))
        }) {
            let Some(p) = p else { continue };
            let tick = ppq_tick(h, clip, p.f());
            if tick >= t1 && tick < t2 { add(tick, c) }
        }
    }
    let v = track_text(h, track, which);
    // "([%d%.]+):(%a+)"
    for (q, c) in gmatch(&v, |i| {
        let a = number_at(&v, i, false)?;
        if !at(&v, a, b':') { return None }
        let e = letters(&v, a + 1)?;
        Some((e, (tonumber(&v[i..a]), text(&v[a + 1..e]))))
    }) {
        if let Some(q) = q { add(ticks(q.f()), c) }
    }
    out.sort_by_key(|o| o.0);
    out
}

/// a staff's 8va / 8vb (15ma / 15mb) lines (S.ottavas): { t1, t2, dir in octaves } by t1, the first at a t1 kept
pub fn ottavas(h: &dyn Host, track: Track, which: &str) -> Vec<(i64, i64, i64)> {
    let mut out: Vec<(i64, i64, i64)> = Vec::new();
    let mut add = |t1: i64, t2: i64, d: i64| if !out.iter().any(|o| o.0 == t1) { out.push((t1, t2, d)) };
    // "(%-?[%d%.]+):(%-?[%d%.]+):(%-?[12]);" (signs: the take's), its numbers' texts and the direction
    let matches = |v: &[u8], sign: bool| gmatch(v, |i| {
        let a = number_at(v, i, sign)?;
        if !at(v, a, b':') { return None }
        let b = number_at(v, a + 1, sign)?;
        if !at(v, b, b':') { return None }
        let d0 = b + 1;
        let d = d0 + usize::from(at(v, d0, b'-'));
        let n = v.get(d).filter(|c| matches!(c, b'1' | b'2')).map(|c| (c - b'0') as i64)?;
        if !at(v, d + 1, b';') { return None }
        Some((d + 2, (tonumber(&v[i..a]), tonumber(&v[a + 1..b]), if d > d0 { -n } else { n })))
    });
    for (clip, t1, t2) in items(h, track) {
        for (a, b, d) in matches(&take_text(h, clip, which), true) {
            let (Some(a), Some(b)) = (a, b) else { continue };
            let s = ppq_tick(h, clip, a.f());
            if s >= t1 && s < t2 { add(s, ppq_tick(h, clip, b.f()), d) }
        }
    }
    for (a, b, d) in matches(&track_text(h, track, which), false) {
        if let (Some(a), Some(b)) = (a, b) { add(ticks(a.f()), ticks(b.f()), d) }
    }
    out.sort_by_key(|o| o.0);
    out
}

/// as many verses as a staff's lyrics can have
pub const MAX_VERSE: i64 = 9;
/// a lyric syllable (S.lyrics'): its tick, verse (1: the first), text, a hyphen and an extender after it
#[derive(Clone, Debug, PartialEq)]
pub struct Lyric { pub tick: i64, pub verse: i64, pub text: Vec<u8>, pub hyphen: bool, pub extend: bool }
/// the track's lyrics: "([%d%.]+)\t([%-_]*%d*)\t([^\n]*)\n" lines (the digits: its verse, none for the
/// first), by tick and verse (those without text left out)
pub fn lyrics(h: &dyn Host, track: Track) -> Vec<Lyric> {
    let v = track_text(h, track, "lyrics");
    let mut out: Vec<Lyric> = gmatch(&v, |i| {
        let a = number_at(&v, i, false)?;
        if !at(&v, a, b'\t') { return None }
        let f = a + 1 + v[a + 1..].iter().take_while(|&&c| c == b'-' || c == b'_').count();
        let flags = &v[a + 1..f];
        let n = f + v[f..].iter().take_while(|c| c.is_ascii_digit()).count();
        let verse = std::str::from_utf8(&v[f..n]).ok().and_then(|n| n.parse::<i64>().ok()).map_or(1, |n| n.clamp(1, MAX_VERSE));
        let f = n;
        if !at(&v, f, b'\t') { return None }
        let t = f + 1 + v[f + 1..].iter().take_while(|&&c| c != b'\n').count();
        if !at(&v, t, b'\n') { return None }
        Some((t + 1, (tonumber(&v[i..a]), Lyric { tick: 0, verse, text: v[f + 1..t].to_vec(), hyphen: flags.contains(&b'-'), extend: flags.contains(&b'_') })))
    }).into_iter().filter_map(|(q, mut l)| { l.tick = ticks(q?.f()); (!l.text.is_empty()).then_some(l) }).collect();
    out.sort_by_key(|l| (l.tick, l.verse));
    out
}

/// "%XX" as its byte (unesc)
fn unescape(k: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(k.len());
    let mut i = 0;
    while i < k.len() {
        if k[i] == b'%' && i + 2 < k.len() && k[i + 1].is_ascii_hexdigit() && k[i + 2].is_ascii_hexdigit() {
            out.push(u8::from_str_radix(std::str::from_utf8(&k[i + 1..i + 3]).unwrap(), 16).unwrap());
            i += 3;
        } else { out.push(k[i]); i += 1 }
    }
    out
}
/// markings moved up or down by hand (S.mark_offsets): "([^=;]+)=([%-%d%.]+);" -> { [key] = spaces }
pub fn mark_offsets(h: &dyn Host, track: Track, which: &str) -> Vec<(Vec<u8>, Num)> {
    let v = track_text(h, track, which);
    let mut out: Vec<(Vec<u8>, Num)> = Vec::new();
    for (k, n) in gmatch(&v, |i| {
        let a = run(&v, i, |c| c != b'=' && c != b';')?;
        if !at(&v, a, b'=') { return None }
        let b = run(&v, a + 1, |c| c.is_ascii_digit() || c == b'-' || c == b'.')?;
        at(&v, b, b';').then(|| (b + 1, (unescape(&v[i..a]), tonumber(&v[a + 1..b]))))
    }) {
        // (a later entry of a key in its place; a number Lua can't read: none, as out[k] = nil)
        out.retain(|(o, _)| *o != k);
        if let Some(n) = n { out.push((k, n)) }
    }
    out
}

/// "[%d%.]+" QNs as ticks (S.text_pins, S.slur_flips)
fn qn_ticks(v: &[u8]) -> Vec<i64> {
    gmatch(v, |i| { let a = number_at(v, i, false)?; Some((a, tonumber(&v[i..a]))) }).into_iter().flatten().map(|q| ticks(q.f())).collect()
}
/// hairpins written as text, by where they start (S.text_pins)
pub fn text_pins(h: &dyn Host, track: Track) -> Vec<i64> { qn_ticks(&track_text(h, track, "pins_text")) }
/// slurs flipped (S.slur_flips: `which`_flip)
pub fn slur_flips(h: &dyn Host, track: Track, which: &str) -> Vec<i64> { qn_ticks(&track_text(h, track, &format!("{which}_flip"))) }
/// reshaped slurs (S.slur_shapes): "([%d%.]+):([^;]+)" -> { [tick] = 8 numbers } ("[^,]+", 0 for
/// one Lua can't read), the last at a tick kept
pub fn slur_shapes(h: &dyn Host, track: Track, which: &str) -> Vec<(i64, Vec<Num>)> {
    let v = track_text(h, track, which);
    let mut out: Vec<(i64, Vec<Num>)> = Vec::new();
    for (q, list) in gmatch(&v, |i| {
        let a = number_at(&v, i, false)?;
        if !at(&v, a, b':') { return None }
        let b = run(&v, a + 1, |c| c != b';')?;
        Some((b, (tonumber(&v[i..a]), &v[a + 1..b])))
    }) {
        let o: Vec<Num> = list.split(|&c| c == b',').filter(|p| !p.is_empty()).map(|p| tonumber(p).unwrap_or(Num::I(0))).collect();
        let Some(q) = q else { continue };
        if o.len() == 8 {
            let t = ticks(q.f());
            out.retain(|e| e.0 != t);
            out.push((t, o));
        }
    }
    out
}
/// the track's transposition (S.transposition): "^([%-]?%d+):([%-]?%d+)$", as an interval
pub fn transposition(h: &dyn Host, track: Track) -> Option<theory::Interval> {
    let v = track_text(h, track, "transposition");
    let int = |b: &[u8]| -> Option<(i64, usize)> {
        let j = usize::from(at(b, 0, b'-'));
        let e = run(b, j, |c| c.is_ascii_digit())?;
        Some((std::str::from_utf8(&b[..e]).ok()?.parse().ok()?, e))
    };
    let (semis, a) = int(&v)?;
    if !at(&v, a, b':') { return None }
    let (steps, b) = int(&v[a + 1..])?;
    if a + 1 + b != v.len() { return None }
    theory::transpose_interval(semis as f64, steps as f64)
}

// ---- to Lua ----

/// one reader's answer as a Lua chunk, by name ("clef_changes", "ottavas", "lyrics",
/// "mark_offsets", "text_pins", "slur_shapes", "slur_flips", "transposition") and the key it reads
/// (empty: the reader's own, as the Lua's default)
pub fn read_lua(h: &dyn Host, track: Track, reader: &str, which: &str) -> Result<String, String> {
    let or = |d: &'static str| if which.is_empty() { d.to_string() } else { which.to_string() };
    let mut out = String::from("return ");
    let lua_str = |b: &[u8], out: &mut String| profiles::lua(&Value::Str(b.to_vec()), out);
    match reader {
        "clef_changes" => {
            out.push('{');
            for (t, c) in clef_changes(h, track, &or("clefs")) { let _ = write!(out, "{{tick={t},clef=\"{c}\"}},"); }
            out.push('}');
        }
        "ottavas" => {
            out.push('{');
            for (a, b, d) in ottavas(h, track, &or("ottava")) { let _ = write!(out, "{{t1={a},t2={b},dir={d}}},"); }
            out.push('}');
        }
        "lyrics" => {
            out.push('{');
            for l in lyrics(h, track) {
                let _ = write!(out, "{{tick={},text=", l.tick);
                lua_str(&l.text, &mut out);
                let _ = write!(out, ",hyphen={},extend={}", l.hyphen, l.extend);
                if l.verse > 1 { let _ = write!(out, ",verse={}", l.verse); }
                out.push_str("},");
            }
            out.push('}');
        }
        "mark_offsets" => {
            out.push('{');
            for (k, n) in mark_offsets(h, track, &or("marks_dy")) {
                out.push('[');
                lua_str(&k, &mut out);
                out.push_str("]=");
                n.lua(&mut out);
                out.push(',');
            }
            out.push('}');
        }
        "text_pins" | "slur_flips" => {
            let list = if reader == "text_pins" { text_pins(h, track) } else { slur_flips(h, track, &or("slurs")) };
            out.push('{');
            for t in list { let _ = write!(out, "[{t}]=true,"); }
            out.push('}');
        }
        "slur_shapes" => {
            out.push('{');
            for (t, o) in slur_shapes(h, track, &or("slurs")) {
                let _ = write!(out, "[{t}]={{");
                for n in o { n.lua(&mut out); out.push(',') }
                out.push_str("},");
            }
            out.push('}');
        }
        "transposition" => match transposition(h, track) {
            Some(i) => { let _ = write!(out, "{{semis={},steps={},fifths={}}}", i.semis, i.steps, i.fifths); }
            None => out.push_str("nil"),
        },
        _ => return Err(format!("track: no reader {reader:?}")),
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tonumber_as_lua_reads_it() {
        assert_eq!(tonumber(b"12"), Some(Num::I(12)));
        assert_eq!(tonumber(b" -3 "), Some(Num::I(-3)));
        assert_eq!(tonumber(b"1."), Some(Num::F(1.0)));
        assert_eq!(tonumber(b".5"), Some(Num::F(0.5)));
        assert_eq!(tonumber(b"-0.25e1"), Some(Num::F(-2.5)));
        assert_eq!(tonumber(b"0x10"), Some(Num::I(16)));
        assert_eq!(tonumber(b"99999999999999999999"), Some(Num::F(1e20)));
        for bad in [&b"."[..], b"-", b"1.2.3", b"inf", b"nan", b"1e", b"e5", b"", b"1 2", b"--1", b"+-1"] {
            assert_eq!(tonumber(bad), None, "{}", String::from_utf8_lossy(bad));
        }
    }

    #[test]
    fn escapes_undone() {
        assert_eq!(unescape(b"a%3Db%25%3Bc%zz%4"), b"a=b%;c%zz%4");
    }
}
