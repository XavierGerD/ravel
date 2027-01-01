//! The core as the editor keeps it between rebuilds: the score's inputs by key (an instrument's
//! notes and what's kept with them, as S.collect reads them: given again only when they change),
//! the model's and the layout's settings, and what the last rebuild made. A rebuild builds again
//! only the staves whose input (or what they're built with) changed, as the Lua's M.build keeps
//! them: an unchanged instrument's staves handed out again as they are (the layout writes afresh
//! what it writes into them), a keyboard's or a group's from their copy as built (cross-staff
//! chords change them), a staff being dragged as a copy.

use std::collections::{HashMap, HashSet};

use crate::layout::{self, Layout};
use crate::model::{self, Input, Measure, Staff};
use crate::pages::{self, PageIn, Pages};
use crate::util::lua_sort;

/// something being dragged, laid out where it goes (the editor's, press_view.rs's press_live): a
/// bar's width ("bar": the bar starting at tick, stretched by f), a barline on the pages ("barline", "line_start",
/// "line_end": barline_drag.rs's, of the bar starting at tick, f spaces right), a trill line's end ("trill": the
/// staff's trill at tick, to e), a marking on another note ("mark": from `from` to tick), the room
/// before a column of notes ("space": the column at tick, f spaces by hand)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drag {
    pub kind: String,
    pub tick: Option<i64>,
    pub f: Option<f64>,
    pub staff: Option<usize>, // (1-based)
    pub e: Option<i64>,
    pub from: Option<i64>,
    pub voice: Option<i64>,
    pub mark: Option<DragMark>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DragMark {
    pub kind: String,
    pub label: Option<String>,
    pub name: Option<String>,
}

/// a drag's place: the bars' stretch (by bar, 1-based), the room before a column or the staff changed
fn with_drag(staves: &mut [Staff], measures: &[Measure], lopts: &mut layout::Opts, g: &Drag) {
    if g.kind == "bar" {
        for (mi, m) in measures.iter().enumerate() {
            if Some(m.start) == g.tick { *lopts.bar_stretch.entry(mi + 1).or_insert(1.0) *= g.f.unwrap_or(1.0) }
        }
        return;
    }
    if g.kind == "space" {
        if let Some(t) = g.tick { lopts.note_space.insert(t, g.f.unwrap_or(0.0)); }
        return;
    }
    let Some(s) = g.staff.and_then(|i| staves.get_mut(i - 1)) else { return };
    let chord_at = |s: &Staff, tick: i64, voice: Option<i64>| -> Option<model::EvRef> {
        for (mi, mm) in s.measures.iter().enumerate() {
            for (ei, ev) in mm.events.iter().enumerate() {
                if ev.chord && ev.tick == tick && ev.voice.unwrap_or(1) == voice.unwrap_or(1) { return Some(model::EvRef { mi, ei }) }
            }
        }
        None
    };
    let tick = g.tick.unwrap_or(0);
    if g.kind == "trill" {
        if let Some(r) = chord_at(s, tick, None).or_else(|| chord_at(s, tick, Some(2))) {
            let ev = s.ev_mut(r);
            if ev.orn.as_deref() == Some("tl") { ev.orn_end = g.e }
        }
        return;
    }
    let Some(m) = &g.mark else { return };
    let from = g.from.unwrap_or(0);
    match m.kind.as_str() {
        "dyn" => {
            for list in [Some(&mut s.dynamics), s.dynamics2.as_mut()].into_iter().flatten() {
                for dd in list.iter_mut() { if dd.t == from && Some(&dd.text) == m.label.as_ref() { dd.t = tick } }
            }
        }
        "text" => {
            let ev = chord_at(s, tick, g.voice);
            for tx in s.texts.iter_mut() { if tx.tick == from { tx.tick = tick; if let Some(r) = ev { tx.ev = r } } }
            lua_sort(&mut s.texts, |a, b| a.tick < b.tick);
        }
        "artic" => {
            let (Some(a), Some(b)) = (chord_at(s, from, g.voice), chord_at(s, tick, g.voice)) else { return };
            if m.name.as_deref() == Some("tremolo") {
                let tr = s.ev(a).tremolo;
                if s.ev(a).fingered > 0 { return }          // (it takes two chords: drawn there once it's dropped)
                s.ev_mut(a).tremolo = None;
                s.ev_mut(b).tremolo = tr;
            } else {
                let name = m.name.clone().unwrap_or_default();
                if let Some(list) = s.ev_mut(a).artic.as_mut() {
                    if let Some(i) = list.iter().position(|x| *x == name) { list.remove(i); }
                }
                s.ev_mut(b).artic.get_or_insert_with(Vec::new).push(name);
            }
        }
        _ => {}
    }
}

