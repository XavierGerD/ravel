//! The dynamics, hairpins and pedal (edit.lua's third group, its second part):
//! a dynamic on the selection (E.set_dynamic, fp too), a hairpin over it (E.hairpin, as a
//! wedge or as text), a hairpin in the score made text or a wedge again (E.set_hairpin_text) and the
//! pedal over it (E.toggle_pedal), with their building blocks: a keyboard's other hands given the
//! same lane (mirror), the notes' velocities following the dynamics where the instrument doesn't
//! (apply_velocities), which staff a dynamic is written on (the track's dynamics_staff) and the
//! hairpins written as text (the track's pins_text).
//!
//! The markings clicked in the score are moved (E.move_mark), a hairpin's end moved
//! (E.move_hairpin_endpoint) or removed (E.remove_mark) here too: they mirror to the other hands.
//!
//! What an edit needs of the tracks it reaches comes with it, by place (Ctx): each take's dynamics
//! CC, whether its notes follow the dynamics by their velocity, each own take's other hands' tracks
//! and the staff its dynamic belongs to; each take's track and each track's takes in item order
//! (DynEdit: tracks' dynamics; MarkEdit: a marking of the score).

use super::cc::{before, chord_span, clear_mark_repeats, factor, is_mark_repeat, lane_cc, lane_texts, place_lane_text, text_sets, text_value, texts_changed, TEXT_LANES,
                set_cc_range, set_mark_repeat, set_note_lane, set_point, spans, CC_LEGATO, CC_LENGTH, CC_TREMOLO};
use super::retime;
use super::*;

const CC_DYNAMICS: i32 = 11;
pub(super) const CC_PEDAL: i32 = 64;
/// how long an fp holds f (seconds) and where its p comes (QN after it)
const FP_HOLD_SECONDS: f64 = 0.010;
const FP_DURATION_QN: f64 = 0.5;
/// the ticks a dynamic is written at, with the staff it's on (track P_EXT: "tick[:part];" each)
const DYN_KEY: &str = "ScoreEditor.dynamics_staff";
/// the hairpins written as text, by where they start (track P_EXT: their QN, spaces between)
const PINS_KEY: &str = "ScoreEditor.pins_text";
/// N.DYNAMICS: each marking's CC value
const DYNAMICS: [(&str, i32); 8] = [("ppp", 16), ("pp", 33), ("p", 49), ("mp", 64), ("mf", 80), ("f", 96), ("ff", 112), ("fff", 127)];

/// N.nearest_dynamic: the marking nearest a value, and its place in DYNAMICS (from 1)
fn nearest(v: i32) -> (&'static str, usize) {
    let mut best: Option<(usize, i32)> = None;
    for (i, d) in DYNAMICS.iter().enumerate() {
        let dist = (d.1 - v).abs();
        if best.is_none_or(|b| dist < b.1) { best = Some((i, dist)) }
    }
    let i = best.map_or(0, |b| b.0);
    (DYNAMICS[i].0, i + 1)
}
fn dynamic_value(name: &str) -> Option<i32> { DYNAMICS.iter().find(|d| d.0 == name).map(|d| d.1) }
/// N.implied_value: a level a hairpin reaches without a marking there (one off the marking's)
fn implied(v: i32) -> i32 { if v < 127 { v + 1 } else { v - 1 } }
fn is_implied(v: i32) -> bool { DYNAMICS.iter().any(|d| v == implied(d.1)) }

/// hairpin_goal(): the level a hairpin from `start` goes to without a dynamic at its end: one
/// marking on (dir 1 up, -1 down), implied
fn hairpin_goal(start: i32, dir: i32) -> i32 {
    let level = nearest(start).1 as i32;
    let mut goal = DYNAMICS[((level + dir).clamp(1, DYNAMICS.len() as i32) - 1) as usize].1;
    if goal == DYNAMICS[(level - 1) as usize].1 { goal = (goal + 16 * dir).clamp(1, 127) }
    implied(goal)
}

/// What an edit needs of the tracks it reaches, by place (from 0)
pub struct Ctx {
    /// each take's track (its place among the tracks given)
    tt: Vec<usize>,
    /// each track's takes, in item order
    tk: Vec<Vec<usize>>,
    /// each take's dynamics CC (none: its velocities carry them)
    dcc: Vec<Option<i32>>,
    /// whether a take's notes follow the dynamics by their velocity
    vel: Vec<bool>,
    /// each own take's other hands (tracks)
    hands: Vec<Vec<usize>>,
    /// each own take's staff its dynamics are written on (as text)
    owner: Vec<Option<String>>,
}

impl Ctx {
    /// each take's notes following the dynamics by their velocity, or not
    pub fn follow(&mut self, vel: Vec<bool>) { self.vel = vel }
    /// the staff each own take's dynamics are written on (none: the track's)
    pub fn written_on(&mut self, owner: Vec<Option<String>>) { self.owner = owner }
    fn hands_of(&self, t: usize) -> &[usize] { self.hands.get(t).map_or(&[], Vec::as_slice) }
    fn owner_of(&self, t: usize) -> Option<&str> { self.owner.get(t).and_then(|o| o.as_deref()) }
    fn dyn_cc(&self, t: usize) -> Option<i32> { self.dcc[t] }
}

/// take_at(): the take of a track holding project tick `tick`
fn take_at(h: &dyn Host, ctx: &Ctx, takes: &[Clip], track: usize, tick: f64) -> Result<Option<usize>, String> {
    let qn = tick / TPQ;
    for &t in &ctx.tk[track] {
        let (s, e) = h.clip_span(takes[t]).ok_or("edits: no item")?;
        if qn >= s - 1e-9 && qn < e { return Ok(Some(t)) }
    }
    Ok(None)
}

/// a lane's events with their shapes (MIDI_GetCCShape's, each read as the Lua reads it)
fn shaped(h: &dyn Host, env: &mut dyn Env, clip: Clip, cc: i32, chan2: bool) -> Vec<(usize, f64, i32, i32)> {
    let events = lane_cc(h, env, clip, cc, chan2);
    events.into_iter().map(|(i, ppq, v)| (i, ppq, v, env.cc_shape(clip, i))).collect()
}

/// events taken out, the last first (the Lua's sorted indexes); sorted after where any went
fn delete_sorted(env: &mut dyn Env, clip: Clip, mut idx: Vec<usize>) {
    idx.sort_unstable_by(|a, b| b.cmp(a));
    for &i in &idx { env.cc_delete(clip, i) }
    if !idx.is_empty() { env.sort(clip) }
}

/// mirror(): what an edit wrote to `cc` from qn1 to qn2 in take t copied to that span of the other
/// hands' takes (their points there replaced; with_cc: each to its own dynamics CC); the takes
/// written and their CCs
#[allow(clippy::too_many_arguments)]
fn mirror(h: &dyn Host, env: &mut dyn Env, ctx: &Ctx, takes: &[Clip], t: usize, cc: i32, qn1: f64, qn2: f64,
          hands: &[usize], with_cc: bool, chan2: bool) -> Result<Vec<(usize, i32)>, String> {
    let mut wrote = Vec::new();
    if hands.is_empty() { return Ok(wrote) }
    let clip = takes[t];
    let mut pts = Vec::new();
    for (_, ppq, v, shape) in shaped(h, env, clip, cc, chan2) {
        let q = qn_of(h, clip, ppq)?;
        if q >= qn1 - 1e-6 && q <= qn2 + 1e-6 { pts.push((q, v, shape)) }
    }
    for &tr in hands {
        let Some(o) = take_at(h, ctx, takes, tr, ((qn1 + qn2) / 2.0 * TPQ + 0.5).floor())? else { continue };
        if o == t { continue }
        let other = takes[o];
        let occ = if with_cc { ctx.dyn_cc(o).unwrap_or(cc) } else { cc };
        let mut idx = Vec::new();
        for (i, ppq, _) in lane_cc(h, env, other, occ, chan2) {
            let q = qn_of(h, other, ppq)?;
            if q >= qn1 - 1e-6 && q <= qn2 + 1e-6 { idx.push(i) }
        }
        idx.sort_unstable_by(|a, b| b.cmp(a));
        for &i in &idx { env.cc_delete(other, i) }
        env.sort(other);
        for &(q, v, shape) in &pts { set_point(h, env, other, occ, ppq_of(h, other, q)?, v, shape, chan2) }
        wrote.push((o, occ));
    }
    Ok(wrote)
}

/// update_dynamic_owner_text(): a track's dynamics_staff with the dynamic at tick (as its owner:
/// with the staff it's on, `part`; else not there), the rest as they were (written where it changes)
fn owner_text(h: &dyn Host, track: Track, tick: i64, owner: bool, part: Option<&str>) -> Result<(), String> {
    let text = h.track_get_bytes(track, DYN_KEY).unwrap_or_default();
    // (by tick: the staff's part, or none)
    let mut ticks: Vec<(i64, Option<Vec<u8>>)> = Vec::new();
    let put = |at: i64, part: Option<Vec<u8>>, ticks: &mut Vec<(i64, Option<Vec<u8>>)>| match ticks.iter_mut().find(|x| x.0 == at) {
        Some(x) => x.1 = part,
        None => ticks.push((at, part)),
    };
    let mut rest: &[u8] = &text;
    // (each "([^;]+);")
    while let Some(i) = rest.iter().position(|&c| c != b';') {
        rest = &rest[i..];
        let Some(j) = rest.iter().position(|&c| c == b';') else { break };
        let raw = &rest[..j];
        rest = &rest[j + 1..];
        let num = |s: &[u8]| !s.is_empty() && s.iter().all(|c| c.is_ascii_digit() || *c == b'-' || *c == b'.');
        let (at, part) = match raw {
            [a @ .., b':', p @ (b'1' | b'2')] if num(a) => (a, Some(vec![*p])),
            a if num(a) => (a, None),
            _ => continue,
        };
        let Some(old) = tonumber(at) else { continue };
        let old = (old.f() + 0.5).floor();
        if !old.is_finite() || old.abs() > 9.0e15 { return Err("edits: a dynamic's tick".into()) }
        if old as i64 != tick { put(old as i64, part, &mut ticks) }
    }
    if owner { put(tick, part.map(|p| p.as_bytes().to_vec()), &mut ticks) }
    ticks.sort_by_key(|x| x.0);
    let mut updated = Vec::new();
    for (at, part) in &ticks {
        updated.extend_from_slice(at.to_string().as_bytes());
        if let Some(p) = part { updated.push(b':'); updated.extend_from_slice(p) }
        updated.push(b';');
    }
    if updated != text { h.track_set(track, DYN_KEY, &String::from_utf8_lossy(&updated)); }
    Ok(())
}

