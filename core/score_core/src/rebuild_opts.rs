//! What a rebuild lays the score out with besides its inputs and bars:
//! the model's options (the score's key, kept with the project or
//! worked out from the notes; the key changes; whether the notes are written pitch; one piece of
//! a tied note selected on its own), the layout's (the tempo markings, the bars resized by hand, the
//! room before notes by hand, the room below a staff by hand, the default gaps, the bar numbers, each staff's room as first
//! spaced, kept with the project) and the page's (the staff's size, the breaks, the bars kept on a line or a page, the
//! credits, the staves hidden when empty, the room above a staff on a line), the hidden markings,
//! and the slurs reshaped and flipped by hand. Read from the project and the tracks through the
//! host and from the editor's state. Was the script's `rebuild()` (Score Editor.lua), which read
//! them each rebuild and sent them as JSON (`ScoreCore_SetProject`, `ScoreCore_SetHidden`; the
//! shapes score/core.lua's, `ScoreCore_SetShapes`), and its `keep_extents`.

use std::collections::{HashMap, HashSet};

use score_host::{Host, Track};

use crate::editor::Editor;
use crate::layout::{self, extent_key, Layout};
use crate::model::{self, Input, KeyChange, Measure, Piece};
use crate::pages::{Credits, PageIn};
use crate::project::{self, num_eq};
use crate::reads::Reads;
use crate::track::{self, tonumber, Num};

/// what a track's staff shows in a MIDI lane under it (P_EXT:ScoreEditor.lane): "velocity", or nothing (none)
pub const LANE_KEY: &str = "ScoreEditor.lane";
/// ...the last it showed, kept while it's closed (opened again as it was)
pub const LANE_LAST: &str = "ScoreEditor.lane_last";

/// each staff's room above and below as first spaced, kept with the project (STAFF_ROOM): "<its id>=<above>,<below>;"
/// a staff, its id its track's GUID and grand-staff part (as the line gaps have it). Not in the layout's undo mirror
/// (history.rs): a build that knows fewer keys there can't read the mirror
pub const STAFF_ROOM: &str = "staff_room";

/// the staves' room the project keeps, by staff id
pub fn staff_room(h: &dyn Host) -> Vec<(String, (f64, f64))> {
    let v = lossy(&text(h, STAFF_ROOM));
    v.split(';').filter_map(|e| {
        let (id, ab) = e.rsplit_once('=')?;
        let (a, b) = ab.split_once(',')?;
        let num = |t: &str| t.trim().parse::<f64>().ok().filter(|v| v.is_finite());
        let (a, b) = (num(a)?, num(b)?);
        (!id.is_empty()).then(|| (id.to_string(), (a, b)))
    }).collect()
}
fn staff_room_text(kept: &[(String, (f64, f64))]) -> Vec<u8> {
    let mut parts: Vec<String> = kept.iter().map(|(id, (a, b))| format!("{id}={a},{b};")).collect();
    parts.sort();
    parts.concat().into_bytes()
}

