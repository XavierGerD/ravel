//! Recorded rubato (ROADMAP 34), ported from score/rubato.lua (docs/HOSTS.md, phase 1): a
//! passage played in free time, matched to the score, gives the tempo the passage should follow.
//! It must give what the Lua gives, number for number: the same steps in the same order, ties
//! broken the same way (tests/test_rubato_core.py compares them).
//!
//! expected: the score's notes in the passage, (tick, pitch) (every staff: the player may play any
//! part of it, or any mix); played: the recording's notes, (seconds, pitch).

use std::collections::{BTreeSet, HashMap};

/// played notes this close together are one onset (a chord, a roll)
const CHORD_S: f64 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Expected { pub tick: f64, pub p: i64 }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Played { pub t: f64, pub p: i64 }
/// a score tick played at a time (seconds)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor { pub tick: f64, pub t: f64 }
/// the tempo from a tick on
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point { pub tick: f64, pub qpm: f64 }

#[derive(Clone, Debug)]
pub struct ExpectedOnset { pub tick: f64, pub pitches: BTreeSet<i64> }
#[derive(Clone, Debug)]
pub struct PlayedOnset { pub t: f64, pub pitches: BTreeSet<i64> }

/// (a tick as a map key: 0 and -0 the same, as Lua has them)
fn key(x: f64) -> u64 { if x == 0.0 { 0 } else { x.to_bits() } }

/// the expected notes grouped by tick, in tick order, each with its pitches
pub fn expected_onsets(expected: &[Expected]) -> Vec<ExpectedOnset> {
    let mut by: HashMap<u64, usize> = HashMap::new();
    let mut out: Vec<ExpectedOnset> = Vec::new();
    for n in expected {
        let i = *by.entry(key(n.tick)).or_insert_with(|| {
            out.push(ExpectedOnset { tick: n.tick, pitches: BTreeSet::new() });
            out.len() - 1
        });
        out[i].pitches.insert(n.p);
    }
    out.sort_by(|a, b| a.tick.total_cmp(&b.tick));
    out
}

/// the played notes in time order, grouped by CHORD_S (each joins the onset before it when it starts
/// within CHORD_S of that onset's start)
pub fn played_onsets(played: &[Played]) -> Vec<PlayedOnset> {
    let mut list = played.to_vec();
    list.sort_by(|a, b| a.t.total_cmp(&b.t));
    let mut out: Vec<PlayedOnset> = Vec::new();
    for n in list {
        match out.last_mut() {
            Some(o) if n.t - o.t <= CHORD_S => { o.pitches.insert(n.p); }
            _ => out.push(PlayedOnset { t: n.t, pitches: BTreeSet::from([n.p]) }),
        }
    }
    out
}

/// how well a played onset fits an expected one by pitch: 3 a pitch in common, 1.5 only the same
/// note in another octave, None none
fn pitch_fit(e: &ExpectedOnset, p: &PlayedOnset) -> Option<f64> {
    if p.pitches.iter().any(|pp| e.pitches.contains(pp)) { return Some(3.0) }
    let class = p.pitches.iter().any(|pp| e.pitches.iter().any(|ep| ep.rem_euclid(12) == pp.rem_euclid(12)));
    if class { Some(1.5) } else { None }
}

#[derive(Clone, Copy, PartialEq)]
enum How { Start, Expected, Played, Matched }

/// a best path to (i, j): its value, its last step, its last pair, its tempo and the one before
#[derive(Clone, Copy)]
struct Cell { v: f64, how: How, last: Option<Anchor>, rate: Option<f64>, prate: Option<f64> }

