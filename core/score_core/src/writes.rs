//! What the editor writes to a track for the score (score/source.lua's writers, ported:
//! docs/HOSTS.md, phase 3): a lyric, a marking moved by hand, an 8va line, a clef change, a
//! hairpin as text, a slur flipped or reshaped, the transposition. Each works out what the track
//! (and, for clef changes and 8va lines, its takes) will keep, from what they keep now (read as
//! track.rs reads it), the Lua's step for step: the same merging, order and number formats (C's
//! printf). It writes nothing itself: it gives back the writes, for the act to make where the
//! editor's undo sees them (undo.rs's set_track). (tests/test_writes_core.py compared the two until the Lua's went,
//! 2026-12-11: docs/HOSTS.md phase 6 step 7.)

use std::fmt::Write;

use score_host::{Host, Track};

use crate::profiles::c_g;
use crate::theory::{self, TPQ};
use crate::track::{self, Num};
use crate::util::lua_sort;

/// one write: on the track (0) or the hand given (its number), the take of its item (when Some),
/// the key (after "P_EXT:ScoreEditor."), the value
pub struct Write1 { pub trk: usize, pub item: Option<i32>, pub key: String, pub value: Vec<u8> }

/// a writer's writes, in order, and what it answers (set_transposition's: whether it could)
#[derive(Default)]
pub struct Plan { pub writes: Vec<Write1>, pub ret: Option<bool> }

fn ticks(qn: f64) -> i64 { (qn * TPQ as f64 + 0.5).floor() as i64 }
fn qn(tick: i64) -> f64 { tick as f64 / TPQ as f64 }
fn track_write(key: &str, value: Vec<u8>) -> Write1 { Write1 { trk: 0, item: None, key: key.to_string(), value } }

/// a verse's lyric at tick (S.set_lyric): text empty, none there
pub fn set_lyric(h: &dyn Host, t: Track, tick: f64, verse: i64, text: &[u8], hyphen: bool, extend: bool) -> Plan {
    let mut out = Vec::new();
    let line = |out: &mut Vec<u8>, q: f64, verse: i64, hy: bool, ex: bool, text: &[u8]| {
        out.extend(c_g(q, 6).as_bytes());
        out.push(b'\t');
        if hy { out.push(b'-') }
        if ex { out.push(b'_') }
        if verse > 1 { out.extend(verse.to_string().as_bytes()) }
        out.push(b'\t');
        out.extend(text);
        out.push(b'\n');
    };
    for l in track::lyrics(h, t) {
        if l.tick as f64 != tick || l.verse != verse { line(&mut out, qn(l.tick), l.verse, l.hyphen, l.extend, &l.text) }
    }
    let text: Vec<u8> = text.iter().map(|&c| if c == b'\t' || c == b'\n' { b' ' } else { c }).collect();
    if !text.is_empty() { line(&mut out, tick / TPQ as f64, verse, hyphen, extend, &text) }
    Plan { writes: vec![track_write("lyrics", out)], ret: None }
}

/// "%%", "=" and ";" in a key as %XX (esc)
fn esc(k: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(k.len());
    for &c in k {
        if matches!(c, b'%' | b'=' | b';') { out.extend(format!("%{c:02X}").as_bytes()) } else { out.push(c) }
    }
    out
}

/// a marking moved by hand (S.set_mark_offset): spaces None or 0, back where the layout puts it
pub fn set_mark_offset(h: &dyn Host, t: Track, which: &str, key: &[u8], spaces: Option<f64>) -> Plan {
    let mut map: Vec<(Vec<u8>, f64)> = track::mark_offsets(h, t, which).into_iter().map(|(k, v)| (k, v.f())).collect();
    map.retain(|(k, _)| k != key);
    if let Some(s) = spaces.filter(|s| s.abs() > 1e-6) { map.push((key.to_vec(), s)) }
    let mut parts: Vec<Vec<u8>> = map.iter().map(|(k, v)| {
        let mut p = esc(k);
        p.push(b'=');
        p.extend(c_g(*v, 6).as_bytes());
        p.push(b';');
        p
    }).collect();
    parts.sort();
    Plan { writes: vec![track_write(which, parts.concat())], ret: None }
}

