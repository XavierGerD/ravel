//! Page mode's formatting tools (the editor's tools), from Score
//! Editor.lua: Make into system and Make into page, a break put or removed, Clear formatting, Hide
//! empty staves, the staves a line hides shown again one by one or all, and the older projects'
//! room over lines hiding staves let go once. On the core's own layout and pages and its staves'
//! ids; the project's breaks, holds, hidden staves, rooms by hand and bars' widths read through the
//! host as project.rs reads them. What they write is worked out here (project.rs's writers) and
//! given back; actions.rs writes it, makes the undo step and says the notices.

use std::collections::BTreeSet;

use score_host::Host;

use crate::layout::Layout;
use crate::pages::Pages;
use crate::project::{self, num_eq, Writes};
use crate::track::Num;

fn kind_at(map: &[(Num, Vec<u8>)], m: i64) -> Option<&[u8]> {
    map.iter().find(|(n, _)| num_eq(*n, Num::I(m))).map(|e| e.1.as_slice())
}
fn set_kind(map: &mut Vec<(Num, Vec<u8>)>, m: i64, k: Option<&[u8]>) {
    map.retain(|(n, _)| !num_eq(*n, Num::I(m)));
    if let Some(k) = k { map.push((Num::I(m), k.to_vec())) }
}
fn held(holds: &[Num], m: i64) -> bool { holds.iter().any(|n| num_eq(*n, Num::I(m))) }
fn set_held(holds: &mut Vec<Num>, m: i64, on: bool) {
    holds.retain(|n| !num_eq(*n, Num::I(m)));
    if on { holds.push(Num::I(m)) }
}

/// the last bar (0-based; -1 with none)
fn last_bar(lay: &Layout) -> i64 { lay.mticks.len() as i64 - 1 }

/// whether bars m1 to m2 (0-based) are one line of their own already (Make into system)
pub fn is_system(h: &dyn Host, lay: &Layout, m1: i64, m2: i64) -> bool {
    let (br, last) = (project::breaks(h), last_bar(lay));
    if (m1..m2).any(|m| kind_at(&br, m) != Some(b"keep")) { return false }
    let ends = |m: i64| matches!(kind_at(&br, m), Some(b"line") | Some(b"page"));
    (m1 == 0 || ends(m1 - 1)) && (m2 >= last || ends(m2))
}

/// Make into system (made again: undone): the writes, and whether it was undone
pub fn make_system(h: &dyn Host, lay: &Layout, m1: i64, m2: i64) -> (Writes, bool) {
    let (mut br, last) = (project::breaks(h), last_bar(lay));
    let undo = is_system(h, lay, m1, m2);
    if undo {
        for m in m1..m2 { set_kind(&mut br, m, None) }
        if m1 > 0 && kind_at(&br, m1 - 1) == Some(b"line") { set_kind(&mut br, m1 - 1, None) }
        if kind_at(&br, m2) == Some(b"line") { set_kind(&mut br, m2, None) }
    } else {
        for m in m1..m2 { set_kind(&mut br, m, Some(b"keep")) }
        if m1 > 0 && kind_at(&br, m1 - 1) != Some(b"page") { set_kind(&mut br, m1 - 1, Some(b"line")) }
        if m2 < last && kind_at(&br, m2) != Some(b"page") { set_kind(&mut br, m2, Some(b"line")) }
    }
    (project::set_breaks(h, &br, None), undo)
}

/// whether bars m1 to m2 (0-based) are one page of their own already (Make into page)
pub fn is_page(h: &dyn Host, lay: &Layout, m1: i64, m2: i64) -> bool {
    let (br, holds, last) = (project::breaks(h), project::page_holds(h), last_bar(lay));
    if (m1..m2).any(|m| !held(&holds, m)) { return false }
    (m1 == 0 || kind_at(&br, m1 - 1) == Some(b"page")) && (m2 >= last || kind_at(&br, m2) == Some(b"page"))
}

/// Make into page (made again: undone): the writes, and whether it was undone
pub fn make_page(h: &dyn Host, lay: &Layout, m1: i64, m2: i64) -> (Writes, bool) {
    let (mut br, mut holds, last) = (project::breaks(h), project::page_holds(h), last_bar(lay));
    let undo = is_page(h, lay, m1, m2);
    for m in m1..m2 {
        set_held(&mut holds, m, !undo);
        if kind_at(&br, m) == Some(b"page") { set_kind(&mut br, m, None) }
    }
    let mut edge = |m: i64| {
        if undo {
            if kind_at(&br, m) == Some(b"page") { set_kind(&mut br, m, None) }
        } else {
            set_kind(&mut br, m, Some(b"page"))
        }
    };
    if m1 > 0 { edge(m1 - 1) }
    if m2 < last { edge(m2) }
    (project::set_breaks(h, &br, Some(&holds)), undo)
}

