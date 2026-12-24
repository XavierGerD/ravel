//! What an editor's action changes the notes and their markings with (docs/HOSTS.md phase 7 step
//! 3, the actions' second group; was edit.lua's undo(), core_edit() and prepare(), and Score
//! Editor.lua's guarded()): the edits of edits.rs run one after another in an undo step, on stages
//! of the takes' notes, written back when it ends. `Desk` is what they need of the core's own state
//! (the stages, the notation lanes' views, the MIDI profiles, the undo: score_ffi has them);
//! `Edits` is what an action is written with.

use std::collections::{HashMap, HashSet};

use score_host::{Clip, Host, Track};
use serde_json::{json, Map, Value};

use crate::actions::Act;
use crate::edits::{retime, Env, LaneView, Out};
use crate::frame::Parts;
use crate::layout::StaffInfo;
use crate::link::Profiles;
use crate::notes::Intended;
use crate::project::Writes;
use crate::query;
use crate::rubato::Expected;
use crate::selection::{Picks, Row};
use crate::track::Num;
use crate::undo::{ITEMS, TRACKS, WHOLE};

/// an edit (one of edits.rs's), run on the host as it reads and on the takes' stages
pub type EditFn<'f> = dyn FnMut(&dyn Host, &mut dyn Env) -> Result<Out, String> + 'f;

/// ...and what only reads them and the lanes (edits.rs's LaneView)
pub type LanesFn<'f> = dyn FnMut(&dyn Host, &mut LaneView) -> Result<(), String> + 'f;

/// a slur's notes play this much into the next (seconds: edit.lua's E.slur_overlap)
pub const SLUR_OVERLAP: f64 = 0.020;