struct Kept {
    version: u64,
    with: String,               // (what its staves were built with besides its input)
    pristine: Option<Vec<Staff>>, // (a keyboard's, a group's: as built, before they're put together)
}

/// the timings of a rebuild (ms) and how much was built again
#[derive(Clone, Debug, Default)]
pub struct Rebuilt {
    pub model_ms: f64,
    pub layout_ms: f64,
    pub built: usize,
    pub kept: usize,
}

/// a notation lane's event whose MIDI differs: (its track's GUID, the lane, the tick)
pub type LaneDiff = (String, i64, f64);

#[derive(Default)]
pub struct Core {
    inputs: Vec<(String, Input)>,
    versions: HashMap<String, u64>,
    next_version: u64,
    pub measures: Vec<Measure>,
    pub mopts: model::Opts,
    model_version: u64,
    pub lopts: layout::Opts,
    pub page: Option<PageIn>,
    /// the slurs reshaped by hand (offsets) and flipped, by staff: (input key, grand part or 0) and tick
    pub shapes: crate::rebuild_opts::Shapes,
    kept: HashMap<String, Kept>,
    owners: Vec<(String, usize)>,
    undrag: Option<(usize, Staff)>,
    pub staves: Vec<Staff>,
    pub layout: Layout,
    pub pages: Option<Pages>,
    /// a name's width at 100 pixels (render.rs's TEXT_FONT), for the names' column when the page's settings leave
    /// it to the core (full_w < 0)
    pub name_w: Option<Box<dyn Fn(&str) -> f64>>,
    /// the hidden markings, by S.mark_key's keys: greyed out after each rebuild
    pub hidden: HashSet<String>,
    /// the selected notes being dragged up or down: (staff positions, the key's fifths), laid out
    /// moved (the editor's drag_steps and drag_fifths, set before each rebuild; was the script's
    /// copy of every input with them moved)
    pub steps: Option<(i64, i64)>,
    /// the notation lanes' events whose MIDI differs from the score,
    /// by the input whose reading found them (its key; kept while that input is), their
    /// markings flagged after each rebuild
    lane_diffs: HashMap<String, Vec<LaneDiff>>,
    /// the instruments (by key) whose markings play nothing: they have some, on no MIDI profile
    /// (kept while that input is: unplayed_warning)
    no_profile: HashSet<String>,
    /// the inputs whose selected notes changed since they were given (reselect), by key: each
    /// note's selection as given (as_read puts it back)
    given_sel: HashMap<String, Vec<Option<bool>>>,
    ids: Vec<String>,
    next_staff: u64,
    /// what a rebuild let go (the last layout, staves built again): freed by idle(), between edits
    garbage: Vec<(Layout, Vec<Vec<Staff>>)>,
}

impl Core {
    pub fn new() -> Core { Core::default() }

