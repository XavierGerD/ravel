//! Parts (docs/ROADMAP.md 76): one instrument's own pages from the score. The editor shows either the
//! score or one part: that instrument's staves alone (shown.rs), its name at the head of page 1 instead of
//! before each line, its empty bars as multi-bar rests, and a layout of its own: the breaks and kept
//! bars, the bars resized, the staves hidden and the room by hand (VIEW). Everything else is the same music.
//!
//! The project keeps which one is shown (KEY: its tracks' GUIDs, "" the score) and the layouts of those
//! not shown (LAYOUTS: { "guid;guid": { breaks, ... } }): the one shown has its layout where the score's
//! has always been, so that whatever reads or writes the layout has the one shown. Showing another
//! swaps them, an undo step like any of the layout's (history.rs keeps both keys): undoing a layout change
//! made in a part shows that part again.

use score_host::{Host, Staged, Target, Track};
use serde_json::{json, Map, Value};

use crate::collect;
use crate::desk::Edits;
use crate::editor::SECTION;
use crate::project::{text, Writes};
use crate::tracks;
use crate::undo::{PROJECT, TRACKS};

pub const KEY: &str = "part";
pub const LAYOUTS: &str = "part_layouts";
/// the project's settings that are each view's own
const VIEW: [&str; 4] = ["breaks", "bar_widths", "hide_staves", "line_gaps"];

fn string(h: &dyn Host, key: &str) -> String { String::from_utf8_lossy(&text(h, key)).into_owned() }

/// the tracks of the part shown (their GUIDs; none: the score is)
pub fn shown(h: &dyn Host) -> Vec<String> { string(h, KEY).split(';').filter(|g| !g.is_empty()).map(String::from).collect() }

/// the layouts of the views not shown
fn layouts(h: &dyn Host) -> Map<String, Value> { serde_json::from_slice(&text(h, LAYOUTS)).unwrap_or_default() }
fn kept(list: &Map<String, Value>) -> Vec<u8> { if list.is_empty() { Vec::new() } else { Value::from(list.clone()).to_string().into_bytes() } }

/// the part of these tracks shown (none: the score): the layouts swapped
pub fn show(h: &dyn Host, to: &str) -> Writes {
    let mut list = layouts(h);
    let own: Map<String, Value> = VIEW.iter().map(|k| (k.to_string(), string(h, k))).filter(|e| !e.1.is_empty()).map(|(k, v)| (k, json!(v))).collect();
    if !own.is_empty() { list.insert(string(h, KEY), own.into()); }
    let next = list.remove(to).unwrap_or(Value::Null);
    let mut out: Writes = VIEW.iter().map(|k| (k.to_string(), next[*k].as_str().unwrap_or("").as_bytes().to_vec())).collect();
    out.push((LAYOUTS.into(), kept(&list)));
    out.push((KEY.into(), to.as_bytes().to_vec()));
    out
}

/// what f writes of the layout, worked out for each of the views not shown as for the one shown (the bars
/// renumbered): the layouts kept, written
pub fn others(h: &dyn Host, f: &dyn Fn(&dyn Host) -> Writes) -> Writes {
    let mut list = layouts(h);
    if list.is_empty() { return Vec::new() }
    for own in list.values_mut() {
        let st = Staged::new(h);
        for k in VIEW { st.stage(Target::Project(SECTION.into()), k, own[k].as_str().unwrap_or("").as_bytes().to_vec()) }
        for (k, v) in f(&st) { if VIEW.contains(&k.as_str()) { own[k] = json!(String::from_utf8_lossy(&v)) } }
    }
    vec![(LAYOUTS.into(), kept(&list))]
}

/// the score's instruments, in order: each one's name and its tracks' places (a keyboard's hands together)
pub fn instruments(h: &dyn Host) -> Result<Vec<(String, Vec<i64>)>, String> {
    let list: Vec<(i64, Track)> = tracks::tracks(h)?.into_iter().filter_map(|i| Some((i as i64, h.track_at(i)?))).collect();
    let (hands, of) = collect::keyboards(h, &list.iter().map(|e| e.1).collect::<Vec<_>>());
    let mut out: Vec<(String, Vec<i64>)> = Vec::new();
    let mut at: Vec<Option<usize>> = vec![None; hands.len()];
    for (k, (i, t)) in list.into_iter().enumerate() {
        if let Some(o) = of[k].and_then(|g| at[g]) { out[o].1.push(i); continue }
        if let Some(g) = of[k] { at[g] = Some(out.len()) }
        let name = match of[k] { Some(g) => hands[g].name.clone(), None => h.track_name_bytes(t).unwrap_or_default() };
        out.push((String::from_utf8_lossy(&name).into_owned(), vec![i]));
    }
    Ok(out)
}

