//! What a take keeps for the score (score/source.lua's take readers, ported: docs/HOSTS.md,
//! phase 3): the notes respelled, the staccato notes' written lengths, the chords written across
//! staves, the stems' and beams' looks, the grace notes, the notes in voice 2, the ornaments and
//! their played notes, and the custom markings (with their writers). Read through the host as the
//! Lua's patterns read them (`string.gmatch` in the C locale; numbers by Lua's `tonumber`, keys as
//! Lua keeps them, the last of a key kept). The custom markings' writers work out the text the Lua
//! would write and give it back; the Lua writes it through REAPER, so the editor's record of what
//! it wrote (S.watch_writes) sees it. source.rs has the same readers for S.notes, as it needs them
//! (integers, hashed). (tests/test_take_core.py compared the two until the Lua's went, 2026-12-11:
//! docs/HOSTS.md phase 6 step 7.)


use score_host::{Clip, Host};

use crate::profiles::{self, Value};
use crate::project::{key as lua_key, num_eq};
use crate::track::{at, gmatch, run, tonumber, Num};

const EXT: &str = "ScoreEditor.";

fn get(h: &dyn Host, clip: Clip, key: &str) -> Vec<u8> { h.clip_get_bytes(clip, &format!("{EXT}{key}")).unwrap_or_default() }
fn digits(b: &[u8], i: usize) -> Option<usize> { run(b, i, |c| c.is_ascii_digit()) }
/// "%-?%d+" at i: its end
fn int_at(b: &[u8], i: usize) -> Option<usize> { digits(b, i + usize::from(at(b, i, b'-'))) }
fn space(c: u8) -> bool { matches!(c, b' ' | 9..=13) }
/// "%S+"'s matches
fn tokens(b: &[u8]) -> impl Iterator<Item = &[u8]> { b.split(|&c| space(c)).filter(|t| !t.is_empty()) }

/// t[k] = v, the last of a key kept (Num keys as Lua keeps them; None takes the key out)
pub(crate) fn put<K: PartialEq, V>(map: &mut Vec<(K, V)>, k: K, v: Option<V>) {
    match (map.iter().position(|(o, _)| *o == k), v) {
        (Some(i), Some(v)) => map[i].1 = v,
        (Some(i), None) => { map.remove(i); }
        (None, Some(v)) => map.push((k, v)),
        (None, None) => {}
    }
}
/// a Num key, compared as Lua compares keys
#[derive(Clone, Copy, Debug)]
pub struct Key(pub Num);
impl PartialEq for Key { fn eq(&self, o: &Key) -> bool { num_eq(self.0, o.0) } }
fn key(n: Num) -> Key { Key(lua_key(n)) }

