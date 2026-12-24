//! Page mode's spacing tools (docs/HOSTS.md, phase 5: the editor's tools), from Score Editor.lua:
//! a page line's ink as its drawing has it (PV.line_ink), the least room by hand over a line that
//! keeps it clear of the line before it (PV.line_room_min), a staff's room above it dragged
//! (PV.gap_drag_start, PV.gap_drag, PV.gap_drag_end: lifts.rs has the drag), a line's staves
//! moved apart in blocks (PV.space_line), and the rooms by hand that Even layout and Fit to page
//! work out. On the core's own layout and pages and its drawing of the lines; the rooms by hand as
//! S.line_gaps reads them. actions.rs has what Even layout and Fit to page are asked for, their
//! writes, undo step and notices.
//!
//! The arithmetic follows the Lua's, in its order.

use std::collections::{BTreeMap, HashMap};

use crate::glyphs;
use crate::layout::Layout;
use crate::pages::{self, Pages, System};
use crate::profiles::c_g;
use crate::render::Fold;
use crate::theory;
use crate::util::lua_sort;

/// spaces between lines on a page (PG.SYSTEM_GAP, as the editor sets it)
pub const SYSTEM_GAP: f64 = 1.5;
/// Fit to page: a page's only line is spread out when it fills this much of the page
pub const FIT_ALONE: f64 = 0.5;
/// the music font as the drawing's text names it (G.font, its spaces as _), and its cell per em
/// (V.METRICS: ascent, descent)
const MUSIC: &str = "Leland";
const MUSIC_METRICS: (f64, f64) = (2.012, 2.012);

/// the rooms by hand (S.line_gaps: "bar0:staff id" or "bar0:line" -> spaces)
pub type Gaps = BTreeMap<Vec<u8>, f64>;

/// a line's ink: for each millimetre across, the highest and lowest y drawn at (mm)
pub type Ink = HashMap<i64, (f64, f64)>;

struct Inker {
    cols: Ink,
    clip: (f64, f64, f64, f64),
}
impl Inker {
    fn put(&mut self, x: f64, y1: f64, y2: f64) {
        let (cx1, cy1, cx2, cy2) = self.clip;
        if x < cx1 || x > cx2 { return }
        let (y1, y2) = (y1.max(cy1), y2.min(cy2));
        if y1 > y2 { return }
        let c = x.floor() as i64;
        match self.cols.get_mut(&c) {
            Some(e) => { e.0 = e.0.min(y1); e.1 = e.1.max(y2) }
            None => { self.cols.insert(c, (y1, y2)); }
        }
    }
    fn span(&mut self, x1: f64, x2: f64, y1: f64, y2: f64) {
        let (x1, x2) = (x1.max(self.clip.0), x2.min(self.clip.2));
        if !(x1.is_finite() && x2.is_finite()) { return }
        let mut c = x1.floor();
        while c <= x2.floor() {
            self.put(c.max(x1), y1, y2);
            c += 1.0;
        }
    }
    /// a segment, cut to the clip first (Liang-Barsky), its ink every half millimetre
    fn seg(&mut self, xa: f64, ya: f64, xb: f64, yb: f64) {
        let (cx1, cy1, cx2, cy2) = self.clip;
        let (mut t0, mut t1, dx, dy) = (0.0f64, 1.0f64, xb - xa, yb - ya);
        let mut edge = |p: f64, q: f64| {
            if p == 0.0 { return q >= 0.0 }
            let r = q / p;
            if p < 0.0 { t0 = t0.max(r) } else { t1 = t1.min(r) }
            t0 <= t1
        };
        if !(edge(-dx, xa - cx1) && edge(dx, cx2 - xa) && edge(-dy, ya - cy1) && edge(dy, cy2 - ya)) { return }
        let (xa, ya, xb, yb) = (xa + dx * t0, ya + dy * t0, xa + dx * t1, ya + dy * t1);
        let n = ((xb - xa).abs() / 0.5).ceil().max(1.0);
        let mut i = 0.0;
        while i <= n {
            let y = ya + (yb - ya) * i / n;
            self.put(xa + (xb - xa) * i / n, y, y);
            i += 1.0;
        }
    }
    /// a music font's glyphs, baseline at y: their boxes
    fn music(&mut self, s: &str, em: f64, mut x: f64, y: f64) {
        let u = em / glyphs::EM;
        for ch in s.chars() {
            match glyphs::by_cp(ch as u32) {
                Some(g) => {
                    self.span(x + g.x0 * u, x + g.x1 * u, y - g.y1 * u, y - g.y0 * u);
                    x += g.adv * u;
                }
                None => {
                    self.span(x, x + em * 0.6, y - em * 0.8, y + em * 0.25);
                    x += em * 0.6;
                }
            }
        }
    }
}

