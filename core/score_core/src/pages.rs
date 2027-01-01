//! Page mode: the score on its paper (A4 unless set). The layout cut into lines that fit the paper's width, each
//! filled out by making its bars wider (the layout's bar_extra), lines hiding their empty staves,
//! the lines stacked on pages; then laid out again line by line (hosts/reaper/scripts/ScoreEditor/score/pages.lua,
//! and the editor's rebuild that puts it together). Units: staff spaces, the paper's in mm.

use std::collections::{HashMap, HashSet};

use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::layout::{self, Layout, Opts};
use crate::model::{Measure, Staff};

/// the pages' paper: its width, its height and its margins (mm); A4 unless set
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Paper { pub w: f64, pub h: f64, pub margin: f64 }
impl Default for Paper {
    fn default() -> Self { Paper { w: 210.0, h: 297.0, margin: 12.0 } }
}
/// the sizes a paper is known by, upright (mm)
const SIZES: [(&str, f64, f64); 6] = [("A4", 210.0, 297.0), ("Letter", 215.9, 279.4), ("A3", 297.0, 420.0), ("Tabloid", 279.4, 431.8),
                                      ("Legal", 215.9, 355.6), ("A5", 148.0, 210.0)];
impl Paper {
    /// a paper of these sizes, each kept within what a score can be laid out on
    pub fn of(w: f64, h: f64, margin: f64) -> Paper {
        let d = Paper::default();
        let ok = |v: f64, lo: f64, hi: f64, d: f64| if v.is_finite() { v.clamp(lo, hi) } else { d };
        Paper { w: ok(w, 100.0, 1000.0, d.w), h: ok(h, 100.0, 1000.0, d.h), margin: ok(margin, 3.0, 40.0, d.margin) }
    }
    /// the width and height inside the margins (mm)
    pub fn inside(&self) -> (f64, f64) { (self.w - 2.0 * self.margin, self.h - 2.0 * self.margin) }
    /// its size as Page setup shows it: its name ("Letter landscape"), else its width and height
    pub fn name(&self) -> String {
        let is = |a: f64, b: f64| (a - b).abs() < 0.05;
        for (n, w, h) in SIZES {
            if is(self.w, w) && is(self.h, h) { return n.into() }
            if is(self.w, h) && is(self.h, w) { return format!("{n} landscape") }
        }
        let g = |v: f64| crate::profiles::c_g(v, 6);
        format!("{} x {}", g(self.w), g(self.h))
    }
    /// the width and height typed: a size's name, with "landscape" after it or not, or two numbers (100 to 1000 mm)
    pub fn read(text: &str) -> Option<(f64, f64)> {
        let t = text.trim().to_ascii_lowercase();
        let (t, wide) = match t.strip_suffix("landscape") { Some(r) => (r.trim_end(), true), None => (t.strip_suffix("portrait").unwrap_or(&t).trim_end(), false) };
        let (w, h) = match SIZES.iter().find(|s| s.0.eq_ignore_ascii_case(t)) {
            Some(s) => (s.1, s.2),
            None => {
                let (a, b) = t.split_once(['x', '\u{d7}'])?;
                let n = |v: &str| v.trim().trim_end_matches("mm").trim_end().parse::<f64>().ok().filter(|v| (100.0..=1000.0).contains(v));
                (n(a)?, n(b)?)
            }
        };
        Some(if wide { (w.max(h), w.min(h)) } else { (w, h) })
    }
}
pub const FILL_LAST: f64 = 0.6;
pub const NAME_SIZE: f64 = 1.6;
pub const NAME_GAP: f64 = 1.2;
const TITLE: f64 = 3.2;
const SUBTITLE: f64 = 2.0;
const CREDIT: f64 = 1.6;

