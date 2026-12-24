//! Repeats (docs/ROADMAP.md 71): repeat barlines, numbered endings, segno, coda, Fine, D.C. and D.S.,
//! written over the bars (layout.rs draws them) and followed in playback. The MIDI is there once: while the
//! host plays with the editor open, it's sent back (or on) at the end of a bar that says so (`Follow`, each
//! frame: frame.rs), in the order `order` works out.
//!
//! Kept with the project (KEY), by bar (0-based), what each one has: "0:start;3:end2,ending1*1;4:ending2*1,ds
//! al coda;...": start and end<times played> (its barlines), ending<passes, joined by +>*<bars> (from this
//! bar), segno and coda (at its start), tocoda, fine, dc and ds, with "al fine" or "al coda" (at its end).

use std::collections::{BTreeMap, HashSet};

use score_host::Host;
use serde_json::{json, Value};

use crate::actions::{int, text};
use crate::desk::Edits;
use crate::layout::MarkRec;
use crate::menus::Item;
use crate::project;
use crate::ribbon::bars_label;
use crate::theory::TPQ;
use crate::undo::PROJECT;

pub const KEY: &str = "repeats";

/// where a D.C. or D.S. goes on to: Fine if there's one, the coda if there's one, whichever is met first
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Until { End, Fine, Coda }
/// a numbered ending: the passes it's played on, how many bars it has
#[derive(Clone, Debug, PartialEq)]
pub struct Ending { pub passes: Vec<u32>, pub bars: usize }
/// what a bar has
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Signs {
    pub start: bool,
    /// the repeat ending with it: how many times it's played in all (0: none)
    pub end: u32,
    pub ending: Option<Ending>,
    pub segno: bool,
    pub coda: bool,
    pub to_coda: bool,
    pub fine: bool,
    /// at its end: back to the segno (else the beginning), until where
    pub jump: Option<(bool, Until)>,
}
/// by bar (0-based), only those that have something
pub type Repeats = BTreeMap<usize, Signs>;

const JUMPS: [(&str, bool, Until, &str); 6] = [("dc", false, Until::End, "D.C."), ("dc al fine", false, Until::Fine, "D.C. al Fine"),
    ("dc al coda", false, Until::Coda, "D.C. al Coda"), ("ds", true, Until::End, "D.S."), ("ds al fine", true, Until::Fine, "D.S. al Fine"),
    ("ds al coda", true, Until::Coda, "D.S. al Coda")];

