//! The retimers (edit.lua's third group, its first part: docs/HOSTS.md, phase 4): what an undo
//! step's end does to the takes whose notes changed, and what the slur, ornament and let-ring edits
//! call. `retime_slurs`: every slur written as the editor writes it (legato on a few ms before its
//! first note; inside it each note played a little into the next; its last notes released a little
//! before an unslurred note after it), the joins and releases made before taken off first.
//! `retime_ornaments`: every ornament played again from its notes (the notes played for them made
//! again; a trill line's chords trilled). `retime_rings`: the notes under let ring sounding on.
//!
//! As the Lua's, call by call: the notes from the stage, the CCs through the `Env`, the written
//! maps loaded once and saved at the end, the Lua's sorts (`lua_sort`), its keys (a slur's notes
//! keyed without their channel, as the Lua's table leaves it out).

use super::cc::{before, lane_cc, CC_LEGATO, CC_RING};
use super::*;

/// how far ahead of a slur's first note its legato starts (seconds)
const SLUR_LEAD: f64 = 0.010;
/// how much of a note a slur's overlap may be, at most
const OVERLAP_MAX: f64 = 0.06;
/// how much earlier a slur's last note stops before an unslurred one (seconds), at most this much of it
const SLUR_RELEASE: f64 = 0.020;
const RELEASE_MAX: f64 = 0.25;
/// the notes played for ornaments (P_EXT ScoreEditor.ornnotes: "ppq:pitch" each)
pub const GEN_KEY: &str = "ScoreEditor.ornnotes";

/// what the undo step means notes to be written as (edit.lua's intended[take][key].len), by take
/// (in the takes given) and "ppq:pitch"
pub type Meant = HashMap<usize, HashMap<String, f64>>;

fn qn_time(h: &dyn Host, q: f64) -> Result<f64, String> { h.qn_time(q).ok_or_else(|| "edits: no time".to_string()) }
fn time_qn(h: &dyn Host, t: f64) -> Result<f64, String> { h.time_qn(t).ok_or_else(|| "edits: no QN".to_string()) }

/// slur_start(): where a slur's legato starts for its first note at s (a few ms before it, at most a
/// 128th, after the note before it has started, not before the item)
pub(super) fn slur_start(h: &dyn Host, env: &mut dyn Env, clip: Clip, s: f64) -> Result<f64, String> {
    let t = qn_time(h, qn_of(h, clip, s)?)?;
    let lead = s - ppq_of(h, clip, time_qn(h, t - SLUR_LEAD)?)?;
    let lead = (lead + 0.5).floor().min((theory::TPQ / 32) as f64).max(2.0);
    let mut p = s - lead;
    for n in &env.stage(clip).notes {
        if n.s < s - 0.5 && n.s + 2.0 > p { p = n.s + 2.0 }
    }
    before(h, clip, p.min(s - 1.0) + 1.0)
}

/// release_ticks(): that release in ticks for a note at ppq, written w long
fn release_ticks(h: &dyn Host, clip: Clip, ppq: f64, w: f64) -> Result<f64, String> {
    let t = qn_time(h, qn_of(h, clip, ppq + w)?)?;
    let ticks = (ppq + w) - ppq_of(h, clip, time_qn(h, t - SLUR_RELEASE)?)?;
    Ok((ticks.min(RELEASE_MAX * w) + 0.5).floor())
}

/// N.legato_regions: from each switch on (the first after one off) to the next off (None: on to the end)
fn legato_regions(events: &[(usize, f64, i32)]) -> Vec<(f64, Option<f64>)> {
    let (mut out, mut open) = (Vec::new(), None);
    for &(_, t, v) in events {
        if v != 0 && open.is_none() { open = Some(t) }
        else if v == 0 { if let Some(o) = open.take() { out.push((o, Some(t))) } }
    }
    if let Some(o) = open { out.push((o, None)) }
    out
}

/// a note as retime_slurs reads it (no channel: its key is its pitch's)
#[derive(Clone, Copy)]
struct SN { index: usize, muted: bool, s: f64, e: f64, pitch: i64 }
impl SN {
    fn key(&self) -> String { note_key(self.s, self.pitch, 0) }
    fn sel(&self) -> Sel { Sel { t: 0, index: self.index, s: self.s, e: self.e, pitch: self.pitch, chan: 0, vel: 0, qs: 0.0, qe: 0.0 } }
}

