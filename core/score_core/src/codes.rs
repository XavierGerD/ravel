//! The notation lanes' own codes: which controller and value stands for which marking (once np.lua; profiles/codes.json is
//! the same as a profile). What an instrument's MIDI gets is its profile's to say.

pub const CC_DYNAMICS: i64 = 11;
pub const CC_LENGTH: i64 = 15;   // (3 staccato, 4 staccatissimo)
pub const CC_LEGATO: i64 = 19;
pub const CC_TENUTO: i64 = 24;
pub const CC_ACCENT: i64 = 25;   // (8 accent, 9 marcato)
pub const CC_PEDAL: i64 = 64;
pub const CC_TREMOLO: i64 = 102;
pub const CC_RING: i64 = 103;   // (the editor's let ring: 1 = on)

/// a CC event: tick, value, REAPER's shape (0: square); repeated: a marking written again on
/// purpose (the take's mark_repeats), shown though its value doesn't change
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct Cc {
    pub t: i64,
    pub v: i64,
    #[serde(default)]
    pub shape: i64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub repeated: bool,
}

const DYNAMICS: [(&str, i64); 8] = [("ppp", 16), ("pp", 33), ("p", 49), ("mp", 64), ("mf", 80), ("f", 96), ("ff", 112), ("fff", 127)];

pub fn nearest_dynamic(v: i64) -> &'static str {
    let mut best = (0, i64::MAX);
    for (i, d) in DYNAMICS.iter().enumerate() {
        let dist = (d.1 - v).abs();
        if dist < best.1 { best = (i, dist) }
    }
    DYNAMICS[best.0].0
}
fn implied_value(v: i64) -> i64 { if v < 127 { v + 1 } else { v - 1 } }
pub fn is_implied(v: i64) -> bool { DYNAMICS.iter().any(|d| v == implied_value(d.1)) }

/// the articulations of the CC15, 24, 25 states at a note
pub fn articulations(len: i64, ten: i64, acc: i64) -> Vec<String> {
    let mut out = Vec::new();
    if len == 3 { out.push("staccato".into()) } else if len == 4 { out.push("staccatissimo".into()) }
    if ten != 0 { out.push("tenuto".into()) }
    if acc == 8 { out.push("accent".into()) } else if acc == 9 { out.push("marcato".into()) }
    out
}

fn tech_text(cc: i64, v: i64) -> Option<&'static str> {
    Some(match (cc, v) {
        (18, 12) => "pizz.", (18, 14) => "snap pizz.", (18, 15) => "col legno", (18, 16) => "harm.",
        (18, 17) => "flz.", (18, 19) => "sul tasto", (18, 70) => "sul pont.",
        (16, 50) => "straight mute", (16, 51) => "cup mute", (16, 52) => "bucket mute", (16, 53) => "harmon mute",
        (16, 54) => "plunger", (16, 55) => "con sord.",
        (20, 5) => "vib.", (20, 6) => "senza vib.", (20, 18) => "molto vib.",
        (111, 1) => "port.", (103, 1) => "let ring",
        _ => return None,
    })
}

/// the text shown when CC `cc` goes from `prev` to `value`
pub fn technique_text(cc: i64, prev: i64, value: i64, repeated: bool) -> Option<&'static str> {
    if value == prev && !repeated { return None }
    if value != 0 { return tech_text(cc, value) }
    match cc {
        18 => Some(if prev == 12 || prev == 14 || prev == 15 { "arco" } else { "ord." }),
        16 => Some(if prev == 55 { "senza sord." } else { "open" }),
        20 => Some("ord."),
        CC_RING => Some("ord."),
        _ => None,
    }
}

