//! Humanize (docs/ROADMAP.md 32, 33): how the notes are played made uneven, as a player's, the written
//! layer and so the score as they are. What it changes is performance: where a note starts, by a little,
//! and its velocity; Differences shows it, Push to MIDI takes it off. Worked out from the written notes
//! each time, so that doing it again replaces it, not adds to it.
//!
//! A note is only ever played late, never early: the switches of its articulation, technique and dynamic
//! sit just before it, and played before them it would sound as the note before. Late by less than half
//! a 32nd, so that it stays the note written there (notes.rs's tolerance), and its length stays as it is.
//! Notes with something kept for them by where their MIDI note starts (a grace note, an ornament, a custom
//! marking, a spelling, a stem or beam by hand, a cross-staff chord), those under a slur (each played into
//! the next, to the tick), let ring or in a tremolo keep their place: only their velocity changes.
//!
//! A velocity given here is kept with the take (KEY), for the Link modes that make the MIDI's velocities the
//! score's (sync.rs) to leave it out.

use super::cc::lane_cc;
use super::*;

/// the velocities given, each note's "ppq:pitch:velocity" (its MIDI start, its key pitch)
pub const KEY: &str = "ScoreEditor.human";
/// how much of a 32nd a note may be late, at most
const LATE_MAX: f64 = 0.45;
/// ...and of its own length
const LATE_OF: f64 = 0.25;
/// the drift's own beat (quarter notes): it goes from one lateness to another over each
const DRIFT_QN: f64 = 2.0;

/// how uneven: what's added at most. timing, drift (a slow wander the instrument's notes share) and spread (a
/// chord's notes from low to high) in milliseconds, velocity up or down, accent (louder on an accented
/// note, half as much on a bar's first beat)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct How { pub timing: f64, pub drift: f64, pub spread: f64, pub velocity: f64, pub accent: f64 }

/// what each of `How` is asked as, its most, with none saved, in the order asked and saved
pub const FIELDS: [(&str, f64, f64); 5] = [
    ("Timing (ms late at most, 0 to 40)", 40.0, 12.0), ("Drift (ms, a slow wander, 0 to 40)", 40.0, 6.0), ("Chord spread (ms, 0 to 40)", 40.0, 8.0),
    ("Velocity (up or down, 0 to 40)", 40.0, 7.0), ("Accents (velocity added, 0 to 40)", 40.0, 6.0),
];
impl How {
    /// the five as typed or saved (None: one isn't a number, or out of its range)
    pub fn of(v: &[&str]) -> Option<How> {
        let n: Vec<f64> = v.iter().zip(FIELDS).map(|(t, (_, max, _))| tonumber(t.trim().as_bytes()).map(Num::f).filter(|x| (0.0..=max).contains(x))).collect::<Option<_>>()?;
        let [timing, drift, spread, velocity, accent] = n[..] else { return None };
        Some(How { timing, drift, spread, velocity, accent })
    }
}