fn unhex(h: &str) -> Vec<u8> {
    let b = h.as_bytes();
    (0..b.len() / 2).filter_map(|i| std::str::from_utf8(&b[2 * i..2 * i + 2]).ok().and_then(|p| u8::from_str_radix(p, 16).ok())).collect()
}
fn hex_prefix(t: &str) -> &str {
    let n = t.bytes().take_while(|c| c.is_ascii_hexdigit()).count();
    &t[..n]
}

/// A page line's ink (B59), from its drawing as the view gets it (render::line's text): for each
/// millimetre across, the highest and lowest y anything is drawn at, in mm from the line's corner
/// (the paper left out; so is what the line's clips cut off)
pub fn ink(text: &str) -> Result<Ink, String> {
    let inf = f64::INFINITY;
    let mut k = Inker { cols: HashMap::new(), clip: (-inf, -inf, inf, inf) };
    let mut clips = vec![k.clip];                  // (nested: each within the one before)
    let mut white = false;
    let num = |t: Option<&&str>| -> Option<f64> { t.and_then(|v| v.parse::<f64>().ok()) };
    let need = |v: Option<f64>, l: &str| v.ok_or_else(|| format!("spacing: a drawing's line unread: {l}"));
    for l in text.split('\n').filter(|l| !l.is_empty()) {
        let w: Vec<&str> = l.split(' ').filter(|w| !w.is_empty()).collect();
        let first = l.as_bytes()[0];
        match first {
            b'K' => {
                if let (Some(x), Some(y), Some(cw), Some(ch)) = (num(w.get(1)), num(w.get(2)), num(w.get(3)), num(w.get(4))) {
                    let (cx1, cy1, cx2, cy2) = k.clip;
                    k.clip = (cx1.max(x), cy1.max(y), cx2.min(x + cw), cy2.min(y + ch));
                    clips.push(k.clip);
                }
            }
            b'U' => {
                if clips.len() > 1 { clips.pop(); }
                k.clip = *clips.last().unwrap();
            }
            b'C' => {
                white = num(w.get(1)) == Some(1.0) && num(w.get(2)) == Some(1.0) && num(w.get(3)) == Some(1.0);
            }
            _ if white => {}                         // (the paper: no ink)
            b'R' => {
                let (x, y, rw, rh) = (need(num(w.get(1)), l)?, need(num(w.get(2)), l)?, need(num(w.get(3)), l)?, need(num(w.get(4)), l)?);
                k.span(x, x + rw, y, y + rh);
            }
            b'L' => {
                let (a, b, c, e) = (need(num(w.get(1)), l)?, need(num(w.get(2)), l)?, need(num(w.get(3)), l)?, need(num(w.get(4)), l)?);
                k.seg(a, b, c, e);
            }
            b'G' => {
                let v: Vec<f64> = w[1..].iter().map(|t| t.parse::<f64>().map_err(|_| format!("spacing: a drawing's line unread: {l}"))).collect::<Result<_, _>>()?;
                let n = v.first().copied().unwrap_or(0.0).max(0.0) as usize;
                let at = |i: usize| need(v.get(i).copied(), l);
                for i in 0..n {
                    let j = (i + 1) % n;
                    k.seg(at(1 + 2 * i)?, at(2 + 2 * i)?, at(1 + 2 * j)?, at(2 + 2 * j)?);
                }
            }
            b'E' | b'T' if w.len() >= 7 => {
                let (face, size, x, y) = (w[1], need(num(w.get(2)), l)?, need(num(w.get(5)), l)?, need(num(w.get(6)), l)?);
                let raw = unhex(hex_prefix(w.get(7).copied().unwrap_or("")));
                if first == b'E' {
                    if face == MUSIC {
                        let s = std::str::from_utf8(&raw).map_err(|_| format!("spacing: a glyph not UTF-8: {l}"))?;
                        k.music(s, size, x, y);
                    } else {
                        let n = std::str::from_utf8(&raw).map_or(raw.len(), |s| s.chars().count());
                        k.span(x, x + size * 0.6 * (n.max(1) as f64), y - size * 0.8, y + size * 0.25);
                    }
                } else if face == MUSIC {
                    // (a music glyph as text, without the view's glyphs: its cell back to its em and
                    // baseline, not the whole cell)
                    let (m1, m2) = MUSIC_METRICS;
                    let em = size / (m1 + m2);
                    let s = std::str::from_utf8(&raw).map_err(|_| format!("spacing: a glyph not UTF-8: {l}"))?;
                    k.music(s, em, x, y + em * m1);
                } else {
                    let n = hex_prefix(w.get(7).copied().unwrap_or("")).len() / 2;
                    k.span(x, x + size * 0.55 * (n.max(1) as f64), y, y + size);
                }
            }
            _ => {}
        }
    }
    Ok(k.cols)
}