/// set_dynamic_owner(): the staff a dynamic at ppq of take t is written on (owner: there now; else
/// gone); a keyboard's hands all know it
#[allow(clippy::too_many_arguments)]
fn set_owner(h: &dyn Host, ctx: &Ctx, takes: &[Clip], tracks: &[Track], t: usize, ppq: f64, hands: &[usize], owner: bool,
             part: Option<&str>) -> Result<(), String> {
    let own = ctx.tt[t];
    let tick = round(qn_of(h, takes[t], ppq)? * TPQ);
    if hands.is_empty() {
        if let Some(p) = part { owner_text(h, tracks[own], tick, owner, Some(p))? }
        return Ok(());
    }
    let mut list = vec![own];
    for &k in hands { if !list.contains(&k) { list.push(k) } }
    for k in list { owner_text(h, tracks[k], tick, owner && k == own, None)? }
    Ok(())
}

/// level_at(): the lane's level at ppq (along a ramp where one runs there); None before its first point
fn level_at(points: &[(f64, i32, i32)], ppq: f64) -> Option<f64> {
    let (mut prev, mut nxt) = (None, None);
    for (i, p) in points.iter().enumerate() {
        if p.0 <= ppq { prev = Some(p); nxt = points.get(i + 1) } else { break }
    }
    let prev = prev?;
    if let Some(n) = nxt.filter(|n| prev.2 != 0 && n.0 > prev.0) {
        return Some(prev.1 as f64 + (n.1 - prev.1) as f64 * (ppq - prev.0) / (n.0 - prev.0));
    }
    Some(prev.1 as f64)
}

/// apply_velocities(): where take t's notes follow the dynamics (not the CC), those from qn1 to the
/// lane's next point after qn2 get its level as their velocity (a ghost note: its share of it, drums.rs's
/// GHOST_SHARE). Each voice goes by its own dynamics: voice 2's never
/// reach voice 1's notes; voice 2's notes before any of its own are under voice 1's
#[allow(clippy::too_many_arguments)]
fn apply_velocities(h: &dyn Host, env: &mut dyn Env, ctx: &Ctx, takes: &[Clip], t: usize, cc: i32, qn1: f64, qn2: f64,
                    chan2: bool) -> Result<(), String> {
    if !ctx.vel[t] { return Ok(()) }
    let clip = takes[t];
    let pts: Vec<(f64, i32, i32)> = shaped(h, env, clip, cc, chan2).into_iter().map(|(_, ppq, v, s)| (ppq, v, s)).collect();
    let (p1, p2) = (ppq_of(h, clip, qn1)?, ppq_of(h, clip, qn2)?);
    let stop = pts.iter().find(|p| p.0 > p2 + 0.5).map_or(f64::INFINITY, |p| p.0);
    velocities(h, env, clip, cc, p1, stop, chan2);
    Ok(())
}
/// follow_all(): every note of a take whose notes follow the dynamics given the level in force where it starts, as
/// apply_velocities does (its MIDI rendered again through such a profile: take_acts.rs's render_tracks)
pub fn follow_all(h: &dyn Host, env: &mut dyn Env, clip: Clip) { velocities(h, env, clip, CC_DYNAMICS, f64::NEG_INFINITY, f64::INFINITY, false) }
/// the notes of take clip starting from ppq p1 to before stop given the level of the dynamics lane `cc` in force there
/// (chan2: voice 2's lane, its notes only), as apply_velocities says
fn velocities(h: &dyn Host, env: &mut dyn Env, clip: Clip, cc: i32, p1: f64, stop: f64, chan2: bool) {
    let pts: Vec<(f64, i32, i32)> = shaped(h, env, clip, cc, chan2).into_iter().map(|(_, ppq, v, s)| (ppq, v, s)).collect();
    let other: Vec<(f64, i32, i32)> = shaped(h, env, clip, cc, !chan2).into_iter().map(|(_, ppq, v, s)| (ppq, v, s)).collect();
    let (one, two) = if chan2 { (&other, &pts) } else { (&pts, &other) };
    let v2 = voice2_of(h, clip);
    let ghost = ghosts(h, clip);
    let starts: Vec<(f64, bool, bool)> = env.stage(clip).notes.iter()
        .map(|n| (n.s, v2(n.s, n.chan as i64, n.pitch as i64), ghost(n.s, n.pitch as i64))).collect();
    for (i, (s, second, ghost)) in starts.into_iter().enumerate() {
        if s >= p1 - 2.0 && s < stop - 2.0 && (second || !chan2) {
            let at = s + 2.0;   // (a dynamic sits a tick before its note)
            let level = if second { level_at(two, at).or_else(|| level_at(one, at)) } else { level_at(one, at) };
            if let Some(v) = level {
                let vel = ((v + 0.5).floor() as i64).clamp(1, 127);
                let vel = if ghost { crate::drums::ghost_vel(vel) } else { vel } as i32;
                env.stage(clip).set(i, None, None, None, None, None, None, Some(vel), true);
            }
        }
    }
}
/// apply_all(): the velocities of take t and of the hands' takes written (mirror's)
#[allow(clippy::too_many_arguments)]
fn apply_all(h: &dyn Host, env: &mut dyn Env, ctx: &Ctx, takes: &[Clip], t: usize, cc: i32, qn1: f64, qn2: f64,
             wrote: &[(usize, i32)], chan2: bool) -> Result<(), String> {
    apply_velocities(h, env, ctx, takes, t, cc, qn1, qn2, chan2)?;
    for &(o, occ) in wrote { apply_velocities(h, env, ctx, takes, o, occ, qn1, qn2, chan2)? }
    Ok(())
}

/// next_start(): where the take's next note of the voice after ppq starts
fn next_start(h: &dyn Host, env: &mut dyn Env, clip: Clip, ppq: f64, chan2: bool) -> Option<f64> {
    let v2 = voice2_of(h, clip);
    let mut best: Option<f64> = None;
    for n in &env.stage(clip).notes {
        if n.s > ppq + 0.5 && best.is_none_or(|b| n.s < b) && v2(n.s, n.chan as i64, n.pitch as i64) == chan2 { best = Some(n.s) }
    }
    best
}

/// repeats_after(): the points after ppq repeating the level a new dynamic replaces taken off, up
/// to the first other level or hairpin; the last one's ppq
fn repeats_after(h: &dyn Host, env: &mut dyn Env, clip: Clip, cc: i32, ppq: f64, chan2: bool) -> Result<Option<f64>, String> {
    let events = shaped(h, env, clip, cc, chan2);
    let plain: Vec<(usize, f64, i32)> = events.iter().map(|e| (e.0, e.1, e.2)).collect();
    let old = lane_value(&plain, ppq + 0.5);
    if old == 0 { return Ok(None) }
    let name = nearest(old).0;
    let (mut gone, mut last) = (Vec::new(), None);
    for &(i, p, v, shape) in &events {
        if p > ppq + 0.5 {
            if shape != 0 || is_implied(v) || nearest(v).0 != name { break }
            gone.push((i, p));
            last = Some(p);
        }
    }
    gone.sort_by(|a, b| b.0.cmp(&a.0));
    for &(i, p) in &gone {
        set_mark_repeat(h, clip, cc, p, false)?;
        env.cc_delete(clip, i);
    }
    if !gone.is_empty() { env.sort(clip) }
    Ok(last)
}

/// open_hairpin_before(): a hairpin whose end (implied: no dynamic of its own) is on the note just
/// before ppq: its start's ppq and its end's event (index)
fn open_hairpin_before(h: &dyn Host, env: &mut dyn Env, clip: Clip, cc: i32, ppq: f64, chan2: bool) -> Result<Option<(f64, usize)>, String> {
    let events = lane_cc(h, env, clip, cc, chan2);
    let (mut prev, mut e) = (None, None);
    for (i, ev) in events.iter().enumerate() {
        if ev.1 < ppq - 0.5 { prev = i.checked_sub(1).map(|k| events[k]); e = Some(*ev) }
    }
    let (Some(e), Some(prev)) = (e, prev) else { return Ok(None) };
    if !is_implied(e.2) || env.cc_shape(clip, prev.0) == 0 { return Ok(None) }
    let Some(nxt) = next_start(h, env, clip, e.1 + 1.5, chan2) else { return Ok(None) };
    if (before(h, clip, nxt)? - ppq).abs() > 1.5 { return Ok(None) }
    Ok(Some((prev.1, e.0)))
}

/// E.set_dynamic: a dynamic (value; fp: f held a moment, then p) at each take's first selected note,
/// the points after it repeating the level it replaces gone; on the note right after a hairpin
/// with no dynamic of its own at its end, its goal
pub fn set_dynamic(h: &dyn Host, env: &mut dyn Env, ctx: &Ctx, takes: &[Clip], tracks: &[Track], sel: usize, value: i32, fp: bool,
                   chan2: bool) -> Result<Out, String> {
    for g in spans(h, env, &takes[..sel]) {
        let (t, clip) = (g.t, takes[g.t]);
        let cc = ctx.dyn_cc(t).unwrap_or(CC_DYNAMICS);
        let ppq = before(h, clip, g.s)?;
        let mut active = None;
        for ev in lane_cc(h, env, clip, cc, chan2) {
            if ev.1 <= ppq + 0.5 { active = Some(ev) } else { break }
        }
        // (the Lua's lane has no shapes: its "square" check always holds)
        let repeated = !fp && active.is_some_and(|a| a.2 == value);
        let last = if repeated { None } else { repeats_after(h, env, clip, cc, ppq, chan2)? };
        let pin = open_hairpin_before(h, env, clip, cc, ppq, chan2)?;
        if let Some((_, end)) = pin { env.cc_delete(clip, end); env.sort(clip) }
        let mut fp_at = None;
        if fp {
            let start_qn = qn_of(h, clip, g.s)?;
            let hold_time = h.qn_time(start_qn).ok_or("edits: no time")? + FP_HOLD_SECONDS;
            let hold = ppq_of(h, clip, h.time_qn(hold_time).ok_or("edits: no QN")?)?;
            let end = ppq_of(h, clip, start_qn + FP_DURATION_QN)?;
            let remove: Vec<usize> = lane_cc(h, env, clip, cc, chan2).into_iter()
                .filter(|ev| ev.1 > ppq + 0.5 && ev.1 < end - 0.5).map(|ev| ev.0).collect();
            delete_sorted(env, clip, remove);
            fp_at = Some((hold, end));
        }
        set_point(h, env, clip, cc, ppq, if fp { 127 } else { value }, 0, chan2);
        set_mark_repeat(h, clip, cc, ppq, repeated)?;
        if let Some((hold, end)) = fp_at {
            set_point(h, env, clip, cc, hold, 127, 1, chan2);
            set_point(h, env, clip, cc, end, dynamic_value("p").unwrap_or(49), 0, chan2);
            clear_mark_repeats(h, clip, cc, ppq + 1.0, end - 1.0)?;
        }
        let q = qn_of(h, clip, pin.map_or(ppq, |p| p.0))?;
        let at = qn_of(h, clip, ppq)?;
        let a = match last { Some(l) => qn_of(h, clip, l)?, None => at };
        let b = match fp_at { Some((_, end)) => qn_of(h, clip, end)?, None => at };
        let q2 = if b > a { b } else { a };
        let hands = ctx.hands_of(t).to_vec();
        let part = ctx.owner_of(t).map(String::from);
        let wrote = mirror(h, env, ctx, takes, t, cc, q, q2, &hands, true, chan2)?;
        apply_all(h, env, ctx, takes, t, cc, q, q2, &wrote, chan2)?;
        set_owner(h, ctx, takes, tracks, t, ppq, &hands, true, part.as_deref())?;
        if let Some((hold, end)) = fp_at {
            set_owner(h, ctx, takes, tracks, t, hold, &hands, true, part.as_deref())?;
            set_owner(h, ctx, takes, tracks, t, end, &hands, true, part.as_deref())?;
        }
    }
    Ok(Out::default())
}

