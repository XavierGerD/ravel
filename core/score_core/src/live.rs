//! The live MIDI (docs/HOSTS.md, phase 6 step 22): a note heard as it's written or clicked
//! (Score Editor.lua's `AU`) and recorded rubato, from a take recorded in REAPER or
//! played live on a MIDI keyboard, on `Host`. The Lua says what to hear (the notes' pitches, where and how
//! long, the states in force there: edit.lua's) and which notes the bars have; the matching and
//! the tempo are rubato.rs's; the tempo found is written by tempo_acts.rs, which starts and ends the
//! recordings too.
//!
//! A note is heard (as in Sibelius) on its track's instrument for its value, at the tempo where it
//! is, with the articulations, technique, mute and dynamic in force there. REAPER stays stopped:
//! the note goes through REAPER's virtual MIDI keyboard to the track, armed and monitoring all MIDI
//! input for that long (an armed track's MIDI reaches its instrument at once: some play a second late otherwise),
//! then as it was. A new one stops the one sounding; playback starting stops it.
//!
//! Record rubato: the selected bars played on a MIDI keyboard in free time, REAPER stopped. Every
//! note-on coming in is timed (REAPER's MIDI input history, to the sample: nothing is recorded);
//! the first one starts it. A cursor follows the playing through the bars; Enter, or a moment
//! after their last note, gives them the tempo of the playing (one marker a beat); Esc leaves them
//! as they were. Meanwhile the first selected staff's track is armed and monitored, so the playing
//! sounds with its instrument; afterwards it is unarmed, its monitoring and input as they were.
//!
//! Step input: in note input, REAPER stopped, the notes played on a MIDI keyboard are read from the same
//! history, those struck together as one chord (`steps`); input_acts.rs enters them. The track heard then
//! listens to REAPER's virtual keyboard only: the real one's notes would sound twice.

use crate::model::Input;
use crate::rebuild_opts::tracks_by_guid;
use crate::rubato_view::Rec;
use crate::rubato::{self, Anchor, Expected, Played, Touch};
use score_host::{Host, Track};

const TPQ: f64 = crate::theory::TPQ as f64;
/// a track's input: all MIDI inputs, every channel
const ALL_MIDI: f64 = (4096 + (63 << 5)) as f64;
/// ...REAPER's virtual keyboard only, every channel (what `midi_out` sends)
const OWN_MIDI: f64 = (4096 + (62 << 5)) as f64;
/// seconds from a chord's first note within which its others are struck
const CHORD: f64 = 0.06;
/// seconds after a note sent to be heard within which it may show in the input history
const ECHO: f64 = 0.2;
/// how loud a note is sent to be heard
const HEARD_VEL: i32 = 90;
/// what arming a track to hear it changes (and puts back)
const KEYS: [&str; 3] = ["I_RECARM", "I_RECMON", "I_RECINPUT"];
/// seconds after the bars' last note before a live recording finishes by itself
const WAIT: f64 = 2.0;

/// How Rubato from a recorded take goes: shown, with what was wrong, when it can't be done
pub const TAKE_HELP: &str = "Rubato from a recorded take gives the selected bars the tempo of a recording of you playing them freely.

1. Record yourself playing these bars into a new MIDI item, in your own time: no click, any tempo. Any part will do (the melody, the bass, chords, several at once), and a few wrong, missed or extra notes are fine. To hear yourself, record on a copy of the instrument's track (Track > Duplicate tracks, then delete the copy's items).
2. Select the recorded item in REAPER, and only it.
3. In the score, select the bars again and choose Tempo > Rubato from a recorded take.

The bars then follow your playing (a tempo marker every beat), marked \"rubato (as played)\": click it and press Delete to go back. Afterwards, delete the recorded item (or the copied track) and disarm the track you recorded on: some instruments play an armed track's notes too early.";
/// How Record rubato goes
pub const LIVE_HELP: &str = "Record rubato gives the selected bars the tempo of your playing.

Select the bars, choose Tempo > Record rubato, and play them on your MIDI keyboard in your own time: the first note starts it, and REAPER stays stopped. Any part will do (the melody, the bass, chords, several at once), and a few wrong, missed or extra notes are fine. You hear the first selected instrument.

Done (or Enter) when you're done, or just stop: it finishes a moment after the bars' last note. Retry starts the bars over; Cancel (or Esc) leaves them as they were. They then follow your playing (a tempo marker every beat), marked \"rubato (as played)\": listen, then Keep it, or Retry to play them again. Later, click the marking and press Delete to go back.";

/// a track armed to hear a note: as it was, when it was armed, when its note is over
struct Heard { track: Track, was: [f64; 3], armed: f64, until: f64 }
/// a MIDI message due at a time (off: a note-off, sent at once when playback starts)
struct Due { at: f64, msg: [i32; 3], off: bool }