impl Ending {
    /// what it's called: 1st ending, 1st and 2nd ending
    pub fn label(&self) -> String {
        let nth = |n: &u32| match n { 1 => "1st".to_string(), 2 => "2nd".into(), 3 => "3rd".into(), n => format!("{n}th") };
        format!("{} ending", self.passes.iter().map(nth).collect::<Vec<_>>().join(" and "))
    }
}
impl Signs {
    fn word(&mut self, w: &str) -> Option<()> {
        match w {
            "start" => self.start = true,
            "segno" => self.segno = true,
            "coda" => self.coda = true,
            "tocoda" => self.to_coda = true,
            "fine" => self.fine = true,
            _ => if let Some(j) = JUMPS.iter().find(|j| j.0 == w) { self.jump = Some((j.1, j.2)) }
                 else if let Some(e) = w.strip_prefix("ending") {
                     let (p, n) = e.split_once('*')?;
                     let passes: Vec<u32> = p.split('+').filter_map(|p| p.parse().ok()).filter(|&p| p > 0).collect();
                     self.ending = Some(Ending { passes, bars: n.parse().ok().filter(|&n| n > 0)? }).filter(|e| !e.passes.is_empty());
                 } else { self.end = w.strip_prefix("end")?.parse().ok().filter(|&n: &u32| n >= 2)? }
        }
        Some(())
    }
    fn words(&self) -> Vec<String> {
        let mut out: Vec<String> = [(self.start, "start"), (self.segno, "segno"), (self.coda, "coda"), (self.to_coda, "tocoda"), (self.fine, "fine")]
            .iter().filter(|w| w.0).map(|w| w.1.to_string()).collect();
        if self.end > 0 { out.push(format!("end{}", self.end)) }
        if let Some(e) = &self.ending { out.push(format!("ending{}*{}", e.passes.iter().map(u32::to_string).collect::<Vec<_>>().join("+"), e.bars)) }
        if let Some(j) = self.jump.and_then(|(s, u)| JUMPS.iter().find(|j| (j.1, j.2) == (s, u))) { out.push(j.0.into()) }
        out
    }
    /// what's written over its end: To Coda, Fine, D.S. al Coda, 3x
    pub fn after(&self) -> String { self.after_each().into_iter().map(|e| e.1).collect::<Vec<_>>().join("  ") }
    /// ...each of them: which it is (take_off's), its text
    pub fn after_each(&self) -> Vec<(&'static str, String)> {
        let mut out = Vec::new();
        if self.end > 2 { out.push(("times", format!("{}x", self.end))) }
        if self.to_coda { out.push(("tocoda", "To Coda".into())) }
        if self.fine { out.push(("fine", "Fine".into())) }
        if let Some(j) = self.jump.and_then(|(s, u)| JUMPS.iter().find(|j| (j.1, j.2) == (s, u))) { out.push(("jump", j.3.into())) }
        out
    }
    /// whether anything of it is written over the staff
    pub fn over(&self) -> bool { self.ending.is_some() || self.segno || self.coda || !self.after().is_empty() }
}

pub fn read(text: &[u8]) -> Repeats {
    let mut out = Repeats::new();
    for e in String::from_utf8_lossy(text).split(';') {
        let Some((bar, words)) = e.split_once(':') else { continue };
        let Ok(bar) = bar.parse() else { continue };
        let mut s = Signs::default();
        for w in words.split(',') { s.word(w); }
        if s != Signs::default() { out.insert(bar, s); }
    }
    out
}
pub fn write(list: &Repeats) -> String {
    list.iter().filter(|e| *e.1 != Signs::default()).map(|(m, s)| format!("{m}:{};", s.words().join(","))).collect()
}
pub fn of(h: &dyn Host) -> Repeats { read(&project::text(h, KEY)) }

/// the ending bar m is in: its first bar, it
pub fn ending_at(list: &Repeats, m: usize) -> Option<(usize, &Ending)> {
    list.range(..=m).rev().find_map(|(&b, s)| s.ending.as_ref().map(|e| (b, e))).filter(|(b, e)| m < b + e.bars)
}
/// the bars (1-based) a multi-bar rest can't go past: something is written there
pub fn apart(list: &Repeats) -> HashSet<usize> {
    let mut out = HashSet::new();
    for (&m, s) in list {
        if s.start || s.segno || s.coda || s.ending.is_some() { out.insert(m); }
        if s.end > 0 || !s.after().is_empty() { out.insert(m + 1); }
        if let Some(e) = &s.ending { out.insert(m + e.bars); }
    }
    out
}

/// the bars renumbered: each bar's first and last place now (none: it's gone, and what's there)
pub fn moved(list: &Repeats, first: &dyn Fn(i64) -> Option<i64>, last: &dyn Fn(i64) -> Option<i64>) -> Repeats {
    let mut out = Repeats::new();
    let at = |f: &dyn Fn(i64) -> Option<i64>, m: usize| f(m as i64).and_then(|m| usize::try_from(m).ok());
    for (&m, s) in list {
        if let Some(to) = at(first, m) {
            let e = out.entry(to).or_default();
            (e.start, e.segno, e.coda) = (e.start || s.start, e.segno || s.segno, e.coda || s.coda);
            if let Some(n) = &s.ending { e.ending = Some(Ending { bars: at(last, m + n.bars - 1).map_or(1, |l| (l + 1).saturating_sub(to).max(1)), ..n.clone() }) }
        }
        if let Some(to) = at(last, m) {
            let e = out.entry(to).or_default();
            (e.end, e.to_coda, e.fine, e.jump) = (e.end.max(s.end), e.to_coda || s.to_coda, e.fine || s.fine, e.jump.or(s.jump));
        }
    }
    out.retain(|_, s| *s != Signs::default());
    out
}