/// E.toggle_pedal: the pedal (CC64) down just before the selection's first note of each take and
/// up just before its last one ends (as written), or up there again where every selected note has
/// it down; the hands' takes the same
pub fn toggle_pedal(h: &dyn Host, env: &mut dyn Env, ctx: &Ctx, takes: &[Clip], sel: usize, chan2: bool) -> Result<Out, String> {
    let groups = spans(h, env, &takes[..sel]);
    if groups.is_empty() { return Ok(Out::default()) }
    let mut all_on = true;
    for g in &groups {
        let events = lane_cc(h, env, takes[g.t], CC_PEDAL, chan2);
        if g.notes.iter().any(|n| lane_value(&events, n.s + 1.0) < 64) { all_on = false }
    }
    for g in &groups {
        let clip = takes[g.t];
        let m = written_map(h, env, clip);
        let mut stop = g.s;
        for n in &g.notes { stop = stop.max(n.s + written_of(&m, n)) }
        let (s, e) = (before(h, clip, g.s)?, g.s.max(stop - 1.0));
        set_cc_range(h, env, clip, CC_PEDAL, s, e, if all_on { 0 } else { 127 }, true, chan2);
        let (q1, q2) = (qn_of(h, clip, s)?, qn_of(h, clip, e)?);
        mirror(h, env, ctx, takes, g.t, CC_PEDAL, q1, q2, ctx.hands_of(g.t), false, chan2)?;
    }
    Ok(Out { off: all_on, ..Out::default() })
}

/// E.states_at: the CC states in force at QN qn on a track (its MIDI takes given, in its items'
/// order; the one holding qn read): (cc, value) for each of `ccs`, 0 where its lane has nothing or
/// no take is there; dyn_cc's level there, mf's (implied) where no dynamic is written yet. For a
/// note heard on its own (input_acts.rs's hear).
pub fn states_at(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], qn: f64, ccs: &[i64], dyn_cc: Option<i64>, chan2: bool) -> Result<Vec<(i32, i32)>, String> {
    let q = (qn * TPQ + 0.5).floor() / TPQ;
    let mut take = None;
    for &clip in takes {
        let (s, e) = h.clip_span(clip).ok_or("edits: no item")?;
        if q >= s - 1e-9 && q < e { take = Some(clip); break }
    }
    let ppq = match take { Some(c) => Some(ppq_of(h, c, qn)?), None => None };
    let mut value_of = |cc: i64, none: Option<i32>| -> (i32, i32) {
        let mut read = |c: Clip, chan2: bool| -> Vec<(usize, f64, i32)> {
                // (a reader, outside any edit: the notation lanes' view, else the take's MIDI; nothing staged)
                let side = super::cc::voice(cc as i32, chan2);
                if env.lanes_on(c) { env.view_lane(c, cc as i32, side) } else {
                    super::midi_lane(h, c, cc as i32, side).into_iter().map(|(i, ppq, v, _)| (i, ppq, v)).collect()
                }
        };
        let v = match (take, ppq) {
            (Some(c), Some(p)) => {
                let mut ev = read(c, chan2);
                // (voice 2 before any dynamic of its own: under voice 1's)
                if chan2 && none.is_some() && !ev.iter().any(|e| e.1 <= p + 2.0) { ev = read(c, false) }
                if ev.is_empty() { none.unwrap_or(0) } else { lane_value(&ev, p + 2.0) }
            }
            _ => none.unwrap_or(0),
        };
        (cc as i32, v)
    };
    let mut out: Vec<(i32, i32)> = ccs.iter().map(|&cc| value_of(cc, None)).collect();
    if let Some(d) = dyn_cc { out.push(value_of(d, Some(implied(dynamic_value("mf").unwrap_or(80))))) }
    Ok(out)
}