/// what play_into and release share: the take, its notes' lengths, what the step means them to be
struct Slurring<'a> { clip: Clip, timed: bool, tol: f64, meant: Option<&'a HashMap<String, f64>>, lengths: &'a Lengths }
impl Slurring<'_> {
    /// a note's written value: what the undo step means it to be, else as the map has it
    fn written(&self, m: &WMap, n: &SN) -> f64 {
        match self.meant.and_then(|x| x.get(&n.key())) { Some(&len) => len, None => written_of(m, &n.sel()) }
    }
    /// play_into(): the notes starting at `from` that end where the notes at f start, played `secs`
    /// into them (not a repeated pitch, not a staccato note, not one played other than written)
    fn play_into(&self, h: &dyn Host, env: &mut dyn Env, notes: &mut [SN], m: &mut WMap, from: f64, f: f64, secs: f64) -> Result<(), String> {
        if !self.timed { return Ok(()) }
        let at_f: HashSet<i64> = notes.iter().filter(|n| (n.s - f).abs() <= 0.5).map(|n| n.pitch).collect();
        let tf = qn_time(h, qn_of(h, self.clip, f)?)?;
        let ov = ppq_of(h, self.clip, time_qn(h, tf + secs)?)? - f;
        for n in notes.iter_mut() {
            if (n.s - from).abs() <= 0.5 && !n.muted && !at_f.contains(&n.pitch) && self.lengths.at(n.s).is_none() {
                let w = self.written(m, n);
                if (n.s + w - f).abs() <= self.tol && ((n.e - n.s) - w).abs() < 1.0 {
                    let played = (w + ov.min(OVERLAP_MAX * w) + 0.5).floor();
                    env.stage(self.clip).set(n.index, None, None, None, Some(n.s + played), None, None, None, true);
                    n.e = n.s + played;
                    m.map.insert(n.key(), (w, played));
                }
            }
        }
        Ok(())
    }
    /// release(): the notes starting at `from` that end where the note at f starts, released a
    /// little before it
    fn release(&self, h: &dyn Host, env: &mut dyn Env, notes: &mut [SN], m: &mut WMap, from: f64, f: f64) -> Result<(), String> {
        if !self.timed { return Ok(()) }
        for n in notes.iter_mut() {
            if (n.s - from).abs() <= 0.5 && !n.muted && self.lengths.at(n.s).is_none() {
                let w = self.written(m, n);
                if (n.s + w - f).abs() <= self.tol && ((n.e - n.s) - w).abs() < 1.0 {
                    let played = (w - release_ticks(h, self.clip, n.s, w)? + 0.5).floor();
                    env.stage(self.clip).set(n.index, None, None, None, Some(n.s + played), None, None, None, true);
                    n.e = n.s + played;
                    m.map.insert(n.key(), (w, played));
                }
            }
        }
        Ok(())
    }
}

/// a slur of a take: its first and last notes' starts, where its legato goes off (None: on to the
/// end), where it goes on
#[derive(Clone, Copy)]
struct Slur { first: f64, last: f64, t2: Option<f64>, on: f64 }

/// retime_slurs: every slur of the takes (`list`: their places in `takes`) written as the editor
/// writes them; `overlap`: E.slur_overlap (seconds)
pub fn retime_slurs(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], list: &[usize], meant: &Meant, overlap: f64, chan2: bool) -> Result<(), String> {
    let mut maps = WMaps::default();
    for &t in list {
        let clip = takes[t];
        let timed = env.notes_played(clip);
        maps.get(h, env, clip);
        let mut notes: Vec<SN> = env.stage(clip).notes.iter().enumerate()
            .map(|(index, n)| SN { index, muted: n.muted, s: n.s, e: n.e, pitch: n.pitch as i64 }).collect();
        lua_sort(&mut notes, |a, b| a.s < b.s);
        let lengths = Lengths::of(h, env, clip, chan2);
        // (the joins and releases before)
        for n in notes.iter_mut() {
            let Some((w, p)) = maps.get(h, env, clip).map.get(&n.key()).copied() else { continue };
            let released = p < w && lengths.at(n.s).is_none()
                && ((w - p) - release_ticks(h, clip, n.s, w)?).abs() <= 1.0;
            if (p > w || released) && ((n.e - n.s) - p).abs() < 1.0 {
                env.stage(clip).set(n.index, None, None, None, Some(n.s + w), None, None, None, true);
                n.e = n.s + w;
                maps.get(h, env, clip).map.remove(&n.key());
            }
        }
        let events = lane_cc(h, env, clip, CC_LEGATO, chan2);
        let tol = notes::tolerance(h, clip) / 2.0;
        let mut slurs: Vec<Slur> = Vec::new();
        for (t1, t2) in legato_regions(&events) {
            let (mut first, mut last) = (None, 0.0);
            for n in &notes {
                if !n.muted && n.s >= t1 - tol && t2.is_none_or(|x| n.s < x) { first.get_or_insert(n.s); last = n.s }
            }
            if let Some(first) = first { slurs.push(Slur { first, last, t2, on: 0.0 }) }
        }
        if !slurs.is_empty() {
            for ev in events.iter().rev() { env.cc_delete(clip, ev.0) }
            for k in 0..slurs.len() { slurs[k].on = slur_start(h, env, clip, slurs[k].first)? }
            let sl_ctx = Slurring { clip, timed, tol, meant: meant.get(&t), lengths: &lengths };
            for k in 0..slurs.len() {
                let (sl, nxt) = (slurs[k], slurs.get(k + 1).copied());
                let mut off = sl.t2;
                if let Some(nx) = nxt { if off.is_none_or(|o| o >= nx.on) { off = Some(nx.on - 1.0) } }
                // (the note after it, not slurred: its last notes released a little before it)
                if off.is_some() {
                    let mut after: Option<f64> = None;
                    for n in &notes {
                        if !n.muted && n.s > sl.last + 0.5 && after.is_none_or(|a| n.s < a) { after = Some(n.s) }
                    }
                    if let Some(a) = after {
                        if !nxt.is_some_and(|nx| (nx.first - a).abs() <= 0.5) {
                            let m = maps.get(h, env, clip);
                            sl_ctx.release(h, env, &mut notes, m, sl.last, a)?;
                        }
                    }
                }
                env.cc_insert(clip, sl.on, 0, CC_LEGATO, 1);
                if let Some(o) = off { if o > sl.on { env.cc_insert(clip, o, 0, CC_LEGATO, 0) } }
                // (inside it: each note into the next)
                if overlap > 0.0 {
                    let (mut onsets, mut seen) = (Vec::new(), HashSet::new());
                    for n in &notes {
                        if !n.muted && n.s >= sl.first - 0.5 && n.s <= sl.last + 0.5 && seen.insert(round(n.s)) { onsets.push(n.s) }
                    }
                    for i in 1..onsets.len() {
                        let m = maps.get(h, env, clip);
                        sl_ctx.play_into(h, env, &mut notes, m, onsets[i - 1], onsets[i], overlap)?;
                    }
                }
            }
        }
        env.sort(clip);
    }
    maps.save(h, env)
}

