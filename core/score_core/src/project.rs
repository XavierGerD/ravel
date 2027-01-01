//! What the project keeps for the score (score/source.lua's project readers and writers, ported):
//! which tracks the view shows, the hidden markings, line and page
//! breaks and the bars kept on a page, the staves hidden when empty, the room above a staff on a
//! line, the credits, the key changes, the bars resized by hand, the tempo texts and the beats
//! their markings count. Read through the host as the Lua's patterns read them (`string.gmatch` in
//! the C locale) and its `tonumber`; the writers work out the values the Lua would write (the same
//! order and C's printf) and give them back, for the act to make where the editor's undo sees them
//! (undo.rs's set_project).
//! tests/test_project_core.py compares the two.

use std::fmt::Write;

use score_host::Host;

use crate::layer;
use crate::profiles::{self, c_g, Value};
use crate::theory::TPQ;
use crate::track::{at, gmatch, run, tonumber, Num};
use crate::util::lua_sort;

/// tostring of a number, as Lua 5.4 writes it
pub(crate) fn lua_tostring(n: Num) -> String { layer::lua_tostring(match n { Num::I(v) => layer::Num::I(v), Num::F(v) => layer::Num::F(v) }) }

const SECTION: &str = "ScoreEditor";
/// the credits' keys, in the Lua's order (S.CREDITS)
pub const CREDITS: [&str; 4] = ["title", "subtitle", "composer", "lyricist"];

fn get(h: &dyn Host, key: &str) -> Vec<u8> { h.project_get_bytes(SECTION, key).unwrap_or_default() }
/// the score's data the project keeps under key, as its bytes ("" when none)
pub fn text(h: &dyn Host, key: &str) -> Vec<u8> { get(h, key) }

// ---- numbers as Lua compares them, and as table keys ----

const TWO63: f64 = 9_223_372_036_854_775_808.0;

/// a float key as Lua keeps it: an integer when it is one (t[2.0] is t[2])
pub fn key(n: Num) -> Num {
    match n {
        Num::F(f) if f.fract() == 0.0 && (-TWO63..TWO63).contains(&f) => Num::I(f as i64),
        n => n,
    }
}
/// Lua's ==
pub fn num_eq(a: Num, b: Num) -> bool {
    match (key(a), key(b)) {
        (Num::I(x), Num::I(y)) => x == y,
        (Num::F(x), Num::F(y)) => x == y,
        _ => false,                                 // (an integer and a float that isn't one)
    }
}
/// Lua's <, exactly (an integer against a float as numbers, not as floats)
pub fn num_lt(a: Num, b: Num) -> bool {
    fn int_lt_float(x: i64, y: f64) -> bool {
        if y.is_nan() { return false }
        if y >= TWO63 { return true }
        if y < -TWO63 { return false }
        if y.fract() == 0.0 { x < y as i64 } else { x <= y.floor() as i64 }
    }
    fn float_lt_int(x: f64, y: i64) -> bool {
        if x.is_nan() { return false }
        if x >= TWO63 { return false }
        if x < -TWO63 { return true }
        if x.fract() == 0.0 { (x as i64) < y } else { x.ceil() as i64 <= y }
    }
    match (a, b) {
        (Num::I(x), Num::I(y)) => x < y,
        (Num::F(x), Num::F(y)) => x < y,
        (Num::I(x), Num::F(y)) => int_lt_float(x, y),
        (Num::F(x), Num::I(y)) => float_lt_int(x, y),
    }
}
/// t[k] = v on a list kept as a Lua table: v None takes k out
fn put<V>(map: &mut Vec<(Num, V)>, k: Num, v: Option<V>) {
    let old = map.iter().position(|(o, _)| num_eq(*o, k));
    match (old, v) {
        (Some(i), Some(v)) => map[i].1 = v,
        (Some(i), None) => { map.remove(i); }
        (None, Some(v)) => map.push((key(k), v)),
        (None, None) => {}
    }
}
/// math.floor(n * TPQ + 0.5), as Lua works it out (an integer times TPQ wraps; the floor an
/// integer where it fits)
fn ticks_of(n: Num) -> Num {
    let x = match n { Num::I(v) => v.wrapping_mul(TPQ) as f64 + 0.5, Num::F(v) => v * TPQ as f64 + 0.5 };
    key(Num::F(x.floor()))
}

