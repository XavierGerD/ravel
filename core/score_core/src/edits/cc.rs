//! The CC lanes' edits (edit.lua's second group): the lanes' building
//! blocks (a value set over a range, a point set, the repeated markings, a note lane set for some
//! notes only, the staccato texts' spans), what a new note's lanes start with (plain_note), and the
//! edits made of them: articulations on the selected notes (E.articulate), a state from them on
//! (E.apply_state), an articulation written as text (lane_text), the staccato
//! lengths played again (E.apply_lengths) and a custom marking (E.add_custom_mark).
//!
//! The CC calls go through the `Env` as edit.lua's `reaper` table makes them (the notation lanes'
//! view when they're on, else the take's MIDI), in the Lua's order: a lane read again after each
//! change, as the Lua reads it, so its indexes are the host's own.

use super::*;

pub(super) const CC_LENGTH: i32 = 15;
pub(super) const CC_LEGATO: i32 = 19;
pub(super) const CC_TREMOLO: i32 = 102;
pub(super) const CC_RING: i32 = 103;
/// the CC states that belong to the notes they're set for (edit.lua's NOTE_LANES): articulations
/// and tremolo, unlike techniques, mutes and vibrato, which carry on
const NOTE_LANES: [i32; 4] = [CC_LENGTH, 24, 25, CC_TREMOLO];

/// edit.lua's ch(cc): whether a controller's events for the edit's voice (chan2: voice 2's) are on
/// voice 2's channel (a slur's never are)
pub(super) fn voice(cc: i32, chan2: bool) -> bool { cc != CC_LEGATO && chan2 }

/// edit.lua's lane(take, cc): the controller's events for the edit's voice, (index, ppq, value) in
/// time order
pub(super) fn lane_cc(h: &dyn Host, env: &mut dyn Env, clip: Clip, cc: i32, chan2: bool) -> Vec<(usize, f64, i32)> {
    lane(h, env, clip, cc, voice(cc, chan2))
}

fn insert(env: &mut dyn Env, clip: Clip, ppq: f64, cc: i32, value: i32, chan2: bool) {
    env.cc_insert(clip, ppq, voice(cc, chan2) as i32, cc, value)
}

/// events taken out, the last first (the Lua's sorted indexes)
fn delete_all(env: &mut dyn Env, clip: Clip, mut idx: Vec<usize>) {
    idx.sort_unstable_by(|a, b| b.cmp(a));
    for i in idx { env.cc_delete(clip, i) }
}

/// E.set_cc_range: the controller `value` from s, its points in [s, e] replaced; with `ranged`
/// the value before comes back at e
#[allow(clippy::too_many_arguments)]
pub(super) fn set_cc_range(h: &dyn Host, env: &mut dyn Env, clip: Clip, cc: i32, s: f64, e: f64, value: i32, ranged: bool, chan2: bool) {
    let events = lane_cc(h, env, clip, cc, chan2);
    let after = lane_value(&events, e);
    delete_all(env, clip, events.iter().filter(|ev| ev.1 >= s && ev.1 <= e).map(|ev| ev.0).collect());
    insert(env, clip, s, cc, value, chan2);
    if ranged && after != value { insert(env, clip, e, cc, after, chan2) }
    env.sort(clip);
}

/// set_point: a point at ppq (in place of one there), given a shape when it isn't square
#[allow(clippy::too_many_arguments)]
pub(super) fn set_point(h: &dyn Host, env: &mut dyn Env, clip: Clip, cc: i32, ppq: f64, value: i32, shape: i32, chan2: bool) {
    if let Some(ev) = lane_cc(h, env, clip, cc, chan2).into_iter().find(|ev| (ev.1 - ppq).abs() < 0.5) { env.cc_delete(clip, ev.0) }
    insert(env, clip, ppq, cc, value, chan2);
    env.sort(clip);
    if shape != 0 {
        if let Some(ev) = lane_cc(h, env, clip, cc, chan2).into_iter().find(|ev| (ev.1 - ppq).abs() < 0.5) { env.cc_set_shape(clip, ev.0, shape) }
        env.sort(clip);
    }
}

// ---- the repeated markings (P_EXT ScoreEditor.mark_repeats: a switch written again on purpose) ----

type Repeats = Vec<(Num, Option<Num>)>;
fn repeats_of(h: &dyn Host, clip: Clip) -> Repeats { mark_repeats(&get(h, clip, MARK_REPEAT_KEY)) }
const NO_PLACE: &str = "edits: a repeated marking without its place";

