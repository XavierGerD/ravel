//! What is done to whole takes and tracks
//! (was Score Editor.lua's guarded and edit.lua's E.push_to_midi, E.pull_from_midi,
//! E.insert_bar, E.split_hands, E.rerender and E.voices_to_channels): Push to MIDI and Pull from MIDI,
//! Humanize, the score quantized (its MIDI as it is), an empty bar put in, a keyboard written on one track split into its hands' tracks, an instrument's
//! MIDI rendered again once its MIDI profile has changed, an earlier project's second voice put on its
//! channel. Each is one undo step.

use score_host::{Clip, Track};
use serde_json::{json, Value};

use crate::actions::need;
use crate::bar_acts::typed;
use crate::desk::Edits;
use crate::edits::humanize::{humanize, How, FIELDS};
use crate::edits::quantize::{quantize, Done, REACHES};
use crate::edits::{self, cc, dynamics, push, retime, split, tracks, Out};
use crate::editor::SECTION;
use crate::theory::TPQ;

/// where a take's markings are settled with its MIDI (ppq, from and to). None: it has no note of those
/// asked for
type Spans = Option<Vec<(f64, f64)>>;

fn flag(op: &Value, k: &str) -> bool { op.get(k).is_some_and(|v| v == true) }

impl Edits<'_> {
    /// the tracks an act is given (tracks: their places in the project; none: not given)
    fn given(&mut self, op: &Value) -> Result<Option<Vec<Track>>, String> {
        let Some(v) = op.get("tracks") else { return Ok(None) };
        let h = self.desk.act().h;
        // (an empty list is an empty object from the Lua)
        v.as_array().into_iter().flatten().map(|i| i.as_i64().and_then(|i| h.track_at(i as i32)).ok_or("act: no such track".to_string()))
            .collect::<Result<_, _>>().map(Some)
    }
    /// how many notes are selected
    fn count_selected(&mut self) -> usize {
        let takes = self.takes();
        self.selected(&takes).len()
    }

    /// each take's notes whose markings go with them: the whole take's, or (only) the spans of its
    /// selected notes, from a tick and a half before each, where its switches sit, to half a tick before
    /// its end, where a slur's or a hairpin's end sits
    fn spans(&mut self, takes: &[Clip], only: bool) -> Result<Vec<Spans>, String> {
        let mut out = Vec::new();
        self.edit(takes, &[], |_, env, _| {
            out = takes.iter().map(|&t| {
                let notes = &env.stage(t).notes;
                if !only { return Some(vec![(f64::MIN, f64::MAX)]) }
                notes.iter().any(|n| n.sel).then(|| notes.iter().filter(|n| n.sel && !n.muted).map(|n| (n.s - 1.5, n.e.max(n.s + 2.0) - 0.5)).collect())
            }).collect();
            Ok(Out::default())
        })?;
        Ok(out)
    }

    /// Push to MIDI: the performance of the takes' MIDI back to what the score expects: each written
    /// note at its start, length (a staccato note its share), velocity, unmuted, the markings as the
    /// instrument's profile renders them (an event adjusted by hand put back as written; the MIDI's own
    /// events left alone). Which notes there are, and their pitches, are the MIDI's as they are.
    /// Pull from MIDI: the score takes the performance the MIDI has (the exact start within a 32nd,
    /// length, velocity) and the markings changed in it (a value changed by hand, one taken out, one
    /// drawn that the profile writes). On the tracks given, else on the selected notes; say: what
    /// changed is said (the toolbar's buttons)
    fn settle(&mut self, op: &Value, to_midi: bool) -> Result<bool, String> {
        let tracks = self.given(op)?;
        let (only, say) = (tracks.is_none(), flag(op, "say"));
        if only && !self.desk.act().shown { return Ok(false) }
        let what = if to_midi { "Push to MIDI" } else { "Pull from MIDI" };
        let count = self.count_selected();
        if only && count == 0 {
            if say { self.desk.act().say(&format!("{what}: select notes or bars first.")) }
            return Ok(false)
        }
        let (mut notes, mut marks) = (0, 0);
        self.guarded(|d| {
            let takes = match &tracks { Some(t) => d.takes_of(t), None => d.takes() };
            d.restoring = to_midi;
            let r = d.undo(if to_midi { "push to MIDI" } else { "pull from MIDI" }, |d| {
                // (the markings of every take first)
                let spans = d.spans(&takes, only)?;
                for (&t, s) in takes.iter().zip(&spans) {
                    if let Some(s) = s.as_ref().filter(|s| !s.is_empty()) { marks += d.desk.settle(t, s, to_midi) }
                }
                let own: Vec<Clip> = takes.iter().zip(&spans).filter(|e| to_midi || e.1.is_some()).map(|e| *e.0).collect();
                if own.is_empty() { return Ok(()) }
                notes = d.edit(&own, &[], |h, env, _| if to_midi { push::push(h, env, &own, only) } else { push::pull(h, env, &own, only) })?.cut;
                Ok(())
            });
            d.restoring = false;
            r
        })?;
        if say {
            let and = if marks > 0 { format!(", {marks} marking(s)") } else { String::new() };
            self.desk.act().say(&match (to_midi, notes, marks) {
                (true, 0, 0) => "Push to MIDI: the selected notes already play as written.".to_string(),
                (true, ..) => format!("Push to MIDI: {notes} note(s){and} played as written again."),
                _ => format!("Pull from MIDI: {count} selected note(s) have the MIDI's lengths, timing and velocities now{}",
                             if marks > 0 { format!("{and} the MIDI's.") } else { ".".to_string() }),
            });
        }
        Ok(true)
    }

    /// Humanize (edits/humanize.rs): how uneven asked (as last time: the user's setting), then the selected
    /// notes, or the tracks given, played so. The score stays as written
    fn humanize(&mut self, op: &Value) -> Result<bool, String> {
        let tracks = self.given(op)?;
        if !self.desk.act().shown { return Ok(false) }
        if tracks.is_none() && self.count_selected() == 0 {
            self.desk.act().say("Humanize: select notes or bars first.");
            return Ok(false)
        }
        let h = self.desk.act().h;
        let Some(t) = typed(op) else {
            let saved = h.setting_get(SECTION, "humanize").unwrap_or_default();
            let saved: Vec<&str> = saved.split(' ').collect();
            let ok = How::of(&saved).is_some();
            let fields: Vec<Value> = FIELDS.iter().enumerate().map(|(k, (label, _, default))| {
                let v = if ok { saved[k].to_string() } else { default.to_string() };
                if k == 0 { json!([label, v, 60]) } else { json!([label, v]) }
            }).collect();
            let facts = op.get("tracks").map_or(json!({}), |t| json!({ "tracks": t }));
            return self.ask(json!({ "act": "humanize", "facts": facts, "title": "Humanize the playing (the score stays as written)", "fields": fields }))
        };
        let Some(how) = How::of(&t) else { return self.problem("Enter numbers from 0 to 40.") };
        h.setting_set(SECTION, "humanize", &t.iter().map(|v| v.trim()).collect::<Vec<_>>().join(" "));
        let seed = h.now().unwrap_or(0.0).to_bits();
        let mut count = 0;
        self.guarded(|d| {
            let takes = match &tracks { Some(t) => d.takes_of(t), None => d.takes() };
            // (the written layer leads, as when it's pushed: what's written here is performance)
            d.restoring = true;
            let r = d.undo("humanize", |d| d.edit(&takes, &[], |h, env, _| humanize(h, env, &takes, tracks.is_none(), &how, seed)));
            d.restoring = false;
            count = r?.cut;
            Ok(())
        })?;
        self.desk.act().say(&format!("Humanize: {count} note(s) played unevenly. Push to MIDI plays them as written again."));
        Ok(true)
    }

    /// Quantize score (edits/quantize.rs): the selected notes, else every note of the tracks given, else of
    /// the score (asked first: whole); how far from the grid a note may be and be caught asked (as last
    /// time: the user's setting; a 16th at first); those notes written on the grid, the MIDI as it is.
    /// What was done said
    fn quantize(&mut self, op: &Value) -> Result<bool, String> {
        let tracks = self.given(op)?;
        if !self.desk.act().shown { return Ok(false) }
        let whole = tracks.is_none() && self.count_selected() == 0;
        if whole && op.get("whole") != Some(&json!(true)) {
            self.answer.insert("confirm".into(), json!({ "act": "quantize", "facts": { "whole": true }, "yes": "OK", "title": "Quantize",
                                                       "text": "No notes are selected: the whole score will be quantized." }));
            return Ok(false)
        }
        let h = self.desk.act().h;
        let Some(t) = typed(op) else {
            let saved = h.setting_get(SECTION, "quantize").and_then(|v| v.trim().parse::<usize>().ok()).filter(|&k| k < REACHES.len());
            let stops: Vec<&str> = REACHES.iter().map(|r| r.0).collect();
            let field = json!(["Tolerance", saved.unwrap_or(REACHES.len() - 1).to_string(), 0, stops]);
            let facts = match op.get("tracks") { Some(t) => json!({ "tracks": t }), None => json!({ "whole": whole }) };
            return self.ask(json!({ "act": "quantize", "facts": facts, "title": "Quantize", "fields": [field] }))
        };
        let Some(k) = t.first().and_then(|v| v.trim().parse::<usize>().ok()).filter(|&k| k < REACHES.len()) else { return self.problem("Pick a tolerance.") };
        h.setting_set(SECTION, "quantize", &k.to_string());
        let reach = REACHES[k].1;
        let only = tracks.is_none() && self.count_selected() > 0;
        // (a take the score hasn't written a layer for yet gets one first: what it now plays)
        let shown = match &tracks { Some(t) => t.clone(), None => self.desk.tracks() };
        self.desk.sync_layers(&shown, None);
        let mut done = edits::quantize::Done::default();
        self.guarded(|d| {
            let takes = match &tracks { Some(t) => d.takes_of(t), None => d.takes() };
            // (the written layer leads, as when it's pushed)
            d.restoring = true;
            let r = d.undo("quantize score", |d| d.edit(&takes, &[], |h, env, _| { done = quantize(h, env, &takes, only, reach)?; Ok(Out::default()) }));
            d.restoring = false;
            r.map(|_| ())
        })?;
        self.desk.act().say(&said(&done, REACHES[k].0));
        Ok(true)
    }

    /// an empty bar put in after the last bar selected, else after the edit cursor's (edits/tracks.rs);
    /// bars selected: it is the selection
    fn insert_bar(&mut self) -> Result<bool, String> {
        let a = self.desk.act();
        if !a.shown { return Ok(false) }
        let Some(m) = a.bars_or_cursor(&Value::Null).map(|b| b.1) else { return Ok(false) };
        let Some(&(start, len)) = usize::try_from(m).ok().and_then(|m| a.lay.mticks.get(m)) else { return Ok(false) };
        let (end, len) = ((start + len) as f64 / TPQ as f64, len as f64 / TPQ as f64);
        self.guarded(|d| d.undo("insert bar", |d| {
            // (the takes of the items made a bar longer given: what their ends hid goes)
            let ending: Vec<Clip> = tracks::ending_at(d.desk.act().h, end)?.into_iter().filter_map(|it| it.take.map(|(c, _)| c)).collect();
            d.edit(&ending, &[], |h, env, _| tracks::insert_bar(h, env, end, len))?;
            d.bar_added(m + 1, end, len);
            Ok(())
        }))?;
        self.desk.act().ed.passage_bars(m + 1, m + 1);
        Ok(true)
    }

    /// a keyboard's track (track: its place in the project; shift: its transposition as written) split
    /// into its hands' (edits/tracks.rs); a folder isn't. Tracks and a send are made: its undo step
    /// keeps the whole project
    fn split_hands(&mut self, op: &Value) -> Result<bool, String> {
        let track = self.desk.act().h.track_at(need(op, "track")? as i32).ok_or("act: no such track")?;
        let shift = op.get("shift").and_then(Value::as_f64).unwrap_or(0.0);
        self.guarded(|d| {
            if d.desk.act().h.track_value(track, "I_FOLDERDEPTH").is_some_and(|v| v >= 1.0) { return Ok(()) }
            let lanes = d.desk.lanes_on();
            d.keep_all = true;
            let r = d.undo("split into R.H. and L.H.", |d| d.edit(&[], &[track], |h, env, _| tracks::split_hands(h, env, track, shift, lanes)));
            d.keep_all = false;
            r.map(|_| ())
        })?;
        Ok(true)
    }

    /// an instrument's track (track: its place in the project) split into one for each articulation its
    /// notes have (edits/split.rs), said
    fn split_articulations(&mut self, op: &Value) -> Result<bool, String> {
        let track = self.desk.act().h.track_at(need(op, "track")? as i32).ok_or("act: no such track")?;
        let mut made = 0;
        self.guarded(|d| {
            let lanes = d.desk.lanes_on();
            d.keep_all = true;
            let r = d.undo("split by articulation", |d| d.edit(&[], &[track], |h, env, _| split::split(h, env, track, lanes)));
            d.keep_all = false;
            made = r?.cut;
            Ok(())
        })?;
        self.desk.act().say(&if made == 0 { "Split by articulation: its notes are all played the same way.".to_string() } else {
            format!("Split by articulation: {made} track(s) made below it. They play through its instrument until they have their own.")
        });
        Ok(made > 0)
    }

    /// a MIDI profile changed (another picked for these tracks, or
    /// a rule of theirs set): their takes' markings rendered again through it now, as the Link mode
    /// says, not at their next edit, the staccato notes' lengths (a Shorten rule set, or another in
    /// its place), and where the profile plays the dynamics by the notes' velocities, each note's (the
    /// dynamic in force where it starts)
    pub(crate) fn render_tracks(&mut self, tracks: &[Track]) -> Result<bool, String> {
        if !self.desk.lanes_on() { return Ok(false) }
        self.undo("MIDI profile", |d| {
            let takes = d.takes_of(tracks);
            for &t in &takes { d.desk.render_again(t) }
            let vel: Vec<Clip> = takes.iter().copied().filter(|&t| d.desk.follows_velocity(t)).collect();
            d.edit(&takes, &[], |h, env, _| {
                cc::apply_lengths(h, env, &takes)?;
                for &t in &vel { dynamics::follow_all(h, env, t) }
                retime::retime_tremolos(h, env, &takes, true)
            }).map(|_| ())
        })?;
        Ok(true)
    }

    /// the voice-2 notes of an earlier project (a list its takes keep) onto MIDI channel 2, once
    fn old_voices(&mut self) -> Result<bool, String> {
        let h = self.desk.act().h;
        let tracks: Vec<Track> = crate::tracks::tracks(h)?.into_iter().filter_map(|i| h.track_at(i)).collect();
        let mut takes = self.takes_of(&tracks);
        let h = self.desk.act().h;
        takes.retain(|&t| edits::keeps_voices(h, t));
        if takes.is_empty() { return Ok(false) }
        self.undo("voice 2 on MIDI channel 2", |d| d.edit(&takes, &[], |h, env, _| edits::voices_to_channels(h, env, &takes)))?;
        Ok(true)
    }

    /// an act of this file's by its name (None: not one of them): whether the score is to be read
    /// again
    pub(crate) fn take_act(&mut self, act: &str, op: &Value) -> Option<Result<bool, String>> {
        Some(match act {
            "push" | "pull" => self.settle(op, act == "push"),
            "humanize" => self.humanize(op),
            "quantize" => self.quantize(op),
            "insert_bar" => self.insert_bar(),
            "split_hands" => self.split_hands(op),
            "split_articulations" => self.split_articulations(op),
            "profile_changed" => self.given(op).and_then(|t| self.render_tracks(&t.unwrap_or_default())),
            "old_voices" => self.old_voices(),
            _ => return None,
        })
    }
}

/// what Quantize score did, said (reach: how far off the grid it caught notes, as the dialog names it)
fn said(done: &Done, reach: &str) -> String {
    let far = match done.far {
        0 => String::new(),
        n if reach == REACHES[0].0 => format!(" {n} off the grid stay as they're played."),
        n => format!(" {n} further off the grid than {} stay as they're played.", reach.to_lowercase()),
    };
    let kept = match done.kept { 0 => String::new(), n => format!(" {n} stay where they're written, so that their markings stay on them.") };
    match done.moved {
        0 if done.far + done.kept == 0 => "Quantize score: the notes are on the grid already.".into(),
        0 => format!("Quantize score: no note written anew.{far}{kept}"),
        n => format!("Quantize score: {n} note(s) written on the grid. The MIDI plays as before.{far}{kept}"),
    }
}
