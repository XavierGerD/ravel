//! Bars added or removed outside the editor: empty space put in or time taken out in the
//! DAW moves the music, not what the project keeps by bar (the repeats, the keys, the breaks and the
//! rest of the layout), nor by time (the hidden markings here, the clefs, 8va lines, lyrics... in
//! moved_marks.rs). The DAW doesn't say what was done, so the project keeps where the MIDI items were
//! (KEY) once something is kept by bar or by time, and each look at the project (frame.rs) compares: where every
//! track's items are now as one insertion or one removal would have left them, whole bars of it, what's
//! kept by bar moves with the bars. Anything else (an item moved alone, trimmed, added) moves nothing.
//!
//! This isn't an undo step: the DAW's own is there already, and one more after an undo would lose the redo.
//! It's written with the layout's mirror (undo.rs's quiet), so that an undo that has the mirror back has
//! both back; one that has only the items back is an insertion or a removal again, the other way, and
//! what was in bars removed comes back with them (`Move`s, kept while the editor is open).

use std::collections::{HashMap, HashSet};

use score_host::Host;

use crate::actions::Act;
use crate::desk::{Desk, Edits};
use crate::project::{self, text, Writes};
use crate::track::Num;
use crate::{moved_marks, parts, repeats, time_symbols, unmeasured};

pub const KEY: &str = "bar_places";
/// the project's settings kept by bar, or by a bar's place
const BY_BAR: [&str; 11] = ["hidden_marks", "repeats", "keys", "breaks", "bar_widths", "note_space", "line_gaps", "hide_staves", "unmeasured", time_symbols::KEY, parts::LAYOUTS];
/// how near two places are the same (quarter notes)
pub(crate) const NEAR: f64 = 2e-3;
/// the moves remembered, the bars looked at
const MOVES: usize = 50;
const MOST_BARS: i32 = 20_000;

pub(crate) fn near(a: f64, b: f64) -> bool { (a - b).abs() < NEAR }
/// a number as short as it can be, to the ten thousandth
fn short(x: f64) -> String { let x = (x * 1e4).round() / 1e4; format!("{}", if x == 0.0 { 0.0 } else { x }) }

/// where a MIDI item is (quarter notes): from, to, its MIDI's own start (before it, where it was trimmed); its
/// take's id, shortened
#[derive(Clone, Debug, PartialEq)]
struct Place { id: String, s: f64, e: f64, o: f64 }
/// where the project's MIDI items are, by track (its GUID), and its bars' lengths (each, how many of it)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shot { bars: Vec<(f64, i64)>, tracks: Vec<(String, Vec<Place>)> }

fn hashed(id: &str) -> String { format!("{:x}", id.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193))) }

impl Shot {
    /// as it is now (None: the host can't say)
    pub fn of(h: &dyn Host) -> Option<Shot> {
        let mut out = Shot::default();
        let mut end: f64 = 0.0;
        for t in (0..h.track_count()?).filter_map(|i| h.track_at(i)) {
            let mut list = Vec::new();
            for it in h.items(t)? {
                let Some((clip, true)) = it.take else { continue };
                let (s, e) = (h.time_qn(it.pos)?, h.time_qn(it.pos + it.len)?);
                list.push(Place { id: hashed(&h.clip_id(clip).unwrap_or_default()), s, e, o: h.clip_qn(clip, 0.0).unwrap_or(s) });
                end = end.max(e);
            }
            list.sort_by(|a, b| a.s.total_cmp(&b.s));
            if !list.is_empty() { out.tracks.push((h.track_guid(t)?, list)) }
        }
        for i in 0..MOST_BARS {
            let (s, e, ..) = h.measure(i)?;
            match out.bars.last_mut() { Some(b) if near(b.0, e - s) => b.1 += 1, _ => out.bars.push((e - s, 1)) }
            if s >= end { break }
        }
        Some(out)
    }
    /// "4*12,3*8|{track}=id,from,to,start;...|...": start left out where the item has it all
    pub fn write(&self) -> String {
        let mut out = self.bars.iter().map(|(l, n)| format!("{}*{n}", short(*l))).collect::<Vec<_>>().join(",");
        for (id, list) in &self.tracks {
            let list: Vec<String> = list.iter().map(|p| {
                let o = if near(p.o, p.s) { String::new() } else { format!(",{}", short(p.o)) };
                format!("{},{},{}{o}", p.id, short(p.s), short(p.e))
            }).collect();
            out += &format!("|{id}={}", list.join(";"));
        }
        out
    }
    pub fn read(text: &[u8]) -> Option<Shot> {
        let text = std::str::from_utf8(text).ok()?;
        let mut f = text.split('|');
        let bars = f.next()?.split(',').map(|b| { let (l, n) = b.split_once('*')?; Some((l.parse().ok().filter(|&l: &f64| l > 0.0)?, n.parse().ok()?)) }).collect::<Option<_>>()?;
        let tracks = f.map(|t| {
            let (id, list) = t.split_once('=')?;
            let list = list.split(';').map(|p| {
                let mut f = p.split(',');
                let (id, s, e) = (f.next()?.to_string(), f.next()?.parse().ok()?, f.next()?.parse().ok()?);
                Some(Place { id, s, e, o: match f.next() { Some(o) => o.parse().ok()?, None => s } })
            }).collect::<Option<_>>()?;
            Some((id.to_string(), list))
        }).collect::<Option<_>>()?;
        Some(Shot { bars, tracks })
    }