/// a value as the Lua keeps it: %g's, none when it's next to nothing (or not a number)
fn kept(v: Option<f64>) -> Option<f64> {
    let v = v?;
    if !(v.abs() >= 0.0001) || !v.is_finite() { return None }
    c_g(v, 6).parse::<f64>().ok()
}
fn put(map: &mut Gaps, key: Vec<u8>, v: Option<f64>) {
    match kept(v) {
        Some(v) => { map.insert(key, v); }
        None => { map.remove(&key); }
    }
}

/// Page mode: the least room by hand over line k (1-based; its "line" gap, spaces) that keeps it
/// clear of the line before it on its page. inks: the line before's ink and this one's, when they
/// share a page (else unused)
pub fn room_min(lay: &Layout, pg: &Pages, k: usize, gaps: &Gaps, inks: Option<(Ink, Ink)>) -> f64 {
    let (Some(sy), Some(prev)) = (k.checked_sub(1).and_then(|i| pg.systems.get(i)), k.checked_sub(2).and_then(|i| pg.systems.get(i))) else { return -SYSTEM_GAP };
    if prev.page != sy.page { return -SYSTEM_GAP }
    let mut need: Option<f64> = None;
    if let Some((a, b)) = inks {
        for (c, e) in &a {
            if let Some(f) = b.get(c) { need = Some(need.unwrap_or(-f64::INFINITY).max(e.1 - f.0)) }
        }
    }
    let now = gaps.get(format!("{}:line", sy.m1 - 1).as_bytes()).copied().unwrap_or(0.0);
    let d0 = sy.y - prev.y;
    let dmin = need.map_or(-f64::INFINITY, |n| n / pg.space);
    (now - (d0 - dmin)).max(-(prev.h.unwrap_or(lay.height) + SYSTEM_GAP))
}

/// whether line k (1-based) shares a page with the line before it (room_min then wants their inks)
pub fn needs_inks(pg: &Pages, k: usize) -> bool {
    k >= 2 && k <= pg.systems.len() && pg.systems[k - 2].page == pg.systems[k - 1].page
}

/// one block of a line's staves: an instrument's under one brace, its shown first and last staff,
/// their box's top and bottom (as drawn), its height
#[derive(Clone, Copy, Debug)]
pub struct Block {
    pub first: usize,
    pub last: usize,
    pub top: f64,
    pub bottom: f64,
    pub h: f64,
}