// ---- the readers ----

fn digits(b: &[u8], i: usize) -> Option<usize> { run(b, i, |c| c.is_ascii_digit()) }
fn letters(b: &[u8], i: usize) -> Option<usize> { run(b, i, |c| c.is_ascii_alphabetic()) }
fn space(c: u8) -> bool { matches!(c, b' ' | 9..=13) }

/// the runs of bytes `keep` takes, once each (a set, in the order first met)
fn runs(v: &[u8], keep: impl Fn(u8) -> bool) -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = Vec::new();
    for k in gmatch(v, |i| run(v, i, &keep).map(|e| (e, v[i..e].to_vec()))) {
        if !out.contains(&k) { out.push(k) }
    }
    out
}

/// the hidden markings' keys (S.hidden_marks): "[^\n]+"
pub fn hidden_marks(h: &dyn Host) -> Vec<Vec<u8>> { runs(&get(h, "hidden_marks"), |c| c != b'\n') }
/// the staves hidden when empty (S.hide_staves): "%S+"
pub fn hide_staves(h: &dyn Host) -> Vec<Vec<u8>> { runs(&get(h, "hide_staves"), |c| !space(c)) }

/// "(%d+):(%a+)" in the breaks' text: each bar and what follows it
fn break_entries(v: &[u8]) -> Vec<(Num, Vec<u8>)> {
    gmatch(v, |i| {
        let a = digits(v, i)?;
        if !at(v, a, b':') { return None }
        let e = letters(v, a + 1)?;
        Some((e, (tonumber(&v[i..a])?, v[a + 1..e].to_vec())))
    })
}
/// line and page breaks by hand (S.breaks): { [bar] = kind }, "hold" left out, the last at a bar kept
pub fn breaks(h: &dyn Host) -> Vec<(Num, Vec<u8>)> {
    let mut out = Vec::new();
    for (n, k) in break_entries(&get(h, "breaks")) {
        if k != b"hold" { put(&mut out, n, Some(k)) }
    }
    out
}
/// the bars kept on one page (S.page_holds): "(%d+):hold"
pub fn page_holds(h: &dyn Host) -> Vec<Num> {
    let v = get(h, "breaks");
    let mut out: Vec<(Num, ())> = Vec::new();
    for n in gmatch(&v, |i| {
        let a = digits(&v, i)?;
        (v[a..].starts_with(b":hold")).then(|| (a + 5, tonumber(&v[i..a])))
    }).into_iter().flatten() {
        put(&mut out, n, Some(()))
    }
    out.into_iter().map(|(n, _)| n).collect()
}

/// "([^=;]+)=([%-%d%.]+);": { [key] = number }, the last of a key kept (one Lua can't read: none)
fn keyed(v: &[u8]) -> Vec<(Vec<u8>, Num)> {
    let mut out: Vec<(Vec<u8>, Num)> = Vec::new();
    for (k, n) in gmatch(v, |i| {
        let a = run(v, i, |c| c != b'=' && c != b';')?;
        if !at(v, a, b'=') { return None }
        let b = run(v, a + 1, |c| c.is_ascii_digit() || c == b'-' || c == b'.')?;
        at(v, b, b';').then(|| (b + 1, (v[i..a].to_vec(), tonumber(&v[a + 1..b]))))
    }) {
        let old = out.iter().position(|(o, _)| *o == k);
        match (old, n) {
            (Some(i), Some(n)) => out[i].1 = n,
            (Some(i), None) => { out.remove(i); }
            (None, Some(n)) => out.push((k, n)),
            (None, None) => {}
        }
    }
    out
}
/// the room above a staff on a line, by hand (S.line_gaps): { ["bar:staff"] = spaces }
pub fn line_gaps(h: &dyn Host) -> Vec<(Vec<u8>, Num)> { keyed(&get(h, "line_gaps")) }