/// what a page's lines are worked out from besides the layout (the editor's settings; the names'
/// widths as it measures them)
#[derive(Clone, Debug, Default, Deserialize)]
pub struct PageIn {
    pub staff_mm: f64,
    #[serde(default)]
    pub paper: Paper,
    #[serde(default, deserialize_with = "de_breaks")]
    pub breaks: HashMap<usize, String>, // (a line, "line", or a page, "page", starting after bar mi, 1-based)
    #[serde(default)]
    pub keep: Vec<usize>, // (no line starting after bar mi unless a break says so: Make into system's bars)
    #[serde(default)]
    pub hold: Vec<usize>, // (no page starting after bar mi however full the page: Make into page's bars)
    #[serde(default)]
    pub system_gap: f64,
    #[serde(default, deserialize_with = "de_credits")]
    pub credits: Credits,
    #[serde(default)]
    pub hide: Vec<String>,
    #[serde(default, deserialize_with = "de_gaps")]
    pub line_gaps: HashMap<String, f64>, // (the room above a staff on a line, by hand: "bar0:staff id" -> spaces)
    #[serde(default)]
    pub ids: Vec<String>,
    #[serde(default)]
    pub full_w: f64,
    #[serde(default)]
    pub short_w: f64,
    /// the room barlines dragged moved (barline_drag.rs), in spaces: a bar's width on its line more than its line
    /// gives it (by bar, 1-based), the room before a line starting at a bar, after one ending at a bar
    #[serde(default)]
    pub bar_room: HashMap<usize, f64>,
    #[serde(default)]
    pub line_before: HashMap<usize, f64>,
    #[serde(default)]
    pub line_after: HashMap<usize, f64>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Credits {
    pub part: Option<String>, // (a part's: its instrument, parts.rs)
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub lyricist: Option<String>,
    pub composer: Option<String>,
}

fn de_breaks<'de, D: serde::Deserializer<'de>>(d: D) -> Result<HashMap<usize, String>, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::Object(m) => m.into_iter().filter_map(|(k, v)| Some((k.parse().ok()?, v.as_str()?.to_string()))).collect(),
        // (bars 1 to n each followed by a break: the editor's JSON makes that table a list)
        Value::Array(a) => a.into_iter().enumerate().filter_map(|(i, v)| Some((i + 1, v.as_str()?.to_string()))).collect(),
        _ => HashMap::new(),
    })
}
fn de_gaps<'de, D: serde::Deserializer<'de>>(d: D) -> Result<HashMap<String, f64>, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::Object(m) => m.into_iter().filter_map(|(k, v)| Some((k, v.as_f64()?))).collect(),
        _ => HashMap::new(),
    })
}
fn de_credits<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Credits, D::Error> {
    Ok(match Value::deserialize(d)? {
        v @ Value::Object(_) => serde_json::from_value(v).unwrap_or_default(),
        _ => Credits::default(),
    })
}

/// a staff's height in mm: a space (mm), a line's width for its bars (spaces, after its indent),
/// a page's height for its lines (spaces)
pub fn metrics(paper: &Paper, staff_mm: f64, indent: f64) -> (f64, f64, f64) {
    let space = staff_mm / 4.0;
    let (w, h) = paper.inside();
    (space, w / space - indent, h / space)
}

#[derive(Clone, Debug, Default)]
pub struct Band {
    pub y1: f64,
    pub y2: f64,
    pub dy: f64,
}

/// a line of bars m1 to m2 (1-based)
#[derive(Clone, Debug, Default)]
pub struct System {
    pub m1: usize,
    pub m2: usize,
    pub w: f64,
    pub room: f64,
    pub names_w: f64,
    pub above: f64, // (the room over it by hand, spaces: line_gaps' "bar0:line")
    pub page_break: bool,
    pub full: bool,
    pub page: usize,
    pub y: f64,
    pub bands: Option<Vec<Band>>,
    pub h: Option<f64>,
    /// the staves it hides (hide_bands': true for each), or none
    pub hidden: Option<Vec<bool>>,
    pub xa: f64,
    pub xb: f64,
    pub header_w: Option<f64>,
    /// the room by hand before the line (its first barline dragged: in names_w too, which is all that's before
    /// its staves) and after it (its last barline dragged), in spaces
    pub before: f64,
    pub after: f64,
}
impl System {
    /// how far down the line a point laid out so far down is (its bands folded), and back
    pub fn folded(&self, y: f64) -> f64 {
        match self.bands.as_deref() {
            Some(b @ [.., last]) => b.iter().find(|b| y < b.y2).map_or(last.y2 - last.dy, |b| y.max(b.y1) - b.dy),
            _ => y,
        }
    }
    pub fn unfolded(&self, y: f64) -> f64 {
        match self.bands.as_deref() {
            Some(b @ [.., last]) => y + b.iter().find(|b| y < b.y2 - b.dy).unwrap_or(last).dy,
            _ => y,
        }
    }
}