/// The alignment: pairs (expected onset i, played onset j), 0-based, in order, as many and as well
/// fitting as can be: an unplayed onset costs nothing, an extra played one a little, a pair played
/// far from where it was due more. Where a note is due follows the playing: from the last pair, at
/// the tempo the pairs so far went at and the way it was going (starting from the score's own, at
/// the passage's start); a dynamic programme over (i, j) carrying each best path's last pair and
/// tempo. A long gap between two pairs tells the tempo better than a short one (jitter).
fn align(e: &[ExpectedOnset], p: &[PlayedOnset], rate0: f64, tpq: f64) -> Vec<(usize, usize)> {
    let (m, n) = (e.len(), p.len());
    let start = Cell { v: 0.0, how: How::Start, last: None, rate: None, prate: None };
    let mut d = vec![vec![start; n + 1]; m + 1];
    for j in 1..=n { d[0][j] = Cell { v: d[0][j - 1].v - 1.0, how: How::Played, ..start } }
    for i in 1..=m {
        for j in 1..=n {
            let (up, left, diag) = (d[i - 1][j], d[i][j - 1], d[i - 1][j - 1]);
            let mut best = Cell { how: How::Expected, ..up };                       // not played
            if left.v - 1.0 > best.v { best = Cell { v: left.v - 1.0, how: How::Played, ..left } }
            if let Some(fit) = pitch_fit(&e[i - 1], &p[j - 1]) {
                let (rate, last) = (diag.rate.unwrap_or(rate0), diag.last);
                let mut ahead = rate;                                              // the tempo, and where it is going
                if let Some(pr) = diag.prate { ahead = (rate * 0.7).max((rate * 1.4).min(rate + 0.5 * (rate - pr))) }
                let due = match last {
                    Some(l) => l.t + (e[i - 1].tick - l.tick) * ahead,
                    None => p[0].t + (e[i - 1].tick - e[0].tick) * rate0,
                };
                let off = (p[j - 1].t - due).abs() / (rate * tpq);                 // (in beats)
                let v = diag.v + fit - 0.8 * off.min(6.0);
                if v > best.v {
                    let (mut nr, mut pr) = (rate, diag.prate);
                    if let Some(l) = last {
                        if e[i - 1].tick > l.tick && p[j - 1].t > l.t {
                            let seen = (p[j - 1].t - l.t) / (e[i - 1].tick - l.tick);
                            let span = (e[i - 1].tick - l.tick) / tpq;
                            let w = span / (span + 1.0);
                            nr = (rate / 2.0).max((rate * 2.0).min((1.0 - w) * rate + w * seen));
                            pr = Some(rate);
                        }
                    }
                    best = Cell { v, how: How::Matched, last: Some(Anchor { tick: e[i - 1].tick, t: p[j - 1].t }), rate: Some(nr), prate: pr };
                }
            }
            d[i][j] = best;
        }
    }
    let mut pairs = Vec::new();
    let (mut i, mut j) = (m, n);
    while i > 0 && j > 0 {
        match d[i][j].how {
            How::Matched => { pairs.push((i - 1, j - 1)); i -= 1; j -= 1 }
            How::Expected => i -= 1,
            _ => j -= 1,
        }
    }
    pairs.reverse();
    pairs
}

/// the anchors of an alignment, dropping one whose tempo to both its neighbours is far off theirs
/// (a slip matched by chance)
fn anchors_of(e: &[ExpectedOnset], p: &[PlayedOnset], pairs: &[(usize, usize)]) -> Vec<Anchor> {
    let mut a: Vec<Anchor> = Vec::new();
    for &(i, j) in pairs {
        let (tick, t) = (e[i].tick, p[j].t);
        if a.last().map_or(true, |l| tick > l.tick && t > l.t) { a.push(Anchor { tick, t }) }
    }
    let rate = |x: &Anchor, y: &Anchor| (y.t - x.t) / (y.tick - x.tick);       // seconds per tick
    let mut out = Vec::new();
    for k in 0..a.len() {
        let mut keep = true;
        if k > 0 && k + 1 < a.len() {
            let (r1, r2, r0) = (rate(&a[k - 1], &a[k]), rate(&a[k], &a[k + 1]), rate(&a[k - 1], &a[k + 1]));
            if (r1 > 4.0 * r0 && r2 < r0 / 4.0) || (r1 < r0 / 4.0 && r2 > 4.0 * r0) { keep = false }
        }
        if keep { out.push(a[k]) }
    }
    out
}