/// what a MIDI lane shows: its notes' velocities, or a controller (0-127) on MIDI channel 1
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane { Velocity, Cc(i64) }
impl Lane {
    /// as the track's setting writes it ("velocity", "cc:11")
    pub fn key(self) -> String { match self { Lane::Velocity => "velocity".into(), Lane::Cc(n) => format!("cc:{n}") } }
    /// as its picker shows it, beside the lane (short: the names' column is narrow)
    pub fn short(self) -> String { match self { Lane::Velocity => "Velocity".into(), Lane::Cc(n) => format!("CC{n}") } }
    /// as its picker's menu names it
    pub fn name(self) -> String {
        match self {
            Lane::Velocity => "Velocity".into(),
            Lane::Cc(n) => match CC_NAMES.iter().find(|c| c.0 == n) { Some((_, name)) => format!("CC{n} {name}"), None => format!("CC{n}") },
        }
    }
}
/// the controllers named in a lane's picker
pub const CC_NAMES: [(i64, &str); 6] = [(1, "Modulation"), (2, "Breath"), (7, "Volume"), (11, "Expression"), (21, "Dynamics"), (64, "Sustain")];
/// a track's lane setting read (none: no lane open, or not one of these)
pub fn lane_of(v: Option<&[u8]>) -> Option<Lane> {
    match v? {
        b"velocity" => Some(Lane::Velocity),
        v => std::str::from_utf8(v.strip_prefix(b"cc:")?).ok()?.parse().ok().filter(|n| (0..128).contains(n)).map(Lane::Cc),
    }
}
/// a track's controller cc on MIDI channel 1, as a lane shows it: each unmuted take's points in it, in time order
pub fn lane_points(h: &dyn Host, t: Track, cc: i64) -> Vec<layout::CcPt> {
    let mut out = Vec::new();
    for (_, clip) in h.track_items(t) {
        if h.clip_muted(clip) { continue }
        let Some((s, e)) = h.clip_span(clip) else { continue };
        for c in h.ccs(clip) {
            if c.muted || c.chanmsg != 0xB0 || c.msg2 as i64 != cc || c.chan != 0 { continue }
            let Some(q) = h.clip_qn(clip, c.ppq).filter(|&q| q >= s - 1e-9 && q < e) else { continue };
            out.push(layout::CcPt { t: q * crate::theory::TPQ as f64, v: c.msg3 as i64, shape: c.shape as i64, clip: clip.0 as usize, index: c.index });
        }
    }
    out.sort_by(|a, b| a.t.total_cmp(&b.t));
    out
}

/// the score's time: its bars and tempo markings; and whether empty bars are drawn as multi-bar
/// rests (a part shown, parts.rs, or the tests asking for them)
#[derive(Clone, Debug, Default)]
pub struct Readings {
    pub measures: Vec<Measure>,
    pub tempos: Vec<layout::Tempo>,
    pub multirest: bool,
}

impl Readings {
    /// read from the project, the music ending at tick `last` (the inputs' notes and items)
    pub fn read(h: &dyn Host, reads: &mut Reads, last: f64, multirest: bool) -> Result<Readings, String> {
        let (measures, tempos) = reads.bars(h, last)?;
        Ok(Readings { measures, tempos, multirest: multirest || !crate::parts::shown(h).is_empty() })
    }
}

/// a rebuild's settings (see the module's comment)
#[derive(Clone, Debug)]
pub struct Settings {
    pub mopts: model::Opts,
    pub lopts: layout::Opts,
    pub page: PageIn,
    pub hidden: HashSet<String>,
    /// the score's key as shown ("fifths,minor": the script's st.score_key, which the first edit
    /// keeps with the project)
    pub score_key: String,
    /// the slurs reshaped by hand (offsets) and flipped, by staff: (input key, grand part or 0)
    /// and tick (Core::shapes)
    pub shapes: Shapes,
}

/// the slurs reshaped by hand and flipped, by staff (Core::shapes)
pub type Shapes = HashMap<(String, i64), (HashMap<i64, Vec<f64>>, HashMap<i64, bool>)>;

/// each grand part's track key of its slurs (0: the staff's own; S.slur_shapes, S.slur_flips)
const SLUR_KEYS: [&str; 3] = ["slurs", "slurs_upper", "slurs_lower"];

/// the slurs reshaped and flipped on a track, by grand part (none for a part with neither)
fn track_shapes(h: &dyn Host, t: Track, key: &str, out: &mut Shapes) {
    for (part, which) in SLUR_KEYS.iter().enumerate() {
        let sh: HashMap<i64, Vec<f64>> = track::slur_shapes(h, t, which).into_iter().map(|(k, o)| (k, o.iter().map(|n| n.f()).collect())).collect();
        let fl: HashMap<i64, bool> = track::slur_flips(h, t, which).into_iter().map(|k| (k, true)).collect();
        if !sh.is_empty() || !fl.is_empty() { out.insert((key.to_string(), part as i64), (sh, fl)); }
    }
}

