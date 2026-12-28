//! Instrument Setup and MIDI Setup: what their rows say and what a press on a cell does
//! (was Score Editor.lua's PV.setup_rows
//! to PV.setup_draw and PV.midi_assigned to PV.midi_draw). Instrument Setup has a row for each track
//! the score can show, hidden ones too: whether it's shown, its name, its abbreviation, its clef, its
//! transposition, its MIDI profile. MIDI Setup, over it, has the rules of an instrument's profile
//! (midi_rules.rs), and makes, copies, renames and deletes the user's profiles (profile_files.rs).
//! Their view (what's open, the first row shown, a press) is setup_view.rs's, their drawing
//! setup.rs's. Through desk.rs; actions.rs calls the acts by their names. The instrument MIDI Setup
//! is open for is kept as its track's GUID, the profile it shows being the one that track plays by.

use std::rc::Rc;

use score_host::{Host, Track};
use serde_json::{json, Value};

use crate::actions::{int, text};
use crate::asks::Asked;
use crate::bar_acts::typed;
use crate::desk::{Desk, Edits};
use crate::menu_acts::field;
use crate::menus::{CLEF_CHOICES, STAFF_CLEFS};
use crate::profile_files::{self, Listed};
use crate::profiles::{self, Profile};
use crate::setup_view::{Base, Setup, Warned};
use crate::undo::TRACKS;
use crate::drums::{self, Drum, DrumMap};
use crate::{keyswitch, midi_rules, codes, theory, track, tracks};

/// each table's columns: id, title, width (points)
const COLS: [(&str, &str, i64); 6] = [("shown", "Shown", 56), ("name", "Instrument", 180), ("abbr", "Abbreviation", 120), ("clef", "Clef", 210),
                                       ("trans", "Transposition", 150), ("midi", "MIDI Setup", 130)];
const MIDI_COLS: [(&str, &str, i64); 3] = [("label", "Marking", 190), ("type", "Type", 140), ("value", "MIDI", 190)];
/// no profile
const NONE: &str = "None";
const CLEF: &str = "clef";

/// an instrument's row: its track, and its staves in the score (none when hidden), each its name and
/// its clef; grand: a grand staff's two
struct Row { track: Track, name: String, depth: i32, staves: Vec<(String, String)>, grand: bool }
impl Row {
    /// what the score calls it
    fn score_name(&self) -> &str { self.staves.first().map(|s| s.0.as_str()).filter(|n| !n.is_empty()).unwrap_or(&self.name) }
    /// whether it names its staves (not a staff named with the one above: a keyboard's other hand, a
    /// braced instrument after the first)
    fn named(&self) -> bool { self.staves.first().is_none_or(|s| !s.0.is_empty()) }
}

/// the profile an instrument plays by (Missing: none has the name it keeps)
enum Plays { Nothing, Missing(String), On(Listed) }

/// a track's Score Editor data (none: not set)
pub(crate) fn kept(h: &dyn Host, t: Track, key: &str) -> Option<String> {
    h.track_get_bytes(t, &format!("ScoreEditor.{key}")).filter(|v| !v.is_empty()).map(|v| String::from_utf8_lossy(&v).into_owned())
}
fn name_of(h: &dyn Host, t: Track) -> String { String::from_utf8_lossy(&h.track_name_bytes(t).unwrap_or_default()).into_owned() }
fn titled(name: &str) -> &str { if name.is_empty() { "(unnamed track)" } else { name } }

fn clef_label(list: &[(&str, &str)], id: Option<&str>) -> String {
    let Some(id) = id else { return "?".into() };
    list.iter().find(|c| c.0 == id).map_or_else(|| id.chars().take(1).flat_map(char::to_uppercase).chain(id.chars().skip(1)).collect(), |c| c.1.to_string())
}
/// a transposition as text (written pitch minus sounding pitch)
fn semis_text(semis: i64) -> String { if semis == 0 { "0".into() } else { format!("{semis:+}") } }
fn columns(cols: &[(&str, &str, i64)]) -> Value { cols.iter().map(|c| json!([c.0, c.1, c.2])).collect() }

/// the Drum map's columns (a window of its own over MIDI Setup: a drum, then the notes that play it)
const DRUM_COLS: [(&str, &str, i64); 3] = [("drum", "Drum", 170), ("notes", "MIDI notes", 180), ("look", "Written as", 320)];
/// its groups: their titles and General MIDI's drums in them, the likeliest first (all 47, each once)
const FAMILIES: [(&str, &[i64]); 6] = [
    ("Kick", &[36, 35]), ("Snare", &[38, 40, 37, 39]), ("Toms", &[50, 48, 47, 45, 43, 41]), ("Hi-hat", &[42, 46, 44]),
    ("Cymbals", &[49, 57, 51, 59, 53, 52, 55]),
    ("Percussion", &[54, 56, 58, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81]),
];

/// a profile's kit (drums.rs: its drum map), General MIDI's for what it doesn't say
fn kit_map(p: &Profile) -> DrumMap { DrumMap::parse(&String::from_utf8_lossy(&drums::kit_of(p).unwrap_or_default())) }
/// the MIDI notes that play a drum (a General MIDI drum's number) in a kit
fn notes_of(kit: &DrumMap, drum: i64) -> Vec<i64> { (0..=127).filter(|&p| kit.at(p).like == drum).collect() }
/// how a drum is written in a kit: as its first note is (none: as General MIDI has it)
fn look_of(kit: &DrumMap, drum: i64) -> Drum { notes_of(kit, drum).first().map_or_else(|| drums::usual(drum), |&p| kit.at(p)) }
fn note_text(p: i64) -> String { format!("{p} ({})", midi_rules::note_name(p)) }
/// the Drum map's rows: each family's title, then its drums (drum: its number)
fn drum_rows() -> Vec<Value> {
    FAMILIES.iter().flat_map(|(f, list)| std::iter::once(json!({ "title": f })).chain(list.iter().map(|d| json!({ "drum": d })))).collect()
}
/// where on the staff a drum is written, said (0: the bottom line)
fn place_text(pos: i64) -> String {
    match pos {
        p if p < 0 => format!("below the staff ({p})"),
        p if p > 8 => format!("above the staff (+{})", p - 8),
        p if p % 2 == 0 => format!("line {}", p / 2 + 1),
        p => format!("space {}", (p + 1) / 2),
    }
}
/// how a drum is written, said: its place, its head, who plays it, the sign over it
fn drum_text(d: &Drum) -> String {
    let head = drums::HEADS.iter().find(|h| h.1 == d.head).map_or("Normal", |h| h.2);
    let mut t = format!("{}, {}, {}", place_text(d.pos), head.to_lowercase(), if d.foot { "feet" } else { "hands" });
    if let Some(s) = drums::SIGNS.iter().find(|s| s.1.is_some() && s.1 == d.sign) { t.push_str(&format!(", {}", s.2.to_lowercase())) }
    t
}

/// a profile's rules, as midi_rules.rs takes them
fn rules_of(p: &Profile) -> Value {
    let text = profiles::to_json(&profile_files::value(p));
    serde_json::from_str::<Value>(&String::from_utf8_lossy(&text)).map_or(Value::Null, |mut v| v["rules"].take())
}