/// bars added or removed: each bar's number now (none: it's gone, and what's on it). An ending goes over the bars
/// that are left of it and those put in it
pub fn shifted(list: &Repeats, to: &dyn Fn(usize) -> Option<usize>) -> Repeats {
    let mut out = Repeats::new();
    for (&m, s) in list {
        if let Some(e) = &s.ending {
            let left: Vec<usize> = (m..m + e.bars).filter_map(to).collect();
            if let [a, ..] = left[..] { out.entry(a).or_default().ending = Some(Ending { bars: left[left.len() - 1] + 1 - a, ..e.clone() }) }
        }
        if let Some(to) = to(m) {
            let e = out.entry(to).or_default();
            *e = Signs { ending: e.ending.take(), ..s.clone() };
        }
    }
    out.retain(|_, s| *s != Signs::default());
    out
}

/// the passes of the endings one after another that bar m's is one of
fn passes(list: &Repeats, m: usize) -> u32 {
    let (mut b, mut n) = (m, 0);
    while let Some((s, _)) = b.checked_sub(1).and_then(|b| ending_at(list, b)) { b = s }
    while let Some((s, e)) = ending_at(list, b) { n = n.max(e.passes.iter().copied().max().unwrap_or(0)); b = s + e.bars }
    n
}

/// the bars in the order they're played: runs of them (first, last, 0-based). A repeat isn't taken again
/// after a D.C. or D.S., its last ending played
pub fn order(list: &Repeats, bars: usize) -> Vec<(usize, usize)> {
    let none = Signs::default();
    let mut out: Vec<(usize, usize)> = Vec::new();
    let (mut m, mut from, mut pass, mut back) = (0, 0, 1, None);
    // (bars that send each other back for ever: enough is enough)
    for _ in 0..bars * 16 + 64 {
        if m >= bars { break }
        let s = list.get(&m).unwrap_or(&none);
        // (a repeat starting: its first pass, unless it's what was gone back to)
        if s.start && from != m { from = m; pass = 1 }
        if let Some((b, e)) = ending_at(list, m).filter(|(b, _)| *b == m) {
            let last = passes(list, m);
            if !e.passes.contains(&if back.is_some() { last } else { pass }) { m = b + e.bars; continue }
        }
        match out.last_mut() { Some(r) if r.1 + 1 == m => r.1 = m, _ => out.push((m, m)) }
        let ending = ending_at(list, m);
        let times = if s.end == 0 { 0 } else if ending.is_some() { passes(list, m).max(2) } else { s.end };
        if back.is_none() && pass < times { pass += 1; m = from; continue }
        // (the repeat is over: with its last time, or with its last ending)
        if s.end > 0 || ending.is_some_and(|(b, e)| b + e.bars == m + 1) { from = m + 1; pass = 1 }
        match back {
            None => if let Some((segno, until)) = s.jump {
                back = Some(until);
                m = if segno { list.iter().find(|e| e.1.segno).map_or(0, |e| *e.0) } else { 0 };
                from = m;
                pass = 1;
                continue
            },
            Some(until) => {
                if s.fine && until != Until::Coda { break }
                if s.to_coda && until != Until::Fine {
                    if let Some(&c) = list.iter().find(|e| e.1.coda && *e.0 > m).map(|e| e.0) { back = Some(Until::Fine); m = c; continue }
                }
            }
        }
        m += 1;
    }
    out
}

/// a run of bars as played: from and to in seconds, where its last bar starts
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run { pub from: f64, pub to: f64, pub last: f64 }
/// what a frame does about the playback
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Do {
    Nothing,
    /// to be sent there at the end of this bar
    Ask(f64),
    /// it's there: as it was asked
    There,
    /// sent there now (the bar's end is past)
    Go(f64),
    Stop,
}