/// "(%-?%d+):(%d+):(%d)" -> { ["ppq:pitch"] = step }
pub fn spellings(v: &[u8]) -> Vec<(Vec<u8>, Num)> {
    let mut out = Vec::new();
    for (k, st) in gmatch(v, |i| {
        let a = int_at(v, i)?;
        if !at(v, a, b':') { return None }
        let b = digits(v, a + 1)?;
        if !at(v, b, b':') || !v.get(b + 1).is_some_and(u8::is_ascii_digit) { return None }
        Some((b + 2, (v[i..b].to_vec(), Num::I((v[b + 1] - b'0') as i64))))
    }) { put(&mut out, k, Some(st)) }
    out
}
/// "(%-?%d+):(%d+):(%d+):(%d+)" -> { ["ppq:pitch"] = { w, p } }
pub fn written(v: &[u8]) -> Vec<(Vec<u8>, (Option<Num>, Option<Num>))> {
    let mut out = Vec::new();
    for (k, w) in gmatch(v, |i| {
        let a = int_at(v, i)?;
        if !at(v, a, b':') { return None }
        let b = digits(v, a + 1)?;
        if !at(v, b, b':') { return None }
        let c = digits(v, b + 1)?;
        if !at(v, c, b':') { return None }
        let d = digits(v, c + 1)?;
        Some((d, (v[i..b].to_vec(), (tonumber(&v[b + 1..c]), tonumber(&v[c + 1..d])))))
    }) { put(&mut out, k, Some(w)) }
    out
}
/// "(%-?%d+):(%-?%d)" -> { [ppq] = dir }
pub fn crossed(v: &[u8]) -> Vec<(Key, Num)> {
    let mut out = Vec::new();
    for (p, d) in gmatch(v, |i| {
        let a = int_at(v, i)?;
        if !at(v, a, b':') { return None }
        let j = a + 1 + usize::from(at(v, a + 1, b'-'));
        if !v.get(j).is_some_and(u8::is_ascii_digit) { return None }
        Some((j + 1, (tonumber(&v[i..a])?, tonumber(&v[a + 1..j + 1])?)))
    }) { put(&mut out, key(p), Some(d)) }
    out
}
/// "(%-?%d+)(/?2?):(%a+)" -> { ["ppq" .. "/2"...] = flags }
pub fn looks(v: &[u8]) -> Vec<(Vec<u8>, Vec<u8>)> {
    let mut out = Vec::new();
    for (k, f) in gmatch(v, |i| {
        let mut j = int_at(v, i)?;
        if at(v, j, b'/') { j += 1 }
        if at(v, j, b'2') { j += 1 }
        if !at(v, j, b':') { return None }
        let e = run(v, j + 1, |c| c.is_ascii_alphabetic())?;
        Some((e, (v[i..j].to_vec(), v[j + 1..e].to_vec())))
    }) { put(&mut out, k, Some(f)) }
    out
}
/// "(%-?%d+):(%a)" -> { [ppq] = kind }
pub fn graces(v: &[u8]) -> Vec<(Key, Vec<u8>)> {
    let mut out = Vec::new();
    for (p, k) in gmatch(v, |i| {
        let a = int_at(v, i)?;
        if !at(v, a, b':') || !v.get(a + 1).is_some_and(u8::is_ascii_alphabetic) { return None }
        Some((a + 2, (tonumber(&v[i..a])?, vec![v[a + 1]])))
    }) { put(&mut out, key(p), Some(k)) }
    out
}
/// "%S+" -> { [token] = 2 }
pub fn voices(v: &[u8]) -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = Vec::new();
    for t in tokens(v) { if !out.iter().any(|o| o == t) { out.push(t.to_vec()) } }
    out
}
/// the ornaments (each token's "^(%-?%d+):(%a+):[%-%d]+:[%-%d]+:?(%-?%d*)" -> { [ppq] = kind } and
/// a trill line's end { [ppq] = end }) and the notes played for them ("%S+" -> set)
pub fn ornaments(v: &[u8], g: &[u8]) -> (Vec<(Key, Vec<u8>)>, Vec<Vec<u8>>, Vec<(Key, Num)>) {
    let (mut marks, mut ends) = (Vec::new(), Vec::new());
    let class = |t: &[u8], j: usize| run(t, j, |c| c.is_ascii_digit() || c == b'-');
    for t in tokens(v) {
        let m = (|| {
            let a = int_at(t, 0)?;
            if !at(t, a, b':') { return None }
            let k = run(t, a + 1, |c| c.is_ascii_alphabetic())?;
            if !at(t, k, b':') { return None }
            let b = class(t, k + 1)?;
            if !at(t, b, b':') { return None }
            let mut j = class(t, b + 1)?;
            if at(t, j, b':') { j += 1 }
            let e0 = j;
            if at(t, j, b'-') { j += 1 }
            let e = j + t[j..].iter().take_while(|c| c.is_ascii_digit()).count();
            Some((tonumber(&t[..a])?, t[a + 1..k].to_vec(), &t[e0..e]))
        })();
        let Some((ppq, kind, e)) = m else { continue };
        put(&mut marks, key(ppq), Some(kind));
        if !e.is_empty() { put(&mut ends, key(ppq), tonumber(e)) }      // (a trill line's end; "-": none)
    }
    (marks, voices(g), ends)
}

