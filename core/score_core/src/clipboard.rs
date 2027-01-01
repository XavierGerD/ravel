//! A passage's own layout data, copied and pasted with it (copy_acts.rs): its
//! markings moved by hand, its slurs reshaped and flipped, its hairpins written as text, its lyrics,
//! its hidden markings, and the bars' widths, breaks and page holds. Staff spacing, page placement
//! and the view stay with the score pasted into. A key a moved or hidden marking has that isn't one
//! of the editor's: skipped by a copy, kept by a paste. A paste is worked out on a `Staged` host,
//! each writer reading what the ones before it wrote.

use score_host::{Host, Staged, Target, Track};

use crate::profiles::c_g;
use crate::project::{self, key as lua_key, num_eq};
use crate::theory::TPQ;
use crate::track::{self, Num};
use crate::writes::{self, Plan};

const SECTION: &str = "ScoreEditor";

/// a staff's keys for its markings' offsets and its slurs (keys): a grand staff's part's own
fn keys(part: i64) -> (&'static str, &'static str) {
    match part { 1 => ("marks_dy_upper", "slurs_upper"), 2 => ("marks_dy_lower", "slurs_lower"), _ => ("marks_dy", "slurs") }
}
/// the staff a hidden marking is on (owner): its track's GUID and part
fn owner(h: &dyn Host, t: Track, part: i64) -> Vec<u8> { format!("{}:{part}", h.track_guid(t).unwrap_or_default()).into_bytes() }

/// "^([^:]+):(%-?%d+):(.*)$": a moved marking's key as its kind, tick and name
pub(crate) fn offset_key(k: &[u8]) -> Option<(Vec<u8>, Num, Vec<u8>)> {
    let a = k.iter().position(|&c| c == b':').filter(|&a| a > 0)?;
    let s = a + 1 + usize::from(k.get(a + 1) == Some(&b'-'));
    let e = s + k[s..].iter().take_while(|c| c.is_ascii_digit()).count();
    if e == s || k.get(e) != Some(&b':') { return None }
    Some((k[..a].to_vec(), track::tonumber(&k[a + 1..e])?, k[e + 1..].to_vec()))
}
/// "^(.-)|(.-)|(%-?%d+)|(.*)$": a hidden marking's key as its kind, name, tick and staff (the
/// shortest kind, then the shortest name, that let the rest match)
pub(crate) fn hidden_key(k: &[u8]) -> Option<(Vec<u8>, Vec<u8>, Num, Vec<u8>)> {
    let bars: Vec<usize> = k.iter().enumerate().filter(|(_, &c)| c == b'|').map(|(i, _)| i).collect();
    for (x, &a) in bars.iter().enumerate() {
        for &b in &bars[x + 1..] {
            let s = b + 1 + usize::from(k.get(b + 1) == Some(&b'-'));
            let e = s + k[s..].iter().take_while(|c| c.is_ascii_digit()).count();
            if e > s && k.get(e) == Some(&b'|') {
                return Some((k[..a].to_vec(), k[a + 1..b].to_vec(), track::tonumber(&k[b + 1..e])?, k[e + 1..].to_vec()));
            }
        }
    }
    None
}

/// Lua's a - b and a + b on a number and an integer (integers wrap)
fn sub(a: Num, b: i64) -> Num { match a { Num::I(v) => Num::I(v.wrapping_sub(b)), Num::F(v) => Num::F(v - b as f64) } }
fn add(a: i64, b: Num) -> Num { match b { Num::I(v) => Num::I(a.wrapping_add(v)), Num::F(v) => Num::F(a as f64 + v) } }
/// first <= n < last, as Lua compares them
fn within(n: Num, first: i64, last: i64) -> bool { !project::num_lt(n, Num::I(first)) && project::num_lt(n, Num::I(last)) }