/// lines of as many bars as fit (a bar kept with the one before, `keep`: on its line however full)
fn break_systems(lay: &Layout, line_w: f64, header_w: &dyn Fn(usize) -> f64, names_w: &dyn Fn(usize) -> f64,
                 breaks: &HashMap<usize, String>, keep: &HashSet<usize>) -> Vec<System> {
    let mut systems: Vec<System> = Vec::new();
    let mut open = false;
    for (i, ml) in lay.measures.iter().enumerate() {
        let mi = i + 1;
        if open {
            let cur = systems.last().unwrap();
            if breaks.contains_key(&(mi - 1)) || (cur.w + ml.w > cur.room && !keep.contains(&(mi - 1))) { open = false }
        }
        if !open {
            let nw = names_w(systems.len() + 1);
            systems.push(System { m1: mi, m2: mi, w: 0.0, names_w: nw, room: line_w - nw - if mi == 1 { 0.0 } else { header_w(mi) },
                                  page_break: breaks.get(&(mi - 1)).map_or(false, |k| k == "page"), ..Default::default() });
            open = true;
        }
        let cur = systems.last_mut().unwrap();
        cur.m2 = mi;
        cur.w += ml.w;
    }
    systems
}

/// each bar's extra width that fills its line out (by bar, 1-based); a short last line left so; a
/// line of bars kept together too wide for it: less (a bar too wide alone left so). Then the room barlines
/// dragged moved (room: by bar, 1-based), the line's own before and after it: on a line filled out, a bar's room
/// comes out of the others' (the rooms, those before and after the line too, coming to nothing: a barline dragged
/// moves that barline only); what they come to beyond that (bars moved to another line) out of every bar's alike.
/// On one left short, only what would take it past its room
fn fill(lay: &Layout, systems: &[System], room: &HashMap<usize, f64>) -> HashMap<usize, f64> {
    let mut extra = HashMap::new();
    for (k, s) in systems.iter().enumerate() {
        let slack = s.room - s.w;
        let filled = s.w > 0.0 && (slack > 0.0 && (k + 1 < systems.len() || s.w >= FILL_LAST * s.room) || slack < 0.0 && s.m2 > s.m1);
        let by = |mi: usize| room.get(&mi).copied().filter(|r| r.is_finite()).unwrap_or(0.0);
        let rest = (s.m1..=s.m2).map(by).sum::<f64>() + s.before + s.after;
        let over = if filled { rest } else if rest > slack.max(0.0) { rest - slack.max(0.0) } else { 0.0 };
        for mi in s.m1..=s.m2 {
            let share = if s.w > 0.0 { lay.measures[mi - 1].w / s.w } else { 0.0 };
            let e = if filled { slack * share } else { 0.0 } + by(mi) - over * share;
            if filled || e != 0.0 { extra.insert(mi, e); }
        }
    }
    extra
}

/// the credits' lines at the head of page 1: (key, size, baseline, align, bold), the height they take
pub fn credits_layout(c: &Credits) -> (Vec<(&'static str, f64, f64, &'static str, bool)>, f64) {
    let (mut lines, mut y) = (Vec::new(), 0.0);
    if c.part.is_some() { y += SUBTITLE; lines.push(("part", SUBTITLE, y, "left", false)); y += 0.4 }
    if c.title.is_some() { y += TITLE; lines.push(("title", TITLE, y, "center", true)); y += 0.9 }
    if c.subtitle.is_some() { y += SUBTITLE; lines.push(("subtitle", SUBTITLE, y, "center", false)); y += 0.8 }
    if c.lyricist.is_some() || c.composer.is_some() {
        y += CREDIT + 0.6;
        if c.lyricist.is_some() { lines.push(("lyricist", CREDIT, y, "left", false)) }
        if c.composer.is_some() { lines.push(("composer", CREDIT, y, "right", false)) }
    }
    (lines, if y > 0.0 { y + 2.5 } else { 0.0 })
}