/// an ornament as edit.lua keeps it (orn_read's): its kind, its neighbours, a trill line's end and
/// its key
#[derive(Clone, Debug, PartialEq)]
pub struct Orn { pub kind: Vec<u8>, pub up: Num, pub down: Num, pub e: Option<Num>, pub k: Option<Num> }

/// ":?(%-?%d*):?(%-?%d*)$" on r as Lua's matcher tries it (an optional item with, then without; a
/// run longest first): its two captures
fn orn_tail(r: &[u8]) -> Option<(&[u8], &[u8])> {
    let digits_from = |i: usize| r.get(i..).map_or(0, |s| s.iter().take_while(|c| c.is_ascii_digit()).count());
    for c1 in [true, false] {
        if c1 && !at(r, 0, b':') { continue }
        let i = usize::from(c1);
        for m1 in [true, false] {
            if m1 && !at(r, i, b'-') { continue }
            let j = i + usize::from(m1);
            for d1 in (0..=digits_from(j)).rev() {
                let p = j + d1;
                for c2 in [true, false] {
                    if c2 && !at(r, p, b':') { continue }
                    let q = p + usize::from(c2);
                    for m2 in [true, false] {
                        if m2 && !at(r, q, b'-') { continue }
                        let s = q + usize::from(m2);
                        if s <= r.len() && r.len() - s <= digits_from(s) { return Some((&r[i..p], &r[q..])) }
                    }
                }
            }
        }
    }
    None
}
/// edit.lua's orn_read: each token's "^(%-?%d+):(%a+):(%-?%d+):(%-?%d+):?(%-?%d*):?(%-?%d*)$" ->
/// { [ppq] = { kind, up, down, e, k } } (the last of a ppq kept)
pub fn orn_entries(v: &[u8]) -> Vec<(Key, Orn)> {
    let mut out = Vec::new();
    for t in tokens(v) {
        let m = (|| {
            let a = int_at(t, 0)?;
            if !at(t, a, b':') { return None }
            let b = run(t, a + 1, |c| c.is_ascii_alphabetic())?;
            if !at(t, b, b':') { return None }
            let c = int_at(t, b + 1)?;
            if !at(t, c, b':') { return None }
            let d = int_at(t, c + 1)?;
            let (e, k) = orn_tail(&t[d..])?;
            Some((tonumber(&t[..a])?, Orn { kind: t[a + 1..b].to_vec(), up: tonumber(&t[b + 1..c])?, down: tonumber(&t[c + 1..d])?,
                                            e: tonumber(e), k: tonumber(k) }))
        })();
        if let Some((ppq, o)) = m { put(&mut out, key(ppq), Some(o)) }
    }
    out
}

/// a custom marking (S.custom_marks')
#[derive(Clone, Debug, PartialEq)]
pub struct Mark { pub ppq: Num, pub pitch: Num, pub effect: Option<Vec<u8>>, pub text: Vec<u8>, pub class: Option<Vec<u8>> }