/// playback followed: the run being played, where it was a frame ago, whether the host was asked to go on
/// from the next run at the bar's end
#[derive(Clone, Debug, Default)]
pub struct Follow { run: Option<usize>, was: f64, asked: bool }

impl Follow {
    /// playback at `pos` (seconds), of these runs; whole: the last one goes on to the score's end
    fn step(&mut self, runs: &[Run], whole: bool, pos: f64) -> Do {
        let inside = |r: &Run| pos >= r.from - 1e-3 && pos < r.to - 1e-3;
        let was = std::mem::replace(&mut self.was, pos);
        if let (Some(k), true) = (self.run, self.asked) {
            let next = &runs[k + 1];
            // (there: near where it was sent, not only past this run's end)
            if inside(next) && pos < next.from + 0.5 && (pos < was - 1e-3 || !inside(&runs[k])) { self.run = Some(k + 1); self.asked = false; return Do::There }
            if pos >= runs[k].to + 0.1 && was < runs[k].to + 0.1 { self.run = Some(k + 1); self.asked = false; return Do::Go(next.from) }
            if pos >= was - 0.05 && pos <= was + 1.0 { return Do::Nothing }
        }
        // (started, or moved by hand: the first time this bar is played)
        if self.run.is_none_or(|k| k >= runs.len()) || self.asked || pos < was - 0.05 || pos > was + 1.0 {
            self.asked = false;
            self.run = runs.iter().position(inside);
        }
        let Some(k) = self.run else { return Do::Nothing };
        let r = runs[k];
        match runs.get(k + 1) {
            Some(n) if pos >= r.to - 1e-3 => { self.run = Some(k + 1); Do::Go(n.from) }
            Some(n) if pos >= r.last - 1e-3 => Do::Ask(n.from),
            None if !whole && pos >= r.to - 1e-3 => { self.run = None; Do::Stop }
            _ => Do::Nothing,
        }
    }

    /// a frame's: the host's playback followed through these repeats, over bars starting at these ticks and
    /// as long
    pub fn frame(&mut self, h: &dyn Host, bars: &[(i64, i64)]) {
        let idle = |f: &mut Follow| { if f.asked { h.play_on_done() } f.asked = false; f.run = None };
        if h.play_state().unwrap_or(0) & 7 != 1 { return idle(self) }
        let list = of(h);
        let (Some(pos), false) = (h.play_cursor(), list.is_empty()) else { return idle(self) };
        let at = |t: i64| h.qn_time(t as f64 / TPQ as f64).unwrap_or(0.0);
        let runs = order(&list, bars.len());
        let whole = runs.last().is_none_or(|r| r.1 + 1 >= bars.len());
        let runs: Vec<Run> = runs.iter().map(|r| Run { from: at(bars[r.0].0), to: at(bars[r.1].0 + bars[r.1].1), last: at(bars[r.1].0) }).collect();
        if self.asked && self.run.is_none_or(|k| k + 1 >= runs.len()) { idle(self) }    // (the repeats changed meanwhile)
        let asked = self.asked;
        let mut what = self.step(&runs, whole, pos);
        if asked && !self.asked && what != Do::There { h.play_on_done() }
        if what == Do::There { h.play_on_done(); what = self.step(&runs, whole, pos) }
        match what {
            Do::Ask(t) => self.asked = h.play_on_from(t, true),
            Do::Go(t) => { h.play_on_from(t, false); self.was = t }
            Do::Stop => h.stop(),
            _ => {}
        }
    }
}