/// entries kept by where they start, each in its item's take, else the track (store): the takes'
/// writes (those whose value changes) and the track's rest
fn store<E>(h: &dyn Host, t: Track, key: &str, list: &[E], tick_of: impl Fn(&E) -> i64,
            put: impl Fn(score_host::Clip, &E) -> String, keep: impl Fn(&E) -> String) -> (Vec<Write1>, Vec<String>) {
    let items: Vec<(i32, score_host::Clip, i64, i64)> = h.track_items(t).into_iter().filter_map(|(i, c)| {
        let (a, b) = h.clip_span(c)?;
        Some((i, c, ticks(a), ticks(b)))
    }).collect();
    let mut per: Vec<Option<String>> = vec![None; items.len()];
    let mut rest = Vec::new();
    for e in list {
        let tick = tick_of(e);
        match items.iter().position(|it| tick >= it.2 && tick < it.3) {
            Some(k) => per[k].get_or_insert_with(String::new).push_str(&put(items[k].1, e)),
            None => rest.push(keep(e)),
        }
    }
    let mut writes = Vec::new();
    for (k, it) in items.iter().enumerate() {
        let v = per[k].clone().unwrap_or_default();
        let now = h.clip_get_bytes(it.1, &format!("ScoreEditor.{key}")).unwrap_or_default();
        if v.as_bytes() != now.as_slice() { writes.push(Write1 { trk: 0, item: Some(it.0), key: key.to_string(), value: v.into_bytes() }) }
    }
    (writes, rest)
}
fn tick_ppq(h: &dyn Host, clip: score_host::Clip, tick: i64) -> f64 { h.clip_ppq(clip, qn(tick)).unwrap_or(0.0) }

/// an 8va (dir 1; 15ma: 2) or 8vb (-1; 15mb: -2) line from t1 to t2, or none (0): the lines it overlaps go (S.set_ottava)
pub fn set_ottava(h: &dyn Host, t: Track, which: &str, t1: i64, t2: i64, dir: i64) -> Plan {
    let mut list: Vec<(i64, i64, i64)> = track::ottavas(h, t, which).into_iter().filter(|o| o.1 <= t1 || o.0 >= t2).collect();
    if dir != 0 { list.push((t1, t2, dir)) }
    lua_sort(&mut list, |a, b| a.0 < b.0);
    let (mut writes, rest) = store(h, t, which, &list, |o| o.0,
        |c, o| format!("{}:{}:{};", c_g(tick_ppq(h, c, o.0), 10), c_g(tick_ppq(h, c, o.1), 10), o.2),
        |o| format!("{}:{}:{};", c_g(qn(o.0), 6), c_g(qn(o.1), 6), o.2));
    writes.push(track_write(which, rest.concat().into_bytes()));
    Plan { writes, ret: None }
}

/// a clef change at tick, or none there (S.set_clef_change)
pub fn set_clef_change(h: &dyn Host, t: Track, which: &str, tick: i64, clef: Option<&str>) -> Plan {
    let mut list: Vec<(i64, String)> = track::clef_changes(h, t, which).into_iter().filter(|c| c.0 != tick).collect();
    if let Some(c) = clef { list.push((tick, c.to_string())) }
    lua_sort(&mut list, |a, b| a.0 < b.0);
    let (mut writes, rest) = store(h, t, which, &list, |c| c.0,
        |clip, c| format!("{}:{};", c_g(tick_ppq(h, clip, c.0), 10), c.1),
        |c| format!("{}:{}", c_g(qn(c.0), 6), c.1));
    writes.push(track_write(which, rest.join(";").into_bytes()));
    Plan { writes, ret: None }
}

/// ticks as "%.<p>g" QN, sorted, spaces between
fn qn_list(mut set: Vec<i64>, p: i32) -> Vec<u8> {
    set.sort_unstable();
    set.dedup();
    set.iter().map(|&t| c_g(qn(t), p)).collect::<Vec<_>>().join(" ").into_bytes()
}