fn word(c: u8) -> bool { c.is_ascii_alphanumeric() || c == b'_' || c == b'-' }
/// "%XX" as its byte (mark_unescape)
fn unescape(s: &[u8]) -> Vec<u8> {
    let (mut out, mut i) = (Vec::with_capacity(s.len()), 0);
    while i < s.len() {
        if s[i] == b'%' && i + 2 < s.len() && s[i + 1].is_ascii_hexdigit() && s[i + 2].is_ascii_hexdigit() {
            out.push(u8::from_str_radix(std::str::from_utf8(&s[i + 1..i + 3]).unwrap_or("0"), 16).unwrap_or(0));
            i += 3;
        } else { out.push(s[i]); i += 1 }
    }
    out
}
/// "[^%w%._ -]" as %XX (mark_escape)
fn escape(s: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    for &c in s {
        if c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b' ' | b'-') { out.push(c) } else { out.extend(format!("%{c:02X}").as_bytes()) }
    }
    out
}
/// the custom markings ("[^;]+" records, "^([%-%d%.]+)|([%-%d]+)|([%w_%-]*)|(.*)$", a label's
/// class after its last bar where it is one: "^([^|]*)|([%w_%-]+)$")
pub fn custom_marks(v: &[u8]) -> Vec<Mark> {
    let mut out = Vec::new();
    for rec in v.split(|&c| c == b';').filter(|r| !r.is_empty()) {
        let Some(a) = run(rec, 0, |c| c.is_ascii_digit() || c == b'-' || c == b'.') else { continue };
        if !at(rec, a, b'|') { continue }
        let Some(b) = run(rec, a + 1, |c| c.is_ascii_digit() || c == b'-') else { continue };
        if !at(rec, b, b'|') { continue }
        let c = run(rec, b + 1, word).unwrap_or(b + 1);
        if !at(rec, c, b'|') { continue }
        let (Some(ppq), Some(pitch)) = (tonumber(&rec[..a]), tonumber(&rec[a + 1..b])) else { continue };
        let rest = &rec[c + 1..];
        let (label, class) = match rest.iter().position(|&x| x == b'|') {
            Some(k) if k + 1 < rest.len() && rest[k + 1..].iter().all(|&x| word(x)) => (&rest[..k], Some(rest[k + 1..].to_vec())),
            _ => (rest, None),
        };
        let effect = &rec[b + 1..c];
        out.push(Mark { ppq, pitch, effect: (!effect.is_empty()).then(|| effect.to_vec()), text: unescape(label), class });
    }
    out
}

/// "%.3f"
fn f3(x: f64) -> String { if x.is_finite() { format!("{x:.3}") } else if x.is_nan() { "nan".into() } else if x < 0.0 { "-inf".into() } else { "inf".into() } }
/// the custom markings' text (S.write_custom_marks): "%.3f|%d|effect|label[|class]" sorted; fails
/// where the Lua's does (a pitch with no integer representation)
pub fn custom_marks_text(marks: &[Mark]) -> Result<Vec<u8>, String> {
    let mut parts = Vec::new();
    for m in marks {
        let pitch = match lua_key(m.pitch) { Num::I(p) => p, Num::F(_) => return Err("take: a pitch with no integer representation".into()) };
        let mut p = format!("{}|{pitch}|", f3(m.ppq.f())).into_bytes();
        p.extend(m.effect.as_deref().unwrap_or_default());
        p.push(b'|');
        p.extend(escape(&m.text));
        if let Some(c) = &m.class { p.push(b'|'); p.extend(c) }
        parts.push(p);
    }
    parts.sort();
    Ok(parts.join(&b";"[..]))
}
/// same_mark: a marking matching a target (where, pitch, text and class)
fn same(m: &Mark, t: &Mark) -> bool {
    (m.ppq.f() - t.ppq.f()).abs() < 0.5 && num_eq(m.pitch, t.pitch) && m.text == t.text
        && m.class.as_deref().unwrap_or_default() == t.class.as_deref().unwrap_or_default()
}
/// S.remove_custom_marks: the text to write (None: nothing removed, nothing written)
pub fn remove_custom_marks(h: &dyn Host, clip: Clip, targets: &[Mark]) -> Result<Option<Vec<u8>>, String> {
    let mut existing = custom_marks(&get(h, clip, "custom_marks"));
    let mut removed = false;
    for t in targets {
        if let Some(i) = existing.iter().rposition(|m| same(m, t)) { existing.remove(i); removed = true }
    }
    if removed { custom_marks_text(&existing).map(Some) } else { Ok(None) }
}
/// S.move_custom_marks: the text to write (None: nothing moved)
pub fn move_custom_marks(h: &dyn Host, clip: Clip, targets: &[Mark], ppq: Num, pitch: Option<Num>) -> Result<Option<Vec<u8>>, String> {
    let mut existing = custom_marks(&get(h, clip, "custom_marks"));
    let mut moving = Vec::new();
    for t in targets {
        if let Some(i) = existing.iter().rposition(|m| same(m, t)) {
            let mut m = existing.remove(i);
            m.ppq = ppq;
            if let Some(p) = pitch { m.pitch = p }
            moving.push(m);
        }
    }
    if moving.is_empty() { return Ok(None) }
    existing.extend(moving);
    custom_marks_text(&existing).map(Some)
}