/// retime_rings: the notes under let ring (CC103 on) of the takes sounding on, two bars from their
/// start or until their pitch is played again, never shorter than written nor past the item's end
pub fn retime_rings(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], list: &[usize], chan2: bool) -> Result<(), String> {
    let mut maps = WMaps::default();
    for &t in list {
        let clip = takes[t];
        let events = lane_cc(h, env, clip, CC_RING, chan2);
        if events.is_empty() || !env.notes_played(clip) { continue }
        maps.get(h, env, clip);
        // (index, muted, s, e, pitch, chan)
        let mut notes: Vec<(usize, bool, f64, f64, i64, i64)> = env.stage(clip).notes.iter().enumerate()
            .map(|(i, n)| (i, n.muted, n.s, n.e, n.pitch as i64, n.chan as i64)).collect();
        lua_sort(&mut notes, |a, b| a.2 < b.2);
        let lengths = Lengths::of(h, env, clip, chan2);
        let end_q = h.clip_span(clip).ok_or("edits: no item")?.1;
        let item_end = ppq_of(h, clip, end_q)?;
        let mut moved = false;
        for i in 0..notes.len() {
            let (index, muted, s, e, pitch, chan) = notes[i];
            if muted || lane_value(&events, s + 2.0) != 1 || lengths.at(s).is_some() { continue }
            let w = staccato_written(maps.get(h, env, clip), s, e, pitch, chan);
            let qs = qn_of(h, clip, s)?;
            let (_, qm1, qm2) = h.qn_measure(qs).ok_or("edits: no measure")?;
            let mut end = ppq_of(h, clip, qs + 2.0 * (qm2 - qm1))?;
            // (until its pitch is played again)
            if let Some(o) = notes[i + 1..].iter().find(|o| !o.1 && o.4 == pitch && o.2 > s + 0.5) { end = end.min(o.2) }
            let end = (s + w).max(end.min(item_end));
            if end > e + 0.5 {
                env.stage(clip).set(index, None, None, None, Some(end), None, None, None, true);
                notes[i].3 = end;
                maps.get(h, env, clip).map.insert(note_key(s, pitch, chan), (w, end - s));
                moved = true;
            }
        }
        if moved { env.sort(clip) }
    }
    maps.save(h, env)
}

/// an ornament a chord is played with (retime_ornaments' work): a mark's (with the mark, kept when
/// its chord is there), or a chord's under a trill line ("line": its key's neighbour, not kept itself)
struct Work { kind: Vec<u8>, up: Num, down: Num, line: bool, key: Option<Num>, mark: take::Orn }

/// a note of retime_ornaments' (the take's after the played notes went), as it goes
#[derive(Clone, Copy)]
struct ON { index: usize, s: f64, e: f64, chan: i64, pitch: i64, vel: i64, w: f64 }
impl ON {
    fn sel(&self) -> Sel { Sel { t: 0, index: self.index, s: self.s, e: self.e, pitch: self.pitch, chan: self.chan, vel: self.vel, qs: 0.0, qe: 0.0 } }
}

fn int_of(n: Num) -> Result<i64, String> { dfmt(n) }

/// what retime_ornaments plays a chord's ornament with: the take, the notes made (P_EXT ornnotes),
/// the main note, where it starts and ends, a 32nd, its velocity
struct Playing<'a> { clip: Clip, gen: &'a mut Vec<String>, main: ON, s0: f64, e0: f64, u: f64 }
impl Playing<'_> {
    /// note(): a note played for the ornament (not under 2 ticks, nor outside MIDI's pitches)
    fn note(&mut self, env: &mut dyn Env, a: f64, z: f64, q: i64) {
        if z - a < 2.0 || !(0..=127).contains(&q) { return }
        env.insert(self.clip, false, false, a, z, 0, q as i32, self.main.vel as i32, true);
        self.gen.push(format!("{}:{q}", round(a)));
    }
    /// play(): the main note first (a 32nd), then the others, the last to the end
    fn play(&mut self, env: &mut dyn Env, m: &mut WMap, seq: &[i64]) {
        let main = self.main;
        set_played(env, m, self.clip, &main.sel(), main.w, Some((self.u / main.w).min(1.0)));
        let mut t = self.s0 + self.u;
        for (k, &q) in seq.iter().enumerate() {
            let e = if k == seq.len() - 1 { self.e0 } else { self.e0.min(t + self.u) };
            self.note(env, t, e, q);
            t += self.u;
            if t >= self.e0 { break }
        }
    }
}