/// what the bar's menu has of the repeats, for the bars m1 to m2 (0-based)
pub fn items(h: &dyn Host, m1: i64, m2: i64) -> Item {
    let list = of(h);
    let at = |m: i64| usize::try_from(m).ok().and_then(|m| list.get(&m)).cloned().unwrap_or_default();
    let (a, b) = (at(m1), at(m2));
    let it = |label: String, what: &str, on: bool| Item::act(label, "repeat_sign", json!({ "m1": m1, "m2": m2, "what": what })).when(on);
    let (first, last) = (m1 + 1, m2 + 1);
    let mut out = vec![it(format!("Repeat {}", bars_label(m1, m2)), "both", a.start && b.end > 0),
                       it(format!("Repeat starts at bar {first}"), "start", a.start),
                       it(format!("Repeat ends after bar {last}"), "end", b.end > 0),
                       times(&list, m1, m2),
                       Item::line()];
    let len = (m2 - m1 + 1) as usize;
    for (n, label) in [(1, "1st"), (2, "2nd"), (3, "3rd"), (4, "4th")] {
        out.push(it(format!("{label} ending ({})", bars_label(m1, m2)), &format!("ending{n}"), a.ending == Some(Ending { passes: vec![n], bars: len })));
    }
    out.push(Item::line());
    out.push(it(format!("Segno at bar {first}"), "segno", a.segno));
    out.push(it(format!("Coda at bar {first}"), "coda", a.coda));
    out.push(it(format!("To Coda after bar {last}"), "tocoda", b.to_coda));
    out.push(it(format!("Fine after bar {last}"), "fine", b.fine));
    for (word, segno, until, label) in JUMPS { out.push(it(format!("{label} after bar {last}"), word, b.jump == Some((segno, until)))) }
    out.push(Item::line());
    out.push(it(format!("No repeats or signs on {}", bars_label(m1, m2)), "none", false));
    Item::sub("Repeats", out)
}

/// one of the menu's put on the bars m1 to m2, or taken off when it's there already
fn put(list: &mut Repeats, m1: usize, m2: usize, what: &str) -> Result<(), String> {
    let (a, b) = (list.get(&m1).cloned().unwrap_or_default(), list.get(&m2).cloned().unwrap_or_default());
    match what {
        "both" => {
            let on = !(a.start && b.end > 0);
            list.entry(m1).or_default().start = on;
            list.entry(m2).or_default().end = if on { b.end.max(2) } else { 0 };
        }
        "start" => list.entry(m1).or_default().start = !a.start,
        "end" => list.entry(m2).or_default().end = if b.end > 0 { 0 } else { 2 },
        "segno" | "coda" => {
            // (one of each)
            let of = |s: &mut Signs, on: bool| if what == "segno" { s.segno = on } else { s.coda = on };
            for s in list.values_mut() { of(s, false) }
            of(list.entry(m1).or_default(), !if what == "segno" { a.segno } else { a.coda });
        }
        "tocoda" => list.entry(m2).or_default().to_coda = !b.to_coda,
        "fine" => list.entry(m2).or_default().fine = !b.fine,
        "none" => {
            for s in list.range_mut(m1..=m2) { *s.1 = Signs::default() }
            // (an ending begun before them: up to them)
            for (&m, s) in list.range_mut(..m1) { if let Some(e) = &mut s.ending { e.bars = e.bars.min(m1 - m) } }
        }
        _ => if let Some(j) = JUMPS.iter().find(|j| j.0 == what) {
            let j = Some((j.1, j.2));
            list.entry(m2).or_default().jump = if b.jump == j { None } else { j };
        } else if let Some(n) = what.strip_prefix("ending").and_then(|n| n.parse::<u32>().ok()).filter(|&n| n > 0) {
            let new = Ending { passes: vec![n], bars: m2 - m1 + 1 };
            let on = a.ending.as_ref() != Some(&new);
            // (those it would lie over: gone, or up to it)
            for (&m, s) in list.iter_mut() {
                let Some(e) = &mut s.ending else { continue };
                if m >= m1 && m <= m2 { s.ending = None } else if m < m1 { e.bars = e.bars.min(m1 - m) }
            }
            if on { list.entry(m1).or_default().ending = Some(new) }
            // (an ending followed by another goes back; the last one goes on)
            let end = list.entry(m2).or_default();
            if on && n == 1 { end.end = end.end.max(2) }
            if on && n > 1 {
                let before = m1.checked_sub(1).and_then(|m| ending_at(list, m).map(|_| m));
                if let Some(m) = before { let s = list.entry(m).or_default(); s.end = s.end.max(2) }
            }
        } else if let Some(n) = what.strip_prefix("end").and_then(|n| n.parse::<u32>().ok()).filter(|n| (2..=99).contains(n)) {
            list.entry(m2).or_default().end = n
        } else { return Err(format!("act: no repeat {what:?}")) },
    }
    list.retain(|_, s| *s != Signs::default());
    Ok(())
}

