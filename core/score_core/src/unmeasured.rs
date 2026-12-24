//! Unmeasured bars (docs/ROADMAP.md 178): the bars selected made one bar without a time signature, as for
//! a cadenza, its notes where they were; and measured again. The host's bars all have a time signature: an
//! unmeasured one has whatever fits its length (17/4), which the score doesn't show, and writes the one
//! after it out again. Kept with the project (KEY), the time signatures its bars had with it:
//! "start:length:num/den,num/den...;", start and length in quarter notes. One whose bar is no longer that
//! long there (its time signature changed elsewhere) is a bar like any other.

use score_host::Host;
use serde_json::{json, Value};

use crate::actions::int;
use crate::desk::Edits;
use crate::edits::tempo;
use crate::model::Measure;
use crate::project::{self, c_f};
use crate::theory::TPQ;
use crate::track::Num;

pub const KEY: &str = "unmeasured";
/// the most a time signature counts (REAPER's)
const MOST: i64 = 255;

/// an unmeasured bar: its start and length (QN), the time signatures of the bars it was
#[derive(Clone, Debug, PartialEq)]
pub struct Bar { pub start: f64, pub len: f64, pub sigs: Vec<(i64, i64)> }

fn read(text: &[u8]) -> Vec<Bar> {
    String::from_utf8_lossy(text).split(';').filter_map(|e| {
        let mut f = e.split(':');
        let (start, len) = (f.next()?.parse().ok()?, f.next()?.parse().ok()?);
        let sigs = f.next()?.split(',').map(|s| { let (n, d) = s.split_once('/')?; Some((n.parse().ok()?, d.parse().ok().filter(|&d: &i64| d > 0)?)) }).collect::<Option<_>>()?;
        Some(Bar { start, len, sigs })
    }).collect()
}
pub(crate) fn write(list: &[Bar]) -> String {
    list.iter().map(|b| format!("{}:{}:{};", c_f(b.start, 6), c_f(b.len, 6), b.sigs.iter().map(|(n, d)| format!("{n}/{d}")).collect::<Vec<_>>().join(","))).collect()
}
/// those kept (text), each where its place goes (none: gone)
pub(crate) fn shifted(text: &[u8], to: &dyn Fn(f64) -> Option<f64>) -> String {
    write(&read(text).into_iter().filter_map(|b| Some(Bar { start: to(b.start)?, ..b })).collect::<Vec<_>>())
}
fn near(a: f64, b: f64) -> bool { (a - b).abs() < 1e-3 }
fn qn(t: i64) -> f64 { t as f64 / TPQ as f64 }

/// the bars of these (by place, 0-based) that are unmeasured
pub fn among(h: &dyn Host, bars: &[Measure]) -> Vec<usize> {
    let list = read(&project::text(h, KEY));
    if list.is_empty() { return Vec::new() }
    bars.iter().enumerate().filter(|(_, m)| list.iter().any(|b| near(b.start, qn(m.start)) && near(b.len, qn(m.len)))).map(|(i, _)| i).collect()
}
/// the unmeasured bar there is at bar m (0-based)
pub fn at(h: &dyn Host, m: i64) -> Option<Bar> {
    let (s, e, ..) = h.measure(m as i32)?;
    read(&project::text(h, KEY)).into_iter().find(|b| near(b.start, s) && near(b.len, e - s))
}

/// one time signature as long as these together: over the longest beat it can be counted in, a quarter at
/// most unless it's too long for that. None: too long for any
fn together(sigs: &[(i64, i64)]) -> Option<(i64, i64)> {
    let mut den = sigs.iter().map(|s| s.1).max()?;
    let mut num: i64 = sigs.iter().map(|&(n, d)| n * den / d).sum();
    while num % 2 == 0 && den > 1 && (den > 4 || num > MOST) { num /= 2; den /= 2 }
    (num <= MOST).then_some((num, den))
}

/// what's kept by bar moved with the bars, those from bar `from` on by `by` (fewer: what was in the bars
/// gone goes, but for `last`, the first of them, which takes what followed the last of them)
fn moved(m: Num, from: i64, by: i64) -> Option<i64> {
    let m = match project::key(m) { Num::I(v) => v, Num::F(_) => return None };
    if m >= from { Some(m + by) } else if by < 0 && m >= from + by { None } else { Some(m) }
}