/// lines onto pages (each its page and y); the page count. hold: no page starting after bar mi
/// however full the page (Make into page). Also, by the index of a page's first line, how much its
/// lines overlap when the room between them isn't enough (their staves brought closer: squeeze)
fn paginate(systems: &mut [System], system_h: f64, page_h: f64, first_y: f64, gap: f64, hold: &HashSet<usize>)
            -> (usize, HashMap<usize, f64>) {
    let (mut page, mut y, mut prev_h) = (1, first_y, 0.0);
    for s in systems.iter_mut() {
        let h = s.h.unwrap_or(system_h);
        // (less room by hand: as close as the editor lets it come, where the two lines' notes would
        // meet (B59), never above the line before's own top)
        let a = s.above.max(-(prev_h + gap));
        prev_h = h;
        if (s.page_break && y > 0.0)
            || (y > if page == 1 { first_y } else { 0.0 } && y + a + h > page_h && !hold.contains(&(s.m1 - 1))) { page += 1; y = 0.0 }
        s.page = page;
        s.y = (y + a).max(if page == 1 { first_y } else { 0.0 });
        y = s.y + h + gap;
    }
    // a page whose lines run past its foot (only lines kept on it do) has them closer: the room
    // between them taken out first, in proportion to it; beyond that, the lines overlapping alike
    let mut k = 0;
    let mut short = HashMap::new();
    while k < systems.len() {
        let mut j = k;
        while j + 1 < systems.len() && systems[j + 1].page == systems[k].page { j += 1 }
        let over = systems[j].y + systems[j].h.unwrap_or(system_h) - page_h;
        if j > k && over > 0.0 {
            let mut gaps = vec![0.0; j + 1];
            let mut room = 0.0;
            for i in k + 1..=j {
                gaps[i] = systems[i].y - (systems[i - 1].y + systems[i - 1].h.unwrap_or(system_h));
                room += gaps[i].max(0.0);
            }
            let cut = over.min(room);
            let rest = (over - cut) / (j - k) as f64;
            if over > cut { short.insert(k, over - cut); }
            let mut shift = 0.0;
            for i in k + 1..=j {
                let part = if room > 0.0 { cut * gaps[i].max(0.0) / room } else { 0.0 };
                shift = shift + part + rest;
                systems[i].y -= shift;
            }
        }
        k = j + 1;
    }
    (if systems.is_empty() { 0 } else { page }, short)
}

/// the lines of a page still too full with no room left between them made shorter instead of
/// overlapping: each line's share of what they overlap (by index), in proportion to how much closer
/// its staves can come (closer), at most that (pages.lua's PG.squeeze)
fn squeeze(systems: &[System], short: &HashMap<usize, f64>, closer: &dyn Fn(&System) -> f64) -> Vec<f64> {
    let mut out = vec![0.0; systems.len()];
    for (&k, &need) in short {
        let (mut j, mut can, mut total) = (k, Vec::new(), 0.0);
        while j < systems.len() && systems[j].page == systems[k].page {
            let c = closer(&systems[j]);
            can.push((j, c));
            total += c;
            j += 1;
        }
        if total > 0.0 { for (i, c) in can { out[i] = c * (need / total).min(1.0) } }
    }
    out
}

