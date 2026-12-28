//! A MusicXML file's score made into tracks (docs/ROADMAP.md 77; musicxml_in.rs reads it): one for each
//! instrument, a keyboard's hands as a folder of tracks where middle C doesn't part them, the brackets as
//! folders; one item on each, holding its notes and what the score keeps with them. The tempo map, the dynamics
//! and what a track itself keeps are the act's (../import_acts.rs).

use std::collections::HashMap;

use score_host::{Clip, Host, Track};

use super::cc::{self, before, CC_LEGATO, CC_LENGTH, CC_TREMOLO};
use super::dynamics::CC_PEDAL;
use super::*;
use crate::mark_acts::neighbours;
use crate::musicxml_in::{Bar, Note, Part, Score};
use crate::codes;
use crate::take::Mark;

/// middle C: what parts a keyboard's hands on one track
const MIDDLE: i64 = 60;

/// a track made: its item's take, the part it's of and which of its staves it holds, its keyboard's other
/// hands' tracks
pub struct Made { pub track: Track, pub clip: Clip, pub part: usize, pub staves: Vec<usize>, pub others: Vec<Track>, /// a folder's: a hand
    pub hand: bool }
/// how a part's staves go on tracks: each track's
fn share(p: &Part) -> Vec<Vec<usize>> {
    if p.staves == 1 { return vec![vec![0]] }
    let grand = theory::instrument(&p.name, &[]).grand && p.staves == 2;
    let parted = p.notes.iter().all(|n| (n.pitch >= MIDDLE) == (n.staff == 0)) && p.chords.iter().all(|c| c.cross == 0);
    if grand && parted { vec![vec![0, 1]] } else { (0..p.staves).map(|s| vec![s]).collect() }
}

/// a track to make: its name, how much deeper the next one is, what it holds (none: a folder)
struct Plan { name: String, depth: i64, holds: Option<(usize, Vec<usize>, bool)> }

/// the tracks a score's parts need, in order
fn plan(parts: &[Part]) -> Vec<Plan> {
    let mut out: Vec<Plan> = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        let group = |k: Option<&Part>| k.and_then(|p| p.group.as_ref()).map(|g| g.0);
        let own = group(Some(p));
        if own.is_some() && (i == 0 || group(parts.get(i - 1)) != own) {
            let name = p.group.as_ref().map(|g| g.1.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| "Group".into());
            out.push(Plan { name, depth: 1, holds: None });
        }
        let tracks = share(p);
        if tracks.len() > 1 { out.push(Plan { name: p.name.clone(), depth: 1, holds: None }) }
        let n = tracks.len();
        for (k, staves) in tracks.into_iter().enumerate() {
            let name = match (n, k) { (1, _) => p.name.clone(), (2, 0) => "R.H.".into(), (2, _) => "L.H.".into(), _ => format!("Staff {}", k + 1) };
            out.push(Plan { name, depth: 0, holds: Some((i, staves, n > 1)) });
        }
        let last = out.last_mut().unwrap();
        if n > 1 { last.depth -= 1 }
        if own.is_some() && group(parts.get(i + 1)) != own { last.depth -= 1 }
    }
    out
}

fn qn(t: i64) -> f64 { t as f64 / theory::TPQ as f64 }
/// the key a bar at this tick is in
fn key_at(score: &Score, tick: i64) -> i64 {
    let bar = score.bars.partition_point(|b| b.start <= tick).saturating_sub(1);
    score.keys.iter().rev().find(|k| k.0 <= bar).map_or(0, |k| k.1)
}

/// two notes of a voice's pitch never sounding at once: the one before cut short, one starting with another left out
fn apart(mut notes: Vec<Note>) -> Vec<Note> {
    notes.sort_by_key(|n| (n.s, -n.e));
    let mut last: HashMap<(i64, i64), usize> = HashMap::new();
    let mut out: Vec<Note> = Vec::with_capacity(notes.len());
    for n in notes {
        if let Some(&i) = last.get(&(n.pitch, n.voice)) {
            if out[i].s == n.s { continue }
            out[i].e = out[i].e.min(n.s);
        }
        last.insert((n.pitch, n.voice), out.len());
        out.push(n);
    }
    out
}