/// the credits (S.credits): each, or None when empty
pub fn credits(h: &dyn Host) -> Vec<(&'static str, Option<Vec<u8>>)> {
    CREDITS.iter().map(|&k| (k, Some(get(h, &format!("credit_{k}"))).filter(|v| !v.is_empty()))).collect()
}

/// the key changes: "(%d+):(%-?%d+)", sorted by bar as table.sort leaves them
pub fn key_changes(h: &dyn Host) -> Vec<(Num, Num)> {
    let v = get(h, "keys");
    let mut out: Vec<(Num, Num)> = gmatch(&v, |i| {
        let a = digits(&v, i)?;
        if !at(&v, a, b':') { return None }
        let s = a + 1 + usize::from(at(&v, a + 1, b'-'));
        let e = digits(&v, s)?;
        Some((e, (tonumber(&v[i..a])?, tonumber(&v[a + 1..e])?)))
    });
    lua_sort(&mut out, |a, b| num_lt(a.0, b.0));
    out
}

/// the bars resized by hand (S.bar_widths): "([%d%.]+):([%d%.]+)" -> { [tick] = factor }; fails
/// where the Lua's does (a place that isn't a number: arithmetic on nil)
pub fn bar_widths(h: &dyn Host) -> Result<Vec<(Num, Num)>, String> {
    let v = get(h, "bar_widths");
    let set = |c: u8| c.is_ascii_digit() || c == b'.';
    let mut out = Vec::new();
    for (q, f) in gmatch(&v, |i| {
        let a = run(&v, i, set)?;
        if !at(&v, a, b':') { return None }
        let b = run(&v, a + 1, set)?;
        Some((b, (tonumber(&v[i..a]), tonumber(&v[a + 1..b]))))
    }) {
        let q = q.ok_or("project: a bar width's place isn't a number")?;
        put(&mut out, ticks_of(q), f);
    }
    Ok(out)
}

/// the key of the room by hand before the notes at a tick
pub const NOTE_SPACE: &str = "note_space";
/// the room by hand before the notes at a tick (a note dragged sideways): "quarters:spaces;..." ->
/// (tick, spaces more, or less, than the score gives), by tick; what isn't read left out
pub fn note_space(h: &dyn Host) -> Vec<(i64, f64)> { note_space_of(&get(h, NOTE_SPACE)) }
pub fn note_space_of(v: &[u8]) -> Vec<(i64, f64)> {
    let mut out: Vec<(i64, f64)> = String::from_utf8_lossy(v).split(';').filter_map(|e| {
        let (q, s) = e.split_once(':')?;
        let (q, s) = (q.trim().parse::<f64>().ok()?, s.trim().parse::<f64>().ok()?);
        (q.is_finite() && q >= 0.0 && s.is_finite()).then(|| ((q * TPQ as f64 + 0.5).floor() as i64, s))
    }).collect();
    out.sort_by_key(|e| e.0);
    out.dedup_by_key(|e| e.0);
    out
}
/// ...as it's kept: those not 0 (within a hundredth of a space), by tick
pub fn note_space_text(list: &[(i64, f64)]) -> Vec<u8> {
    let mut list: Vec<(i64, f64)> = list.iter().copied().filter(|e| e.1.abs() >= 0.005).collect();
    list.sort_by_key(|e| e.0);
    let parts: Vec<String> = list.iter().map(|(t, s)| format!("{}:{}", c_g(*t as f64 / TPQ as f64, 10), c_g(*s, 4))).collect();
    parts.join(";").into_bytes()
}
/// the room a barline dragged on the pages moves (barline_drag.rs), each by the tick a bar starts at, in spaces, as
/// note_space has it ("quarters:spaces;..."): a bar's width on its line more (or less) than its line gives it
/// (BAR_ROOM), the room before a line starting at that bar (LINE_BEFORE), after one ending at that bar (LINE_AFTER)
pub const BAR_ROOM: &str = "bar_room";
pub const LINE_BEFORE: &str = "line_before";
pub const LINE_AFTER: &str = "line_after";
/// one of those, by tick
pub fn room(h: &dyn Host, key: &str) -> Vec<(i64, f64)> { note_space_of(&get(h, key)) }
/// one of those with `by` spaces more at each of these ticks (what comes to nothing left out)
pub fn add_room(h: &dyn Host, key: &str, by: &[(i64, f64)]) -> Writes {
    let mut list = room(h, key);
    for &(tick, s) in by {
        match list.iter_mut().find(|e| e.0 == tick) { Some(e) => e.1 += s, None => list.push((tick, s)) }
    }
    vec![(key.into(), note_space_text(&list))]
}
/// those of the bars starting at these ticks let go
pub fn clear_room(h: &dyn Host, ticks: &[i64]) -> Writes {
    [BAR_ROOM, LINE_BEFORE, LINE_AFTER].into_iter().filter_map(|k| {
        let list = room(h, k);
        let kept: Vec<(i64, f64)> = list.iter().copied().filter(|e| !ticks.contains(&e.0)).collect();
        (kept.len() != list.len()).then(|| (k.into(), note_space_text(&kept)))
    }).collect()
}