/// a line hiding its empty staves: its bands, its height; None when nothing is hidden
/// extra(i): the room above staff i on the line, by hand (spaces): more moves the rest down, less
/// folds that much out of the middle of the gap above it (at most the gap less a space). squeeze:
/// spaces more out of the gaps between shown staves (a page too full), each gap its share of what it
/// has past a space, in proportion. With them, always: how much closer the shown staves could come.
/// reach(i): what staff i draws above and below it (Layout::staff_reach): a hidden staff's fold
/// starts under what the shown staff above it draws and ends over what the one below it draws
/// (B42: a low flute's notes and dynamics folded under the clarinet)
pub(crate) fn hide_bands(tops: &[f64], height: f64, empty: &dyn Fn(usize) -> bool, span: &dyn Fn(usize) -> usize,
              extra: &dyn Fn(usize) -> f64, squeeze: f64, reach: &[(f64, f64)]) -> (Option<(Vec<Band>, f64, Option<Vec<bool>>)>, f64) {
    let n = tops.len();
    let mut hide = vec![false; n];
    let (mut kept, mut i) = (0, 0);
    while i < n {
        let k = span(i);
        let all = (i..(i + k).min(n)).all(|j| empty(j));
        for j in i..(i + k).min(n) { hide[j] = all }
        if !all { kept += 1 }
        i += k;
    }
    let hid = hide.iter().any(|&h| h);
    // (the extra room above staff j: it shown; if it is the first shown staff, positive room opens the hidden top fold)
    let room = |j: usize| {
        if j < 1 || hide[j] { 0.0 } else if (0..j).any(|i| !hide[i]) { extra(j) } else { extra(j).max(0.0) }
    };
    if kept == 0 { return (None, 0.0) }
    let mid = |j: usize| if j + 1 < n { (tops[j] + 4.0 + tops[j + 1]) / 2.0 } else { height };
    // (the bands' edges: the gaps' middles, but a shown staff's band down to what it draws below a
    // hidden one, and up to what it draws above after one; in order)
    let r = |i: usize| reach.get(i).copied().unwrap_or((0.0, 0.0));
    let mut edges: Vec<f64> = (0..n).map(|j| {
        if j + 1 >= n { mid(j) }
        else if !hide[j] && hide[j + 1] { mid(j).max(tops[j] + 4.0 + r(j).1) }
        else if hide[j] && !hide[j + 1] { mid(j).min(tops[j + 1] - r(j + 1).0) }
        else { mid(j) }
    }).collect();
    for j in 1..n { edges[j] = edges[j].max(edges[j - 1]) }
    let edge = |j: usize| edges[j];
    // each gap between shown staves: what it has past a space, the room by hand taken in
    let (mut free, mut total, mut last) = (vec![0.0; n], 0.0, None);
    for j in 0..n {
        if !hide[j] {
            if let Some(l) = last {
                let (gap, e) = (mid(l) - (tops[l] + 4.0) + tops[j] - mid(j - 1), room(j));
                free[j] = ((if e > 0.0 { gap + e } else { gap - (-e).min((gap - 1.0).max(0.0)) }) - 1.0).max(0.0);
                total += free[j];
            }
            last = Some(j);
        }
    }
    let squeeze = squeeze.min(total);
    if !(hid || (1..n).any(|j| room(j) != 0.0) || squeeze > 0.0) { return (None, total) }
    // (the room by hand less the gap's share of squeeze)
    let room2 = |j: usize| room(j) - if squeeze > 0.0 { squeeze * free[j] / total } else { 0.0 };
    let mut bands = vec![Band { y1: 0.0, y2: tops[0], dy: 0.0 }];
    let (mut dy, mut y, mut prev) = (0.0, tops[0], None);   // (prev: the last shown staff)
    for j in 0..n {
        let y2 = edge(j);
        if hide[j] {
            dy += y2 - y
        } else {
            if prev.is_none() && j > 0 {
                dy = tops[j] - tops[0];
                y = tops[j];
            }
            let e = room2(j);
            if e > 0.0 {
                dy -= e
            } else if e < 0.0 && prev.is_some() {        // (folded out of the room between them, each side's share)
                let prev = prev.unwrap();
                let (a1, a2) = (edge(prev) - (tops[prev] + 4.0), tops[j] - y);
                let cut = (-e).min((a1 + a2 - 1.0).max(0.0));
                let c1 = if a1 + a2 > 0.0 { cut * a1 / (a1 + a2) } else { 0.0 };
                if let Some(b) = bands.last_mut() { b.y2 -= c1 }
                y += cut - c1;
                dy += cut;
            }
            bands.push(Band { y1: y, y2, dy });
            prev = Some(j);
        }
        y = y2;
    }
    (Some((bands, height - dy, if hid { Some(hide) } else { None })), total)
}

/// the width of a line's header at bar mi (1-based: its clefs, key; no time signature)
pub fn margin_width(lay: &Layout, mi: usize) -> f64 {
    let maxkeys = lay.staves.iter().map(|s| s.keys.get(mi - 1).copied().unwrap_or(s.key).abs()).max().unwrap_or(0);
    let key_x = 4.2;
    key_x + maxkeys as f64 * 1.0 + if maxkeys > 0 { 0.6 } else { 0.0 } + 0.4
}

#[derive(Clone, Debug, Default)]
pub struct Name {
    pub first: usize,
    pub last: usize,
    pub full: String,
    pub short: String,
}

#[derive(Clone, Debug, Default)]
pub struct Pages {
    pub paper: Paper,
    pub systems: Vec<System>,
    pub space: f64,
    pub count: usize,
    pub names: Vec<Name>,
    pub credits: Credits,
    pub credit_lines: Vec<(&'static str, f64, f64, &'static str, bool)>,
    pub bar_extra: HashMap<usize, f64>,
    pub bars: usize,
    pub segments: Vec<(usize, usize)>,
}