/// The score's tracks after the project's, their items from its start, their notes and the markings kept with
/// notes. lanes: whether takes keep notation lanes
pub fn tracks(h: &dyn Host, env: &mut dyn Env, score: &Score, lanes: bool) -> Result<Vec<Made>, String> {
    let end = score.bars.last().map_or(0, |b: &Bar| b.start + b.len);
    let (t0, t1) = (h.qn_time(0.0).ok_or("edits: no time map")?, h.qn_time(qn(end)).ok_or("edits: no time map")?);
    let first = h.track_count().ok_or("edits: no tracks")?;
    let mut made: Vec<Made> = Vec::new();
    for (i, p) in plan(&score.parts).into_iter().enumerate() {
        let track = h.track_insert(first + i as i32).ok_or("edits: no track made")?;
        h.track_name_set(track, p.name.as_bytes());
        h.track_value_set(track, "I_FOLDERDEPTH", p.depth as f64);
        let Some((part, staves, hand)) = p.holds else { continue };
        let (item, clip) = h.midi_item_new(track, t0, t1).ok_or("edits: no item made")?;
        h.item_set(item, "B_LOOPSRC", 0.0);
        env.give(clip, lanes.then(tracks::lane_text));
        fill(h, env, clip, score, &score.parts[part], &staves)?;
        made.push(Made { track, clip, part, staves, others: Vec::new(), hand });
    }
    // (a keyboard's hands play through the first one's instrument, as split_hands has them)
    for i in 0..made.len() {
        made[i].others = made.iter().enumerate().filter(|(k, m)| *k != i && m.part == made[i].part).map(|(_, m)| m.track).collect();
        if i == 0 || made[i - 1].part != made[i].part { continue }
        let to = made.iter().find(|m| m.part == made[i].part).map(|m| m.track).unwrap();
        if !h.midi_send(made[i].track, to) { return Err("edits: no send made".into()) }
        h.track_value_set(made[i].track, "B_MAINSEND", 0.0);
    }
    h.update_tracks();
    Ok(made)
}

/// a level a dynamic is played at, whether it's held only a moment (fp); none: a stress, or nothing the editor has
pub fn dynamic(name: &str) -> Option<(i32, bool)> {
    let name = match name { "pppp" | "ppppp" | "pppppp" => "ppp", "ffff" | "fffff" | "ffffff" => "fff", n => n };
    if name == "fp" { return Some((codes::dynamic_value("f")? as i32, true)) }
    codes::dynamic_value(name).map(|v| (v as i32, false))
}
pub fn stress(name: &str) -> bool { matches!(name, "sf" | "sfz" | "sffz" | "fz" | "rf" | "rfz" | "sfp" | "sfpp") }