impl Edits<'_> {
    // ---- the instruments ----

    fn setup_rows(&mut self) -> Result<Vec<Row>, String> {
        let on = self.staff_tracks();
        let a = self.desk.act();
        let staves: Vec<_> = if a.shown { a.lay.staves.iter().zip(&on).collect() } else { vec![] };
        Ok(tracks::midi_tracks(a.h)?.into_iter().map(|(_, track, name, depth)| {
            let mine: Vec<_> = staves.iter().filter(|(_, t)| **t == Some(track)).map(|(s, _)| s).collect();
            Row { track, name: String::from_utf8_lossy(&name).into_owned(), depth, grand: mine.first().is_some_and(|s| s.grand_part.is_some()),
                  staves: mine.iter().map(|s| (s.name.clone(), s.clef.clone())).collect() }
        }).collect())
    }
    /// a track by its GUID (none: gone)
    fn track_named(&mut self, guid: &str) -> Option<Track> {
        let h = self.desk.act().h;
        (0..h.track_count()?).filter_map(|i| h.track_at(i)).find(|&t| h.track_guid(t).as_deref() == Some(guid))
    }
    /// ...an act's (track)
    fn op_track(&mut self, op: &Value) -> Result<Option<Track>, String> { Ok(self.track_named(text(op, "track").ok_or("act: no track")?)) }
    fn guid(&mut self, t: Track) -> Result<String, String> { self.desk.act().h.track_guid(t).ok_or_else(|| "act: no GUID".into()) }
    /// the instrument's tracks: a keyboard written as a folder of tracks is its hands together
    pub(crate) fn instrument(&mut self, t: Track) -> Vec<Track> {
        let hands = if self.desk.act().shown { self.hands(&[t]).swap_remove(0) } else { vec![] };
        std::iter::once(t).chain(hands).collect()
    }
    pub(crate) fn keep(&mut self, on: &[Track], key: &str, value: &[u8]) {
        let a = self.desk.act();
        for &t in on { a.undo.set_track(a.h, t, key, value, false); }
    }

    /// is the clef set other than the one the staff has with none set? (a grand staff's: treble, bass)
    fn clef_changed(&mut self, r: &Row) -> bool {
        let usual = self.desk.default_clef(r.track);
        let h = self.desk.act().h;
        let clef = kept(h, r.track, CLEF);
        if r.grand {
            let other = |key: &str, usual: &str| kept(h, r.track, key).is_some_and(|c| c != usual);
            return clef.is_some() && usual.as_deref() != Some("grand") || other("clef_upper", "treble") || other("clef_lower", "bass")
        }
        match clef.as_deref() { None => false, Some("single") => usual.as_deref() == Some("grand"), c => c != usual.as_deref() }
    }

    /// a setting's value as the score has it: the default plainly, one set otherwise with " *"
    fn cell_text(&mut self, r: &Row, col: &str) -> String {
        let marked = |set: bool, text: String| if set { text + " *" } else { text };
        let h = self.desk.act().h;
        match col {
            "name" => titled(&r.name).into(),
            "abbr" if !r.named() => "-".into(),
            "abbr" => {
                let usual = theory::abbreviation(r.score_name());
                kept(h, r.track, "abbr").filter(|a| *a != usual).map_or(usual, |a| a + " *")
            }
            CLEF => {
                let clef = |i: usize| r.staves.get(i).map(|s| s.1.as_str());
                let set = self.clef_changed(r);
                let text = if r.grand { format!("Grand staff ({} / {})", clef_label(&STAFF_CLEFS, clef(0)), clef_label(&STAFF_CLEFS, clef(1))) }
                    else if clef(0).is_some() { clef_label(&CLEF_CHOICES, clef(0)) }
                    else if set { clef_label(&CLEF_CHOICES, kept(self.desk.act().h, r.track, CLEF).as_deref()) }    // (hidden: not in the score)
                    else { "-".into() };
                marked(set, text)
            }
            "trans" => {
                let usual = theory::transposition(r.score_name()).map_or(0, |t| t.semis);
                let now = track::transposition(h, r.track).map_or(usual, |t| t.semis);
                marked(now != usual, semis_text(now))
            }
            _ => match kept(h, r.track, "midi_profile") {
                None => NONE.into(),
                Some(name) => name.clone() + if self.desk.profiles().listed(&name).is_some() { " *" } else { " (missing)" },
            },
        }
    }

    fn setup_table(&mut self, scale: f64) -> Result<Value, String> {
        let mut rows = Vec::new();
        for r in self.setup_rows()? {
            let cells: Vec<Value> = COLS.iter().map(|&(id, _, _)| match id {
                "shown" => json!({ "check": kept(self.desk.act().h, r.track, "hidden").as_deref() != Some("1"), "enabled": true }),
                "name" => json!({ "text": self.cell_text(&r, id), "ink": "name", "enabled": true, "indent": points(12.0, scale) * r.depth as f64 }),
                _ => json!({ "text": self.cell_text(&r, id), "enabled": id != "abbr" || r.named() }),
            }).collect();
            rows.push(json!({ "cells": cells }));
        }
        let hint = "Click a setting to change it. * changed from the default.";
        Ok(json!({ "title": "Instrument Setup", "cols": columns(&COLS), "rows": rows, "stripes": true, "dim": 0.45, "margin": 12, "row_h": 26,
                   "head_h": 64, "foot_h": 48, "empty": "No MIDI tracks in the project.", "hint": hint, "range": "Instruments {a}-{b} of {n}" }))
    }

    /// a cell pressed (which: midi, MIDI Setup's; row, from 1; col): a setting turned, its menu, or what
    /// has to be typed for it
    fn setup_cell(&mut self, op: &Value) -> Result<bool, String> {
        let (row, col) = (int(op, "row").and_then(|r| usize::try_from(r - 1).ok()), text(op, "col").unwrap_or(""));
        if text(op, "which") == Some("midi") { return self.midi_cell(row, col) }
        if text(op, "which") == Some("drums") { return self.drum_cell(row, col) }
        let Some(r) = row.and_then(|k| self.setup_rows().map(|v| v.into_iter().nth(k)).transpose()).transpose()? else { return Ok(false) };
        let track = json!({ "track": self.guid(r.track)? });
        match col {
            "shown" => {
                let h = self.desk.act().h;
                let hidden = kept(h, r.track, "hidden").as_deref() == Some("1");
                let all = self.instrument(r.track);
                self.keep(&all, "hidden", if hidden { b"" } else { b"1" });
                Ok(true)
            }
            "name" => self.setup_name(&track),
            "abbr" => self.setup_abbr(&track),
            CLEF => self.setup_clef(&track),
            "trans" => {
                let all = self.instrument(r.track);
                let h = self.desk.act().h;
                let places: Vec<i32> = all.iter().filter_map(|&t| (0..h.track_count()?).find(|&i| h.track_at(i) == Some(t))).collect();
                self.transposition(&json!({ "name": r.score_name(), "tracks": places }))
            }
            "midi" => {
                let guid = self.guid(r.track)?;
                self.desk.act().ed.open_midi_setup(guid);
                Ok(false)
            }
            _ => Ok(false),
        }
    }

    /// the instrument's name (its track's), typed
    fn setup_name(&mut self, op: &Value) -> Result<bool, String> {
        let Some(track) = self.op_track(op)? else { return Ok(false) };
        let mut a = self.desk.act();
        let now = name_of(a.h, track);
        let Some(t) = typed(op) else {
            return self.ask(json!({ "act": "setup_name", "facts": { "track": op["track"] }, "title": "Instrument name (the track's name)", "fields": [["Name", now, 200]] }))
        };
        let name = field(&t, 0);
        if name.is_empty() || name == now { return Ok(false) }
        let before = a.h.change_count();
        a.h.track_name_set(track, name.as_bytes());
        a.undo.reads.mark(a.h, track.0, before);
        a.step("rename instrument", TRACKS);
        Ok(true)
    }

    /// its abbreviation, typed: left empty, or the usual one, the usual one again
    fn setup_abbr(&mut self, op: &Value) -> Result<bool, String> {
        let Some(track) = self.op_track(op)? else { return Ok(false) };
        let Some(r) = self.setup_rows()?.into_iter().find(|r| r.track == track && r.named()) else { return Ok(false) };
        let usual = theory::abbreviation(r.score_name());
        let Some(t) = typed(op) else {
            let now = kept(self.desk.act().h, track, "abbr").unwrap_or_else(|| usual.clone());
            return self.ask(json!({ "act": "setup_abbr", "facts": { "track": op["track"] }, "fields": [["Abbreviation", now, 120]],
                                    "title": format!("Abbreviation (page mode, after the first page; empty: {usual})") }))
        };
        let v = field(&t, 0);
        self.keep(&[track], "abbr", if v == usual { b"" } else { v.as_bytes() });
        Ok(true)
    }

    /// its clef, picked (the one it has with none set: none set again); a grand staff's two, or one staff
    fn setup_clef(&mut self, op: &Value) -> Result<bool, String> {
        let Some(track) = self.op_track(op)? else { return Ok(false) };
        let Some(r) = self.setup_rows()?.into_iter().find(|r| r.track == track) else { return Ok(false) };
        let check = |on: bool| if on { "!" } else { "" };
        let mut items = Vec::new();
        let mut sets: Vec<(&str, &str)> = Vec::new();                    // (each item's key and value)
        if r.grand {
            for (i, (title, key, usual)) in [("Upper", "clef_upper", "treble"), ("Lower", "clef_lower", "bass")].into_iter().enumerate() {
                items.push(format!(">{title} staff"));
                for (k, (c, label)) in STAFF_CLEFS.into_iter().enumerate() {
                    let last = if k + 1 == STAFF_CLEFS.len() { "<" } else { "" };
                    items.push(format!("{}{last}{label}", check(r.staves.get(i).is_some_and(|s| s.1 == c))));
                    sets.push((key, if c == usual { "" } else { c }));
                }
            }
            items.extend([String::new(), "One staff (automatic clef)".into()]);
            sets.push((CLEF, "single"));
        } else {
            let usual = self.desk.default_clef(track);
            let now = kept(self.desk.act().h, track, CLEF).unwrap_or_else(|| "auto".into());
            for (c, label) in CLEF_CHOICES {
                items.push(format!("{}{label}", check(now == c)));
                sets.push((CLEF, if c == "auto" || usual.as_deref() == Some(c) { "" } else { c }));
            }
        }
        let Some(k) = int(op, "picked") else { return self.choose("setup_clef", json!({ "track": op["track"] }), &items) };
        let (key, value) = *usize::try_from(k - 1).ok().and_then(|k| sets.get(k)).ok_or("act: no such clef")?;
        self.keep(&[track], key, value.as_bytes());
        Ok(true)
    }

    // ---- MIDI Setup ----

    fn plays(&mut self, t: Track) -> Plays {
        let Some(name) = kept(self.desk.act().h, t, "midi_profile") else { return Plays::Nothing };
        match self.desk.profiles().listed(&name) { Some(l) => Plays::On(l.clone()), None => Plays::Missing(name) }
    }
    /// the instrument it's open for (none: not open, or its track gone)
    pub(crate) fn midi_track(&mut self) -> Option<Track> {
        let guid = self.desk.act().ed.setup.as_ref()?.midi.as_ref()?.track.clone();
        self.track_named(&guid)
    }
    /// the profile it shows
    pub(crate) fn profile_shown(&mut self) -> Option<Listed> {
        let t = self.midi_track()?;
        match self.plays(t) { Plays::On(l) => Some(l), _ => None }
    }
    /// ...when it's the user's (the editor's own can't be changed)
    fn own_profile(&mut self) -> Option<Listed> {
        let t = self.midi_track()?;
        match self.plays(t) { Plays::On(l) if !l.factory => Some(l), _ => None }
    }
    /// the project's tracks on a profile (case aside)
    pub(crate) fn on_profile(&mut self, name: &str) -> Vec<Track> {
        let h = self.desk.act().h;
        (0..h.track_count().unwrap_or(0)).filter_map(|i| h.track_at(i))
            .filter(|&t| kept(h, t, "midi_profile").is_some_and(|n| n.eq_ignore_ascii_case(name))).collect()
    }
    /// the instrument given a profile (empty: none), its MIDI rendered again through it (rewrite)
    fn play_by(&mut self, t: Track, name: &[u8]) -> Result<bool, String> {
        self.desk.act().ed.midi_setup_top();
        let all = self.instrument(t);
        self.keep(&all, "midi_profile", name);
        self.rewrite(&all)?;
        Ok(true)
    }

    // ---- what reaches the MIDI: once Instrument Setup closes ----

    /// these instruments' MIDI rendered again through their profiles: now, or, while Instrument Setup is open with
    /// what it found as it opened, once it closes (closed). Whether the score is to be read again
    pub(crate) fn rewrite(&mut self, tracks: &[Track]) -> Result<bool, String> {
        if self.desk.act().ed.setup.as_ref().is_some_and(|s| s.base.is_some()) { return Ok(!tracks.is_empty()) }
        self.render_tracks(tracks)
    }
    /// what Instrument Setup finds as it opens: each track's profile and how it renders, the user's profile files
    fn base(&mut self) -> Base {
        let h = self.desk.act().h;
        let named: Vec<(String, Option<String>)> = (0..h.track_count().unwrap_or(0)).filter_map(|i| h.track_at(i))
            .filter_map(|t| Some((h.track_guid(t)?, kept(h, t, "midi_profile")))).collect();
        let (_, dir) = self.desk.profile_dirs();
        let profiles = self.desk.profiles();
        let tracks = named.into_iter().map(|(g, name)| { let r = profiles.rendering(name.as_deref()); (g, name, r) }).collect();
        Base { tracks, files: profile_files::snapshot(&dir), dir }
    }
    /// the tracks with MIDI whose markings render otherwise than they did as Instrument Setup opened (none with
    /// the notation lanes off: their MIDI isn't written from them)
    fn reached(&mut self, base: &Base) -> Vec<Track> {
        if !self.desk.lanes_on() { return Vec::new() }
        let h = self.desk.act().h;
        let now: Vec<(Track, String, Option<String>)> = (0..h.track_count().unwrap_or(0)).filter_map(|i| h.track_at(i))
            .filter(|&t| !h.track_clips(t).is_empty())
            .filter_map(|t| Some((t, h.track_guid(t)?, kept(h, t, "midi_profile")))).collect();
        let profiles = self.desk.profiles();
        now.into_iter().filter(|(_, g, name)| base.tracks.iter().find(|b| &b.0 == g).is_some_and(|b| b.2 != profiles.rendering(name.as_deref())))
            .map(|e| e.0).collect()
    }
    /// Instrument Setup closed (`was`: it as it was open): when what was changed in it renders some instruments'
    /// markings otherwise, it's open again and asks first: OK rewrites their MIDI (setup_apply), Cancel puts the
    /// profiles and the instruments' choices back as they were (setup_discard). Whether it asks
    fn closed(&mut self, was: Option<Setup>) -> Result<bool, String> {
        let Some(base) = was.as_ref().and_then(|s| s.base.clone()) else { return Ok(false) };
        let tracks = self.reached(&base);
        if tracks.is_empty() { return Ok(false) }
        let h = self.desk.act().h;
        let names: Vec<String> = tracks.iter().map(|&t| titled(&name_of(h, t)).to_string()).collect();
        let which = if names.len() == 1 { format!("1 instrument ({})", names[0]) } else { format!("{} instruments ({})", names.len(), names.join(", ")) };
        let ed = self.desk.act().ed;
        let mut again = was.unwrap_or_default();
        again.table.down = true;                     // (the press on Done that closed it, if it's held: not one again)
        ed.reopen_setup(again);
        let asked = |act: &str| Some(Asked { act: act.into(), facts: json!({}) });
        ed.ask_or(&format!("Ravel is about to rewrite the MIDI of {which} through the MIDI profiles changed. OK applies the changes; Cancel discards them."),
                  "OK", asked("setup_apply"), asked("setup_discard"));
        Ok(true)
    }
    /// OK to that: the instruments reached rendered again through their profiles, Instrument Setup closed
    fn setup_apply(&mut self) -> Result<bool, String> {
        let base = self.desk.act().ed.setup.as_ref().and_then(|s| s.base.clone());
        let tracks = base.map(|b| self.reached(&b)).unwrap_or_default();
        self.desk.act().ed.close_setup();
        if tracks.is_empty() { return Ok(false) }
        self.render_tracks(&tracks)
    }
    /// the editor's window closed with Instrument Setup open: as if it were closed and what it asks were cancelled
    /// (no OK: nothing rewritten, nor anything left changed that would be), but the profiles made in it kept: only
    /// Cancel takes them away
    pub(crate) fn setup_left(&mut self) -> Result<(), String> {
        let Some(base) = self.desk.act().ed.setup.as_ref().and_then(|s| s.base.clone()) else { return Ok(()) };
        if self.reached(&base).is_empty() { self.desk.act().ed.close_setup() } else { self.discard(false)?; }
        Ok(())
    }
    /// Cancel: the user's profile files and each track's profile as Instrument Setup found them, Instrument Setup closed
    fn setup_discard(&mut self) -> Result<bool, String> { self.discard(true) }
    /// ...the profiles made in it taken away too, or not (made)
    fn discard(&mut self, made: bool) -> Result<bool, String> {
        let base = self.desk.act().ed.setup.as_ref().and_then(|s| s.base.clone());
        self.desk.act().ed.close_setup();
        let Some(base) = base else { return Ok(false) };
        let restored = profile_files::restore(&base.dir, &base.files, made);
        self.desk.profiles_changed();
        let h = self.desk.act().h;
        let back: Vec<(Track, Option<String>)> = (0..h.track_count().unwrap_or(0)).filter_map(|i| h.track_at(i)).filter_map(|t| {
            let was = &base.tracks.iter().find(|b| Some(&b.0) == h.track_guid(t).as_ref())?.1;
            (kept(h, t, "midi_profile") != *was).then(|| (t, was.clone()))
        }).collect();
        for (t, name) in back { self.keep(&[t], "midi_profile", name.as_deref().unwrap_or("").as_bytes()) }
        if let Err(e) = restored { return self.say_box(&e) }
        Ok(true)
    }

    /// what MIDI Setup warns of for the profile shown, kept until
    /// the profile changes: a keyswitch on a pitch the instrument plays (notes on it leave the score),
    /// two markings that can't be read back apart
    fn warned(&mut self, t: Track, p: &Profile, rules: &Value) -> Rc<Warned> {
        let a = self.desk.act();
        let old = a.ed.setup.as_ref().and_then(|s| s.midi.as_ref()?.warned.clone()).filter(|w| w.profile == *p);
        if let Some(w) = old { return w }
        let all = self.instrument(t);
        let h = self.desk.act().h;
        let found: Vec<Value> = all.into_iter().map(|x| {
            let played: serde_json::Map<String, Value> = keyswitch::on_played(h, p, x).into_iter().map(|(id, at)| (id.into(), json!(at))).collect();
            json!({ "played": played, "clashes": if x == t { json!(profiles::clashes(p)) } else { json!([]) } })
        }).collect();
        let w = Rc::new(Warned { profile: p.clone(), said: midi_rules::warnings(rules, &found) });
        self.desk.act().ed.midi_setup_warned(w.clone());
        w
    }

    /// whether an instrument is a drum set (its clef: drums.rs's staves)
    fn drum_set(&mut self, t: Track) -> bool {
        let clef = kept(self.desk.act().h, t, CLEF).or_else(|| self.desk.default_clef(t));
        clef.is_some_and(|c| theory::clef(&c).drum)
    }
    /// MIDI Setup's rows: a drum set's Drum map first (a row opening it: drum_map; how many notes the kit writes
    /// otherwise than General MIDI), then the markings' rules (midi_rules.rs's)
    fn midi_rows(&mut self, t: Track, rules: &Value, profile: Option<&Profile>) -> Vec<Value> {
        let mut out = Vec::new();
        if self.drum_set(t) {
            let n = profile.map_or(0, |p| kit_map(p).text().split(';').filter(|e| !e.is_empty()).count());
            let said = match n { 0 => "General MIDI's".to_string(), 1 => "1 note changed".into(), n => format!("{n} notes changed") };
            out.push(json!({ "title": "Drums" }));
            out.push(json!({ "drum_map": true, "label": "Drum map", "type": said, "value": "Open..." }));
        }
        out.extend(midi_rules::rows(rules));
        out
    }

    fn midi_table(&mut self, t: Track, scale: f64) -> Value {
        let plays = self.plays(t);
        let on = match &plays { Plays::On(l) => Some(l), _ => None };
        let rules = on.map_or(Value::Null, |l| rules_of(&l.profile));
        let own = on.filter(|l| !l.factory);
        let warned = own.map(|l| self.warned(t, &l.profile, &rules));
        let said = |k: &str| warned.as_ref().map_or(&Value::Null, |w| &w.said[k]);
        let all = self.midi_rows(t, &rules, on.map(|l| &l.profile));
        let rows: Vec<Value> = all.into_iter().map(|r| {
            if !r["title"].is_null() { return r }
            if r["drum_map"] == true {           // (open whatever the profile: a built-in one's, to be seen)
                return json!({ "cells": [{ "text": r["label"], "ink": "name", "enabled": true, "indent": points(12.0, scale) },
                                         { "text": r["type"], "enabled": true }, { "text": r["value"], "enabled": true }] })
            }
            let (value, warn) = (r["value"].as_str().unwrap_or(""), !said("rows")[r["id"].as_str().unwrap_or("")].is_null());
            let mut midi = json!({ "text": format!("{}{value}", if warn { "! " } else { "" }), "enabled": own.is_some() && !value.is_empty() });
            if warn { midi["ink"] = json!("warn") }                        // (a warning: in yellow, marked)
            json!({ "cells": [{ "text": r["label"], "ink": "name", "enabled": false, "indent": points(12.0, scale) },
                              { "text": r["type"], "enabled": own.is_some() }, midi] })
        }).collect();
        let hint = match (said("first").as_str(), &plays) {
            (Some(first), _) => {
                let n = said("n").as_i64().unwrap_or(0);
                format!("! {first}{}", if n > 1 { format!(" (+{} more)", n - 1) } else { String::new() })
            }
            (None, Plays::Missing(name)) => format!("Its profile \"{name}\" was not found. Pick one for it."),
            (None, Plays::Nothing) => "No profile. Pick one, or make one with New profile.".into(),
            (None, Plays::On(l)) if l.factory => "Built in: it can't be changed. Duplicate it to set your own.".into(),
            (None, Plays::On(_)) => "Click a type or its MIDI to change it.".into(),
        };
        let name = on.map_or(NONE.into(), |l| String::from_utf8_lossy(&l.profile.name).into_owned());
        json!({ "title": format!("MIDI Setup: {}", titled(&name_of(self.desk.act().h, t))), "cols": columns(&MIDI_COLS), "rows": rows,
                "button": { "caption": "Profile", "text": name }, "dim": 0.35, "margin": 24, "row_h": 24, "head_h": 100, "foot_h": 48,
                "hint": hint, "warn": !said("first").is_null(), "range": "Rows {a}-{b} of {n}. {hint}" })
    }

    fn midi_cell(&mut self, row: Option<usize>, col: &str) -> Result<bool, String> {
        if col == "profile" { return self.midi_profile(&json!({})) }
        let Some(t) = self.midi_track() else { return Ok(false) };
        let shown = self.profile_shown();
        let rules = shown.as_ref().map_or(Value::Null, |l| rules_of(&l.profile));
        let Some(r) = row.and_then(|k| self.midi_rows(t, &rules, shown.as_ref().map(|l| &l.profile)).into_iter().nth(k)) else { return Ok(false) };
        if r["drum_map"] == true { self.desk.act().ed.open_drum_map(); return Ok(false) }
        if self.own_profile().is_none() { return Ok(false) }
        let Some(id) = Some(r["id"].clone()).filter(Value::is_string) else { return Ok(false) };
        match col {
            "type" => self.midi_type(&json!({ "mark": id })),
            "value" => self.midi_rule(&json!({ "mark": id, "t": rules[id.as_str().unwrap_or("")]["type"] })),
            _ => Ok(false),
        }
    }

    /// the instrument's profile, picked: none, one there is, or one made (from scratch, or a copy of the
    /// one shown); the one shown renamed or deleted
    fn midi_profile(&mut self, op: &Value) -> Result<bool, String> {
        let Some(t) = self.midi_track() else { return Ok(false) };
        let all: Vec<(Vec<u8>, String, bool)> = self.desk.profiles().all().map(|l| (l.profile.name.clone(), l.file.clone(), l.factory)).collect();
        let Some(k) = int(op, "picked") else {
            let plays = self.plays(t);
            let (check, gray) = (|on: bool| if on { "!" } else { "" }, |off: bool| if off { "#" } else { "" });
            let mut items = vec![format!("{}{NONE}", check(matches!(plays, Plays::Nothing)))];
            if !all.is_empty() { items.push(String::new()) }
            for (name, file, factory) in &all {
                let on = matches!(&plays, Plays::On(l) if l.file == *file);
                items.push(format!("{}{}{}", check(on), String::from_utf8_lossy(name), if *factory { " (built in)" } else { "" }));
            }
            let (none, fixed) = match &plays { Plays::On(l) => (false, l.factory), _ => (true, true) };
            items.extend([String::new(), "New profile...".into(), format!("{}Duplicate...", gray(none)),
                          format!("{}Rename...", gray(fixed)), format!("{}Delete...", gray(fixed)),
                          String::new(), "Import...".into(), format!("{}Export...", gray(none)), "Export all...".into()]);
            return self.choose("midi_profile", json!({}), &items)
        };
        let k = usize::try_from(k - 1).map_err(|_| "act: no such profile")?;
        if k == 0 { return self.play_by(t, b"") }
        if let Some(p) = all.get(k - 1) { return self.play_by(t, &p.0) }
        match k - 1 - all.len() {
            0 => self.midi_new(&json!({})),
            1 => self.midi_duplicate(&json!({})),
            2 => self.midi_rename(&json!({})),
            3 => self.midi_delete(&json!({})),
            // (the file picked, or the folder offered, by the extension: profile_share.rs)
            4 => { self.answer.insert("run".into(), json!("profiles_import")); Ok(false) }
            k @ (5 | 6) => { self.script("profiles_export", json!({ "all": k == 6 })); Ok(false) }
            _ => Err("act: no such profile".into()),
        }
    }

    fn ask_name(&mut self, act: &str, title: &str, name: &str) -> Result<bool, String> {
        self.ask(json!({ "act": act, "facts": {}, "title": title, "fields": [["Name", name, 160]] }))
    }
    /// a profile just made is the instrument's (or why it wasn't made)
    fn made(&mut self, t: Track, made: Result<(Profile, String), String>) -> Result<bool, String> {
        match made {
            Err(e) => self.problem(&e),
            Ok((p, _)) => { self.desk.profiles_changed(); self.play_by(t, &p.name) }
        }
    }
    fn midi_new(&mut self, op: &Value) -> Result<bool, String> {
        let Some(t) = self.midi_track() else { return Ok(false) };
        let Some(name) = typed(op) else { return self.ask_name("midi_new", "New MIDI profile", "") };
        let (factory, user) = self.desk.profile_dirs();
        self.made(t, profile_files::create(&factory, &user, name.first().unwrap_or(&"").as_bytes()))
    }
    fn midi_duplicate(&mut self, op: &Value) -> Result<bool, String> {
        let Some(t) = self.midi_track() else { return Ok(false) };
        let Plays::On(l) = self.plays(t) else { return Ok(false) };
        let Some(name) = typed(op) else {
            return self.ask_name("midi_duplicate", "Duplicate MIDI profile", &format!("{} copy", String::from_utf8_lossy(&l.profile.name)))
        };
        let (factory, user) = self.desk.profile_dirs();
        let p = profile_files::value(&l.profile);
        let rules = p.get("rules").ok_or("act: no rules")?;
        self.made(t, profile_files::duplicate(&factory, &user, name.first().unwrap_or(&"").as_bytes(), rules, p.get("settings")))
    }
    /// the profile shown renamed, this project's instruments on it following it
    fn midi_rename(&mut self, op: &Value) -> Result<bool, String> {
        let Some(l) = self.own_profile() else { return Ok(false) };
        let old = String::from_utf8_lossy(&l.profile.name).into_owned();
        let Some(name) = typed(op) else { return self.ask_name("midi_rename", "Rename MIDI profile", &old) };
        let name = *name.first().unwrap_or(&"");
        if name == old { return Ok(false) }
        let (factory, user) = self.desk.profile_dirs();
        match profile_files::rename(&factory, &user, &profile_files::value(&l.profile), Some(&l.file), false, name.as_bytes()) {
            Err(e) => self.problem(&e),
            Ok((name, _)) => {
                self.desk.profiles_changed();
                let users = self.on_profile(&old);
                self.keep(&users, "midi_profile", &name);              // (the same rules: their MIDI as it is)
                Ok(!users.is_empty())
            }
        }
    }
    /// the profile shown deleted once that's confirmed (sure, with its name and file): its file removed,
    /// its instruments back on none, their MIDI too
    fn midi_delete(&mut self, op: &Value) -> Result<bool, String> {
        if op.get("sure").is_none_or(|v| v != true) {
            let Some(l) = self.own_profile() else { return Ok(false) };
            let name = String::from_utf8_lossy(&l.profile.name).into_owned();
            let h = self.desk.act().h;
            let using = tracks::midi_tracks(h)?.iter().filter(|e| kept(h, e.1, "midi_profile").is_some_and(|n| n.eq_ignore_ascii_case(&name))).count();
            let also = match using {
                0 => String::new(),
                1 => " 1 instrument in this project uses it; it goes back to None.".into(),
                n => format!(" {n} instruments in this project use it; they go back to None."),
            };
            self.answer.insert("confirm".into(), json!({ "act": "midi_delete", "facts": { "sure": true, "name": name, "file": l.file }, "yes": "Delete",
                "text": format!("Delete the MIDI profile \"{name}\"? Its file is removed; this can't be undone.{also}") }));
            return Ok(false)
        }
        let (name, file) = text(op, "name").zip(text(op, "file")).ok_or("act: no profile")?;
        let (_, user) = self.desk.profile_dirs();
        if let Err(e) = profile_files::delete(&user, name.as_bytes(), Some(file), false) { return self.say_box(&e) }
        self.desk.profiles_changed();
        let users = self.on_profile(name);
        if self.midi_track().is_some_and(|t| users.contains(&t)) { self.desk.act().ed.midi_setup_top() }
        self.keep(&users, "midi_profile", b"");
        if !users.is_empty() { self.rewrite(&users)?; }
        Ok(!users.is_empty())
    }
    /// what went wrong, said in the banner
    pub(crate) fn say_box(&mut self, e: &str) -> Result<bool, String> { self.desk.act().ed.say(e); Ok(false) }

    /// a marking's (mark) rule given another type, picked
    fn midi_type(&mut self, op: &Value) -> Result<bool, String> {
        let Some(l) = self.own_profile() else { return Ok(false) };
        let id = text(op, "mark").ok_or("act: no marking")?;
        let types = midi_rules::types(id).ok_or_else(|| format!("Not a marking: {id}"))?;
        let Some(k) = int(op, "picked") else {
            let now = rules_of(&l.profile)[id]["type"].clone();
            let items: Vec<String> = types.iter().map(|t| format!("{}{}", if now == **t { "!" } else { "" }, midi_rules::type_label(t))).collect();
            return self.choose("midi_type", json!({ "mark": id }), &items)
        };
        let t = usize::try_from(k - 1).ok().and_then(|k| types.get(k)).ok_or("act: no such type")?;
        self.midi_rule(&json!({ "mark": id, "t": t }))
    }

    /// a marking's (mark) rule set to type t in the profile shown: what the type asks for typed (a
    /// tremolo's rate, picked), checked, then saved
    fn midi_rule(&mut self, op: &Value) -> Result<bool, String> {
        let Some(l) = self.own_profile() else { return Ok(false) };
        let (id, t) = text(op, "mark").zip(text(op, "t")).ok_or("act: no rule")?;
        let rules = rules_of(&l.profile);
        let dyn_cc = rules["dyn_source"]["cc"].as_f64().map_or(codes::CC_DYNAMICS, |x| x as i64);
        let fields = midi_rules::fields(id, t, dyn_cc);
        let facts = json!({ "mark": id, "t": t });
        let texts: Vec<String> = match fields.first() {
            None => vec![],
            Some(f) if f.kind == "choice" => {
                let Some(k) = int(op, "picked") else {
                    let now = if rules[id]["type"] == t { rules[id][f.key].as_str() } else { None };
                    let items: Vec<String> = midi_rules::RATES.iter().map(|r| format!("{}{}", if now == Some(r.0) { "!" } else { "" }, r.1)).collect();
                    return self.choose("midi_rule", facts, &items)
                };
                vec![usize::try_from(k - 1).ok().and_then(|k| midi_rules::RATES.get(k)).ok_or("act: no such rate")?.0.into()]
            }
            Some(_) => {
                let Some(texts) = typed(op) else {
                    let title = format!("MIDI for {}: {}", midi_rules::label(id), midi_rules::type_label(t));
                    let fields: Vec<Value> = fields.iter().enumerate().map(|(k, f)| {
                        let now = midi_rules::field_text(f.key, f.kind, &f.default, &rules[id]);
                        if k == 0 { json!([f.caption, now, 60]) } else { json!([f.caption, now]) }
                    }).collect();
                    return self.ask(json!({ "act": "midi_rule", "facts": facts, "title": title, "fields": fields }))
                };
                texts.into_iter().map(String::from).collect()
            }
        };
        let set = midi_rules::rule_from(id, t, &texts, dyn_cc).and_then(|rule| self.set_rule(&l, id, &rule));
        match set {
            Ok(()) => {
                let users = self.on_profile(&String::from_utf8_lossy(&l.profile.name));
                self.rewrite(&users)
            }
            Err(e) if op.get("typed").is_some() => self.problem(&e),
            Err(e) => self.say_box(&e),
        }
    }
    /// a rule set in a profile, and its file saved
    fn set_rule(&mut self, l: &Listed, id: &str, rule: &Value) -> Result<(), String> {
        let rule = profiles::decode(rule.to_string().as_bytes()).ok().flatten().ok_or("not a rule")?;
        let mut p = l.profile.clone();
        p.rules.iter_mut().find(|r| r.0 == id).ok_or_else(|| format!("Not a marking: {id}"))?.1 = rule;
        let (_, user) = self.desk.profile_dirs();
        profile_files::save(&user, &profile_files::value(&p), Some(&l.file)).map_err(|e| format!("The profile could not be saved: {e}"))?;
        self.desk.profiles_changed();
        Ok(())
    }

    // ---- the Drum map (a drum set's kit) ----

    /// its table: each drum of each family, the MIDI notes that play it, how it's written
    fn drum_table(&mut self, t: Track, scale: f64) -> Value {
        let shown = self.profile_shown();
        let own = shown.as_ref().is_some_and(|l| !l.factory);
        let kit = shown.as_ref().map(|l| kit_map(&l.profile)).unwrap_or_default();
        let rows: Vec<Value> = drum_rows().into_iter().map(|r| {
            let Some(d) = r["drum"].as_i64() else { return r };
            let notes = notes_of(&kit, d);
            let changed = notes != [d] || notes.iter().any(|&p| kit.has(p));
            let said = if notes.is_empty() { "-".to_string() } else { notes.iter().map(|&p| note_text(p)).collect::<Vec<_>>().join(", ") };
            json!({ "cells": [{ "text": format!("{}{}", drums::gm_name(d), if changed { " *" } else { "" }), "ink": "name", "enabled": false, "indent": points(12.0, scale) },
                              { "text": said, "enabled": own }, { "text": drum_text(&look_of(&kit, d)), "enabled": own }] })
        }).collect();
        let hint = match &shown {
            None => "No profile: General MIDI's drums. Pick or make one in MIDI Setup to map a kit.",
            Some(l) if l.factory => "Built in: it can't be changed. Duplicate it in MIDI Setup to map your own kit.",
            Some(_) => "Click a drum's MIDI notes to add or take one away, or how it's written to change it. * not as General MIDI has it.",
        };
        let profile = shown.map_or(NONE.into(), |l| String::from_utf8_lossy(&l.profile.name).into_owned());
        json!({ "title": format!("Drum map: {} ({profile})", titled(&name_of(self.desk.act().h, t))), "cols": columns(&DRUM_COLS), "rows": rows,
                "dim": 0.35, "margin": 36, "row_h": 24, "head_h": 64, "foot_h": 48, "hint": hint, "range": "Drums {a}-{b} of {n}. {hint}" })
    }
    /// a cell of it pressed (row, from 0)
    fn drum_cell(&mut self, row: Option<usize>, col: &str) -> Result<bool, String> {
        if self.own_profile().is_none() { return Ok(false) }
        let Some(d) = row.and_then(|k| drum_rows().into_iter().nth(k)).and_then(|r| r["drum"].as_i64()) else { return Ok(false) };
        match col { "notes" => self.drum_notes(&json!({ "drum": d })), "look" => self.drum_look(&json!({ "drum": d })), _ => Ok(false) }
    }
    /// the profile shown's kit with notes written so (none: as General MIDI has it), saved
    fn set_kit(&mut self, l: &Listed, changes: &[(i64, Option<Drum>)]) -> Result<bool, String> {
        let text = changes.iter().fold(kit_map(&l.profile), |m, &(p, d)| m.with(p, d)).text();
        let mut p = l.profile.clone();
        let mut settings = match p.settings.take() { Some(profiles::Value::Object(m)) => m, _ => Default::default() };
        if text.is_empty() { settings.remove(drums::KIT_SETTING.as_bytes()); } else { settings.insert(drums::KIT_SETTING.as_bytes().to_vec(), profiles::Value::Str(text.into_bytes())); }
        p.settings = (!settings.is_empty()).then_some(profiles::Value::Object(settings));
        let (_, user) = self.desk.profile_dirs();
        if let Err(e) = profile_files::save(&user, &profile_files::value(&p), Some(&l.file)) { return self.say_box(&format!("The profile could not be saved: {e}")) }
        self.desk.profiles_changed();                 // (its drum sets' staves read again with it)
        Ok(true)
    }
    fn op_drum(op: &Value) -> Result<i64, String> { int(op, "drum").filter(|d| (35..=81).contains(d)).ok_or_else(|| "act: no drum".into()) }
    /// a drum's MIDI notes, from a menu: another one added, or one taken away (back to the drum General MIDI has
    /// on it, or none; a General MIDI drum's own note moves only by being given to another drum)
    fn drum_notes(&mut self, op: &Value) -> Result<bool, String> {
        let Some(l) = self.own_profile() else { return Ok(false) };
        let d = Self::op_drum(op)?;
        let notes = notes_of(&kit_map(&l.profile), d);
        let Some(k) = int(op, "picked") else {
            let mut items = vec!["Add a MIDI note...".to_string()];
            if !notes.is_empty() { items.push(String::new()) }
            for &p in &notes {
                items.push(if p == d { format!("#{}: General MIDI's (give it to another drum to move it)", note_text(p)) } else { format!("Take away {}", note_text(p)) });
            }
            return self.choose("drum_notes", json!({ "drum": d }), &items)
        };
        match usize::try_from(k - 1).ok() {
            Some(0) => self.drum_add(&json!({ "drum": d })),
            Some(i) => {
                let p = *notes.get(i - 1).ok_or("act: no such note")?;
                if p == d { return Ok(false) }
                self.set_kit(&l, &[(p, None)])
            }
            None => Err("act: no such item".into()),
        }
    }
    /// another MIDI note for a drum, typed (a number, or a name: C4 is 60): written as the drum is (taken from the
    /// drum it played, if any)
    fn drum_add(&mut self, op: &Value) -> Result<bool, String> {
        let Some(l) = self.own_profile() else { return Ok(false) };
        let d = Self::op_drum(op)?;
        let Some(t) = typed(op) else {
            return self.ask(json!({ "act": "drum_add", "facts": { "drum": d }, "fields": [["MIDI note", "", 60]],
                                    "title": format!("A MIDI note for the {} (a number, or a name: C4 is 60)", drums::gm_name(d).to_lowercase()) }))
        };
        let Some(p) = midi_rules::parse_note(field(&t, 0)) else {
            return self.problem("Not a MIDI note: a number from 0 to 127, or a name such as C1 or F#2.")
        };
        let look = look_of(&kit_map(&l.profile), d);
        self.set_kit(&l, &[(p, Some(Drum { like: d, ..look }))])
    }
    /// how a drum is written (all its notes), from a menu: its head, its place, who plays it, the sign over it, or
    /// General MIDI's way again
    fn drum_look(&mut self, op: &Value) -> Result<bool, String> {
        let Some(l) = self.own_profile() else { return Ok(false) };
        let d = Self::op_drum(op)?;
        let kit = kit_map(&l.profile);
        let now = look_of(&kit, d);
        let check = |on: bool| if on { "!" } else { "" };
        let (mut items, mut sets): (Vec<String>, Vec<Drum>) = (Vec::new(), Vec::new());
        let mut sub = |title: &str, leaves: Vec<(String, bool, Drum)>| {
            items.push(format!(">{title}"));
            let n = leaves.len();
            for (k, (label, on, x)) in leaves.into_iter().enumerate() {
                items.push(format!("{}{}{label}", check(on), if k + 1 == n { "<" } else { "" }));
                sets.push(x);
            }
        };
        sub("Notehead", drums::HEADS.iter().map(|h| (h.2.to_string(), now.head == h.1, Drum { head: h.1, ..now })).collect());
        sub("Place on the staff", vec![("Higher".into(), false, Drum { pos: now.pos + 1, ..now }), ("Lower".into(), false, Drum { pos: now.pos - 1, ..now })]);
        sub("Played by", vec![("Hands (stem up)".into(), !now.foot, Drum { foot: false, ..now }), ("Feet (stem down)".into(), now.foot, Drum { foot: true, ..now })]);
        sub("Sign over it", drums::SIGNS.iter().map(|s| (s.2.to_string(), now.sign == s.1, Drum { sign: s.1, ..now })).collect());
        let usual = drums::usual(d);
        items.extend([String::new(), format!("{}As General MIDI has it", if now == usual { "#" } else { "" })]);
        sets.push(usual);
        let Some(k) = int(op, "picked") else { return self.choose("drum_look", json!({ "drum": d }), &items) };
        let look = *usize::try_from(k - 1).ok().and_then(|k| sets.get(k)).ok_or("act: no such item")?;
        let changes: Vec<(i64, Option<Drum>)> = notes_of(&kit, d).into_iter().map(|p| (p, Some(Drum { like: d, ..look }))).collect();
        self.set_kit(&l, &changes)
    }

    /// these acts by their names (None: another's)
    pub(crate) fn setup_act(&mut self, act: &str, op: &Value) -> Option<Result<bool, String>> {
        Some(match act {
            "setup_cell" => self.setup_cell(op),
            "setup_name" => self.setup_name(op),
            "setup_abbr" => self.setup_abbr(op),
            "setup_clef" => self.setup_clef(op),
            "midi_profile" => self.midi_profile(op),
            "midi_new" => self.midi_new(op),
            "midi_duplicate" => self.midi_duplicate(op),
            "midi_rename" => self.midi_rename(op),
            "midi_delete" => self.midi_delete(op),
            "midi_type" => self.midi_type(op),
            "midi_rule" => self.midi_rule(op),
            "drum_notes" => self.drum_notes(op),
            "drum_add" => self.drum_add(op),
            "drum_look" => self.drum_look(op),
            "setup_apply" => self.setup_apply(),
            "setup_discard" => self.setup_discard(),
            _ => return self.share_act(act, op),
        })
    }
}

