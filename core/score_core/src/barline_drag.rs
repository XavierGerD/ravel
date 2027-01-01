//! A barline dragged sideways on the pages (with the page's formatting read: Focus on staves off): that barline
//! moves, no other. One between two bars on a line gives the one before it the room it takes from the one after;
//! a line's first (its system's barline) makes room before the line, out of its first bar; a line's last, room
//! after it, out of its last bar. Each bar's notes spread over what it's given, as a line's are over the room
//! it fills out (pages.rs's fill, which reads the rooms these write: project.rs's BAR_ROOM, LINE_BEFORE and
//! LINE_AFTER). A bar gives no more than the room past its notes' own widths; a line's start goes no further
//! left than it was laid out, its end no further right than its room. Elsewhere (Focus on staves) a barline
//! dragged makes its bar wider or narrower, as before (press_view.rs).

use crate::layout::{BarPlace, Layout};
use crate::pages::{PageIn, Pages};
use crate::project::{self, Writes, BAR_ROOM, LINE_AFTER, LINE_BEFORE};

/// which barline: one between two bars of a line, a line's first, its last
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side { Inner, Start, End }

impl Side {
    pub fn name(self) -> &'static str { match self { Side::Inner => "inner", Side::Start => "start", Side::End => "end" } }
    pub fn of_name(s: &str) -> Option<Side> { match s { "inner" => Some(Side::Inner), "start" => Some(Side::Start), "end" => Some(Side::End), _ => None } }
    /// the drag's kind laid out (core.rs's Drag)
    pub fn drag_kind(self) -> &'static str { match self { Side::Inner => "barline", Side::Start => "line_start", Side::End => "line_end" } }
    pub fn of_drag_kind(s: &str) -> Option<Side> { match s { "barline" => Some(Side::Inner), "line_start" => Some(Side::Start), "line_end" => Some(Side::End), _ => None } }
}

/// the rooms a barline moved `by` spaces (right: more) changes: (key, bar (0-based), spaces more). m: the bar it
/// ends (0-based), or for a line's first barline the bar it starts
pub fn moves(side: Side, m: usize, by: f64) -> Vec<(&'static str, usize, f64)> {
    match side {
        Side::Inner => vec![(BAR_ROOM, m, by), (BAR_ROOM, m + 1, -by)],
        Side::Start => vec![(LINE_BEFORE, m, by), (BAR_ROOM, m, -by)],
        Side::End => vec![(LINE_AFTER, m, -by), (BAR_ROOM, m, by)],
    }
}

/// a page's rooms as they are while the barline is dragged (bars by their ticks)
pub fn dragged(pin: &mut PageIn, starts: &[i64], kind: &str, tick: i64, by: f64) {
    let (Some(side), Some(m)) = (Side::of_drag_kind(kind), starts.iter().position(|&t| t == tick)) else { return };
    for (key, bar, s) in moves(side, m, by) {
        let map = match key { BAR_ROOM => &mut pin.bar_room, LINE_BEFORE => &mut pin.line_before, _ => &mut pin.line_after };
        *map.entry(bar + 1).or_insert(0.0) += s;
    }
}

/// what's written when it's let go (starts: each bar's tick)
pub fn writes(h: &dyn score_host::Host, starts: &[i64], side: Side, m: usize, by: f64) -> Writes {
    let mut out = Writes::new();
    for key in [BAR_ROOM, LINE_BEFORE, LINE_AFTER] {
        let list: Vec<(i64, f64)> = moves(side, m, by).into_iter().filter(|e| e.0 == key)
            .filter_map(|(_, bar, s)| Some((*starts.get(bar)?, s))).collect();
        if !list.is_empty() { out.extend(project::add_room(h, key, &list)) }
    }
    out
}

/// how much narrower a bar can be made: the room past its notes' own widths (a bar of rests: 3 spaces for its rest)
fn give(b: &BarPlace) -> f64 {
    let own = (b.first_x - b.x) + b.slices.iter().map(|s| s.lead + s.minw).sum::<f64>() + 0.4 + if b.all_whole { 3.0 } else { 0.0 };
    (b.w - own).max(0.0)
}

/// the barline ending bar m (0-based) on its line (start: the line's first, that bar starting it), and how far it
/// can go, left and right (spaces: the first negative); none: not on a line
pub fn reach(lay: &Layout, pages: &Pages, m: usize, start: bool) -> Option<(Side, f64, f64)> {
    let sy = pages.systems.iter().find(|sy| m + 1 >= sy.m1 && m < sy.m2)?;
    let bar = |i: usize| lay.measures.get(i);
    Some(if start {
        if m + 1 != sy.m1 { return None }
        (Side::Start, -sy.before, give(bar(m)?))
    } else if m + 1 == sy.m2 {
        (Side::End, -give(bar(m)?), (sy.room - sy.before - (sy.xb - sy.xa)).max(0.0))
    } else {
        (Side::Inner, -give(bar(m)?), give(bar(m + 1)?))
    })
}

/// how far it's dragged, kept in reach, in tenths of a space
pub fn kept(dx: f64, lo: f64, hi: f64) -> f64 { (dx.max(lo).min(hi) * 10.0).round() / 10.0 }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_moves_its_own_room() {
        assert_eq!(moves(Side::Inner, 2, 1.5), [(BAR_ROOM, 2, 1.5), (BAR_ROOM, 3, -1.5)], "the bar before it wider, the one after narrower");
        assert_eq!(moves(Side::Start, 4, 2.0), [(LINE_BEFORE, 4, 2.0), (BAR_ROOM, 4, -2.0)], "room before the line, out of its first bar");
        assert_eq!(moves(Side::End, 7, -3.0), [(LINE_AFTER, 7, 3.0), (BAR_ROOM, 7, -3.0)], "room after it, out of its last");
        let mut pin = PageIn::default();
        dragged(&mut pin, &[0, 3840, 7680], "barline", 3840, 2.0);
        dragged(&mut pin, &[0, 3840, 7680], "line_start", 0, 1.0);
        assert_eq!((pin.bar_room.get(&1), pin.bar_room.get(&2), pin.bar_room.get(&3), pin.line_before.get(&1)), (Some(&-1.0), Some(&2.0), Some(&-2.0), Some(&1.0)));
        assert_eq!(kept(3.27, -1.0, 2.0), 2.0);
        assert_eq!(kept(-0.44, -1.0, 2.0), -0.4);
    }
}