/// the room before the notes at tick set (none: as the score spaces them)
pub fn set_note_space(h: &dyn Host, tick: i64, spaces: Option<f64>) -> Writes {
    let mut list: Vec<(i64, f64)> = note_space(h).into_iter().filter(|e| e.0 != tick).collect();
    if let Some(s) = spaces { list.push((tick, s)) }
    vec![(NOTE_SPACE.into(), note_space_text(&list))]
}

/// one of the score's tempo texts (S.tempo_text's), its numbers None where Lua can't read them
pub type TempoText = crate::tempo::TempoText;
pub fn tempo_text(h: &dyn Host) -> Vec<TempoText> { crate::tempo::tempo_text(&get(h, "tempo_text")) }

/// the beats set by hand (S.tempo_beats): "([%d%.]+):([%d%.]+);" -> { [qn] = beat }; fails where
/// the Lua's does (a place that isn't a number: a nil key)
pub fn tempo_beats(h: &dyn Host) -> Result<Vec<(Num, Num)>, String> {
    let v = get(h, "tempo_beats");
    let set = |c: u8| c.is_ascii_digit() || c == b'.';
    let mut out = Vec::new();
    for (q, b) in gmatch(&v, |i| {
        let a = run(&v, i, set)?;
        if !at(&v, a, b':') { return None }
        let b = run(&v, a + 1, set)?;
        if !at(&v, b, b';') { return None }
        Some((b + 1, (tonumber(&v[i..a]), tonumber(&v[a + 1..b]))))
    }) {
        put(&mut out, q.ok_or("project: a tempo beat's place isn't a number")?, b);
    }
    Ok(out)
}

// ---- to Lua ----

fn lua_str(b: &[u8], out: &mut String) { profiles::lua(&Value::Str(b.to_vec()), out) }
fn lua_set(keys: &[Vec<u8>], out: &mut String) {
    out.push('{');
    for k in keys { out.push('['); lua_str(k, out); out.push_str("]=true,"); }
    out.push('}');
}
fn lua_num_map(map: &[(Num, Num)], out: &mut String) {
    out.push('{');
    for (k, v) in map { out.push('['); k.lua(out); out.push_str("]="); v.lua(out); out.push(',') }
    out.push('}');
}