/// a reader for one CC lane asked at increasing times: the value at t (events up to `tol` ticks
/// after it count)
pub struct Cursor<'a> {
    events: Option<&'a [Cc]>,
    i: usize,
    v: i64,
}
impl<'a> Cursor<'a> {
    pub fn new(events: Option<&'a [Cc]>) -> Self { Cursor { events, i: 0, v: 0 } }
    pub fn at(&mut self, t: i64, tol: i64) -> i64 {
        let Some(ev) = self.events else { return 0 };
        let limit = t + tol;
        while self.i < ev.len() && ev[self.i].t <= limit {
            self.v = ev[self.i].v;
            self.i += 1;
        }
        self.v
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Mark { pub t: i64, pub text: String }
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Pin { pub t1: i64, pub t2: i64, pub dir: i64 }
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Region {
    pub t1: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub t2: Option<i64>,
}

/// dynamics from a CC lane: the markings, the hairpins
pub fn dynamics(events: &[Cc], tpq: i64) -> (Vec<Mark>, Vec<Pin>) {
    let (mut marks, mut pins) = (Vec::new(), Vec::new());
    let n = events.len();
    let mut last_name: Option<&str> = None;
    // (repeated: written again on purpose, shown though the level is the same, or a hairpin's end)
    let mark = |t: i64, v: i64, repeated: bool, marks: &mut Vec<Mark>, last_name: &mut Option<&str>| {
        if is_implied(v) && !repeated { return }
        let name = nearest_dynamic(v);
        if Some(name) != *last_name || repeated {
            marks.push(Mark { t, text: name.into() });
            *last_name = Some(name);
        }
    };
    let close = tpq / 2;
    // (fp: full at once, held a moment (at most a 64th), then down to p half a beat later: one marking)
    let limit = tpq / 16;
    let is_fp = |i: usize| i + 2 < n && {
        let (e, hold, end) = (events[i], events[i + 1], events[i + 2]);
        e.shape == 0 && hold.v == e.v && e.v == 127 && hold.shape == 1 && end.shape == 0 && nearest_dynamic(end.v) == "p"
            && hold.t > e.t && hold.t - e.t <= limit && ((end.t - e.t) - close).abs() <= limit + 1
    };
    // (a ramp starting where the last one ended, its way back: a crescendo then a diminuendo on one
    // point, or the other way round; that point already marked as the last one's end)
    let starts_ramp = |k: usize| k + 1 < n && events[k].shape != 0 && (events[k + 1].v - events[k].v).abs() >= 8;
    let mut i = 0;
    let mut pivot = false;
    while i < n {
        let e = events[i];
        if !pivot && is_fp(i) {
            marks.push(Mark { t: e.t, text: "fp".into() });
            last_name = Some("p");
            i += 3;
            continue;
        }
        let mut j = i;
        if starts_ramp(i) {
            j = i + 1;
            let dir = if events[i + 1].v > e.v { 1 } else { -1 };
            while j + 1 < n && events[j].shape != 0 && (events[j + 1].v - events[j].v) * dir > 0 { j += 1 }
        } else {
            let mut dir = 0;
            let mut k = i;
            while k + 1 < n && events[k + 1].t - events[k].t <= close {
                let d = events[k + 1].v - events[k].v;
                if d == 0 { break }
                let s = if d > 0 { 1 } else { -1 };
                if dir != 0 && s != dir { break }
                dir = s;
                k += 1;
            }
            if k - i >= 2 && (events[k].v - e.v).abs() >= 12 { j = k }
        }
        if j > i {
            if !pivot { mark(e.t, e.v, e.repeated, &mut marks, &mut last_name) }
            pins.push(Pin { t1: e.t, t2: events[j].t, dir: if events[j].v > e.v { 1 } else { -1 } });
            mark(events[j].t, events[j].v, false, &mut marks, &mut last_name);
            pivot = starts_ramp(j);
            i = if pivot { j } else { j + 1 };
        } else {
            mark(e.t, e.v, e.repeated, &mut marks, &mut last_name);
            pivot = false;
            i += 1;
        }
    }
    (marks, pins)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cc(t: i64, v: i64, shape: i64) -> Cc { Cc { t, v, shape, repeated: false } }
    fn texts(marks: &[Mark]) -> Vec<(i64, &str)> { marks.iter().map(|m| (m.t, m.text.as_str())).collect() }

    #[test]
    fn a_repeated_marking_and_fp_as_np_lua_reads_them() {
        // (the same f again at 1919, written on purpose: shown again; not, unmarked)
        let again = Cc { repeated: true, ..cc(1919, 96, 0) };
        assert_eq!(texts(&dynamics(&[cc(0, 96, 0), again], 960).0), [(0, "f"), (1919, "f")]);
        assert_eq!(texts(&dynamics(&[cc(0, 96, 0), cc(1919, 96, 0)], 960).0), [(0, "f")]);
        // (fp: 127, held a moment, down to p half a beat later: one marking, the p after it not shown)
        let fp = [cc(1919, 127, 0), cc(1938, 127, 1), cc(2400, 49, 0), cc(3839, 49, 0)];
        assert_eq!(texts(&dynamics(&fp, 960).0), [(1919, "fp")]);
        assert_eq!(nearest_dynamic(127), "fff");
        // (a technique the same again: shown only when repeated)
        assert_eq!(technique_text(18, 12, 12, false), None);
        assert_eq!(technique_text(18, 12, 12, true), Some("pizz."));
    }

    #[test]
    fn a_crescendo_then_a_diminuendo_on_one_point() {
        // pp, < to mf on beat 3 of a held note, > back to pp at the next bar
        let (marks, pins) = dynamics(&[cc(0, 33, 1), cc(1920, 80, 1), cc(3840, 33, 0)], 960);
        assert_eq!(texts(&marks), vec![(0, "pp"), (1920, "mf"), (3840, "pp")]);
        assert_eq!(pins, vec![Pin { t1: 0, t2: 1920, dir: 1 }, Pin { t1: 1920, t2: 3840, dir: -1 }]);
        // and the other way round, the second ending on an implied level (no marking there)
        let (marks, pins) = dynamics(&[cc(0, 96, 1), cc(960, 49, 1), cc(1920, 81, 0)], 960);
        assert_eq!(texts(&marks), vec![(0, "f"), (960, "p")]);
        assert_eq!(pins, vec![Pin { t1: 0, t2: 960, dir: -1 }, Pin { t1: 960, t2: 1920, dir: 1 }]);
    }

    #[test]
    fn a_ramp_ending_on_a_flat_point_is_one_hairpin() {
        // (a shaped end whose next point is the same level, or a few steps off: no second hairpin)
        let (marks, pins) = dynamics(&[cc(0, 33, 1), cc(960, 80, 1), cc(1920, 80, 0)], 960);
        assert_eq!(texts(&marks), vec![(0, "pp"), (960, "mf")]);
        assert_eq!(pins, vec![Pin { t1: 0, t2: 960, dir: 1 }]);
        let (_, pins) = dynamics(&[cc(0, 33, 1), cc(960, 80, 1), cc(1920, 76, 0)], 960);
        assert_eq!(pins, vec![Pin { t1: 0, t2: 960, dir: 1 }]);
    }
}

fn regions(events: Option<&[Cc]>, on: impl Fn(i64) -> bool) -> Vec<Region> {
    let (mut out, mut open) = (Vec::new(), None);
    for e in events.unwrap_or(&[]) {
        if on(e.v) && open.is_none() { open = Some(e.t) }
        else if !on(e.v) && open.is_some() { out.push(Region { t1: open.unwrap(), t2: Some(e.t) }); open = None }
    }
    if let Some(t1) = open { out.push(Region { t1, t2: None }) }
    out
}
/// sustain pedal regions from CC64
pub fn pedal_regions(events: Option<&[Cc]>) -> Vec<Region> { regions(events, |v| v >= 64) }
/// legato regions from CC19
pub fn legato_regions(events: Option<&[Cc]>) -> Vec<Region> { regions(events, |v| v != 0) }

// ---- dynamics by name, marking repeats, a lane's value (np.lua's N.dynamic_value, N.mark_repeats,
// N.mark_repeat_at, N.mark_repeats_string, N.value_at: docs/HOSTS.md phase 1; the Lua's callers
// still use the Lua's) ----

/// the CC value written for a dynamic marking ("mf": 80); None for one not in the table
pub fn dynamic_value(name: &str) -> Option<i64> { DYNAMICS.iter().find(|d| d.0 == name).map(|d| d.1) }

/// a CC switch written again on purpose (a marking repeated: kept as it is), at a ppq
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct Repeat {
    pub cc: f64,
    /// None: the text there wasn't a number (the Lua's tonumber gave nil)
    pub ppq: Option<f64>,
}

/// the repeats in a take's text ("15:960.000 24:1920.000"), as the Lua's pattern finds them:
/// `(%d+):([%d%.%-]+)`, anywhere, each match taken whole and the search going on after it
pub fn mark_repeats(text: &str) -> Vec<Repeat> {
    let s = text.as_bytes();
    let num = |c: u8| c.is_ascii_digit() || c == b'.' || c == b'-';
    let mut out = Vec::new();
    let mut i = 0;
    while i < s.len() {
        if s[i].is_ascii_digit() {
            let mut j = i;
            while j < s.len() && s[j].is_ascii_digit() { j += 1 }
            if j + 1 < s.len() && s[j] == b':' && num(s[j + 1]) {
                let mut k = j + 1;
                while k < s.len() && num(s[k]) { k += 1 }
                out.push(Repeat { cc: text[i..j].parse().unwrap_or(f64::NAN), ppq: lua_number(&text[j + 1..k]) });
                i = k;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// a run of digits, dots and minus signs as Lua's tonumber reads it (decimal only: no exponent,
/// no hex, as the pattern allows neither)
fn lua_number(s: &str) -> Option<f64> {
    let body = s.strip_prefix('-').unwrap_or(s);
    if body.is_empty() || body.contains('-') || body.matches('.').count() > 1 || body == "." { return None }
    s.parse().ok()
}

/// whether a CC switch at ppq is one of the repeats (within half a ppq)
pub fn mark_repeat_at(repeats: &[Repeat], cc: f64, ppq: f64) -> bool {
    repeats.iter().any(|r| r.cc == cc && r.ppq.is_some_and(|p| (p - ppq).abs() < 0.5))
}

/// the repeats as the take keeps them, sorted (by CC, then ppq) in place as the Lua sorts them:
/// "cc:ppq" with three decimals, spaces between. Compared as Lua's `<` compares (minus zero equal
/// to zero); equal ones keep their order here, where the Lua's sort leaves it to chance (it only
/// shows between a 0 and a -0 at one CC: "0.000" and "-0.000", read back the same)
pub fn mark_repeats_string(repeats: &mut [Repeat]) -> String {
    use std::cmp::Ordering::Equal;
    let ppq = |r: &Repeat| r.ppq.unwrap_or(f64::NAN);
    repeats.sort_by(|a, b| a.cc.partial_cmp(&b.cc).unwrap_or(Equal).then(ppq(a).partial_cmp(&ppq(b)).unwrap_or(Equal)));
    repeats.iter().map(|r| format!("{}:{}", r.cc as i64, c_fixed3(r.ppq.unwrap_or(0.0)))).collect::<Vec<_>>().join(" ")
}

/// x as C's printf("%.3f") writes it: the exact binary value rounded to three decimals, a tie to
/// the even digit; minus zero as "-0.000"
pub fn c_fixed3(x: f64) -> String {
    format!("{x:.3}")
}

/// a CC lane's value at tick t (0 before its first event); events up to `tol` ticks after t count
/// (switches are often written a hair late)
pub fn value_at(events: Option<&[Cc]>, t: i64, tol: i64) -> i64 {
    let Some(ev) = events else { return 0 };
    let limit = t + tol;
    let mut v = 0;
    for e in ev {
        if e.t > limit { break }
        v = e.v;
    }
    v
}