fn text(h: &dyn Host, key: &str) -> Vec<u8> { project::text(h, key) }
fn lossy(b: &[u8]) -> String { String::from_utf8_lossy(b).into_owned() }
fn int(n: Num) -> i64 { match project::key(n) { Num::I(v) => v, Num::F(f) => f as i64 } }
/// a 0-based bar read from the project as the 1-based bar after it (n + 1, as the Lua's table key):
/// none where the editor's JSON would have none (not a whole number, below 0)
fn bar_after(n: Num) -> Option<usize> {
    match project::key(n) {
        Num::I(v) => v.checked_add(1).filter(|&b| b >= 0).map(|b| b as usize),
        Num::F(f) => { let b = f + 1.0; (b.fract() == 0.0 && b >= 0.0 && b < 1e15).then_some(b as usize) }
    }
}
fn finite(n: Num) -> Option<f64> { Some(n.f()).filter(|v| v.is_finite()) }

/// "^(%-?%d+),([01])$": the score's key as the project keeps it
fn kept_key(v: &[u8]) -> Option<(&[u8], bool)> {
    let comma = v.iter().position(|&c| c == b',')?;
    let (f, rest) = (&v[..comma], &v[comma + 1..]);
    let digits = f.strip_prefix(b"-").unwrap_or(f);
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) { return None }
    match rest { b"0" => Some((f, false)), b"1" => Some((f, true)), _ => None }
}

/// one piece of a tied note selected on its own (the editor's piece_tick), while that note is the
/// only one selected: let go (the editor's version moved) when it isn't
fn piece(ed: &mut Editor, inputs: &[(String, Input)]) -> Option<Piece> {
    let t = ed.piece_tick?;
    let (mut count, mut only) = (0, None);
    for (_, inp) in inputs {
        for n in &inp.notes { if n.sel == Some(true) { count += 1; only = Some(n) } }
    }
    match only {
        Some(n) if count == 1 && n.id.is_some() && n.s as f64 <= t && t < n.e as f64 => {
            let id = n.id.as_ref().unwrap();
            Some(Piece { take: id.take.to_string(), index: id.index, tick: t as i64 })
        }
        _ => {
            ed.piece_tick = None;
            ed.version += 1;
            None
        }
    }
}

/// the tracks by their GUID (the inputs name theirs by it)
pub(crate) fn tracks_by_guid(h: &dyn Host) -> HashMap<String, Track> {
    let mut out = HashMap::new();
    for i in 0..h.track_count().unwrap_or(0) {
        if let Some(t) = h.track_at(i) {
            if let Some(g) = h.track_guid(t) { out.entry(g).or_insert(t); }
        }
    }
    out
}