    /// an instrument's input (new, or changed): built again at the next rebuild
    pub fn set_input(&mut self, key: &str, input: Input) { self.set_input_read(key, input, Vec::new(), false) }
    /// an instrument's input as the core read it, with the lanes' events that reading found
    /// differing from the MIDI, and whether its markings play nothing, on no profile (neither
    /// known of an input the core didn't read: set_input)
    pub fn set_input_read(&mut self, key: &str, input: Input, diffs: Vec<LaneDiff>, no_profile: bool) {
        if no_profile { self.no_profile.insert(key.to_string()); } else { self.no_profile.remove(key); }
        if diffs.is_empty() { self.lane_diffs.remove(key); } else { self.lane_diffs.insert(key.to_string(), diffs); }
        self.given_sel.remove(key);
        self.next_version += 1;
        self.versions.insert(key.to_string(), self.next_version);
        match self.inputs.iter_mut().find(|(k, _)| k == key) {
            Some(slot) => slot.1 = input,
            None => self.inputs.push((key.to_string(), input)),
        }
    }
    /// the score's instruments, in order (inputs not named are let go)
    pub fn set_order(&mut self, keys: &[String]) {
        let mut by: HashMap<String, Input> = std::mem::take(&mut self.inputs).into_iter().collect();
        self.inputs = keys.iter().filter_map(|k| by.remove(k).map(|i| (k.clone(), i))).collect();
        self.versions.retain(|k, _| keys.contains(k));
        self.kept.retain(|k, _| keys.contains(k));
        self.lane_diffs.retain(|k, _| keys.contains(k));
        self.no_profile.retain(|k| keys.contains(k));
        self.given_sel.retain(|k, _| keys.contains(k));
    }
    /// the notes selected changed on the score as it's laid out (wire.rs's reselect; picked: by take
    /// and index): the inputs' too, so that a drag's steps are laid out from them without reading
    /// the notes again
    pub fn reselect(&mut self, picked: &HashSet<(String, i64)>) {
        let mut by: HashMap<&str, HashSet<i64>> = HashMap::new();
        for (take, i) in picked { by.entry(take).or_default().insert(*i); }
        for (key, inp) in &mut self.inputs {
            let now = |n: &model::InNote| n.id.as_ref().is_some_and(|id| by.get(&*id.take).is_some_and(|l| l.contains(&id.index)));
            if inp.notes.iter().all(|n| (n.sel == Some(true)) == now(n)) { continue }
            self.given_sel.entry(key.clone()).or_insert_with(|| inp.notes.iter().map(|n| n.sel).collect());
            for n in inp.notes.iter_mut() { n.sel = Some(now(n)) }
            self.next_version += 1;
            self.versions.insert(key.clone(), self.next_version);
        }
    }
    /// the score read again: an input not given again is as it was given, its selected notes too
    pub fn as_read(&mut self) {
        for (key, sel) in std::mem::take(&mut self.given_sel) {
            let Some((_, inp)) = self.inputs.iter_mut().find(|(k, _)| *k == key) else { continue };
            if inp.notes.iter().zip(&sel).all(|(n, s)| (n.sel == Some(true)) == (*s == Some(true))) { continue }
            for (n, s) in inp.notes.iter_mut().zip(sel) { n.sel = s }
            self.next_version += 1;
            self.versions.insert(key, self.next_version);
        }
    }
    /// what the ribbon warns of: the score's instruments with markings and no MIDI profile (None, or
    /// one not found), while the Link mode sends score changes to the MIDI; none: nothing to say
    pub fn unplayed_warning(&self, mode: crate::link::Mode) -> Option<String> {
        if !mode.pushes() { return None }
        let names: Vec<&str> = self.inputs.iter().filter(|(k, _)| self.no_profile.contains(k)).map(|(_, i)| i.name.as_str()).collect();
        (!names.is_empty()).then(|| format!("No MIDI profile: {} (See: Instrument Setup > MIDI Setup)", names.join(", ")))
    }
    /// the score's inputs as given, in order, by key
    pub fn inputs(&self) -> &[(String, Input)] { &self.inputs }
    /// a rebuild's settings (rebuild_opts.rs's, from the project and the editor) over these bars:
    /// every staff built again only when the bars or the model's options changed
    pub fn set_settings(&mut self, measures: &[Measure], s: crate::rebuild_opts::Settings) {
        if self.measures != measures || self.mopts != s.mopts { self.set_model(measures.to_vec(), s.mopts) }
        self.lopts = s.lopts;
        self.page = Some(s.page);
        self.hidden = s.hidden;
        self.shapes = s.shapes;
    }
    /// the bars and the model's options: every staff built again
    pub fn set_model(&mut self, measures: Vec<Measure>, opts: model::Opts) {
        self.measures = measures;
        self.mopts = opts;
        self.model_version += 1;
    }