/// the pages of a score: its lines worked out from a first layout (the bars' widths), then laid out
/// line by line (the layout returned, as the editor draws it)
/// (prev: the last layout, its parts taken again)
pub fn pages(staves: &mut [Staff], measures: &[Measure], opts: &Opts, pin: &PageIn, prev: Option<&mut Layout>) -> (Pages, Layout) {
    let first = layout::layout(staves, measures, &Opts { widths_only: true, segments: None, bar_extra: HashMap::new(), ..opts.clone() }, None);
    let (space, line_w, page_h) = metrics(&pin.paper, pin.staff_mm, first.left);
    let gap = 1.5 + pin.system_gap;
    let (credit_lines, credits_h) = credits_layout(&pin.credits);
    let hide: HashSet<&str> = pin.hide.iter().map(String::as_str).collect();
    let tops: Vec<f64> = first.staves.iter().map(|s| s.top).collect();
    // a line's bands, height, hidden staves, and how much closer its staves could come; squeeze:
    // spaces more out of its staff gaps (a page too full); always: worked out with nothing hidden
    let bands_of = |sy: &System, squeeze: f64, always: bool| {
        let mut flagged = vec![false; tops.len()];
        let mut on = always || squeeze > 0.0;
        for mi in sy.m1..=sy.m2 {
            for (i, f) in flagged.iter_mut().enumerate() {
                let id = pin.ids.get(i).map_or("", String::as_str);
                if hide.contains((mi - 1).to_string().as_str()) || hide.contains(format!("{}:{}", mi - 1, id).as_str()) { *f = true; on = true }
            }
        }
        let key0 = format!("{}:", sy.m1 - 1);
        let gap_at = |i: usize| pin.line_gaps.get(&format!("{}{}", key0, pin.ids.get(i).map_or("", String::as_str))).copied();
        if (1..tops.len()).any(|i| gap_at(i).is_some()) { on = true }
        if !on { return (None, 0.0) }
        let empty = |i: usize| flagged[i] && (sy.m1..=sy.m2).all(|mi| staves[i].measures.get(mi - 1).map_or(true, |b| !b.events.iter().any(|e| e.chord)));
        let span = |i: usize| staves[i].brace.unwrap_or(1) as usize;
        let extra = |i: usize| gap_at(i).unwrap_or(0.0);
        hide_bands(&tops, first.height, &empty, &span, &extra, squeeze, &first.staff_reach)
    };
    let set_bands = |list: &mut [System], squeeze: &[f64]| {   // (squeeze: by line, squeeze()'s)
        for (k, sy) in list.iter_mut().enumerate() {
            sy.above = pin.line_gaps.get(&format!("{}:line", sy.m1 - 1)).copied().unwrap_or(0.0);
            let (b, _) = bands_of(sy, squeeze.get(k).copied().unwrap_or(0.0), false);
            sy.bands = None;
            sy.h = None;
            sy.hidden = None;
            if let Some((b, h, hid)) = b { sy.bands = Some(b); sy.h = Some(h); sy.hidden = hid }
        }
    };
    let header_w = |mi: usize| margin_width(&first, mi);
    // the names before each line: in full on the first page, abbreviated after
    let mut names = Vec::new();
    let mut i = 0;
    while i < first.staves.len() {
        let s = &first.staves[i];
        let span = s.brace.unwrap_or(1) as usize;
        if !s.name.is_empty() {
            names.push(Name { first: i + 1, last: i + span, full: s.name.clone(), short: s.short_name() });
        }
        i += span;
    }
    // which lines are on the first page depends on how the bars break, the names' room on how many
    // lines are there: broken again until the two agree
    let mut systems = Vec::new();
    let mut first_page = usize::MAX;
    let keep: HashSet<usize> = pin.keep.iter().copied().collect();
    let hold: HashSet<usize> = pin.hold.iter().copied().collect();
    for _ in 0..4 {
        let used = first_page;
        systems = break_systems(&first, line_w, &header_w, &|k| if k <= used { pin.full_w } else { pin.short_w }, &pin.breaks, &keep);
        for (k, sy) in systems.iter_mut().enumerate() { sy.full = k + 1 <= used }
        set_bands(&mut systems, &[]);
        let (_, short) = paginate(&mut systems, first.height, page_h, credits_h, gap, &hold);
        if !short.is_empty() {                       // (a page too full: its lines' staves closer)
            let shares = squeeze(&systems, &short, &|sy| bands_of(sy, 0.0, true).1);
            set_bands(&mut systems, &shares);
            paginate(&mut systems, first.height, page_h, credits_h, gap, &hold);
        }
        let n = systems.iter().filter(|s| s.page == 1).count();
        if n == used { break }
        first_page = n;
    }
    // (the room by hand before and after each line: the lines as they'd be without it, then drawn in it)
    for sy in systems.iter_mut() {
        let room = |m: &HashMap<usize, f64>, mi: usize| m.get(&mi).copied().filter(|r| r.is_finite()).unwrap_or(0.0).max(0.0);
        (sy.before, sy.after) = (room(&pin.line_before, sy.m1), room(&pin.line_after, sy.m2));
        sy.names_w += sy.before;
    }
    let bar_extra = fill(&first, &systems, &pin.bar_room);
    let segments: Vec<(usize, usize)> = systems.iter().map(|s| (s.m1, s.m2)).collect();
    let mut hidden_bars = HashMap::new();         // the staves each line hides, by bar (its barlines: the shown ones')
    for sy in &systems {
        if let Some(h) = &sy.hidden { for mi in sy.m1..=sy.m2 { hidden_bars.insert(mi, h.clone()); } }
    }
    let lay = layout::layout(staves, measures, &Opts { widths_only: false, bar_extra: bar_extra.clone(), segments: Some(segments.clone()),
                                                      hidden_bars, ..opts.clone() }, prev);
    for sy in systems.iter_mut() {
        let (a, b) = (&lay.measures[sy.m1 - 1], &lay.measures[sy.m2 - 1]);
        sy.xa = a.x;
        sy.xb = b.x + b.w;
        sy.header_w = if sy.m1 > 1 { Some(margin_width(&lay, sy.m1)) } else { None };
    }
    let (count, _) = paginate(&mut systems, lay.height, page_h, credits_h, gap, &hold);
    (Pages { paper: pin.paper, systems, space, count, names, credits: pin.credits.clone(), credit_lines, bar_extra, bars: measures.len(), segments }, lay)
}