/// the break after bar (0-based) removed: the writes and its kind (None: there was none, nothing written)
pub fn delete_break(h: &dyn Host, bar: i64) -> (Writes, Option<Vec<u8>>) {
    let mut br = project::breaks(h);
    let Some(k) = kind_at(&br, bar).map(<[u8]>::to_vec) else { return (Vec::new(), None) };
    set_kind(&mut br, bar, None);
    (project::set_breaks(h, &br, None), Some(k))
}

/// the break after bar (0-based): line, page or keep (none: none)
pub fn break_after(h: &dyn Host, bar: i64) -> Option<Vec<u8>> { kind_at(&project::breaks(h), bar).map(<[u8]>::to_vec) }

/// a line or page break (kind) after bar (0-based) put there, or taken out when it's there already
/// (the other kind: replaced)
pub fn toggle_break(h: &dyn Host, bar: i64, kind: &str) -> Writes {
    let mut br = project::breaks(h);
    let there = kind_at(&br, bar) == Some(kind.as_bytes());
    set_kind(&mut br, bar, (!there).then_some(kind.as_bytes()));
    project::set_breaks(h, &br, None)
}

/// the lines holding a bar of m1 to m2 (0-based), as indices
fn lines_in_range(pg: Option<&Pages>, m1: i64, m2: i64) -> Vec<usize> {
    pg.map_or(Vec::new(), |pg| pg.systems.iter().enumerate()
        .filter(|(_, sy)| sy.m1 as i64 - 1 <= m2 && sy.m2 as i64 - 1 >= m1).map(|(i, _)| i).collect())
}

/// the bar a room by hand is kept at ("^(%d+):")
fn key_bar(key: &[u8]) -> Option<f64> {
    let n = key.iter().take_while(|c| c.is_ascii_digit()).count();
    if n == 0 || key.get(n) != Some(&b':') { return None }
    std::str::from_utf8(&key[..n]).ok()?.parse::<f64>().ok()
}

/// Clear formatting on bars m1 to m2 (0-based): the breaks after them, the rooms by hand on their
/// lines, their widths, the room before their notes and the room their barlines were dragged by let go. The writes, and whether anything was set by hand.
pub fn clear(h: &dyn Host, lay: &Layout, pg: Option<&Pages>, m1: i64, m2: i64) -> Result<(Writes, bool), String> {
    let (mut writes, mut changed) = (Vec::new(), false);
    let (mut br, mut holds) = (project::breaks(h), project::page_holds(h));
    let mut cut = false;
    for m in m1..=m2 {
        if kind_at(&br, m).is_some() || held(&holds, m) {
            set_kind(&mut br, m, None);
            set_held(&mut holds, m, false);
            cut = true;
        }
    }
    if cut { writes.extend(project::set_breaks(h, &br, Some(&holds))); changed = true }
    let lines = lines_in_range(pg, m1, m2);
    if let (Some(pg), Some(&a), Some(&z)) = (pg, lines.first(), lines.last()) {
        let (lo, hi) = (pg.systems[a].m1 as f64 - 1.0, pg.systems[z].m2 as f64 - 1.0);
        let mut gaps = project::line_gaps(h);
        let n = gaps.len();
        gaps.retain(|(k, _)| !key_bar(k).map_or(false, |b| b >= lo && b <= hi));
        if gaps.len() != n { writes.extend(project::set_line_gaps(&gaps)); changed = true }
    }
    let widths = project::bar_widths(h)?;
    let mut ticks = Vec::new();
    for m in m1..=m2 {
        if let Some(mt) = usize::try_from(m).ok().and_then(|i| lay.mticks.get(i)) {
            if widths.iter().any(|(t, _)| num_eq(*t, Num::I(mt.0))) { ticks.push(Num::I(mt.0)) }
        }
    }
    if !ticks.is_empty() { writes.extend(project::scale_bar_widths(h, &ticks, None)?); changed = true }
    // (the room by hand before notes in those bars)
    let span = |m: i64| usize::try_from(m).ok().and_then(|i| lay.mticks.get(i)).copied();
    if let (Some(a), Some(z)) = (span(m1), span(m2.min(last_bar(lay)))) {
        let spaces = project::note_space(h);
        let kept: Vec<(i64, f64)> = spaces.iter().copied().filter(|(t, _)| *t < a.0 || *t >= z.0 + z.1).collect();
        if kept.len() != spaces.len() { writes.push((project::NOTE_SPACE.into(), project::note_space_text(&kept))); changed = true }
    }
    // (the room barlines dragged moved: those bars', and before and after their lines)
    let starts: Vec<i64> = (m1..=m2).filter_map(span).map(|t| t.0).collect();
    let room = project::clear_room(h, &starts);
    if !room.is_empty() { writes.extend(room); changed = true }
    Ok((writes, changed))
}