/// an instrument (its tracks' places) as KEY has its part
pub fn key(h: &dyn Host, places: impl Iterator<Item = i64>) -> String {
    places.filter_map(|i| h.track_guid(h.track_at(i as i32)?)).collect::<Vec<_>>().join(";")
}
/// every instrument's part, in the score's order: its name, no two the same (they're for files: Violin,
/// Violin 2; capitals don't tell them apart), and what the project has with it shown
pub fn all(h: &dyn Host, named: &dyn Fn(&str) -> String) -> Result<Vec<(String, Writes)>, String> {
    let mut out: Vec<(String, Writes)> = Vec::new();
    for (name, places) in instruments(h)? {
        let own = Some(named(name.trim())).filter(|n| !n.is_empty()).unwrap_or_else(|| "Part".into());
        let there = |n: &str| out.iter().any(|e| e.0.to_lowercase() == n.to_lowercase());
        let name = std::iter::once(own.clone()).chain((2..).map(|k| format!("{own} {k}"))).find(|n| !there(n)).unwrap_or(own);
        out.push((name, show(h, &key(h, places.into_iter()))));
    }
    Ok(out)
}

/// the name of the part shown (none: the score is, or its instrument isn't there)
pub fn name(h: &dyn Host) -> Option<String> {
    let part = shown(h);
    if part.is_empty() { return None }
    instruments(h).ok()?.into_iter().find(|(_, l)| is(h, l)).map(|e| e.0)
}
/// whether these tracks (by place) are the part shown's
pub fn is(h: &dyn Host, tracks: &[i64]) -> bool {
    let part = shown(h);
    tracks.iter().any(|&i| h.track_at(i as i32).and_then(|t| h.track_guid(t)).is_some_and(|g| part.contains(&g)))
}

impl Edits<'_> {
    /// show_part (tracks: an instrument's places; none: the score)
    pub(crate) fn part_act(&mut self, act: &str, op: &Value) -> Option<Result<bool, String>> {
        if act != "show_part" { return None }
        let mut a = self.desk.act();
        let list = op.get("tracks").and_then(Value::as_array).cloned().unwrap_or_default();
        let to = key(a.h, list.iter().filter_map(Value::as_i64));
        if to == string(a.h, KEY) { return Some(Ok(false)) }
        a.ed.set_focus(None);
        a.ed.select_break(None);
        a.undo.begin(a.h);
        let w = show(a.h, &to);
        a.write(&w);
        let label = match name(a.h) { Some(n) => format!("Score Editor: show {n}'s part"), None => "Score Editor: show the score".into() };
        a.undo.end(a.h, a.live, &label, PROJECT | TRACKS);
        Some(Ok(true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project;
    use score_host::{Cc, Clip};
    use std::cell::RefCell;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Fake(RefCell<HashMap<String, Vec<u8>>>);
    impl Host for Fake {
        fn clip_get(&self, _: Clip, _: &str) -> Option<String> { None }
        fn clip_set(&self, _: Clip, _: &str, _: &str) -> bool { false }
        fn midi_hash(&self, _: Clip) -> Option<String> { None }
        fn ccs(&self, _: Clip) -> Vec<Cc> { Vec::new() }
        fn cc_insert(&self, _: Clip, _: &Cc) -> bool { false }
        fn cc_delete(&self, _: Clip, _: i32) -> bool { false }
        fn cc_set_shape(&self, _: Clip, _: i32, _: i32, _: f64) -> bool { false }
        fn cc_sort(&self, _: Clip) {}
        fn project_get_bytes(&self, _: &str, k: &str) -> Option<Vec<u8>> { self.0.borrow().get(k).cloned() }
        fn project_set_bytes(&self, _: &str, k: &str, v: &[u8]) -> bool { self.0.borrow_mut().insert(k.into(), v.to_vec()); true }
    }
    fn put(f: &Fake, w: Writes) { for (k, v) in w { f.project_set_bytes(SECTION, &k, &v); } }

    #[test]
    fn each_view_keeps_its_own_layout() {
        let f = Fake::default();
        put(&f, vec![("breaks".into(), b"3:line".to_vec()), ("line_gaps".into(), b"0:line=2;".to_vec())]);
        put(&f, show(&f, "{a};{b}"));
        assert_eq!((shown(&f), string(&f, "breaks"), string(&f, "line_gaps")), (vec!["{a}".to_string(), "{b}".into()], "".into(), "".into()));
        put(&f, vec![("breaks".into(), b"5:page".to_vec())]);
        // (the bars renumbered: the score's breaks too, not shown)
        put(&f, others(&f, &|h| project::set_breaks(h, &project::breaks(h).into_iter().map(|(_, k)| (crate::track::Num::I(7), k)).collect::<Vec<_>>(), None)));
        assert_eq!(string(&f, "breaks"), "5:page");
        put(&f, show(&f, ""));
        assert_eq!((shown(&f).len(), string(&f, "breaks"), string(&f, "line_gaps")), (0, "7:line".into(), "0:line=2;".into()));
        put(&f, show(&f, "{a};{b}"));
        assert_eq!(string(&f, "breaks"), "5:page");
    }
}
