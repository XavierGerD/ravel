//! Quantize score: the written notes put on the grid, the MIDI as it is. A played-in or humanized part reads
//! as a score of odd values (a quarter held a little short, an 8th a little late); this writes each note's
//! start and end on the grid instead, in the written layer only (notes.rs), so what plays doesn't change and
//! Differences shows how far each note is played from where it's now written.
//!
//! The grid is counted from each bar's start, one for each beat: the one its starts are nearest (straight
//! 16ths unless 8th-note triplets, 32nds or 16th-note triplets fit them clearly better, or two starts would
//! fall on one line), only straight ones in a bar of 8ths or 16ths. A note is caught when its start is no
//! further from its line than the reach asked (from on the grid only to a 16th), and then written for its
//! full value: its end onto the next start when it sounds more than half the way to it (or a little over
//! it, legato), else onto the grid; never shorter than one line. A note further off stays as it's played.
//!
//! A note also stays as it is (kept) where moving it would lose what it is: an articulation, technique,
//! slur, tremolo or let ring switched between where it was written and where it would be (the marking
//! would be read on another note: model.rs reads them at a chord's start), or a custom marking at it.
//! A chord stays together: one of its notes left, all are. A spelling goes with its note.
//!
//! What a note now plays longer or shorter than it's written is kept with the take (the staccato map,
//! ScoreEditor.written), so that the Link modes that take the MIDI's lengths into the score (sync.rs) leave
//! the written ones be. A written note further than a 16th from its MIDI note would no longer be that
//! note's (notes.rs's reach): the reach goes no further.

use super::cc::lane_cc;
use super::*;

/// how far from the grid a note may be and be caught, as the dialog offers it: its name, and ticks
pub const REACHES: [(&str, i64); 5] = [("On the grid only", 0), ("A 64th", TPQ / 16), ("A 32nd", TPQ / 8),
                                       ("A dotted 32nd", 3 * TPQ / 16), ("A 16th", TPQ / 4)];

const TPQ: i64 = theory::TPQ;
/// Auto's grids for a beat of a quarter: how far apart the lines are, and what choosing it costs (ticks of
/// error it must save): straight 16ths first
const BEAT_GRIDS: [(i64, i64); 4] = [(TPQ / 4, 0), (TPQ / 3, TPQ / 24), (TPQ / 8, TPQ / 16), (TPQ / 6, TPQ / 12)];
/// ...for a bar counted in 8ths or 16ths (no tuplets: model.rs writes them only on quarter or half beats)
const STRAIGHT_GRIDS: [(i64, i64); 2] = [(TPQ / 4, 0), (TPQ / 8, TPQ / 16)];
/// starts closer than this are one (a chord spread), further apart two that a grid mustn't put together
const ONE_START: i64 = TPQ / 12;
/// what putting two starts together costs Auto
const MERGED: i64 = TPQ;
/// the lanes whose switches model.rs reads at a chord's start: length, tenuto, accent, techniques, mutes,
/// the editor's others, tremolo, let ring; and the slurs
const SWITCHES: [i64; 10] = [15, 24, 25, 18, 16, 20, 111, crate::codes::CC_TREMOLO, crate::codes::CC_RING, crate::codes::CC_LEGATO];

/// a bar in ticks, and whether it's counted in quarters or halves (its beats can hold triplets)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar { pub s: i64, pub e: i64, pub quarters: bool }

/// the line of a grid from `from` to `to` (lines `step` apart from `from`, and `to` itself) nearest t
fn nearest(from: i64, to: i64, step: i64, t: i64) -> i64 {
    let k = idiv(t - from, step);
    [from + k * step, from + (k + 1) * step, to].into_iter().filter(|&g| g >= from && g <= to)
        .min_by_key(|&g| ((g - t).abs(), g)).unwrap_or(from)
}

/// where the lines are: each stretch of the passage (from, to) and its grid's step, in time order
#[derive(Debug, PartialEq)]
pub struct Plan { wins: Vec<(i64, i64, i64)> }