/// the tremolos a take's instrument plays as repeated notes (its profile's rules), and the strokes there (each
/// voice's lane)
struct Tremolos { rates: Vec<(i64, f64)>, lanes: [Vec<(usize, f64, i32)>; 2] }
impl Tremolos {
    fn of(h: &dyn Host, env: &mut dyn Env, clip: Clip) -> Tremolos {
        let rates = env.repeats(clip);
        let lanes = if rates.is_empty() { Default::default() } else { [false, true].map(|v2| lane_cc(h, env, clip, cc::CC_TREMOLO, v2)) };
        Tremolos { rates, lanes }
    }
    fn any(&self) -> bool { self.lanes.iter().flatten().any(|e| e.2 != 0) }

    /// how far apart (ppq) a tremolo's notes are at s: strokes as the profile's rule has them (none: not repeated)
    fn step(&self, h: &dyn Host, clip: Clip, s: f64, strokes: i64) -> Result<Option<f64>, String> {
        let Some(&(_, rate)) = self.rates.iter().find(|r| r.0 == strokes) else { return Ok(None) };
        let q = qn_of(h, clip, s)?;
        let mut len = if rate > 0.0 { rate } else { 0.125 };
        if rate == 0.0 {
            let t = qn_time(h, q)?;
            for _ in 0..4 { if qn_time(h, q + len)? - t > 1.0 / 13.0 { len /= 2.0 } }
        }
        Ok(Some(ppq_of(h, clip, q + len)? - s))
    }

    /// the chords under them played over and over, the first as the note itself, two in turn for a fingered one;
    /// one whose tremolo's gone (its first repeated note, taken out, started where it ends: was) as written again
    #[allow(clippy::too_many_arguments)]
    fn play(&self, h: &dyn Host, env: &mut dyn Env, clip: Clip, mut notes: Vec<ON>, was: &HashSet<i64>, m: &mut WMap, gen: &mut Vec<String>) -> Result<(), String> {
        for n in notes.iter_mut() {
            n.w = written_of(m, &n.sel());
            if n.e - n.s < n.w - 1.0 && (was.contains(&round(n.e)) || was.contains(&(round(n.e) + 1))) {
                let f = Lengths::of(h, env, clip, layer::second(n.chan as i64)).at(n.s);
                set_played(env, m, clip, &n.sel(), n.w, f);
            }
        }
        if !self.any() { return Ok(()) }
        // n steps over a chord's place (from s, len long): the notes of those that are its own; the first one's the note itself
        let mut repeat = |env: &mut dyn Env, m: &mut WMap, chord: &[ON], s: f64, len: f64, n: i64, mine: &dyn Fn(i64) -> bool| {
            let at = |k: i64| s + (len * k as f64 / n as f64 + 0.5).floor();
            for k in (0..n).filter(|k| mine(*k)) {
                for c in chord {
                    let (a, z) = (at(k), if k == n - 1 { s + len } else { at(k + 1) - 1.0 });
                    if k == 0 && (c.s - s).abs() <= 2.0 { set_played(env, m, clip, &c.sel(), c.w, Some(((z - a) / c.w).min(1.0))); continue }
                    if z - a < 2.0 { continue }
                    env.insert(clip, false, false, a, z, c.chan as i32, c.pitch as i32, c.vel as i32, true);
                    gen.push(format!("{}:{}", round(a), c.pitch));
                }
            }
        };
        for (v, lane) in self.lanes.iter().enumerate() {
            let mut mine: Vec<ON> = notes.iter().filter(|n| layer::second(n.chan as i64) == (v == 1)).copied().collect();
            lua_sort(&mut mine, |a, b| a.s < b.s);
            let mut chords: Vec<Vec<ON>> = Vec::new();
            for n in mine {
                match chords.last_mut().filter(|c| n.s - c[0].s <= 2.0) { Some(c) => c.push(n), None => chords.push(vec![n]) }
            }
            let long = |c: &[ON]| c.iter().fold(0.0f64, |x, n| x.max(n.w));
            let mut i = 0;
            while i < chords.len() {
                let (a, s) = (&chords[i], chords[i][0].s);
                let (len, strokes) = (long(a), lane_value(lane, s + 2.0) as i64);
                i += 1;
                if strokes == 0 { continue }
                let Some(step) = self.step(h, clip, s, if strokes > 3 { strokes - 3 } else { strokes })? else { continue };
                let count = |len: f64| ((len / step + 0.01).floor() as i64).max(1);
                if strokes <= 3 {
                    for c in a { repeat(env, m, &[*c], c.s, c.w, count(c.w), &|_| true) }
                    continue
                }
                // (fingered: to the next chord, straight after it and as long, as the score pairs them)
                let Some(b) = chords.get(i).filter(|b| (long(b) - len).abs() <= 0.25 * len.max(long(b)) && (b[0].s - s - len).abs() <= 0.25 * len) else { continue };
                i += 1;
                // (an odd number of notes over the first chord's place: the second one's own comes in turn)
                let n = count(len);
                let n = if n % 2 == 0 { n - 1 } else { n };
                repeat(env, m, a, s, len, n, &|k| k % 2 == 0);
                repeat(env, m, b, s, len, n, &|k| k % 2 == 1);
                let (s, len) = (b[0].s, long(b));
                repeat(env, m, b, s, len, count(len), &|k| k % 2 == 0);
                repeat(env, m, a, s, len, count(len), &|k| k % 2 == 1);
            }
        }
        Ok(())
    }
}