// ---- across ----

fn lua_str(b: &[u8], out: &mut String) { profiles::lua(&Value::Str(b.to_vec()), out) }
fn lua_opt(n: Option<Num>, out: &mut String) { match n { Some(n) => n.lua(out), None => out.push_str("nil") } }

/// one reader's answer as a Lua chunk, by name (S.<name>)
pub fn read_lua(h: &dyn Host, clip: Clip, reader: &str) -> Result<String, String> {
    let mut o = String::from("return {");
    match reader {
        "spellings" => for (k, s) in spellings(&get(h, clip, "spell")) { o.push('['); lua_str(&k, &mut o); o.push_str("]="); s.lua(&mut o); o.push(',') },
        "written" => for (k, (w, p)) in written(&get(h, clip, "written")) {
            o.push('[');
            lua_str(&k, &mut o);
            o.push_str("]={w=");
            lua_opt(w, &mut o);
            o.push_str(",p=");
            lua_opt(p, &mut o);
            o.push_str("},");
        },
        "crossed" => for (k, d) in crossed(&get(h, clip, "cross")) { o.push('['); k.0.lua(&mut o); o.push_str("]="); d.lua(&mut o); o.push(',') },
        "looks" => for (k, f) in looks(&get(h, clip, "notation")) { o.push('['); lua_str(&k, &mut o); o.push_str("]="); lua_str(&f, &mut o); o.push(',') },
        "graces" => for (k, g) in graces(&get(h, clip, "grace")) { o.push('['); k.0.lua(&mut o); o.push_str("]="); lua_str(&g, &mut o); o.push(',') },
        "voices" => for t in voices(&get(h, clip, "voice")) { o.push('['); lua_str(&t, &mut o); o.push_str("]=2,") },
        "ornaments" => {
            let (marks, gen, ends) = ornaments(&get(h, clip, "ornament"), &get(h, clip, "ornnotes"));
            for (k, m) in marks { o.push('['); k.0.lua(&mut o); o.push_str("]="); lua_str(&m, &mut o); o.push(',') }
            o.push_str("},{");
            for t in gen { o.push('['); lua_str(&t, &mut o); o.push_str("]=true,") }
            o.push_str("},{");
            for (k, e) in ends { o.push('['); k.0.lua(&mut o); o.push_str("]="); e.lua(&mut o); o.push(',') }
        }
        "custom_marks" => for m in custom_marks(&get(h, clip, "custom_marks")) {
            o.push_str("{ppq=");
            m.ppq.lua(&mut o);
            o.push_str(",pitch=");
            m.pitch.lua(&mut o);
            if let Some(e) = &m.effect { o.push_str(",effect="); lua_str(e, &mut o) }
            o.push_str(",text=");
            lua_str(&m.text, &mut o);
            if let Some(c) = &m.class { o.push_str(",class="); lua_str(c, &mut o) }
            o.push_str("},");
        },
        _ => return Err(format!("take: no reader {reader:?}")),
    }
    o.push('}');
    Ok(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_the_lua_reads_them() {
        assert_eq!(spellings(b"10:60:2 -5:61:3x 1:2:x"), vec![(b"10:60".to_vec(), Num::I(2)), (b"-5:61".to_vec(), Num::I(3))]);
        assert_eq!(looks(b"10/2:ud 12/:b 5:n"), vec![(b"10/2".to_vec(), b"ud".to_vec()), (b"12/".to_vec(), b"b".to_vec()), (b"5".to_vec(), b"n".to_vec())]);
        let (m, _, e) = ornaments(b"10:trill:1:2:30 10:mordent:1:2:- 5:x:1", b"");
        assert_eq!(m.len(), 1);
        assert!(e.is_empty(), "a later \"-\" end takes the earlier out");
        assert_eq!(escape(b"a|b;c%"), b"a%7Cb%3Bc%25");
        assert_eq!(unescape(b"%%41%4"), b"%A%4");
    }
}