/// N.dynamics' markings (np.lua's: the fp and the repeated ones too): (tick, text) in order
fn markings(evs: &[(i64, i32, i32, bool)], tpq: i64) -> Vec<(i64, &'static str)> {
    let mut marks = Vec::new();
    let mut last_name: Option<&'static str> = None;
    let mark = |t: i64, v: i32, repeated: bool, marks: &mut Vec<(i64, &'static str)>, last: &mut Option<&'static str>| {
        if is_implied(v) && !repeated { return }   // (a hairpin's end without a written dynamic)
        let name = nearest(v).0;
        if Some(name) != *last || repeated { marks.push((t, name)); *last = Some(name) }
    };
    let close = tpq / 2;
    let limit = tpq / 16;
    let n = evs.len();
    let mut i = 0;
    while i < n {
        let e = evs[i];
        let mut j = i;
        let is_fp = i + 2 < n && {
            let (hold, end) = (evs[i + 1], evs[i + 2]);
            e.2 == 0 && hold.1 == e.1 && e.1 == 127 && hold.2 == 1 && end.2 == 0 && nearest(end.1).0 == "p"
                && hold.0 > e.0 && hold.0 - e.0 <= limit && ((end.0 - e.0) - close).abs() <= limit + 1
        };
        if is_fp {
            marks.push((e.0, "fp"));
            last_name = Some("p");
            i += 3;
            continue;
        }
        if i + 1 < n && e.2 != 0 && (evs[i + 1].1 - e.1).abs() >= 8 {
            j = i + 1;
            let dir = if evs[i + 1].1 > e.1 { 1 } else { -1 };
            while j + 1 < n && evs[j].2 != 0 && (evs[j + 1].1 - evs[j].1) * dir > 0 { j += 1 }
        } else {
            let (mut dir, mut k) = (0, i);
            while k + 1 < n && evs[k + 1].0 - evs[k].0 <= close {
                let d = evs[k + 1].1 - evs[k].1;
                if d == 0 { break }
                let s = if d > 0 { 1 } else { -1 };
                if dir != 0 && s != dir { break }
                dir = s;
                k += 1;
            }
            if k - i >= 2 && (evs[k].1 - e.1).abs() >= 12 { j = k }
        }
        if j > i {
            mark(e.0, e.1, e.3, &mut marks, &mut last_name);
            mark(evs[j].0, evs[j].1, false, &mut marks, &mut last_name);
            i = j + 1;
        } else {
            mark(e.0, e.1, e.3, &mut marks, &mut last_name);
            i += 1;
        }
    }
    marks
}

/// next_marking(): the next dynamic marking after ppq s on the take's lane, as the score shows them
/// (a hairpin's implied end is none): its event's (index, ppq), its level (place in DYNAMICS; an
/// fp's: f's) and whether it's an fp
fn next_marking(h: &dyn Host, env: &mut dyn Env, clip: Clip, cc: i32, s: f64, chan2: bool) -> Result<Option<((usize, f64), usize, bool)>, String> {
    let repeats = crate::codes::mark_repeats(&String::from_utf8_lossy(&get(h, clip, MARK_REPEAT_KEY)));
    let mut evs = Vec::new();
    let mut at = Vec::new();
    for (i, ppq, v, shape) in shaped(h, env, clip, cc, chan2) {
        let t = round(qn_of(h, clip, ppq)? * TPQ);
        evs.push((t, v, shape, crate::codes::mark_repeat_at(&repeats, cc as f64, ppq)));
        at.push((i, ppq));
    }
    let t0 = round(qn_of(h, clip, s)? * TPQ);
    for (t, text) in markings(&evs, theory::TPQ) {
        if t > t0 {
            if let Some(k) = evs.iter().position(|e| e.0 == t) {
                let fp = text == "fp";
                let level = nearest(dynamic_value(if fp { "f" } else { text }).unwrap_or(0)).1;
                return Ok(Some((at[k], level, fp)));
            }
        }
    }
    Ok(None)
}

/// text_ramp(): a crescendo (dir 1) or diminuendo (-1) written as text from ppq s at level start:
/// one ramp to the next dynamic marking (on it: its level; an fp: f just before it), the lane's
/// points between them gone; a marking there no higher (cresc.) / lower (decresc.): one level on,
/// implied, by the last note before it. Where the ramp ends; None with no marking after it
#[allow(clippy::too_many_arguments)]
fn text_ramp(h: &dyn Host, env: &mut dyn Env, clip: Clip, cc: i32, s: f64, start: i32, dir: i32, chan2: bool) -> Result<Option<f64>, String> {
    let Some(((_, stop), level, fp)) = next_marking(h, env, clip, cc, s, chan2)? else { return Ok(None) };
    let from = nearest(start).1;
    let (mut e, mut goal) = (stop, None);
    if (level as i32 - from as i32) * dir > 0 {
        if fp { e = stop - 1.0; goal = Some(implied(dynamic_value("f").unwrap_or(96))) }
    } else {
        let mut lastn: Option<f64> = None;              // (the last note before the marking)
        for n in &env.stage(clip).notes {
            if n.s > s + 1.5 && n.s < stop - 0.5 && lastn.is_none_or(|l| n.s > l) { lastn = Some(n.s) }
        }
        e = match lastn { Some(l) => before(h, clip, l)?, None => (s + 1.0).max(stop - 1.0) };
        goal = Some(hairpin_goal(start, dir));
    }
    if goal.is_some() && e > stop - 0.5 { e = stop; goal = None }   // (no room before it: on to the marking)
    let mut inside: Vec<(usize, f64)> = lane_cc(h, env, clip, cc, chan2).into_iter()
        .filter(|ev| ev.1 > s + 0.5 && ev.1 < stop - 0.5).map(|ev| (ev.0, ev.1)).collect();
    inside.sort_by(|a, b| b.0.cmp(&a.0));
    for &(i, p) in &inside {
        set_mark_repeat(h, clip, cc, p, false)?;
        env.cc_delete(clip, i);
    }
    if !inside.is_empty() { env.sort(clip) }
    set_point(h, env, clip, cc, s, start, 1, chan2);   // (linear: ramps to the next point)
    if let Some(g) = goal { set_point(h, env, clip, cc, e, g, 0, chan2) }
    Ok(Some(e))
}

/// S.set_text_pin: the hairpin starting at tick written as text (on: on the track) or as a wedge
/// (off: on the hands' tracks too)
fn set_text_pin(h: &dyn Host, tracks: &[Track], track: usize, tick: f64, on: bool, hands: &[usize]) -> Result<(), String> {
    let tick = (tick + 0.5).floor() as i64;
    let mut list = vec![track];
    if !on { for &k in hands { if k != track { list.push(k) } } }
    for (i, &k) in list.iter().enumerate() {
        let text = h.track_get_bytes(tracks[k], PINS_KEY).unwrap_or_default();
        let mut map: Vec<i64> = Vec::new();
        for run in text.split(|c| !(c.is_ascii_digit() || *c == b'.')).filter(|r| !r.is_empty()) {
            let q = tonumber(run).ok_or("edits: a text hairpin's place")?.f();
            let t = (q * TPQ + 0.5).floor();
            if !t.is_finite() || t.abs() > 9.0e15 { return Err("edits: a text hairpin's place".into()) }
            if !map.contains(&(t as i64)) { map.push(t as i64) }
        }
        let want = on && i == 0;
        if map.contains(&tick) != want {
            if want { map.push(tick) } else { map.retain(|&x| x != tick) }
            map.sort_unstable();
            let parts: Vec<String> = map.iter().map(|&t| crate::profiles::c_g(t as f64 / TPQ, 10)).collect();
            h.track_set(tracks[k], PINS_KEY, &parts.join(" "));
        }
    }
    Ok(())
}

/// E.hairpin: a hairpin (dir 1 crescendo, -1 diminuendo) over each take's selection: a ramp from the
/// level there to the dynamic where it ends (or on the note right after it), else one level on
/// (implied) by its last note; text: written as text, its ramp running on to the next marking
#[allow(clippy::too_many_arguments)]
pub fn hairpin(h: &dyn Host, env: &mut dyn Env, ctx: &Ctx, takes: &[Clip], tracks: &[Track], sel: usize, dir: i32, text: bool,
               chan2: bool) -> Result<Out, String> {
    for g in spans(h, env, &takes[..sel]) {
        let (t, clip) = (g.t, takes[g.t]);
        let cc = ctx.dyn_cc(t).unwrap_or(CC_DYNAMICS);
        let s = before(h, clip, g.s)?;
        let events = lane_cc(h, env, clip, cc, chan2);
        let mut start = lane_value(&events, s);
        if start == 0 { start = implied(dynamic_value("mf").unwrap_or(80)) }   // (no dynamic yet: none shown)
        let mut e = if text { text_ramp(h, env, clip, cc, s, start, dir, chan2)? } else { None };
        if e.is_none() {                                  // (a wedge, or text with no marking after it)
            let last = g.notes.last().ok_or("edits: a hairpin without notes")?;
            let mut end = (s + 1.0).max(before(h, clip, last.s)?);
            if g.notes.len() == 1 { end = (s + 1.0).max(g.e - 1.0) }
            // (a dynamic where it ends, or on the note right after it, is its goal: the ramp runs on to it)
            let mut target = None;
            for ev in &events { if (ev.1 - end).abs() < 0.5 && !is_implied(ev.2) { target = Some(ev.2) } }
            let nxt = if target.is_none() { next_start(h, env, clip, last.s, chan2) } else { None };
            if let Some(nx) = nxt {
                let at = before(h, clip, nx)?;
                for ev in &events { if (ev.1 - at).abs() < 1.5 && !is_implied(ev.2) { target = Some(ev.2); end = ev.1 } }
            }
            let target = target.unwrap_or_else(|| hairpin_goal(start, dir));
            let mut inside: Vec<(usize, f64)> = events.iter().filter(|ev| ev.1 > s + 0.5 && ev.1 < end - 0.5).map(|ev| (ev.0, ev.1)).collect();
            inside.sort_by(|a, b| b.0.cmp(&a.0));
            for &(i, p) in &inside {
                set_mark_repeat(h, clip, cc, p, false)?;
                env.cc_delete(clip, i);
            }
            set_point(h, env, clip, cc, s, start, 1, chan2);   // (linear: ramps to the next point)
            set_point(h, env, clip, cc, end, target, 0, chan2);
            e = Some(end);
        }
        let e = e.unwrap_or(s);
        let (q1, q2) = (qn_of(h, clip, s)?, qn_of(h, clip, e)?);
        let hands = ctx.hands_of(t).to_vec();
        let part = ctx.owner_of(t).map(String::from);
        let wrote = mirror(h, env, ctx, takes, t, cc, q1, q2, &hands, true, chan2)?;
        apply_all(h, env, ctx, takes, t, cc, q1, q2, &wrote, chan2)?;
        set_owner(h, ctx, takes, tracks, t, s, &hands, true, part.as_deref())?;
        set_text_pin(h, tracks, ctx.tt[t], (q1 * TPQ + 0.5).floor(), text, &hands)?;
    }
    Ok(Out::default())
}

/// E.set_hairpin_text: the hairpin starting at tick on track `track` written as text (on: its ramp
/// then runs on to the next dynamic marking, text_ramp) or as a wedge again (its ramp kept); cc:
/// the track's dynamics CC, dir: the hairpin's, hands: the other hands' tracks (with_cc: each take
/// mirrored to its own dynamics CC)
#[allow(clippy::too_many_arguments)]
pub fn set_hairpin_text(h: &dyn Host, env: &mut dyn Env, ctx: &Ctx, takes: &[Clip], tracks: &[Track], track: usize, tick: f64,
                        on: bool, cc: i32, dir: i32, hands: &[usize], chan2: bool) -> Result<Out, String> {
    set_text_pin(h, tracks, track, tick, on, hands)?;
    if !on { return Ok(Out::default()) }
    let Some(t) = take_at(h, ctx, takes, track, tick)? else { return Ok(Out::default()) };
    let clip = takes[t];
    let at = ppq_of(h, clip, tick / TPQ)?;
    let mut s = None;
    for ev in lane_cc(h, env, clip, cc, chan2) { if (ev.1 - at).abs() < 1.5 { s = Some((ev.1, ev.2)) } }
    let Some((s, start)) = s else { return Ok(Out::default()) };
    if let Some(e) = text_ramp(h, env, clip, cc, s, start, dir, chan2)? {
        let (q1, q2) = (qn_of(h, clip, s)?, qn_of(h, clip, e)?);
        let wrote = mirror(h, env, ctx, takes, t, cc, q1, q2, hands, true, chan2)?;
        apply_all(h, env, ctx, takes, t, cc, q1, q2, &wrote, chan2)?;
    }
    Ok(Out::default())
}

// ---- a dynamic or a hairpin anywhere along a note: by tick, not by the selected notes (a tied
// note's later piece, a beat inside a held note: core only, no Lua twin) ----

/// how far from a tick a note's start still counts as there (the score's notes are read on a grid:
/// a note played a little early or late shows on it)
const ON_NOTE_TOL: f64 = (theory::TPQ / 32) as f64;

/// where a dynamic, or a hairpin's end, at project tick `tick` goes in take `clip`: on a note of the
/// edit's voice starting there, as on that note (a tick before it, set_dynamic's place); else at the
/// tick itself, inside the note sounding there. The place and the note's start (or the place).
fn point_at(h: &dyn Host, env: &mut dyn Env, clip: Clip, tick: f64, chan2: bool) -> Result<(f64, f64), String> {
    let p = ppq_of(h, clip, tick / TPQ)?;
    let v2 = voice2_of(h, clip);
    let mut best: Option<f64> = None;
    for n in &env.stage(clip).notes {
        if !n.muted && (n.s - p).abs() <= ON_NOTE_TOL && v2(n.s, n.chan as i64, n.pitch as i64) == chan2
           && best.is_none_or(|b| (n.s - p).abs() < (b - p).abs()) { best = Some(n.s) }
    }
    match best {
        Some(s) => Ok((before(h, clip, s)?, s)),
        None => Ok((p, p)),
    }
}

/// the takes of `own` holding project tick `tick` (by place)
fn holding(h: &dyn Host, own: &[Clip], tick: f64) -> Result<Vec<usize>, String> {
    let q = tick / TPQ;
    let mut out = Vec::new();
    for (t, &clip) in own.iter().enumerate() {
        let (s, e) = h.clip_span(clip).ok_or("edits: no item")?;
        if q >= s - 1e-9 && q < e { out.push(t) }
    }
    Ok(out)
}

/// a hairpin left without a dynamic at its end before ppq, or running through it, that a dynamic
/// written at ppq is the goal of: its implied end goes (the ramp then runs on to ppq). An end before
/// ppq counts with no note of the voice starting between it and ppq (the hairpin ended on the note
/// sounding at ppq, or on the last one before it); an end after ppq with the ramp into it starting
/// before ppq. The end's ppq, or None.
fn open_hairpin_at(h: &dyn Host, env: &mut dyn Env, clip: Clip, cc: i32, ppq: f64, chan2: bool) -> Result<Option<f64>, String> {
    let events = shaped(h, env, clip, cc, chan2);
    let Some(k) = events.iter().rposition(|e| e.1 < ppq - 0.5) else { return Ok(None) };
    let (e, nxt) = (events[k], events.get(k + 1).copied());
    // (the ramp runs through ppq: its end after it, implied)
    if e.3 != 0 {
        if let Some(n) = nxt.filter(|n| n.1 > ppq + 0.5 && is_implied(n.2)) {
            env.cc_delete(clip, n.0);
            env.sort(clip);
            return Ok(Some(n.1));
        }
        return Ok(None);
    }
    // (it ended before ppq: e its implied end, the point before it a ramp)
    let Some(prev) = k.checked_sub(1).map(|i| events[i]) else { return Ok(None) };
    if !is_implied(e.2) || prev.3 == 0 { return Ok(None) }
    if let Some(n) = next_start(h, env, clip, e.1 + 1.5, chan2) {
        if before(h, clip, n)? < ppq - 1.5 { return Ok(None) }
    }
    env.cc_delete(clip, e.0);
    env.sort(clip);
    Ok(Some(e.1))
}

/// the hairpins a dynamic written at ppq keeps, where one starts there (a ramp, a point after it):
/// its end if implied, and on while each implied end starts a ramp of its own, as (place, the way
/// the ramp into it went, its shape); None where no hairpin starts at ppq
fn ramp_chain(events: &[(usize, f64, i32, i32)], ppq: f64) -> Option<Vec<(f64, i32, i32)>> {
    let mut k = events.iter().position(|e| (e.1 - ppq).abs() < 0.5 && e.3 != 0)?;
    events.get(k + 1)?;
    let mut out = Vec::new();
    while let Some(n) = events.get(k + 1) {
        if !is_implied(n.2) { break }
        out.push((n.1, if n.2 >= events[k].2 { 1 } else { -1 }, n.3));
        if n.3 == 0 { break }
        k += 1;
    }
    Some(out)
}

/// E.dynamic_at: a dynamic (value; fp: f held a moment, then p) at project tick `at` in each own
/// take holding it (point_at: on a note starting there as on that note, else inside the note
/// sounding there); the points after it repeating the level it replaces gone; a hairpin left
/// without a dynamic at its end just before it, or running through it, has it for its goal. A
/// hairpin starting there stays one (not with fp), and so do those its implied ends start: each
/// implied end one marking on from where its ramp now starts, the way it went (ramp_chain).
#[allow(clippy::too_many_arguments)]
pub fn dynamic_at(h: &dyn Host, env: &mut dyn Env, ctx: &Ctx, takes: &[Clip], tracks: &[Track], sel: usize, at: f64, value: i32,
                  fp: bool, chan2: bool) -> Result<Out, String> {
    for t in holding(h, &takes[..sel], at)? {
        let clip = takes[t];
        let cc = ctx.dyn_cc(t).unwrap_or(CC_DYNAMICS);
        let (ppq, start) = point_at(h, env, clip, at, chan2)?;
        let chain = if fp { None } else { ramp_chain(&shaped(h, env, clip, cc, chan2), ppq) };
        let mut active = None;
        for ev in lane_cc(h, env, clip, cc, chan2) {
            if ev.1 <= ppq + 0.5 { active = Some(ev) } else { break }
        }
        let repeated = !fp && active.is_some_and(|a| a.2 == value);
        let last = if repeated { None } else { repeats_after(h, env, clip, cc, ppq, chan2)? };
        let gone = open_hairpin_at(h, env, clip, cc, ppq, chan2)?;
        let mut fp_at = None;
        if fp {
            let start_qn = qn_of(h, clip, start)?;
            let hold_time = h.qn_time(start_qn).ok_or("edits: no time")? + FP_HOLD_SECONDS;
            let hold = ppq_of(h, clip, h.time_qn(hold_time).ok_or("edits: no QN")?)?;
            let end = ppq_of(h, clip, start_qn + FP_DURATION_QN)?;
            let remove: Vec<usize> = lane_cc(h, env, clip, cc, chan2).into_iter()
                .filter(|ev| ev.1 > ppq + 0.5 && ev.1 < end - 0.5).map(|ev| ev.0).collect();
            delete_sorted(env, clip, remove);
            fp_at = Some((hold, end));
        }
        set_point(h, env, clip, cc, ppq, if fp { 127 } else { value }, if chain.is_some() { 1 } else { 0 }, chan2);
        set_mark_repeat(h, clip, cc, ppq, repeated)?;
        if let Some((hold, end)) = fp_at {
            set_point(h, env, clip, cc, hold, 127, 1, chan2);
            set_point(h, env, clip, cc, end, dynamic_value("p").unwrap_or(49), 0, chan2);
            clear_mark_repeats(h, clip, cc, ppq + 1.0, end - 1.0)?;
        }
        // (mirrored from the start of the hairpin it ends (its ramp changed), or from it, to the last
        // point it touched)
        let mut lo = ppq;
        let mut hi = ppq;
        let mut level = value;
        for &(p, dir, shape) in chain.iter().flatten() {
            level = hairpin_goal(level, dir);
            set_point(h, env, clip, cc, p, level, shape, chan2);
            hi = hi.max(p);
        }
        if let Some(g) = gone {
            hi = hi.max(g);
            if let Some(s) = lane_cc(h, env, clip, cc, chan2).into_iter().filter(|ev| ev.1 < ppq - 0.5).last() { lo = lo.min(s.1) }
        }
        if let Some(l) = last { hi = hi.max(l) }
        if let Some((_, end)) = fp_at { hi = hi.max(end) }
        let (q1, q2) = (qn_of(h, clip, lo)?, qn_of(h, clip, hi)?);
        let hands = ctx.hands_of(t).to_vec();
        let part = ctx.owner_of(t).map(String::from);
        let wrote = mirror(h, env, ctx, takes, t, cc, q1, q2, &hands, true, chan2)?;
        apply_all(h, env, ctx, takes, t, cc, q1, q2, &wrote, chan2)?;
        set_owner(h, ctx, takes, tracks, t, ppq, &hands, true, part.as_deref())?;
        if let Some((hold, end)) = fp_at {
            set_owner(h, ctx, takes, tracks, t, hold, &hands, true, part.as_deref())?;
            set_owner(h, ctx, takes, tracks, t, end, &hands, true, part.as_deref())?;
        }
    }
    Ok(Out::default())
}

/// the level a hairpin starting at ppq starts from: a point's there; inside a ramp, the level that
/// ramp was going to (its end's, when implied: it now stops there; else where it has got to, as the
/// nearest dynamic's implied level, so that no marking shows); else the lane's (0: none yet)
fn level_from(events: &[(usize, f64, i32, i32)], ppq: f64) -> i32 {
    if let Some(p) = events.iter().find(|p| (p.1 - ppq).abs() <= 1.5) { return p.2 }
    let prev = events.iter().rev().find(|p| p.1 < ppq);
    let nxt = events.iter().find(|p| p.1 > ppq);
    match (prev, nxt) {
        (Some(a), Some(b)) if a.3 != 0 && b.1 > a.1 => {
            if is_implied(b.2) { return b.2 }
            let v = a.2 as f64 + (b.2 - a.2) as f64 * (ppq - a.1) / (b.1 - a.1);
            implied(DYNAMICS[nearest((v + 0.5).floor() as i32).1 - 1].1)
        }
        (Some(a), _) => a.2,
        _ => 0,
    }
}

/// E.hairpin_at: a hairpin (dir 1 crescendo, -1 diminuendo) from project tick `from` to `to` in
/// each own take holding `from`, each end as point_at places it (on a note starting there as on that
/// note, else inside the note sounding there): a ramp from the level at its start (level_from) to
/// the dynamic written at its end (kept as it is: a hairpin starting there stays one), else to one
/// level on, implied, at its end; the lane's points between them gone. text: written as text, its
/// ramp running on to the next dynamic marking (text_ramp; with none after it, as a wedge's).
#[allow(clippy::too_many_arguments)]
pub fn hairpin_at(h: &dyn Host, env: &mut dyn Env, ctx: &Ctx, takes: &[Clip], tracks: &[Track], sel: usize, from: f64, to: f64,
                  dir: i32, text: bool, chan2: bool) -> Result<Out, String> {
    if to <= from { return Err("edits: a hairpin that ends before it starts".into()) }
    for t in holding(h, &takes[..sel], from)? {
        let clip = takes[t];
        let cc = ctx.dyn_cc(t).unwrap_or(CC_DYNAMICS);
        let (s, _) = point_at(h, env, clip, from, chan2)?;
        let mut start = level_from(&shaped(h, env, clip, cc, chan2), s);
        if start == 0 { start = implied(dynamic_value("mf").unwrap_or(80)) }   // (no dynamic yet: none shown)
        let mut e = if text { text_ramp(h, env, clip, cc, s, start, dir, chan2)? } else { None };
        if e.is_none() {                                  // (a wedge, or text with no marking after it)
            let item_end = h.clip_span(clip).ok_or("edits: no item")?.1 * TPQ;
            let (mut end, _) = point_at(h, env, clip, to.min(item_end - 1.0), chan2)?;
            end = end.max(s + 1.0);
            // (a dynamic written where it ends is its goal, its shape kept: a hairpin from there stays)
            let events = shaped(h, env, clip, cc, chan2);
            let mut target = None;
            for ev in &events {
                if (ev.1 - end).abs() <= 1.5 && ev.1 > s + 0.5 && !is_implied(ev.2) { target = Some((ev.2, ev.3)); end = ev.1 }
            }
            let (goal, shape) = target.unwrap_or_else(|| (hairpin_goal(start, dir), 0));
            let mut inside: Vec<(usize, f64)> = events.iter().filter(|ev| ev.1 > s + 0.5 && ev.1 < end - 0.5).map(|ev| (ev.0, ev.1)).collect();
            inside.sort_by(|a, b| b.0.cmp(&a.0));
            for &(i, p) in &inside {
                set_mark_repeat(h, clip, cc, p, false)?;
                env.cc_delete(clip, i);
            }
            if !inside.is_empty() { env.sort(clip) }
            set_point(h, env, clip, cc, s, start, 1, chan2);   // (linear: ramps to the next point)
            set_point(h, env, clip, cc, end, goal, shape, chan2);
            e = Some(end);
        }
        let e = e.unwrap_or(s);
        let (q1, q2) = (qn_of(h, clip, s)?, qn_of(h, clip, e)?);
        let hands = ctx.hands_of(t).to_vec();
        let part = ctx.owner_of(t).map(String::from);
        let wrote = mirror(h, env, ctx, takes, t, cc, q1, q2, &hands, true, chan2)?;
        apply_all(h, env, ctx, takes, t, cc, q1, q2, &wrote, chan2)?;
        set_owner(h, ctx, takes, tracks, t, s, &hands, true, part.as_deref())?;
        set_text_pin(h, tracks, ctx.tt[t], (q1 * TPQ + 0.5).floor(), text, &hands)?;
    }
    Ok(Out::default())
}

// ---- a whole line of dynamics at once (an import's) ----

/// a dynamic (its level; fp) or a hairpin (dir; the tick it ends at, none: at the next dynamic; written as text), at a tick
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Line { Level(i32, bool), Pin(i32, Option<i64>, bool) }

/// where a line's marks go: each one's place, and an fp's two after it
struct Places<'a> { /// a mark's place by its tick; the last note's start in between two places
    at: &'a mut dyn FnMut(i64) -> Result<f64, String>, last: &'a dyn Fn(f64, f64) -> Option<f64>, fp: &'a dyn Fn(f64) -> Result<(f64, f64), String> }

/// The points of a line of marks (in order), as set_dynamic and hairpin_at would leave them: (place, level,
/// shape); a hairpin goes to the dynamic where it ends (one the other way: a level on, implied, just before it),
/// else to one level on, implied. And which are a level written again on purpose.
fn line_points(marks: &[(i64, Line)], pl: &mut Places) -> Result<(Vec<(f64, i32, i32)>, Vec<f64>), String> {
    let (mut pts, mut again): (Vec<(f64, i32, i32)>, Vec<f64>) = Default::default();
    // (the hairpin not at its end yet: from where and from which level, its way, its goal, where it ends)
    let mut open: Option<(f64, i32, i32, i32, f64)> = None;
    let mut level = 0;
    for &(tick, m) in marks {
        let p = (pl.at)(tick)?;
        if let Some((s, from, dir, goal, end)) = open.take() {
            let toward = matches!(m, Line::Level(v, fp) if (nearest(v).1 as i32 - nearest(from).1 as i32) * dir > 0 && !fp);
            if !(toward && end >= p - 1.5) {
                let stop = if end < p - 1.5 { Some(end) } else if matches!(m, Line::Level(..)) { Some((pl.last)(s + 1.5, p - 0.5).unwrap_or(p - 1.0).max(s + 1.0)) } else { None };
                if let Some(e) = stop.filter(|e| *e < p - 0.5) { pts.push((e, goal, 0)) }
                level = goal;
            }
        }
        match m {
            Line::Level(_, true) => {
                let (hold, end) = (pl.fp)(p)?;
                let low = dynamic_value("p").unwrap_or(49);
                pts.extend([(p, 127, 0), (hold, 127, 1), (end, low, 0)]);
                level = low;
            }
            Line::Level(v, false) => {
                if v == level { again.push(p) }
                pts.push((p, v, 0));
                level = v;
            }
            Line::Pin(dir, to, _) => {
                if level == 0 { level = implied(dynamic_value("mf").unwrap_or(80)) }       // (no dynamic yet: none shown)
                match pts.last_mut() { Some(l) if (l.0 - p).abs() < 1.5 => l.2 = 1, Some(l) if l.0 > p => continue, _ => pts.push((p, level, 1)) }
                let end = match to { Some(t) => (pl.at)(t)?.max(p + 1.0), None => f64::INFINITY };
                open = Some((p, level, dir, hairpin_goal(level, dir), end));
            }
        }
    }
    if let Some((s, _, _, goal, end)) = open { pts.push((if end.is_finite() { end } else { s + 4.0 * TPQ }, goal, 0)) }
    // (one at a place, in order)
    pts.sort_by(|a, b| a.0.total_cmp(&b.0));
    pts.dedup_by(|b, a| (a.0 - b.0).abs() < 0.5 && { *a = (a.0, b.1, b.2); true });
    Ok((pts, again))
}

/// The marks of an own take `t` of the edit's that has no dynamics yet written in one go, in its other hands' takes
/// too; its notes' velocities where they follow them
pub fn write_line(h: &dyn Host, env: &mut dyn Env, e: &DynEdit, t: usize, marks: &[(i64, Line)]) -> Result<(), String> {
    let (ctx, takes, clip) = (&e.ctx, &e.takes, e.takes[t]);
    let last = ppq_of(h, clip, h.clip_span(clip).ok_or("edits: no item")?.1)? - 1.0;
    let mut starts: Vec<f64> = env.stage(clip).notes.iter().filter(|n| !layer::second(n.chan as i64)).map(|n| n.s).collect();
    starts.sort_by(f64::total_cmp);
    let near = |p: f64| { let i = starts.partition_point(|&s| s < p); [i.checked_sub(1), Some(i)].into_iter().flatten().filter_map(|i| starts.get(i).copied()).min_by(|a, b| (a - p).abs().total_cmp(&(b - p).abs())) };
    let (pts, again) = line_points(marks, &mut Places {
        at: &mut |tick| {
            let p = ppq_of(h, clip, tick as f64 / TPQ)?;
            match near(p).filter(|s| (s - p).abs() <= ON_NOTE_TOL) { Some(s) => before(h, clip, s), None => Ok(p.min(last)) }
        },
        last: &|a, b| starts[..starts.partition_point(|&s| s < b)].last().copied().filter(|&s| s > a).map(|s| s - 1.0),
        fp: &|p| {
            let q = qn_of(h, clip, near(p).filter(|s| (s - p).abs() <= 1.5).unwrap_or(p))?;
            let hold = h.time_qn(h.qn_time(q).ok_or("edits: no time")? + FP_HOLD_SECONDS).ok_or("edits: no QN")?;
            Ok((ppq_of(h, clip, hold)?, ppq_of(h, clip, q + FP_DURATION_QN)?))
        },
    })?;
    let hands = ctx.hands_of(t).to_vec();
    let mut all = vec![t];
    for &k in &hands { all.extend(ctx.tk[k].iter().copied().filter(|i| *i != t)) }
    for &i in &all {
        let (clip, cc) = (takes[i], ctx.dyn_cc(i).unwrap_or(CC_DYNAMICS));
        for p in &pts { env.cc_insert(clip, p.0, 0, cc, p.1) }
        env.sort(clip);
        let lane = lane_cc(h, env, clip, cc, false);
        for p in pts.iter().filter(|p| p.2 != 0) { if let Some(ev) = lane.iter().find(|ev| (ev.1 - p.0).abs() < 0.5) { env.cc_set_shape(clip, ev.0, p.2) } }
        env.sort(clip);
        for &p in &again { set_mark_repeat(h, clip, cc, p, true)? }
        if !ctx.vel[i] { continue }
        let starts: Vec<f64> = env.stage(clip).notes.iter().map(|n| n.s).collect();
        for (k, s) in starts.into_iter().enumerate() {
            if let Some(v) = level_at(&pts, s + 2.0) { env.stage(clip).set(k, None, None, None, None, None, None, Some(((v + 0.5).floor() as i32).clamp(1, 127)), true); }
        }
    }
    if !hands.is_empty() { for p in &pts { set_owner(h, ctx, takes, &e.tracks, t, p.0, &hands, true, None)? } }
    for m in marks {
        if let (tick, Line::Pin(_, _, true)) = *m {
            let p = ppq_of(h, clip, tick as f64 / TPQ)?;
            let at = match near(p).filter(|s| (s - p).abs() <= ON_NOTE_TOL) { Some(s) => before(h, clip, s)?, None => p };
            set_text_pin(h, &e.tracks, ctx.tt[t], (qn_of(h, clip, at)? * TPQ + 0.5).floor(), true, &hands)?;
        }
    }
    Ok(())
}

// ---- the markings in the score: moved, an end of a hairpin moved, removed ----

/// edit.lua's ARTIC_CC: the CC an articulation is written with
fn artic_cc(name: &[u8]) -> Option<i32> {
    match name {
        b"staccato" | b"staccatissimo" => Some(CC_LENGTH),
        b"tenuto" => Some(24),
        b"accent" | b"marcato" => Some(25),
        b"tremolo" => Some(CC_TREMOLO),
        _ => None,
    }
}

/// A marking clicked in the score (edit.lua's m): its track (by place) and tick, its other end (a
/// hairpin's, a pedal's, a slur's), its CCs (a text's), its custom markings, its hands' tracks, the
/// staff its dynamic is on (owner) and is moved to (target)
pub struct Mark {
    pub kind: Vec<u8>,
    pub name: Vec<u8>,
    pub track: usize,
    pub tick: f64,
    pub t2: Option<f64>,
    pub ccs: Vec<i32>,
    pub cc: i32,
    pub marks: Option<Vec<take::Mark>>,
    pub hands: Vec<usize>,
    pub owner: Option<String>,
    pub target: Option<String>,
}
/// tracks' dynamics as an edit takes them: the takes it's of first (`own` of them), then those it
/// reaches besides, a keyboard's other hands'
pub struct DynEdit { pub takes: Vec<Clip>, pub tracks: Vec<Track>, pub own: usize, pub ctx: Ctx }
impl DynEdit {
    /// of: the tracks, each with its other hands'. (Which takes' notes follow the dynamics:
    /// Ctx::follow; the staff they're written on: Ctx::written_on; none till then)
    pub fn new(h: &dyn Host, of: &[(Track, Vec<Track>)]) -> DynEdit {
        fn place(tracks: &mut Vec<Track>, t: Track) -> usize {
            tracks.iter().position(|&x| x == t).unwrap_or_else(|| { tracks.push(t); tracks.len() - 1 })
        }
        let (mut takes, mut tracks, mut tt, mut hands): (Vec<Clip>, Vec<Track>, Vec<usize>, Vec<Vec<usize>>) = Default::default();
        for (t, others) in of {
            let k = place(&mut tracks, *t);
            if tt.contains(&k) { continue }
            let list: Vec<usize> = others.iter().map(|&o| place(&mut tracks, o)).collect();
            for clip in h.track_clips(*t) { takes.push(clip); tt.push(k); hands.push(list.clone()) }
        }
        let own = takes.len();
        let mut tk = vec![Vec::new(); tracks.len()];
        for (i, &k) in tt.iter().enumerate() { tk[k].push(i) }
        for (k, &t) in tracks.iter().enumerate() {
            if !tk[k].is_empty() { continue }                // (an own one's: all there)
            for clip in h.track_clips(t) { tk[k].push(takes.len()); takes.push(clip); tt.push(k) }
        }
        let cc: Vec<Option<i32>> = vec![Some(CC_DYNAMICS); tracks.len()];
        let ctx = Ctx { vel: vec![false; takes.len()], dcc: tt.iter().map(|&k| cc[k]).collect(), tt, tk, hands, owner: vec![None; own] };
        DynEdit { takes, tracks, own, ctx }
    }
}

/// a marking of the score as an edit takes it, with the takes and the tracks it reaches: its
/// staff's track's (the edit's own), then a keyboard's other hands'
pub struct MarkEdit { pub takes: Vec<Clip>, pub tracks: Vec<Track>, pub ctx: Ctx, pub mark: Mark }
impl MarkEdit {
    /// marks: its custom markings (a text's); owner, target: the grand staff's part it's on, and
    /// is moved to. (Which takes' notes follow the dynamics: Ctx::follow; none till then)
    pub fn new(h: &dyn Host, track: Track, hands: &[Track], m: &crate::layout::MarkRec, marks: Option<Vec<take::Mark>>,
               owner: Option<String>, target: Option<String>) -> MarkEdit {
        let mut tracks = vec![track];
        for &t in hands { if !tracks.contains(&t) { tracks.push(t) } }
        let (mut takes, mut tt, mut tk) = (Vec::new(), Vec::new(), Vec::new());
        let mut dcc = Vec::new();
        for (k, &t) in tracks.iter().enumerate() {
            let cc = Some(CC_DYNAMICS);
            let clips = h.track_clips(t);
            tk.push((takes.len()..takes.len() + clips.len()).collect());
            tt.extend(clips.iter().map(|_| k));
            dcc.extend(clips.iter().map(|_| cc));
            takes.extend(clips);
        }
        let ctx = Ctx { vel: vec![false; takes.len()], tt, tk, dcc, hands: Vec::new(), owner: Vec::new() };
        let text = |v: &Option<String>| v.as_ref().map(|s| s.clone().into_bytes()).unwrap_or_default();
        let mark = Mark {
            kind: m.kind.as_bytes().to_vec(), name: text(&m.name), track: 0, tick: m.tick.unwrap_or(0.0), t2: m.t2,
            ccs: m.ccs.iter().flatten().map(|&c| c as i32).collect(), cc: CC_DYNAMICS,
            marks, hands: (1..tracks.len()).collect(), owner, target,
        };
        MarkEdit { takes, tracks, ctx, mark }
    }
}

/// delete_points(): the points of cc within tol ticks of project tick `tick` taken out; how many
fn delete_points(h: &dyn Host, env: &mut dyn Env, clip: Clip, cc: i32, tick: f64, tol: f64, chan2: bool) -> Result<usize, String> {
    let mut idx = Vec::new();
    for (i, ppq, _) in lane_cc(h, env, clip, cc, chan2) {
        if (qn_of(h, clip, ppq)? * TPQ - tick).abs() <= tol { idx.push(i) }
    }
    let n = idx.len();
    delete_sorted(env, clip, idx);
    Ok(n)
}

/// the articulations' texts among the markings taken away: the notes they covered go back to what the
/// text before them gives (or to none)
fn lift_texts(h: &dyn Host, env: &mut dyn Env, clip: Clip, t: usize, marks: &[take::Mark], map: &mut WMap, chan2: bool) -> Result<(), String> {
    for mark in marks {
        if text_sets(mark.effect.as_deref()).is_empty() { continue }
        if let Some(text) = take::remove_custom_marks(h, clip, std::slice::from_ref(mark))? {
            texts_changed(h, env, clip, t, mark.ppq.f(), &text, map, chan2)?;
        }
    }
    Ok(())
}

/// whether one of these markings is a text setting the lane (its switches then its notes': texts_changed)
fn text_on(marks: &[take::Mark], cc: i32) -> bool { marks.iter().any(|k| text_sets(k.effect.as_deref()).iter().any(|l| l.0 == cc as i64)) }

const QUARTER_TOL: f64 = (theory::TPQ / 16) as f64;

/// E.move_mark: a dynamic, or a technique / mute / vibrato text, moved from its tick to the note at
/// `to` (its points too, in force from there; a keyboard's other hands too; its articulations' texts put
/// on the note there, its other custom markings moved)
#[allow(clippy::too_many_arguments)]
pub fn move_mark(h: &dyn Host, env: &mut dyn Env, ctx: &Ctx, takes: &[Clip], tracks: &[Track], m: &Mark, to_tick: f64,
                 chan2: bool) -> Result<Out, String> {
    let (Some(t), Some(t2)) = (take_at(h, ctx, takes, m.track, m.tick)?, take_at(h, ctx, takes, m.track, to_tick)?) else {
        return Err("edits: no take at the marking or where it goes".into());
    };
    let (take, take2) = (takes[t], takes[t2]);
    let dyn_mark = m.kind == b"dyn";
    let ccs: Vec<i32> = if dyn_mark { vec![m.cc] } else { m.ccs.clone() };
    let lengths: Vec<take::Mark> = m.marks.iter().flatten().filter(|k| !text_sets(k.effect.as_deref()).is_empty()).cloned().collect();
    for cc in ccs {
        if text_on(&lengths, cc) { continue }
        let from = ppq_of(h, take, m.tick / TPQ)?;
        let to = before(h, take2, ppq_of(h, take2, to_tick / TPQ)?)?;
        let repeated = is_mark_repeat(h, take, cc, from)?;
        let v = lane_value(&lane_cc(h, env, take, cc, chan2), from);
        delete_points(h, env, take, cc, m.tick, QUARTER_TOL, chan2)?;
        set_mark_repeat(h, take, cc, from, false)?;
        set_point(h, env, take2, cc, to, v, 0, chan2);
        set_mark_repeat(h, take2, cc, to, repeated)?;
        if dyn_mark {
            set_owner(h, ctx, takes, tracks, t, from, &m.hands, false, m.owner.as_deref())?;
            set_owner(h, ctx, takes, tracks, t2, to, &m.hands, true, m.target.as_deref().or(m.owner.as_deref()))?;
            let q1 = (m.tick.min(to_tick) - QUARTER_TOL) / TPQ;
            let q2 = (m.tick.max(to_tick) + QUARTER_TOL) / TPQ;
            let wrote = mirror(h, env, ctx, takes, t2, cc, q1, q2, &m.hands, true, chan2)?;
            apply_all(h, env, ctx, takes, t2, cc, q1, q2, &wrote, chan2)?;
        }
    }
    if let Some(marks) = &m.marks {
        let to = before(h, take2, ppq_of(h, take2, to_tick / TPQ)?)?;
        let mut moved: Option<(f64, i64)> = None;
        for n in &env.stage(take2).notes {
            if !n.muted && (n.s - to).abs() <= QUARTER_TOL { moved = Some((n.s, n.pitch as i64)); break }
        }
        if let (false, Some((ppq, pitch))) = (lengths.is_empty(), moved) {   // (an articulation's text with no note there stays)
            let mut map = written_map(h, env, take);
            lift_texts(h, env, take, t, &lengths, &mut map, chan2)?;
            written_save(h, env, take, &map)?;
            let mut map = written_map(h, env, take2);
            for mark in &lengths {
                place_lane_text(h, env, take2, t2, round(ppq), pitch, mark.effect.as_deref().unwrap_or_default(), &mark.text, &mut map, chan2)?;
            }
            written_save(h, env, take2, &map)?;
        }
        let others: Vec<take::Mark> = marks.iter().filter(|k| text_sets(k.effect.as_deref()).is_empty()).cloned().collect();
        // (moved within the marking's own take, at the place in the take it goes to: the Lua's)
        let (ppq, pitch) = match moved { Some((p, q)) => (Num::F(p), Some(Num::I(q))), None => (Num::F(to), None) };
        if let Some(text) = take::move_custom_marks(h, take, &others, ppq, pitch)? {
            h.clip_set(take, MARKS_KEY, &String::from_utf8_lossy(&text));
        }
    }
    Ok(Out::default())
}

/// E.move_hairpin_endpoint: one end of a hairpin (which: 1 its start, 2 its end) from old_tick to
/// tick (both already as the Lua makes them), its ramp from new_s to new_e kept straight (the points
/// between them gone)
#[allow(clippy::too_many_arguments)]
pub fn move_hairpin_end(h: &dyn Host, env: &mut dyn Env, ctx: &Ctx, takes: &[Clip], tracks: &[Track], m: &Mark, which: i64, tick: f64,
                        old_tick: f64, new_s: f64, new_e: f64, chan2: bool) -> Result<Out, String> {
    let (Some(ot), Some(nt)) = (take_at(h, ctx, takes, m.track, old_tick)?, take_at(h, ctx, takes, m.track, tick)?) else {
        return Err("edits: no take at the hairpin's end".into());
    };
    let (old_take, new_take, cc) = (takes[ot], takes[nt], m.cc);
    // (cc_event_near: the lane's point nearest the old end, within a 64th)
    let old_ppq = ppq_of(h, old_take, old_tick / TPQ)?;
    let events = lane_cc(h, env, old_take, cc, chan2);
    let mut best: Option<((usize, f64, i32), f64)> = None;
    for ev in &events {
        let d = (ev.1 - old_ppq).abs();
        if d <= QUARTER_TOL && best.is_none_or(|b| d < b.1) { best = Some((*ev, d)) }
    }
    let ev = best.map(|b| b.0);
    let value = match ev { Some(e) => e.2, None => lane_value(&events, old_ppq) };
    let shape = if which == 1 { 1 } else { ev.map_or(0, |e| env.cc_shape(old_take, e.0)) };
    if let Some(e) = ev { env.cc_delete(old_take, e.0); env.sort(old_take) }
    let new_ppq = ppq_of(h, new_take, tick / TPQ)?;
    let (lo, hi) = if new_s <= new_e { (new_s, new_e) } else { (new_e, new_s) };
    // (the takes at both ends; the Lua's list stops at the first end with none)
    for end in [lo, hi] {
        let Some(k) = take_at(h, ctx, takes, m.track, end)? else { break };
        let tk = takes[k];
        let mut gone = Vec::new();
        for (i, ppq, _) in lane_cc(h, env, tk, cc, chan2) {
            let t = round(qn_of(h, tk, ppq)? * TPQ) as f64;
            if t > lo && t < hi { gone.push(i) }
        }
        delete_sorted(env, tk, gone);
    }
    set_point(h, env, new_take, cc, new_ppq, value, shape, chan2);
    if which == 1 {
        set_owner(h, ctx, takes, tracks, ot, old_ppq, &m.hands, false, m.owner.as_deref())?;
        set_owner(h, ctx, takes, tracks, nt, new_ppq, &m.hands, true, m.owner.as_deref())?;
    }
    let (q1, q2) = (lo / TPQ, hi / TPQ);
    let wrote = mirror(h, env, ctx, takes, nt, cc, q1, q2, &m.hands, true, chan2)?;
    apply_all(h, env, ctx, takes, nt, cc, q1, q2, &wrote, chan2)?;
    Ok(Out::default())
}

/// E.remove_mark: a marking clicked in the score taken away: a change made there deleted (the
/// setting before it carries on); a hairpin made a step (its implied end gone); a pedal's down and up;
/// a text's custom markings and points; a slur's or legato marking's CC19 in every take it runs
/// through (the slurs timed again); an articulation from the notes struck there only. A keyboard's
/// other hands get the same lane there after.
#[allow(clippy::too_many_arguments)]
pub fn remove_mark(h: &dyn Host, env: &mut dyn Env, ctx: &Ctx, takes: &[Clip], tracks: &[Track], m: &Mark, meant: &retime::Meant,
                   overlap: f64, chan2: bool) -> Result<Out, String> {
    let Some(t) = take_at(h, ctx, takes, m.track, m.tick)? else { return Err("edits: no take at the marking".into()) };
    let clip = takes[t];
    let kind = m.kind.as_slice();
    // (afterwards, a keyboard's other hands get the same lane there: mirror)
    let mirrored = |h: &dyn Host, env: &mut dyn Env, cc: i32, t1: f64, t2: f64| -> Result<(), String> {
        let (q1, q2) = ((t1 - QUARTER_TOL) / TPQ, (t2 + QUARTER_TOL) / TPQ);
        // (the pedal to the hands' pedal lanes: their dynamics CC is for the dynamics only)
        let wrote = mirror(h, env, ctx, takes, t, cc, q1, q2, &m.hands, cc != CC_PEDAL, chan2)?;
        if cc != CC_PEDAL { apply_all(h, env, ctx, takes, t, cc, q1, q2, &wrote, chan2)? }
        Ok(())
    };
    match kind {
        b"dyn" => {
            let cc = m.cc;
            // (a hairpin's goal: the hairpin goes back to one level on, by its last note)
            let at = ppq_of(h, clip, m.tick / TPQ)?;
            let events = lane_cc(h, env, clip, cc, chan2);
            clear_mark_repeats(h, clip, cc, at - QUARTER_TOL, at + QUARTER_TOL)?;
            let (mut ramp, mut gone) = (None, None);
            for (i, ev) in events.iter().enumerate() {
                if (ev.1 - at).abs() <= QUARTER_TOL + 1.0 && gone.is_none() {
                    gone = Some(*ev);
                    if let Some(p) = i.checked_sub(1).map(|k| events[k]) {
                        if env.cc_shape(clip, p.0) != 0 { ramp = Some(p) }
                    }
                }
            }
            delete_points(h, env, clip, cc, m.tick, QUARTER_TOL, chan2)?;
            if let (Some(ramp), Some(gone)) = (ramp, gone) {
                if gone.2 != ramp.2 {
                    let mut lastn: Option<f64> = None;          // (the hairpin's last note: the last before the goal)
                    for n in &env.stage(clip).notes {
                        if n.s > ramp.1 + 1.5 && n.s < gone.1 - 0.5 && lastn.is_none_or(|l| n.s > l) { lastn = Some(n.s) }
                    }
                    let e = match lastn { Some(l) => before(h, clip, l)?, None => gone.1 };
                    set_point(h, env, clip, cc, e, hairpin_goal(ramp.2, if gone.2 > ramp.2 { 1 } else { -1 }), 0, chan2);
                }
            }
            mirrored(h, env, cc, m.tick, m.tick)?;
            set_owner(h, ctx, takes, tracks, t, ppq_of(h, clip, m.tick / TPQ)?, &m.hands, false, m.owner.as_deref())?;
        }
        b"pedal" => {                                    // (its down and up points go)
            delete_points(h, env, clip, CC_PEDAL, m.tick, 2.0, chan2)?;
            if let Some(t2) = m.t2 {
                let k = take_at(h, ctx, takes, m.track, t2)?.unwrap_or(t);
                delete_points(h, env, takes[k], CC_PEDAL, t2, 2.0, chan2)?;
            }
            mirrored(h, env, CC_PEDAL, m.tick, m.t2.unwrap_or(m.tick))?;
        }
        b"pin" => {
            // (its ramp becomes a step; the level it implied at its end goes, a written dynamic there stays)
            let cc = m.cc;
            let t2 = m.t2.ok_or("edits: a hairpin without its end")?;
            let (s_ppq, e_ppq) = (ppq_of(h, clip, m.tick / TPQ)?, ppq_of(h, clip, t2 / TPQ)?);
            let mut drop = None;
            for ev in lane_cc(h, env, clip, cc, chan2) {
                if ev.1 >= s_ppq - QUARTER_TOL && ev.1 < e_ppq - QUARTER_TOL { env.cc_set_shape(clip, ev.0, 0) }
                if (ev.1 - e_ppq).abs() <= QUARTER_TOL && is_implied(ev.2) { drop = Some(ev.0) }
            }
            if let Some(i) = drop { env.cc_delete(clip, i) }
            env.sort(clip);
            set_text_pin(h, tracks, m.track, m.tick, false, &m.hands)?;
            mirrored(h, env, cc, m.tick, t2)?;
        }
        b"text" => {
            let at = ppq_of(h, clip, m.tick / TPQ)?;
            if let Some(marks) = &m.marks {
                if marks.iter().any(|k| !text_sets(k.effect.as_deref()).is_empty()) {
                    let mut map = written_map(h, env, clip);
                    lift_texts(h, env, clip, t, marks, &mut map, chan2)?;
                    written_save(h, env, clip, &map)?;
                }
                if let Some(text) = take::remove_custom_marks(h, clip, marks)? {
                    h.clip_set(clip, MARKS_KEY, &String::from_utf8_lossy(&text));
                }
            }
            for &cc in &m.ccs {
                if !text_on(m.marks.as_deref().unwrap_or(&[]), cc) {
                    clear_mark_repeats(h, clip, cc, at - QUARTER_TOL, at + QUARTER_TOL)?;
                    delete_points(h, env, clip, cc, m.tick, QUARTER_TOL, chan2)?;
                }
            }
        }
        b"legato" | b"slur" => {
            // (its CC19 points in every take of the track it runs through: a slur right before or
            // after it starts or ends a tick away)
            for &k in &ctx.tk[m.track] {
                let tk = takes[k];
                let mut idx = Vec::new();
                for (i, ppq, _) in lane_cc(h, env, tk, CC_LEGATO, chan2) {
                    let tt = round(qn_of(h, tk, ppq)? * TPQ) as f64;
                    if tt >= m.tick && m.t2.is_none_or(|e| tt <= e) { idx.push(i) }
                }
                if idx.is_empty() { continue }
                delete_sorted(env, tk, idx);
                retime::retime_slurs(h, env, takes, &[k], meant, overlap, chan2)?;
            }
        }
        _ => {
            let Some(cc) = artic_cc(&m.name) else { return Ok(Out::default()) };
            let mut map = written_map(h, env, clip);
            // (the notes there as the MIDI has them: within a 64th of where the score shows them)
            let win = spell_tolerance(h, clip);
            let at = ppq_of(h, clip, m.tick / TPQ)?;
            let (s1, stop) = chord_span(h, env, clip, at, &map, win)?;
            // (a sign written where a text of its lane is in force: the notes play as the text says again)
            let text = if TEXT_LANES.contains(&cc) { text_value(&lane_texts(h, clip, cc), s1).0 } else { 0 };
            let b = before(h, clip, s1)?;
            set_note_lane(h, env, clip, cc, b, stop, text, chan2);
            if TEXT_LANES.contains(&cc) { set_mark_repeat(h, clip, cc, before(h, clip, s1)?, false)? }
            if cc == CC_LENGTH {                            // (the notes there play their whole value again)
                let f = factor(env, clip, text as i64);
                let notes: Vec<Sel> = env.stage(clip).notes.iter().enumerate()
                    .map(|(index, n)| Sel { t: 0, index, s: n.s, e: n.e, pitch: n.pitch as i64, chan: 0, vel: 0, qs: 0.0, qe: 0.0 }).collect();
                for n in notes.iter().filter(|n| (n.s - at).abs() <= win) {
                    let w = written_of(&map, n);
                    set_played(env, &mut map, clip, n, w, f);
                }
                env.sort(clip);
                written_save(h, env, clip, &map)?;
            }
        }
    }
    Ok(Out::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_of_marks() {
        use Line::{Level, Pin};
        let points = |marks: &[(i64, Line)]| line_points(marks, &mut Places { at: &mut |t| Ok(t as f64), last: &|a, b| (b > 700.0 && a < 700.0).then_some(700.0), fp: &|p| Ok((p + 10.0, p + 480.0)) }).unwrap();
        let (p, f) = (49, 96);
        // a hairpin to a dynamic; one with none; the same level again; an fp
        assert_eq!(points(&[(0, Level(p, false)), (100, Pin(1, Some(500), false)), (500, Level(f, false))]).0, [(0.0, p, 0), (100.0, p, 1), (500.0, f, 0)]);
        assert_eq!(points(&[(0, Level(p, false)), (0, Pin(1, Some(500), false))]).0, [(0.0, p, 1), (500.0, hairpin_goal(p, 1), 0)]);
        assert_eq!(points(&[(0, Level(p, false)), (400, Level(p, false))]), (vec![(0.0, p, 0), (400.0, p, 0)], vec![400.0]));
        assert_eq!(points(&[(0, Level(127, true))]).0, [(0.0, 127, 0), (10.0, 127, 1), (480.0, p, 0)]);
        // louder, then p at once: one level on, just before it; "cresc." alone goes to the next dynamic
        assert_eq!(points(&[(0, Level(p, false)), (0, Pin(1, Some(960), false)), (960, Level(p, false))]).0, [(0.0, p, 1), (700.0, hairpin_goal(p, 1), 0), (960.0, p, 0)]);
        assert_eq!(points(&[(0, Level(p, false)), (100, Pin(1, None, true)), (3000, Level(f, false))]).0, [(0.0, p, 0), (100.0, p, 1), (3000.0, f, 0)]);
        // one after another: the first one's goal is where the second starts
        let on = hairpin_goal(p, 1);
        assert_eq!(points(&[(0, Level(p, false)), (0, Pin(1, Some(500), false)), (500, Pin(-1, Some(900), false))]).0, [(0.0, p, 1), (500.0, on, 1), (900.0, hairpin_goal(on, -1), 0)]);
    }

    #[test]
    fn the_levels_are_the_scores() {
        for (name, v) in DYNAMICS { assert_eq!(crate::codes::dynamic_value(name), Some(v as i64), "{name}") }
    }
}