/// the takes' tremolos played again where their instrument repeats them (all: and every other ornament played); and
/// where it no longer does but notes were played for them (a plugin plays them now: its profile's `tremolo_switch`),
/// those notes taken out, so the tremolo isn't heard twice
pub fn retime_tremolos(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], all: bool) -> Result<Out, String> {
    let list: Vec<usize> = (0..takes.len()).filter(|&t| {
        let played = !get(h, takes[t], GEN_KEY).is_empty();
        (all && played) || !env.repeats(takes[t]).is_empty()
            || (played && [false, true].into_iter().any(|v2| lane_cc(h, env, takes[t], cc::CC_TREMOLO, v2).iter().any(|e| e.2 != 0)))
    }).collect();
    retime_ornaments(h, env, takes, &list)?;
    Ok(Out::default())
}

/// retime_ornaments: every ornament of the takes played again from its notes (in time order: where
/// two chords' notes overlap, the later one's wins)
pub fn retime_ornaments(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], list: &[usize]) -> Result<(), String> {
    for &t in list {
        let clip = takes[t];
        let mut marks = take::orn_entries(&get(h, clip, ORN_KEY));
        let gen_text = get(h, clip, GEN_KEY);
        let gen: HashSet<&[u8]> = gen_text.split(|&c| c == b' ' || (9..=13).contains(&c)).filter(|x| !x.is_empty()).collect();
        let trem = Tremolos::of(h, env, clip);
        if marks.is_empty() && gen.is_empty() && !trem.any() { continue }
        let gen_at: HashSet<i64> = gen.iter().filter_map(|g| std::str::from_utf8(g).ok()?.split(':').next()?.parse().ok()).collect();
        // (the notes played for ornaments go; the main notes as written again)
        let count = env.stage(clip).notes.len();
        for i in (0..count).rev() {
            let n = &env.stage(clip).notes[i];
            if gen.contains(format!("{}:{}", round(n.s), n.pitch).as_bytes()) { env.stage(clip).delete(i); }
        }
        env.sort(clip);
        let mut m = written_map(h, env, clip);
        let mut new_gen: Vec<String> = Vec::new();
        let mut kept: Vec<(take::Key, take::Orn)> = Vec::new();
        let mut all: Vec<ON> = env.stage(clip).notes.iter().enumerate()
            .map(|(index, n)| ON { index, s: n.s, e: n.e, chan: n.chan as i64, pitch: n.pitch as i64, vel: n.vel as i64, w: 0.0 }).collect();
        // (a trill line: each chord starting under it, a 32nd's margin before its end, trilled; being
        // removed ("x" with an end), each one's notes as written again)
        marks.sort_by(|a, b| a.0 .0.f().partial_cmp(&b.0 .0.f()).unwrap_or(std::cmp::Ordering::Equal));
        let mut work: Vec<(f64, Work)> = Vec::new();
        let put = |work: &mut Vec<(f64, Work)>, at: f64, w: Work| match work.iter_mut().find(|(k, _)| *k == at) {
            Some(e) => e.1 = w,
            None => work.push((at, w)),
        };
        for (k, o) in &marks {
            let ppq = k.0.f();
            let line = o.kind == b"tl" || o.kind == b"x";
            match o.e {
                Some(e) if line => {
                    let e = e.f();
                    if o.kind == b"tl" { take::put(&mut kept, k.clone(), Some(o.clone())) }
                    let margin = ppq_of(h, clip, qn_of(h, clip, e)? - 1.0 / 8.0)? - e;
                    let mut starts: Vec<i64> = Vec::new();
                    for n in &all {
                        if n.s >= ppq - 1.0 && n.s < e + margin && !starts.contains(&round(n.s)) { starts.push(round(n.s)) }
                    }
                    for st0 in starts {
                        let kind = if o.kind == b"tl" { b"tr".to_vec() } else { b"x".to_vec() };
                        put(&mut work, st0 as f64, Work { kind, up: o.up, down: o.down, line: true, key: o.k, mark: o.clone() });
                    }
                }
                _ => put(&mut work, ppq, Work { kind: o.kind.clone(), up: o.up, down: o.down, line: false, key: None, mark: o.clone() }),
            }
        }
        work.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        for (ppq, o) in &work {
            let ppq = *ppq;
            let reach = if o.kind == b"ar" { 125.0 } else { 1.0 };
            let mut chord: Vec<usize> = (0..all.len()).filter(|&i| all[i].s >= ppq - 1.0 && all[i].s <= ppq + reach).collect();
            if chord.is_empty() { continue }
            if o.kind != b"x" && !o.line { take::put(&mut kept, take::Key(lua_key(Num::F(ppq))), Some(o.mark.clone())) }
            lua_sort(&mut chord, |&a, &b| all[a].pitch < all[b].pitch);
            for &i in &chord {                                  // (as written first: its start and length)
                let w = written_of(&m, &all[i].sel());
                if (all[i].s - ppq).abs() > 0.5 {
                    env.stage(clip).set(all[i].index, None, None, Some(ppq), Some(ppq + w), None, None, None, true);
                    all[i].s = ppq;
                }
                set_played(env, &mut m, clip, &all[i].sel(), w, None);
                all[i].w = w;
            }
            let main = all[*chord.last().expect("a chord")];     // (the top note carries the ornament)
            let q0 = qn_of(h, clip, ppq)?;
            let u = ppq_of(h, clip, q0 + 1.0 / 8.0)? - ppq;     // (a 32nd)
            let (s0, e0, p) = (ppq, ppq + main.w, main.pitch);
            let mut pl = Playing { clip, gen: &mut new_gen, main, s0, e0, u };
            match o.kind.as_slice() {
                b"tr" if main.w > 2.0 * u => {
                    let up = match o.key {
                        Some(k) => (pitch_after_steps(p, 1, int_of(k)?) - p).clamp(1, 3),   // (under a trill line: this note's own neighbour)
                        None => int_of(o.up)?,
                    };
                    let (mut seq, mut k) = (Vec::new(), 0);
                    while s0 + u * (k as f64 + 2.0) <= e0 { seq.push(if k % 2 == 0 { p + up } else { p }); k += 1 }
                    pl.play(env, &mut m, &seq);
                }
                b"mo" if main.w > 2.0 * u => pl.play(env, &mut m, &[p + int_of(o.up)?, p]),
                b"ml" if main.w > 2.0 * u => pl.play(env, &mut m, &[p - int_of(o.down)?, p]),
                b"tu" if main.w > 4.0 * u => { let (up, down) = (int_of(o.up)?, int_of(o.down)?); pl.play(env, &mut m, &[p + up, p, p - down, p]) }
                b"ar" if chord.len() > 1 => {                    // (bottom to top, a little apart: within a 32nd)
                    let step = (110.0 / (chord.len() - 1) as f64).min(60.0);
                    for (k, &i) in chord.iter().enumerate() {
                        let ns = ppq + (k as f64 * step + 0.5).floor();
                        if ns != ppq { env.stage(clip).set(all[i].index, None, None, Some(ns), Some(ppq + all[i].w), None, None, None, true); }
                    }
                }
                b"gl" => {                                       // (half its value, then a run to the next note)
                    let mut target: Option<ON> = None;
                    for n in &all {
                        if n.s >= e0 - 2.0 && target.is_none_or(|t| n.s < t.s) && n.s < e0 + 4.0 * u { target = Some(*n) }
                    }
                    if let Some(tg) = target.filter(|tg| tg.pitch != p) {
                        let half = (main.w / 2.0).floor();
                        set_played(env, &mut m, clip, &main.sel(), main.w, Some(half / main.w));
                        let dir = if tg.pitch > p { 1 } else { -1 };
                        let steps = (tg.pitch - p).abs() - 1;
                        let by = ((steps as f64 * 40.0 / (main.w - half).max(1.0)).ceil() as i64).max(1);
                        let mut list2 = Vec::new();
                        let (mut q, last) = (p + dir * by, tg.pitch - dir);
                        while (dir > 0 && q <= last) || (dir < 0 && q >= last) { list2.push(q); q += dir * by }
                        let (mut t, d) = (s0 + half, if list2.is_empty() { 0.0 } else { (main.w - half) / list2.len() as f64 });
                        for q in list2 { pl.note(env, (t + 0.5).floor(), (t + d + 0.5).floor(), q); t += d }
                    }
                }
                _ => {}
            }
        }
        let own: Vec<ON> = all.iter().filter(|n| !work.iter().any(|(p, o)| n.s >= p - 1.0 && n.s <= p + if o.kind == b"ar" { 125.0 } else { 1.0 })).copied().collect();
        trem.play(h, env, clip, own, &gen_at, &mut m, &mut new_gen)?;
        env.sort(clip);
        written_save(h, env, clip, &m)?;
        orn_write(h, clip, &kept)?;
        new_gen.sort();
        h.clip_set(clip, GEN_KEY, &new_gen.join(" "));
    }
    Ok(())
}