    /// the model (what changed built again) and the layout (a page's lines when page is set)
    pub fn rebuild(&mut self, drag: Option<&Drag>) -> Rebuilt {
        let mut out = Rebuilt::default();
        let t0 = std::time::Instant::now();
        if self.garbage.len() > 2 { self.garbage.remove(0); }   // (idle not called: freed here)
        let score = model::score_key(self.inputs.iter().map(|(_, i)| i), &self.mopts);
        // a clef dragged: its staff's input (by the last rebuild's staves) and grand part
        let clef_drag = drag.filter(|g| g.kind == "mark" && g.mark.as_ref().is_some_and(|m| m.kind == "clef"))
            .and_then(|g| g.staff.filter(|&i| i >= 1 && i <= self.staves.len()).map(|i| (self.staff_owner(i - 1), g)));
        // the last staves, by the input they're of (a dragged staff's original put back)
        let mut old = std::mem::take(&mut self.staves);
        if let Some((i, st)) = self.undrag.take() { if i < old.len() { old[i] = st } }
        let mut chunks: HashMap<String, Vec<Staff>> = HashMap::new();
        let mut it = old.into_iter();
        for (k, n) in std::mem::take(&mut self.owners) { chunks.insert(k, it.by_ref().take(n).collect()); }
        let piece = self.mopts.piece.clone();
        let steps = self.steps.filter(|s| s.0 != 0);
        let mut staves = Vec::new();
        for (i, (key, inp)) in self.inputs.iter().enumerate() {
            let part = (i + 1) as i64;
            let mut moved = steps.and_then(|(n, f)| moved_input(inp, n, f));
            let mut dragged = if moved.is_some() { format!("|{steps:?}") } else { String::new() };
            if let Some(((_, part), g)) = clef_drag.as_ref().filter(|((k, _), _)| k == key) {
                let c = clef_moved(moved.as_ref().unwrap_or(inp), *part, g);
                dragged.push_str(&format!("|clef {:?}>{:?}", g.from, g.tick));
                moved = Some(c);
            }
            let inp = moved.as_ref().unwrap_or(inp);
            let (k, m) = match inp.key { Some(k) => (k, inp.minor), None => score };
            let pc = piece.as_ref().filter(|p| inp.notes.iter().any(|n| n.id.as_ref().map_or(false, |id| *id.take == *p.take)))
                .map(|p| format!("{}@{}", p.index, p.tick)).unwrap_or_default();
            let with = format!("{part}|{k}|{m:?}|{pc}|{}{dragged}", self.model_version);
            let version = self.versions.get(key).copied().unwrap_or(0);
            let reuse = self.kept.get(key).filter(|kp| kp.version == version && kp.with == with);
            let mut fresh = true;                   // (staves new to the layout: a version of their own)
            let mut list = match reuse {
                Some(kp) => {
                    out.kept += 1;
                    match &kp.pristine {
                        Some(p) => p.clone(),      // (put together again: as good as new, the Lua's too)
                        None => match chunks.remove(key) {
                            Some(l) => { fresh = false; l }
                            None => model::part_staves(inp, part, score, &self.measures, &self.mopts),
                        },
                    }
                }
                None => {
                    out.built += 1;
                    let list = model::part_staves(inp, part, score, &self.measures, &self.mopts);
                    let joined = list.iter().any(|s| s.grand_part.is_some() || s.group.is_some());
                    self.kept.insert(key.clone(), Kept { version, with, pristine: if joined { Some(list.clone()) } else { None } });
                    list
                }
            };
            if fresh { for s in list.iter_mut() { self.next_staff += 1; s.version = self.next_staff } }
            self.owners.push((key.clone(), list.len()));
            staves.extend(list);
        }
        model::join(&mut staves);
        for (i, st) in staves.iter_mut().enumerate() {
            let key = self.owners_key(i);
            if let Some((sh, fl)) = self.shapes.get(&(key, st.grand_part.unwrap_or(0))) {
                st.slur_shapes = sh.clone();
                st.slur_flips = fl.clone();
            } else {
                st.slur_shapes.clear();
                st.slur_flips.clear();
            }
        }
        let mut lopts = self.lopts.clone();
        if let Some(g) = drag {
            if g.kind != "bar" && g.kind != "space" && crate::barline_drag::Side::of_drag_kind(&g.kind).is_none() {
                if let Some(i) = g.staff.map(|s| s - 1).filter(|&i| i < staves.len()) {
                    self.undrag = Some((i, staves[i].clone()));
                    self.next_staff += 1;                 // (the dragged copy: a staff of its own)
                    staves[i].version = self.next_staff;
                }
            }
            with_drag(&mut staves, &self.measures, &mut lopts, g);
        }
        out.model_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let t1 = std::time::Instant::now();
        self.ids = (0..staves.len()).map(|i| self.staff_id(i, &staves)).collect();
        let mut page = self.page.as_ref().map(|p| self.page_in(p, &staves));
        // (a barline dragged on the pages: the rooms it moves, where it is)
        if let (Some(pin), Some(g)) = (page.as_mut(), drag) {
            let starts: Vec<i64> = self.measures.iter().map(|m| m.start).collect();
            if let (Some(t), Some(f)) = (g.tick, g.f) { crate::barline_drag::dragged(pin, &starts, &g.kind, t, f) }
        }
        let mut prev = std::mem::take(&mut self.layout);   // (its parts taken again where they can be)
        match &page {
            Some(pin) => {
                let (pg, lay) = pages::pages(&mut staves, &self.measures, &lopts, pin, Some(&mut prev));
                self.pages = Some(pg);
                self.layout = lay;
            }
            None => {
                self.pages = None;
                self.layout = layout::layout(&mut staves, &self.measures, &lopts, Some(&mut prev));
            }
        }
        self.flag_hidden();
        self.flag_diffs();
        out.layout_ms = t1.elapsed().as_secs_f64() * 1000.0;
        self.staves = staves;
        self.garbage.push((prev, chunks.into_values().collect()));   // (freed between edits: 1 to 3 ms)
        out
    }