/// Page mode: line sy's shown staves moved apart by hand (the room above a staff on a line, map),
/// in blocks (an instrument's staves under one brace: its own spacing kept as drawn now). place(current,
/// blocks): each block's top as wanted, the first's where it is (current: the blocks as drawn now;
/// blocks: with no room by hand between them). The line's first shown staff's room stays.
pub fn space_line(lay: &Layout, ids: &[String], sy: &System, map: &mut Gaps,
                  place: &dyn Fn(&[Block], &[Block]) -> Vec<f64>) -> Result<(), String> {
    let ls = &lay.staves;
    let n = ls.len();
    let key_of = |i: usize| format!("{}:{}", sy.m1 - 1, ids.get(i).map_or("", String::as_str)).into_bytes();
    let hidden = |i: usize| sy.hidden.as_ref().map_or(false, |h| h.get(i).copied().unwrap_or(false));
    let top_of = |i: usize, fold: Option<&Fold>| ls[i].top - fold.and_then(|f| f.staff_dy(i)).unwrap_or(0.0);
    let staff_box = |i: usize, fold: Option<&Fold>| -> Result<(f64, f64), String> {
        let top = top_of(i, fold);
        if !theory::CLEF_NAMES.contains(&ls[i].clef.as_str()) { return Err(format!("spacing: no clef {:?}", ls[i].clef)) }
        Ok(if theory::clef(&ls[i].clef).one_line { (top + 2.0, top + 2.0) } else { (top, top + 4.0) })
    };
    let fold_for = |gaps: &Gaps| -> Option<Fold> {
        let mut on = sy.hidden.is_some();
        for i in 1..n { if gaps.contains_key(&key_of(i)) { on = true } }
        if !on { return None }
        let tops: Vec<f64> = ls.iter().map(|s| s.top).collect();
        let span = |i: usize| ls[i].brace.unwrap_or(1).max(1) as usize;
        let extra = |i: usize| gaps.get(&key_of(i)).copied().unwrap_or(0.0);
        let (bands, _) = pages::hide_bands(&tops, lay.height, &hidden, &span, &extra, 0.0, &lay.staff_reach);
        bands.map(|(b, _, _)| Fold::from_bands(&b, sy.hidden.as_deref(), lay))
    };
    let blocks_of = |fold: Option<&Fold>| -> Result<Vec<Block>, String> {
        let (mut blocks, mut i) = (Vec::new(), 0);
        while i < n {
            let span = (ls[i].brace.unwrap_or(1)).min((n - i) as i64).max(1) as usize;
            let (mut first, mut last) = (None, None);
            for j in i..i + span {
                if !hidden(j) { first = first.or(Some(j)); last = Some(j) }
            }
            if let (Some(f), Some(l)) = (first, last) {
                let (top, _) = staff_box(f, fold)?;
                let (_, bottom) = staff_box(l, fold)?;
                blocks.push(Block { first: f, last: l, top, bottom, h: bottom - top });
            }
            i += span;
        }
        Ok(blocks)
    };
    let now = Fold::of(sy, lay);
    let current = blocks_of(now.as_ref())?;
    let prefix = format!("{}:", sy.m1 - 1).into_bytes();
    let line_key = [prefix.as_slice(), b"line"].concat();
    let first_key = current.first().map(|b| key_of(b.first));
    map.retain(|key, _| !(key.starts_with(&prefix) && *key != line_key && Some(key) != first_key.as_ref()));
    // inside a block, each staff as far from the one above as it's drawn now (a staff's room moves
    // it from the one above only), so the block keeps its height and is placed whole
    for b in &current {
        for i in b.first + 1..=b.last {
            put(map, key_of(i), Some((top_of(i, now.as_ref()) - top_of(i - 1, now.as_ref())) - (ls[i].top - ls[i - 1].top)));
        }
    }
    let blocks = blocks_of(fold_for(map).as_ref())?;
    if blocks.len() < 2 { return Ok(()) }
    let want = place(&current, &blocks);
    let at = |bi: usize| want.get(bi).copied().ok_or_else(|| "spacing: a block not placed".to_string());
    let mut shift = 0.0;                           // (how far down the blocks after this one are moved so far)
    for (bi, b) in blocks.iter().enumerate() {
        if bi > 0 { put(map, key_of(b.first), Some(at(bi)? - b.top - shift)) }
        let start = if bi > 0 { at(bi)? } else { current.first().ok_or("spacing: no block drawn")?.top };
        shift = start + b.h - b.bottom;
    }
    Ok(())
}

fn changed(a: &Gaps, b: &Gaps) -> bool {
    a.iter().any(|(k, v)| (v - b.get(k).copied().unwrap_or(0.0)).abs() >= 0.00001)
        || b.iter().any(|(k, v)| (v - a.get(k).copied().unwrap_or(0.0)).abs() >= 0.00001)
}

