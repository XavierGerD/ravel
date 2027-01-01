//! The editor's actions, each done whole by the core
//! (ScoreCore_EditorAct): worked out on the score laid out now and the editor's state, the
//! project's data written, the undo step made (undo.rs: its name, what it keeps), the notice said.
//! The script calls one from a button, a menu or a key and only has the score read again when the
//! answer says so (edited).
//!
//! The first group: the page's formatting and the score's own settings (was Score Editor.lua's
//! PV.optimize_layout, PV.fit_to_page, PV.make_system, PV.make_page, PV.clear_formatting,
//! PV.delete_break, PV.hide_staves, PV.show_staff, PV.show_all_staves, PV.toggle_hidden,
//! resize_bars, PV.barline_drop, PV.bar_numbers_height, the breaks
//! of a bar's menu, the Score menu's transposed score, bar numbers and key). formatting.rs,
//! spacing.rs and project.rs work out what each writes. The third: what's deleted (deletes.rs; the
//! second, what was dragged let go, is the mouse's: drops.rs). The fourth: how the selected notes are
//! written, their pitch, voice, stems and staff (note_acts.rs). The fifth: how long they are, their
//! values, ties and tuplets (value_acts.rs). The sixth: the markings put on them (mark_acts.rs). The
//! seventh: clefs, 8va lines, time signatures, keys and the tempo (bar_acts.rs), the tempo
//! markings and recorded rubato (tempo_acts.rs). The eighth: note input, and the notes heard
//! (input_acts.rs). The ninth: the stems turned over (stem_acts.rs; the rest of it is the mouse's:
//! lifts.rs). The tenth: copy, cut, paste and repeat (copy_acts.rs). The eleventh: what is done to
//! whole takes and tracks (take_acts.rs). The twelfth: lyrics (lyrics.rs; the rest of it is the
//! mouse's, a staff dragged up or down: lifts.rs). The thirteenth: what a click, a box or a key
//! selects (select_acts.rs). The fourteenth: what the marking menus, the dictionary and the settings'
//! dialogs do (menu_acts.rs). The fifteenth: Instrument Setup and MIDI Setup (setup_acts.rs). The
//! sixteenth: the score's right-click menus, the radial one too, and T, K and Q's (score_menus.rs). The
//! seventeenth: the toolbar's menus and the ribbon's buttons (tab_menus.rs). The nineteenth (the
//! eighteenth is the mouse's: under.rs): the score exported (export.rs).

use std::collections::BTreeSet;

use score_host::{Host, Staged, Target, Track};
use serde_json::{json, Value};

use crate::desk::{Desk, Edits};
use crate::editor::{Editor, Field, SECTION};
use crate::formatting;
use crate::layout::{Layout, MarkRec};
use crate::live::Live;
use crate::model::Staff;
use crate::pages::Pages;
use crate::project::{self, Writes};
use crate::query;
use crate::ribbon::{bars_label, filter_kinds, FILTERS};
use crate::sel_bars::Range;
use crate::select_acts::bar_at;
use crate::spacing::{self, Gaps};
use crate::theory::TPQ;
use crate::track::Num;
use crate::undo::{Undo, ITEMS, PROJECT, TRACKS};
use crate::writes::Plan;

/// the page's formatting tools: not done while Focus on staves is on, its lines laid out without it
const FORMATS: [&str; 11] = ["even", "fit", "repair", "delete_break", "break", "make_system", "make_page", "clear", "hide_staves",
                             "show_staff", "show_all_staves"];
const FOCUSED: &str = "Focus on staves is on: turn it off to change the page's layout.";

/// what an action is done on: the host, its undo, the editor, the score laid out now (shown: false
/// when there's none, a message in its place)
pub struct Act<'a> {
    pub h: &'a dyn Host,
    pub undo: &'a mut Undo,
    pub live: &'a mut Live,
    pub ed: &'a mut Editor,
    pub lay: &'a Layout,
    pub staves: &'a [Staff],
    pub pages: Option<&'a Pages>,
    /// the staves' ids (their track's GUID and grand part)
    pub ids: &'a [String],
    pub shown: bool,
}

pub(crate) fn int(op: &Value, k: &str) -> Option<i64> { op.get(k).and_then(Value::as_f64).filter(|x| x.is_finite()).map(|x| x as i64) }
pub(crate) fn need(op: &Value, k: &str) -> Result<i64, String> { int(op, k).ok_or_else(|| format!("act: no {k}")) }
pub(crate) fn text<'v>(op: &'v Value, k: &str) -> Option<&'v str> { op.get(k).and_then(Value::as_str) }