    /// the first bar starting at q or after it: its number (from 0), where it starts
    fn bar_from(&self, q: f64) -> (i64, f64) {
        let (mut m, mut at) = (0, 0.0);
        for (k, &(len, n)) in self.bars.iter().enumerate() {
            let need = (((q - NEAR - at) / len).ceil() as i64).max(0);
            // (past the last one kept: more like it)
            if need < n || k + 1 == self.bars.len() { return (m + need, at + need as f64 * len) }
            m += n;
            at += n as f64 * len;
        }
        (m, at)
    }
    /// the bar starting at q, if one does
    fn bar_at(&self, q: f64) -> Option<i64> { let (m, at) = self.bar_from(q); near(at, q).then_some(m) }
    /// where bar m (one of those kept) starts
    fn start(&self, m: i64) -> f64 {
        let (mut left, mut at) = (m, 0.0);
        for &(len, n) in &self.bars { let k = left.min(n); at += k as f64 * len; left -= k }
        at
    }
    /// where the bar q is in starts
    fn bar_before(&self, q: f64) -> f64 { let (m, at) = self.bar_from(q); if near(at, q) || m == 0 { at } else { self.start((m - 1).min(self.count())) } }
    fn count(&self) -> i64 { self.bars.iter().map(|b| b.1).sum() }
}

/// bars added (by, how long d) or removed (both less than 0) at q: those from `from` on are `by` later; last:
/// how many there were
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Change { pub q: f64, pub d: f64, pub from: i64, pub by: i64, pub last: i64 }
impl Change {
    /// a bar's number now (None: it's gone)
    fn bar(&self, m: i64) -> Option<i64> { if m >= self.from { Some(m + self.by) } else if m >= self.from + self.by { None } else { Some(m) } }
    /// this undone
    pub(crate) fn back(&self) -> Change { Change { q: self.q, d: -self.d, from: self.from + self.by, by: -self.by, last: self.last.saturating_add(self.by) } }
    /// where what ended at q ends now
    pub(crate) fn end(&self, q: f64) -> f64 { if q <= self.q + NEAR { q } else { self.place(q).unwrap_or(self.q) } }
    /// a place now (quarter notes)
    pub(crate) fn place(&self, q: f64) -> Option<f64> {
        if q < self.q - NEAR { Some(q) } else if q >= self.q - self.d.min(0.0) - NEAR { Some(q + self.d) } else { None }
    }
}