/// Even layout: the staves of the lines picked spaced evenly in blocks between their first one's
/// top and their last one's bottom. bars: the bars picked (0-based, first and last), else ticks: the
/// notes or marking picked (none: every line). The rooms by hand after, and whether they changed.
pub fn even(lay: &Layout, pg: &Pages, ids: &[String], gaps: &Gaps, bars: Option<(f64, f64)>, ticks: &[f64]) -> Result<(Gaps, bool), String> {
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for sy in &pg.systems {
        let mut picked = match bars {
            Some((first, last)) => sy.m1 as f64 <= last + 1.0 && sy.m2 as f64 >= first + 1.0,
            None => ticks.is_empty(),
        };
        if !picked {
            let a = lay.mticks.get(sy.m1 - 1).ok_or("spacing: no such bar")?.0 as f64;
            let z = lay.mticks.get(sy.m2 - 1).ok_or("spacing: no such bar")?;
            picked = ticks.iter().any(|&t| t >= a && t < (z.0 + z.1) as f64);
        }
        if picked { ranges.push((sy.m1, sy.m2)) }
    }
    let mut map = gaps.clone();
    let even = |current: &[Block], blocks: &[Block]| -> Vec<f64> {
        let (top, bottom) = (current[0].top, current[current.len() - 1].bottom);
        let internal: f64 = blocks.iter().fold(0.0, |s, b| s + b.h);
        let gap = (bottom - top - internal) / (blocks.len() as f64 - 1.0);
        let (mut want, mut y) = (Vec::new(), top);
        for b in blocks { want.push(y); y = y + b.h + gap }
        want
    };
    for sy in &pg.systems {
        if ranges.iter().any(|r| sy.m1 <= r.1 && sy.m2 >= r.0) { space_line(lay, ids, sy, &mut map, &even)? }
    }
    let c = changed(&map, gaps);
    Ok((map, c))
}

/// what Fit to page works out: the rooms by hand after, whether they changed, whether a page has
/// more lines than room (overlap), whether a page's only line was too short to spread out (short)
pub struct Fit {
    pub map: Gaps,
    pub changed: bool,
    pub overlap: bool,
    pub short: bool,
}

/// Fit to page: each page filled from the top printable position to the bottom one. A page of
/// several lines has them spread out (the room over each); a page's only line has its staves
/// spread out instead, when it fills FIT_ALONE of the page already.
pub fn fit(lay: &Layout, pg: &Pages, ids: &[String], gaps: &Gaps) -> Result<Fit, String> {
    let page_h = pg.paper.inside().1 / pg.space;
    let (_, first_y) = pages::credits_layout(&pg.credits);
    let mut map = gaps.clone();
    let mut by_page: Vec<(usize, Vec<&System>)> = Vec::new();
    for sy in &pg.systems {
        match by_page.iter_mut().find(|(p, _)| *p == sy.page) {
            Some((_, l)) => l.push(sy),
            None => by_page.push((sy.page, vec![sy])),
        }
    }
    let (mut overlap, mut short) = (false, false);
    for (page, systems) in by_page.iter_mut() {
        lua_sort(systems, |a, b| a.y < b.y);
        let start_y = if *page == 1 { first_y } else { 0.0 };
        let total_h = systems.iter().fold(0.0, |s, sy| s + sy.h.unwrap_or(lay.height));
        let bottom_y = page_h - 0.01;
        let room = bottom_y - start_y - total_h;
        if room < -0.01 { overlap = true }
        let line_key = |sy: &System| format!("{}:line", sy.m1 - 1).into_bytes();
        if systems.len() == 1 {
            let sy = systems[0];
            put(&mut map, line_key(sy), None);
            if total_h < FIT_ALONE * (bottom_y - start_y) {
                short = true
            } else if room > 0.01 {
                let spread = |current: &[Block], _: &[Block]| -> Vec<f64> {
                    let more = room / (current.len() as f64 - 1.0);
                    current.iter().enumerate().map(|(bi, b)| b.top + bi as f64 * more).collect()
                };
                space_line(lay, ids, sy, &mut map, &spread)?;
            }
        } else {
            let gap = room / (systems.len() as f64 - 1.0);
            let (mut y, mut prev_y, mut prev_h) = (start_y, 0.0, 0.0);
            for (i, sy) in systems.iter().enumerate() {
                if i == 0 {
                    put(&mut map, line_key(sy), None);
                    y = start_y;
                } else {
                    put(&mut map, line_key(sy), Some(y - prev_y - prev_h - SYSTEM_GAP));
                }
                prev_y = y;
                prev_h = sy.h.unwrap_or(lay.height);
                y = y + prev_h + gap;
            }
        }
    }
    let c = changed(&map, gaps);
    Ok(Fit { map, changed: c, overlap, short })
}