/// a take's notes and what's kept with them
fn fill(h: &dyn Host, env: &mut dyn Env, clip: Clip, score: &Score, p: &Part, staves: &[usize]) -> Result<(), String> {
    let here = |s: usize| staves.contains(&s);
    let ppq = |t: i64| ppq_of(h, clip, qn(t)).map(|x| round(x) as f64);
    let notes = apart(p.notes.iter().filter(|n| here(n.staff)).cloned().collect());
    if notes.is_empty() { return Ok(()) }
    let mut levels: Vec<(i64, i32)> = p.dynamics.iter().filter(|d| here(d.staff) || p.staves == 2).filter_map(|d| Some((d.tick, dynamic(&d.what)?.0))).collect();
    levels.sort_by_key(|l| l.0);
    let drums = p.clefs.first().is_some_and(|c| c.what == "percussion");
    let usual = codes::dynamic_value("mf").unwrap_or(80) as i32;
    let (mut spell, mut graces, mut cross) = (SpellMap::new(), Vec::new(), CrossMap::new());
    let (mut starts, mut ends) = (HashMap::new(), HashMap::new());
    for n in &notes {
        let (s, e) = (ppq(n.s)?, ppq(n.e)?.max(ppq(n.s)? + 1.0));
        let vel = levels.partition_point(|l| l.0 <= n.s).checked_sub(1).map_or(usual, |i| levels[i].1);
        let vel = if n.ghost { crate::drums::ghost_vel(vel as i64) as i32 } else { vel };
        env.insert(clip, false, false, s, e, (n.voice == 2) as i32, n.pitch as i32, vel.clamp(1, 127), true);
        if !drums && theory::spell(n.pitch, key_at(score, n.s), false).0 as i64 != n.step { spell_set(&mut spell, format!("{}:{}", s as i64, n.pitch).into_bytes(), n.step) }
        if n.ghost { spell_set(&mut spell, format!("{}:{}", s as i64, n.pitch).into_bytes(), crate::drums::GHOST) }
        if let Some(g) = n.grace { graces.push(format!("{}:{g}", s as i64)) }
        starts.entry(n.s).or_insert(n.pitch);
        ends.entry((n.s, n.voice)).and_modify(|x: &mut i64| *x = n.e.max(*x)).or_insert(n.e);
    }
    env.sort(clip);
    spell_save(h, env, clip, &spell);
    graces.dedup();
    h.clip_set(clip, GRACE_KEY, &graces.join(" "));

    // the chords' markings: the lanes' states by voice, the ornaments, the texts
    let chords: Vec<_> = p.chords.iter().filter(|c| here(c.staff) && ends.contains_key(&(c.s, c.voice))).collect();
    let stressed = |t: i64| p.dynamics.iter().any(|d| d.tick == t && here(d.staff) && stress(&d.what));
    let (mut orns, mut marks): (Vec<(take::Key, take::Orn)>, Vec<Mark>) = Default::default();
    let mut mark = |s: f64, pitch: i64, effect: &str, text: &str, class: &str| marks.push(Mark { ppq: Num::I(s as i64), pitch: Num::I(pitch), text: text.into(),
        effect: Some(effect.as_bytes().to_vec()).filter(|e| !e.is_empty()), class: Some(class.as_bytes().to_vec()).filter(|c| !c.is_empty()) });
    for voice in [1, 2] {
        for (k, lane) in [CC_LENGTH, 24, 25, CC_TREMOLO].into_iter().enumerate() {
            let (mut now, mut at, mut last) = (0, 0.0, None);
            for c in chords.iter().filter(|c| c.voice == voice) {
                let v = if lane == 25 && c.states[k] == 0 && stressed(c.s) { 8 } else { c.states[k] };
                if v != now { at = before(h, clip, ppq(c.s)?)?; env.cc_insert(clip, at, (voice == 2) as i32, lane, v as i32); now = v }
                last = Some(c.s);
            }
            // (at rest after the voice's last chord, where its notes stop, as an edit leaves it: the take after this
            // one doesn't start with it)
            if let (true, Some(s)) = (now != 0, last) {
                let stop = (ppq(ends[&(s, voice)])? - 1.0).max(at + 1.0);
                env.cc_insert(clip, stop, (voice == 2) as i32, lane, 0);
            }
        }
    }
    let mut lined = 0;
    for c in &chords {
        let s = ppq(c.s)?;
        if c.cross != 0 { cross_set(&mut cross, s as i64, Num::I(c.cross)) }
        for (text, class, pitch) in &c.texts { mark(s, *pitch, "", text, class) }
        if let Some((kind, to)) = c.ornament {
            // (under a trill's line: its own)
            if c.s < lined { continue }
            let key = key_at(score, c.s);
            let (up, down) = neighbours(c.pitch, key);
            let e = match to { Some(t) => { lined = t; Some(Num::I(ppq(t)? as i64)) } None if kind == "tl" => Some(Num::I(ppq(c.e)? as i64)), None => None };
            take::put(&mut orns, take::Key(Num::I(s as i64)), Some(take::Orn { kind: kind.into(), up: Num::I(up), down: Num::I(down), k: e.map(|_| Num::I(key)), e }));
        }
    }
    cross_save(h, env, clip, &cross);
    if !orns.is_empty() { orn_write(h, clip, &orns)? }

    // the texts: on the chord there, else on the next one
    let mut at: Vec<(i64, i64)> = starts.into_iter().collect();
    at.sort_unstable();
    for t in p.texts.iter().filter(|t| here(t.staff)) {
        let i = at.partition_point(|a| a.0 < t.tick).min(at.len() - 1);
        let (text, class) = &t.what;
        // (a text of its own: none's effect; the others are of their class)
        let (effect, class) = if matches!(*class, "" | "rubato") { ("none", "") } else { ("", *class) };
        mark(ppq(at[i].0)?, at[i].1, effect, text, class);
    }
    for d in p.dynamics.iter().filter(|d| here(d.staff) && stress(&d.what)) {
        if let Some(a) = at.iter().find(|a| a.0 == d.tick) { mark(ppq(a.0)?, a.1, "sfz", &d.what, "") }
    }
    if !marks.is_empty() { h.clip_set(clip, MARKS_KEY, &String::from_utf8_lossy(&take::custom_marks_text(&marks)?)); }

    // the techniques, in force from there on; the pedal
    let mut set: HashMap<i64, i64> = HashMap::new();
    for t in p.techniques.iter().filter(|t| here(t.staff)) {
        if set.insert(t.what.0, t.what.1).unwrap_or(0) != t.what.1 { let at = before(h, clip, ppq(t.tick)?)?; env.cc_insert(clip, at, 0, t.what.0 as i32, t.what.1 as i32) }
    }
    // (every hand's pedal is the keyboard's)
    for &(a, b, _) in &p.pedals {
        let (on, off) = (before(h, clip, ppq(a)?)?, ppq(b)? - 2.0);
        if off > on { env.cc_insert(clip, on, 0, CC_PEDAL, 127); env.cc_insert(clip, off, 0, CC_PEDAL, 0) }
    }
    env.sort(clip);

    // the slurs, one at a time: one inside another, or in another voice over it, left out
    let mut slurs: Vec<(i64, i64)> = p.slurs.iter().filter(|s| here(s.2)).map(|s| (s.0, s.1)).collect();
    slurs.sort_unstable_by_key(|s| (s.0, -s.1));
    let mut regions: Vec<(f64, f64)> = Vec::new();
    let mut to = i64::MIN;
    for (a, b) in slurs {
        if a < to { continue }
        let stop = [1, 2].iter().filter_map(|v| ends.get(&(b, *v))).max().copied().unwrap_or(b);
        let (on, off) = (retime::slur_start(h, env, clip, ppq(a)?)?, ppq(stop)? - 1.0);
        if let Some(l) = regions.last_mut() { l.1 = l.1.min(on - 1.0) }
        regions.push((on, off));
        to = b;
    }
    for (on, off) in regions { if off > on { env.cc_insert(clip, on, 0, CC_LEGATO, 1); env.cc_insert(clip, off, 0, CC_LEGATO, 0) } }
    env.sort(clip);
    shorten(h, env, clip)
}