impl Act<'_> {
    pub(crate) fn write(&mut self, w: &Writes) { for (k, v) in w { self.undo.set_project(self.h, SECTION, k, v); } }
    pub(crate) fn write_one(&mut self, key: &str, v: &[u8]) { self.undo.set_project(self.h, SECTION, key, v); }
    /// a track's writer's writes made (writes.rs): the track's own data's, or an item's take's
    pub(crate) fn write_track(&mut self, track: Track, plan: &Plan) { self.write_track_as(track, plan, false) }
    /// ...quiet: no step of the layout's opened for it (one of the action's own comes after)
    pub(crate) fn write_track_as(&mut self, track: Track, plan: &Plan, quiet: bool) {
        for w in &plan.writes {
            let Some(item) = w.item else { self.undo.set_track(self.h, track, &w.key, &w.value, quiet); continue };
            let Some((_, take)) = self.h.track_items(track).into_iter().find(|e| e.0 == item) else { continue };
            let before = self.h.change_count();
            self.h.clip_set_bytes(take, &format!("ScoreEditor.{}", w.key), &w.value);
            self.undo.reads.mark(self.h, take.0, before);
        }
    }
    /// what was worked out on a `Staged` host written: the tracks', the takes' and the project's data
    pub(crate) fn write_staged(&mut self, st: Staged) {
        for (on, key, value) in st.writes() {
            match on {
                Target::Track(t) => { self.undo.set_track(self.h, t, key.strip_prefix("ScoreEditor.").unwrap_or(&key), &value, false); }
                Target::Clip(c) => {
                    let before = self.h.change_count();
                    self.h.clip_set_bytes(c, &key, &value);
                    self.undo.reads.mark(self.h, c.0, before);
                }
                Target::Project(section) => { self.undo.set_project(self.h, &section, &key, &value); }
            }
        }
    }
    /// the undo step of what was just written
    pub(crate) fn step(&mut self, name: &str, flags: i32) { self.undo.point(self.h, self.live, &format!("Score Editor: {name}"), flags) }
    pub(crate) fn say(&mut self, text: &str) { self.ed.toast(text) }
    /// a selected passage keeps its notes selected once the score is laid out again
    pub(crate) fn keep_passage(&mut self) -> Result<(), String> {
        if self.ed.passage.is_some() { self.ed.change("reselect", Field::Bool(true))? }
        Ok(())
    }

    pub(crate) fn passage(&self) -> Option<Range> { if self.shown { self.ed.passage_range(self.lay) } else { None } }
    /// the bars an action is on (0-based, first and last): those given, else the passage's
    fn bars(&self, op: &Value) -> Option<(i64, i64)> {
        int(op, "m1").zip(int(op, "m2")).or_else(|| self.passage().map(|r| (r.m1, r.m2)))
    }
    /// ...else the edit cursor's
    pub(crate) fn bars_or_cursor(&self, op: &Value) -> Option<(i64, i64)> {
        self.bars(op).or_else(|| {
            let tick = self.h.time_qn(self.h.edit_cursor()?)? * TPQ as f64;
            let m = self.lay.mticks.iter().position(|&(start, len)| tick >= start as f64 && tick < (start + len) as f64)? as i64;
            Some((m, m))
        })
    }
    /// where the score ends, in ticks (none: no score laid out)
    pub(crate) fn score_end(&self) -> Option<f64> { self.lay.mticks.last().map(|t| (t.0 + t.1) as f64) }
    /// the pages shown (none: no score, or no pages of it)
    fn paged(&self) -> Option<&Pages> { self.pages.filter(|_| self.shown && self.ed.page) }
    fn gaps(&self) -> Gaps { project::line_gaps(self.h).into_iter().map(|(k, n)| (k, n.f())).collect() }

    /// Even layout: the lines of the passage, else of the notes or the marking selected, else every
    /// one. A layout edit, with no MIDI prepared
    fn even(&mut self) -> Result<bool, String> {
        let Some(pg) = self.paged().filter(|pg| !pg.systems.is_empty()) else { return Ok(false) };
        let bars = self.passage().map(|r| (r.m1 as f64, r.m2 as f64));
        let mut ticks = if bars.is_some() { vec![] } else { query::selected_ticks(self.lay, self.staves) };
        if bars.is_none() && ticks.is_empty() { ticks.extend(self.ed.mark.as_ref().and_then(|m| m.tick)) }
        match spacing::even(self.lay, pg, self.ids, &self.gaps(), bars, &ticks) {
            Ok((map, true)) => { self.write(&spacing::writes_of(&map)); self.step("even layout", TRACKS) }
            Ok(_) => {}
            Err(e) => self.say(&format!("Even layout failed: {e}")),
        }
        self.keep_passage()?;
        Ok(true)
    }

    /// Fit to page; it says when a page overflows, or when there was nothing to do
    fn fit(&mut self) -> Result<bool, String> {
        let Some(pg) = self.paged().filter(|pg| !pg.systems.is_empty()) else { return Ok(false) };
        match spacing::fit(self.lay, pg, self.ids, &self.gaps()) {
            Ok(f) => {
                if f.changed { self.write(&spacing::writes_of(&f.map)); self.step("fit systems to page", TRACKS) }
                if f.overlap { self.say("Fit to page: a page has more systems than fit on it.") }
                else if !f.changed && f.short {
                    self.say("Fit to page: nothing to move.")
                } else if !f.changed { self.say("Fit to page: the pages are filled already.") }
            }
            Err(e) => self.say(&format!("Fit to page failed: {e}")),
        }
        self.keep_passage()?;
        Ok(true)
    }

    /// an older project's room over lines hiding staves let go, once a project (after each reading)
    fn repair(&mut self) -> bool {
        let Some(pg) = self.paged() else { return false };
        let (w, changed) = formatting::repair(self.h, Some(pg));
        self.write(&w);
        if changed { self.step("repair hidden staff system spacing", TRACKS) }
        changed
    }

    /// the selected break's mark deleted: the break it shows taken out
    fn delete_break(&mut self) -> bool {
        let Some(bar) = self.ed.others.brk else { return false };
        self.ed.select_break(None);
        if !self.shown { return false }
        let (w, Some(kind)) = formatting::delete_break(self.h, bar as i64) else { return false };
        self.write(&w);
        self.step(&format!("remove {} break", String::from_utf8_lossy(&kind)), PROJECT);
        true
    }

    /// Make into system, Make into page: the bars on one line, or one page, of their own; made
    /// again, let go
    fn make(&mut self, op: &Value, page: bool) -> bool {
        let Some((m1, m2)) = self.bars(op).filter(|_| self.shown) else { return false };
        let (w, undo) = if page { formatting::make_page(self.h, self.lay, m1, m2) } else { formatting::make_system(self.h, self.lay, m1, m2) };
        self.write(&w);
        self.step(&format!("{} {}", if undo { "unlock" } else { "make into" }, if page { "page" } else { "system" }), PROJECT);
        true
    }

    /// Clear formatting: what was set by hand on the bars let go (hidden staves stay hidden)
    fn clear(&mut self, op: &Value) -> Result<bool, String> {
        if self.paged().is_none() { return Ok(false) }
        let Some((m1, m2)) = self.bars(op) else { self.say("Clear formatting: select bars first."); return Ok(false) };
        let (w, changed) = formatting::clear(self.h, self.lay, self.pages, m1, m2)?;
        self.write(&w);
        if !changed { self.say(&format!("Clear formatting: nothing set by hand on {}.", bars_label(m1, m2))); return Ok(false) }
        if self.ed.others.brk.map_or(false, |b| b >= m1 as f64 && b <= m2 as f64) { self.ed.select_break(None) }
        self.step("clear formatting", PROJECT);
        self.keep_passage()?;
        Ok(true)
    }

    /// Hide empty staves: the passage's bars on its staves; from a bar's menu (m1, m2, staff), those
    /// bars on the staff clicked unless they're in the passage
    fn hide_staves(&mut self, op: &Value) -> bool {
        let given = int(op, "m1").zip(int(op, "m2"));
        let on = match self.passage() {
            Some(r) if given.map_or(true, |(a, _)| a >= r.m1 && a <= r.m2) => Some((r.m1, r.m2, r.s1 as i64, r.s2 as i64)),
            _ => given.zip(int(op, "staff")).map(|((a, b), s)| (a, b, s, s)),
        };
        let Some((m1, m2, s1, s2)) = on else { self.say("Hide empty staves: select bars first."); return false };
        if !self.shown { return false }
        let w = formatting::hide(self.h, self.pages, self.ids, m1, m2, s1, s2);
        self.write(&w);
        self.step("hide empty staves", PROJECT);
        true
    }

    /// an instrument (staves first to last, 1-based) line `line` (1-based) hides, shown on it again
    fn show_staff(&mut self, op: &Value) -> Result<bool, String> {
        let (line, first, last) = (need(op, "line")?, need(op, "first")?, need(op, "last")?);
        let Some(pg) = self.pages.filter(|_| self.shown) else { return Ok(false) };
        let k = usize::try_from(line - 1).map_err(|_| "act: no such line")?;
        let name = formatting::hidden_on(self.lay, Some(pg), k).into_iter().find(|x| x.first as i64 == first).map(|x| x.name)
            .ok_or("act: that line doesn't hide that staff")?;
        let w = formatting::show(self.h, self.lay, pg, self.ids, k, first.max(0) as usize, last.max(0) as usize)?;
        self.write(&w);
        self.step(&format!("show {name}"), PROJECT);
        Ok(true)
    }

    fn show_all(&mut self) -> bool {
        if !self.shown { return false }
        let Some(w) = formatting::show_all(self.h, self.pages) else { return false };
        self.write(&w);
        self.step("show all staves", PROJECT);
        true
    }

    /// a line or page break after a bar (its menu): put there, or taken out
    fn toggle_break(&mut self, op: &Value) -> Result<bool, String> {
        let bar = need(op, "bar")?;
        let kind = text(op, "kind").filter(|k| matches!(*k, "line" | "page")).ok_or("act: a break is a line's or a page's")?;
        self.write(&formatting::toggle_break(self.h, bar, kind));
        self.step(&format!("{kind} break"), PROJECT);
        Ok(true)
    }

    /// bars wider (by > 1) or narrower: their note spacing; by none: as the score spaces them again.
    /// Those given, else the passage's, else the edit cursor's bar
    fn bar_width(&mut self, op: &Value) -> Result<bool, String> {
        let Some((m1, m2)) = self.bars_or_cursor(op).filter(|_| self.shown) else { return Ok(false) };
        self.scale(m1, m2, op.get("by").and_then(Value::as_f64))?;
        Ok(true)
    }
    fn scale(&mut self, m1: i64, m2: i64, by: Option<f64>) -> Result<(), String> {
        let ticks: Vec<Num> = (m1..=m2).filter_map(|m| self.lay.mticks.get(usize::try_from(m).ok()?)).map(|t| Num::I(t.0)).collect();
        let w = project::scale_bar_widths(self.h, &ticks, by)?;
        self.write(&w);
        Ok(())
    }

    /// a barline let go after it was dragged: on the pages, the rooms it moved (room: spaces right; side:
    /// barline_drag.rs's), else its bar's width as it was laid out (by: press_view.rs)
    fn barline(&mut self, op: &Value) -> Result<bool, String> {
        if let Some(by) = op.get("room").and_then(Value::as_f64).filter(|b| b.is_finite()) {
            let side = text(op, "side").and_then(crate::barline_drag::Side::of_name).ok_or("act: no side")?;
            let Some(m) = usize::try_from(need(op, "bar")?).ok().filter(|&m| self.shown && m < self.lay.mticks.len()) else { return Ok(false) };
            if by == 0.0 { return Ok(false) }
            let starts: Vec<i64> = self.lay.mticks.iter().map(|t| t.0).collect();
            self.undo.begin(self.h);
            self.write(&crate::barline_drag::writes(self.h, &starts, side, m, by));
            let flags = ITEMS | self.undo.touched();
            self.undo.end(self.h, self.live, "Score Editor: move barline", flags);
            return Ok(true);
        }
        let (bar, by) = (need(op, "bar")?, op.get("by").and_then(Value::as_f64).ok_or("act: no by")?);
        let there = self.shown && usize::try_from(bar).ok()
            .is_some_and(|b| b < self.lay.mticks.len() && self.lay.measures.get(b).is_some_and(|m| m.w > 0.5));
        if !there { return Ok(false) }
        self.undo.begin(self.h);
        let r = self.scale(bar, bar, Some(by));
        let flags = ITEMS | self.undo.touched();
        self.undo.end(self.h, self.live, "Score Editor: bar width", flags);
        r.map(|_| true)
    }

    /// a note let go after it was dragged sideways: the room before its column (tick) that many spaces
    /// more than the score gives (0: as it spaces them)
    fn note_space(&mut self, op: &Value) -> Result<bool, String> {
        let tick = need(op, "tick")?;
        let spaces = op.get("spaces").and_then(Value::as_f64).filter(|s| s.is_finite()).ok_or("act: no spaces")?;
        if !self.shown { return Ok(false) }
        let w = project::set_note_space(self.h, tick, (spaces.abs() >= 0.005).then_some(spaces));
        if w.iter().all(|(k, v)| self.h.project_get_bytes(SECTION, k).unwrap_or_default() == *v) { return Ok(false) }
        self.undo.begin(self.h);
        self.write(&w);
        let flags = ITEMS | self.undo.touched();
        self.undo.end(self.h, self.live, "Score Editor: note spacing", flags);
        Ok(true)
    }

    /// markings (their places in the layout, 1-based) hidden (still in force, drawn greyed out), or shown
    /// again when they all are hidden: one step
    fn toggle_hidden(&mut self, is: &[usize]) -> bool {
        if !self.shown { return false }
        let list: Vec<_> = is.iter().filter_map(|i| self.lay.marks.get(i.checked_sub(1)?)).filter(|m| m.kind != "repeat").collect();
        let Some(first) = list.first() else { return false };
        let keys: Vec<Vec<u8>> = list.iter().map(|m| query::mark_key(m, &|s| self.ids.get(s).cloned()).into_bytes()).collect();
        let mut set: BTreeSet<Vec<u8>> = project::hidden_marks(self.h).into_iter().collect();
        let hide = keys.iter().any(|k| !set.contains(k));
        for k in keys { if hide { set.insert(k); } else { set.remove(&k); } }
        let what = if list.len() == 1 { first.label.as_deref().unwrap_or(first.kind).to_string() } else { format!("{} markings", list.len()) };
        self.write(&project::set_hidden_marks(set.into_iter().collect()));
        self.step(&format!("{} {what}", if hide { "hide" } else { "show" }), PROJECT);
        true
    }

    /// whether a marking starts in the passage's bars as drawn: its own tick can be a little before its
    /// bar (a note played early, a dynamic's CC a tick before its note)
    fn drawn_in(&self, m: &MarkRec, r: &Range) -> bool {
        let x = match (&m.curve, m.kind) {
            (Some(c), _) if !c.base.is_empty() => c.base[0],     // (a slur: at its first note)
            (_, "pin" | "pedal" | "text" | "legato" | "tempo") => m.x1,
            _ => (m.x1 + m.x2) / 2.0,
        };
        bar_at(self.lay, x).is_some_and(|b| b >= r.m1 && b <= r.m2)
    }
    /// every marking of a kind (filter: one of ribbon.rs's FILTERS) in the passage, else in the
    /// score: the kind's name, where, the layout's places (0-based)
    pub(crate) fn of_kind(&self, op: &Value) -> Result<(String, &'static str, Vec<usize>), String> {
        let key = text(op, "filter").unwrap_or("");
        let label = FILTERS.iter().find(|f| f.0 == key).ok_or_else(|| format!("act: no filter {key:?}"))?.1.to_lowercase();
        let range = self.passage();
        let place = if range.is_some() { "the selected bars" } else { "the score" };
        let mut f = json!({ "kinds": filter_kinds(key) });
        if let Some(r) = &range { f["s1"] = json!(r.s1); f["s2"] = json!(r.s2) }
        let mut list = query::marks(self.lay, &f);
        if let Some(r) = &range { list.retain(|&i| self.drawn_in(&self.lay.marks[i], r)) }
        Ok((label, place, list))
    }
    /// an action by its name, one that edits no notes: whether the score is to be read again
    pub(crate) fn run(&mut self, op: &Value) -> Result<bool, String> {
        let act = text(op, "act").unwrap_or("");
        // (Focus on staves lays its lines out without the page's formatting: none of it changed then)
        if self.ed.focus.is_some() && FORMATS.contains(&act) {
            if act != "repair" { self.say(FOCUSED) }
            return Ok(false)
        }
        Ok(match act {
            "even" => self.even()?,
            "fit" => self.fit()?,
            "repair" => self.repair(),
            "delete_break" => self.delete_break(),
            "break" => self.toggle_break(op)?,
            "make_system" => self.make(op, false),
            "make_page" => self.make(op, true),
            "clear" => self.clear(op)?,
            "hide_staves" => self.hide_staves(op),
            "show_staff" => self.show_staff(op)?,
            "show_all_staves" => self.show_all(),
            "bar_width" => self.bar_width(op)?,
            "barline" => self.barline(op)?,
            "note_space" => self.note_space(op)?,
            "hide_mark" => {
                let i = int(op, "i").map(|i| i as usize).or(self.ed.mark.as_ref().map(|m| m.i));
                self.toggle_hidden(&i.into_iter().collect::<Vec<_>>())
            }
            "hide_marks" => { let is: Vec<usize> = self.ed.others.marks.iter().map(|m| m.i).collect(); self.toggle_hidden(&is) }
            // (the score's settings: a layout step of their own, closed at the next)
            "bar_numbers" => {
                let mode = text(op, "mode").filter(|m| matches!(*m, "" | "system" | "none")).ok_or("act: no such bar numbers")?;
                self.write_one("bar_numbers", mode.as_bytes());
                true
            }
            "numbers_height" => {               // (back to where the score puts them)
                self.write_one("bar_numbers_dy", b"");
                self.step("bar numbers' height", TRACKS);
                true
            }
            "transposed" => {
                let on = self.h.project_get_bytes(SECTION, "written").as_deref() == Some(b"1");
                self.write_one("written", if on { b"" } else { b"1" });
                true
            }
            other => return Err(format!("act: no action {other:?}")),
        })
    }
}