// ---- a staff's room above it dragged (lifts.rs) ----

pub fn writes_of(map: &Gaps) -> crate::project::Writes {
    let list: Vec<(Vec<u8>, crate::track::Num)> = map.iter().map(|(k, v)| (k.clone(), crate::track::Num::F(*v))).collect();
    crate::project::set_line_gaps(&list)
}

/// a staff's room above it dragged on its line: the rooms by hand it changes, as they were and as
/// they are (spaces). The first staff the line shows moves the line's room; under staves the line
/// hides, its own over them too, which goes first when it's dragged up and comes back last
#[derive(Clone, Debug, PartialEq)]
pub struct RoomDrag {
    /// the line's place (1-based)
    pub line: usize,
    key: Vec<u8>, was: f64, now: f64,
    /// the least that room can be (none: the line's, wanted but not asked for yet: room_min's)
    least: Option<f64>,
    /// the first staff's own over the staves hidden: its key, as it was, as it is (never less than none)
    own: Option<(Vec<u8>, f64, f64)>,
}

impl RoomDrag {
    /// the room above staff si (1-based) on the line holding bar (0-based), as it's taken (none: no
    /// room there to drag)
    pub fn of(lay: &Layout, pg: &Pages, ids: &[String], gaps: &Gaps, si: usize, bar: i64) -> Option<RoomDrag> {
        let (k, sy) = pg.systems.iter().enumerate().find(|(_, sy)| bar + 1 >= sy.m1 as i64 && bar + 1 <= sy.m2 as i64)?;
        let hidden = |j: usize| sy.hidden.as_ref().is_some_and(|h| h.get(j - 1).copied().unwrap_or(false));
        let at = |key: &[u8]| gaps.get(key).copied().unwrap_or(0.0);
        let of_line = |name: &str| format!("{}:{name}", sy.m1 - 1).into_bytes();
        let id = ids.get(si.checked_sub(1)?).filter(|s| !s.is_empty());
        let Some(up) = (1..si).rev().find(|&j| !hidden(j)) else {
            let key = of_line("line");
            let own = id.filter(|_| (1..si).any(hidden)).map(|id| { let k = of_line(id); let v = at(&k).max(0.0); (k, v, v) });
            let was = at(&key);
            return Some(RoomDrag { line: k + 1, key, was, now: was, least: None, own })
        };
        let key = of_line(id?);
        let was = at(&key);
        let fold = Fold::of(sy, lay);   // (the room as drawn now, the hidden ones between folded out)
        let top = |i: usize| Some(lay.staves.get(i - 1)?.top - fold.as_ref().and_then(|f| f.staff_dy(i - 1)).unwrap_or(0.0));
        // (the staves a space apart at least; closer than that already, as Fit to page or older
        // spacing may leave them: the least is where they are, not further away)
        let least = was + 1.0 - (top(si)? - (top(up)? + 4.0));
        Some(RoomDrag { line: k + 1, key, was, now: was, least: Some(least.min(was)), own: None })
    }

    /// whether the line's least room is wanted (room_min) to move it down by so much from where it
    /// was taken
    pub fn wants(&self, by: f64) -> bool { self.least.is_none() && self.own.as_ref().is_none_or(|o| o.1 + by < 0.0) }
    /// ...given: closer than that already, it stays where it is
    pub fn give(&mut self, least: f64) { self.least = Some(least.min(self.was)) }

    /// moved down by so much from where it was taken: whether the rooms changed
    pub fn to(&mut self, by: f64) -> bool {
        let up = |line: f64, by: f64| self.least.map_or(line, |l| l.max(line + by));
        let (line, own) = match &self.own {
            None => (up(self.was, by), None),
            Some(o) if by < 0.0 => { let left = o.1 + by; (if left < 0.0 { up(self.was, left) } else { self.was }, Some(left.max(0.0))) }
            Some(o) => {
                // (the line's back to none first)
                let line = if self.was < 0.0 { (self.was + by).min(0.0) } else { self.was };
                (line, Some(o.1 + (by - (line - self.was))))
            }
        };
        let changed = line != self.now || self.own.as_ref().is_some_and(|o| Some(o.2) != own);
        self.now = line;
        if let (Some(o), Some(v)) = (&mut self.own, own) { o.2 = v }
        changed
    }
    /// whether it's elsewhere than it was
    pub fn moved(&self) -> bool { self.now != self.was || self.own.as_ref().is_some_and(|o| o.2 != o.1) }