/// one sign taken off bar m, the others left (which: the layout's mark's name). "3x": played twice, as one
/// without a number. Whether it was there
fn take_off(list: &mut Repeats, m: usize, which: &str) -> bool {
    let Some(s) = list.get_mut(&m) else { return false };
    let was = s.clone();
    match which {
        "start" => s.start = false,
        "end" => s.end = 0,
        "times" => s.end = s.end.min(2),
        "ending" => s.ending = None,
        "segno" => s.segno = false,
        "coda" => s.coda = false,
        "tocoda" => s.to_coda = false,
        "fine" => s.fine = false,
        "jump" => s.jump = None,
        _ => {}
    }
    let gone = *s != was;
    list.retain(|_, s| *s != Signs::default());
    gone
}

/// what a sign clicked has of its own in its menu: Delete, how many times it's played
pub fn sign_items(h: &dyn Host, m: &MarkRec) -> Vec<Item> {
    let mut out = vec![Item::act(format!("Delete {}\tDelete", m.label.as_deref().unwrap_or("sign")), "delete_mark", json!({}))];
    let bar = m.bar.unwrap_or(0);
    if matches!(m.name.as_deref(), Some("end" | "times")) { out.push(times(&of(h), bar, bar)) }
    out
}
/// the bars a sign is for: an ending's, else the one it's kept by
pub fn sign_bars(h: &dyn Host, m: &MarkRec) -> (i64, i64) {
    let bar = m.bar.unwrap_or(0);
    let more = if m.name.as_deref() == Some("ending") { of(h).get(&(bar as usize)).and_then(|s| s.ending.as_ref()).map_or(0, |e| e.bars as i64 - 1) } else { 0 };
    (bar, bar + more)
}
fn times(list: &Repeats, m1: i64, m2: i64) -> Item {
    let end = usize::try_from(m2).ok().and_then(|m| list.get(&m)).map_or(0, |s| s.end);
    Item::sub("Times played", (2..=8).map(|n| Item::act(n.to_string(), "repeat_sign", json!({ "m1": m1, "m2": m2, "what": format!("end{n}") })).when(end == n)).collect())
}