/// the retimers an edit calls for, in the undo step's order (`which`: s slurs, o ornaments, r rings)
pub fn retime(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], which: &str, meant: &Meant, overlap: f64, chan2: bool) -> Result<Out, String> {
    let list: Vec<usize> = (0..takes.len()).collect();
    if which.contains('s') { retime_slurs(h, env, takes, &list, meant, overlap, chan2)? }
    if which.contains('o') { retime_ornaments(h, env, takes, &list)? }
    if which.contains('r') { retime_rings(h, env, takes, &list, chan2)? }
    Ok(Out::default())
}

// ---- the slur and ornament edits ----

/// slur_to_next(): one chord selected in a take: the notes of its voice starting where it ends (as
/// written) added to it (S slurs it to the next note); none if a rest is between them
fn slur_to_next(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], g: &mut cc::Group) -> Result<(), String> {
    if g.notes.iter().any(|n| (n.s - g.s).abs() > 0.5) { return Ok(()) }
    let clip = takes[g.t];
    let m = written_map(h, env, clip);
    let mut stop = g.s;
    for n in &g.notes { stop = stop.max(n.s + written_of(&m, n)) }
    let voice2 = voice2_of(h, clip);
    let first = &g.notes[0];
    let mine = voice2(first.s, first.chan, first.pitch);
    let all: Vec<Sel> = env.stage(clip).notes.iter().enumerate().filter(|(_, n)| !n.muted)
        .map(|(index, n)| Sel { t: g.t, index, s: n.s, e: n.e, pitch: n.pitch as i64, chan: n.chan as i64, vel: n.vel as i64, qs: 0.0, qe: 0.0 })
        .collect();
    let (mut nxt, mut found): (Option<f64>, Vec<Sel>) = (None, Vec::new());
    for n in all {
        if n.s > g.s + 0.5 && voice2(n.s, n.chan, n.pitch) == mine {
            if nxt.is_none_or(|x| n.s < x - 0.5) { nxt = Some(n.s); found.clear() }
            if nxt.is_some_and(|x| (n.s - x).abs() <= 0.5) { found.push(n) }
        }
    }
    let Some(nx) = nxt else { return Ok(()) };
    if (nx - stop).abs() > notes::tolerance(h, clip) / 2.0 { return Ok(()) }
    for n in found { g.e = g.e.max(n.e); g.notes.push(n) }
    Ok(())
}