/// one reader's answer as a Lua chunk, by name (S.<name>)
pub fn read_lua(h: &dyn Host, reader: &str) -> Result<String, String> {
    let mut out = String::from("return ");
    match reader {
        "hidden_marks" => lua_set(&hidden_marks(h), &mut out),
        "hide_staves" => lua_set(&hide_staves(h), &mut out),
        "breaks" => {
            out.push('{');
            for (n, k) in breaks(h) { out.push('['); n.lua(&mut out); out.push_str("]="); lua_str(&k, &mut out); out.push(',') }
            out.push('}');
        }
        "page_holds" => {
            out.push('{');
            for n in page_holds(h) { out.push('['); n.lua(&mut out); out.push_str("]=true,") }
            out.push('}');
        }
        "line_gaps" => {
            out.push('{');
            for (k, n) in line_gaps(h) { out.push('['); lua_str(&k, &mut out); out.push_str("]="); n.lua(&mut out); out.push(',') }
            out.push('}');
        }
        "credits" => {
            out.push('{');
            for (k, v) in credits(h) {
                if let Some(v) = v { let _ = write!(out, "{k}="); lua_str(&v, &mut out); out.push(',') }
            }
            out.push('}');
        }
        "bar_widths" => lua_num_map(&bar_widths(h)?, &mut out),
        "tempo_text" => {
            out.push('{');
            for t in tempo_text(h) {
                out.push_str("{kind=");
                lua_str(&t.kind, &mut out);
                for (name, n) in [("q1", t.q1), ("q2", t.q2), ("factor", t.factor)] {
                    if let Some(n) = n { let _ = write!(out, ",{name}="); n.lua(&mut out); }
                }
                out.push_str("},");
            }
            out.push('}');
        }
        "tempo_beats" => lua_num_map(&tempo_beats(h)?, &mut out),
        _ => return Err(format!("project: no reader {reader:?}")),
    }
    Ok(out)
}

// ---- the writers ----

/// a writer's writes, in order: (key under ScoreEditor, value)
pub type Writes = Vec<(String, Vec<u8>)>;

/// C's "%.<p>f"
pub fn c_f(x: f64, p: usize) -> String {
    if x.is_nan() { return if x.is_sign_negative() { "-nan".into() } else { "nan".into() } }
    if x.is_infinite() { return if x < 0.0 { "-inf".into() } else { "inf".into() } }
    format!("{x:.p$}")
}
/// strings sorted as table.sort sorts them (the C locale: byte by byte), joined
fn sorted_join(mut parts: Vec<Vec<u8>>, sep: &[u8]) -> Vec<u8> {
    parts.sort();
    parts.join(sep)
}
fn concat(n: Num, rest: &[u8]) -> Vec<u8> {
    let mut v = lua_tostring(n).into_bytes();
    v.extend(rest);
    v
}