impl Plan {
    /// the bars' grid (bars in order, none overlapping) for notes starting at `starts` (ticks)
    pub fn new(bars: &[Bar], starts: &[i64]) -> Plan {
        let mut starts = starts.to_vec();
        starts.sort_unstable();
        let mut wins = Vec::new();
        for b in bars.iter().filter(|b| b.e > b.s) {
            if !b.quarters {
                wins.push((b.s, b.e, best(b.s, b.e, &STRAIGHT_GRIDS, &starts)));
                continue
            }
            let mut s = b.s;
            while s < b.e {
                let e = (s + TPQ).min(b.e);
                let grids: &[(i64, i64)] = if e - s == TPQ { &BEAT_GRIDS } else { &STRAIGHT_GRIDS };
                wins.push((s, e, best(s, e, grids, &starts)));
                s = e;
            }
        }
        Plan { wins }
    }
    /// the stretch t is in (before the first: the first; after the last: the last)
    fn win(&self, t: i64) -> Option<(i64, i64, i64)> {
        let k = self.wins.partition_point(|w| w.0 <= t);
        self.wins.get(k.saturating_sub(1)).copied()
    }
    /// the line nearest t (none: no bars)
    pub fn snap(&self, t: i64) -> i64 {
        match self.win(t) { Some((from, to, step)) => nearest(from, to, step, t.clamp(from, to)), None => t }
    }
    /// how far apart the lines are at t
    pub fn step(&self, t: i64) -> i64 { self.win(t).map_or(TPQ / 4, |w| w.2) }
}

/// the grid for a stretch: the one its starts are nearest, with what it costs (`grids`, the first the
/// plainest), two starts put together costing much more
fn best(from: i64, to: i64, grids: &[(i64, i64)], starts: &[i64]) -> i64 {
    let here: Vec<i64> = starts.iter().copied().filter(|&t| t >= from && t < to).collect();
    let cost = |&(step, extra): &(i64, i64)| -> i64 {
        let snapped: Vec<i64> = here.iter().map(|&t| nearest(from, to, step, t)).collect();
        let off: i64 = here.iter().zip(&snapped).map(|(t, g)| (t - g).abs()).sum();
        let merged = here.windows(2).zip(snapped.windows(2)).filter(|(t, g)| t[1] - t[0] >= ONE_START && g[0] == g[1]).count() as i64;
        off + extra + merged * MERGED
    };
    // (the first of those that cost the least: the plainest)
    grids.iter().fold((i64::MAX, grids[0].0), |(c, s), g| { let k = cost(g); if k < c { (k, g.0) } else { (c, s) } }).1
}

/// the start onto which a note's end goes, its full value: of the starts after the note's own (in time
/// order), the first, when the note sounds more than half the way to it; else the one it was held a little
/// over (legato: by a quarter of the note's length to it, an 8th at most)
fn joined(starts: &[i64], s: i64, e: i64) -> Option<i64> {
    let k = starts.partition_point(|&x| x <= s);
    let after = &starts[k..];
    let next = *after.first()?;
    if e <= next { return (2 * (e - s) > next - s).then_some(next) }
    let j = after.partition_point(|&x| x < e);
    after[..j].last().copied().filter(|&x| e - x <= (TPQ / 2).min((x - s) / 4))
}

/// what one note becomes (ticks): its start and end, and its cuts' places
#[derive(Debug, PartialEq)]
pub struct Placed { pub s: i64, pub e: i64, pub cuts: Vec<i64> }

/// a note from s to e (ticks, its cuts at those places) on the plan's grid, `starts` its voice's (after
/// quantizing, in time order)
pub fn place(plan: &Plan, starts: &[i64], s: i64, e: i64, cuts: &[i64]) -> Placed {
    let ns = plan.snap(s);
    let mut ne = joined(starts, ns, e).unwrap_or_else(|| plan.snap(e));
    if ne <= ns { ne = ns + plan.step(ns) }
    let mut cut: Vec<i64> = cuts.iter().map(|&c| plan.snap(c)).filter(|&c| c > ns && c < ne).collect();
    cut.dedup();
    Placed { s: ns, e: ne, cuts: cut }
}

/// what quantizing did: notes written anew; notes left as they're played, further from the grid than the
/// reach; notes kept where they're written, for a marking's sake
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Done { pub moved: usize, pub far: usize, pub kept: usize }

/// why a note stays where it is
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Left { No, Far, Kept }