/// piecewise-linear time of a tick through the anchors (outside them, the nearest segment's rate);
/// None without anchors
pub fn time_at(anchors: &[Anchor], tick: f64) -> Option<f64> {
    let n = anchors.len();
    if n == 0 { return None }
    let mut k = 0;
    while k + 2 < n && anchors[k + 1].tick <= tick { k += 1 }
    let (a, b) = (anchors[k], anchors[(k + 1).min(n - 1)]);
    if b.tick == a.tick { return Some(a.t) }
    Some(a.t + (tick - a.tick) * (b.t - a.t) / (b.tick - a.tick))
}

/// what a match found: the anchors, how many expected onsets were placed of how many, and how many
/// played onsets weren't (extra notes)
#[derive(Clone, Debug, PartialEq)]
pub struct Match { pub anchors: Vec<Anchor>, pub placed: usize, pub total: usize, pub extra: usize }

/// Match a recording to the score. qpm0: the score's tempo where the passage starts (the playing is
/// first expected at it; None: 120).
pub fn match_played(expected: &[Expected], played: &[Played], tpq: f64, qpm0: Option<f64>) -> Match {
    let (e, p) = (expected_onsets(expected), played_onsets(played));
    if e.len() < 2 || p.len() < 2 { return Match { anchors: Vec::new(), placed: 0, total: e.len(), extra: p.len() } }
    let rate0 = 60.0 / qpm0.unwrap_or(120.0) / tpq;                          // seconds per tick
    let anchors = anchors_of(&e, &p, &align(&e, &p, rate0, tpq));
    let placed = anchors.len();
    Match { anchors, placed, total: e.len(), extra: p.len() - placed }
}

/// The tempo the passage [tick1, tick2) follows: one point a `grid` ticks from tick1 (a beat), each
/// the tempo up to the next; smooth (0..1, None: 0.5) evens neighbouring beats out a little (in
/// proportion, so a slower beat stays slower).
pub fn tempo(anchors: &[Anchor], tick1: f64, tick2: f64, grid: f64, tpq: f64, smooth: Option<f64>) -> Vec<Point> {
    if anchors.len() < 2 { return Vec::new() }
    let mut ticks = Vec::new();
    let mut b = tick1;
    while b < tick2 { ticks.push(b); b += grid }
    ticks.push(tick2);
    let at = |tick: f64| time_at(anchors, tick).unwrap_or(0.0);
    let raw: Vec<Option<f64>> = (0..ticks.len() - 1).map(|k| {
        let dt = at(ticks[k + 1]) - at(ticks[k]);
        if dt > 0.0 { Some(60.0 * ((ticks[k + 1] - ticks[k]) / tpq) / dt) } else { None }
    }).collect();
    let mut seg: Vec<f64> = Vec::with_capacity(raw.len());
    for (k, s) in raw.iter().enumerate() { seg.push(s.unwrap_or(if k > 0 { seg[k - 1] } else { 60.0 })) }
    let smooth = smooth.unwrap_or(0.5);
    (0..seg.len()).map(|k| {
        let l = if k > 0 { seg[k - 1] } else { seg[k] };
        let r = seg.get(k + 1).copied().unwrap_or(seg[k]);
        let avg = ((l.ln() + 2.0 * seg[k].ln() + r.ln()) / 4.0).exp();
        Point { tick: ticks[k], qpm: ((1.0 - smooth) * seg[k].ln() + smooth * avg.ln()).exp() }
    }).collect()
}

/// how closely the tempo follows the playing, from every beat as it was played to a slow curve
pub const LEVELS: usize = 5;
/// ...as it's first written
pub const LEVEL: usize = 1;