/// the hairpin starting at tick written as text (on) or as a wedge (off: on the hands' tracks too,
/// hands: a keyboard's, by their number) (S.set_text_pin)
pub fn set_text_pin(h: &dyn Host, t: Track, tick: f64, on: bool, hands: &[Track]) -> Plan {
    let tick = (tick + 0.5).floor() as i64;
    let mut tracks = vec![(0, t)];
    if !on { tracks.extend(hands.iter().enumerate().filter(|(_, &x)| x != t).map(|(i, &x)| (i + 1, x))) }
    let mut writes = Vec::new();
    for (i, &(k, tr)) in tracks.iter().enumerate() {
        let mut set = track::text_pins(h, tr);
        let want = on && i == 0;
        if set.contains(&tick) != want {
            if want { set.push(tick) } else { set.retain(|&x| x != tick) }
            writes.push(Write1 { trk: k, item: None, key: "pins_text".into(), value: qn_list(set, 10) });
        }
    }
    Plan { writes, ret: None }
}

/// "%.3f" without its trailing zeros (and its point, then): gsub("%.?0+$", "")
fn f3(v: f64) -> String {
    let s = format!("{v:.3}");
    let z = s.trim_end_matches('0').len();
    if z == s.len() { return s }
    let cut = if z > 0 && s.as_bytes()[z - 1] == b'.' { z - 1 } else { z };
    s[..cut].to_string()
}

/// the shape of the slur starting at tick (offsets: 8 numbers; None, or all within 0.0005: its own)
/// (S.set_slur_shape); fails where the Lua's does (fewer than 8)
pub fn set_slur_shape(h: &dyn Host, t: Track, which: &str, tick: i64, offsets: Option<&[f64]>) -> Result<Plan, String> {
    let mut map: Vec<(i64, Vec<f64>)> = track::slur_shapes(h, t, which).into_iter().map(|(k, v)| (k, v.iter().map(|n: &Num| n.f()).collect())).collect();
    map.retain(|(k, _)| *k != tick);
    let moved = offsets.is_some_and(|o| o.iter().any(|v| v.abs() >= 0.0005));
    if moved { map.push((tick, offsets.unwrap_or(&[]).to_vec())) }
    map.sort_by_key(|(k, _)| *k);
    let mut parts = Vec::new();
    for (k, o) in &map {
        if o.len() < 8 { return Err("writes: a slur's shape without its 8 numbers".into()) }
        let mut p = c_g(qn(*k), 6);
        p.push(':');
        p.push_str(&o[..8].iter().map(|&v| f3(v)).collect::<Vec<_>>().join(","));
        parts.push(p);
    }
    Ok(Plan { writes: vec![track_write(which, parts.join(";").into_bytes())], ret: None })
}

/// the slur starting at tick flipped to its notes' other side, its shape back to its own
/// (S.toggle_slur_flip)
pub fn toggle_slur_flip(h: &dyn Host, t: Track, which: &str, tick: i64) -> Result<Plan, String> {
    let mut set = track::slur_flips(h, t, which);
    if set.contains(&tick) { set.retain(|&x| x != tick) } else { set.push(tick) }
    let mut plan = Plan { writes: vec![track_write(&format!("{which}_flip"), qn_list(set, 6))], ret: None };
    plan.writes.extend(set_slur_shape(h, t, which, tick, None)?.writes);
    Ok(plan)
}

/// the instrument's transposition (S.set_transposition): None, concert pitch; false (nothing
/// written) for one that isn't an interval
pub fn set_transposition(semis: Option<f64>, steps: Option<f64>) -> Plan {
    match semis {
        None => Plan { writes: vec![track_write("transposition", Vec::new())], ret: Some(true) },
        Some(s) => match theory::transpose_interval(s, steps.unwrap_or(f64::NAN)) {
            None => Plan { writes: Vec::new(), ret: Some(false) },
            Some(i) => Plan { writes: vec![track_write("transposition", format!("{}:{}", i.semis, i.steps).into_bytes())], ret: Some(true) },
        },
    }
}