/// the staves hidden when empty, as a set (S.hide_staves)
fn hide_set(h: &dyn Host) -> BTreeSet<Vec<u8>> { project::hide_staves(h).into_iter().collect() }
/// S.set_hide_staves: the keys sorted, by spaces
fn set_hide(set: &BTreeSet<Vec<u8>>) -> Writes {
    vec![("hide_staves".into(), set.iter().cloned().collect::<Vec<_>>().join(&b" "[..]))]
}

/// the rooms over lines let go from each of these lines to the end of its page (hidden staves
/// change lines' heights: PV.clear_line_offsets_from); whether any was
fn clear_line_offsets_from(pg: &Pages, lines: &[usize], gaps: &mut Vec<(Vec<u8>, Num)>) -> bool {
    let systems = &pg.systems;
    if systems.is_empty() { return false }
    let mut first_on_page: Vec<(usize, usize)> = Vec::new();   // (page, its first line's index)
    for &i in lines {
        let page = systems[i].page;
        match first_on_page.iter_mut().find(|e| e.0 == page) {
            Some(e) => e.1 = e.1.min(i),
            None => first_on_page.push((page, i)),
        }
    }
    let mut changed = false;
    for (page, first) in first_on_page {
        for sy in &systems[first..] {
            if sy.page != page { break }
            let key = format!("{}:line", sy.m1 - 1).into_bytes();
            let n = gaps.len();
            gaps.retain(|(k, _)| *k != key);
            if gaps.len() != n { changed = true }
        }
    }
    changed
}

/// a staff shown again: the less room by hand made against the staves it was hidden among (on its
/// line, and over the line after) let go (PV.restore_shown_spacing); whether any was
fn restore_shown_spacing(pg: &Pages, shown: &[usize], gaps: &mut Vec<(Vec<u8>, Num)>) -> bool {
    let snapshot = gaps.clone();
    let less = |key: &[u8]| snapshot.iter().any(|(k, v)| k == key && v.f() < 0.0);
    let mut gone: Vec<Vec<u8>> = Vec::new();
    for &i in shown {
        let prefix = format!("{}:", pg.systems[i].m1 - 1).into_bytes();
        for (k, v) in &snapshot { if v.f() < 0.0 && k.starts_with(&prefix) { gone.push(k.clone()) } }
        if let Some(next) = pg.systems.get(i + 1) {
            let key = format!("{}:line", next.m1 - 1).into_bytes();
            if less(&key) { gone.push(key) }
        }
    }
    let n = gaps.len();
    gaps.retain(|(k, _)| !gone.contains(k));
    gaps.len() != n
}

/// Hide empty staves: bars m1 to m2 (0-based) on staves s1 to s2 (1-based) hidden where empty, the
/// rooms over their lines and the next on their pages let go. The writes.
pub fn hide(h: &dyn Host, pg: Option<&Pages>, ids: &[String], m1: i64, m2: i64, s1: i64, s2: i64) -> Writes {
    let mut set = hide_set(h);
    for i in s1..=s2 {
        let Some(id) = usize::try_from(i - 1).ok().and_then(|i| ids.get(i)).filter(|id| !id.is_empty()) else { continue };
        for m in m1..=m2 { set.insert(format!("{m}:{id}").into_bytes()); }
    }
    let mut writes = Vec::new();
    if let Some(pg) = pg {
        let mut gaps = project::line_gaps(h);
        if clear_line_offsets_from(pg, &lines_in_range(Some(pg), m1, m2), &mut gaps) { writes.extend(project::set_line_gaps(&gaps)) }
    }
    writes.extend(set_hide(&set));
    writes
}

/// an instrument line k (0-based) hides: its first and last staff (1-based), its name
pub struct Hidden {
    pub first: usize,
    pub last: usize,
    pub name: String,
}

/// the instruments line k (0-based) hides now (PV.hidden_on)
pub fn hidden_on(lay: &Layout, pg: Option<&Pages>, k: usize) -> Vec<Hidden> {
    let mut out = Vec::new();
    let Some(sy) = pg.and_then(|pg| pg.systems.get(k)) else { return out };
    let Some(hidden) = &sy.hidden else { return out };
    let mut i = 0;
    while i < lay.staves.len() {
        let ls = &lay.staves[i];
        let span = ls.brace.unwrap_or(1);
        if hidden.get(i).copied().unwrap_or(false) {
            let name = if ls.name.is_empty() { format!("Staff {}", i + 1) } else { ls.name.clone() };
            out.push(Hidden { first: i + 1, last: (i as i64 + span) as usize, name });
        }
        i = (i as i64 + span.max(1)) as usize;
    }
    out
}