/// a live recording of the bars q1..q2 (QN)
struct Recording {
    q1: f64,
    q2: f64,
    expected: Vec<Expected>,
    played: Vec<Played>,
    /// ...and how loud each was
    vels: Vec<i64>,
    srate: f64,
    seq: i64,
    qpm0: f64,
    last_tick: f64,
    /// the track heard while playing, as it was
    track: Option<(Track, [f64; 3])>,
    /// where the playing got to (tick), when the last note came in (seconds)
    at: Option<f64>,
    last_t: Option<f64>,
}

/// the last playing the bars' tempo was found from: to find it again closer to it or smoother, and to play the
/// notes as it did
struct Fitted { q1: f64, q2: f64, anchors: Vec<Anchor>, played: Vec<(Played, i64)>, track: Option<Track> }

/// what's heard and what's being recorded, kept between frames
#[derive(Default)]
pub struct Live {
    heard: Vec<Heard>,
    due: Vec<Due>,
    rec: Option<Recording>,
    /// the last recording's track (Retry after it was applied: the bars played again on it)
    last_track: Option<Track>,
    fitted: Option<Fitted>,
    /// step input: the last event of the input history seen (none: not stepping), the notes played and
    /// not entered yet, the notes sent to be heard (pitch, when)
    step: Option<i64>,
    struck: Vec<Played>,
    /// ...whether any was, since note input started
    keyed: bool,
    sent: Vec<(i32, f64)>,
}
// (REAPER's pointers, used on its main thread only)
unsafe impl Send for Live {}

/// what a step leaves the editor to do: a message (`say`, with its title), a short notice, the
/// tempo to write (`apply`: the bars and their points), a live recording's result to show
#[derive(Default, Debug, PartialEq)]
pub struct Out {
    pub say: Option<String>,
    pub notice: Option<String>,
    pub apply: Option<(f64, f64, Vec<(f64, f64)>)>,
    pub result: Option<String>,
}

/// the note-ons that came in after event `seq` of the input history (oldest first: when, pitch,
/// velocity), and the newest event's number
fn note_ons(h: &dyn Host, seq: i64, srate: f64) -> (Vec<(Played, i64)>, i64) {
    let t_now = now(h);
    let (mut out, mut newest) = (Vec::new(), seq);
    for i in 0..1024 {
        let Some((s, msg, ts)) = h.midi_in(i) else { break };
        if s == 0 || s <= seq { break }
        newest = newest.max(s);
        let b = |k: usize| msg.get(k).copied().unwrap_or(0) as i64;
        if b(0) & 0xF0 == 0x90 && b(2) > 0 { out.push((Played { t: t_now + ts as f64 / srate, p: b(1) }, b(2))) }
    }
    out.reverse();
    (out, newest)
}
fn srate(h: &dyn Host) -> f64 { h.sample_rate().filter(|s| *s > 0.0).unwrap_or(48000.0) }
fn now(h: &dyn Host) -> f64 { h.now().unwrap_or(0.0) }
fn round(x: f64) -> f64 { (x + 0.5).floor() }
/// the tempo at QN qn, quarter notes a minute (edit.lua's E.qpm_at)
fn qpm_at(h: &dyn Host, qn: f64) -> f64 {
    match (h.qn_time(qn), h.qn_time(qn + 1.0 / 4096.0)) {
        (Some(t1), Some(t2)) if t2 > t1 => 60.0 / 4096.0 / (t2 - t1),
        _ => 120.0,
    }
}
fn read_was(h: &dyn Host, track: Track) -> [f64; 3] { KEYS.map(|k| h.track_value(track, k).unwrap_or(0.0)) }
fn put_back(h: &dyn Host, track: Track, was: &[f64; 3]) {
    if !h.track_valid(track) { return }
    for (k, v) in KEYS.iter().zip(was) { h.track_value_set(track, k, *v); }
}

/// the bars' tempo from `played` matched to `expected`, as the points to write ({ qn, qpm }) and
/// what to say of it; Err(placed, onsets) when too few fit: a playing of these bars has most of its
/// notes (onsets: a chord is one) where the bars have theirs, anything else would only give a
/// made-up tempo (Score Editor.lua's rubato_apply)
fn fit(h: &dyn Host, q1: f64, q2: f64, expected: &[Expected], played: &[Played], what: &str, tail: &str)
    -> Result<(Vec<(f64, f64)>, String, Vec<Anchor>), (usize, usize)> {
    let m = rubato::match_played(expected, played, TPQ, Some(qpm_at(h, q1)));
    let onsets = m.placed + m.extra;
    if m.placed < 2 || (m.placed as f64) < 0.3 * onsets as f64 { return Err((m.placed, onsets)) }
    let points = points_at(&m.anchors, q1, q2, rubato::LEVEL);
    let extra = if m.extra > 0 { format!(", {} played notes not", m.extra) } else { String::new() };
    Ok((points, format!("Rubato from {what}: {} of {} notes placed{extra}.{tail}", m.placed, m.total), m.anchors))
}
/// the points to write from what was matched, at a level of smoothing
fn points_at(anchors: &[Anchor], q1: f64, q2: f64, level: usize) -> Vec<(f64, f64)> {
    rubato::tempo_at(anchors, round(q1 * TPQ), round(q2 * TPQ), TPQ, level).iter().map(|p| (p.tick / TPQ, p.qpm)).collect()
}
fn none_or_only(placed: usize) -> String { if placed == 0 { "None".into() } else { format!("Only {placed}") } }