/// a writer by name, its arguments as JSON (strings as hex: any bytes), on the track and the
/// hands given
pub fn plan(h: &dyn Host, t: Track, op: &serde_json::Value, hands: &[Track]) -> Result<Plan, String> {
    let s = |k: &str| op.get(k).and_then(|v| v.as_str());
    let hex = |k: &str| -> Option<Vec<u8>> {
        let v = s(k)?;
        (0..v.len() / 2).map(|i| u8::from_str_radix(&v[2 * i..2 * i + 2], 16).ok()).collect()
    };
    let f = |k: &str| op.get(k).and_then(|v| v.as_f64());
    let b = |k: &str| op.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
    let tick = || f("tick").ok_or("writes: no tick");
    let int = |x: f64| -> Result<i64, String> { if x == x.floor() && x.is_finite() { Ok(x as i64) } else { Err(format!("writes: {x} isn't a tick")) } };
    let which = |d: &str| s("which").unwrap_or(d).to_string();
    match s("op").unwrap_or("") {
        "lyric" => Ok(set_lyric(h, t, tick()?, f("verse").map_or(1, |v| v as i64), &hex("text").unwrap_or_default(), b("hyphen"), b("extend"))),
        "mark_offset" => Ok(set_mark_offset(h, t, &which("marks_dy"), &hex("key").ok_or("writes: no key")?, f("spaces"))),
        "ottava" => Ok(set_ottava(h, t, &which("ottava"), int(f("t1").ok_or("writes: no t1")?)?, int(f("t2").ok_or("writes: no t2")?)?,
                                  int(f("dir").unwrap_or(0.0))?)),
        "clef_change" => {
            let clef = hex("clef").map(|b| String::from_utf8_lossy(&b).into_owned());
            Ok(set_clef_change(h, t, &which("clefs"), int(tick()?)?, clef.as_deref()))
        }
        "text_pin" => Ok(set_text_pin(h, t, tick()?, b("on"), hands)),
        "slur_shape" => {
            let offs: Option<Vec<f64>> = op.get("offsets").and_then(|v| v.as_array()).map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect());
            set_slur_shape(h, t, &which("slurs"), int(tick()?)?, offs.as_deref())
        }
        "slur_flip" => toggle_slur_flip(h, t, &which("slurs"), int(tick()?)?),
        "transposition" => Ok(set_transposition(f("semis"), f("steps"))),
        other => Err(format!("writes: no writer {other:?}")),
    }
}

/// the plan as a Lua chunk: "return { writes = { { trk =, item =, key =, value = }... }, ret = }"
pub fn plan_lua(p: &Plan) -> String {
    let mut o = String::from("return {writes={");
    for w in &p.writes {
        let _ = write!(o, "{{trk={},", w.trk);
        if let Some(i) = w.item { let _ = write!(o, "item={i},"); }
        o.push_str("key=");
        crate::profiles::lua(&crate::profiles::Value::Str(w.key.clone().into_bytes()), &mut o);
        o.push_str(",value=");
        crate::profiles::lua(&crate::profiles::Value::Str(w.value.clone()), &mut o);
        o.push_str("},");
    }
    o.push('}');
    if let Some(r) = p.ret { let _ = write!(o, ",ret={r}"); }
    o.push('}');
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_as_the_lua_writes_them() {
        assert_eq!(f3(1.5), "1.5");
        assert_eq!(f3(2.0), "2");
        assert_eq!(f3(0.0), "0");
        assert_eq!(f3(-0.0), "-0");
        assert_eq!(f3(100.0), "100");
        assert_eq!(f3(10.25), "10.25");
        assert_eq!(c_g(0.5, 6), "0.5");
        assert_eq!(c_g(1.0 / 3.0, 6), "0.333333");
        assert_eq!(c_g(1234567.0, 6), "1.23457e+06");
        assert_eq!(c_g(480.0 / 960.0, 10), "0.5");
        assert_eq!(esc(b"a%b=c;d"), b"a%25b%3Dc%3Bd");
    }
}