    /// what the last rebuilds let go, freed (between edits: a frame with nothing to draw)
    pub fn idle(&mut self) { self.garbage.clear() }

    /// the staves' ids, as of the last rebuild (S.staff_id's: "" for a staff with no track)
    pub fn staff_ids(&self) -> &[String] { &self.ids }

    /// staff i's id (S.staff_id: its track's GUID and grand part; "" with no track)
    fn staff_id(&self, i: usize, staves: &[Staff]) -> String {
        let key = self.owners_key(i);
        match self.inputs.iter().find(|(k, _)| *k == key) {
            Some((_, inp)) if inp.track.is_some() => format!("{}:{}", inp.guid.as_deref().unwrap_or(""), staves[i].grand_part.unwrap_or(0)),
            _ => String::new(),
        }
    }

    /// a page's settings as laid out: the staves' ids, the names' widths (when left to the core)
    fn page_in(&self, p: &PageIn, staves: &[Staff]) -> PageIn {
        let mut p = p.clone();
        if p.ids.is_empty() { p.ids = self.ids.clone() }
        if p.full_w < 0.0 {
            let w = |s: &str| match &self.name_w { Some(f) => f(s), None => s.len() as f64 * 50.0 };
            let (mut full, mut short, mut i) = (0f64, 0f64, 0);
            while i < staves.len() {
                let span = staves[i].brace.unwrap_or(1).max(1) as usize;
                let name = &staves[i].name;
                if !name.is_empty() {
                    full = full.max(w(name) / 100.0 * pages::NAME_SIZE);
                    short = short.max(w(&staves[i].short_name()) / 100.0 * pages::NAME_SIZE);
                }
                i += span;
            }
            if full > 0.0 { full += pages::NAME_GAP; short += pages::NAME_GAP }
            p.full_w = full;
            p.short_w = short;
        }
        p
    }

    /// the hidden markings' prims flagged (R.flag_hidden), by their keys
    pub fn flag_hidden(&mut self) {
        let ids = &self.ids;
        let hidden = &self.hidden;
        let id = |i: usize| ids.get(i).filter(|s| !s.is_empty()).cloned();
        crate::query::flag_marks(&mut self.layout, &|_, m| !hidden.is_empty() && hidden.contains(&crate::query::mark_key(m, &id)), crate::query::Flag::Hidden);
    }