/// what's left of an item: from, to, whose it is and where its MIDI starts; whole: it's that item (a piece can be
/// one of its own, but where it's still that item its MIDI starts there)
struct Left<'a> { s: f64, e: f64, id: &'a str, o: f64, whole: bool }
/// a track's items after time put in (d) or taken out (less than 0) at q: one it goes through is cut in two
fn after(list: &[Place], q: f64, d: f64) -> Vec<Left<'_>> {
    let r = q - d.min(0.0);                       // (what's taken out: q to r)
    let mut out = Vec::with_capacity(list.len() + 1);
    for p in list {
        let mut put = |s: f64, e: f64, by: f64, whole: bool| out.push(Left { s: s + by, e: e + by, id: &p.id, o: p.o + by, whole });
        if p.e <= q + NEAR { put(p.s, p.e, 0.0, true); continue }
        if p.s >= r - NEAR { put(p.s, p.e, d, true); continue }
        if p.s < q - NEAR { put(p.s, q, 0.0, false) }
        if p.e > r + NEAR { put(r.max(p.s), p.e, d, false) }
    }
    out.sort_by(|a, b| a.s.total_cmp(&b.s));
    out
}
/// whether the items are these (sure: each piece's MIDI starting where it should, too)
fn same(is: &[Place], meant: &[Left], sure: bool) -> bool {
    is.len() == meant.len() && is.iter().zip(meant).all(|(p, m)| near(p.s, m.s) && near(p.e, m.e) && (near(p.o, m.o) || !sure && p.id != m.id) && (p.id == m.id || !m.whole))
}

/// what made the items go from there (was) to where they are (now)
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Found { /** neither one insertion nor one removal */ Nothing, /** one, not of whole bars */ Part, Bars(Change) }
pub fn found(was: &Shot, now: &Shot) -> Found {
    let on: HashMap<&str, &Vec<Place>> = now.tracks.iter().map(|t| (&t.0[..], &t.1)).collect();
    let pairs: Vec<(&[Place], &[Place])> = was.tracks.iter().filter_map(|t| Some((&t.1[..], &on.get(&t.0[..])?[..]))).collect();
    // (a track new since, or with no item any more, says nothing)
    let (mut ds, mut qs): (Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new());
    let put = |l: &mut Vec<f64>, x: f64| if !l.iter().any(|&y| near(x, y)) { l.push(x) };
    for &(a, b) in &pairs {
        let as_was = |k: usize| matches!((a.get(k), b.get(k)), (Some(x), Some(y)) if x.id == y.id && near(x.s, y.s) && near(x.e, y.e) && near(x.o, y.o));
        let Some(k) = (0..a.len().max(b.len())).find(|&k| !as_was(k)) else { continue };
        // (how far: an item's MIDI elsewhere, or a last piece that wasn't an item before)
        let ids: HashMap<&str, &Place> = a.iter().map(|p| (&p.id[..], p)).collect();
        for p in b { if let Some(w) = ids.get(&p.id[..]) { if !near(p.o, w.o) { put(&mut ds, p.o - w.o) } } }
        if let (Some(x), Some(y)) = (a.last(), b.last()) { if !ids.contains_key(&y.id[..]) && !near(x.e, y.e) { put(&mut ds, y.e - x.e) } }
        for p in a.get(k).into_iter().chain(b.get(k)) { put(&mut qs, p.s); put(&mut qs, p.e) }
        if let Some(p) = k.checked_sub(1).and_then(|k| a.get(k)) { put(&mut qs, p.e) }
    }
    if ds.is_empty() || ds.len() > 8 || qs.len() > 200 { return Found::Nothing }
    for q in qs.clone() { put(&mut qs, was.bar_before(q)) }
    // (in a gap between the items it can be anywhere: as far on as it can, at a bar)
    qs.sort_by(|a, b| b.total_cmp(a));
    let (bars, others): (Vec<f64>, Vec<f64>) = qs.into_iter().filter(|q| *q >= 0.0).partition(|&q| was.bar_at(q).is_some());
    for (sure, &d) in [true, false].into_iter().flat_map(|sure| ds.iter().map(move |d| (sure, d))) {
        let Some(q) = bars.iter().chain(&others).copied().find(|&q| pairs.iter().all(|(a, b)| same(b, &after(a, q, d), sure))) else { continue };
        let (from, at) = was.bar_from(q - d.min(0.0));
        return match now.bar_at(at + d).map(|m| m - from) {
            Some(by) if by != 0 && (by > 0) == (d > 0.0) => Found::Bars(Change { q, d, from, by, last: was.count() }),
            _ => Found::Part,
        }
    }
    Found::Nothing
}