/// N.mark_repeats_string: sorted (by CC, then place: Lua's sort), "%d:%.3f" each; fails where the
/// Lua's does (a place it couldn't read, a CC with no integer representation)
fn repeats_text(r: &mut Repeats) -> Result<String, String> {
    for &(c, p) in r.iter() {
        if p.is_none() { return Err(NO_PLACE.into()) }
        if let Num::F(x) = c {
            if !(x.fract() == 0.0 && (-9.223_372_036_854_776e18..9.223_372_036_854_776e18).contains(&x)) {
                return Err("edits: a repeated marking's CC with no integer representation".into())
            }
        }
    }
    use crate::project::{num_eq, num_lt};
    let none = Num::I(0);
    lua_sort(r, |a, b| if !num_eq(a.0, b.0) { num_lt(a.0, b.0) } else { num_lt(a.1.unwrap_or(none), b.1.unwrap_or(none)) });
    Ok(r.iter().map(|&(c, p)| {
        let c = match c { Num::I(i) => i, Num::F(x) => x as i64 };
        format!("{c}:{}", crate::codes::c_fixed3(p.unwrap_or(none).f()))
    }).collect::<Vec<_>>().join(" "))
}
fn repeats_save(h: &dyn Host, clip: Clip, r: &mut Repeats) -> Result<(), String> {
    let text = repeats_text(r)?;
    h.clip_set(clip, MARK_REPEAT_KEY, &text);
    Ok(())
}

/// set_mark_repeat: whether the switch of cc at ppq is a repeated one
pub(super) fn set_mark_repeat(h: &dyn Host, clip: Clip, cc: i32, ppq: f64, enabled: bool) -> Result<(), String> {
    let mut r = repeats_of(h, clip);
    let mut found = false;
    let mut i = r.len();
    while i > 0 {
        i -= 1;
        let (c, p) = r[i];
        if !crate::project::num_eq(c, Num::I(cc as i64)) { continue }
        let p = p.ok_or(NO_PLACE)?;
        if (p.f() - ppq).abs() < 0.5 {
            found = true;
            if !enabled { r.remove(i); }
        }
    }
    if enabled && !found { r.push((Num::I(cc as i64), Some(Num::F(ppq)))) }
    if enabled != found { repeats_save(h, clip, &mut r)? }
    Ok(())
}

/// is_mark_repeat
pub(super) fn is_mark_repeat(h: &dyn Host, clip: Clip, cc: i32, ppq: f64) -> Result<bool, String> {
    mark_repeat_at(&repeats_of(h, clip), cc as i64, ppq)
}

/// clear_mark_repeats: cc's repeats from lo to hi go
pub(super) fn clear_mark_repeats(h: &dyn Host, clip: Clip, cc: i32, lo: f64, hi: f64) -> Result<(), String> {
    let r = repeats_of(h, clip);
    let mut kept = Vec::with_capacity(r.len());
    for &(c, p) in &r {
        if !crate::project::num_eq(c, Num::I(cc as i64)) { kept.push((c, p)); continue }
        let x = p.ok_or(NO_PLACE)?.f();
        if x < lo - 0.5 || x > hi + 0.5 { kept.push((c, p)) }
    }
    if kept.len() != r.len() { repeats_save(h, clip, &mut kept)? }
    Ok(())
}

// ---- a pasted span's lanes ----

