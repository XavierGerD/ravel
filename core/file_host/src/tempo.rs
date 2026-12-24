//! The tempo map: tempo and time signature markers kept in seconds, as REAPER keeps them (the core's
//! tempo edits place them so, and put the items back on their beats). A map is made whole at each
//! change; its measures are worked out as they're asked for.

use std::cell::RefCell;

#[derive(Clone, Debug, PartialEq)]
pub struct Marker {
    /// seconds
    pub time: f64,
    /// quarter notes a minute
    pub bpm: f64,
    /// its time signature (0: none set there)
    pub num: i32,
    pub den: i32,
    /// the tempo changes gradually from it to the next
    pub lin: bool,
    /// REAPER's flags, when set
    pub flag: Option<i32>,
}

/// a stretch of one tempo, or of one gradual change (to: when it ends, and the tempo there)
#[derive(Clone, Debug)]
struct Seg { qn: f64, time: f64, bpm: f64, to: Option<(f64, f64)> }
impl Seg {
    fn qn_at(&self, t: f64) -> f64 {
        let dt = t - self.time;
        let bend = self.to.map_or(0.0, |(t1, b1)| (b1 - self.bpm) * dt * dt / (2.0 * (t1 - self.time)));
        self.qn + (self.bpm * dt + bend) / 60.0
    }
    fn time_at(&self, q: f64) -> f64 {
        let dq = (q - self.qn) * 60.0;
        match self.to {
            // (this way round, a change between two tempos nearly the same loses no digits)
            Some((t1, b1)) => {
                let k = (b1 - self.bpm) / (2.0 * (t1 - self.time));
                self.time + 2.0 * dq / (self.bpm + (self.bpm * self.bpm + 4.0 * k * dq).max(0.0).sqrt())
            }
            None => self.time + dq / self.bpm,
        }
    }
    fn bpm_at(&self, t: f64) -> f64 {
        self.to.map_or(self.bpm, |(t1, b1)| self.bpm + (b1 - self.bpm) * (t - self.time) / (t1 - self.time))
    }
}

/// a measure: where it starts and ends (quarter notes), its time signature
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measure { pub qs: f64, pub qe: f64, pub num: i32, pub den: i32 }

#[derive(Clone, Debug)]
pub struct Map {
    pub markers: Vec<Marker>,
    /// each marker's place in quarter notes
    qns: Vec<f64>,
    segs: Vec<Seg>,
    measures: RefCell<Vec<Measure>>,
}
/// the tempo and time signature before any marker
const FIRST: (f64, i32, i32) = (120.0, 4, 4);
/// quarter notes this near are one place (markers are kept in seconds)
const NEAR: f64 = 1e-6;

impl Default for Map { fn default() -> Map { Map::new(Vec::new()) } }

impl Map {
    pub fn new(mut markers: Vec<Marker>) -> Map {
        markers.sort_by(|a, b| a.time.total_cmp(&b.time));
        let mut segs = vec![Seg { qn: 0.0, time: 0.0, bpm: FIRST.0, to: None }];
        let (mut qns, mut lin) = (Vec::with_capacity(markers.len()), false);
        for m in &markers {
            let last = segs.last_mut().expect("the first");
            if lin && m.time > last.time { last.to = Some((m.time, m.bpm)) }
            let qn = last.qn_at(m.time);
            qns.push(qn);
            if (m.time - last.time).abs() < 1e-12 { (last.bpm, last.to) = (m.bpm, None) }
            else { segs.push(Seg { qn, time: m.time, bpm: m.bpm, to: None }) }
            lin = m.lin;
        }
        Map { markers, qns, segs, measures: RefCell::new(Vec::new()) }
    }
    fn seg_time(&self, t: f64) -> &Seg { &self.segs[self.segs.partition_point(|s| s.time <= t + 1e-12).max(1) - 1] }
    fn seg_qn(&self, q: f64) -> &Seg { &self.segs[self.segs.partition_point(|s| s.qn <= q + 1e-12).max(1) - 1] }
    pub fn qn(&self, t: f64) -> f64 { self.seg_time(t).qn_at(t) }
    pub fn time(&self, q: f64) -> f64 { self.seg_qn(q).time_at(q) }
    /// the tempo at a place in quarter notes
    pub fn bpm(&self, q: f64) -> f64 { let s = self.seg_qn(q); s.bpm_at(s.time_at(q)) }
    pub fn marker_qn(&self, i: usize) -> Option<f64> { self.qns.get(i).copied() }

    /// the measures up to the one `done` is true of
    fn walk(&self, done: impl Fn(usize, &Measure) -> bool) -> (usize, Measure) {
        let mut ms = self.measures.borrow_mut();
        let mut i = 0;
        loop {
            if i == ms.len() {
                let (qs, mut num, mut den) = ms.last().map_or((0.0, FIRST.1, FIRST.2), |m| (m.qe, m.num, m.den));
                let sigs = || self.markers.iter().zip(&self.qns).filter(|(m, _)| m.num > 0 && m.den > 0);
                for (m, &q) in sigs() { if (q - qs).abs() < NEAR { (num, den) = (m.num, m.den) } }
                let whole = qs + num as f64 * 4.0 / den as f64;
                // (a time signature inside a measure starts another there)
                let qe = sigs().map(|(_, &q)| q).find(|&q| q > qs + NEAR && q < whole - NEAR).unwrap_or(whole);
                ms.push(Measure { qs, qe, num, den });
            }
            if done(i, &ms[i]) { return (i, ms[i]) }
            i += 1;
        }
    }
    pub fn measure(&self, i: usize) -> Measure { self.walk(|k, _| k == i).1 }
    /// the measure (from 0) a place is in
    pub fn measure_at(&self, q: f64) -> (usize, Measure) {
        // (kept ones: straight to it, not from the first)
        let known = { let ms = self.measures.borrow(); let k = ms.partition_point(|m| m.qe - 1e-9 <= q); ms.get(k).map(|m| (k, *m)) };
        known.unwrap_or_else(|| self.walk(|_, m| q < m.qe - 1e-9))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(time: f64, bpm: f64, num: i32, den: i32, lin: bool) -> Marker { Marker { time, bpm, num, den, lin, flag: None } }

    #[test]
    fn places_both_ways() {
        let m = Map::new(vec![at(0.0, 60.0, 3, 4, false), at(3.0, 120.0, 0, 0, true), at(5.0, 60.0, 0, 0, false)]);
        assert_eq!((m.qn(3.0), m.qn(5.0), m.qn(6.0)), (3.0, 6.0, 7.0), "a gradual change: its mean tempo");
        for q in [-1.0, 0.0, 1.5, 3.0, 4.2, 5.999, 6.0, 9.0] { assert!((m.qn(m.time(q)) - q).abs() < 1e-9, "{q}") }
        assert!((m.bpm(4.75) - 90.0).abs() < 1e-9, "half way in time");
        assert_eq!(m.measure(1), Measure { qs: 3.0, qe: 6.0, num: 3, den: 4 });
        assert_eq!((m.measure_at(6.5).0, m.measure_at(0.0).0), (2, 0));
    }

    #[test]
    fn a_time_signature_inside_a_measure() {
        let m = Map::new(vec![at(0.0, 120.0, 4, 4, false), at(3.0, 120.0, 6, 8, false)]);
        let all: Vec<_> = (0..3).map(|i| { let x = m.measure(i); (x.qs, x.qe, x.num) }).collect();
        assert_eq!(all, [(0.0, 4.0, 4), (4.0, 6.0, 4), (6.0, 9.0, 6)]);
    }
}