impl Live {
    // ---- a note heard ----

    /// the input a track heard listens to: every one, or once a MIDI keyboard steps, the virtual one's
    fn input(&self) -> f64 { if self.keyed { OWN_MIDI } else { ALL_MIDI } }
    /// the track armed to be heard (on: to `input`), or as it was
    fn arm(h: &dyn Host, t: &mut Heard, on: bool, input: f64) {
        if !h.track_valid(t.track) { return }
        if !on { put_back(h, t.track, &t.was); return }
        h.track_value_set(t.track, "I_RECINPUT", input);
        h.track_value_set(t.track, "I_RECMON", 1.0);
        h.track_value_set(t.track, "I_RECARM", 1.0);
        t.armed = now(h);
    }

    /// `pitches` heard on `track` from QN qn for dur_qn, with `states` ((CC, value)s) sent first
    /// (the legato CC off: a note on its own isn't slurred to the last). Not while recording rubato
    /// or while REAPER plays.
    pub fn play(&mut self, h: &dyn Host, track: Track, pitches: &[i32], qn: f64, dur_qn: f64, states: &[(i32, i32)]) {
        if pitches.is_empty() || self.rec.is_some() { return }
        if h.play_state().unwrap_or(0) & 5 != 0 { return }
        let (t_now, input) = (now(h), self.input());
        for d in self.due.drain(..) { if d.off { h.midi_out(d.msg[0], d.msg[1], d.msg[2]); } }
        let k = match self.heard.iter().position(|t| t.track == track) {
            Some(k) => {
                let t = &mut self.heard[k];
                let v = read_was(h, track);
                // (disarmed meanwhile: Ctrl+Z, its arm button; unarmed, nothing reaches it)
                if v[0] != 1.0 || v[1] != 1.0 || v[2] != input { Self::arm(h, t, true, input) }
                k
            }
            None => {
                let mut t = Heard { track, was: read_was(h, track), armed: 0.0, until: 0.0 };
                Self::arm(h, &mut t, true, input);
                self.heard.push(t);
                self.heard.len() - 1
            }
        };
        let t = &mut self.heard[k];
        let at = t_now.max(t.armed + 0.05);              // (armed before the note reaches it)
        for &(cc, v) in states {
            let v = if cc as i64 == crate::codes::CC_LEGATO { 0 } else { v };
            self.due.push(Due { at, msg: [0xB0, cc, v], off: false });
        }
        let secs = match (h.qn_time(qn), h.qn_time(qn + dur_qn)) { (Some(a), Some(b)) => (b - a).max(0.05), _ => 0.05 };
        for &p in pitches { self.due.push(Due { at, msg: [0x90, p, HEARD_VEL], off: false }); }
        for &p in pitches { self.due.push(Due { at: at + secs, msg: [0x80, p, 0], off: true }); }
        t.until = at + secs + 0.3;
    }

    /// each frame: what is due is sent; a track whose note is over is as it was again (at once
    /// when REAPER starts playing)
    fn tick(&mut self, h: &dyn Host) {
        if self.heard.is_empty() { return }
        let (t_now, playing) = (now(h), h.play_state().unwrap_or(0) & 5 != 0);
        let mut keep = Vec::new();
        for d in self.due.drain(..) {
            if d.at <= t_now || (playing && d.off) {
                h.midi_out(d.msg[0], d.msg[1], d.msg[2]);
                if d.msg[0] == 0x90 && self.step.is_some() { self.sent.push((d.msg[1], t_now)) }
            }
            else if !playing { keep.push(d) }
        }
        let quiet = keep.is_empty();
        self.due = keep;
        self.heard.retain_mut(|t| {
            if playing && t.until > t_now + 0.1 { t.until = t_now + 0.1 }
            if t_now >= t.until && (quiet || playing) { Self::arm(h, t, false, 0.0); false } else { true }
        });
    }

    /// what sounds stops, the tracks as they were (closing; recording rubato)
    pub fn release_heard(&mut self, h: &dyn Host) {
        for d in self.due.drain(..) { if d.off { h.midi_out(d.msg[0], d.msg[1], d.msg[2]); } }
        for mut t in self.heard.drain(..) { Self::arm(h, &mut t, false, 0.0) }
    }

    /// around an undo point that keeps the tracks' settings: the tracks armed to be heard as they
    /// were before it (before), armed again after it; else Ctrl+Z would arm them for good (B25)
    pub fn undo_point(&mut self, h: &dyn Host, before: bool) {
        let input = self.input();
        for t in &mut self.heard { Self::arm(h, t, !before, input) }
    }

    // ---- recorded rubato ----