/// `tempo` at one of these levels: past the second, the neighbouring beats evened out again and again. The
/// passage lasts as long as it was played
pub fn tempo_at(anchors: &[Anchor], tick1: f64, tick2: f64, tpq: f64, level: usize) -> Vec<Point> {
    let level = level.min(LEVELS - 1);
    let mut out = tempo(anchors, tick1, tick2, tpq, tpq, Some([0.0, 0.3, 1.0, 1.0, 1.0][level]));
    if level <= LEVEL || out.is_empty() { return out }
    let passes = [0, 0, 0, 3, 12][level];
    let ends: Vec<f64> = out.iter().skip(1).map(|p| p.tick).chain([tick2]).collect();
    let lasts = |ps: &[Point]| ps.iter().zip(&ends).map(|(p, e)| (e - p.tick) / p.qpm).sum::<f64>();
    let was = lasts(&tempo(anchors, tick1, tick2, tpq, tpq, Some(0.0)));
    for _ in 0..passes {
        let l: Vec<f64> = out.iter().map(|p| p.qpm.ln()).collect();
        for (k, p) in out.iter_mut().enumerate() { p.qpm = ((l[k.saturating_sub(1)] + 2.0 * l[k] + l[(k + 1).min(l.len() - 1)]) / 4.0).exp() }
    }
    let by = lasts(&out) / was;
    for p in &mut out { p.qpm *= by }
    out
}

/// How a note of the score was played: the note (its place in `expected`), how late in its beat (seconds, below 0
/// early; the tempo's own changes left out: each beat's first onset is on time), how loud
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch { pub note: usize, pub late: f64, pub vel: i64 }