/// S.set_hidden_marks: the hidden markings' keys sorted, one a line
pub fn set_hidden_marks(keys: Vec<Vec<u8>>) -> Writes { vec![("hidden_marks".into(), sorted_join(keys, b"\n"))] }
/// S.set_breaks: "bar:kind" and "bar:hold" sorted, by spaces (holds None: those kept now)
pub fn set_breaks(h: &dyn Host, map: &[(Num, Vec<u8>)], holds: Option<&[Num]>) -> Writes {
    let kept;
    let holds = match holds { Some(h) => h, None => { kept = page_holds(h); &kept } };
    let mut list: Vec<Vec<u8>> = map.iter().map(|(n, k)| { let mut r = b":".to_vec(); r.extend(k); concat(*n, &r) }).collect();
    list.extend(holds.iter().map(|n| concat(*n, b":hold")));
    vec![("breaks".into(), sorted_join(list, b" "))]
}
/// S.set_line_gaps: "key=%g;" sorted
pub fn set_line_gaps(map: &[(Vec<u8>, Num)]) -> Writes {
    let parts = map.iter().map(|(k, g)| { let mut p = k.clone(); p.push(b'='); p.extend(c_g(g.f(), 6).as_bytes()); p.push(b';'); p }).collect();
    vec![("line_gaps".into(), sorted_join(parts, b""))]
}
/// S.set_line_gap: one staff's room on a line (None or 0: none)
pub fn set_line_gap(h: &dyn Host, key: &[u8], spaces: Option<Num>) -> Writes {
    let mut map = line_gaps(h);
    map.retain(|(k, _)| k != key);
    if let Some(s) = spaces.filter(|s| !num_eq(*s, Num::I(0))) { map.push((key.to_vec(), s)) }
    set_line_gaps(&map)
}
/// S.set_key_change: the key change at a bar set (fifths) or taken out (None)
pub fn set_key_change(h: &dyn Host, bar: Num, fifths: Option<Num>) -> Writes {
    let mut list: Vec<(Num, Num)> = key_changes(h).into_iter().filter(|k| !num_eq(k.0, bar)).collect();
    if let Some(f) = fifths { list.push((bar, f)) }
    lua_sort(&mut list, |a, b| num_lt(a.0, b.0));
    let parts: Vec<Vec<u8>> = list.iter().map(|(b, f)| { let mut r = b":".to_vec(); r.extend(lua_tostring(*f).as_bytes()); concat(*b, &r) }).collect();
    vec![("keys".into(), parts.join(&b";"[..]))]
}
/// S.scale_bar_widths: the bars at these ticks, their factor times `by` (within 0.3 to 5), or back
/// to 1 (None)
pub fn scale_bar_widths(h: &dyn Host, ticks: &[Num], by: Option<f64>) -> Result<Writes, String> {
    let mut map: Vec<(Num, f64)> = bar_widths(h)?.into_iter().map(|(k, v)| (k, v.f())).collect();
    for &t in ticks {
        let now = map.iter().find(|(k, _)| num_eq(*k, t)).map(|e| e.1);
        let f = match by {
            // (math.max(0.3, math.min(5, x)), NaN as Lua's: min keeps 5, max then 5)
            Some(by) => { let x = now.unwrap_or(1.0) * by; let m = if x < 5.0 { x } else { 5.0 }; if 0.3 < m { m } else { 0.3 } }
            None => 1.0,
        };
        put(&mut map, t, ((f - 1.0).abs() > 1e-3).then_some(f));
    }
    let mut keys: Vec<(Num, f64)> = map;
    lua_sort(&mut keys, |a, b| num_lt(a.0, b.0));
    let parts: Vec<Vec<u8>> = keys.iter().map(|(t, f)| format!("{}:{}", c_g(t.f() / TPQ as f64, 6), c_g(*f, 4)).into_bytes()).collect();
    Ok(vec![("bar_widths".into(), parts.join(&b";"[..]))])
}
/// S.set_tempo_text: "kind:%.6f:%.6f:%.4f;" each (q2 None: q1; factor None: 1)
pub fn set_tempo_text(list: &[(Vec<u8>, f64, Option<f64>, Option<f64>)]) -> Writes {
    let mut v = Vec::new();
    for (kind, q1, q2, factor) in list {
        v.extend(kind);
        v.extend(format!(":{}:{}:{};", c_f(*q1, 6), c_f(q2.unwrap_or(*q1), 6), c_f(factor.unwrap_or(1.0), 4)).as_bytes());
    }
    vec![("tempo_text".into(), v)]
}
/// S.set_tempo_beat: the beat of the tempo marking at qn (None: none set), "%.6f:%.4f;" sorted
pub fn set_tempo_beat(h: &dyn Host, qn: Num, beat: Option<Num>) -> Result<Writes, String> {
    let mut map = tempo_beats(h)?;
    map.retain(|(q, _)| (q.f() - qn.f()).abs() >= 1e-4);
    if let Some(b) = beat { put(&mut map, qn, Some(b)) }
    let parts = map.iter().map(|(q, b)| format!("{}:{};", c_f(q.f(), 6), c_f(b.f(), 4)).into_bytes()).collect();
    Ok(vec![("tempo_beats".into(), sorted_join(parts, b""))])
}

/// ...the beat of the tempo marking at QN from, if it has one set, moved with it to QN to
pub fn move_tempo_beat(h: &dyn Host, from: f64, to: f64) -> Result<Option<Writes>, String> {
    let Some(beat) = tempo_beats(h)?.into_iter().find(|(q, _)| (q.f() - from).abs() < 1e-4).map(|e| e.1) else { return Ok(None) };
    let mut map = tempo_beats(h)?;
    map.retain(|(q, _)| (q.f() - from).abs() >= 1e-4 && (q.f() - to).abs() >= 1e-4);
    put(&mut map, Num::F(to), Some(beat));
    let parts = map.iter().map(|(q, b)| format!("{}:{};", c_f(q.f(), 6), c_f(b.f(), 4)).into_bytes()).collect();
    Ok(Some(vec![("tempo_beats".into(), sorted_join(parts, b""))]))
}