/// a number from 0 to 1 by a seed and what it's for (splitmix64: the same each time)
fn chance(seed: u64, a: i64, b: i64) -> f64 {
    let mut z = seed ^ (a as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (b as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
}
/// ...the middle more often than the ends
fn mostly(seed: u64, a: i64, b: i64) -> f64 { (chance(seed, a, b) + chance(seed, a, b + 1)) / 2.0 }
/// the drift at QN q, from 0 to 1: from one chance to the next, smoothly
fn drift(seed: u64, q: f64) -> f64 {
    let (k, x) = ((q / DRIFT_QN).floor(), (q / DRIFT_QN).fract().abs());
    let (a, b) = (chance(seed, k as i64, -7), chance(seed, k as i64 + 1, -7));
    a + (b - a) * x * x * (3.0 - 2.0 * x)
}

/// the starts (ppq) a take keeps something at, as the numbers its lists' entries begin with
fn kept_at(h: &dyn Host, clip: Clip) -> HashSet<i64> {
    let mut out = HashSet::new();
    for (key, by) in [(SPELL_KEY, b' '), (CROSS_KEY, b' '), (GRACE_KEY, b' '), (LOOK_KEY, b' '), (ORN_KEY, b' '), (MARKS_KEY, b';')] {
        for t in get(h, clip, key).split(|&c| c == by) {
            let n = t.iter().take_while(|c| c.is_ascii_digit() || matches!(c, b'-' | b'.')).count();
            if let Some(x) = tonumber(&t[..n]) { out.insert(round(x.f())); }
        }
    }
    out
}

/// the velocities given to a take's notes, by "ppq:pitch"
pub fn given(h: &dyn Host, clip: Clip) -> HashMap<String, i64> {
    String::from_utf8_lossy(&get(h, clip, KEY)).split_whitespace()
        .filter_map(|t| { let (k, v) = t.rsplit_once(':')?; Some((k.to_string(), v.parse().ok()?)) }).collect()
}

/// a written note whose playing is asked for: its take, its written start there and in the project (QN), its place
/// in its chord from low to high and the last one's, its written length and velocity, its pitch; how far from its
/// start a note is still itself (ppq); whether it's on a bar's first beat, or accented
struct Spot { clip: Clip, at: i64, q: f64, i: usize, last: usize, len: f64, vel: f64, pitch: i64, tol: f64, first: bool, accented: bool }

/// The takes' written notes (only_selected: those selected) played unevenly; how many (the cut count).
/// seed: another each time, for another playing
pub fn humanize(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], only_selected: bool, how: &How, seed: u64) -> Result<Out, String> {
    play(h, env, takes, only_selected, &mut |s| {
        // (each track its own drift: a take's place in the project isn't part of it)
        let own = h.clip_track(s.clip).map_or(0, |t| t.0 as usize as u64);
        let seed = seed ^ own.rotate_left(17);
        // (a long note less strictly in time than a short one)
        let loose = (s.len / (s.tol * 8.0)).sqrt().clamp(0.5, 1.5);
        let ms = how.timing * loose * mostly(seed, s.at, 1) + how.drift * drift(seed, s.q) + how.spread * (s.i as f64 / s.last as f64) * (0.5 + 0.5 * chance(seed, s.at, 3));
        let louder = how.accent * if s.accented { 1.0 } else if s.first { 0.5 } else { 0.0 };
        Some((ms, s.vel + how.velocity * (2.0 * mostly(seed, s.at, 10 + 2 * s.pitch) - 1.0) + louder))
    })
}

/// The takes' written notes played as they were recorded (rubato.rs's touches): each its track, its place in the
/// project (ticks), its pitch, how late (ms), how loud. As when humanized: never early
pub fn as_played(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], touches: &[(score_host::Track, f64, i64, f64, i64)]) -> Result<Out, String> {
    play(h, env, takes, false, &mut |s| {
        let (track, tick) = (h.clip_track(s.clip)?, s.q * crate::theory::TPQ as f64);
        touches.iter().find(|t| t.0 == track && t.2 == s.pitch && (t.1 - tick).abs() < 2.0).map(|t| (t.3, t.4 as f64))
    })
}