/// the settings of a rebuild of `inputs` (the core's, as given) over the readings' bars
pub fn settings(h: &dyn Host, ed: &mut Editor, inputs: &[(String, Input)], rd: &Readings) -> Result<Settings, String> {
    // the score's key (where no staff sets its own): worked out from the notes until the first
    // edit, which keeps it with the project (score_key): entering notes never changes it
    let kept = text(h, "score_key");
    let (fifths, minor, score_key) = match kept_key(&kept) {
        Some((f, m)) => {
            let s = lossy(f);
            (s.parse::<i64>().unwrap_or(0), m, format!("{s},{}", if m { 1 } else { 0 }))
        }
        None => {
            let (k, m) = model::score_key(inputs.iter().map(|(_, i)| i), &model::Opts::default());
            let m = m.unwrap_or(false);
            (k, m, format!("{k},{}", if m { 1 } else { 0 }))
        }
    };
    let keys = project::key_changes(h).into_iter().map(|(b, f)| KeyChange { bar: int(b), fifths: int(f) }).collect();
    let mopts = model::Opts {
        grid: 0,
        keys: Some(keys),
        piece: piece(ed, inputs),
        key: Some(fifths),
        minor: Some(minor),
        written: text(h, "written") == b"1",
        cues: !crate::parts::shown(h).is_empty(),
        cue_scale: Some(ed.cue_scale),
    };

    // (each staff's room as the project keeps it, given to the editor before its own first spacing: as the
    // session that spaced it had it, whatever this one's first layout would make of the notes)
    let kept = staff_room(h);
    for (_, inp) in inputs.iter().filter(|_| !kept.is_empty()) {
        let (Some(name), Some(guid)) = (&inp.track, &inp.guid) else { continue };
        for (id, e) in &kept {
            let Some(part) = id.strip_prefix(guid.as_str()).and_then(|r| r.strip_prefix(':')).and_then(|p| p.parse::<i64>().ok()) else { continue };
            ed.staff_extents.entry(extent_key(name, Some(part))).or_insert(*e);
        }
    }
    let unmeasured = crate::unmeasured::among(h, &rd.measures);
    let mut lopts = layout::Opts {
        tempos: rd.tempos.clone(),
        spacing: 1.0,
        multirest: rd.multirest,
        time_syms: crate::time_symbols::among(h, &rd.measures, &unmeasured),
        unmeasured,
        default_staff_gap: Some(ed.default_staff_gap),
        folder_gap: Some(ed.default_group_gap),
        cue_scale: Some(ed.cue_scale),
        stem_len: Some(ed.stem_len),
        bar_numbers: lossy(&text(h, "bar_numbers")),
        bar_numbers_dy: tonumber(&text(h, "bar_numbers_dy")).and_then(finite).unwrap_or(0.0),
        staff_extents: ed.staff_extents.clone(),
        ..Default::default()
    };
    // room below a staff by hand (its name's menu), its MIDI lane, and its slurs reshaped and flipped, by its track
    let mut shapes = Shapes::new();
    if inputs.iter().any(|(_, i)| i.track.is_some()) {
        let by_guid = tracks_by_guid(h);
        for (key, inp) in inputs {
            let (Some(name), Some(guid)) = (&inp.track, &inp.guid) else { continue };
            let Some(&t) = by_guid.get(guid) else { continue };
            let g = h.track_get_bytes(t, "ScoreEditor.gap").unwrap_or_default();   // (P_EXT:ScoreEditor.gap)
            if let Some(g) = tonumber(&g).and_then(finite) { lopts.staff_gap.insert(name.clone(), g); }
            match lane_of(h.track_get_bytes(t, LANE_KEY).as_deref()) {
                Some(Lane::Velocity) => { lopts.lanes.insert(name.clone()); }
                Some(Lane::Cc(cc)) => {
                    lopts.lanes.insert(name.clone());
                    lopts.lane_cc.insert(name.clone(), layout::LaneCc { cc, pts: lane_points(h, t, cc) });
                }
                None => {}
            }
            track_shapes(h, t, key, &mut shapes);
        }
    }
    // bars resized by hand (a factor on each one's note spacing, by where it starts)
    let widths = project::bar_widths(h)?;
    for (mi, m) in rd.measures.iter().enumerate() {
        if let Some(f) = widths.iter().find(|(k, _)| num_eq(*k, Num::I(m.start))).and_then(|(_, f)| finite(*f)) {
            lopts.bar_stretch.insert(mi + 1, f);
        }
    }
    // the room by hand before the notes at a tick (a note dragged sideways)
    lopts.note_space = project::note_space(h).into_iter().collect();

    // the page: the breaks after bar mi (1-based), the bars kept on its line with the next, those
    // kept on its page with the next. Focus on staves lays its staves out afresh: none of the page's
    // formatting (the breaks, the bars kept together, the staves hidden, the room set by hand or by
    // Even layout and Fit to page), made for every staff, is read
    let formatted = ed.focus.is_none();
    let (mut breaks, mut keep, mut hold) = (HashMap::new(), Vec::new(), Vec::new());
    for (n, k) in project::breaks(h).into_iter().filter(|_| formatted) {
        let Some(mi) = bar_after(n) else { continue };
        if k == b"keep" { keep.push(mi) } else { breaks.insert(mi, lossy(&k)); }
    }
    for n in project::page_holds(h).into_iter().filter(|_| formatted) { if let Some(mi) = bar_after(n) { hold.push(mi) } }
    keep.sort_unstable();
    keep.dedup();
    hold.sort_unstable();
    hold.dedup();
    let mut credits = Credits::default();
    for (k, v) in project::credits(h) {
        let v = v.map(|v| lossy(&v));
        match k { "title" => credits.title = v, "subtitle" => credits.subtitle = v, "composer" => credits.composer = v, _ => credits.lyricist = v }
    }
    // (a part: its name at the head of page 1, not before its lines; a multi-bar rest ends at a break)
    credits.part = crate::parts::name(h);
    let names = if credits.part.is_some() { 0.0 } else { -1.0 };
    lopts.repeats = crate::repeats::of(h);
    lopts.breaks = breaks.keys().copied().chain(crate::repeats::apart(&lopts.repeats)).collect();
    let mut hide = if formatted { project::hide_staves(h) } else { Vec::new() };
    hide.sort();
    hide.dedup();
    let line_gaps = project::line_gaps(h).into_iter().filter(|_| formatted).filter_map(|(k, n)| finite(n).map(|g| (lossy(&k), g))).collect();
    // the room barlines dragged moved, by the bar (1-based) starting at each tick
    let by_bar = |key: &str| -> HashMap<usize, f64> {
        project::room(h, key).into_iter().filter(|_| formatted)
            .filter_map(|(t, s)| Some((rd.measures.iter().position(|m| m.start == t)? + 1, s))).collect()
    };
    let page = PageIn {
        staff_mm: ed.staff_mm,
        paper: ed.paper(),
        breaks,
        keep,
        hold,
        system_gap: 0.0,
        credits,
        hide: hide.iter().map(|k| lossy(k)).collect(),
        line_gaps,
        ids: Vec::new(),                            // (the staves' ids, the names' room: the core's)
        full_w: names,
        short_w: names,
        bar_room: by_bar(project::BAR_ROOM),
        line_before: by_bar(project::LINE_BEFORE),
        line_after: by_bar(project::LINE_AFTER),
    };
    let hidden = project::hidden_marks(h).iter().map(|k| lossy(k)).collect();
    Ok(Settings { mopts, lopts, page, hidden, score_key, shapes })
}