/// a staff's part of a passage's layout data (copy's), each tick from the passage's start
#[derive(Default, Debug)]
pub struct Data {
    pub offsets: Vec<(Vec<u8>, Num, Vec<u8>, Num)>,
    pub shapes: Vec<(Num, Vec<Num>)>,
    pub flips: Vec<Num>,
    pub lyrics: Vec<(Num, i64, Vec<u8>, bool, bool)>,
    pub hidden: Vec<(Vec<u8>, Vec<u8>, Num)>,
    pub text_pins: Vec<Num>,
}

/// copy: a staff's (its track, its part of a grand staff: 0 none) layout data from first to last
pub fn copy(h: &dyn Host, t: Track, part: i64, first: i64, last: i64) -> Result<Data, String> {
    let (offsets, slurs) = keys(part);
    let mut d = Data::default();
    for (key, value) in track::mark_offsets(h, t, offsets) {
        // (a key the pattern doesn't match: skipped, as the Lua's nil tick is)
        let Some((kind, tick, name)) = offset_key(&key) else { continue };
        if within(tick, first, last) { d.offsets.push((kind, sub(tick, first), name, value)) }
    }
    for (tick, shape) in track::slur_shapes(h, t, slurs) {
        if tick >= first && tick < last { d.shapes.push((Num::I(tick - first), shape)) }
    }
    for tick in track::slur_flips(h, t, slurs) {
        if tick >= first && tick < last && !d.flips.contains(&Num::I(tick - first)) { d.flips.push(Num::I(tick - first)) }
    }
    // (hairpins written as text, by where they start: a tick before their first note)
    for tick in track::text_pins(h, t) {
        if tick >= first - 1 && tick < last - 1 && !d.text_pins.contains(&Num::I(tick - first)) { d.text_pins.push(Num::I(tick - first)) }
    }
    for l in track::lyrics(h, t) {
        if l.tick >= first && l.tick < last { d.lyrics.push((Num::I(l.tick - first), l.verse, l.text, l.hyphen, l.extend)) }
    }
    let own = owner(h, t, part);
    for key in project::hidden_marks(h) {
        let Some((kind, name, tick, who)) = hidden_key(&key) else { continue };
        if who == own && within(tick, first, last) { d.hidden.push((kind, name, sub(tick, first))) }
    }
    // (in order, as the Lua sorts them: by kind, tick and name; by kind, name and tick)
    let lt = |a: Num, b: Num| if project::num_lt(a, b) { std::cmp::Ordering::Less } else if project::num_lt(b, a) { std::cmp::Ordering::Greater } else { std::cmp::Ordering::Equal };
    d.offsets.sort_by(|a, b| a.0.cmp(&b.0).then(lt(a.1, b.1)).then(a.2.cmp(&b.2)));
    d.hidden.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(lt(a.2, b.2)));
    Ok(d)
}

/// a writer's plan staged on the track (its own writes; a take's by its item)
fn stage(st: &Staged, t: Track, p: Plan) {
    for w in p.writes {
        let key = format!("{SECTION}.{}", w.key);
        match w.item {
            Some(i) => if let Some((_, c)) = st.track_items(t).into_iter().find(|(n, _)| *n == i) { st.stage(Target::Clip(c), &key, w.value) },
            None => st.stage(Target::Track(t), &key, w.value),
        }
    }
}
fn stage_project(st: &Staged, w: project::Writes) {
    for (k, v) in w { st.stage(Target::Project(SECTION.into()), &k, v) }
}
pub(crate) fn tostring(n: Num) -> Vec<u8> { crate::layer::lua_tostring(match n { Num::I(v) => crate::layer::Num::I(v), Num::F(v) => crate::layer::Num::F(v) }).into_bytes() }
/// a tick as the writers take it (an integer; a float's floor where it isn't one, as they'd fail)
fn int_tick(n: Num) -> Result<i64, String> {
    match lua_key(n) { Num::I(v) => Ok(v), Num::F(v) => Err(format!("clipboard: {v} isn't a tick")) }
}