    /// these rooms by hand with its own as they are now
    pub fn put(&self, gaps: &mut Gaps) {
        for (k, v) in std::iter::once((&self.key, self.now)).chain(self.own.as_ref().map(|o| (&o.0, o.2))) {
            if v != 0.0 { gaps.insert(k.clone(), v); } else { gaps.remove(k); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ink_by_millimetre_clipped_and_white_left_out() {
        let t = "C 0.000 0.000 0.000 1.000\nR 1.200 2.000 1.000 3.000\nK 0 0 1.5 100\nL 0 10 3 10 0.1\nU\nC 1.000 1.000 1.000 1.000\nR 0 -50 10 100\n";
        let c = ink(t).unwrap();
        assert_eq!(c.get(&1), Some(&(2.0, 10.0)));      // (the rect's first column, the line's cut to 1.5)
        assert_eq!(c.get(&2), Some(&(2.0, 5.0)));
        assert_eq!(c.get(&0), Some(&(10.0, 10.0)));
        assert!(c.get(&3).is_none());                   // (the line past the clip; the paper)
    }

    #[test]
    fn a_staffs_room_dragged() {
        use crate::layout::StaffInfo;
        let staff = |top: f64| StaffInfo { top, ..Default::default() };
        let lay = Layout { staves: vec![staff(0.0), staff(8.0), staff(16.0)], ..Default::default() };
        let line = |m1, m2, hidden: Option<Vec<bool>>| System { m1, m2, page: 1, hidden, ..Default::default() };
        let pg = Pages { systems: vec![line(1, 4, None), line(5, 8, Some(vec![true, false, false]))], count: 1, space: 5.0, ..Default::default() };
        let ids: Vec<String> = vec!["f:0".into(), "o:0".into(), "b:0".into()];
        let gaps: Gaps = [(b"0:o:0".to_vec(), 2.0), (b"4:line".to_vec(), -1.0), (b"4:o:0".to_vec(), 1.5)].into_iter().collect();
        let of = |si, bar| RoomDrag::of(&lay, &pg, &ids, &gaps, si, bar);
        let now = |d: &RoomDrag| { let mut g = gaps.clone(); d.put(&mut g); String::from_utf8(writes_of(&g)[0].1.clone()).unwrap() };
        assert_eq!(of(2, 9), None, "no line there");
        // the staves a space apart at least: 4 spaces of room, 2 of them by hand
        let mut d = of(2, 0).unwrap();
        assert!(!d.wants(-9.0) && !d.to(0.0) && !d.moved());
        assert!(d.to(1.25) && !d.to(1.25) && d.moved());
        assert_eq!(now(&d), "0:o:0=3.25;4:line=-1;4:o:0=1.5;");
        assert!(d.to(-9.0));
        assert_eq!(now(&d), "0:o:0=-1;4:line=-1;4:o:0=1.5;");
        assert!(d.to(-2.0));
        assert_eq!(now(&d), "4:line=-1;4:o:0=1.5;", "no room by hand: not kept");
        // the line's, by its first staff: as close as the line before it lets it
        let mut d = of(1, 0).unwrap();
        assert!(d.wants(1.0));
        d.give(-0.5);
        assert!(d.to(-2.0) && now(&d).starts_with("0:line=-0.5;"));
        // under a staff it hides: its own room first, then the line's
        let mut d = of(2, 4).unwrap();
        assert!(!d.wants(-1.5) && d.to(-1.0));
        assert_eq!(now(&d), "0:o:0=2;4:line=-1;4:o:0=0.5;");
        assert!(d.wants(-2.0));
        d.give(-1.25);
        assert!(d.to(-3.0));
        assert_eq!(now(&d), "0:o:0=2;4:line=-1.25;");
        assert!(d.to(3.0));
        assert_eq!(now(&d), "0:o:0=2;4:o:0=3.5;", "down: the line's back to none, the rest its own");
        assert!(d.to(0.0) && !d.moved());
    }

    #[test]
    fn kept_as_g() {
        assert_eq!(kept(Some(1.23456789)), Some(1.23457));
        assert_eq!(kept(Some(0.00005)), None);
        assert_eq!(kept(Some(f64::NAN)), None);
        assert_eq!(kept(None), None);
    }
}