/// whether the project keeps anything by bar or by time
fn any(h: &dyn Host) -> bool { BY_BAR.iter().any(|k| !text(h, k).is_empty()) || moved_marks::any(h) }
fn values(h: &dyn Host) -> Writes { BY_BAR.iter().map(|k| (k.to_string(), text(h, k))).collect() }

/// a view's own layout with its bars moved
fn view(h: &dyn Host, c: &Change) -> Writes {
    let bar = |n: Num| match project::key(n) { Num::I(m) => c.bar(m), Num::F(_) => None };
    // ("bar" or "bar:...", as the hidden staves and the rooms by hand are kept)
    let keyed = |k: &[u8]| {
        let n = k.iter().take_while(|b| b.is_ascii_digit()).count();
        let m = c.bar(std::str::from_utf8(&k[..n]).ok()?.parse().ok()?)?;
        Some([m.to_string().as_bytes(), &k[n..]].concat())
    };
    let mut out = Writes::new();
    if !text(h, "breaks").is_empty() {
        let breaks: Vec<_> = project::breaks(h).into_iter().filter_map(|(m, k)| Some((Num::I(bar(m)?), k))).collect();
        let holds: Vec<_> = project::page_holds(h).into_iter().filter_map(|m| bar(m).map(Num::I)).collect();
        out.extend(project::set_breaks(h, &breaks, Some(&holds)));
    }
    if !text(h, "line_gaps").is_empty() {
        out.extend(project::set_line_gaps(&project::line_gaps(h).into_iter().filter_map(|(k, g)| Some((keyed(&k)?, g))).collect::<Vec<_>>()));
    }
    if !text(h, "hide_staves").is_empty() {
        out.push(("hide_staves".into(), project::hide_staves(h).iter().filter_map(|k| keyed(k)).collect::<Vec<_>>().join(&b" "[..])));
    }
    let widths = text(h, "bar_widths");
    if !widths.is_empty() {
        let list: Vec<String> = String::from_utf8_lossy(&widths).split(';').filter_map(|e| {
            let (q, f) = e.split_once(':')?;
            Some(format!("{}:{f}", short(c.place(q.parse().ok()?)?)))
        }).collect();
        out.push(("bar_widths".into(), list.join(";").into_bytes()));
    }
    // (the room before notes, by their tick: gone with the bars taken out)
    let spaces = project::note_space(h);
    if !spaces.is_empty() {
        let tpq = crate::theory::TPQ as f64;
        let moved: Vec<(i64, f64)> = spaces.into_iter()
            .filter_map(|(t, s)| Some(((c.place(t as f64 / tpq)? * tpq).round() as i64, s))).collect();
        out.push((project::NOTE_SPACE.into(), project::note_space_text(&moved)));
    }
    out
}

/// what's kept by bar, moved with the bars: only what that changes
pub fn writes(h: &dyn Host, c: &Change) -> Writes {
    let mut out = Writes::new();
    let mut keys: Vec<(i64, Num)> = Vec::new();
    // (the last key change of the bars removed: the bars after them still are in that key)
    let mut gone: Option<Num> = None;
    for (m, f) in project::key_changes(h) {
        let Num::I(m) = project::key(m) else { continue };
        match c.bar(m) { Some(to) => keys.push((to, f)), None => gone = Some(f) }
    }
    let to = c.from + c.by;
    if let Some(f) = gone.filter(|_| c.from < c.last && !keys.iter().any(|k| k.0 == to)) {
        let k = keys.iter().position(|k| k.0 > to).unwrap_or(keys.len());
        if k == 0 || !project::num_eq(keys[k - 1].1, f) { keys.insert(k, (to, f)) }
    }
    out.push(("keys".into(), keys.iter().map(|(m, f)| format!("{m}:{}", project::lua_tostring(*f))).collect::<Vec<_>>().join(";").into_bytes()));
    out.push((repeats::KEY.into(), repeats::write(&repeats::shifted(&repeats::of(h), &|m| c.bar(m as i64).and_then(|m| usize::try_from(m).ok()))).into_bytes()));
    out.push((unmeasured::KEY.into(), unmeasured::shifted(&text(h, unmeasured::KEY), &|q| c.place(q)).into_bytes()));
    out.push((time_symbols::KEY.into(), time_symbols::shifted(&text(h, time_symbols::KEY), &|q| c.place(q)).into_bytes()));
    out.push(("hidden_marks".into(), moved_marks::hidden(h, c)));
    out.extend(view(h, c));
    out.extend(parts::others(h, &|h| view(h, c)));
    out.retain(|(k, v)| text(h, k) != *v);
    out
}