    /// Rubato from a recorded take: the MIDI item selected in the host is a take of the bars
    /// q1..q2 played in free time (on a spare track); matched to the score's notes there (any
    /// part, or any mix: `expected`, each with its track, but the recording's own track's) the
    /// bars' tempo follows it
    pub fn from_take(&mut self, h: &dyn Host, q1: f64, q2: f64, expected: &[(Option<Track>, Expected)]) -> Out {
        let problem = |reason: String| Out { say: Some(format!("{reason}\n\n{TAKE_HELP}")), ..Out::default() };
        let items = h.selected_items().unwrap_or_default();
        let take = items.first().and_then(|&i| h.item_take(i));
        let Some((take, true)) = take else {
            return problem(if items.is_empty() { "No item is selected in REAPER." } else { "The item selected in REAPER isn't MIDI." }.into());
        };
        if items.len() > 1 { return problem("Several items are selected in REAPER: select only the recorded one.".into()) }
        let rec_track = h.clip_track(take);
        let name = rec_track.and_then(|t| h.track_name(t)).unwrap_or_default();
        let (played, vels): (Vec<Played>, Vec<i64>) = h.notes(take).iter().filter(|n| !n.muted).filter_map(|n| {
            let t = h.qn_time(h.clip_qn(take, n.start)?)?;
            Some((Played { t, p: n.pitch as i64 }, n.vel as i64))
        }).unzip();
        if played.len() < 2 {
            return problem(format!("The item selected in REAPER (on {name}) has {}: record the bars into it first.",
                                   if played.is_empty() { "no notes" } else { "only one note" }));
        }
        let (t1, t2) = (round(q1 * TPQ), round(q2 * TPQ));
        let exp: Vec<Expected> = expected.iter()
            .filter(|(tr, n)| (tr.is_none() || *tr != rec_track) && n.tick >= t1 && n.tick < t2)
            .map(|(_, n)| n.clone()).collect();
        if exp.len() < 2 {
            return problem(format!("These bars have fewer than two notes to follow (besides those on {name}, the recording's track)."));
        }
        match fit(h, q1, q2, &exp, &played, "the recording", " The recorded item can go now.") {
            Ok((points, text, anchors)) => {
                self.fitted = Some(Fitted { q1, q2, anchors, played: played.into_iter().zip(vels).collect(), track: None });
                Out { apply: Some((q1, q2, points)), result: Some(text), ..Out::default() }
            }
            Err((placed, onsets)) => problem(format!(
                "{} of the {onsets} notes of the item selected in REAPER (on {name}) fit these bars' notes. Select the item you \
                 recorded these bars into, not a part of the score: it has to have the bars' notes (of any part), in order.",
                none_or_only(placed))),
        }
    }

    /// Record rubato starts: the bars q1..q2, their notes `expected` (every part), heard on
    /// `track` (again: the last recording's, when there was one)
    pub fn record(&mut self, h: &dyn Host, q1: f64, q2: f64, expected: Vec<Expected>, track: Option<Track>, again: bool) -> Out {
        if self.rec.is_some() { return Out::default() }
        if h.play_state().unwrap_or(0) & 1 == 1 { h.stop() }      // (played in silence)
        let Some(first) = h.midi_in(0) else {
            return Out { notice: Some("Record rubato needs a newer REAPER (6.x or later: MIDI input history).".into()), ..Out::default() };
        };
        let onsets = rubato::expected_onsets(&expected);
        if onsets.len() < 2 {
            return Out { say: Some(format!("These bars have fewer than two notes to follow.\n\n{LIVE_HELP}")), ..Out::default() };
        }
        let last_tick = onsets[onsets.len() - 1].tick;
        // (heard while playing: armed and monitoring MIDI input; put back afterwards. A note still
        // heard stops first, its track as it was: else its end would put the track back while
        // playing, and this would keep its arming as the track's own)
        self.release_heard(h);
        let track = if again { self.last_track.or(track) } else { track };
        let track = track.filter(|&t| h.track_valid(t)).map(|t| {
            let was = read_was(h, t);
            if was[2] < 4096.0 { h.track_value_set(t, "I_RECINPUT", ALL_MIDI); }   // (all MIDI inputs)
            h.track_value_set(t, "I_RECMON", 1.0);
            h.track_value_set(t, "I_RECARM", 1.0);
            (t, was)
        });
        self.rec = Some(Recording {
            q1, q2, expected, played: Vec::new(), vels: Vec::new(), srate: srate(h), seq: first.0, qpm0: qpm_at(h, q1),
            last_tick, track, at: None, last_t: None,
        });
        Out::default()
    }

    /// the heard track's monitoring and input back as before, and it unarmed (also when it was
    /// armed before: some instruments play an armed track's notes early)
    fn release_rec(&mut self, h: &dyn Host) -> Option<Recording> {
        let r = self.rec.take()?;
        if let Some((t, was)) = r.track {
            if h.track_valid(t) {
                h.track_value_set(t, "I_RECARM", 0.0);
                h.track_value_set(t, "I_RECMON", was[1]);
                h.track_value_set(t, "I_RECINPUT", was[2]);
            }
        }
        Some(r)
    }