/// each staff's room above and below as its staves were first spaced, kept by the editor and given
/// to every layout after, so that what an edit leaves too close shows, as in Sibelius, until moved by
/// hand or Optimize layout; and kept with the project the first time (by the staves' ids, `ids`:
/// the layout's staves'), so that a session after this one, or another machine, lays the staves out
/// as this one did, the room by hand added to the same. What's to be written to the project, if anything
pub fn keep_extents(h: &dyn Host, ed: &mut Editor, lay: &Layout, ids: &[String]) -> project::Writes {
    let mut kept = staff_room(h);
    let mut more = false;
    for (i, s) in lay.staves.iter().enumerate() {
        let (Some(track), Some(e)) = (&s.track, lay.staff_extents.get(i)) else { continue };
        let e = *ed.staff_extents.entry(extent_key(track, s.grand_part)).or_insert(*e);
        if let Some(id) = ids.get(i).filter(|id| !id.is_empty() && !kept.iter().any(|k| k.0 == **id)) {
            kept.push((id.clone(), e));
            more = true;
        }
    }
    if more { vec![(STAFF_ROOM.into(), staff_room_text(&kept))] } else { Vec::new() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use score_host::{Cc, Clip};

    /// a project's stored data, and its tracks' (by GUID: "{guid-i}")
    #[derive(Default)]
    struct FakeHost { proj: RefCell<HashMap<String, Vec<u8>>>, tracks: Vec<HashMap<String, Vec<u8>>> }
    impl Host for FakeHost {
        fn clip_get(&self, _: Clip, _: &str) -> Option<String> { None }
        fn clip_set(&self, _: Clip, _: &str, _: &str) -> bool { false }
        fn midi_hash(&self, _: Clip) -> Option<String> { None }
        fn ccs(&self, _: Clip) -> Vec<Cc> { Vec::new() }
        fn cc_insert(&self, _: Clip, _: &Cc) -> bool { false }
        fn cc_delete(&self, _: Clip, _: i32) -> bool { false }
        fn cc_set_shape(&self, _: Clip, _: i32, _: i32, _: f64) -> bool { false }
        fn cc_sort(&self, _: Clip) {}
        fn project_get_bytes(&self, s: &str, k: &str) -> Option<Vec<u8>> {
            self.proj.borrow().get(&format!("{s}/{k}")).filter(|v| !v.is_empty()).cloned()
        }
        fn project_set_bytes(&self, s: &str, k: &str, v: &[u8]) -> bool { self.proj.borrow_mut().insert(format!("{s}/{k}"), v.to_vec()); true }
        fn track_count(&self) -> Option<i32> { Some(self.tracks.len() as i32) }
        fn track_at(&self, i: i32) -> Option<Track> { ((i as usize) < self.tracks.len()).then(|| Track((i as usize + 1) as *mut _)) }
        fn track_guid(&self, t: Track) -> Option<String> { Some(format!("{{guid-{}}}", t.0 as usize)) }
        fn track_get_bytes(&self, t: Track, k: &str) -> Option<Vec<u8>> { self.tracks.get(t.0 as usize - 1)?.get(k).cloned() }
    }

    #[test]
    fn the_score_key_kept_or_worked_out() {
        assert_eq!(kept_key(b"-3,1"), Some((&b"-3"[..], true)));
        assert_eq!(kept_key(b"2,0"), Some((&b"2"[..], false)));
        assert_eq!(kept_key(b"2,2"), None);
        assert_eq!(kept_key(b"x,0"), None);
        assert_eq!(kept_key(b""), None);
        let h = FakeHost::default();
        let mut ed = Editor::default();
        let rd = Readings { measures: vec![Measure { start: 0, len: 3840, num: 4, den: 4 }], tempos: vec![], multirest: false };
        let s = settings(&h, &mut ed, &[], &rd).unwrap();
        assert_eq!(s.score_key, "0,0");
        assert_eq!(s.mopts.key, Some(0));
        h.project_set_bytes("ScoreEditor", "score_key", b"-2,1");
        let s = settings(&h, &mut ed, &[], &rd).unwrap();
        assert_eq!((s.score_key.as_str(), s.mopts.key, s.mopts.minor), ("-2,1", Some(-2), Some(true)));
    }

    #[test]
    fn the_project_s_settings_read() {
        let h = FakeHost::default();
        for (k, v) in [("breaks", "0:line 2:page 3:keep 4:hold"), ("bar_widths", "4:1.5"), ("hide_staves", "2:g:0 1:g:0 2:g:0"),
                       ("line_gaps", "1:g:0=2.5;"), ("credit_title", "T"), ("bar_numbers", "system"), ("bar_numbers_dy", "1.5"),
                       ("hidden_marks", "a\nb"), ("written", "1"), ("keys", "2:-1 0:3")] {
            h.project_set_bytes("ScoreEditor", k, v.as_bytes());
        }
        let mut ed = Editor { staff_mm: 6.0, default_staff_gap: 2.0, ..Editor::default() };
        let m = |start| Measure { start, len: 3840, num: 4, den: 4 };
        let rd = Readings { measures: vec![m(0), m(3840), m(7680)], tempos: vec![], multirest: false };
        let s = settings(&h, &mut ed, &[], &rd).unwrap();
        assert_eq!(s.page.breaks, HashMap::from([(1, "line".to_string()), (3, "page".to_string())]));
        assert_eq!((s.page.keep.clone(), s.page.hold.clone()), (vec![4], vec![5]));
        assert_eq!(s.page.hide, vec!["1:g:0".to_string(), "2:g:0".to_string()]);
        assert_eq!(s.page.credits.title.as_deref(), Some("T"));
        assert_eq!(s.page.credits.composer, None);
        assert_eq!(s.page.staff_mm, 6.0);
        assert_eq!(s.lopts.bar_stretch, HashMap::from([(2, 1.5)]));
        assert_eq!((s.lopts.bar_numbers.as_str(), s.lopts.bar_numbers_dy), ("system", 1.5));
        assert_eq!(s.lopts.default_staff_gap, Some(2.0));
        assert_eq!(s.hidden, HashSet::from(["a".to_string(), "b".to_string()]));
        assert!(s.mopts.written);
        let keys: Vec<(i64, i64)> = s.mopts.keys.unwrap().iter().map(|k| (k.bar, k.fifths)).collect();
        assert_eq!(keys, vec![(0, 3), (2, -1)]);
        assert!(!s.page.line_gaps.is_empty() && s.lopts.breaks.contains(&1));
        // (Focus on staves: the page's formatting not read; the rest as it was)
        ed.set_focus(Some(HashSet::from(["{guid-1}".to_string()])));
        let s = settings(&h, &mut ed, &[], &rd).unwrap();
        assert!(s.page.breaks.is_empty() && s.page.keep.is_empty() && s.page.hold.is_empty());
        assert!(s.page.hide.is_empty() && s.page.line_gaps.is_empty() && s.lopts.breaks.is_empty());
        assert_eq!((s.lopts.bar_stretch, s.page.credits.title.as_deref()), (HashMap::from([(2, 1.5)]), Some("T")));
    }

    #[test]
    fn a_staff_s_gap_read_from_its_track() {
        let gap = |v: &str| HashMap::from([("ScoreEditor.gap".to_string(), v.as_bytes().to_vec())]);
        let h = FakeHost { tracks: vec![HashMap::new(), gap("2"), gap("x")], ..Default::default() };
        let input = |track: &str, guid: &str| -> (String, Input) {
            (track.into(), serde_json::from_value(serde_json::json!({ "name": "I", "track": track, "guid": guid })).unwrap())
        };
        let rd = Readings { measures: vec![Measure { start: 0, len: 3840, num: 4, den: 4 }], tempos: vec![], multirest: false };
        let inputs = [input("p1", "{guid-1}"), input("p2", "{guid-2}"), input("p3", "{guid-3}"), input("p4", "{guid-9}")];
        let s = settings(&h, &mut Editor::default(), &inputs, &rd).unwrap();
        assert_eq!(s.lopts.staff_gap, HashMap::from([("p2".to_string(), 2.0)]));
    }

    #[test]
    fn a_staff_s_slurs_reshaped_and_flipped_read_from_its_track() {
        let ext = |kv: &[(&str, &str)]| -> HashMap<String, Vec<u8>> {
            kv.iter().map(|(k, v)| (format!("ScoreEditor.{k}"), v.as_bytes().to_vec())).collect()
        };
        let h = FakeHost { tracks: vec![
            ext(&[("slurs", "1:0,0,0,0,0,0,0,1.5;2:1,2;"), ("slurs_lower_flip", "2 3")]),
            HashMap::new(),
        ], ..Default::default() };
        let input = |track: &str, guid: &str| -> (String, Input) {
            (track.into(), serde_json::from_value(serde_json::json!({ "name": "I", "track": track, "guid": guid })).unwrap())
        };
        let rd = Readings { measures: vec![Measure { start: 0, len: 3840, num: 4, den: 4 }], tempos: vec![], multirest: false };
        let s = settings(&h, &mut Editor::default(), &[input("p1", "{guid-1}"), input("p2", "{guid-2}")], &rd).unwrap();
        // (a shape of other than 8 numbers isn't one; the parts with neither aren't there)
        let want: Shapes = HashMap::from([
            (("p1".to_string(), 0), (HashMap::from([(960, vec![0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.5])]), HashMap::new())),
            (("p1".to_string(), 2), (HashMap::new(), HashMap::from([(1920, true), (2880, true)]))),
        ]);
        assert_eq!(s.shapes, want);
    }

    #[test]
    fn a_tied_note_s_piece_while_it_s_the_only_one_selected() {
        let h = FakeHost::default();
        let rd = Readings { measures: vec![Measure { start: 0, len: 3840, num: 4, den: 4 }], tempos: vec![], multirest: false };
        let input = |sel2: bool| -> Vec<(String, Input)> {
            let v = serde_json::json!({ "name": "Flute", "notes": [
                { "s": 0, "e": 5760, "p": 72, "sel": true, "id": { "take": "p1", "index": 0 } },
                { "s": 5760, "e": 6720, "p": 74, "sel": sel2, "id": { "take": "p1", "index": 1 } } ] });
            vec![("p9".into(), serde_json::from_value(v).unwrap())]
        };
        let mut ed = Editor { piece_tick: Some(3840.0), ..Editor::default() };
        let p = settings(&h, &mut ed, &input(false), &rd).unwrap().mopts.piece.unwrap();
        assert_eq!((p.take.as_str(), p.index, p.tick), ("p1", 0, 3840));
        assert_eq!((ed.piece_tick, ed.version), (Some(3840.0), 0));
        // (another note selected too: let go, the editor's version moved for the script to see)
        assert!(settings(&h, &mut ed, &input(true), &rd).unwrap().mopts.piece.is_none());
        assert_eq!((ed.piece_tick, ed.version), (None, 1));
        // (a tick past the note's end: let go too)
        let mut ed = Editor { piece_tick: Some(5760.0), ..Editor::default() };
        assert!(settings(&h, &mut ed, &input(false), &rd).unwrap().mopts.piece.is_none());
        assert_eq!(ed.piece_tick, None);
    }

    #[test]
    fn each_staff_s_room_kept_as_first_spaced() {
        let mut ed = Editor::default();
        let staff = |track: Option<&str>, part| layout::StaffInfo { track: track.map(String::from), grand_part: part, ..Default::default() };
        let mut lay = Layout { staves: vec![staff(Some("p1"), None), staff(Some("p2"), Some(1)), staff(None, None)],
                               staff_extents: vec![(4.0, 5.0), (3.0, 6.0), (1.0, 1.0)], ..Default::default() };
        let h = FakeHost::default();
        let ids = ["{g1}:0".to_string(), "{g2}:1".to_string(), String::new()];
        let w = keep_extents(&h, &mut ed, &lay, &ids);
        assert_eq!(w, vec![(STAFF_ROOM.to_string(), b"{g1}:0=4,5;{g2}:1=3,6;".to_vec())], "kept with the project, by the staves' ids");
        for (k, v) in &w { h.project_set_bytes("ScoreEditor", k, v); }
        lay.staff_extents = vec![(9.0, 9.0), (9.0, 9.0), (9.0, 9.0)];
        assert!(keep_extents(&h, &mut ed, &lay, &ids).is_empty(), "the project has them all: nothing written");
        assert_eq!(ed.staff_extents, HashMap::from([("p1:0".to_string(), (4.0, 5.0)), ("p2:1".to_string(), (3.0, 6.0))]));
        let rd = Readings { measures: vec![Measure { start: 0, len: 3840, num: 4, den: 4 }], tempos: vec![], multirest: false };
        assert_eq!(settings(&h, &mut ed, &[], &rd).unwrap().lopts.staff_extents, ed.staff_extents);
        // (another session, or another machine: the project's room, before its own first spacing)
        let mut fresh = Editor::default();
        let inp = |name: &str, guid: &str| (name.to_string(), Input { track: Some(name.into()), guid: Some(guid.into()), ..Default::default() });
        let set = settings(&h, &mut fresh, &[inp("p1", "{g1}"), inp("p2", "{g2}"), inp("p3", "{g3}")], &rd).unwrap();
        assert_eq!(set.lopts.staff_extents, HashMap::from([("p1:0".to_string(), (4.0, 5.0)), ("p2:1".to_string(), (3.0, 6.0))]));
        assert!(keep_extents(&h, &mut fresh, &lay, &ids).is_empty() && fresh.staff_extents["p1:0"] == (4.0, 5.0), "the kept room, not the one laid out now");
        // (a staff new to the project: its own, then kept too)
        lay.staves.push(staff(Some("p3"), None));
        lay.staff_extents.push((2.0, 7.5));
        let ids = [ids[0].clone(), ids[1].clone(), String::new(), "{g3}:0".into()];
        assert_eq!(keep_extents(&h, &mut fresh, &lay, &ids)[0].1, b"{g1}:0=4,5;{g2}:1=3,6;{g3}:0=2,7.5;".to_vec());
    }
}