/// a table by bar as golden.lua writes a Lua one: a list when its keys are 1 to n, else an object
fn by_bar_value(m: &HashMap<usize, f64>) -> Value {
    let n = m.len();
    if (1..=n).all(|k| m.contains_key(&k)) {
        Value::Array((1..=n).map(|k| json!(m[&k])).collect())
    } else {
        Value::Object(m.iter().map(|(k, v)| (k.to_string(), json!(v))).collect())
    }
}

/// the pages as tools/golden.lua writes the Lua's
pub fn pages_value(p: &Pages) -> Value {
    let mut m = Map::new();
    m.insert("systems".into(), Value::Array(p.systems.iter().map(|s| {
        let mut sm = Map::new();
        for (k, v) in [("w", s.w), ("room", s.room), ("names_w", s.names_w), ("y", s.y), ("xa", s.xa), ("xb", s.xb)] { sm.insert(k.into(), json!(v)); }
        sm.insert("m1".into(), json!(s.m1));
        sm.insert("m2".into(), json!(s.m2));
        sm.insert("page".into(), json!(s.page));
        sm.insert("page_break".into(), json!(s.page_break));
        sm.insert("full".into(), json!(s.full));
        if let Some(h) = s.h { sm.insert("h".into(), json!(h)); }
        if let Some(b) = &s.bands { sm.insert("bands".into(), json!(b.iter().map(|b| json!({ "y1": b.y1, "y2": b.y2, "dy": b.dy })).collect::<Vec<_>>())); }
        if let Some(h) = &s.hidden { sm.insert("hidden".into(), json!(h)); }   // (the staves it hides: the editor's Show a hidden staff)
        if let Some(w) = s.header_w { sm.insert("header".into(), json!({ "width": w })); }
        Value::Object(sm)
    }).collect()));
    m.insert("space".into(), json!(p.space));
    m.insert("count".into(), json!(p.count));
    m.insert("names".into(), json!(p.names.iter().map(|n| json!({ "first": n.first, "last": n.last, "full": n.full, "short": n.short })).collect::<Vec<_>>()));
    let c = &p.credits;
    let mut cm = Map::new();
    for (k, v) in [("part", &c.part), ("title", &c.title), ("subtitle", &c.subtitle), ("lyricist", &c.lyricist), ("composer", &c.composer)] {
        if let Some(v) = v { cm.insert(k.into(), json!(v)); }
    }
    m.insert("credits".into(), Value::Object(cm));
    m.insert("credit_lines".into(), json!(p.credit_lines.iter().map(|(key, size, y, align, bold)| {
        let mut lm = Map::new();
        lm.insert("key".into(), json!(key));
        lm.insert("size".into(), json!(size));
        lm.insert("y".into(), json!(y));
        lm.insert("align".into(), json!(align));
        if *bold { lm.insert("bold".into(), json!(true)); }
        Value::Object(lm)
    }).collect::<Vec<_>>()));
    m.insert("bar_extra".into(), by_bar_value(&p.bar_extra));
    m.insert("bars".into(), json!(p.bars));
    m.insert("segments".into(), json!(p.segments.iter().map(|s| json!([s.0, s.1])).collect::<Vec<_>>()));
    Value::Object(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn papers() {
        let read = Paper::read;
        assert_eq!(read("a4"), Some((210.0, 297.0)));
        assert_eq!(read(" Letter landscape "), Some((279.4, 215.9)));
        assert_eq!(read("230 x 305"), Some((230.0, 305.0)));
        assert_eq!(read("230mm \u{d7} 305 mm"), Some((230.0, 305.0)));
        for bad in ["", "A9", "50 x 300", "210", "landscape", "nan x 200"] { assert_eq!(read(bad), None, "{bad}") }
        // (as shown, and read back the same)
        for t in ["A4", "Letter", "A3 landscape", "230 x 305"] { let (w, h) = read(t).unwrap(); assert_eq!(Paper { w, h, margin: 12.0 }.name(), t) }
        assert_eq!(Paper::of(5.0, f64::NAN, 90.0), Paper { w: 100.0, h: 297.0, margin: 40.0 });
        assert_eq!(metrics(&Paper::default(), 8.0, 3.0), (2.0, 90.0, 136.5));
    }

    #[test]
    fn a_hidden_staff_folds_under_what_the_staff_above_draws() {
        // (B42: flute, oboe hidden, clarinet; the flute's low notes and pp reach 12.7 spaces under it)
        let tops = [4.0, 19.0, 26.0];
        let hidden = |i: usize| i == 1;
        let (one, extra) = (|_: usize| 1usize, |_: usize| 0.0);
        let (old, _) = hide_bands(&tops, 34.0, &hidden, &one, &extra, 0.0, &[]);
        let (new, _) = hide_bands(&tops, 34.0, &hidden, &one, &extra, 0.0, &[(0.0, 12.9), (0.0, 0.0), (0.0, 0.0)]);
        let (old, new) = (old.unwrap().0, new.unwrap().0);
        assert_eq!((old[1].y2, old[2].dy), (13.5, 11.0));               // (the gap's middle: the clarinet over the flute's pp)
        assert_eq!((new[1].y2, new[2].y1), (20.9, 24.5));
        assert!((new[2].dy - 3.6).abs() < 1e-9);                       // (the clarinet's top at 22.4: clear of 20.9)
        // (nothing to keep: the middle, as before)
        let (same, _) = hide_bands(&tops, 34.0, &hidden, &one, &extra, 0.0, &[(0.0, 1.0), (0.0, 0.0), (0.0, 0.0)]);
        assert_eq!(same.unwrap().0[2].dy, 11.0);
    }

    #[test]
    fn breaks_as_a_list_and_bars_kept_together() {
        // (breaks after bars 1 and 2 only: the editor's JSON sends that table as a list)
        let p: PageIn = serde_json::from_str(r#"{"staff_mm":7,"breaks":["line","page"],"keep":[3,4]}"#).unwrap();
        assert_eq!(p.breaks.get(&1).map(String::as_str), Some("line"));
        assert_eq!(p.breaks.get(&2).map(String::as_str), Some("page"));
        assert_eq!(p.keep, vec![3, 4]);
        let p: PageIn = serde_json::from_str(r#"{"staff_mm":7,"breaks":{"5":"line"}}"#).unwrap();
        assert_eq!(p.breaks.get(&5).map(String::as_str), Some("line"));
        assert!(p.keep.is_empty());
    }
}