/// A copy's lanes pasted over QN q1 to q2 of a take (the dynamics' lane to the track's own dynamics
/// CC, dyn_cc). Each lane's points
/// in the span go (from a tick and a half before q1 to as much before q2, its repeated markings
/// too), then the copy's: its start at the span's first tick (no point before the item's start)
/// unless the lane had that value there or the copy's first point is there, its points, and at the
/// span's end the value the destination had there back (a switch lane, not dynamics: 0 where it had
/// none). A pasted passage plays and reads like the copied one; after it, the destination's own.
#[allow(clippy::too_many_arguments)]
pub(super) fn paste_lanes(h: &dyn Host, env: &mut dyn Env, clip: Clip, q1: f64, q2: f64, lanes: &[super::CopiedLane], dyn_cc: Option<i64>)
                          -> Result<(), String> {
    let floor = before(h, clip, ppq_of(h, clip, q1)?)?;
    let at = |q: f64| -> Result<f64, String> { Ok(floor.max((ppq_of(h, clip, q)? + 0.5).floor())) };
    let (lo, hi) = (ppq_of(h, clip, q1)? - 1.5, ppq_of(h, clip, q2)? - 1.5);
    let number = |l: &super::CopiedLane| dyn_cc.filter(|_| l.dynamics).unwrap_or(l.cc) as i32;
    // (the repeated markings are both voices': all of them out before any comes in)
    for l in lanes { clear_mark_repeats(h, clip, number(l), lo, hi)? }
    for l in lanes {
        let (dynamics, start, pts, chan2) = (l.dynamics, l.start, &l.pts, l.chan2);
        let cc = number(l);
        let (mut after, mut has_end, mut prior, mut del) = (None, false, None, Vec::new());
        for ev in lane_cc(h, env, clip, cc, chan2) {
            if ev.1 < lo { prior = Some(ev.2) }
            if ev.1 < hi { after = Some(ev.2) }
            if (ev.1 - (hi + 0.5)).abs() < 0.5 { has_end = true }
            if ev.1 >= lo && ev.1 < hi { del.push(ev.0) }
        }
        delete_all(env, clip, del);
        env.sort(clip);
        let first = match pts.first() { Some(p) => Some(at(q1 + p.0)?), None => None };
        if prior.is_none() && !dynamics { prior = Some(0) }        // (a switch lane starts at 0)
        if let Some(v) = start {
            if Some(v) != prior && !first.is_some_and(|f| f <= floor + 0.5) { set_point(h, env, clip, cc, floor, v, 0, chan2) }
        }
        for &(dq, value, shape, repeated) in pts {
            let ppq = at(q1 + dq)?;
            set_point(h, env, clip, cc, ppq, value, shape, chan2);
            if repeated { set_mark_repeat(h, clip, cc, ppq, true)? }
        }
        let last = match pts.last() { Some(p) => Some(p.1), None => start };
        if after.is_none() && !dynamics { after = Some(0) }        // (nor does it end otherwise)
        if let Some(a) = after {
            if !has_end && last != Some(a) { set_point(h, env, clip, cc, (hi + 0.5).floor(), a, 0, chan2) }
        }
    }
    Ok(())
}

// ---- the selection and the notes around it ----

/// spans()'s group: a take's selected notes, its first start and last end (ppq)
pub(super) struct Group { pub t: usize, pub s: f64, pub e: f64, pub notes: Vec<Sel> }
/// spans(): the selection by take (in the order its notes come), as E.selected reads it before the
/// edit (nothing staged)
pub(super) fn spans(h: &dyn Host, env: &mut dyn Env, takes: &[Clip]) -> Vec<Group> {
    let mut out: Vec<Group> = Vec::new();
    for n in selected(h, env, takes) {
        match out.iter_mut().find(|g| g.t == n.t) {
            Some(g) => { g.s = g.s.min(n.s); g.e = g.e.max(n.e); g.notes.push(n) }
            None => out.push(Group { t: n.t, s: n.s, e: n.e, notes: vec![n] }),
        }
    }
    out
}
/// E.selected inside the edit: each take staged as its notes are read
pub(super) fn selected_staged(h: &dyn Host, env: &mut dyn Env, takes: &[Clip]) -> Vec<Sel> {
    for &c in takes { env.stage(c); }
    selected(h, env, takes)
}

/// where a take's item starts (ppq)
fn item_start(h: &dyn Host, clip: Clip) -> Result<f64, String> {
    ppq_of(h, clip, h.clip_span(clip).ok_or("edits: no item")?.0)
}
/// before(): a switch a tick before its note, not before the item
pub(super) fn before(h: &dyn Host, clip: Clip, ppq: f64) -> Result<f64, String> {
    let start = item_start(h, clip)?;
    Ok(if start >= ppq - 1.0 { start } else { ppq - 1.0 })
}

/// the stage's notes (index order): (sel, muted, s, e, chan, pitch)
fn notes_of(env: &mut dyn Env, clip: Clip) -> Vec<(bool, bool, f64, f64, i64, i64)> {
    env.stage(clip).notes.iter().map(|n| (n.sel, n.muted, n.s, n.e, n.chan as i64, n.pitch as i64)).collect()
}

/// note_after(): whether a note of the take, of the edit's voice, starts after ppq
fn note_after(h: &dyn Host, env: &mut dyn Env, clip: Clip, ppq: f64, chan2: bool) -> bool {
    let notes = notes_of(env, clip);
    let v2 = voice2_of(h, clip);
    notes.iter().any(|&(_, _, s, _, c, p)| s > ppq + 0.5 && v2(s, c, p) == chan2)
}