impl Edits<'_> {
    /// the key changes, breaks, page holds and repeats of the bars from `from` on (0-based) moved `by` bars
    fn move_bars(&mut self, from: i64, by: i64) {
        if by == 0 { return }
        let mut a = self.desk.act();
        let keys: Vec<Vec<u8>> = project::key_changes(a.h).into_iter()
            .filter_map(|(m, f)| Some(format!("{}:{}", moved(m, from, by)?, project::lua_tostring(f)).into_bytes())).collect();
        // (a break is after its bar: the last bar's is the one bar's now, and back)
        let after = |m: Num| moved(match m { Num::I(v) => Num::I(v + 1), f => f }, from, by).map(|m| Num::I(m - 1));
        let shift = |h: &dyn Host| {
            let breaks: Vec<_> = project::breaks(h).into_iter().filter_map(|(m, k)| Some((after(m)?, k))).collect();
            let holds: Vec<Num> = project::page_holds(h).into_iter().filter_map(after).collect();
            project::set_breaks(h, &breaks, Some(&holds))
        };
        if !project::text(a.h, "keys").is_empty() { a.write_one("keys", &keys.join(&b";"[..])); }
        if !project::text(a.h, "breaks").is_empty() { let w = shift(a.h); a.write(&w); }
        // (the repeats and signs too: a bar's end is the end of the one it's in now)
        let reps = crate::repeats::of(a.h);
        if !reps.is_empty() {
            let reps = crate::repeats::moved(&reps, &|m| moved(Num::I(m), from, by), &|m| moved(Num::I(m + 1), from, by).map(|m| m - 1));
            a.write_one(crate::repeats::KEY, crate::repeats::write(&reps).as_bytes());
        }
        let w = crate::parts::others(a.h, &shift);
        a.write(&w);
    }

    /// the bars m1 to m2 (0-based; none: the ones selected) made one unmeasured bar; one that is already,
    /// alone, measured again
    fn unmeasured(&mut self, op: &Value) -> Result<bool, String> {
        let mut a = self.desk.act();
        if !a.shown { return Ok(false) }
        let given = int(op, "m1").zip(int(op, "m2"));
        let Some((m1, m2)) = given.or_else(|| a.passage().map(|r| (r.m1, r.m2))) else { a.say("Unmeasured: select bars first."); return Ok(false) };
        let was = if m1 == m2 { at(a.h, m1) } else { None };
        let mut list = read(&project::text(a.h, KEY));
        let (q1, ..) = a.h.measure(m1 as i32).ok_or("bars: no time map")?;
        let (_, q2, num, den) = a.h.measure(m2 as i32).ok_or("bars: no time map")?;
        list.retain(|b| b.start < q1 - 1e-3 || b.start > q2 - 1e-3);
        // (the time signatures from q1 to q2 as they'll be)
        let (sigs, name, by) = match &was {
            Some(b) => {
                let mut q = q1;
                let sigs = b.sigs.iter().map(|&(n, d)| { let at = q; q += 4.0 * n as f64 / d as f64; (at, n, d) }).collect();
                (sigs, "measured bars", b.sigs.len() as i64 - 1)
            }
            None => {
                let mut sigs = Vec::new();
                for m in m1..=m2 {
                    // (one unmeasured among them: the bars it was)
                    match at(a.h, m) { Some(b) => sigs.extend(b.sigs), None => { let (_, _, n, d) = a.h.measure(m as i32).ok_or("bars: no time map")?; sigs.push((n as i64, d as i64)) } }
                }
                let Some((n, d)) = together(&sigs) else { a.say("Unmeasured: too many bars for one."); return Ok(false) };
                list.push(Bar { start: q1, len: q2 - q1, sigs });
                (vec![(q1, n, d)], "unmeasured bar", m1 - m2)
            }
        };
        // (the bar after goes on as it was: with the last one's time signature unless it sets its own)
        let after = match &was { Some(b) => b.sigs.last().copied().unwrap_or((4, 4)), None => (num as i64, den as i64) };
        let after = a.h.measure(m2 as i32 + 1).map_or(after, |m| if was.is_some() && (m.2, m.3) == (num, den) { after } else { (m.2 as i64, m.3 as i64) });
        let sigs: Vec<Value> = sigs.iter().map(|&(q, n, d)| json!([q, n, d])).collect();
        self.guarded(|d| d.on_tempo_map_with(name, &mut |d| {
            d.move_bars(m2 + 1, by);
            d.desk.act().write_one(KEY, write(&list).as_bytes());
            Ok(())
        }, &mut |h| tempo::rewrite(h, &json!({ "q": q1, "kind": "signatures", "q1": q1, "q2": q2, "sigs": sigs, "after": [after.0, after.1] }))))?;
        if self.desk.act().passage().is_some() { self.desk.act().ed.passage_bars(m1, m2 + by) }
        Ok(true)
    }

    /// an act of this file's by its name (None: not one of them)
    pub(crate) fn unmeasured_act(&mut self, act: &str, op: &Value) -> Option<Result<bool, String>> { (act == "unmeasured").then(|| self.unmeasured(op)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_and_read_back() {
        let list = vec![Bar { start: 4.0, len: 7.5, sigs: vec![(4, 4), (7, 8)] }, Bar { start: 20.0, len: 4.0, sigs: vec![(4, 4)] }];
        assert_eq!(read(write(&list).as_bytes()), list);
        assert_eq!(read(b"x;4:4;4:4:3/0;"), vec![]);
    }

    #[test]
    fn one_time_signature_for_them_all() {
        assert_eq!([together(&[(4, 4), (7, 8)]), together(&[(4, 4), (3, 4)]), together(&[(6, 8), (6, 8)])], [Some((15, 8)), Some((7, 4)), Some((6, 4))]);
        assert_eq!((together(&[(4, 4); 100]), together(&[(1, 4); 257])), (Some((200, 2)), None));
    }

    #[test]
    fn what_goes_by_bar_goes_along() {
        // bars 2 to 4 (0-based 1 to 3) made one: from bar 4 on two fewer
        assert_eq!([0, 1, 2, 3, 4, 7].map(|m| moved(Num::I(m), 4, -2)), [Some(0), Some(1), None, None, Some(2), Some(5)]);
        assert_eq!([0, 1, 2].map(|m| moved(Num::I(m), 2, 2)), [Some(0), Some(1), Some(4)]);
    }
}