/// bars moved, as the project was before and after: where its items were (KEY's), what it kept by bar, and what its
/// tracks, takes and tempo kept by time; each has an id (KEY has it before the items: "id/4*12|...", none at first)
#[derive(Clone, Debug)]
pub struct Move { pub(crate) ids: [String; 2], pub(crate) change: Change, shot: [String; 2], kept: [Writes; 2], pub(crate) marks: moved_marks::Marks }

/// KEY's id and where the items were
fn place(h: &dyn Host) -> (String, String) {
    let v = String::from_utf8_lossy(&text(h, KEY)).into_owned();
    match v.split_once('/') { Some((id, shot)) => (id.into(), shot.into()), None => (String::new(), v) }
}
fn placed(id: &str, shot: &str) -> (String, Vec<u8>) { (KEY.into(), if id.is_empty() { shot.into() } else { format!("{id}/{shot}").into_bytes() }) }
/// a new move's id
fn new_id(h: &dyn Host, from: &str, shot: &str, n: usize) -> String { hashed(&format!("{from} {n} {:?} {shot}", h.now())) }
fn remember(list: &mut Vec<Move>, m: Move) {
    if list.len() >= MOVES { list.remove(0); }
    list.push(m);
}

/// a look at the project: what's kept by bar and by time moved, where bars were added or removed outside the
/// editor since the last one
pub fn follow(desk: &mut dyn Desk) {
    let mut a = desk.act();
    let h = a.h;
    if !a.undo.settled() || h.play_state().unwrap_or(0) & 4 != 0 { return }
    let (mut id, was) = place(h);
    if was.is_empty() && !any(h) { return }
    let mut moves = std::mem::take(&mut a.ed.frame.moves);
    // (the project's own had back by the DAW's undo or redo: the rest where it is, where that wasn't)
    let last = a.ed.frame.bars_at.replace(id.clone()).unwrap_or_else(|| id.clone());
    if last != id {
        let step = moves.iter_mut().rev().find_map(|m| if m.ids[0] == last && m.ids[1] == id { Some((m, true)) } else if m.ids[1] == last && m.ids[0] == id { Some((m, false)) } else { None });
        if let Some((m, on)) = step { moved_marks::follow(&mut a, m, on, true); }
    }
    if let Some(said) = look(&mut a, &mut moves, &mut id, was) { a.ed.toast(&said) }
    a.ed.frame.bars_at = Some(id);
    a.ed.frame.moves = moves;
}
/// where the items are now against where they were: what that moved, to say (id: the project's, then its new one)
fn look(a: &mut Act, moves: &mut Vec<Move>, id: &mut String, was: String) -> Option<String> {
    let h = a.h;
    let now = Shot::of(h)?;
    let shot = now.write();
    if shot == was { return None }
    // (as it was before a move, or after it, and nothing changed since: back, with what was in the bars removed)
    let kept = values(h);
    let back = moves.iter_mut().rev().find_map(|m| [(1, 0), (0, 1)].into_iter().find(|&(i, k)| m.ids[i] == *id && m.shot[i] == was && m.shot[k] == shot && m.kept[i] == kept).map(|(_, k)| (m, k)));
    if let Some((m, k)) = back {
        *id = m.ids[k].clone();
        let mut w = m.kept[k].clone();
        w.push(placed(id, &shot));
        a.undo.quiet(h, &w);
        moved_marks::follow(a, m, k == 1, true);
        return None
    }
    let c = match Shot::read(was.as_bytes()).map_or(Found::Nothing, |was| found(&was, &now)) {
        Found::Part => return None,               // (part of a bar: as it was, until it's a whole one)
        Found::Nothing => { a.undo.quiet(h, &vec![placed(id, &shot)]); return None }
        Found::Bars(c) => c,
    };
    let mut w = writes(h, &c);
    let mut what: HashSet<&str> = w.iter().map(|(k, _)| match &k[..] { "repeats" => "repeats", "keys" => "keys", "hidden_marks" => "markings", _ => "layout" }).collect();
    let to = new_id(h, id, &shot, moves.len());
    w.push(placed(&to, &shot));
    a.undo.quiet(h, &w);
    let mut m = Move { ids: [std::mem::replace(id, to.clone()), to], change: c, shot: [was, shot], kept: [kept, values(h)], marks: HashMap::new() };
    if moved_marks::follow(a, &mut m, true, true) { what.insert("markings"); }
    remember(moves, m);
    let what: Vec<&str> = ["repeats", "keys", "markings", "layout"].into_iter().filter(|k| what.contains(k)).collect();
    let n = c.by.abs();
    let bars = format!("{n} bar{} {} outside the editor", if n == 1 { "" } else { "s" }, if c.by > 0 { "added" } else { "removed" });
    let [first @ .., last] = &what[..] else { return None };
    let what = if first.is_empty() { last.to_string() } else { format!("{} and {last}", first.join(", ")) };
    Some(format!("{bars}: the {what} moved with the music."))
}