/// set_note_lane: a note lane's state for the notes from s to stop, back after them to what the
/// notes after them have (0 with none after them in the take)
#[allow(clippy::too_many_arguments)]
pub(super) fn set_note_lane(h: &dyn Host, env: &mut dyn Env, clip: Clip, cc: i32, s: f64, stop: f64, value: i32, chan2: bool) {
    let events = lane_cc(h, env, clip, cc, chan2);
    let later = note_after(h, env, clip, stop, chan2);
    let after = if later { lane_value(&events, stop) } else { 0 };
    let (mut prev, mut idx) = (0, Vec::new());
    for ev in &events {
        if ev.1 < s - 0.5 { prev = ev.2 } else if ev.1 <= stop + 0.5 || !later { idx.push(ev.0) }
    }
    delete_all(env, clip, idx);
    if value != prev { insert(env, clip, s, cc, value, chan2) }
    if after != value { insert(env, clip, stop, cc, after, chan2) }
    env.sort(clip);
}

/// LN.length_factor(take, v): the share of its written length a note plays with the staccato lane
/// at v (the instrument's Shorten rule with the notation lanes on; else half, a quarter)
pub(super) fn factor(env: &mut dyn Env, clip: Clip, v: i64) -> Option<f64> {
    if env.lanes_on(clip) {
        if let Some(f) = env.shorten(clip) { return f.iter().find(|(k, _)| *k == v).map(|(_, f)| *f) }
    }
    match v { 3 => Some(0.5), 4 => Some(0.25), _ => None }
}

// ---- articulations written as text (input::text_lanes: a custom marking with such an effect) ----

/// the lanes such texts set: staccato, tenuto, accent
pub(super) const TEXT_LANES: [i32; 3] = [CC_LENGTH, 24, 25];
/// the lanes a marking's effect sets as text, (CC, value); none: not an articulation's text
pub(super) fn text_sets(effect: Option<&[u8]>) -> &'static [(i64, i64)] {
    effect.and_then(|e| std::str::from_utf8(e).ok()).map_or(&[], crate::input::text_lanes)
}
fn sets_lane(effect: Option<&[u8]>, cc: i32) -> Option<i32> { text_sets(effect).iter().find(|l| l.0 == cc as i64).map(|l| l.1 as i32) }
/// the take's texts that set a lane, by where they are, (ppq, value)
pub(super) fn lane_texts(h: &dyn Host, clip: Clip, cc: i32) -> Vec<(f64, i32)> {
    let mut out: Vec<(f64, i32)> = take::custom_marks(&get(h, clip, MARKS_KEY)).into_iter()
        .filter_map(|m| sets_lane(m.effect.as_deref(), cc).map(|v| (m.ppq.f(), v))).collect();
    lua_sort(&mut out, |a, b| a.0 < b.0);
    out
}
/// the value a lane's texts give a note at ppq (0: none), and where the next text is. (Two on one note,
/// an "ordinary" and an accent from there on: the one that sets something)
pub(super) fn text_value(texts: &[(f64, i32)], ppq: f64) -> (i32, Option<f64>) {
    let (mut v, mut at) = (0, f64::NEG_INFINITY);
    for &(p, x) in texts {
        if p > ppq + 0.5 { return (v, Some(p)) }
        if x != 0 || p > at + 0.5 { v = x }
        at = p;
    }
    (v, None)
}

/// a voice_chords() chord: where it's struck, its notes (as selected notes of its take)
struct Chord { s: f64, notes: Vec<Sel> }
/// voice_chords(): the chords of the edit's voice struck in [lo, hi), grace notes left out
fn voice_chords(h: &dyn Host, env: &mut dyn Env, clip: Clip, t: usize, lo: f64, hi: f64, chan2: bool) -> Vec<Chord> {
    let v2 = voice2_of(h, clip);
    let graces = take::graces(&get(h, clip, GRACE_KEY));
    let mut notes = Vec::new();
    for (i, &(_, muted, s, e, c, p)) in notes_of(env, clip).iter().enumerate() {
        if !muted && s >= lo - 0.5 && s < hi - 0.5 && at_key(&graces, round(s)).is_none() && v2(s, c, p) == chan2 {
            notes.push(Sel { t, index: i, s, e, pitch: p, chan: c, vel: 0, qs: 0.0, qe: 0.0 });
        }
    }
    lua_sort(&mut notes, |a, b| a.s < b.s);
    let win = spell_tolerance(h, clip);
    let mut out: Vec<Chord> = Vec::new();
    for n in notes {
        match out.last_mut() {
            Some(last) if n.s - last.s <= win => last.notes.push(n),
            _ => out.push(Chord { s: n.s, notes: vec![n] }),
        }
    }
    out
}