fn points(pt: f64, scale: f64) -> f64 { (pt * scale + 0.5).floor() }

/// the tables to draw, the one on top last (op: above.rs's: view the window, mx, my the mouse): which, and setup.rs's
/// dialog (setup_view.rs's draw_setup draws each). MIDI Setup is closed where its instrument is gone;
/// open, it takes the mouse
pub fn tables(desk: &mut dyn Desk, op: &Value) -> Result<Vec<(&'static str, Value)>, String> {
    let mut d = Edits::new(desk);
    if d.desk.act().ed.setup.is_none() { return Err("setup: not open".into()) }
    let n = |k: &str| op["view"].get(k).and_then(Value::as_f64).ok_or_else(|| format!("setup: the view has no {k}"));
    let (scale, x, y) = (n("ui")?, n("gutter")?, n("toolbar")?);
    let area = json!({ "x": x, "y": y, "w": n("w")? - x, "h": n("h")? - y });
    let midi = d.midi_track();
    if midi.is_none() { d.desk.act().ed.close_midi_setup() }
    let mut out = vec![("setup", d.setup_table(scale)?)];
    if let Some(t) = midi { out.push(("midi", d.midi_table(t, scale))) }
    if let Some(t) = midi.filter(|_| d.desk.act().ed.setup.as_ref().is_some_and(|s| s.drums.is_some())) { out.push(("drums", d.drum_table(t, scale))) }
    let top = out.len() - 1;
    for (k, (_, table)) in out.iter_mut().enumerate() {
        table["scale"] = json!(scale);
        table["area"] = area.clone();
        table["mouse"] = if k == top { json!({ "x": op["mx"], "y": op["my"] }) } else { json!({ "x": -1, "y": -1 }) };
    }
    Ok(out)
}