pub trait Desk {
    /// the host, the undo, the editor, the score laid out now
    fn act(&mut self) -> Act<'_>;
    /// the tracks the score shows, in its order (the script's st.tracks)
    fn tracks(&mut self) -> Vec<Track>;
    /// the take the score's notes name so (model::NoteId's)
    fn take_named(&mut self, name: &str) -> Option<Clip>;
    /// the takes' notes and lanes staged from now on
    fn begin(&mut self);
    /// ...and written back (ok; meant: what the edits mean notes to be written as, by take; none, the
    /// MIDI follows the written layer, not the other way: Push to MIDI), or let go; whether a take's
    /// notation lanes were written
    fn finish(&mut self, ok: bool, meant: Option<&HashMap<usize, Intended>>) -> bool;
    /// an edit run on the takes (and the tracks it may write to), its writes made; the takes as they
    /// were where it fails
    fn edit(&mut self, takes: &[Clip], tracks: &[Track], f: &mut EditFn) -> Result<Out, String>;
    /// a take staged and written back even unchanged: no two of its notes of a pitch overlapping
    fn check(&mut self, take: Clip);
    /// the staged takes whose notes changed
    fn changed(&mut self) -> Vec<Clip>;
    /// the takes' notes' selection, to be read and set
    fn picks(&mut self) -> Picks<'_>;
    /// the takes' selected notes in time order, and whether every one is in voice 2 (None: none)
    fn selected(&mut self, takes: &[Clip]) -> (Vec<Row>, Option<bool>) { self.picks().selected(takes) }
    /// these notes selected, the takes' others not
    fn select(&mut self, takes: &[Clip], refs: &[(Clip, i64)]) { self.picks().select(takes, refs, false); }
    /// where a take's note (its place) ends as written, in quarter notes
    fn written_end(&mut self, take: Clip, index: i64) -> Result<f64, String> { self.picks().written_ends(&[(take, index)]).map(|v| v[0]) }
    /// the notes selected now shown so on the score laid out (select_acts.rs's show)
    fn show_selection(&mut self) -> Result<(), String>;
    /// the score's notes starting in the quarter notes q1 to q2, every part's, each with its track (none:
    /// no such track any more)
    fn score_notes(&mut self, q1: f64, q2: f64) -> Vec<(Option<Track>, Expected)>;
    /// the score laid out again as it now is, these tracks (and their keyboards' others) read again:
    /// what act gives after is the new one
    fn lay_out(&mut self, tracks: &[Track]) -> Result<(), String>;
    /// these tracks' takes' written layers in step with their MIDI (sync.rs); open: the take open in the
    /// MIDI editor, left until it closes
    fn sync_layers(&mut self, tracks: &[Track], open: Option<Clip>);
    /// the score laid out (read: its tracks read first, those whose reading would be the same not again;
    /// else as last read, what's dragged where it goes), what act gives after being that; false: no track
    /// to show (the editor says why). parts: how long each part took
    fn lay(&mut self, read: bool, parts: &mut Parts) -> Result<bool, String>;
    /// f run on the host and the takes' notation lanes as they are, outside any edit (a copy: edits.rs's)
    fn read_lanes(&mut self, f: &mut LanesFn) -> Result<(), String>;
    /// whether a take's notes play the dynamics by their velocity (its instrument doesn't follow
    /// the dynamics' CC)
    fn follows_velocity(&mut self, take: Clip) -> bool;
    /// whether the takes keep notation lanes (lanes.rs), not only their MIDI
    fn lanes_on(&mut self) -> bool;
    /// a take's markings pushed to its MIDI (to_midi), or pulled from it, over these spans (ppq, from and
    /// to), whatever the Link mode (lanes.rs's settle); how many places changed
    fn settle(&mut self, take: Clip, spans: &[(f64, f64)], to_midi: bool) -> usize;
    /// a take's markings to be rendered again through its instrument's profile when the edit ends
    fn render_again(&mut self, take: Clip);
    /// the least room by hand over page line k (1-based) that keeps it clear of the one before, by
    /// what's drawn of them (spacing.rs's room_min)
    fn line_room(&mut self, k: usize) -> Result<f64, String>;
    /// the clef a track's staff has with none set ("grand": a grand staff), as last read (none: not
    /// read, a hidden track)
    fn default_clef(&mut self, track: Track) -> Option<String>;
    /// the MIDI profiles there are, and their folders (the editor's own, the user's)
    fn profiles(&mut self) -> &Profiles;
    fn profile_dirs(&mut self) -> (String, String);
    /// the profiles' files changed: read again, the tracks on them too
    fn profiles_changed(&mut self);
    /// the dialog in the view (view_dialog.rs's dialog_call), its text measured as the view draws it
    fn dialog(&mut self, op: &Value) -> Result<Value, String>;
    /// the ribbon (ribbon_view.rs's ribbon_call), its items' state worked out
    fn ribbon(&mut self, op: &Value) -> Result<Value, String>;
    /// marking i (1-based; 0: none) left out of the drawing until the score is laid out again
    fn skip(&mut self, i: usize);
    /// the pages shown written as printed (export.rs's write): the files
    fn export(&mut self, path: &str, fmt: &str) -> Result<Vec<String>, String>;
    /// ...and the pages as they'd be with these settings of the project's (each file: they, its path; parts.rs's
    /// show), laid out one after another for that alone: nothing kept, the score shown after as before. fmt:
    /// write's, or "musicxml". Each one's files, or why not
    fn export_views(&mut self, views: &[(Writes, String)], fmt: &str) -> Vec<Result<Vec<String>, String>>;
}

/// a staff's track, its part of a grand staff, and a keyboard's other hands' tracks (its hands
/// written as a folder of tracks: they share its dynamics, hairpins and pedal)
pub struct StaffAt { pub track: Track, pub part: Option<i64>, pub hands: Vec<Track> }
impl StaffAt {
    /// the key a staff's list is kept under with its track ("clefs", "slurs", "marks_dy"): a grand
    /// staff's two apart
    pub fn key(&self, base: &str) -> String {
        match self.part { Some(1) => format!("{base}_upper"), Some(2) => format!("{base}_lower"), _ => base.to_string() }
    }
    pub fn part_text(&self) -> Option<String> { self.part.map(|p| p.to_string()) }
}

/// the tracks of the other hands of staff i's keyboard, written as a folder of tracks (none: not
/// one); tracks: each staff's
fn other_hands(staves: &[StaffInfo], tracks: &[Option<Track>], i: usize) -> Vec<Track> {
    let mut out = Vec::new();
    let Some(group) = staves[i].group.as_ref().filter(|g| g.starts_with("folder:")) else { return out };
    for (s, &t) in staves.iter().zip(tracks) {
        let Some(t) = t.filter(|_| s.group.as_ref() == Some(group)) else { continue };
        if Some(t) != tracks[i] && !out.contains(&t) { out.push(t) }
    }
    out
}