/// The chords from `at` up to the next text of the lane (`stop`; None: the take's end) go from the
/// state a text gave them (`old`) to another (`new`); those with a sign (a dot, an accent) of their own
/// keep it (marked as written while a text is in force). On the staccato lane their played lengths follow.
#[allow(clippy::too_many_arguments)]
fn relane(h: &dyn Host, env: &mut dyn Env, clip: Clip, t: usize, cc: i32, at: f64, stop: Option<f64>, old: i32, new: i32, map: &mut WMap,
            chan2: bool) -> Result<(), String> {
    let lo = before(h, clip, at)?;
    let hi = match stop { Some(x) => before(h, clip, x)?, None => f64::INFINITY };
    let events = lane_cc(h, env, clip, cc, chan2);
    let repeats = repeats_of(h, clip);
    struct Plan { notes: Vec<Sel>, p: f64, cur: i32, v: i32, written: bool }
    let mut plan = Vec::new();
    for c in voice_chords(h, env, clip, t, at, stop.unwrap_or(f64::INFINITY), chan2) {
        let p = before(h, clip, c.s)?;
        let cur = lane_value(&events, c.s + 0.5);
        let own = cur != old || mark_repeat_at(&repeats, cc as i64, p)?;
        plan.push(Plan { notes: c.notes, p, cur, v: if own { cur } else { new }, written: own && cur != 0 && new != 0 });
    }
    for pl in &plan {                                   // (the notes first: their indexes as they are)
        if cc == CC_LENGTH && pl.v != pl.cur {
            for n in &pl.notes {
                let f = factor(env, clip, pl.v as i64);
                let w = written_of(map, n);
                set_played(env, map, clip, n, w, f);
            }
        }
    }
    let after = stop.map(|x| lane_value(&events, x + 0.5));
    delete_all(env, clip, events.iter().filter(|ev| ev.1 >= lo - 0.5 && ev.1 < hi - 0.5).map(|ev| ev.0).collect());
    clear_mark_repeats(h, clip, cc, lo, hi - 1.0)?;
    let mut prev = lane_value(&lane_cc(h, env, clip, cc, chan2), lo - 1.0);
    for pl in &plan {
        if pl.v != prev || pl.written { insert(env, clip, pl.p, cc, pl.v, chan2) }
        prev = pl.v;
    }
    env.sort(clip);
    if let Some(a) = after {
        if a != prev { set_point(h, env, clip, cc, hi, a, 0, chan2) }
    }
    for pl in &plan {
        if pl.written { set_mark_repeat(h, clip, cc, pl.p, true)? }
    }
    Ok(())
}

/// the take's custom markings written (texts), each lane they set differently at `at` from before on its
/// notes from there
#[allow(clippy::too_many_arguments)]
pub(super) fn texts_changed(h: &dyn Host, env: &mut dyn Env, clip: Clip, t: usize, at: f64, texts: &[u8], map: &mut WMap, chan2: bool) -> Result<(), String> {
    let old = TEXT_LANES.map(|cc| text_value(&lane_texts(h, clip, cc), at).0);
    h.clip_set(clip, MARKS_KEY, &String::from_utf8_lossy(texts));
    for (cc, old) in TEXT_LANES.into_iter().zip(old) {
        let (new, stop) = text_value(&lane_texts(h, clip, cc), at);
        if new != old { relane(h, env, clip, t, cc, at, stop, old, new, map, chan2)? }
    }
    Ok(())
}

/// an articulation's text (effect, text) on the note of the take struck at `at` (pitch: the one it's
/// attached to), in place of one there that sets nothing else
#[allow(clippy::too_many_arguments)]
pub(super) fn place_lane_text(h: &dyn Host, env: &mut dyn Env, clip: Clip, t: usize, at: i64, pitch: i64, effect: &[u8], text: &[u8], map: &mut WMap,
                     chan2: bool) -> Result<(), String> {
    let sets = text_sets(Some(effect));
    let replaced = |e: Option<&[u8]>| { let l = text_sets(e); !l.is_empty() && l.iter().all(|x| sets.iter().any(|y| y.0 == x.0)) };
    let mut kept: Vec<take::Mark> = take::custom_marks(&get(h, clip, MARKS_KEY)).into_iter()
        .filter(|m| !(replaced(m.effect.as_deref()) && (m.ppq.f() - at as f64).abs() < 0.5)).collect();
    kept.push(take::Mark { ppq: Num::I(at), pitch: Num::I(pitch), effect: Some(effect.to_vec()), text: text.to_vec(), class: None });
    let t2 = take::custom_marks_text(&kept)?;
    texts_changed(h, env, clip, t, at as f64, &t2, map, chan2)
}