/// staccato notes played as short as the instrument has them, each by its own voice's lane
fn shorten(h: &dyn Host, env: &mut dyn Env, clip: Clip) -> Result<(), String> {
    let mut map = written_map(h, env, clip);
    let lanes = [false, true].map(|v2| cc::lane_cc(h, env, clip, CC_LENGTH, v2));
    let notes: Vec<Sel> = env.stage(clip).notes.iter().enumerate()
        .map(|(index, n)| Sel { t: 0, index, s: n.s, e: n.e, pitch: n.pitch as i64, chan: n.chan as i64, vel: 0, qs: 0.0, qe: 0.0 }).collect();
    for n in &notes {
        let v = lane_value(&lanes[layer::second(n.chan as i64) as usize], n.s + 2.0);
        if let Some(f) = cc::factor(env, clip, v as i64) { let w = n.e - n.s; set_played(env, &mut map, clip, n, w, Some(f)) }
    }
    env.sort(clip);
    written_save(h, env, clip, &map)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_as_tracks() {
        let part = |name: &str, group: Option<usize>, staves: usize, notes: &[(i64, usize)]| Part { name: name.into(), group: group.map(|g| (g, "Winds".into())), staves,
            notes: notes.iter().map(|&(pitch, staff)| Note { pitch, staff, ..Note::default() }).collect(), ..Part::default() };
        let parts = [part("Flute", Some(1), 1, &[]), part("Piano", Some(1), 2, &[(50, 0)]), part("Piano", None, 2, &[(60, 0), (59, 1)]), part("Lute", None, 2, &[(60, 0)]),
                     part("Organ", None, 3, &[])];
        let got: Vec<(String, i64)> = plan(&parts).into_iter().map(|p| (p.name, p.depth)).collect();
        let want = [("Winds", 1), ("Flute", 0), ("Piano", 1), ("R.H.", 0), ("L.H.", -2), ("Piano", 0), ("Lute", 1), ("R.H.", 0), ("L.H.", -1),
                    ("Organ", 1), ("Staff 1", 0), ("Staff 2", 0), ("Staff 3", -1)];
        assert_eq!(got, want.map(|(n, d)| (n.to_string(), d)));
    }
    #[test]
    fn a_pitch_once_at_a_time() {
        let n = |s, e, voice| Note { s, e, pitch: 60, voice, ..Note::default() };
        assert_eq!(apart(vec![n(0, 480, 1), n(0, 960, 1), n(480, 960, 1), n(0, 960, 2)]), [n(0, 480, 1), n(0, 960, 2), n(480, 960, 1)]);
    }
}