    /// the markings whose MIDI differs flagged (drawn as differing notes are, with Differences on):
    /// those the lanes' differing events make, on their tracks' staves
    pub fn flag_diffs(&mut self) {
        let ids = &self.ids;
        let diffs = &self.lane_diffs;
        let guid = |m: &crate::layout::MarkRec| m.staff.and_then(|s| s.checked_sub(1)).and_then(|s| ids.get(s)).map(|id| id.split(':').next().unwrap_or("").to_string());
        crate::query::flag_marks(&mut self.layout, &|_, m| {
            if diffs.is_empty() { return false }
            let Some(g) = guid(m).filter(|g| !g.is_empty()) else { return false };
            diffs.values().flatten().any(|(t, cc, tick)| *t == g && crate::query::lane_mark(m, *cc, !crate::link::READ_CCS.contains(cc), *tick))
        }, crate::query::Flag::Diff);
    }

    /// staff i's (input key, grand part or 0): what its slurs' shapes are kept by
    pub fn staff_owner(&self, i: usize) -> (String, i64) {
        (self.owners_key(i), self.staves.get(i).and_then(|s| s.grand_part).unwrap_or(0))
    }
    /// the input key staff i was built from
    fn owners_key(&self, i: usize) -> String {
        let mut n = 0;
        for (k, c) in &self.owners {
            n += c;
            if i < n { return k.clone() }
        }
        String::new()
    }
}

/// an input with a clef change of its staff (grand part `part`: 1 the upper, 2 the lower, else
/// its only one) moved from the drag's `from` to its `tick`, as it's dragged (one at `tick` already
/// replaced)
fn clef_moved(inp: &Input, part: i64, g: &Drag) -> Input {
    let mut c = inp.clone();
    let info = c.info.get_or_insert_with(Default::default);
    let list = match part { 1 => &mut info.upper_changes, 2 => &mut info.lower_changes, _ => &mut info.clef_changes };
    let (from, tick) = (g.from.unwrap_or(0), g.tick.unwrap_or(0));
    let mut clef = None;
    let mut changes = Vec::new();
    for ch in list.take().unwrap_or_default() {
        if ch.tick == from { clef = Some(ch.clef) } else if ch.tick != tick { changes.push(ch) }
    }
    if let Some(clef) = clef { changes.push(model::ClefChange { tick, clef }) }
    changes.sort_by_key(|ch| ch.tick);
    *list = Some(changes);
    c
}