impl Edits<'_> {
    /// the repeats' sign selected taken away, one undo step
    pub(crate) fn delete_sign(&mut self, m: &MarkRec) -> bool {
        let mut a = self.desk.act();
        let mut list = of(a.h);
        if !m.bar.and_then(|b| usize::try_from(b).ok()).is_some_and(|b| take_off(&mut list, b, m.name.as_deref().unwrap_or(""))) { return false }
        a.write_one(KEY, write(&list).as_bytes());
        a.step(&format!("delete {}", m.label.as_deref().unwrap_or("repeat")), PROJECT);
        true
    }

    /// repeat_sign (what: one of the menu's, put; m1, m2: none, the bars selected)
    pub(crate) fn repeat_act(&mut self, act: &str, op: &Value) -> Option<Result<bool, String>> {
        if act != "repeat_sign" { return None }
        let mut a = self.desk.act();
        if !a.shown { return Some(Ok(false)) }
        let bars = int(op, "m1").zip(int(op, "m2")).or_else(|| a.passage().map(|r| (r.m1, r.m2)));
        let Some((m1, m2)) = bars.filter(|b| b.0 >= 0 && b.1 >= b.0) else { a.say("Repeats: select bars first."); return Some(Ok(false)) };
        let what = text(op, "what").unwrap_or("");
        let mut list = of(a.h);
        if let Err(e) = put(&mut list, m1 as usize, m2 as usize, what) { return Some(Err(e)) }
        a.write_one(KEY, write(&list).as_bytes());
        a.step("repeats", PROJECT);
        Some(Ok(true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn played(t: &str, bars: usize) -> Vec<(usize, usize)> { order(&read(t.as_bytes()), bars) }

    #[test]
    fn kept_and_read_back() {
        let t = "0:start,segno;3:tocoda,fine,end3,ending1+2*2;5:ds al coda;";
        assert_eq!(write(&read(t.as_bytes())), t);
        assert_eq!(write(&read(b"x:start;2:end1,nope,ending0*3,ending1*0;3:")), "");
        assert_eq!(read(t.as_bytes())[&3].after(), "3x  To Coda  Fine");
    }

    #[test]
    fn the_order_played() {
        assert_eq!(played("", 4), [(0, 3)]);
        assert_eq!(played("1:end2;", 4), [(0, 1), (0, 3)], "no start: from the beginning");
        assert_eq!(played("1:start;2:end3;", 4), [(0, 2), (1, 2), (1, 3)]);
        assert_eq!(played("1:end2;3:end2;", 5), [(0, 1), (0, 3), (2, 4)], "the next one from where the one before ended");
        // (endings: | A | 1. :| 2. |, and three passes with the first ending twice)
        assert_eq!(played("2:ending1*1,end2;3:ending2*1;", 5), [(0, 2), (0, 1), (3, 4)]);
        assert_eq!(played("2:ending1+2*1,end2;3:ending3*1;", 5), [(0, 2), (0, 2), (0, 1), (3, 4)]);
        assert_eq!(played("1:ending1*1,end2;2:ending2*1,end2;3:ending3*1;", 5), [(0, 1), (0, 0), (2, 2), (0, 0), (3, 4)]);
        // (D.C. and D.S.: the repeats taken once, the last ending)
        assert_eq!(played("1:end2;2:fine;4:dc al fine;", 6), [(0, 1), (0, 4), (0, 2)]);
        assert_eq!(played("1:segno;2:tocoda;4:ds al coda;6:coda;", 8), [(0, 4), (1, 2), (6, 7)]);
        assert_eq!(played("1:ending1*1,end2;2:ending2*1;3:dc;", 5), [(0, 1), (0, 0), (2, 3), (0, 0), (2, 4)]);
        assert_eq!(played("1:fine;2:tocoda;", 4), [(0, 3)], "not before a D.C. or D.S.");
        assert_eq!(played("9:dc;", 4), [(0, 3)]);
    }

    #[test]
    fn put_and_taken_off() {
        let mut l = Repeats::new();
        let mut go = |m1, m2, w: &str| { put(&mut l, m1, m2, w).unwrap(); write(&l) };
        assert_eq!(go(0, 3, "both"), "0:start;3:end2;");
        assert_eq!(go(3, 3, "ending1"), "0:start;3:end2,ending1*1;");
        assert_eq!(go(4, 5, "ending2"), "0:start;3:end2,ending1*1;4:ending2*2;");
        assert_eq!(go(5, 5, "ending3"), "0:start;3:end2,ending1*1;4:end2,ending2*1;5:ending3*1;");
        assert_eq!(go(4, 5, "none"), "0:start;3:end2,ending1*1;");
        assert_eq!((go(3, 3, "ending1"), go(0, 3, "both")), ("0:start;3:end2;".into(), "".into()));
        assert_eq!((go(1, 1, "segno"), go(2, 2, "segno"), go(2, 2, "segno")), ("1:segno;".into(), "2:segno;".into(), "".into()));
        assert_eq!((go(1, 4, "ds al fine"), go(1, 4, "ds"), go(1, 4, "end4")), ("4:ds al fine;".into(), "4:ds;".into(), "4:end4,ds;".into()));
        assert!(put(&mut l, 0, 0, "nope").is_err());
    }

    #[test]
    fn one_sign_taken_off() {
        let mut l = read(b"0:start,segno;3:tocoda,end3,ending1*2;");
        let mut go = |m, w: &str| (take_off(&mut l, m, w), write(&l));
        assert_eq!(go(0, "segno"), (true, "0:start;3:tocoda,end3,ending1*2;".into()));
        assert_eq!(go(3, "times"), (true, "0:start;3:tocoda,end2,ending1*2;".into()));
        assert_eq!(go(3, "ending"), (true, "0:start;3:tocoda,end2;".into()));
        assert_eq!((go(3, "fine").0, go(2, "end").0, go(3, "nope").0), (false, false, false));
        assert_eq!((go(3, "end").1, go(0, "start").1, go(3, "tocoda").1), ("0:start;3:tocoda;".into(), "3:tocoda;".into(), "".into()));
        assert_eq!(Ending { passes: vec![1, 2, 4], bars: 1 }.label(), "1st and 2nd and 4th ending");
    }

    #[test]
    fn renumbered_with_the_bars() {
        // bars 3 to 5 (0-based 2 to 4) made one
        let l = moved(&read(b"2:start;3:segno;4:end2;5:ending1*2;7:fine;"), &|m| if m < 3 { Some(m) } else if m < 5 { None } else { Some(m - 2) },
                      &|m| if m < 2 { Some(m) } else if m < 4 { None } else { Some(m - 2) });
        assert_eq!(write(&l), "2:start,end2;3:ending1*2;5:fine;");
    }

    #[test]
    fn a_rest_ends_where_something_is_written() {
        let mut l: Vec<usize> = apart(&read(b"2:start;5:end2;8:ending1*2;12:fine;")).into_iter().collect();
        l.sort();
        assert_eq!(l, [2, 6, 8, 10, 13]);
    }

    #[test]
    fn playback_followed() {
        // bars of a second: 0 to 1 twice, then 2 to 3
        let run = |from: f64, to: f64| Run { from, to, last: to - 1.0 };
        let runs = [run(0.0, 2.0), run(0.0, 4.0)];
        let mut f = Follow::default();
        assert_eq!(f.step(&runs, true, 0.0), Do::Nothing);
        assert_eq!(f.step(&runs, true, 1.0), Do::Ask(0.0));
        f.asked = true;
        assert_eq!([f.step(&runs, true, 1.5), f.step(&runs, true, 1.98), f.step(&runs, true, 0.01)], [Do::Nothing, Do::Nothing, Do::There]);
        assert_eq!([f.step(&runs, true, 0.9), f.step(&runs, true, 1.8), f.step(&runs, true, 2.5), f.step(&runs, true, 3.4)], [Do::Nothing; 4]);
        // (not asked in time, or not done: sent there; moved by hand: from there)
        let mut f = Follow::default();
        assert_eq!([f.step(&runs, true, 1.5), f.step(&runs, true, 2.01)], [Do::Ask(0.0), Do::Go(0.0)]);
        let mut f = Follow { run: Some(0), was: 1.9, asked: true };
        assert_eq!([f.step(&runs, true, 2.05), f.step(&runs, true, 2.11)], [Do::Nothing, Do::Go(0.0)]);
        let mut f = Follow { run: Some(1), was: 3.5, asked: false };
        assert_eq!(f.step(&runs, true, 1.2), Do::Ask(0.0));
        // (one bar repeated; Fine before the score's end)
        let mut f = Follow { run: Some(0), was: 0.9, asked: true };
        assert_eq!(f.step(&[run(0.0, 1.0), run(0.0, 1.0)], false, 0.02), Do::There);
        assert_eq!([f.step(&[run(0.0, 1.0), run(0.0, 1.0)], false, 0.9), f.step(&[run(0.0, 1.0), run(0.0, 1.0)], false, 1.0)], [Do::Nothing, Do::Stop]);
    }
}