/// paste: the passage's layout data put on a staff from first to last, the staff's own there
/// taken out first
pub fn paste(st: &Staged, t: Track, part: i64, d: &Data, first: i64, last: i64) -> Result<(), String> {
    let (offsets, slurs) = keys(part);
    for (key, _) in track::mark_offsets(st, t, offsets) {
        let Some((_, tick, _)) = offset_key(&key) else { continue };
        if within(tick, first, last) { stage(st, t, writes::set_mark_offset(st, t, offsets, &key, None)) }
    }
    for (kind, dt, name, value) in &d.offsets {
        let mut key = kind.clone();
        key.push(b':');
        key.extend(tostring(add(first, *dt)));
        key.push(b':');
        key.extend(name);
        stage(st, t, writes::set_mark_offset(st, t, offsets, &key, Some(value.f())));
    }
    for (tick, _) in track::slur_shapes(st, t, slurs) {
        if tick >= first && tick < last { stage(st, t, writes::set_slur_shape(st, t, slurs, tick, None)?) }
    }
    // (flipped first: a flip takes a shape on the old side away)
    for tick in track::slur_flips(st, t, slurs) {
        if tick >= first && tick < last { stage(st, t, writes::toggle_slur_flip(st, t, slurs, tick)?) }
    }
    for dt in &d.flips { stage(st, t, writes::toggle_slur_flip(st, t, slurs, int_tick(add(first, *dt))?)?) }
    for (dt, shape) in &d.shapes {
        let o: Vec<f64> = shape.iter().map(|n| n.f()).collect();
        stage(st, t, writes::set_slur_shape(st, t, slurs, int_tick(add(first, *dt))?, Some(&o))?);
    }
    for tick in track::text_pins(st, t) {
        if tick >= first - 1 && tick < last - 1 { stage(st, t, writes::set_text_pin(st, t, tick as f64, false, &[])) }
    }
    for dt in &d.text_pins { stage(st, t, writes::set_text_pin(st, t, add(first, *dt).f(), true, &[])) }
    if part == 0 || part == 1 {
        for l in track::lyrics(st, t) {
            if l.tick >= first && l.tick < last { stage(st, t, writes::set_lyric(st, t, l.tick as f64, l.verse, b"", false, false)) }
        }
        for (dt, verse, text, hy, ex) in &d.lyrics { stage(st, t, writes::set_lyric(st, t, add(first, *dt).f(), *verse, text, *hy, *ex)) }
    }
    let own = owner(st, t, part);
    let mut hidden = Vec::new();
    for k in project::hidden_marks(st) {
        // (a key the pattern doesn't match: kept)
        if !hidden_key(&k).is_some_and(|(_, _, tick, who)| who == own && within(tick, first, last)) { hidden.push(k) }
    }
    for (kind, name, dt) in &d.hidden {
        let mut k = kind.clone();
        k.push(b'|');
        k.extend(name);
        k.push(b'|');
        k.extend(tostring(add(first, *dt)));
        k.push(b'|');
        k.extend(&own);
        if !hidden.contains(&k) { hidden.push(k) }
    }
    hidden.sort();
    stage_project(st, vec![("hidden_marks".into(), hidden.join(&b"\n"[..]))]);
    Ok(())
}

/// the bars' own data of a passage (project_copy's): widths, breaks and page holds by tick from
/// its start
#[derive(Default, Debug)]
pub struct ProjectData {
    pub widths: Vec<(Num, Num)>, pub breaks: Vec<(Num, Vec<u8>)>, pub holds: Vec<Num>,
    /// the room by hand before notes (from the passage's start, in ticks; spaces)
    pub spaces: Vec<(i64, f64)>,
}