/// an input with its selected notes moved `steps` staff positions in the key of `fifths` (their
/// spelling worked out again; a drum set's from drum to drum), as they're dragged up or down; None with none selected
fn moved_input(inp: &Input, steps: i64, fifths: i64) -> Option<Input> {
    if !inp.notes.iter().any(|n| n.sel == Some(true)) { return None }
    let mut c = inp.clone();
    let clef = match &inp.info { Some(i) => i.clef.clone(), None => crate::theory::instrument(&inp.name, &[]).clef };
    let drums = (clef.as_deref() == Some("drumset")).then(|| inp.drum_map());
    for n in c.notes.iter_mut().filter(|n| n.sel == Some(true)) {
        n.p = match &drums { Some(m) => m.stepped(n.p, steps), None => crate::edits::pitch_after_steps(n.p, steps, fifths) };
        n.spell = None;
    }
    Some(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pitches(c: &Core) -> Vec<i64> {
        c.staves[0].measures.iter().flat_map(|m| m.events.iter()).flat_map(|e| e.notes.iter().map(|n| n.pitch)).collect()
    }

    #[test]
    fn notes_dragged_up_laid_out_moved_then_as_they_are() {
        let mut c = Core::new();
        c.set_model(vec![Measure { start: 0, len: 1920, num: 4, den: 4 }], model::Opts::default());
        let inp: Input = serde_json::from_value(serde_json::json!({ "name": "Flute", "notes": [
            { "s": 0, "e": 960, "p": 60, "sel": true }, { "s": 960, "e": 1920, "p": 64 } ] })).unwrap();
        c.set_input("a", inp);
        c.set_order(&["a".to_string()]);
        c.rebuild(None);
        assert_eq!(pitches(&c), [60, 64]);
        c.steps = Some((2, 0));                          // (two steps up in C: E)
        let r = c.rebuild(None);
        assert_eq!((pitches(&c), r.built), (vec![64, 64], 1));
        assert_eq!(c.rebuild(None).kept, 1);             // (the same step again: kept)
        assert_eq!(pitches(&c), [64, 64]);
        c.steps = None;                                  // (let go: as they are)
        let r = c.rebuild(None);
        assert_eq!((pitches(&c), r.built), (vec![60, 64], 1));
        c.steps = Some((-1, -1));                        // (a step down in F: B flat)
        c.rebuild(None);
        assert_eq!(pitches(&c), [58, 64]);
    }

    #[test]
    fn a_reading_s_differences_kept_while_its_input_is() {
        let inp = |cc: serde_json::Value, guid: &str| -> Input {
            serde_json::from_value(serde_json::json!({ "name": "Flute", "track": guid, "guid": guid, "cc": cc, "dyn_cc": 11, "notes": [
                { "s": 0, "e": 960, "p": 72 }, { "s": 960, "e": 1920, "p": 74 } ] })).unwrap()
        };
        let slur = || serde_json::json!({ "19": [{ "t": 0, "v": 1, "shape": 0 }, { "t": 1919, "v": 0, "shape": 0 }] });
        let red = |c: &Core| -> bool { c.layout.prims.iter().any(|p| p.mdiff) };
        let mut c = Core::new();
        c.set_model(vec![Measure { start: 0, len: 3840, num: 4, den: 4 }], model::Opts::default());
        c.set_input_read("a", inp(slur(), "{A}"), vec![("{A}".into(), 19, 0.0)], false);
        c.set_input("b", inp(slur(), "{B}"));
        c.set_order(&["a".to_string(), "b".to_string()]);
        c.rebuild(None);
        assert!(c.layout.marks.iter().any(|m| m.kind == "slur" || m.kind == "legato"), "no slur laid out");
        assert!(red(&c));
        // another instrument given again (an edit there): a's kept
        c.set_input_read("b", inp(serde_json::json!({}), "{B}"), Vec::new(), false);
        c.rebuild(None);
        assert!(red(&c));
        // a hidden, then shown again without its reading: none known
        c.set_order(&["b".to_string()]);
        c.rebuild(None);
        assert!(!red(&c) && c.lane_diffs.is_empty());
        c.set_input_read("a", inp(slur(), "{A}"), vec![("{A}".into(), 19, 0.0)], false);
        c.rebuild(None);
        assert!(red(&c));
        // a read again, its MIDI as the score has it: none
        c.set_input_read("a", inp(slur(), "{A}"), Vec::new(), false);
        c.rebuild(None);
        assert!(!red(&c));
    }

    #[test]
    fn instruments_with_no_profile_warned_of_until_read_again() {
        use crate::link::Mode;
        let inp = |name: &str| -> Input { serde_json::from_value(serde_json::json!({ "name": name, "notes": [] })).unwrap() };
        let mut c = Core::new();
        assert_eq!(c.unplayed_warning(Mode::Bi), None);
        c.set_input_read("b", inp("Oboe"), Vec::new(), true);
        c.set_input_read("a", inp("Flute"), Vec::new(), true);
        c.set_input_read("c", inp("Cello"), Vec::new(), false);
        c.set_order(&["a".to_string(), "b".to_string(), "c".to_string()]);
        let want = Some("No MIDI profile: Flute, Oboe (See: Instrument Setup > MIDI Setup)".to_string());
        assert_eq!(c.unplayed_warning(Mode::Bi), want, "in the score's order");
        assert_eq!(c.unplayed_warning(Mode::Push), want);
        assert_eq!((c.unplayed_warning(Mode::Off), c.unplayed_warning(Mode::Pull)), (None, None), "nothing is sent to the MIDI");
        // another instrument read again (an edit there): still warned of; the flute given a profile: not
        c.set_input_read("c", inp("Cello"), Vec::new(), false);
        assert_eq!(c.unplayed_warning(Mode::Bi), want);
        c.set_input_read("a", inp("Flute"), Vec::new(), false);
        assert!(c.unplayed_warning(Mode::Bi).unwrap().starts_with("No MIDI profile: Oboe ("));
        // hidden: not in the score
        c.set_order(&["a".to_string(), "c".to_string()]);
        assert_eq!(c.unplayed_warning(Mode::Bi), None);
    }

    #[test]
    fn notes_selected_since_the_reading_are_the_ones_dragged() {
        let note = |i: i64, sel: bool| serde_json::json!({ "s": i * 960, "e": (i + 1) * 960, "p": 60 + 2 * i, "sel": sel, "id": { "take": "p1", "index": i } });
        let inp: Input = serde_json::from_value(serde_json::json!({ "name": "Flute", "notes": [note(0, true), note(1, false)] })).unwrap();
        let mut c = Core::new();
        c.set_model(vec![Measure { start: 0, len: 3840, num: 4, den: 4 }], model::Opts::default());
        c.set_input("a", inp.clone());
        c.set_order(&["a".to_string()]);
        c.rebuild(None);
        c.steps = Some((1, 0));
        c.rebuild(None);
        assert_eq!(pitches(&c), [62, 62], "the first dragged");
        // the second selected instead, on the score as laid out: it's the one dragged
        c.steps = None;
        let picked = |l: &[i64]| l.iter().map(|&i| ("p1".to_string(), i)).collect::<HashSet<_>>();
        c.reselect(&picked(&[1]));
        c.steps = Some((1, 0));
        c.rebuild(None);
        assert_eq!(pitches(&c), [60, 64]);
        c.steps = None;
        // the same ones again: nothing to build
        c.rebuild(None);
        c.reselect(&picked(&[1]));
        assert_eq!(c.rebuild(None).built, 0);
        // read again, not given again (the first selected there again): as it was given
        c.as_read();
        assert_eq!(c.rebuild(None).built, 1);
        c.steps = Some((1, 0));
        c.rebuild(None);
        assert_eq!(pitches(&c), [62, 62]);
        // given again: that reading's own
        c.steps = None;
        c.reselect(&picked(&[]));
        c.set_input("a", inp);
        c.as_read();
        assert_eq!(c.inputs[0].1.notes.iter().map(|n| n.sel).collect::<Vec<_>>(), [Some(true), Some(false)]);
    }

    #[test]
    fn a_clef_dragged_moves_its_change() {
        let inp: Input = serde_json::from_value(serde_json::json!({ "name": "Cello", "notes": [],
            "info": { "clef": "bass", "clef_changes": [{ "tick": 960, "clef": "tenor" }, { "tick": 3840, "clef": "bass" }] } })).unwrap();
        let g = Drag { kind: "mark".into(), mark: Some(DragMark { kind: "clef".into(), ..Default::default() }), staff: Some(1),
                       from: Some(960), tick: Some(1920), ..Default::default() };
        let ticks = |i: &Input| i.info.as_ref().unwrap().clef_changes.as_ref().unwrap().iter()
            .map(|c| (c.tick, c.clef.clone())).collect::<Vec<_>>();
        assert_eq!(ticks(&clef_moved(&inp, 0, &g)), [(1920, "tenor".to_string()), (3840, "bass".to_string())]);
        // onto another change: it's replaced
        let g2 = Drag { tick: Some(3840), ..g.clone() };
        assert_eq!(ticks(&clef_moved(&inp, 0, &g2)), [(3840, "tenor".to_string())]);
        // in the core: the staff found by the last rebuild's, built again with it moved, then as it is
        let mut c = Core::new();
        c.set_model((0..3).map(|i| Measure { start: i * 1920, len: 1920, num: 4, den: 4 }).collect(), model::Opts::default());
        c.set_input("a", inp);
        c.set_order(&["a".to_string()]);
        c.rebuild(None);
        let at = |c: &Core| c.staves[0].clef_changes.iter().map(|x| x.tick).collect::<Vec<_>>();
        assert_eq!(at(&c), [960, 3840]);
        assert_eq!(c.rebuild(Some(&g)).built, 1);
        assert_eq!(at(&c), [1920, 3840]);
        assert_eq!(c.rebuild(None).built, 1);
        assert_eq!(at(&c), [960, 3840]);
    }
}