/// a call that draws nothing (setup_view.rs's setup_call): opened, the profiles' files are read again
/// (changed elsewhere?) and what it finds kept; closed by a key, it may ask first (closed)
pub fn call(desk: &mut dyn Desk, op: &Value) -> Result<Value, String> {
    let open = text(op, "op") == Some("open");
    if open {
        desk.profiles_changed();
        desk.act().ed.begin_press(None);             // (the toolbar press that opened it is over)
    }
    let was = desk.act().ed.setup.clone();
    let r = desk.act().ed.setup_call(op)?;
    if open {
        let b = Edits::new(desk).base();
        desk.act().ed.setup_base(b);
    }
    if r["act"] == "closed" && r["which"] == "setup" && closed(desk, was)? { return Ok(json!({})) }
    Ok(r)
}

/// Instrument Setup closed by a key or the mouse (`was`: it as it was open): whether it's open again, asking first
/// (Edits' closed)
pub fn closed(desk: &mut dyn Desk, was: Option<Setup>) -> Result<bool, String> { Edits::new(desk).closed(was) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_row_says() {
        let row = |staves: &[(&str, &str)]| Row { track: Track(8 as *mut _), name: "Tk".into(), depth: 0, grand: false,
                                                  staves: staves.iter().map(|s| (s.0.into(), s.1.into())).collect() };
        assert_eq!((row(&[]).score_name(), row(&[]).named()), ("Tk", true), "hidden: its track's name");
        assert_eq!((row(&[("Piano", "treble")]).score_name(), row(&[("Piano", "treble")]).named()), ("Piano", true));
        assert_eq!((row(&[("", "bass")]).score_name(), row(&[("", "bass")]).named()), ("Tk", false), "a keyboard's other hand");
        assert_eq!([semis_text(0), semis_text(2), semis_text(-3)], ["0", "+2", "-3"]);
        assert_eq!([clef_label(&CLEF_CHOICES, Some("percussion")), clef_label(&CLEF_CHOICES, Some("single")), clef_label(&STAFF_CLEFS, None)],
                   ["Percussion (one line)", "Single", "?"]);
    }

    #[test]
    fn a_kit_said() {
        assert_eq!([-1, 0, 1, 4, 8, 10].map(place_text), ["below the staff (-1)", "line 1", "space 1", "line 3", "line 5", "above the staff (+2)"]);
        assert_eq!([drum_text(&drums::usual(38)), drum_text(&drums::usual(36)), drum_text(&drums::usual(46))],
                   ["space 3, normal, hands", "space 1, normal, feet", "above the staff (+1), x, hands, open (o)"]);
        let mut p = profiles::blank(b"Kit");
        assert_eq!((notes_of(&kit_map(&p), 36), notes_of(&kit_map(&p), 38)), (vec![36], vec![38]), "no kit: General MIDI's notes");
        p.settings = profiles::decode(br#"{ "drum_map": "24:1:x:f:-:36;38:5:o:h:-:40" }"#).unwrap();
        let kit = kit_map(&p);
        assert_eq!((notes_of(&kit, 36), notes_of(&kit, 38), notes_of(&kit, 40)), (vec![24, 36], vec![], vec![38, 40]), "the kit's notes by the drum they play");
        assert_eq!((look_of(&kit, 36).head, look_of(&kit, 38)), (Some("drumX"), drums::usual(38)), "written as its first note, else as General MIDI has it");
        let all: Vec<i64> = drum_rows().iter().filter_map(|r| r["drum"].as_i64()).collect();
        let mut sorted = all.clone();
        sorted.sort();
        assert_eq!(sorted, (35..=81).collect::<Vec<_>>(), "every General MIDI drum listed once");
    }

    #[test]
    fn a_profiles_rules_as_json() {
        let mut p = profiles::blank(b"Mine");
        p.rules.iter_mut().find(|r| r.0 == "staccato").unwrap().1 = profiles::decode(br#"{ "type": "keyswitch", "note": 24 }"#).unwrap().unwrap();
        let r = rules_of(&p);
        assert_eq!((&r["staccato"], &r["accent"]), (&json!({ "type": "keyswitch", "note": 24 }), &json!({ "type": "none" })));
    }
}