impl Edits<'_> {
    /// a bar put in at q (len long, the bar m from 0) by the editor, in its step: what's kept by bar and by time
    /// moved too
    pub(crate) fn bar_added(&mut self, m: i64, q: f64, len: f64) {
        let mut a = self.desk.act();
        let h = a.h;
        if !any(h) { return }
        let Some(now) = Shot::of(h) else { return };
        let ((from, was), shot, kept) = (place(h), now.write(), values(h));
        let change = Change { q, d: len, from: m, by: 1, last: i64::MAX };
        let to = new_id(h, &from, &shot, a.ed.frame.moves.len());
        let mut w = writes(h, &change);
        w.push(placed(&to, &shot));
        a.write(&w);
        let mut m = Move { ids: [from, to.clone()], change, shot: [was, shot], kept: [kept, values(h)], marks: HashMap::new() };
        moved_marks::follow(&mut a, &mut m, true, false);
        remember(&mut a.ed.frame.moves, m);
        a.ed.frame.bars_at = Some(to);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::SECTION;
    use score_host::{Cc, Clip};

    /// a project of these settings alone
    struct Fake(HashMap<&'static str, &'static str>);
    impl Host for Fake {
        fn clip_get(&self, _: Clip, _: &str) -> Option<String> { None }
        fn clip_set(&self, _: Clip, _: &str, _: &str) -> bool { false }
        fn midi_hash(&self, _: Clip) -> Option<String> { None }
        fn ccs(&self, _: Clip) -> Vec<Cc> { Vec::new() }
        fn cc_insert(&self, _: Clip, _: &Cc) -> bool { false }
        fn cc_delete(&self, _: Clip, _: i32) -> bool { false }
        fn cc_set_shape(&self, _: Clip, _: i32, _: i32, _: f64) -> bool { false }
        fn cc_sort(&self, _: Clip) {}
        fn project_get_bytes(&self, s: &str, k: &str) -> Option<Vec<u8>> { assert_eq!(s, SECTION); self.0.get(k).map(|v| v.as_bytes().to_vec()) }
    }
    fn shot(t: &str) -> Shot { Shot::read(t.as_bytes()).unwrap() }
    /// bars of 4/4 and these tracks
    fn at(tracks: &str) -> Shot { shot(&format!("4*40|{tracks}")) }
    fn bars(was: &str, now: &str) -> Option<(f64, i64, i64)> { match found(&at(was), &at(now)) { Found::Bars(c) => Some((c.q, c.from, c.by)), _ => None } }

    #[test]
    fn kept_and_read_back() {
        let t = "4*12,3.5*2,4*1|{a}=1f,0,16;2,16,48.3333,12|{b}=3,0,4";
        assert_eq!(shot(t).write(), t);
        assert!(Shot::read(b"").is_none() && Shot::read(b"4*1|{a}=1,0").is_none() && Shot::read(b"0*1").is_none());
        let s = shot("4*2,3*2,4*1");
        assert_eq!([0.0, 0.5, 8.0, 9.0, 14.0, 18.0, 30.0].map(|q| s.bar_from(q)), [(0, 0.0), (1, 4.0), (2, 8.0), (3, 11.0), (4, 14.0), (5, 18.0), (8, 30.0)]);
        assert_eq!([0.0, 5.0, 8.0, 12.0, 17.0].map(|q| s.bar_before(q)), [0.0, 4.0, 8.0, 11.0, 14.0]);
    }

    #[test]
    fn bars_put_in() {
        // (between two items; through one: cut in two; before everything)
        assert_eq!(bars("{a}=1,0,16;2,16,32|{b}=3,16,32", "{a}=1,0,16;2,24,40|{b}=3,24,40"), Some((16.0, 4, 2)));
        assert_eq!(bars("{a}=1,0,32|{b}=2,0,32;3,32,40", "{a}=1,0,8;9,12,36,-4|{b}=2,0,8;8,12,36;3,36,44"), Some((8.0, 2, 1)));
        assert_eq!(bars("{a}=1,0,32", "{a}=9,0,8;1,12,36,4"), Some((8.0, 2, 1)), "the second piece the item as it was");
        assert_eq!(bars("{a}=1,0,32|{b}=2,4,8", "{a}=1,8,40|{b}=2,12,16"), Some((0.0, 0, 2)));
        // (in the middle of a bar: the bars after it)
        assert_eq!(bars("{a}=1,0,32", "{a}=1,0,10;9,14,36"), Some((10.0, 3, 1)));
        // (an upbeat's item, starting in the bar before: the bar it's in)
        assert_eq!(bars("{a}=1,0,14;2,15,32", "{a}=1,0,14;2,19,36").map(|c| c.2), Some(1));
        // (an item more elsewhere on a track of its own: nothing to do with it)
        assert_eq!(bars("{a}=1,0,16;2,16,32", "{a}=1,0,16;2,20,36|{n}=7,0,4"), Some((16.0, 4, 1)));
    }

    #[test]
    fn bars_taken_out() {
        assert_eq!(bars("{a}=1,0,16;2,16,24;3,24,40|{b}=4,0,40", "{a}=1,0,16;3,16,32|{b}=4,0,16;9,16,32"), Some((16.0, 6, -2)));
        assert_eq!(bars("{a}=1,0,40|{b}=2,8,20;3,20,40", "{a}=1,0,12;9,12,36|{b}=2,8,12;8,12,16;3,16,36"), Some((12.0, 4, -1)));
        // (from the start: what's left has its MIDI's start before it)
        assert_eq!(bars("{a}=1,0,40", "{a}=1,0,32,-8"), Some((0.0, 2, -2)));
        assert_eq!(bars("{a}=1,0,16;2,16,32", "{a}=1,0,16;9,16,24,8"), Some((16.0, 6, -2)));
    }

    #[test]
    fn anything_else_is_not_bars() {
        let was = "{a}=1,0,16;2,16,32|{b}=3,0,32";
        for now in [was, "{a}=1,0,16;2,20,36|{b}=3,0,32", "{a}=1,0,16;2,16,28|{b}=3,0,28", "{a}=1,0,16|{b}=3,0,32", "{a}=1,0,16;2,16,32;5,32,36|{b}=3,0,32",
                    "{a}=1,0,8;9,8,16;2,16,32|{b}=3,0,32", "{a}=1,0,16;2,24,40|{b}=3,4,36", "{a}=1,0,16;2,16,32,12|{b}=3,0,32"] {
            assert_eq!(found(&at(was), &at(now)), Found::Nothing, "{now}");
        }
        assert_eq!(found(&at("{a}=1,0,16;2,16,32"), &at("{a}=1,0,16;2,17,33")), Found::Part, "a beat");
        // (bars of another length after it: where they are now)
        assert_eq!(found(&shot("4*2,3*8|{a}=1,0,8;2,8,32"), &shot("4*4,3*8|{a}=1,0,8;2,16,40")), Found::Bars(Change { q: 8.0, d: 8.0, from: 2, by: 2, last: 10 }));
        assert_eq!(found(&shot("4*2,3*8|{a}=1,0,8;2,8,32"), &shot("4*2,3*10|{a}=1,0,8;2,14,38")), Found::Bars(Change { q: 8.0, d: 6.0, from: 2, by: 2, last: 10 }));
    }

    #[test]
    fn what_is_kept_by_bar_moves() {
        let f = Fake(HashMap::from([("repeats", "1:start;4:end2;6:ending1*3;"), ("keys", "0:1;5:2;6:-1;9:3"), ("breaks", "3:line 4:hold 5:page"), ("line_gaps", "4:line=2;5:{g}:1=3;"),
            ("hide_staves", "2 5:{g}:1"), ("bar_widths", "8:1.5;20:2"), ("note_space", "9:1;21.5:-0.5"), ("unmeasured", "20:8:4/4,4/4;"), ("time_symbols", "0:common;20:cut;"), ("hidden_marks", "dyn|a|b|19200|{a}:0\nslur||3840|{a}:0\nx"), ("part_layouts", "{\"{a}\":{\"breaks\":\"7:line\"}}")]));
        let of = |c: Change| writes(&f, &c).into_iter().map(|(k, v)| (k, String::from_utf8(v).unwrap())).collect::<HashMap<_, _>>();
        // two bars put in before bar 6 (5, from 0)
        let w = of(Change { q: 20.0, d: 8.0, from: 5, by: 2, last: 12 });
        let is = |k: &str| w.get(k).map(String::as_str);
        assert_eq!((is("repeats"), is("keys")), (Some("1:start;4:end2;8:ending1*3;"), Some("0:1;7:2;8:-1;11:3")), "a repeat's end stays with its bar");
        assert_eq!((is("breaks"), is("line_gaps"), is("hide_staves")), (Some("3:line 4:hold 7:page"), Some("4:line=2;7:{g}:1=3;"), Some("2 7:{g}:1")));
        assert_eq!((is("bar_widths"), is("part_layouts")), (Some("8:1.5;28:2"), Some("{\"{a}\":{\"breaks\":\"9:line\"}}")));
        assert_eq!(is("hidden_marks"), Some("dyn|a|b|26880|{a}:0\nslur||3840|{a}:0\nx"));
        assert_eq!(is("note_space"), Some("9:1;29.5:-0.5"), "the room before notes with them");
        assert_eq!(is("unmeasured"), Some("28.000000:8.000000:4/4,4/4;"));
        assert_eq!(is("time_symbols"), Some("0.000000:common;28.000000:cut;"), "C and ¢ with their bars");
        // (put in an ending: it goes on over them)
        assert_eq!(of(Change { q: 28.0, d: 4.0, from: 7, by: 1, last: 12 })["repeats"], "1:start;4:end2;6:ending1*4;");
        // bars 5 to 7 taken out (4 to 6): theirs gone, but the key the bars after them are in; the ending the bars left of it
        let w = of(Change { q: 16.0, d: -12.0, from: 7, by: -3, last: 12 });
        assert_eq!((&w["repeats"][..], &w["keys"][..], &w["breaks"][..], &w["bar_widths"][..]), ("1:start;4:ending1*2;", "0:1;4:-1;6:3", "3:line", "8:1.5"));
        assert_eq!((&w["unmeasured"][..], &w["hide_staves"][..], &w["note_space"][..], &w["time_symbols"][..]), ("", "2", "9:1", "0.000000:common;"));
        // (nothing after them: no key change there)
        assert_eq!(of(Change { q: 16.0, d: -32.0, from: 12, by: -8, last: 12 })["keys"], "0:1");
    }
}