/// the takes' written notes played as `of` says of each: how late (ms) and how loud (none: left as it is)
fn play(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], only_selected: bool, of: &mut dyn FnMut(&Spot) -> Option<(f64, f64)>) -> Result<Out, String> {
    let mut count = 0;
    for &clip in takes {
        let Some(recs) = notes::read_layer(h, clip) else { continue };
        let notes = env.stage(clip).notes.clone();
        let rk: Vec<(f64, i64)> = recs.iter().map(|r| (r.s, r.p)).collect();
        let ns: Vec<(f64, i64)> = notes.iter().map(|n| (n.s, layer::kp(n.pitch as i64, n.chan as i64))).collect();
        let tol = notes::tolerance(h, clip);
        let matches = layer::match_records(&rk, &ns, tol);
        let mut map = staccato_map(h, clip);
        let mut vels = given(h, clip);
        let mut held = kept_at(h, clip);
        let lanes: [[Vec<(usize, f64, i32)>; 4]; 2] = [false, true].map(|v2| {
            [crate::codes::CC_LEGATO, cc::CC_RING as i64, crate::codes::CC_TREMOLO, 25].map(|c| lane_cc(h, env, clip, c as i32, v2))
        });
        let written: Vec<Option<&Rec>> = matches.iter().map(|m| m.map(|ri| &recs[ri])).collect();
        // (a chord stays where it is when one of its notes has to, or a switch is on there: a slur's first
        // note has its own a little before it)
        for (n, r) in notes.iter().zip(&written) {
            let Some(r) = r else { continue };
            let on = &lanes[layer::second(n.chan as i64) as usize];
            if held.contains(&round(n.s)) || (0..3).any(|k| lane_value(&on[k], r.s + 2.0) != 0) { held.insert(round(r.s)); }
        }
        let mut chords: HashMap<i64, Vec<usize>> = HashMap::new();
        for (k, r) in written.iter().enumerate() {
            if let Some(r) = r.filter(|_| !notes[k].muted) { chords.entry(round(r.s)).or_default().push(k) }
        }
        for (&at, chord) in &mut chords {
            chord.sort_by_key(|&k| notes[k].pitch);
            let q = h.clip_qn(clip, at as f64).ok_or("edits: no time map")?;
            let t = h.qn_time(q).ok_or("edits: no time")?;
            let ppq = |ms: f64| -> Result<f64, String> {
                Ok(h.time_qn(t + ms / 1000.0).and_then(|q| h.clip_ppq(clip, q)).ok_or("edits: no time map")? - at as f64)
            };
            let first = h.qn_measure(q + 1e-9).is_some_and(|(_, m, _)| (q - m).abs() < 1e-6);
            let last = chord.len().max(2) - 1;
            for (i, &k) in chord.iter().enumerate() {
                let (n, r) = (&notes[k], written[k].expect("a chord's notes are written"));
                if only_selected && !n.sel { continue }
                let plays = n.e - n.s;
                let accented = lane_value(&lanes[layer::second(n.chan as i64) as usize][3], r.s + 2.0) != 0;
                let spot = Spot { clip, at, q, i, last, len: r.len, vel: r.vel.unwrap_or(n.vel as f64), pitch: n.pitch as i64, tol, first, accented };
                let Some((ms, v)) = of(&spot) else { continue };
                let late = if held.contains(&at) { 0.0 } else { ppq(ms)?.min(LATE_MAX * tol).min(LATE_OF * plays.min(r.len)).max(0.0).floor() };
                let s = r.s + late;
                let v = (v + 0.5).floor().clamp(1.0, 127.0) as i32;
                let key = |s: f64| note_key(s, n.pitch as i64, n.chan as i64);
                env.stage(clip).set(k, None, None, Some(s), Some(s + plays), None, None, Some(v), true);
                if let Some(w) = map.remove(&key(n.s)) { map.insert(key(s), w); }
                vels.remove(&key(n.s));
                vels.insert(key(s), v as i64);
                count += 1;
            }
        }
        env.sort(clip);
        written_save(h, env, clip, &WMap { map, lay: None })?;
        let live: HashMap<String, i64> = env.stage(clip).notes.iter().map(|n| (note_key(n.s, n.pitch as i64, n.chan as i64), n.vel as i64)).collect();
        let mut kept: Vec<String> = vels.iter().filter(|(k, v)| live.get(*k) == Some(v)).map(|(k, v)| format!("{k}:{v}")).collect();
        kept.sort();
        h.clip_set(clip, KEY, &kept.join(" "));
    }
    Ok(Out { cut: count, ..Out::default() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chances() {
        let all: Vec<f64> = (0..400).map(|k| mostly(9, k, 1)).collect();
        assert!(all.iter().all(|x| (0.0..1.0).contains(x)));
        assert!((all.iter().sum::<f64>() / 400.0 - 0.5).abs() < 0.05, "even about the middle");
        assert_ne!(mostly(9, 1, 1), mostly(10, 1, 1), "another seed, another playing");
        // the drift goes on smoothly over its beats
        assert!((0..400).all(|k| (drift(3, k as f64 / 50.0) - drift(3, (k + 1) as f64 / 50.0)).abs() < 0.05));
    }

    #[test]
    fn as_typed() {
        assert_eq!(How::of(&["12", " 6", "0", "7.5", "40"]), Some(How { timing: 12.0, drift: 6.0, spread: 0.0, velocity: 7.5, accent: 40.0 }));
        assert_eq!([How::of(&["12", "6", "0", "7", "41"]), How::of(&["12", "6", "0", "", "4"]), How::of(&["1"])], [None; 3]);
    }
}