/// the edits an action makes: its undo steps, the voice whose lanes they write, what they mean the
/// notes to be written as until they're written back
pub struct Edits<'a> {
    pub desk: &'a mut dyn Desk,
    /// the lanes of voice 2 (MIDI channel 2) read and written: edit.lua's CH
    chan2: bool,
    open: usize,
    /// the takes this step's edits were given
    edited: Vec<Clip>,
    meant: HashMap<usize, Intended>,
    lanes_wrote: bool,
    /// Push to MIDI runs: the MIDI follows the written layer
    pub(crate) restoring: bool,
    /// the undo step keeps the whole project (tracks made)
    pub(crate) keep_all: bool,
    /// what the action answers besides whether the score changed (actions.rs's run)
    pub(crate) answer: Map<String, Value>,
}

/// what an edit means a note to be written as, as notes.rs's update_layer takes it
fn record(x: &crate::edits::Intend) -> Map<String, Value> {
    let mut m = Map::new();
    for (k, v) in [("s", x.s), ("p", x.p), ("len", x.len), ("vel", x.vel)] { if let Some(v) = v { m.insert(k.into(), json!(v)); } }
    if let Some(c) = &x.cuts { m.insert("cuts".into(), json!(c)); }
    m
}

impl<'a> Edits<'a> {
    pub fn new(desk: &'a mut dyn Desk) -> Edits<'a> { Edits { desk, chan2: false, open: 0, edited: Vec::new(), meant: HashMap::new(), lanes_wrote: false, restoring: false, keep_all: false,
                                                             answer: Map::new() } }

    /// the takes of the tracks shown
    pub fn takes(&mut self) -> Vec<Clip> {
        let tracks = self.desk.tracks();
        self.takes_of(&tracks)
    }
    /// the takes of these tracks
    pub(crate) fn takes_of(&mut self, tracks: &[Track]) -> Vec<Clip> {
        let a = self.desk.act();
        tracks.iter().flat_map(|&t| a.h.track_clips(t)).collect()
    }
    /// each staff's track, in the score's order (none: a staff of no track's)
    pub(crate) fn staff_tracks(&mut self) -> Vec<Option<Track>> {
        let a = self.desk.act();
        let tracks: HashMap<String, Track> = (0..a.h.track_count().unwrap_or(0)).filter_map(|k| { let t = a.h.track_at(k)?; Some((a.h.track_guid(t)?, t)) }).collect();
        (0..a.lay.staves.len()).map(|i| tracks.get(a.ids.get(i)?.rsplit_once(':')?.0).copied()).collect()
    }
    /// staff si's track (1-based; none: no such staff, or none of a track's)
    pub fn staff(&mut self, si: Option<usize>) -> Option<StaffAt> {
        let i = si?.checked_sub(1)?;
        let tracks = self.staff_tracks();
        let track = (*tracks.get(i)?)?;
        let staves = &self.desk.act().lay.staves;
        Some(StaffAt { track, part: staves[i].grand_part, hands: other_hands(staves, &tracks, i) })
    }
    /// each of these tracks' other hands' tracks (StaffAt's)
    pub fn hands(&mut self, of: &[Track]) -> Vec<Vec<Track>> {
        let tracks = self.staff_tracks();
        let staves = &self.desk.act().lay.staves;
        of.iter().map(|&t| tracks.iter().rposition(|&x| x == Some(t)).map_or(vec![], |i| other_hands(staves, &tracks, i))).collect()
    }

    /// the lanes the edits after this read and write: voice 2's, or the others'
    pub fn use_voice(&mut self, v: i64) { self.chan2 = v == 2 }
    /// the takes' selected notes; the edits after use the lanes of the voice they're all in
    pub fn selected(&mut self, takes: &[Clip]) -> Vec<Row> {
        let (rows, all2) = self.desk.selected(takes);
        if let Some(v2) = all2 { self.chan2 = v2 }
        rows
    }

    /// where the score draws these notes, by their take and place in it: their noteheads (places among
    /// the layout's hits), a tied note's in time order; one it doesn't draw left out
    pub(crate) fn heads(&mut self, takes: &[Clip], notes: &[Row]) -> HashMap<(usize, usize), Vec<usize>> {
        let mut out: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
        let asked: HashSet<(usize, usize)> = notes.iter().map(|n| (n.t, n.index)).collect();
        let wanted: HashSet<i64> = notes.iter().map(|n| n.index as i64).collect();
        let drawn: Vec<(String, i64, usize)> = {
            let a = self.desk.act();
            if !a.shown || asked.is_empty() { return out }
            (0..a.lay.hits.len()).filter_map(|i| {
                let id = query::note_id(a.lay, a.staves, i).filter(|id| wanted.contains(&id.index))?;
                Some((id.take.to_string(), id.index, i))
            }).collect()
        };
        let mut names: HashMap<String, Option<usize>> = HashMap::new();
        for (name, index, i) in drawn {
            let t = *names.entry(name).or_insert_with_key(|n| { let c = self.desk.take_named(n)?; takes.iter().position(|&t| t == c) });
            let (Some(t), Ok(index)) = (t, usize::try_from(index)) else { continue };
            if asked.contains(&(t, index)) { out.entry((t, index)).or_default().push(i) }   // (not another take's note at that place in it)
        }
        let a = self.desk.act();
        for v in out.values_mut() { v.sort_by_key(|&i| { let (si, r) = a.lay.hits[i].ev; a.staves[si].ev(r).tick }) }
        out
    }

    /// one undo step of all f does (a step in it is part of it), kept with the items and what else
    /// it touched
    pub fn step<T>(&mut self, name: &str, f: impl FnOnce(&mut Self) -> Result<T, String>) -> Result<T, String> { self.step_as(|_| name.to_string(), f) }
    /// ...called by what f did (None: it failed)
    fn step_as<T>(&mut self, name: impl FnOnce(Option<&T>) -> String, f: impl FnOnce(&mut Self) -> Result<T, String>) -> Result<T, String> {
        let a = self.desk.act();
        if a.undo.depth() == 0 { self.lanes_wrote = false }
        a.undo.begin(a.h);
        let r = f(self);
        let a = self.desk.act();
        let flags = if self.keep_all { WHOLE } else { ITEMS | a.undo.touched() | if self.lanes_wrote { TRACKS } else { 0 } };
        a.undo.end(a.h, a.live, &format!("Score Editor: {}", name(r.as_ref().ok())), flags);
        r
    }

    fn finish(&mut self, ok: bool) {
        self.open -= 1;
        if self.open > 0 { return }
        let meant = std::mem::take(&mut self.meant);
        if self.desk.finish(ok, (!self.restoring).then_some(&meant)) { self.lanes_wrote = true }
    }
    fn begin(&mut self) {
        self.open += 1;
        if self.open == 1 { self.desk.begin(); self.edited.clear() }
    }

    /// edits outside a step (a drag's, whose step comes when it's let go): the takes' notes staged
    /// while f runs, written back
    pub(crate) fn staged<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T, String>) -> Result<T, String> {
        self.begin();
        let r = f(self);
        self.finish(r.is_ok());
        r
    }