/// mark_written(): notes given an articulation by hand: where a text of its lane is in force, each
/// chord's switch its own, marked as written there (its sign drawn); elsewhere no mark
fn mark_written(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], notes: &[Sel], cc: i32, value: i32, chan2: bool) -> Result<(), String> {
    let mut texts: HashMap<usize, Vec<(f64, i32)>> = HashMap::new();
    let mut done: HashSet<(usize, i64)> = HashSet::new();
    for n in notes {
        let clip = takes[n.t];
        let p = before(h, clip, n.s)?;
        if !done.insert((n.t, round(p))) { continue }
        let tx = texts.entry(n.t).or_insert_with(|| lane_texts(h, clip, cc));
        let inside = value != 0 && text_value(tx, n.s).0 != 0;
        if inside { set_point(h, env, clip, cc, p, value, 0, chan2) }
        set_mark_repeat(h, clip, cc, p, inside)?;
    }
    Ok(())
}

/// chord_span(): the notes struck at ppq (within win): where the first starts, and where they
/// stop holding a note lane's state (the longest as written, at the latest before the next note).
/// Its notes' written lengths are looked up without their voice, as the Lua's table leaves it out.
pub(super) fn chord_span(h: &dyn Host, env: &mut dyn Env, clip: Clip, ppq: f64, map: &WMap, win: f64) -> Result<(f64, f64), String> {
    let (mut s1, mut e1, mut nxt): (Option<f64>, f64, Option<f64>) = (None, ppq + 1.0, None);
    for (i, &(_, _, s, e, _, pitch)) in notes_of(env, clip).iter().enumerate() {
        if (s - ppq).abs() <= win {
            s1 = Some(match s1 { Some(x) if x <= s => x, _ => s });
            let n = Sel { t: 0, index: i, s, e, pitch, chan: 0, vel: 0, qs: 0.0, qe: 0.0 };
            let x = s + written_of(map, &n);
            if x > e1 { e1 = x }
        } else if s > ppq + win && nxt.is_none_or(|x| s < x) {
            nxt = Some(s);
        }
    }
    let s1 = s1.unwrap_or(ppq);
    let mut stop = e1 - 1.0;
    if let Some(x) = nxt { let b = before(h, clip, x)?; if b < stop { stop = b } }
    Ok((s1, if s1 >= stop { s1 } else { stop }))
}

// ---- the edits ----

/// plain_note(): a note just written at s gets none of the articulations or tremolo of the notes
/// before it, unless it joins a chord there (more notes of its voice than the `new` ones); under an articulation's text it plays as that says
pub fn plain_note(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], s: f64, new: usize, chan2: bool) -> Result<Out, String> {
    let clip = takes[0];
    let at = notes_of(env, clip).iter().filter(|n| (n.2 - s).abs() <= 2.0 && layer::second(n.4) == chan2).count();
    if at > new { return Ok(Out::default()) }               // (the new note is one of a chord)
    let (_, stop) = { let m = written_map(h, env, clip); chord_span(h, env, clip, s, &m, 2.0)? };
    let text = text_value(&lane_texts(h, clip, CC_LENGTH), s).0;
    for cc in NOTE_LANES {
        let v = if TEXT_LANES.contains(&cc) { text_value(&lane_texts(h, clip, cc), s).0 } else { 0 };
        if lane_value(&lane_cc(h, env, clip, cc, chan2), s + 2.0) != v {
            let b = before(h, clip, s)?;
            set_note_lane(h, env, clip, cc, b, stop, v, chan2);
        }
    }
    for cc in TEXT_LANES { set_mark_repeat(h, clip, cc, before(h, clip, s)?, false)? }
    if text != 0 {
        let mut m = written_map(h, env, clip);
        let f = factor(env, clip, text as i64);
        for (i, &(_, _, ns, ne, c, p)) in notes_of(env, clip).iter().enumerate() {
            if (ns - s).abs() <= 2.0 && layer::second(c) == chan2 {
                let n = Sel { t: 0, index: i, s: ns, e: ne, pitch: p, chan: c, vel: 0, qs: 0.0, qe: 0.0 };
                set_played(env, &mut m, clip, &n, ne - ns, f);
            }
        }
        env.sort(clip);
        written_save(h, env, clip, &m)?;
    }
    Ok(Out::default())
}