/// an action (ScoreCore_EditorAct; act and its facts, bars 0-based, staves, lines and markings
/// 1-based): even, fit, repair, delete_break, break (bar, kind), make_system, make_page, clear
/// (m1, m2: none, the passage's), hide_staves (m1, m2, staff), show_staff (line, first, last),
/// show_all_staves, bar_width (by, m1, m2), barline (bar, by), hide_mark (i: none, the one
/// selected), hide_marks (a box's, or a filter's), bar_numbers (mode),
/// numbers_height, transposed; copy, cut, paste and repeat; push and pull (tracks, by their
/// places in the project: none, the selected notes; say: what changed is said), insert_bar, split_hands
/// (track, shift), split_articulations (track), humanize (tracks: none, the selected notes), profile_changed (tracks) and old_voices; lyric_start, lyric_key (c, ctrl: a key while
/// lyrics are typed) and lyric_remove (the selected notes'); delete_notes, delete_mark
/// (the one selected), delete_marks (a box's); on the selected notes transpose (by: semitones),
/// steps (by: staff positions), interval (n, dir), drum_sound (pitch), accidental (alter) and respell (staff, tick: whose
/// key; none, the first note's), voice (v), cross (dir: none, to the other staff or back), look (kind:
/// stem, beam; value: none, automatic); a drum set's drum_map (staff, map: as kept) and drum_voices (staff, two), ghost (the selected drums in brackets, or not); flip_articulations (mark: the articulation's selected), value
/// (the one being entered; dur: this one; dots: dot, single-dot, double-dot), tie (or untied), tuplet
/// (n), artic (name, states: [[cc, value]...]), state (name, cc, value), custom (text, effect: a
/// marking of the project's dictionary), text_mark (text, class), dynamic (name) and hairpin (dir,
/// text: written as text), which go to the dynamics row's place or a tied note's piece too, slur and
/// pedal (or taken off), ornament (kind: none, taken away), trill_line, grace; hairpin_text (i, on:
/// the hairpin at place i as text, or as a wedge); clef (staff, tick, clef: none, the change there
/// taken away), move_clef (dir: the clef change selected, to the next note), move_rest (dir: the rest selected, a line or a space up or down), ottava (dir: 1 8va, -1 8vb, 2 15ma, -2 15mb,
/// 0 none, over the notes or bars selected), key (m, fifths: none, no change there), time_signature
/// (m, num, den), unmeasured (m1, m2: none, the passage's), repeat_sign (what: start, end, end3, ending1, segno, coda, tocoda, fine, dc, ds al coda..., m1, m2) and tempo (m), typed where they aren't given (typed: a string a field); on
/// the bars or the notes selected, or a bar (m), ramp (dir: -1 a rit., 1 an accel.; its tempo typed),
/// a_tempo, fermata (factor), rubato (its text), rubato_take (from the item selected in the host) and
/// rubato_record; rubato_finish (apply: its tempo written, else cancelled), rubato_restart (while
/// playing) and rubato_again, rubato_smooth (by: -1 closer to the
/// playing, 1 smoother), rubato_timing (the notes' fine timing and velocities too) (once it's written); input (note input starts), letter (letter; start: note
/// input starts first), rest, flip_stems (the selected notes' stems to their other side), input_note (staff, x, y: where a click is, layout units) and caret (dir: a
/// step of the grid); with hear, transpose, steps and interval: the notes heard; select_staves (s1, s2:
/// none, every one), select_page, select_system and select_instrument (every bar of the passage's pages, lines,
/// instruments), filter (filter: every marking of that kind selected), move_passage (dir, extend), move_selection (dir), keep_chord_note (k), deselect,
/// check_passage (after the score is built again), a press's click_break (brk), click_note (i, how, piece, anchor), click_barline (m, staff), click_row
/// and click_mark (i) and click_band (staff, x, y), cursor_to_selection, go_to_bar, focus and unfocus, show_part (tracks: an instrument's places; none: the score),
/// note_menu (i: a notehead), note_radial (i, x, y, ui, bounds, ctrl, shift: the radial one opened there),
/// staff_menu (staff), bar_menu (m, x, staff), barline_menu (m, staff) and bar_hotkey (kind: time, key,
/// clef, tempo), and menu_item (the item picked of the menu one of them offered, or the ribbon's button pressed);
/// switch and setting (name) and own (run: what the script does itself); mark_menu (i: the marking right-clicked), slur_menu
/// and flip_slur (the slur selected), flip_tie (the tie selected), dynamics_menu, typed_text (class, title, prompt, default: a text
/// for the selected notes), add_marking (apply: put on the notes selected too) and dictionary (the
/// project's custom markings), credits, page_setup, engraving, page_settings (seed: the project given those it
/// doesn't have), staff_data (writes: [track, key, value]...), transposition (tracks, name),
/// link_menu; setup_cell (which: midi, MIDI Setup's; row, from 1; col:
/// a cell of Instrument Setup's pressed), setup_name, setup_abbr and setup_clef (track: its GUID), and on
/// the instrument MIDI Setup is open for midi_profile, midi_new, midi_duplicate, midi_rename, midi_delete, profiles_import, profiles_export
/// (sure: confirmed; name, file), midi_type (id: a marking) and midi_rule (id, t: the rule's type); export,
/// export_to and exported (export.rs's); import_from (path: import_acts.rs's); onto_grid (track, item, notes): tools/repair_tick_offsets.lua's. The answer:
/// { edited } (the score to be read again), with busy (a note is heard, or a recording goes on: the
/// frames to step it), ask ({ act, facts, title, fields = { { label, text,
/// extra width }... } }: what has to be typed first, for the act to be done with), pick ({ act, facts,
/// menu: its items as gfx.showmenu takes them }: what has to be picked first, for the act to be done
/// with its number, picked), confirm ({ act, facts, text, yes }: a question to be answered yes first, for
/// the act to be done), problem (what's
/// wrong with what was typed), to (a tick to keep in view: a clef change's moved, the caret's, a paste's end), laid
/// (the core has laid the score out again: to be read at once, desk.rs's lay_out), reselected (other
/// notes are selected, the score as it was), mine (a key was the lyrics'), did (menu_item: the act done)
pub fn run(desk: &mut dyn Desk, op: &Value) -> Result<Value, String> {
    let act = text(op, "act").unwrap_or("");
    if act == "menu_item" { return crate::score_menus::picked(desk, op) }
    let mut d = Edits::new(desk);
    if act == "onto_grid" { d.onto_grid(op)?; return Ok(json!({ "edited": true })) }     // (a tool's: its error told there)
    let done = match act {
        "delete_notes" => d.delete_notes(),
        "delete_mark" => d.delete_selected_mark(),
        "delete_marks" => d.delete_marks(),
        "move_rest" => d.move_rest(need(op, "dir")?),
        _ => match d.note_act(act, op).or_else(|| d.value_act(act, op)).or_else(|| d.mark_act(act, op)).or_else(|| d.bar_act(act, op)).or_else(|| d.unmeasured_act(act, op)).or_else(|| d.part_act(act, op)).or_else(|| d.cue_act(act, op)).or_else(|| d.repeat_act(act, op))
            .or_else(|| d.tempo_mark_act(act, op)).or_else(|| d.input_act(act, op)).or_else(|| d.copy_act(act))
            .or_else(|| d.take_act(act, op)).or_else(|| d.lyric_act(act, op)).or_else(|| d.select_act(act, op))
            .or_else(|| d.menu_act(act, op)).or_else(|| d.score_menu_act(act, op)).or_else(|| d.setup_act(act, op))
            .or_else(|| d.tab_act(act, op)).or_else(|| d.shortcuts_act(act, op)).or_else(|| d.settings_act(act, op)).or_else(|| d.export_act(act, op)).or_else(|| d.import_act(act, op))
            .or_else(|| (act == "flip_stems").then(|| d.flip_stems())) {
            Some(r) => r,
            None => return Ok(json!({ "edited": d.desk.act().run(op)? })),
        },
    };
    // (an edit that fails outside guarded is said the same way)
    let mut edited = done.unwrap_or_else(|e| { d.failed(&e); true });
    // (a key's note moved, or an interval put on it: heard)
    if op.get("hear").is_some_and(|v| v == true) {
        if let Err(e) = d.hear_selected(act == "interval") { d.failed(&e); edited = true }
    }
    Ok(Value::Object(d.answered(edited)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{MarkRec, StaffInfo};
    use crate::pages::System;
    use score_host::{Cc, Clip, Track};
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// a project's stored values, the undo steps made, the edit cursor (a second a quarter note)
    #[derive(Default)]
    struct Fake { proj: RefCell<HashMap<String, Vec<u8>>>, track: RefCell<HashMap<String, Vec<u8>>>, steps: RefCell<Vec<String>>, cursor: f64 }
    impl Host for Fake {
        fn clip_get(&self, _: Clip, _: &str) -> Option<String> { None }
        fn clip_set(&self, _: Clip, _: &str, _: &str) -> bool { false }
        fn midi_hash(&self, _: Clip) -> Option<String> { None }
        fn ccs(&self, _: Clip) -> Vec<Cc> { Vec::new() }
        fn cc_insert(&self, _: Clip, _: &Cc) -> bool { false }
        fn cc_delete(&self, _: Clip, _: i32) -> bool { false }
        fn cc_set_shape(&self, _: Clip, _: i32, _: i32, _: f64) -> bool { false }
        fn cc_sort(&self, _: Clip) {}
        fn project_get_bytes(&self, _: &str, k: &str) -> Option<Vec<u8>> { self.proj.borrow().get(k).filter(|v| !v.is_empty()).cloned() }
        fn project_set_bytes(&self, _: &str, k: &str, v: &[u8]) -> bool { self.proj.borrow_mut().insert(k.into(), v.to_vec()); true }
        fn master_track(&self) -> Option<Track> { Some(Track(8 as *mut _)) }
        fn track_get_bytes(&self, _: Track, k: &str) -> Option<Vec<u8>> { self.track.borrow().get(k).filter(|v| !v.is_empty()).cloned() }
        fn track_set_bytes(&self, _: Track, k: &str, v: &[u8]) -> bool { self.track.borrow_mut().insert(k.into(), v.to_vec()); true }
        fn undo_end(&self, name: &str, flags: i32) { self.steps.borrow_mut().push(format!("{name} {flags}")) }
        fn undo_point(&self, name: &str, flags: i32) { self.steps.borrow_mut().push(format!("{name} {flags}")) }
        fn edit_cursor(&self) -> Option<f64> { Some(self.cursor) }
        fn time_qn(&self, t: f64) -> Option<f64> { Some(t) }
    }
    impl Fake {
        fn at(&self, k: &str) -> String { String::from_utf8(self.proj.borrow().get(k).cloned().unwrap_or_default()).unwrap() }
        fn steps(&self) -> Vec<String> { std::mem::take(&mut *self.steps.borrow_mut()) }
    }

    /// two staves, eight bars of 4/4 on two lines of a page; a dynamic and a slur
    fn score() -> (Layout, Pages, Vec<String>) {
        let staff = |t: &str| StaffInfo { track: Some(t.into()), name: t.into(), ..Default::default() };
        let mark = |kind: &'static str, label: Option<&str>, tick: f64| MarkRec { kind, label: label.map(String::from), staff: Some(1), tick: Some(tick), ..Default::default() };
        let lay = Layout { staves: vec![staff("Flute"), staff("Oboe")], mticks: (0..8).map(|m| (m * 3840, 3840)).collect(),
                           marks: vec![mark("dyn", Some("mf"), 0.0), mark("slur", None, 3840.0), mark("dyn", Some("p"), 7680.0)], ..Default::default() };
        let line = |m1, m2| System { m1, m2, page: 1, ..Default::default() };
        (lay, Pages { systems: vec![line(1, 4), line(5, 8)], count: 1, space: 5.0, ..Default::default() }, vec!["f:0".into(), "o:0".into()])
    }

    struct Rig { h: Fake, undo: Undo, live: Live, ed: Editor, lay: Layout, pg: Pages, ids: Vec<String> }
    impl Rig {
        fn new() -> Rig {
            let (h, (lay, pg, ids)) = (Fake::default(), score());
            let mut undo = Undo::default();
            undo.start(&h).unwrap();
            Rig { h, undo, live: Live::default(), ed: Editor::default(), lay, pg, ids }
        }
        fn act(&mut self, op: Value) -> Result<bool, String> {
            let mut a = Act { h: &self.h, undo: &mut self.undo, live: &mut self.live, ed: &mut self.ed, lay: &self.lay, staves: &[],
                              pages: Some(&self.pg), ids: &self.ids, shown: true };
            a.run(&op)
        }
        fn notice(&mut self) -> Option<String> { self.ed.toasts.pop().map(|n| n.text) }
    }

    #[test]
    fn breaks_put_and_taken_out() {
        let mut r = Rig::new();
        assert_eq!(r.act(json!({ "act": "break", "bar": 3, "kind": "line" })), Ok(true));
        assert_eq!((r.h.at("breaks"), r.h.steps()), ("3:line".into(), vec!["Score Editor: line break 9".to_string()]));   // (the mirror: the tracks too)
        r.act(json!({ "act": "break", "bar": 3, "kind": "page" })).unwrap();
        assert_eq!(r.h.at("breaks"), "3:page", "the other kind: replaced");
        r.act(json!({ "act": "break", "bar": 3, "kind": "page" })).unwrap();
        assert_eq!(r.h.at("breaks"), "");
        r.act(json!({ "act": "break", "bar": 5, "kind": "line" })).unwrap();
        r.h.steps();
        r.ed.select_break(Some(5.0));
        assert_eq!(r.act(json!({ "act": "delete_break" })), Ok(true));
        assert_eq!((r.h.at("breaks"), r.h.steps(), r.ed.others.brk), ("".into(), vec!["Score Editor: remove line break 9".to_string()], None));
        assert_eq!(r.act(json!({ "act": "delete_break" })), Ok(false), "none selected");
        assert!(r.act(json!({ "act": "break", "bar": 5, "kind": "hold" })).is_err() && r.act(json!({ "act": "nothing" })).is_err());
        // (Focus on staves on: the page laid out without its formatting, none of it changed)
        r.ed.set_focus(Some(["g".to_string()].into()));
        assert_eq!(r.act(json!({ "act": "break", "bar": 3, "kind": "line" })), Ok(false));
        assert_eq!((r.h.at("breaks"), r.h.steps(), r.notice().as_deref()), ("".into(), vec![], Some(FOCUSED)));
    }

    #[test]
    fn a_line_of_the_bars_own_then_cleared() {
        let mut r = Rig::new();
        assert_eq!(r.act(json!({ "act": "make_system" })), Ok(false), "no bars");
        assert_eq!(r.act(json!({ "act": "clear" })), Ok(false));
        assert_eq!(r.notice().unwrap(), "Clear formatting: select bars first.");
        r.ed.set_passage(&r.lay, (1, 2), (1, 4)).unwrap();
        r.act(json!({ "act": "make_system" })).unwrap();
        assert_eq!((r.h.at("breaks"), r.h.steps()), ("1:line 2:keep 3:keep 4:line".into(), vec!["Score Editor: make into system 9".to_string()]));
        assert!(!r.ed.reselect);
        r.ed.select_break(Some(4.0));
        assert_eq!(r.act(json!({ "act": "clear" })), Ok(true));
        assert_eq!((r.h.at("breaks"), r.h.steps()), ("1:line".into(), vec!["Score Editor: clear formatting 9".to_string()]));
        assert!(r.ed.reselect && r.ed.others.brk.is_none(), "the passage's notes selected again; the break's mark let go");
        assert_eq!(r.act(json!({ "act": "clear", "m1": 4, "m2": 4 })), Ok(false));
        assert_eq!(r.notice().unwrap(), "Clear formatting: nothing set by hand on bar 5.");
    }

    #[test]
    fn staves_hidden_where_the_menu_or_the_passage_says() {
        let mut r = Rig::new();
        assert_eq!(r.act(json!({ "act": "hide_staves" })), Ok(false));
        assert_eq!(r.notice().unwrap(), "Hide empty staves: select bars first.");
        r.act(json!({ "act": "hide_staves", "m1": 6, "m2": 6, "staff": 2 })).unwrap();
        assert_eq!(r.h.at("hide_staves"), "6:o:0");
        r.ed.set_passage(&r.lay, (1, 0), (2, 1)).unwrap();
        r.act(json!({ "act": "hide_staves", "m1": 1, "m2": 1, "staff": 2 })).unwrap();
        assert_eq!(r.h.at("hide_staves"), "0:f:0 0:o:0 1:f:0 1:o:0 6:o:0", "a bar of the passage: all of it");
        r.pg.systems[1].hidden = Some(vec![false, true]);
        r.h.steps();
        assert!(r.act(json!({ "act": "show_staff", "line": 2, "first": 1, "last": 1 })).is_err(), "not one it hides");
        r.act(json!({ "act": "show_staff", "line": 2, "first": 2, "last": 2 })).unwrap();
        assert_eq!((r.h.at("hide_staves"), r.h.steps()), ("0:f:0 0:o:0 1:f:0 1:o:0".into(), vec!["Score Editor: show Oboe 9".to_string()]));
        assert_eq!(r.act(json!({ "act": "show_all_staves" })), Ok(true));
        assert_eq!((r.h.at("hide_staves"), r.act(json!({ "act": "show_all_staves" }))), ("".into(), Ok(false)));
    }

    #[test]
    fn markings_hidden_one_by_one_or_together() {
        let mut r = Rig::new();
        r.ed.select_mark(&r.lay, Some(2)).unwrap();
        r.act(json!({ "act": "hide_mark" })).unwrap();
        assert_eq!((r.h.at("hidden_marks"), r.h.steps()), ("slur||3840|f:0".into(), vec!["Score Editor: hide slur 9".to_string()]));
        r.act(json!({ "act": "hide_mark", "i": 1 })).unwrap();
        r.act(json!({ "act": "hide_mark", "i": 2 })).unwrap();
        assert_eq!((r.h.at("hidden_marks"), r.h.steps()), ("dyn|mf|0|f:0".into(), vec!["Score Editor: hide mf 9".to_string(), "Score Editor: show slur 9".to_string()]));
        r.ed.select_marks(&r.lay, &[1, 2]).unwrap();
        r.act(json!({ "act": "hide_marks" })).unwrap();
        assert_eq!((r.h.at("hidden_marks"), r.h.steps()), ("dyn|mf|0|f:0\nslur||3840|f:0".into(), vec!["Score Editor: hide 2 markings 9".to_string()]), "one hidden already: both hidden");
        r.act(json!({ "act": "hide_marks" })).unwrap();
        assert_eq!((r.h.at("hidden_marks"), r.h.steps()), ("".into(), vec!["Score Editor: show 2 markings 9".to_string()]));
    }

    #[test]
    fn a_bars_width_and_the_scores_settings() {
        let mut r = Rig::new();
        r.h.cursor = 9.0;                                   // (the third bar)
        r.act(json!({ "act": "bar_width", "by": 1.5 })).unwrap();
        assert_eq!((r.h.at("bar_widths"), r.h.steps().len()), ("8:1.5".into(), 0));   // (a layout step, closed at the next)
        r.ed.set_passage(&r.lay, (1, 0), (1, 1)).unwrap();
        r.act(json!({ "act": "bar_width", "by": 2.0 })).unwrap();
        r.act(json!({ "act": "bar_width", "m1": 2, "m2": 2 })).unwrap();
        assert_eq!(r.h.at("bar_widths"), "0:2;4:2");
        r.h.cursor = 99.0;
        r.ed.clear_passage();
        assert_eq!(r.act(json!({ "act": "bar_width", "by": 2.0 })), Ok(false), "past the last bar");
        r.act(json!({ "act": "numbers_height" })).unwrap();
        assert_eq!(r.h.steps(), ["Score Editor: bar numbers' height 1"]);
        r.act(json!({ "act": "bar_numbers", "mode": "system" })).unwrap();
        r.act(json!({ "act": "transposed" })).unwrap();
        assert_eq!((r.h.at("bar_numbers"), r.h.at("written")), ("system".into(), "1".into()));
        r.act(json!({ "act": "transposed" })).unwrap();
        assert_eq!(r.h.at("written"), "");
        assert!(r.act(json!({ "act": "bar_numbers", "mode": "x" })).is_err());
    }
}