/// E.toggle_slur: a slur over the selection (CC19 from slur_start to before its last note ends, as
/// written; a slur running up to it ended a tick before), or off again where every selected note
/// is slurred already; the slurs timed again
pub fn toggle_slur(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], meant: &Meant, overlap: f64, chan2: bool) -> Result<Out, String> {
    let mut groups = cc::spans(h, env, takes);
    if groups.is_empty() { return Ok(Out::default()) }
    for g in groups.iter_mut() { slur_to_next(h, env, takes, g)? }
    let mut all_on = true;
    for g in &groups {
        let events = lane_cc(h, env, takes[g.t], CC_LEGATO, chan2);
        if g.notes.iter().any(|n| lane_value(&events, n.s + 1.0) == 0) { all_on = false }
    }
    let mut list = Vec::new();
    for g in &groups {
        let clip = takes[g.t];
        let s = slur_start(h, env, clip, g.s)?;
        let m = written_map(h, env, clip);
        let mut stop = g.e;                              // (to the end as written: a slur's last note plays shorter)
        for n in &g.notes { stop = stop.max(n.s + written_of(&m, n)) }
        let mut e = s.max(stop - 1.0);
        // (a slur starting after the selection's last note keeps its start: it stays a slur of its own)
        let last = g.notes.last().map_or(g.s, |n| n.s);
        for ev in lane_cc(h, env, clip, CC_LEGATO, chan2) {
            if ev.2 != 0 && ev.1 > last + 0.5 && ev.1 <= e { e = s.max(ev.1 - 1.0); break }
        }
        if all_on {
            cc::set_cc_range(h, env, clip, CC_LEGATO, s, e, 0, true, chan2);
        } else {
            let into = s > before(h, clip, s)? && lane_value(&lane_cc(h, env, clip, CC_LEGATO, chan2), s - 1.0) != 0;
            cc::set_cc_range(h, env, clip, CC_LEGATO, s, e, 1, true, chan2);
            if into { cc::set_point(h, env, clip, CC_LEGATO, s - 1.0, 0, 0, chan2) }
        }
        if !list.contains(&g.t) { list.push(g.t) }
    }
    retime_slurs(h, env, takes, &list, meant, overlap, chan2)?;
    Ok(Out { off: all_on, ..Out::default() })
}

/// a neighbour as the Lua's table keeps it (an integer where it's whole)
fn neighbour(x: Option<f64>) -> Result<Num, String> {
    x.map(|v| lua_key(Num::F(v))).ok_or_else(|| "edits: an ornament without its neighbour".to_string())
}

/// E.set_ornament: the selected notes' chords given an ornament (kind; None: theirs taken off, its
/// notes as written again), its neighbours per note (none given: 2 and 2); the ornaments played again
pub fn set_ornament(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], kind: Option<&[u8]>, nb: Option<(&PerNote, &PerNote)>) -> Result<Out, String> {
    let notes = selected(h, env, takes);
    if notes.is_empty() { return Ok(Out::default()) }
    let mut maps: Vec<(usize, Vec<(take::Key, take::Orn)>)> = Vec::new();
    for n in &notes {
        let clip = takes[n.t];
        if !maps.iter().any(|(t, _)| *t == n.t) { maps.push((n.t, take::orn_entries(&get(h, clip, ORN_KEY)))) }
        let ppq = take::Key(Num::I(round(written_start(h, env, clip, n))));
        let map = &mut maps.iter_mut().find(|(t, _)| *t == n.t).expect("pushed").1;
        match kind {
            Some(k) => {
                let (up, down) = match nb {
                    Some((u, d)) => (neighbour(u.get(&(n.t, n.index)).copied().flatten())?, neighbour(d.get(&(n.t, n.index)).copied().flatten())?),
                    None => (Num::I(2), Num::I(2)),
                };
                take::put(map, ppq, Some(take::Orn { kind: k.to_vec(), up, down, e: None, k: None }));
            }
            None => if let Some(o) = map.iter_mut().find(|(key, _)| *key == ppq) { o.1.kind = b"x".to_vec() },
        }
    }
    for (t, map) in &maps { orn_write(h, takes[*t], map)? }
    let touched: Vec<usize> = maps.iter().map(|(t, _)| *t).collect();
    retime_ornaments(h, env, takes, &touched)?;
    Ok(Out::default())
}