/// a run of selected notes (runs()): its take, where it starts, where its setting must end
struct Run { t: usize, s: f64, stop: f64 }
/// runs(): the selection's notes of a voice (chan2: voice 2's) in runs of consecutive notes of each
/// take (a run ends where a note that isn't selected starts)
fn runs(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], chan2: bool) -> Result<Vec<Run>, String> {
    let mut out = Vec::new();
    for mut g in spans(h, env, takes) {
        let clip = takes[g.t];
        let v2 = voice2_of(h, clip);
        g.notes.retain(|n| v2(n.s, n.chan, n.pitch) == chan2);
        let mut others: Vec<f64> = notes_of(env, clip).iter().filter(|n| !n.0 && !n.1).map(|n| n.2).collect();
        others.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let next_other = |after: f64| others.iter().copied().find(|&o| o > after);
        let map = written_map(h, env, clip);
        // (s, e, last)
        let mut cur: Option<(f64, f64, f64)> = None;
        let close = |cur: (f64, f64, f64), out: &mut Vec<Run>| -> Result<(), String> {
            let mut stop = cur.1 - 1.0;
            if let Some(nx) = next_other(cur.2) { let b = before(h, clip, nx)?; if b < stop { stop = b } }
            out.push(Run { t: g.t, s: cur.0, stop: if cur.0 >= stop { cur.0 } else { stop } });
            Ok(())
        };
        for n in &g.notes {
            if let Some(c) = cur {
                if let Some(nx) = next_other(c.2) {
                    if nx < n.s { close(c, &mut out)?; cur = None }
                }
            }
            let e = n.s + written_of(&map, n);
            cur = Some(match cur { None => (n.s, e, n.s), Some(c) => (c.0, if c.1 >= e { c.1 } else { e }, n.s) });
        }
        if let Some(c) = cur { close(c, &mut out)? }
    }
    Ok(out)
}

/// the selected notes of a voice (chan2: voice 2's)
fn of_voice(h: &dyn Host, takes: &[Clip], notes: &[Sel], chan2: bool) -> Vec<Sel> {
    let v2: Vec<_> = takes.iter().map(|&c| voice2_of(h, c)).collect();
    notes.iter().filter(|n| v2[n.t](n.s, n.chan, n.pitch) == chan2).cloned().collect()
}

/// E.articulate: articulations on the selected notes only, each run of them given the CC states in
/// its own voice's lanes (both voices' notes selected: each voice's), the lane back to what it was
/// after the run; a staccato state shortens them as it says
pub fn articulate(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], states: &[(i32, i32)]) -> Result<Out, String> {
    let len_state = states.iter().rev().find(|cv| cv.0 == CC_LENGTH).map(|cv| cv.1);
    for chan2 in [false, true] {
        for r in &runs(h, env, takes, chan2)? {
            let clip = takes[r.t];
            for &(cc, v) in states {
                let b = before(h, clip, r.s)?;
                set_note_lane(h, env, clip, cc, b, r.stop, v, chan2);
            }
        }
    }
    if let Some(len) = len_state {
        let mut maps = WMaps::default();
        let notes = selected_staged(h, env, takes);
        for n in &notes {
            let clip = takes[n.t];
            let f = factor(env, clip, len as i64);
            let m = maps.get(h, env, clip);
            let w = written_of(m, n);
            set_played(env, m, clip, n, w, f);
        }
        sort_takes(env, takes, &notes);
        maps.save(h, env)?;
        for chan2 in [false, true] { mark_written(h, env, takes, &of_voice(h, takes, &notes, chan2), CC_LENGTH, len, chan2)? }
    }
    for &(cc, v) in states.iter().filter(|s| s.0 != CC_LENGTH && TEXT_LANES.contains(&s.0)) {
        let notes = selected(h, env, takes);
        for chan2 in [false, true] { mark_written(h, env, takes, &of_voice(h, takes, &notes, chan2), cc, v, chan2)? }
    }
    Ok(Out::default())
}

/// E.apply_state: a CC state from the selected notes on; a switch to the value already in force is a
/// repeated one
pub fn apply_state(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], cc: i32, value: i32, chan2: bool) -> Result<Out, String> {
    for g in spans(h, env, takes) {
        let clip = takes[g.t];
        let start = before(h, clip, g.s)?;
        let mut active = None;
        for ev in lane_cc(h, env, clip, cc, chan2) {
            if ev.1 <= start + 0.5 { active = Some(ev) } else { break }
        }
        // (the Lua's lane has no shapes: its "square" check always holds)
        let repeated = active.is_some_and(|a| a.2 == value);
        let e = if g.s >= g.e - 1.0 { g.s } else { g.e - 1.0 };
        set_cc_range(h, env, clip, cc, start, e, value, false, chan2);
        set_mark_repeat(h, clip, cc, start, repeated)?;
    }
    Ok(Out::default())
}