/// The fine timing and the velocities of a playing matched to the score: `played` with their velocities, `mine` the
/// notes (places in `expected`) of the part most likely played, taken first where several parts have a pitch
pub fn touches(expected: &[Expected], played: &[(Played, i64)], anchors: &[Anchor], tick1: f64, tpq: f64, mine: impl Fn(usize) -> bool) -> Vec<Touch> {
    let mut out: Vec<Touch> = Vec::new();
    for a in anchors {
        let beat = tick1 + ((a.tick - tick1) / tpq).floor() * tpq;
        let (Some(from), Some(to)) = (time_at(anchors, beat), time_at(anchors, beat + tpq)) else { continue };
        let due = from + (to - from) * (a.tick - beat) / tpq;
        for (p, vel) in played.iter().filter(|(p, _)| p.t >= a.t - 1e-9 && p.t - a.t <= CHORD_S) {
            let mut there: Vec<usize> = (0..expected.len()).filter(|&k| expected[k].tick == a.tick && expected[k].p == p.p).collect();
            there.sort_by_key(|&k| !mine(k));
            if let Some(&note) = there.first().filter(|&k| out.iter().all(|t| t.note != *k)) { out.push(Touch { note, late: p.t - due, vel: *vel }) }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const TPQ: f64 = 960.0;

    fn steady(qpm: f64, pitches: &[i64]) -> (Vec<Expected>, Vec<Played>) {
        let e = pitches.iter().enumerate().map(|(k, &p)| Expected { tick: k as f64 * TPQ, p }).collect();
        let pl = pitches.iter().enumerate().map(|(k, &p)| Played { t: k as f64 * 60.0 / qpm, p }).collect();
        (e, pl)
    }

    #[test]
    fn onsets_group_chords() {
        let e = expected_onsets(&[Expected { tick: 960.0, p: 60 }, Expected { tick: 0.0, p: 64 }, Expected { tick: 960.0, p: 67 }]);
        assert_eq!(e.len(), 2);
        assert_eq!(e[1].pitches.len(), 2);
        let p = played_onsets(&[Played { t: 1.0, p: 60 }, Played { t: 0.0, p: 64 }, Played { t: 1.04, p: 67 }]);
        assert_eq!(p.len(), 2);
        assert_eq!(p[1].pitches, BTreeSet::from([60, 67]));
    }

    #[test]
    fn steady_playing_gives_its_tempo() {
        let (e, p) = steady(90.0, &[60, 62, 64, 65, 67, 65, 64, 62]);
        let m = match_played(&e, &p, TPQ, Some(120.0));
        assert_eq!((m.placed, m.total, m.extra), (8, 8, 0));
        for pt in tempo(&m.anchors, 0.0, 7.0 * TPQ, TPQ, TPQ, Some(0.3)) {
            assert!((pt.qpm - 90.0).abs() < 1e-9, "{pt:?}");
        }
    }

    #[test]
    fn closer_and_smoother() {
        // every other beat rushed
        let mut a = vec![Anchor { tick: 0.0, t: 0.0 }];
        for k in 0..16 { let l = a[k]; a.push(Anchor { tick: l.tick + TPQ, t: l.t + if k % 2 == 0 { 0.5 } else { 0.7 } }) }
        let end = 16.0 * TPQ;
        let spread = |level| {
            let p = tempo_at(&a, 0.0, end, TPQ, level);
            p.iter().map(|p| p.qpm).fold(0.0, f64::max) / p.iter().map(|p| p.qpm).fold(1e9, f64::min)
        };
        let all: Vec<f64> = (0..LEVELS).map(spread).collect();
        assert!((all[0] - 1.4).abs() < 1e-9, "as played");
        assert!(all.windows(2).all(|w| w[1] < w[0] + 1e-9) && all[4] < 1.06, "{all:?}");
        assert_eq!(tempo_at(&a, 0.0, end, TPQ, LEVEL), tempo(&a, 0.0, end, TPQ, TPQ, Some(0.3)));
        let lasts: f64 = tempo_at(&a, 0.0, end, TPQ, 4).iter().map(|p| 60.0 / p.qpm).sum();
        assert!((lasts - 9.6).abs() < 1e-9);
    }

    #[test]
    fn how_the_notes_were_played() {
        let e: Vec<Expected> = [(0.0, 60), (480.0, 62), (960.0, 64), (960.0, 48), (960.0, 48), (1920.0, 65)].map(|(tick, p)| Expected { tick, p }).to_vec();
        // the off-beat 20 ms late; a chord rolled up
        let p: Vec<(Played, i64)> = [(0.0, 60, 70), (0.27, 62, 50), (0.5, 48, 90), (0.53, 64, 91), (1.0, 65, 30)].map(|(t, p, v)| (Played { t, p }, v)).to_vec();
        let m = match_played(&e, &p.iter().map(|p| p.0).collect::<Vec<_>>(), TPQ, None);
        let got = touches(&e, &p, &m.anchors, 0.0, TPQ, |k| k == 4);
        let got: Vec<_> = got.iter().map(|t| (t.note, (t.late * 1000.0).round(), t.vel)).collect();
        assert_eq!(got, [(0, 0.0, 70), (1, 20.0, 50), (4, 0.0, 90), (2, 30.0, 91), (5, 0.0, 30)]);
    }

    #[test]
    fn an_octave_off_still_matches() {
        let (e, mut p) = steady(100.0, &[60, 62, 64, 65]);
        for n in &mut p { n.p += 12 }
        assert_eq!(match_played(&e, &p, TPQ, None).placed, 4);
    }

    #[test]
    fn too_little_gives_nothing() {
        let (e, p) = steady(100.0, &[60]);
        let m = match_played(&e, &p, TPQ, None);
        assert!(m.anchors.is_empty());
        assert!(tempo(&m.anchors, 0.0, TPQ, TPQ, TPQ, None).is_empty());
    }

    #[test]
    fn time_at_extends_the_nearest_segment() {
        let a = [Anchor { tick: 0.0, t: 0.0 }, Anchor { tick: 960.0, t: 0.5 }, Anchor { tick: 1920.0, t: 1.5 }];
        assert_eq!(time_at(&a, 2880.0), Some(2.5));
        assert_eq!(time_at(&a, -960.0), Some(-0.5));
        assert_eq!(time_at(&a[..1], 5.0), Some(0.0));
        assert_eq!(time_at(&[], 5.0), None);
    }
}
