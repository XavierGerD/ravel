//! Common and cut time: a 4/4 bar's time signature drawn as C, a 2/2 bar's as ¢. The host's time map has
//! only the numbers, so the project keeps which (KEY): "start:common;start:cut;start:plain;", start the
//! bar's place in quarter notes, where the tempo map's marker is (a time signature changed earlier moves
//! both alike). One goes on through the bars after it in the same time signature, up to the next change or
//! an unmeasured bar; "plain" is numbers again where one would go on. One whose bar isn't 4/4 (common) or
//! 2/2 (cut) now is left out.

use score_host::Host;

use crate::model::Measure;
use crate::project::{self, c_f};
use crate::theory::TPQ;

pub const KEY: &str = "time_symbols";

/// a time signature drawn as a symbol
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sym { Common, Cut }

impl Sym {
    pub fn name(self) -> &'static str { match self { Sym::Common => "common", Sym::Cut => "cut" } }
    pub fn of(name: &str) -> Option<Sym> { match name { "common" => Some(Sym::Common), "cut" => Some(Sym::Cut), _ => None } }
    /// the glyph drawn (on the middle line)
    pub fn glyph(self) -> &'static str { match self { Sym::Common => "timeCommon", Sym::Cut => "timeCut" } }
    /// the time signature it stands for
    pub fn sig(self) -> (i64, i64) { match self { Sym::Common => (4, 4), Sym::Cut => (2, 2) } }
    /// how it's typed in the time signature's dialog
    pub fn typed(self) -> &'static str { match self { Sym::Common => "C", Sym::Cut => "C|" } }
}

/// one kept: a bar's place (QN), its symbol (None: numbers)
pub type Entry = (f64, Option<Sym>);

fn read(text: &[u8]) -> Vec<Entry> {
    String::from_utf8_lossy(text).split(';').filter_map(|e| {
        let (q, k) = e.split_once(':')?;
        let sym = match k { "plain" => None, k => Some(Sym::of(k)?) };
        Some((q.parse().ok().filter(|q: &f64| q.is_finite())?, sym))
    }).collect()
}
pub(crate) fn write(list: &[Entry]) -> String {
    let mut list = list.to_vec();
    list.sort_by(|a, b| a.0.total_cmp(&b.0));
    list.iter().map(|(q, s)| format!("{}:{};", c_f(*q, 6), s.map_or("plain", Sym::name))).collect()
}
/// those kept (text), each where its place goes (none: gone)
pub(crate) fn shifted(text: &[u8], to: &dyn Fn(f64) -> Option<f64>) -> String {
    write(&read(text).into_iter().filter_map(|(q, s)| Some((to(q)?, s))).collect::<Vec<_>>())
}
fn near(a: f64, b: f64) -> bool { (a - b).abs() < 1e-3 }
fn qn(t: i64) -> f64 { t as f64 / TPQ as f64 }

/// each bar's symbol (None: numbers, or none shown), these kept, the bars unmeasured (0-based) shown none
pub fn of_bars(list: &[Entry], bars: &[Measure], unmeasured: &[usize]) -> Vec<Option<Sym>> {
    let mut out = Vec::with_capacity(bars.len());
    let mut prev: Option<(i64, i64, Option<Sym>)> = None;
    for (i, m) in bars.iter().enumerate() {
        if unmeasured.contains(&i) { out.push(None); prev = None; continue }
        let carried = prev.filter(|p| (p.0, p.1) == (m.num, m.den)).and_then(|p| p.2);
        let sym = match list.iter().rfind(|e| near(e.0, qn(m.start))).map(|e| e.1) {
            Some(Some(s)) if s.sig() == (m.num, m.den) => Some(s),
            Some(None) => None,
            _ => carried,
        };
        out.push(sym);
        prev = Some((m.num, m.den, sym));
    }
    out
}

/// the project's bars 0 to n - 1 as the host has them
fn host_bars(h: &dyn Host, n: i64) -> Vec<Measure> {
    let tick = |q: f64| (q * TPQ as f64 + 0.5).floor() as i64;
    (0..n).map_while(|i| h.measure(i as i32)).map(|(qs, qe, num, den)| Measure { start: tick(qs), len: tick(qe) - tick(qs), num: num as i64, den: den as i64 }).collect()
}

/// the symbols of these bars, as the project keeps them
pub fn among(h: &dyn Host, bars: &[Measure], unmeasured: &[usize]) -> Vec<Option<Sym>> {
    let list = read(&project::text(h, KEY));
    if list.is_empty() { return vec![None; bars.len()] }
    of_bars(&list, bars, unmeasured)
}