/// E.length_text: an articulation written as text on the first selected note of each take (the top
/// note of its first chord), its notes from there on playing as it says
pub fn lane_text(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], text: &[u8], effect: &[u8], chan2: bool) -> Result<Out, String> {
    if text_sets(Some(effect)).is_empty() { return Ok(Out::default()) }
    for g in spans(h, env, takes) {
        let clip = takes[g.t];
        let mut first: Option<&Sel> = None;
        for n in &g.notes {
            let better = match first { None => true, Some(f) => n.s < f.s - 0.5 || ((n.s - f.s).abs() < 0.5 && n.pitch > f.pitch) };
            if better { first = Some(n) }
        }
        let Some(first) = first else { continue };
        let mut map = written_map(h, env, clip);
        place_lane_text(h, env, clip, g.t, round(first.s), first.pitch, effect, text, &mut map, chan2)?;
        written_save(h, env, clip, &map)?;
    }
    Ok(Out::default())
}

/// apply_lengths(): every note plays the length its staccato state asks for (as the instrument's
/// profile says), in its own voice's lane; a note no longer staccato its whole value
pub fn apply_lengths(h: &dyn Host, env: &mut dyn Env, takes: &[Clip]) -> Result<Out, String> {
    for &clip in takes {
        let mut map = written_map(h, env, clip);
        let events = [false, true].map(|v2| lane_cc(h, env, clip, CC_LENGTH, v2));
        for (i, &(_, muted, s, e, chan, pitch)) in notes_of(env, clip).iter().enumerate() {
            let n = Sel { t: 0, index: i, s, e, pitch, chan, vel: 0, qs: 0.0, qe: 0.0 };
            let written = written_of(&map, &n);
            let f = factor(env, clip, lane_value(&events[layer::second(chan) as usize], s + 2.0) as i64);
            let played = (written * f.unwrap_or(1.0) + 0.5).floor().max(1.0);
            let was_short = map.map.get(&note_key(s, pitch, chan)).is_some_and(|&(_, p)| ((e - s) - p).abs() < 1.0);
            if !muted && ((e - s) - played).abs() >= 1.0 && (f.is_some() || was_short) {
                set_played(env, &mut map, clip, &n, written, f);
            }
        }
        env.sort(clip);
        written_save(h, env, clip, &map)?;
    }
    Ok(Out::default())
}

/// E.add_custom_mark: a custom marking on each selected chord, in place of one of its kind there
pub fn custom_mark(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], text: &[u8], effect: Option<&[u8]>, class: Option<&[u8]>) -> Result<Out, String> {
    for g in spans(h, env, takes) {
        let clip = takes[g.t];
        let mut marks = take::custom_marks(&get(h, clip, MARKS_KEY));
        let mut seen = HashSet::new();
        for note in &g.notes {
            let ppq = round(note.s);
            if !seen.insert(ppq) { continue }
            let mark = take::Mark { ppq: Num::I(ppq), pitch: Num::I(note.pitch), effect: effect.map(<[u8]>::to_vec), text: text.to_vec(),
                                    class: class.map(<[u8]>::to_vec) };
            let i = marks.iter().position(|c| (c.ppq.f() - ppq as f64).abs() < 0.5 && crate::project::num_eq(c.pitch, mark.pitch)
                && c.class.as_deref().unwrap_or_default() == class.unwrap_or_default()
                && (effect != Some(b"sfz".as_slice()) || c.effect.as_deref() == Some(b"sfz".as_slice())));
            match i { Some(i) => marks[i] = mark, None => marks.push(mark) }
        }
        let t = take::custom_marks_text(&marks)?;
        h.clip_set(clip, MARKS_KEY, &String::from_utf8_lossy(&t));
    }
    Ok(Out::default())
}

/// a tempo in words (Allegro) on one note of a take, at ppq: the tempo text there before it replaced
pub fn tempo_text(h: &dyn Host, clip: Clip, ppq: f64, pitch: i64, text: &[u8]) -> Result<Out, String> {
    let ppq = round(ppq);
    let mut marks = take::custom_marks(&get(h, clip, MARKS_KEY));
    marks.retain(|c| (c.ppq.f() - ppq as f64).abs() >= 0.5 || c.class.as_deref() != Some(b"tempo".as_slice()));
    marks.push(take::Mark { ppq: Num::I(ppq), pitch: Num::I(pitch), effect: None, text: text.to_vec(), class: Some(b"tempo".to_vec()) });
    let t = take::custom_marks_text(&marks)?;
    h.clip_set(clip, MARKS_KEY, &String::from_utf8_lossy(&t));
    Ok(Out::default())
}