/// E.remove_ornament_at: the ornaments of the chords at project tick `tick` in the takes (a track's)
/// taken off, their notes as written again
pub fn remove_ornament_at(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], tick: f64) -> Result<Out, String> {
    let mut list = Vec::new();
    for (t, &clip) in takes.iter().enumerate() {
        let mut map = take::orn_entries(&get(h, clip, ORN_KEY));
        let at = ppq_of(h, clip, tick / theory::TPQ as f64)?;
        let mut hit = false;
        for (k, o) in map.iter_mut() {
            if (k.0.f() - at).abs() <= 2.0 { o.kind = b"x".to_vec(); hit = true }
        }
        if hit { orn_write(h, clip, &map)?; list.push(t) }
    }
    retime_ornaments(h, env, takes, &list)?;
    Ok(Out::default())
}

/// E.set_trill_line: a trill with its dotted line over the selected notes of the first one's take
/// (from its start to the last one's end, as written), up and down its neighbours, fifths its key
/// (each chord under it trilled to its own upper neighbour there)
pub fn set_trill_line(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], up: Num, down: Num, fifths: Option<i64>) -> Result<Out, String> {
    let notes = selected(h, env, takes);
    let Some(first) = notes.first() else { return Ok(Out::default()) };
    let (t, clip) = (first.t, takes[first.t]);
    let m = written_map(h, env, clip);
    let s0 = round(written_start(h, env, clip, first));
    let mut e0: Option<f64> = None;
    for n in notes.iter().filter(|n| n.t == t) {
        let x = written_start(h, env, clip, n) + written_of(&m, n);
        e0 = Some(e0.unwrap_or(0.0).max(x));
    }
    let e0 = e0.unwrap_or(0.0);
    let mut map = take::orn_entries(&get(h, clip, ORN_KEY));
    take::put(&mut map, take::Key(Num::I(s0)), Some(take::Orn { kind: b"tl".to_vec(), up, down, e: Some(Num::I(round(e0))), k: fifths.map(Num::I) }));
    orn_write(h, clip, &map)?;
    retime_ornaments(h, env, takes, &[t])?;
    Ok(Out::default())
}

/// as_written(): the notes of a take starting from a to b played their whole written value again
/// (a trill line no longer over them), a staccato note its share
fn as_written(h: &dyn Host, env: &mut dyn Env, clip: Clip, a: f64, b: f64, chan2: bool) -> Result<(), String> {
    let mut m = written_map(h, env, clip);
    let notes: Vec<Sel> = env.stage(clip).notes.iter().enumerate()
        .map(|(index, n)| Sel { t: 0, index, s: n.s, e: n.e, pitch: n.pitch as i64, chan: n.chan as i64, vel: 0, qs: 0.0, qe: 0.0 }).collect();
    let lengths = Lengths::of(h, env, clip, chan2);
    for n in notes.iter().filter(|n| n.s >= a - 1.0 && n.s < b) {
        let w = written_of(&m, n);
        let f = lengths.at(n.s);
        set_played(env, &mut m, clip, n, w, f);
    }
    env.sort(clip);
    written_save(h, env, clip, &m)
}

/// E.set_trill_end: the trill line starting at project tick `tick` in the takes (a track's) made to
/// end at end_tick (in time order, where two start there); the chords no longer under it played as
/// written, the ornaments played again
pub fn set_trill_end(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], tick: f64, end_tick: f64, chan2: bool) -> Result<Out, String> {
    let tpq = theory::TPQ as f64;
    for (t, &clip) in takes.iter().enumerate() {
        let mut map = take::orn_entries(&get(h, clip, ORN_KEY));
        map.sort_by(|a, b| a.0 .0.f().partial_cmp(&b.0 .0.f()).unwrap_or(std::cmp::Ordering::Equal));
        let at = ppq_of(h, clip, tick / tpq)?;
        for i in 0..map.len() {
            let ppq = map[i].0 .0.f();
            if map[i].1.kind != b"tl" || (ppq - at).abs() > 2.0 { continue }
            let e = round(ppq_of(h, clip, end_tick / tpq)?);
            if (e as f64) <= ppq { continue }
            let old = map[i].1.e.ok_or("edits: a trill line without its end")?.f();
            as_written(h, env, clip, ppq, old.max(e as f64) + 1.0, chan2)?;
            map[i].1.e = Some(Num::I(e));
            orn_write(h, clip, &map)?;
            retime_ornaments(h, env, takes, &[t])?;
        }
    }
    Ok(Out::default())
}
