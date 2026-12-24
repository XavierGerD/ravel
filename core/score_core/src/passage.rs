//! A passage's clef changes and 8va / 8vb lines, copied and pasted with it (copy_acts.rs; docs/HOSTS.md
//! phase 5): the changes in its span and the lines over it, cut where it ends; pasted, the
//! destination's lines are cut out of the span and its changes there taken out, the passage's put
//! in, and after the span the clef the destination had there back. (Taken out with a passage's
//! notes: deletes.rs; one put or moved by hand: bar_acts.rs.) A staff's clef and its clef changes are
//! the layout's, as the score draws them: the model drops a change at its first bar and one to the
//! clef in force. What the tracks keep is read through `Host` (track.rs's readers). The writes are
//! worked out on a `Staged` host, each writer (writes.rs's) reading what the ones before it wrote.

use score_host::{Host, Staged, Target, Track};

use crate::layout::StaffInfo;
use crate::theory;
use crate::track;
use crate::writes::{self, Plan};

const EXT: &str = "ScoreEditor.";

/// a staff's keys (clef_key, ottava_key): a grand staff's part's own
fn clef_key(part: Option<i64>) -> &'static str { match part { Some(1) => "clefs_upper", Some(2) => "clefs_lower", _ => "clefs" } }
fn ottava_key(part: Option<i64>) -> &'static str { match part { Some(1) => "ottava_upper", Some(2) => "ottava_lower", _ => "ottava" } }

/// a staff's clef changes (their place from the passage's start, the clef) and 8va / 8vb lines
/// (their start and end so, their direction)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lines { pub clefs: Vec<(i64, String)>, pub ottavas: Vec<(i64, i64, i64)> }

/// the clef in force on the staff at tick (its changes up to the first past it)
fn clef_at(s: &StaffInfo, tick: i64) -> &str {
    s.clef_changes.iter().take_while(|c| c.tick <= tick).last().map_or(&s.clef, |c| &c.clef)
}

/// a writer's plan staged (the track's own writes; a take's by its item)
fn stage(st: &Staged, t: Track, p: Plan) {
    for w in p.writes {
        let key = format!("{EXT}{}", w.key);
        match w.item {
            Some(i) => if let Some((_, c)) = st.track_items(t).into_iter().find(|(n, _)| *n == i) { st.stage(Target::Clip(c), &key, w.value) },
            None => st.stage(Target::Track(t), &key, w.value),
        }
    }
}

/// a staff's changes from t1 to t2 and its lines over it, cut there
pub fn copy(h: &dyn Host, t: Track, s: &StaffInfo, t1: i64, t2: i64) -> Lines {
    Lines {
        clefs: s.clef_changes.iter().filter(|c| c.tick >= t1 && c.tick < t2).map(|c| (c.tick - t1, c.clef.clone())).collect(),
        ottavas: track::ottavas(h, t, ottava_key(s.grand_part)).into_iter().filter(|o| o.0 < t2 && o.1 > t1)
            .map(|o| (o.0.max(t1) - t1, o.1.min(t2) - t1, o.2)).collect(),
    }
}

/// a passage's changes and lines put on a staff from t1 to t2
pub fn paste(st: &Staged, t: Track, s: &StaffInfo, lines: &Lines, t1: i64, t2: i64) {
    // the destination's lines cut out of the span, then the passage's
    let key = ottava_key(s.grand_part);
    for o in track::ottavas(st, t, key) {
        if o.0 < t2 && o.1 > t1 {
            stage(st, t, writes::set_ottava(st, t, key, o.0, o.1, 0));
            if o.0 < t1 { stage(st, t, writes::set_ottava(st, t, key, o.0, t1, o.2)) }
            if o.1 > t2 { stage(st, t, writes::set_ottava(st, t, key, t2, o.1, o.2)) }
        }
    }
    for &(a, b, dir) in &lines.ottavas { stage(st, t, writes::set_ottava(st, t, key, t1 + a, t1 + b, dir)) }
    // its changes in the span out, the passage's in, and after it the clef it had there
    if theory::clef(&s.clef).one_line { return }
    let key = clef_key(s.grand_part);
    for c in &s.clef_changes {
        if c.tick >= t1 && c.tick < t2 { stage(st, t, writes::set_clef_change(st, t, key, c.tick, None)) }
    }
    for (dt, clef) in &lines.clefs { stage(st, t, writes::set_clef_change(st, t, key, t1 + dt, Some(clef))) }
    let (after, active) = (clef_at(s, t2), lines.clefs.last().map_or_else(|| clef_at(s, t1 - 1), |c| &c.1));
    if active != after && !s.clef_changes.iter().any(|c| c.tick == t2) { stage(st, t, writes::set_clef_change(st, t, key, t2, Some(after))) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ClefChange;

    #[test]
    fn the_clef_in_force() {
        let changes = [(960, "bass"), (1920, "alto")].iter().map(|c| ClefChange { tick: c.0, clef: c.1.to_string() }).collect();
        let s = StaffInfo { clef: "treble".into(), clef_changes: changes, ..StaffInfo::default() };
        assert_eq!([0, 959, 960, 5000, -1].map(|t| clef_at(&s, t)), ["treble", "treble", "bass", "alto", "treble"]);
    }

    #[test]
    fn keys_by_part() {
        assert_eq!((clef_key(None), ottava_key(None)), ("clefs", "ottava"));
        assert_eq!((clef_key(Some(1)), ottava_key(Some(1))), ("clefs_upper", "ottava_upper"));
        assert_eq!((clef_key(Some(2)), ottava_key(Some(2))), ("clefs_lower", "ottava_lower"));
    }
}