    /// the recording done: its tempo written (apply), or the bars left as they were
    pub fn finish(&mut self, h: &dyn Host, apply: bool) -> Out {
        let Some(r) = self.release_rec(h) else { return Out::default() };
        if !apply { return Out { notice: Some("Record rubato: cancelled, the bars are as they were.".into()), ..Out::default() } }
        let problem = |reason: String| Out { say: Some(format!("{reason}\n\n{LIVE_HELP}")), ..Out::default() };
        if r.played.len() < 2 {
            return problem(if r.played.is_empty() { "No notes were played." } else { "Only one note was played." }.into());
        }
        match fit(h, r.q1, r.q2, &r.expected, &r.played, "your playing", "") {
            // (it stays up: listen to it, then keep it or play the bars again)
            Ok((points, text, anchors)) => {
                self.last_track = r.track.map(|(t, _)| t);
                self.fitted = Some(Fitted { q1: r.q1, q2: r.q2, anchors, played: r.played.into_iter().zip(r.vels).collect(), track: self.last_track });
                Out { apply: Some((r.q1, r.q2, points)), result: Some(text), ..Out::default() }
            }
            Err((placed, onsets)) => problem(format!(
                "{} of the {onsets} notes you played fit these bars' notes: play the bars' notes (of any part), in order, from their first.",
                none_or_only(placed))),
        }
    }

    /// the last playing's tempo at a level of smoothing: its bars, the points to write
    pub fn again_at(&self, level: usize) -> Option<(f64, f64, Vec<(f64, f64)>)> {
        self.fitted.as_ref().map(|f| (f.q1, f.q2, points_at(&f.anchors, f.q1, f.q2, level)))
    }
    /// how the bars' notes (expected, each with its track) were played last: each note's fine timing and velocity
    pub fn touches(&self, expected: &[(Option<Track>, Expected)]) -> Vec<Touch> {
        let Some(f) = &self.fitted else { return Vec::new() };
        let notes: Vec<Expected> = expected.iter().map(|e| e.1).collect();
        rubato::touches(&notes, &f.played, &f.anchors, round(f.q1 * TPQ), TPQ, |k| f.track.is_some() && expected[k].0 == f.track)
    }

    /// Retry while playing: the bars over, from their first note
    pub fn restart(&mut self, h: &dyn Host) {
        let Some(r) = self.rec.as_mut() else { return };
        r.played.clear();
        r.vels.clear();
        r.at = None;
        r.last_t = None;
        r.seq = h.midi_in(0).map_or(r.seq, |e| e.0);
    }

    /// while recording: the notes that came in since, timed; where they got to; done a moment
    /// after the bars' last note
    fn poll(&mut self, h: &dyn Host) -> Out {
        let Some(r) = self.rec.as_mut() else { return Out::default() };
        let t_now = now(h);
        let (fresh, newest) = note_ons(h, r.seq, r.srate);
        r.seq = newest;
        let added = !fresh.is_empty();
        r.vels.extend(fresh.iter().map(|n| n.1));
        r.played.extend(fresh.into_iter().map(|n| n.0));
        if added {
            r.last_t = Some(t_now);
            let m = rubato::match_played(&r.expected, &r.played, TPQ, Some(r.qpm0));
            r.at = m.anchors.last().map(|a| a.tick).or(r.at);
        }
        let done = r.at.is_some_and(|at| at >= r.last_tick) && r.last_t.is_some_and(|t| t_now - t >= WAIT);
        if done { self.finish(h, true) } else { Out::default() }
    }

    // ---- step input ----

    /// each frame, on in note input: the chords played on a MIDI keyboard since (their pitches low to
    /// high, oldest first), each once no more of its notes can come. What was played before it came
    /// on, while REAPER plays or records, or while rubato is recorded isn't given, nor the notes this
    /// sent itself to be heard, should the history have them.
    pub fn steps(&mut self, h: &dyn Host, on: bool) -> Vec<Vec<i64>> {
        if !on || self.rec.is_some() || h.play_state().unwrap_or(0) & 5 != 0 {
            self.step = None;
            self.keyed = false;
            self.struck.clear();
            self.sent.clear();
            return Vec::new();
        }
        let Some(seq) = self.step else {
            self.step = h.midi_in(0).map(|e| e.0);
            return Vec::new();
        };
        let (fresh, newest) = note_ons(h, seq, srate(h));
        self.step = Some(newest);
        for (n, vel) in fresh {
            let own = self.sent.iter().position(|&(p, at)| p as i64 == n.p && vel == HEARD_VEL as i64 && n.t - at > -0.01 && n.t - at < ECHO);
            match own { Some(k) => { self.sent.remove(k); } None => self.struck.push(n) }
        }
        let t_now = now(h);
        self.sent.retain(|s| t_now - s.1 < 2.0 * ECHO);
        let mut out = Vec::new();
        while let Some(first) = self.struck.first().map(|n| n.t).filter(|t| t_now - t >= CHORD) {
            let n = self.struck.iter().take_while(|n| n.t - first < CHORD).count();
            let mut chord: Vec<i64> = self.struck.drain(..n).map(|n| n.p).collect();
            chord.sort();
            chord.dedup();
            out.push(chord);
            self.keyed = true;
        }
        out
    }