/// a writer by name, its arguments as JSON (strings as hex: any bytes; numbers as Lua has them,
/// integers without a point, floats with one)
pub fn plan(h: &dyn Host, op: &serde_json::Value) -> Result<Writes, String> {
    use serde_json::Value as J;
    fn unhex(v: &J) -> Option<Vec<u8>> {
        let v = v.as_str()?;
        (0..v.len() / 2).map(|i| u8::from_str_radix(&v[2 * i..2 * i + 2], 16).ok()).collect()
    }
    fn num(v: &J) -> Option<Num> {
        match v { J::Number(n) => n.as_i64().map(Num::I).or_else(|| n.as_f64().map(Num::F)), _ => None }
    }
    let field = |k: &str| op.get(k).unwrap_or(&J::Null);
    let list = |k: &str| field(k).as_array().cloned().unwrap_or_default();
    let strings = |k: &str| -> Result<Vec<Vec<u8>>, String> { list(k).iter().map(|v| unhex(v).ok_or_else(|| format!("project: {k}"))).collect() };
    match field("op").as_str().unwrap_or("") {
        "hidden_marks" => Ok(set_hidden_marks(strings("keys")?)),
        "hide_staves" => Ok(vec![("hide_staves".into(), sorted_join(strings("keys")?, b" "))]),
        "breaks" => {
            let map = list("map").iter().map(|e| Some((num(e.get(0)?)?, unhex(e.get(1)?)?))).collect::<Option<Vec<_>>>().ok_or("project: breaks")?;
            let holds = match field("holds") {
                J::Null => None,
                v => Some(v.as_array().ok_or("project: holds")?.iter().map(num).collect::<Option<Vec<_>>>().ok_or("project: holds")?),
            };
            Ok(set_breaks(h, &map, holds.as_deref()))
        }
        "line_gaps" => {
            let map = list("map").iter().map(|e| Some((unhex(e.get(0)?)?, num(e.get(1)?)?))).collect::<Option<Vec<_>>>().ok_or("project: line gaps")?;
            Ok(set_line_gaps(&map))
        }
        "line_gap" => Ok(set_line_gap(h, &unhex(field("key")).ok_or("project: no key")?, num(field("spaces")))),
        "credits" => Ok(CREDITS.iter().map(|&k| (format!("credit_{k}"), unhex(field(k)).unwrap_or_default())).collect()),
        "bar_widths" => {
            let ticks = list("ticks").iter().map(num).collect::<Option<Vec<_>>>().ok_or("project: ticks")?;
            scale_bar_widths(h, &ticks, num(field("by")).map(Num::f))
        }
        other => Err(format!("project: no writer {other:?}")),
    }
}

/// the writes as a Lua chunk: "return { { key =, value = }, ... }"
pub fn writes_lua(w: &Writes) -> String {
    let mut o = String::from("return {");
    for (k, v) in w {
        o.push_str("{key=");
        lua_str(k.as_bytes(), &mut o);
        o.push_str(",value=");
        lua_str(v, &mut o);
        o.push_str("},");
    }
    o.push('}');
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_compared_as_lua_does() {
        assert!(num_eq(Num::I(3), Num::F(3.0)));
        assert!(!num_eq(Num::I(3), Num::F(3.5)));
        assert!(num_lt(Num::I(3), Num::F(3.5)));
        assert!(!num_lt(Num::F(3.5), Num::I(3)));
        assert!(num_lt(Num::F(-3.5), Num::I(-3)));
        assert!(!num_lt(Num::I(3), Num::F(3.0)));
        assert!(num_lt(Num::I(i64::MAX), Num::F(TWO63)));
        assert!(!num_lt(Num::I(1), Num::F(f64::NAN)));
        assert_eq!(key(Num::F(2.0)), Num::I(2));
        assert_eq!(ticks_of(Num::F(0.5)), Num::I(480));
        assert_eq!(ticks_of(Num::I(2)), Num::I(1920));
    }

    #[test]
    fn printf_f() {
        assert_eq!(c_f(1.0, 6), "1.000000");
        assert_eq!(c_f(-0.0, 4), "-0.0000");
        assert_eq!(c_f(0.125, 2), "0.12");
        assert_eq!(c_f(2.5, 0), "2");
    }
}