/// the bar's start (layout.mticks[bar + 1].start, starts: by 0-based bar)
fn start_of(starts: &[i64], bar: Num) -> Option<i64> {
    match lua_key(bar) { Num::I(b) if b >= 0 => starts.get(b as usize).copied(), _ => None }
}
/// project_copy: (bars: whole bars copied, else nothing)
pub fn project_copy(h: &dyn Host, first: i64, last: i64, bars: bool, starts: &[i64]) -> Result<ProjectData, String> {
    let mut d = ProjectData::default();
    if !bars { return Ok(d) }
    for (tick, v) in project::bar_widths(h)? {
        if within(tick, first, last) { d.widths.push((sub(tick, first), v)) }
    }
    d.spaces = project::note_space(h).into_iter().filter(|(t, _)| *t >= first && *t < last).map(|(t, s)| (t - first, s)).collect();
    for (bar, kind) in project::breaks(h) {
        if let Some(s) = start_of(starts, bar).filter(|s| *s >= first && *s < last) { d.breaks.push((Num::I(s - first), kind)) }
    }
    for bar in project::page_holds(h) {
        if let Some(s) = start_of(starts, bar).filter(|s| *s >= first && *s < last) {
            if !d.holds.contains(&Num::I(s - first)) { d.holds.push(Num::I(s - first)) }
        }
    }
    Ok(d)
}

/// project_paste: the passage's widths, breaks and page holds put on the bars from first to last
pub fn project_paste(st: &Staged, d: &ProjectData, first: i64, last: i64, bars: bool, starts: &[i64]) -> Result<(), String> {
    if !bars { return Ok(()) }
    let mut widths: Vec<(Num, Num)> = project::bar_widths(st)?.into_iter().filter(|(t, _)| !within(*t, first, last)).collect();
    for (dt, v) in &d.widths {
        let k = add(first, *dt);
        widths.retain(|(t, _)| !num_eq(*t, k));
        widths.push((lua_key(k), *v));
    }
    let mut parts: Vec<Vec<u8>> = widths.iter().map(|(t, v)| format!("{}:{}", c_g(t.f() / TPQ as f64, 10), c_g(v.f(), 10)).into_bytes()).collect();
    parts.sort();
    stage_project(st, vec![("bar_widths".into(), parts.join(&b";"[..]))]);
    let mut spaces: Vec<(i64, f64)> = project::note_space(st).into_iter().filter(|(t, _)| *t < first || *t >= last).collect();
    spaces.extend(d.spaces.iter().map(|(dt, s)| (first + dt, *s)).filter(|(t, _)| *t < last));
    stage_project(st, vec![(project::NOTE_SPACE.into(), project::note_space_text(&spaces))]);
    let mut breaks = project::breaks(st);
    let mut holds = project::page_holds(st);
    for (i, &s) in starts.iter().enumerate() {
        if s >= first && s < last {
            let bar = Num::I(i as i64);
            let dt = Num::I(s - first);
            breaks.retain(|(b, _)| !num_eq(*b, bar));
            if let Some((_, k)) = d.breaks.iter().find(|(t, _)| num_eq(*t, dt)) { breaks.push((bar, k.clone())) }
            holds.retain(|b| !num_eq(*b, bar));
            if d.holds.iter().any(|t| num_eq(*t, dt)) { holds.push(bar) }
        }
    }
    stage_project(st, project::set_breaks(st, &breaks, Some(&holds)));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_split_as_the_lua_does() {
        assert_eq!(offset_key(b"dyn:480:p"), Some((b"dyn".to_vec(), Num::I(480), b"p".to_vec())));
        assert_eq!(offset_key(b"text:-120:a:b"), Some((b"text".to_vec(), Num::I(-120), b"a:b".to_vec())));
        assert_eq!(offset_key(b":480:p"), None);
        assert_eq!(offset_key(b"dyn:4x:p"), None);
        assert_eq!(hidden_key(b"dyn|p|480|{G}:0"), Some((b"dyn".to_vec(), b"p".to_vec(), Num::I(480), b"{G}:0".to_vec())));
        // (the shortest kind and name that let the rest match)
        assert_eq!(hidden_key(b"a|b|c|12|x|3|y"), Some((b"a".to_vec(), b"b|c".to_vec(), Num::I(12), b"x|3|y".to_vec())));
        assert_eq!(hidden_key(b"||-5|"), Some((b"".to_vec(), b"".to_vec(), Num::I(-5), b"".to_vec())));
        assert_eq!(hidden_key(b"a|b|c"), None);
    }
}