/// ...the line holding bar m (0-based), and those it hides (None: no such line)
pub fn hidden_at(lay: &Layout, pg: Option<&Pages>, m: i64) -> Option<(usize, Vec<Hidden>)> {
    let k = pg?.systems.iter().position(|sy| m >= sy.m1 as i64 - 1 && m < sy.m2 as i64)?;
    Some((k, hidden_on(lay, pg, k)))
}

/// the ids of staves a to b (1-based), those with a track
fn ids_of(ids: &[String], a: usize, b: usize) -> Vec<String> {
    (a..=b).filter_map(|i| i.checked_sub(1).and_then(|i| ids.get(i)).filter(|id| !id.is_empty()).cloned()).collect()
}

/// an instrument (staves first to last, 1-based) shown again on line k (0-based), the others it
/// hides staying hidden. The writes.
pub fn show(h: &dyn Host, lay: &Layout, pg: &Pages, ids: &[String], k: usize, first: usize, last: usize) -> Result<Writes, String> {
    let sy = pg.systems.get(k).ok_or("formatting: no such line")?;
    let mut set = hide_set(h);
    let mine = ids_of(ids, first, last);
    for m in sy.m1 as i64 - 1..=sy.m2 as i64 - 1 {
        if set.remove(m.to_string().as_bytes()) {    // (every empty staff of the bar: the others' now)
            for other in hidden_on(lay, Some(pg), k) {
                if other.first != first {
                    for id in ids_of(ids, other.first, other.last) { set.insert(format!("{m}:{id}").into_bytes()); }
                }
            }
        }
        for id in &mine { set.remove(format!("{m}:{id}").as_bytes()); }
    }
    let mut gaps = project::line_gaps(h);
    let a = restore_shown_spacing(pg, &[k], &mut gaps);
    let b = clear_line_offsets_from(pg, &[k], &mut gaps);
    let mut writes = if a || b { project::set_line_gaps(&gaps) } else { Vec::new() };
    writes.extend(set_hide(&set));
    Ok(writes)
}

/// every hidden staff shown again: the writes (None: nothing was hidden)
pub fn show_all(h: &dyn Host, pg: Option<&Pages>) -> Option<Writes> {
    if hide_set(h).is_empty() { return None }
    let mut writes = Vec::new();
    if let Some(pg) = pg {
        let shown: Vec<usize> = pg.systems.iter().enumerate().filter(|(_, sy)| sy.hidden.is_some()).map(|(i, _)| i).collect();
        let mut gaps = project::line_gaps(h);
        let a = restore_shown_spacing(pg, &shown, &mut gaps);
        let b = clear_line_offsets_from(pg, &shown, &mut gaps);
        if a || b { writes.extend(project::set_line_gaps(&gaps)) }
    }
    writes.extend(set_hide(&BTreeSet::new()));
    Some(writes)
}

/// older builds' room over lines hiding staves (or after one on its page) let go, once a project
/// (its marker written): the writes, whether any room was let go; nothing when done already
pub fn repair(h: &dyn Host, pg: Option<&Pages>) -> (Writes, bool) {
    const MARK: &str = "hidden_line_offsets_repaired";
    if h.project_get_bytes("ScoreEditor", MARK).as_deref() == Some(b"4") { return (Vec::new(), false) }
    let mut writes: Writes = vec![(MARK.into(), b"4".to_vec())];
    let hides_any = |sy: &crate::pages::System| sy.hidden.as_ref().map_or(false, |h| h.iter().any(|&x| x));
    let mut gaps = project::line_gaps(h);
    let mut changed = false;
    for (i, sy) in pg.map_or(&[][..], |pg| &pg.systems[..]).iter().enumerate() {
        let key = format!("{}:line", sy.m1 - 1).into_bytes();
        let prev = i.checked_sub(1).and_then(|j| pg.unwrap().systems.get(j));
        let now = gaps.iter().find(|(k, _)| *k == key).map_or(0.0, |e| e.1.f());
        if now > 0.0 && (hides_any(sy) || prev.map_or(false, |p| p.page == sy.page && hides_any(p))) {
            gaps.retain(|(k, _)| *k != key);
            changed = true;
        }
    }
    if changed { writes.extend(project::set_line_gaps(&gaps)) }
    (writes, changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_room_by_hands_bar() {
        assert_eq!(key_bar(b"12:abc:0"), Some(12.0));
        assert_eq!(key_bar(b"3:line"), Some(3.0));
        assert_eq!(key_bar(b"x:line"), None);
        assert_eq!(key_bar(b"12"), None);
    }
}