    /// the score laid out again in the middle of an action (Desk's lay_out). The script's layout is
    /// then an earlier one than the core's: the answer says so (laid), for it to read the score at
    /// once
    pub(crate) fn lay_out(&mut self, tracks: &[Track]) -> Result<(), String> {
        self.answer.insert("laid".into(), json!(true));
        self.desk.lay_out(tracks)
    }

    /// one undo step of edits (edit.lua's undo): the takes' notes staged while f runs, the slurs,
    /// ornaments and rings of those that changed timed again, then written back; nothing of it kept
    /// where it fails
    pub fn undo<T>(&mut self, name: &str, f: impl FnOnce(&mut Self) -> Result<T, String>) -> Result<T, String> { self.undo_as(|_| name.to_string(), f) }
    /// ...called by what f did (None: it failed): a toggle's
    pub fn undo_as<T>(&mut self, name: impl FnOnce(Option<&T>) -> String, f: impl FnOnce(&mut Self) -> Result<T, String>) -> Result<T, String> {
        self.step_as(name, |d| {
            d.begin();
            let mut r = f(d);
            if d.open == 1 {
                d.chan2 = false;
                if r.is_ok() { if let Err(e) = d.retime() { r = Err(e) } }
            }
            d.finish(r.is_ok());
            r
        })
    }
    /// the slurs, ornaments, tremolos and rings of the notes changed so far timed again (the step's end does it)
    pub(crate) fn retime(&mut self) -> Result<(), String> {
        let takes = self.desk.changed();
        // (a tremolo put on or taken off changes no note itself)
        let mut others = std::mem::take(&mut self.edited);
        others.retain(|t| !takes.contains(t));
        if !others.is_empty() { self.edit(&others, &[], |h, env, _| retime::retime_tremolos(h, env, &others, false))?; }
        if takes.is_empty() { return Ok(()) }
        let meant = self.meant_lengths(&takes);
        self.edit(&takes, &[], |h, env, v2| retime::retime(h, env, &takes, "sor", &meant, SLUR_OVERLAP, v2)).map(|_| ())
    }
    /// the written lengths meant so far for notes of these takes (a slur's notes are played from
    /// them)
    pub fn meant_lengths(&self, takes: &[Clip]) -> retime::Meant {
        takes.iter().enumerate().filter_map(|(i, t)| {
            let m = self.meant.get(&(t.0 as usize))?;
            Some((i, m.iter().filter_map(|(k, r)| Some((k.clone(), r.get("len")?.as_f64()?))).collect()))
        }).collect()
    }