    /// each frame: the note heard and the recording
    pub fn frame(&mut self, h: &dyn Host) -> Out {
        let out = self.poll(h);
        self.tick(h);
        out
    }

    /// closing: a recording's track put back, what sounds stopped
    pub fn release(&mut self, h: &dyn Host) {
        self.release_rec(h);
        self.release_heard(h);
    }

    /// whether a frame has something to do: a note heard or due, a recording
    pub fn busy(&self) -> bool { !self.heard.is_empty() || !self.due.is_empty() || self.rec.is_some() }

    /// the recording as the editor shows it: its bars, where the playing got to, how many notes
    pub fn recording(&self) -> Option<Rec> {
        self.rec.as_ref().map(|r| Rec { q1: r.q1, q2: r.q2, at: r.at, count: r.played.len() as i64 })
    }
}

// ---- what the editor's frame asks (frame.rs's hear, tempo_acts.rs) ----

/// the score's notes in the bars q1..q2, every part's (inputs: as last read), each with its track
/// (none: no such track in the project)
pub fn expected_of(h: &dyn Host, inputs: &[(String, Input)], q1: f64, q2: f64) -> Vec<(Option<Track>, Expected)> {
    let (t1, t2) = (round(q1 * TPQ), round(q2 * TPQ));
    let by_guid = tracks_by_guid(h);
    let mut out = Vec::new();
    for (_, inp) in inputs {
        let tr = inp.guid.as_ref().and_then(|g| by_guid.get(g)).copied();
        out.extend(inp.notes.iter().map(|n| Expected { tick: n.s as f64, p: n.p }).filter(|n| n.tick >= t1 && n.tick < t2).map(|n| (tr, n)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use score_host::{Clip, ItemId, Note};
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// one track (index 0), a tempo of 120, a clock, MIDI in and out
    #[derive(Default)]
    struct Fake {
        t: RefCell<f64>,
        playing: RefCell<i32>,
        values: RefCell<HashMap<&'static str, f64>>,
        out: RefCell<Vec<(f64, [i32; 3])>>,
        input: RefCell<Vec<(i64, Vec<u8>, f64)>>,   // (oldest first: seq, bytes, when)
        items: Vec<ItemId>,
        notes: Vec<Note>,
    }
    const TR: Track = Track(1 as *mut _);
    const TAKE: Clip = Clip(3 as *mut _);
    impl Host for Fake {
        fn clip_get(&self, _: Clip, _: &str) -> Option<String> { None }
        fn clip_set(&self, _: Clip, _: &str, _: &str) -> bool { false }
        fn midi_hash(&self, _: Clip) -> Option<String> { None }
        fn ccs(&self, _: Clip) -> Vec<score_host::Cc> { Vec::new() }
        fn cc_insert(&self, _: Clip, _: &score_host::Cc) -> bool { false }
        fn cc_delete(&self, _: Clip, _: i32) -> bool { false }
        fn cc_set_shape(&self, _: Clip, _: i32, _: i32, _: f64) -> bool { false }
        fn cc_sort(&self, _: Clip) {}
        fn now(&self) -> Option<f64> { Some(*self.t.borrow()) }
        fn play_state(&self) -> Option<i32> { Some(*self.playing.borrow()) }
        fn qn_time(&self, q: f64) -> Option<f64> { Some(q / 2.0) }
        fn track_at(&self, i: i32) -> Option<Track> { (i == 0).then_some(TR) }
        fn track_value(&self, _: Track, k: &str) -> Option<f64> { Some(*self.values.borrow().get(k).unwrap_or(&0.0)) }
        fn track_value_set(&self, _: Track, k: &str, v: f64) -> bool {
            let k = KEYS.iter().find(|x| **x == k).copied().unwrap();
            self.values.borrow_mut().insert(k, v);
            true
        }
        fn track_name(&self, _: Track) -> Option<String> { Some("Flute".into()) }
        fn track_count(&self) -> Option<i32> { Some(1) }
        fn track_guid(&self, _: Track) -> Option<String> { Some("{flute}".into()) }
        fn midi_out(&self, a: i32, b: i32, c: i32) -> bool { self.out.borrow_mut().push((*self.t.borrow(), [a, b, c])); true }
        fn midi_in(&self, i: i32) -> Option<(i64, Vec<u8>, i64)> {
            let l = self.input.borrow();
            let t = *self.t.borrow();
            Some(l.len().checked_sub(1 + i as usize).map_or((0, Vec::new(), 0), |k| {
                let (seq, m, at) = &l[k];
                (*seq, m.clone(), ((at - t) * 48000.0).round() as i64)
            }))
        }
        fn selected_items(&self) -> Option<Vec<ItemId>> { Some(self.items.clone()) }
        fn item_take(&self, _: ItemId) -> Option<(Clip, bool)> { Some((TAKE, true)) }
        fn clip_track(&self, _: Clip) -> Option<Track> { Some(Track(2 as *mut _)) }
        fn notes(&self, _: Clip) -> Vec<Note> { self.notes.clone() }
        fn clip_qn(&self, _: Clip, ppq: f64) -> Option<f64> { Some(ppq / TPQ) }
    }
    impl Fake {
        fn at(&self, t: f64) { *self.t.borrow_mut() = t }
        fn key(&self, p: u8, at: f64) {
            let mut l = self.input.borrow_mut();
            let seq = 100 + l.len() as i64 + 1;
            l.push((seq, vec![0x90, p, 90], at));
        }
        fn armed(&self) -> [f64; 3] { read_was(self, TR) }
    }
    const MELODY: [i64; 8] = [72, 74, 76, 77, 79, 81, 83, 84];
    fn melody() -> Vec<Expected> { MELODY.iter().enumerate().map(|(i, &p)| Expected { tick: i as f64 * TPQ, p }).collect() }

    #[test]
    fn a_note_heard_then_its_track_as_it_was() {
        let h = Fake::default();
        h.values.borrow_mut().insert("I_RECMON", 2.0);
        let mut live = Live::default();
        h.at(10.0);
        live.play(&h, TR, &[72, 76], 0.0, 1.0, &[(19, 127), (11, 80)]);
        assert_eq!(h.armed(), [1.0, 1.0, ALL_MIDI]);
        live.frame(&h);
        assert!(h.out.borrow().is_empty(), "armed before the note reaches it");
        h.at(10.06);
        live.frame(&h);
        let sent: Vec<[i32; 3]> = h.out.borrow().iter().map(|e| e.1).collect();
        assert_eq!(sent, vec![[0xB0, 19, 0], [0xB0, 11, 80], [0x90, 72, 90], [0x90, 76, 90]]);
        h.at(10.6);
        live.frame(&h);
        assert_eq!(h.out.borrow().len(), 6, "the note-offs after its half second");
        assert_eq!(h.armed(), [1.0, 1.0, ALL_MIDI], "still armed a moment after");
        h.at(10.9);
        live.frame(&h);
        assert_eq!(h.armed(), [0.0, 2.0, 0.0], "then as it was");
        // playing: nothing heard; a note sounding when playback starts stops at once
        *h.playing.borrow_mut() = 1;
        live.play(&h, TR, &[72], 0.0, 4.0, &[]);
        assert_eq!(h.armed(), [0.0, 2.0, 0.0]);
    }

    #[test]
    fn notes_played_step_by_step() {
        let h = Fake::default();
        let mut live = Live::default();
        h.at(1.0);
        h.key(60, 0.9);
        assert!(live.steps(&h, true).is_empty() && live.steps(&h, true).is_empty(), "played before note input: not entered");
        h.key(67, 2.0);
        h.at(2.01);
        assert!(live.steps(&h, true).is_empty(), "its chord may still come");
        h.key(60, 2.03);
        h.key(64, 2.5);
        h.at(2.7);
        assert_eq!(live.steps(&h, true), vec![vec![60, 67], vec![64]]);
        // heard through the virtual keyboard alone; should it come back as input, it isn't entered again
        live.play(&h, TR, &[64], 0.0, 1.0, &[]);
        assert_eq!(h.armed(), [1.0, 1.0, OWN_MIDI]);
        h.at(2.8);
        live.frame(&h);
        h.key(64, 2.8);
        h.at(2.9);
        assert!(live.steps(&h, true).is_empty());
        h.key(64, 2.95);
        h.at(3.05);
        assert_eq!(live.steps(&h, true), vec![vec![64]], "the same key struck again");
        // not while REAPER plays, nor what was played meanwhile
        *h.playing.borrow_mut() = 1;
        h.key(65, 3.1);
        h.at(3.2);
        assert!(live.steps(&h, true).is_empty());
        *h.playing.borrow_mut() = 0;
        assert!(live.steps(&h, true).is_empty() && live.steps(&h, true).is_empty());
    }

    #[test]
    fn undo_points_and_release_put_the_track_back() {
        let h = Fake::default();
        let mut live = Live::default();
        live.play(&h, TR, &[60], 0.0, 8.0, &[]);
        live.undo_point(&h, true);
        assert_eq!(h.armed(), [0.0; 3]);
        live.undo_point(&h, false);
        assert_eq!(h.armed(), [1.0, 1.0, ALL_MIDI]);
        live.release(&h);
        assert_eq!(h.armed(), [0.0; 3]);
        assert_eq!(h.out.borrow().iter().map(|e| e.1).collect::<Vec<_>>(), vec![[0x80, 60, 0]], "the sounding note stopped");
    }

    #[test]
    fn the_bars_notes_every_part_s_with_its_track() {
        let part = |guid: &str, notes: serde_json::Value| -> (String, Input) {
            (guid.into(), serde_json::from_value(json!({ "name": "I", "guid": guid, "notes": notes })).unwrap())
        };
        let inputs = [part("{flute}", json!([{ "s": 0, "e": 960, "p": 72 }, { "s": 3840, "e": 4800, "p": 74 }, { "s": 7680, "e": 8640, "p": 76 }])),
                      part("{gone}", json!([{ "s": 4800, "e": 5760, "p": 60 }]))];
        let got: Vec<_> = expected_of(&Fake::default(), &inputs, 4.0, 8.0).into_iter().map(|(t, n)| (t, n.tick, n.p)).collect();
        assert_eq!(got, vec![(Some(TR), 3840.0, 74), (None, 4800.0, 60)], "those starting in the bars");
    }

    #[test]
    fn record_rubato_live() {
        let h = Fake::default();
        let mut live = Live::default();
        h.at(1.0);
        let out = live.record(&h, 0.0, 8.0, melody(), Some(TR), false);
        assert_eq!(out, Out::default());
        assert_eq!(h.armed(), [1.0, 1.0, ALL_MIDI]);
        live.play(&h, TR, &[60], 0.0, 1.0, &[]);
        assert!(live.due.is_empty() && h.out.borrow().is_empty(), "nothing heard while recording");
        // the melody at 60 (a second a note), the last note then two seconds of quiet
        for (i, &p) in MELODY.iter().enumerate() {
            let t = 2.0 + i as f64;
            h.key(p as u8, t);
            h.at(t + 0.01);
            assert_eq!(live.frame(&h), Out::default());
        }
        assert_eq!(live.recording().unwrap().count, 8);
        h.at(9.0 + 2.5);
        let out = live.frame(&h);
        let (q1, q2, points) = out.apply.clone().expect("applied");
        assert_eq!((q1, q2, points.len()), (0.0, 8.0, 8));
        assert!(points.iter().all(|p| (p.1 - 60.0).abs() < 1.0), "{points:?}");
        assert_eq!(out.result.as_deref(), Some("Rubato from your playing: 8 of 8 notes placed."));
        assert!(live.recording().is_none());
        assert_eq!(h.armed(), [0.0; 3]);
        // ...found again smoother; how its notes were played
        assert_eq!(live.again_at(4).unwrap().2.len(), 8);
        let notes: Vec<_> = melody().into_iter().map(|n| (Some(TR), n)).collect();
        assert_eq!(live.touches(&notes).len(), 8);
        // played again (Retry after it was applied): on the same track; Esc: cancelled
        live.record(&h, 0.0, 8.0, melody(), None, true);
        assert_eq!(h.armed(), [1.0, 1.0, ALL_MIDI]);
        assert_eq!(live.finish(&h, false).notice.as_deref(), Some("Record rubato: cancelled, the bars are as they were."));
        // too few notes to follow; one note played
        let out = live.record(&h, 0.0, 1.0, melody()[..1].to_vec(), Some(TR), false);
        assert!(out.say.unwrap().starts_with("These bars have fewer than two notes to follow.\n\nRecord rubato gives"));
        live.record(&h, 0.0, 8.0, melody(), Some(TR), false);
        h.key(72, 12.0);
        h.at(12.1);
        live.frame(&h);
        assert!(live.finish(&h, true).say.unwrap().starts_with("Only one note was played."));
    }

    #[test]
    fn rubato_from_a_take() {
        let mut h = Fake::default();
        let mut live = Live::default();
        let expected: Vec<_> = melody().into_iter().map(|n| (Some(TR), n)).collect();
        let out = live.from_take(&h, 0.0, 8.0, &expected);
        assert!(out.say.unwrap().starts_with("No item is selected in REAPER.\n\nRubato from a recorded take gives"));
        h.items = vec![ItemId(5 as *mut _)];
        let out = live.from_take(&h, 0.0, 8.0, &expected);
        assert_eq!(out.say.unwrap().split("\n\n").next(), Some("The item selected in REAPER (on Flute) has no notes: record the bars into it first."));
        // played at 60 (the fake's QN are half seconds: a note every two QN)
        h.notes = MELODY.iter().enumerate().map(|(i, &p)| Note {
            selected: false, muted: false, start: i as f64 * 2.0 * TPQ, end: i as f64 * 2.0 * TPQ + 900.0, chan: 0, pitch: p as i32, vel: 90,
        }).collect();
        let out = live.from_take(&h, 0.0, 8.0, &expected);
        assert_eq!(out.result.as_deref(), Some("Rubato from the recording: 8 of 8 notes placed. The recorded item can go now."));
        assert!(out.apply.unwrap().2.iter().all(|p| (p.1 - 60.0).abs() < 1.0));
        // a part of the score selected by mistake: its notes don't fit
        let wrong: Vec<_> = [37, 39, 42, 44, 46, 37, 39, 42].iter().enumerate().map(|(i, &p)| (Some(TR), Expected { tick: i as f64 * TPQ, p })).collect();
        let out = live.from_take(&h, 0.0, 8.0, &wrong);
        assert!(out.say.unwrap().starts_with("None of the 8 notes of the item selected in REAPER (on Flute) fit"));
        h.items.push(ItemId(6 as *mut _));
        let out = live.from_take(&h, 0.0, 8.0, &expected);
        assert!(out.say.unwrap().starts_with("Several items are selected"));
    }
}