/// bar m's symbol (0-based)
pub fn at(h: &dyn Host, m: i64) -> Option<Sym> {
    let list = read(&project::text(h, KEY));
    if list.is_empty() || m < 0 { return None }
    let bars = host_bars(h, m + 1);
    of_bars(&list, &bars, &crate::unmeasured::among(h, &bars)).get(m as usize).copied().flatten()
}

/// what's kept with bar m (0-based) made num/den, drawn as `sym` (one that isn't that time signature:
/// none): the project's text, None where it stays as it is
pub fn set(h: &dyn Host, m: i64, num: i64, den: i64, sym: Option<Sym>) -> Option<String> {
    let text = project::text(h, KEY);
    let mut list = read(&text);
    let sym = sym.filter(|s| s.sig() == (num, den));
    if list.is_empty() && sym.is_none() { return None }
    let (q, ..) = h.measure(m as i32)?;
    // (what the bar would have from the one before it)
    let bars = host_bars(h, m);
    let before = if m > 0 { of_bars(&list, &bars, &crate::unmeasured::among(h, &bars)) } else { Vec::new() };
    let carried = match (bars.last(), before.last()) {
        (Some(b), Some(&s)) if (b.num, b.den) == (num, den) => s,
        _ => None,
    };
    list.retain(|e| !near(e.0, q));
    if sym != carried { list.push((q, sym)) }
    let out = write(&list);
    (out.as_bytes() != &text[..]).then_some(out)
}

/// the fewest kept for these bars to be drawn with these symbols (an import's)
pub fn entries(bars: &[Measure], syms: &[Option<Sym>]) -> Vec<Entry> {
    let mut out = Vec::new();
    let mut prev: Option<(i64, i64, Option<Sym>)> = None;
    for (m, &s) in bars.iter().zip(syms) {
        let s = s.filter(|s| s.sig() == (m.num, m.den));
        let carried = prev.filter(|p| (p.0, p.1) == (m.num, m.den)).and_then(|p| p.2);
        if s != carried { out.push((qn(m.start), s)) }
        prev = Some((m.num, m.den, s));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bars(sigs: &[(i64, i64)]) -> Vec<Measure> {
        let mut start = 0;
        sigs.iter().map(|&(num, den)| { let m = Measure { start, len: num * 4 * TPQ / den, num, den }; start += m.len; m }).collect()
    }

    #[test]
    fn kept_and_read_back() {
        let list = vec![(0.0, Some(Sym::Common)), (16.0, None), (24.5, Some(Sym::Cut))];
        assert_eq!(read(write(&list).as_bytes()), list);
        assert_eq!(write(&[(8.0, Some(Sym::Cut)), (0.0, Some(Sym::Common))]), "0.000000:common;8.000000:cut;");
        assert_eq!(read(b"x;4:half;nan:cut;:common;4"), vec![]);
    }

    #[test]
    fn one_goes_on_to_the_next_change() {
        let b = bars(&[(4, 4), (4, 4), (3, 4), (4, 4), (2, 2), (2, 2)]);
        let list = [(0.0, Some(Sym::Common)), (15.0, Some(Sym::Cut))];
        let (c, cut) = (Some(Sym::Common), Some(Sym::Cut));
        assert_eq!(of_bars(&list, &b, &[]), [c, c, None, None, cut, cut]);
        // (numbers again at bar 2; an unmeasured bar ends it)
        assert_eq!(of_bars(&[(0.0, c), (4.0, None)], &b, &[]), [c, None, None, None, None, None]);
        assert_eq!(of_bars(&[(0.0, c)], &bars(&[(4, 4), (4, 4), (4, 4)]), &[1]), [c, None, None]);
    }

    #[test]
    fn only_where_the_time_signature_is_its_own() {
        // (the bar 3/4 now, the one after it 4/4: numbers)
        let b = bars(&[(3, 4), (4, 4)]);
        assert_eq!(of_bars(&[(0.0, Some(Sym::Common)), (3.0, Some(Sym::Cut))], &b, &[]), [None, None]);
    }

    #[test]
    fn the_fewest_for_an_import() {
        let b = bars(&[(4, 4), (4, 4), (4, 4), (2, 2), (2, 2)]);
        let (c, cut) = (Some(Sym::Common), Some(Sym::Cut));
        assert_eq!(entries(&b, &[c, c, None, cut, None]), [(0.0, c), (8.0, None), (12.0, cut), (16.0, None)]);
        assert_eq!(entries(&b, &[None, None, None, None, None]), []);
    }

    #[test]
    fn moved_with_the_bars() {
        assert_eq!(shifted(b"4.000000:common;8.000000:plain;", &|q| (q > 5.0).then_some(q + 4.0)), "12.000000:plain;");
    }
}