    /// an edit in the step open (f's last argument: whether it's on voice 2's lanes)
    pub fn edit(&mut self, takes: &[Clip], tracks: &[Track], mut f: impl FnMut(&dyn Host, &mut dyn Env, bool) -> Result<Out, String>) -> Result<Out, String> {
        let v2 = self.chan2;
        for t in takes { if !self.edited.contains(t) { self.edited.push(*t) } }
        let out = self.desk.edit(takes, tracks, &mut |h, env| f(h, env, v2))?;
        for x in &out.intends { self.meant.entry(takes[x.t].0 as usize).or_default().insert(x.key.clone(), record(x)); }
        Ok(out)
    }

    /// An action's edits (the script's guarded): the key the score is shown in kept with the project
    /// before the first of them, the takes with selected notes rid of overlapping notes of a pitch
    /// (the edits go by the notes' places), then f; what fails is said where the score would be. A
    /// selected passage keeps its notes selected. The score is to be read again after, whatever
    /// happened.
    pub fn guarded(&mut self, f: impl FnOnce(&mut Self) -> Result<(), String>) -> Result<(), String> {
        let a = self.desk.act();
        if let Some(key) = &a.ed.score_key {
            if a.h.project_get_bytes(crate::editor::SECTION, "score_key").is_none_or(|v| v.is_empty()) { a.undo.freeze_key(a.h, key.as_bytes()) }
        }
        let takes = self.takes();
        self.begin();
        for &t in &takes {
            let h = self.desk.act().h;
            let any = h.selected_notes(t).map_or_else(|| h.notes(t).iter().any(|n| n.selected), |v| !v.is_empty());
            if any { self.desk.check(t) }
        }
        self.finish(true);
        if let Err(e) = f(self) { self.failed(&e) }
        self.desk.act().keep_passage()
    }
    /// guarded, on the notes selected (their takes given too): nothing done with none selected, or
    /// no score shown; whether the score is to be read again
    pub fn on_notes(&mut self, f: impl FnOnce(&mut Self, &[Clip], &[Row]) -> Result<(), String>) -> Result<bool, String> {
        if !self.desk.act().shown { return Ok(false) }
        self.guarded(|d| {
            let takes = d.takes();
            let notes = d.selected(&takes);
            if notes.is_empty() { return Ok(()) }
            f(d, &takes, &notes)
        })?;
        Ok(true)
    }
    /// what the action answers, once it's done (edited: whether the score is to be read again): the notes it
    /// selected shown so (reselected), busy while a note is heard or a recording goes on
    pub(crate) fn answered(mut self, edited: bool) -> Result<Map<String, Value>, String> {
        if self.answer.contains_key("reselected") && self.desk.act().shown { self.desk.show_selection()? }
        if self.desk.act().live.busy() { self.answer.insert("busy".into(), json!(true)); }
        self.answer.insert("edited".into(), json!(edited));
        Ok(self.answer)
    }
    /// what failed, said where the score would be
    pub fn failed(&mut self, e: &str) { self.desk.act().ed.set_message(Some(&format!("Edit failed: {e}"))) }
}

/// a custom marking as its take keeps it (take.rs's: matched whole)
pub(crate) fn kept(m: &crate::model::CustomMark) -> crate::take::Mark {
    crate::take::Mark { ppq: Num::F(m.ppq), pitch: Num::I(m.pitch), effect: m.effect.as_ref().map(|e| e.clone().into_bytes()),
                        text: m.text.clone().into_bytes(), class: m.class.as_ref().map(|c| c.clone().into_bytes()) }
}