/// the bars from QN q1 to q2, as the project has them
fn bars(h: &dyn Host, q1: f64, q2: f64) -> Vec<Bar> {
    let mut out = Vec::new();
    let mut q = q1;
    while let Some((num, qs, qe)) = h.qn_measure(q + 1e-9) {
        if qe <= qs || out.len() > 100_000 { break }
        let quarters = h.measure(num - 1).is_none_or(|m| m.3 <= 4);
        out.push(Bar { s: round(qs * TPQ as f64), e: round(qe * TPQ as f64), quarters });
        if qe > q2 { break }
        q = qe;
    }
    out
}

/// the starts (ppq) a take has a custom marking at
fn marked_at(h: &dyn Host, clip: Clip) -> HashSet<i64> {
    get(h, clip, MARKS_KEY).split(|&c| c == b';').filter_map(|t| {
        let n = t.iter().take_while(|c| c.is_ascii_digit() || matches!(c, b'-' | b'.')).count();
        tonumber(&t[..n]).map(|x| round(x.f()))
    }).collect()
}

/// The takes' written notes (only_selected: those selected) put on the grid, those no further from it than
/// `reach` (ticks); the MIDI as it is
pub fn quantize(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], only_selected: bool, reach: i64) -> Result<Done, String> {
    let mut done = Done::default();
    for &clip in takes {
        let Some(mut recs) = notes::read_layer(h, clip).filter(|r| !r.is_empty()) else { continue };
        let notes = env.stage(clip).notes.clone();
        let (tol, most) = (notes::tolerance(h, clip), notes::reach(h, clip));
        let rk: Vec<(f64, i64)> = recs.iter().map(|r| (r.s, r.p)).collect();
        let nk: Vec<(f64, i64)> = notes.iter().map(|n| (n.s, layer::kp(n.pitch as i64, n.chan as i64))).collect();
        let mut note_of: Vec<Option<usize>> = vec![None; recs.len()];
        for (k, m) in layer::match_records(&rk, &nk, most).into_iter().enumerate() { if let Some(i) = m { note_of[i] = Some(k) } }
        let tick = |ppq: f64| -> Result<i64, String> { Ok(round(qn_of(h, clip, ppq)? * TPQ as f64)) };
        let ppq = |t: i64| -> Result<f64, String> { Ok((ppq_of(h, clip, t as f64 / TPQ as f64)? + 0.5).floor()) };
        let q0 = qn_of(h, clip, 0.0)?;
        // (a 64th, as model.rs's switches are read after a chord's start)
        let after = (ppq_of(h, clip, q0 + 1.0)? - ppq_of(h, clip, q0)?) / 16.0;

        // the written notes there are, in ticks: (start, end, cuts); the grid from their starts
        let mut at = Vec::with_capacity(recs.len());
        for r in &recs { at.push((tick(r.s)?, tick(r.s + r.len)?, r.cuts.iter().flatten().map(|&c| tick(r.s + c)).collect::<Result<Vec<_>, _>>()?)) }
        let (Some(first), Some(last)) = (at.iter().map(|a| a.0).min(), at.iter().map(|a| a.1).max()) else { continue };
        let plan = Plan::new(&bars(h, first as f64 / TPQ as f64, last as f64 / TPQ as f64), &at.iter().map(|a| a.0).collect::<Vec<_>>());

        // each note's new start, or left: too far from the grid or its MIDI note; a switch between, a custom marking
        let lanes: [Vec<f64>; 2] = [false, true].map(|v2| {
            let mut v: Vec<f64> = SWITCHES.iter().flat_map(|&c| lane_cc(h, env, clip, c as i32, v2)).map(|e| e.1).collect();
            v.sort_by(f64::total_cmp);
            v
        });
        let marks = marked_at(h, clip);
        let side = |k: usize| layer::second(notes[k].chan as i64) as usize;
        let mut to: Vec<Option<(i64, Left)>> = vec![None; recs.len()];    // (its new start, whether it's left)
        for (i, r) in recs.iter().enumerate() {
            let Some(k) = note_of[i] else { continue };
            let n = &notes[k];
            if n.muted || (only_selected && !n.sel) { continue }
            let ns = plan.snap(at[i].0);
            let s = ppq(ns)?;
            let (lo, hi) = (r.s.min(s) + after, r.s.max(s) + after);
            let left = if s == r.s { Left::No }
                else if (ns - at[i].0).abs() > reach || (s - n.s).abs() > most - 1.0 { Left::Far }
                else if lanes[side(k)].iter().any(|&p| p > lo && p <= hi) || marks.contains(&round(n.s)) || marks.contains(&round(r.s)) { Left::Kept }
                else { Left::No };
            to[i] = Some((ns, left));
        }
        // (a chord together: one of its notes left, all are)
        let mut left_at: HashMap<(usize, i64), Left> = HashMap::new();
        for (i, t) in to.iter().enumerate() {
            let Some((ns, why)) = *t else { continue };
            if why == Left::No { continue }
            let was = left_at.entry((side(note_of[i].unwrap_or(0)), ns)).or_insert(why);
            if why == Left::Far { *was = Left::Far }
        }
        for (i, t) in to.iter_mut().enumerate() {
            if let Some((ns, why)) = t { if *why == Left::No { if let Some(&w) = left_at.get(&(side(note_of[i].unwrap_or(0)), *ns)) { *why = w } } }
        }
        // each voice's starts as they'll be (an end goes onto one near it)
        let mut starts: [Vec<i64>; 2] = [Vec::new(), Vec::new()];
        for (i, a) in at.iter().enumerate() {
            let Some(k) = note_of[i] else { continue };
            starts[side(k)].push(match to[i] { Some((ns, Left::No)) => ns, _ => a.0 });
        }
        for v in &mut starts { v.sort_unstable(); v.dedup() }

        let mut map = staccato_map(h, clip);
        let mut spell = spell_map(h, clip);
        let (stol, mut respelled) = (spell_tolerance(h, clip), false);
        // (to the nearest 32nd, as sync.rs reads a written length)
        let to32 = |x: f64| ((x / tol).round() * tol).max(tol);
        let moved_before = done.moved;
        for i in 0..recs.len() {
            let (Some(k), Some((_, why))) = (note_of[i], to[i]) else { continue };
            match why { Left::Far => { done.far += 1; continue } Left::Kept => { done.kept += 1; continue } Left::No => {} }
            let n = &notes[k];
            let p = place(&plan, &starts[side(k)], at[i].0, at[i].1, &at[i].2);
            let (s, e) = (ppq(p.s)?, ppq(p.e)?);
            let cuts: Vec<f64> = p.cuts.iter().map(|&c| Ok(ppq(c)? - s)).collect::<Result<_, String>>()?;
            let r = &mut recs[i];
            let cuts = (!cuts.is_empty()).then_some(cuts);
            if s == r.s && e - s == r.len && cuts == r.cuts { continue }
            if s != r.s {
                if let (Some(st), Some(old)) = near(&spell, r.s, n.pitch as i64, stol) {
                    spell.retain(|(key, _)| *key != old);
                    spell_set(&mut spell, format!("{}:{}", round(s), n.pitch).into_bytes(), st);
                    respelled = true;
                }
            }
            (r.s, r.len, r.cuts) = (s, e - s, cuts);
            // (what it plays now: a staccato note its share, as kept; another, its MIDI length)
            let key = note_key(n.s, n.pitch as i64, n.chan as i64);
            let plays = n.e - n.s;
            match map.get(&key).copied() {
                Some((_, p)) if (plays - p).abs() < 1.0 => { map.insert(key, (r.len, p)); }
                _ if to32(plays) != to32(r.len) => { map.insert(key, (r.len, plays)); }
                _ => { map.remove(&key); }
            }
            done.moved += 1;
        }
        if done.moved == moved_before { continue }
        if !notes::write_layer(h, clip, &recs) { return Err("edits: a written layer it can't write".into()) }
        written_save(h, env, clip, &WMap { map, lay: None })?;
        if respelled { spell_save(h, env, clip, &spell) }
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    const Q: i64 = TPQ;
    fn four_four(n: i64) -> Vec<Bar> { (0..n).map(|b| Bar { s: b * 4 * Q, e: (b + 1) * 4 * Q, quarters: true }).collect() }

    #[test]
    fn the_reaches() {
        assert_eq!(REACHES.map(|r| r.1), [0, 60, 120, 180, 240], "from on the grid to a 16th, no further than notes.rs's reach");
    }

    #[test]
    fn a_grid_from_each_bar() {
        // (a 3/8 bar, then 4/4: triplets counted from the second bar's start, not from the first's)
        let bars = [Bar { s: 0, e: 3 * Q / 2, quarters: false }, Bar { s: 3 * Q / 2, e: 3 * Q / 2 + 4 * Q, quarters: true }];
        let p = Plan::new(&bars, &[1440, 1440 + 330, 1440 + 650]);
        assert_eq!([p.snap(1440 + 330), p.snap(1440 + 150), p.snap(1440 + 650)], [1440 + 320, 1440, 1440 + 640], "(from the song's start: 1600)");
        assert_eq!(p.snap(1420), 1440, "the bar's end is a line");
        assert_eq!(p.snap(-50), 0, "before the first bar: its start");
    }

    #[test]
    fn auto_straight_or_triplets() {
        // beat 1: 8ths played a little off; beat 2: triplets; beat 3: 16ths; beat 4: 32nds
        let starts = [0, 470, Q + 10, Q + 330, Q + 630, 2 * Q - 5, 2 * Q + 250, 2 * Q + 470, 2 * Q + 730, 3 * Q + 10, 3 * Q + 115, 3 * Q + 245, 3 * Q + 350];
        let p = Plan::new(&four_four(1), &starts);
        assert_eq!(p.wins.iter().map(|w| w.2).collect::<Vec<_>>(), [Q / 4, Q / 3, Q / 4, Q / 8]);
        assert_eq!(starts.map(|t| p.snap(t)), [0, 480, Q, Q + 320, Q + 640, 2 * Q, 2 * Q + 240, 2 * Q + 480, 2 * Q + 720, 3 * Q, 3 * Q + 120, 3 * Q + 240, 3 * Q + 360]);
        // (a beat with no notes, or notes on it only: straight)
        assert_eq!(Plan::new(&four_four(1), &[0, 2 * Q]).wins.iter().map(|w| w.2).collect::<Vec<_>>(), [Q / 4; 4]);
        // (a bar of 8ths: no triplets)
        let six = [Bar { s: 0, e: 3 * Q, quarters: false }];
        assert_eq!(Plan::new(&six, &[0, 470, 975, 1450]).wins, [(0, 3 * Q, Q / 4)]);
    }

    #[test]
    fn a_chord_spread_stays_one() {
        let p = Plan::new(&four_four(1), &[0, 30, 60, Q]);
        assert_eq!([0, 30, 60].map(|t| p.snap(t)), [0; 3], "spread: one start, on the beat");
        assert_eq!(p.wins[0].2, Q / 4);
    }

    #[test]
    fn ends_onto_the_next_start_or_the_grid() {
        let p = Plan::new(&four_four(1), &[]);
        let starts = [0, Q, 2 * Q, 4 * Q];
        assert_eq!(place(&p, &starts, 0, Q - 150, &[]), Placed { s: 0, e: Q, cuts: vec![] }, "played short: to the next start");
        assert_eq!(place(&p, &starts, 0, Q / 2 + 20, &[]), Placed { s: 0, e: Q, cuts: vec![] }, "more than half the way: its full value");
        assert_eq!(place(&p, &starts, 0, Q / 2 - 20, &[]), Placed { s: 0, e: Q / 2, cuts: vec![] }, "less than half: to the grid, a rest after it");
        assert_eq!(place(&p, &starts, 0, Q + 100, &[]), Placed { s: 0, e: Q, cuts: vec![] }, "played over it, legato: to it");
        assert_eq!(place(&p, &starts, 0, 3 * Q + 60, &[]), Placed { s: 0, e: 3 * Q, cuts: vec![] }, "held over others: to the grid");
        assert_eq!(place(&p, &starts, 2 * Q, 3 * Q + 100, &[]), Placed { s: 2 * Q, e: 4 * Q, cuts: vec![] }, "a half note played short");
        assert_eq!(place(&p, &[0, 3 * Q], 15, 40, &[]), Placed { s: 0, e: Q / 4, cuts: vec![] }, "never shorter than a line");
        assert_eq!(place(&p, &starts, 2 * Q + 20, 4 * Q - 30, &[3 * Q - 20]), Placed { s: 2 * Q, e: 4 * Q, cuts: vec![3 * Q] }, "its cuts too");
    }
}
