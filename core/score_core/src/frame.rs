//! A frame of the editor (was Score
//! Editor.lua's signature, content_key, refresh, rebuild, solo_poll, remember_window and what its
//! loop decided around them): the project looked at, the score read and laid out again when what
//! it's made of changed, and once the keys and the mouse are done with, what a frame steps (a note
//! heard, recorded rubato, the tracks soloed for playing, the play position followed), whether
//! there's something new to draw, and the window's place saved. The script gives its window and the
//! mouse (ScoreCore_EditorFrame); how the score is read and laid out is the `Desk`'s.
//!
//! The score is laid out again when the project's state count moved (or the tracks selected, or the
//! MIDI editor's take) and its content key with it (reads.rs: the count also moves for faders,
//! selections...); after an action that changed it (`Frame::edited`: a selection doesn't move the
//! count), whatever the key; and as something is dragged (`Frame::dragged`), from the last reading,
//! nothing read or checked. The MIDI editor can change notes without moving the count: while one is
//! open, the key is looked at twice a second.

use std::time::Instant;

use score_host::{Host, Track};
use serde_json::{json, Map, Value};

use crate::desk::{Desk, Edits};
use crate::profiles::Value as V;
use crate::editor::{Editor, SECTION};
use crate::late::{self, Late, Part, Write};
use crate::undo::TRACKS;
use crate::{actions, drops, lifts, moved_bars, scroll, tracks};

/// how often the MIDI editor's notes are looked at (seconds)
const MIDI_LOOK: f64 = 0.5;

/// what of the project is looked at each frame: its state count, the take open in the MIDI editor
#[derive(Clone, Debug, PartialEq)]
struct Signature { count: Option<i64>, take: Option<usize> }
impl Signature {
    fn of(h: &dyn Host) -> Signature {
        Signature { count: h.change_count(), take: h.editor_clip().map(|c| c.0 as usize) }
    }
}

/// what a look at the project finds to do about the score
#[derive(Clone, Copy, Debug, PartialEq)]
enum Due {
    Nothing,
    /// laid out again as it's dragged
    Drag,
    /// read again, if what it's made of changed (sure: whatever it says)
    Read { sure: bool },
}

/// what a frame shows: drawn again when it changes
#[derive(Clone, Debug, PartialEq)]
struct Seen {
    /// the window (its size, where the score's area starts, its density), whether the native view is in
    /// it, the window's dock, a newer version installed
    window: Value, native: bool, dock: i64, updated: bool,
    /// the mouse's place where it shows something (over the toolbar, the palette, in note input, while a
    /// button is down or a menu or a dialog open): elsewhere, moving it draws nothing
    mouse: Option<(f64, f64)>, cap: i64,
    /// the score as last laid out, the editor's state as it now is
    laid: u64, version: u64,
    edit: Option<f64>, play: Option<i64>, autostart: Option<String>,
}

/// what the editor keeps from one frame to the next
#[derive(Clone, Debug, Default)]
pub struct Frame {
    /// the project as last looked at (none: the score to be read again, whatever it says)
    sig: Option<Signature>,
    /// ...only to be laid out as it's dragged
    drag: bool,
    /// when the MIDI editor's notes were last looked at
    looked: Option<f64>,
    /// what the score was made of when last read (reads.rs's content key)
    content: Option<Vec<u8>>,
    /// whether a score is laid out, and how many times one was (or was gone)
    pub laid: bool,
    pub count: u64,
    /// the first score shown at the play or edit cursor already
    opened: bool,
    seen: Option<Seen>,
    /// the window's place as last saved
    window: Option<String>,
    /// the bars moved with what was done outside the editor (moved_bars.rs)
    pub(crate) moves: Vec<moved_bars::Move>,
    /// which of them the project was at, at the last look (its id; none: not looked yet)
    pub(crate) bars_at: Option<String>,
}

impl Frame {
    /// the score changed: read again at the next look
    pub fn edited(&mut self) { self.sig = None }
    /// something of it is being dragged: laid out where it goes
    pub fn dragged(&mut self) { self.sig = None; self.drag = true }
    /// drawn again at this frame's end, whatever shows
    pub fn redraw(&mut self) { self.seen = None }

    /// what's to be done, the project being so (midi: a MIDI editor is open; dragged: something laid out
    /// is dragged)
    fn due(&mut self, sig: Signature, midi: bool, now: f64, dragged: bool) -> Due {
        let again = midi && now - self.looked.unwrap_or(0.0) > MIDI_LOOK;
        if self.sig.as_ref() == Some(&sig) && !again { return Due::Nothing }
        let sure = self.sig.is_none();
        self.sig = Some(sig);
        self.looked = Some(now);
        if std::mem::take(&mut self.drag) && sure && dragged { Due::Drag } else { Due::Read { sure } }
    }

    /// whether the frame shows something the last one drawn didn't
    fn drawn(&mut self, seen: Seen) -> bool {
        if self.seen.as_ref() == Some(&seen) { return false }
        self.seen = Some(seen);
        true
    }

    /// the window's place to be saved (its dock state, x, y, w, h; none: as it was, or no window any more:
    /// once closed it's reported empty, and saving that made the next open invisible)
    fn placed(&mut self, at: &Value) -> Option<String> {
        let n: Vec<i64> = at.as_array()?.iter().filter_map(|v| v.as_f64().map(|x| x as i64)).collect();
        let [_, _, _, w, h] = n[..] else { return None };
        if w < 100 || h < 60 { return None }
        let text = n.iter().map(i64::to_string).collect::<Vec<_>>().join(" ");
        if self.window.as_ref() == Some(&text) { return None }
        self.window = Some(text.clone());
        Some(text)
    }
}

/// how long each part of a frame took (seconds, by name: the editor's log of slow frames), when it's
/// asked for
pub struct Parts { on: bool, list: Vec<(&'static str, f64)> }
impl Parts {
    pub fn new(on: bool) -> Parts { Parts { on, list: Vec::new() } }
    pub fn add(&mut self, name: &'static str, secs: f64) {
        if !self.on { return }
        match self.list.iter_mut().find(|e| e.0 == name) { Some(e) => e.1 += secs, None => self.list.push((name, secs)) }
    }
    /// the time since t, as `name`
    pub fn took(&mut self, name: &'static str, t: Instant) { self.add(name, t.elapsed().as_secs_f64()) }
}

/// An action done (actions.rs's run) and the score then as its answer says: to be read again, or shown with
/// other notes selected
pub fn act(desk: &mut dyn Desk, op: &Value) -> Result<Value, String> {
    let r = actions::run(desk, op)?;
    let on = |k: &str| r.get(k).is_some_and(|v| v == true);
    answered(desk, on("edited"), on("reselected"))?;
    Ok(r)
}
/// what an action's answer (or a release's) leaves: the score read again (edited); other notes selected in
/// it (reselected: shown so already), the MIDI as it now is what it was made of
pub fn answered(desk: &mut dyn Desk, edited: bool, reselected: bool) -> Result<(), String> {
    let a = desk.act();
    if edited || reselected && !a.shown { a.ed.frame.edited() }
    if reselected && a.shown {
        let key = content(desk)?;
        let f = &mut desk.act().ed.frame;
        f.content = Some(key);
        f.redraw();
    }
    Ok(())
}
/// Something dragged (op drag: lifts.rs) or let go (release: drops.rs), and the score then as its answer
/// says: to be read again, or laid out where it's dragged
pub fn press(desk: &mut dyn Desk, name: &str, op: &Value) -> Result<V, String> {
    let r = if name == "drag" { lifts::drag(desk, op)? } else { drops::release(desk, op)? };
    let on = |k: &str| r.get(k) == Some(&V::Bool(true));
    let act = match r.get("act") { Some(V::Array(a)) => &a[..], _ => &[] };
    // (what was laid out live as it really is now; a slur left out of the score while its shape was
    // dragged, the notes shown moved, back)
    let back = |name: &str, i: usize| act.first().is_some_and(|n| n.str_is(name)) && act.get(i) == Some(&V::Bool(true));
    let again = name != "drag" && (on("undrag") || back("slur_pin", 2) || back("note", 1));
    answered(desk, on("edited") || again, on("reselected"))?;
    if name == "drag" && on("live") { desk.act().ed.frame.dragged() }
    Ok(r)
}
/// what the score is made of (reads.rs's content key), as one text
fn content(desk: &mut dyn Desk) -> Result<Vec<u8>, String> {
    let shown = every(desk.act().h)?;
    let a = desk.act();
    Ok(a.undo.reads.content_key(a.h, &shown))
}
/// every track the score can show (tracks.rs), focused on or not
fn every(h: &dyn Host) -> Result<Vec<Track>, String> { Ok(tracks::tracks(h)?.into_iter().filter_map(|i| h.track_at(i)).collect()) }

/// a frame's work under way: the script's op, the times its parts took, whether the score was laid out
struct Step<'a> { desk: &'a mut dyn Desk, op: &'a Value, parts: Parts, laid: bool }

impl Step<'_> {
    fn num(&self, k: &str) -> f64 { self.op.get(k).and_then(Value::as_f64).unwrap_or(0.0) }
    fn on(&self, k: &str) -> bool { self.op.get(k).is_some_and(|v| v == true) }
    /// the window as the core takes it, with whether a score is shown now
    fn view(&mut self) -> Value {
        let mut v = self.op.get("view").cloned().unwrap_or(json!({}));
        v["layout"] = json!(self.desk.act().shown);
        v
    }
    /// the view scrolled or zoomed (scroll.rs's op `name`, with its facts)
    fn scroll(&mut self, name: &str, mut facts: Value) -> Result<(), String> {
        facts["op"] = json!(name);
        facts["view"] = self.view();
        let a = self.desk.act();
        scroll::run(&facts, a.ed, a.h, a.lay, a.pages)
    }

    /// after an undo or a redo: the layout's settings back in the project taken up, the score read again
    fn undone(&mut self) -> Result<(), String> {
        let a = self.desk.act();
        if !a.undo.poll(a.h) { return Ok(()) }
        actions::run(self.desk, &json!({ "act": "page_settings" }))?;
        self.desk.act().ed.frame.edited();
        Ok(())
    }

    /// the score laid out again (read: read again first; else as last read, something dragged)
    fn lay(&mut self, read: bool) {
        let t = Instant::now();
        let r = self.desk.lay(read, &mut self.parts);
        let ed = &mut *self.desk.act().ed;
        match &r {
            Ok(true) => ed.set_message(None),
            Ok(false) => {}                             // (no instrument to show: said why, shown.rs)
            Err(e) => ed.set_message(Some(&format!("Error: {e}"))),
        }
        ed.frame.laid = r == Ok(true);
        ed.frame.count += 1;
        self.laid = true;
        self.parts.took("rebuild (all)", t);
    }

    /// the project looked at, the score read and laid out again if what it's made of changed
    fn look(&mut self) -> Result<(), String> {
        let t = Instant::now();
        let a = self.desk.act();
        let (sig, midi) = (Signature::of(a.h), a.h.editor_clip());
        let now = a.h.now().unwrap_or(0.0);
        let dragged = a.shown && (a.ed.drag_steps.is_some() || a.ed.drag.is_some());
        let due = a.ed.frame.due(sig, midi.is_some(), now, dragged);
        self.parts.took("what changed (state signature)", t);
        let sure = match due { Due::Nothing => return Ok(()), Due::Drag => { self.lay(false); return Ok(()) } Due::Read { sure } => sure };

        let t = Instant::now();
        actions::run(self.desk, &json!({ "act": "old_voices" }))?;     // (an earlier project's voice 2: onto channel 2)
        self.parts.took("voices checked", t);
        // (each take's written layer in step with the MIDI's notes: not while one is recorded)
        let t = Instant::now();
        let h = self.desk.act().h;
        if h.play_state().unwrap_or(0) & 4 == 0 {
            let all = every(h)?;
            self.desk.sync_layers(&all, midi);
        }
        self.parts.took("written layers synced", t);
        let t = Instant::now();
        moved_bars::follow(self.desk);                  // (bars added or removed outside the editor)
        self.parts.took("bars moved", t);
        let t = Instant::now();
        let key = content(self.desk)?;
        self.parts.took("what changed (content key)", t);
        let f = &mut self.desk.act().ed.frame;
        if !sure && f.content.as_ref() == Some(&key) { return Ok(()) }
        f.content = Some(key);
        self.lay(true);

        // (an older project's room over lines hiding staves let go, once: laid out again)
        if act(self.desk, &json!({ "act": "repair" }))?["edited"] == true { return Ok(()) }
        let t = Instant::now();
        if self.desk.act().shown { self.play_on_time()? }
        self.scroll("clamp", json!({}))?;
        self.parts.took("after the rebuild (late instruments, scroll)", t);
        let t = Instant::now();
        act(self.desk, &json!({ "act": "check_passage" }))?;
        self.parts.took("after the rebuild: the passage selected again", t);
        Ok(())
    }

    /// the instruments their profiles say sound late played that much earlier (late.rs)
    fn play_on_time(&mut self) -> Result<(), String> {
        let shown = self.desk.tracks();
        let hands = Edits::new(self.desk).hands(&shown);
        let h = self.desk.act().h;
        let names: Vec<Option<String>> = shown.iter().map(|&t| h.track_get(t, "ScoreEditor.midi_profile")).collect();
        let profiles = self.desk.profiles();
        let late: Vec<Option<Late>> = names.iter().map(|n| profiles.find(n.as_deref()?).and_then(|p| Late::of(p.0))).collect();
        let list: Vec<Part> = shown.into_iter().zip(hands).zip(late).map(|((track, hands), late)| Part { track, hands, late }).collect();
        let a = self.desk.act();
        for w in late::align(a.h, &list)? {
            match w {
                Write::Value(t, key, v) => { a.undo.touch(TRACKS); a.h.track_value_set(t, key, v); }
                Write::Offset(t, text) => { a.undo.set_track(a.h, t, "late_offset", &text, false); }
            }
        }
        Ok(())
    }

    /// a beam dragged past its notes: their stems turned over, the score laid out so at once
    fn cross(&mut self) -> Result<(), String> {
        if self.desk.act().ed.press.as_ref().and_then(|p| p.axis.as_deref()) != Some("y") { return Ok(()) }
        let my = self.num("my");
        if !lifts::crossed(self.desk, &json!({ "my": my })) { return Ok(()) }
        self.desk.act().ed.frame.edited();
        self.look()
    }

    /// a note heard, rubato being recorded: this frame's step (live.rs)
    fn hear(&mut self) -> Result<(), String> {
        let a = self.desk.act();
        if !a.live.busy() && a.ed.recording.is_none() { return Ok(()) }
        let out = a.live.frame(a.h);
        match Edits::new(self.desk).live_step(out) {
            Ok(edited) => answered(self.desk, edited, false),
            Err(e) => {                                 // (said, and let go: not failing at every frame)
                let a = self.desk.act();
                a.live.release(a.h);
                a.ed.drop_recording();
                a.ed.set_message(Some(&format!("Error: {e}")));
                Ok(())
            }
        }
    }

    /// in note input, the chords played on a MIDI keyboard since the last frame, entered at the caret one
    /// after another (the score laid out again after each)
    fn step_input(&mut self) -> Result<(), String> {
        let a = self.desk.act();
        let on = a.shown && a.ed.input && a.ed.caret.is_some() && a.ed.recording.is_none() && a.ed.lyric.is_none() && !busy(a.ed);
        for chord in a.live.steps(a.h, on) {
            let r = act(self.desk, &json!({ "act": "played", "pitches": chord }))?;
            self.look()?;
            if let Some(to) = r.get("to") { self.scroll("reveal", json!({ "tick": to }))? }
        }
        Ok(())
    }

    /// the tick an act left to keep in view (scroll.rs's reveal) shown, once the score is laid out after it: not
    /// while it's still to be read again (an edit since, the look given up for a repair)
    fn reveal(&mut self) -> Result<(), String> {
        let ed = &mut *self.desk.act().ed;
        if ed.frame.sig.is_none() { return Ok(()) }
        let Some(tick) = ed.reveal.take() else { return Ok(()) };
        self.scroll("show", json!({ "tick": tick }))
    }

    /// while playing with whole bars selected (the box, not some notes), their instruments soloed; paused or
    /// stopped, the tracks' solo states back as they were
    fn solo(&mut self) -> Result<(), String> {
        let a = self.desk.act();
        let playing = a.h.play_state().unwrap_or(0) & 3 == 1;
        if a.undo.soloing() {
            if !playing { a.undo.solo_set(a.h, false); a.undo.solo_clear() }
            return Ok(())
        }
        let Some(r) = a.passage().filter(|_| playing) else { return Ok(()) };
        let staves = Edits::new(self.desk).staff_tracks();
        let on: Vec<Track> = staves[r.s1 - 1..r.s2].iter().flatten().copied().collect();
        if on.is_empty() { return Ok(()) }
        let a = self.desk.act();
        for t in every(a.h)? {
            a.undo.solo_add(t, a.h.track_value(t, "I_SOLO").unwrap_or(0.0), if on.contains(&t) { 2.0 } else { 0.0 });
        }
        a.undo.solo_set(a.h, true);
        Ok(())
    }

    /// what this frame shows
    fn seen(&mut self) -> Seen {
        let window = self.view();
        let at = |k: &str| window.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let (x, y, ui) = (self.num("mx"), self.num("my"), at("ui"));
        let over = y < at("toolbar") + (30.0 * ui + 0.5).floor() || x < at("gutter");
        let (native, dock, updated, cap) = (self.on("native"), self.num("dock") as i64, self.on("updated"), self.num("cap") as i64);
        let a = self.desk.act();
        let ed = &*a.ed;
        let mouse = over || ed.input || ed.press.is_some() || busy(ed);
        Seen {
            window, native, dock, updated, cap, mouse: mouse.then_some((x, y)),
            laid: ed.frame.count, version: ed.version, edit: a.h.edit_cursor(),
            play: (a.h.play_state().unwrap_or(0) & 1 == 1).then(|| (a.h.play_cursor().unwrap_or(0.0) * 200.0).floor() as i64),
            autostart: a.h.setting_get(SECTION, "autostart"),
        }
    }

    /// the window's place saved when it moved
    fn place(&mut self) {
        let a = self.desk.act();
        if let Some(text) = self.op.get("window").and_then(|w| a.ed.frame.placed(w)) { a.h.setting_set(SECTION, "window", &text); }
    }

    /// the frame once its keys and mouse are done with
    fn end(&mut self) -> Result<bool, String> {
        self.undone()?;
        if self.desk.act().ed.frame.sig.is_none() { self.look()? }   // (an edit just made: drawn already laid out, not a frame late)
        self.cross()?;
        let a = self.desk.act();
        if a.ed.press.is_none() { a.undo.flush(a.h, a.live) }
        let t = Instant::now();
        let pinch = self.num("pinch");
        if pinch > 0.0 && pinch != 1.0 && !busy(self.desk.act().ed) {
            self.scroll("zoom", json!({ "by": pinch, "mouse": { "x": self.num("mx"), "y": self.num("my") } }))?;
        }
        self.step_input()?;
        self.reveal()?;
        self.hear()?;
        self.solo()?;
        let a = self.desk.act();
        if a.shown && a.ed.recording.is_none() { a.ed.playing.frame(a.h, &a.lay.mticks) }
        let radial = self.desk.act().ed.radial.is_some();
        self.scroll("play", json!({ "radial": radial, "cap": self.num("cap"), "panning": self.on("panning") }))?;
        let a = self.desk.act();
        a.ed.expire(a.h.now());                         // (the toasts past their time let go: drawn again without them)
        let seen = self.seen();
        let draw = self.desk.act().ed.frame.drawn(seen);
        self.place();
        self.parts.took("frame: playback, solo, pinch, its key", t);
        Ok(draw)
    }
}

/// whether something open in the view takes the mouse (the radial menu, a Setup, the Export or the Shortcuts panel,
/// Settings, a dialog)
fn busy(ed: &Editor) -> bool { ed.radial.is_some() || ed.setup.is_some() || ed.export.is_some() || ed.shortcuts.is_some() || ed.settings.is_some() || ed.dialog.is_some() }

/// A frame of an editor (ScoreCore_EditorFrame), by op:
/// - open (before the first): the page's settings (a new project given the user's), the undo's steps from now
///   on, the layout's copy on the master track read back
/// - begin (view: the window): an undo's settings taken up, the project looked at (`Step::look`); the first
///   score shown where the play or edit cursor is
/// - end (view, mx, my and cap: the mouse; dock, native, updated: what else of the window shows; pinch: the
///   trackpad's factor; panning: the native view's being dragged; window: its place, [dock, x, y, w, h]):
///   what a frame does once its keys and mouse are done with
/// - look (view): the project looked at now (an action laid the score out itself: the script's is an
///   earlier one)
/// - edited: the score to be read again at the next look
/// - close (window): the layout's own step closed, the tracks armed to be heard or soloed as they were, the window's
///   place saved
/// - for the tests, lay: the score read and laid out, nothing else; draw: drawn again at this frame's end
///
/// The answer: laid (the score laid out again: true; none to show any more: false), draw (end's: something
/// new to show), parts (with log: [name, seconds] of what took how long)
pub fn run(desk: &mut dyn Desk, op: &Value) -> Result<Value, String> {
    let name = op.get("op").and_then(Value::as_str).unwrap_or("");
    let mut s = Step { desk, op, parts: Parts::new(op.get("log").is_some_and(|v| v == true)), laid: false };
    let mut out = Map::new();
    match name {
        "open" => {
            actions::run(s.desk, &json!({ "act": "page_settings", "seed": true }))?;
            let a = s.desk.act();
            a.undo.start(a.h)?;
            actions::run(s.desk, &json!({ "act": "page_settings" }))?;
        }
        "begin" => {
            s.undone()?;
            s.look()?;
            let a = s.desk.act();
            if a.shown && !std::mem::replace(&mut a.ed.frame.opened, true) { s.scroll("cursor", json!({}))? }
        }
        "end" => { if s.end()? { out.insert("draw".into(), json!(true)); } }
        "look" => s.look()?,
        "edited" => s.desk.act().ed.frame.edited(),
        "close" => {
            Edits::new(s.desk).lyric_end();
            let left = Edits::new(s.desk).setup_left();      // (what's wrong with it said once the rest is given back)
            let a = s.desk.act();
            a.undo.flush(a.h, a.live);
            a.live.release(a.h);
            a.undo.solo_set(a.h, false);
            a.undo.solo_clear();
            s.place();
            left?;
        }
        "lay" => s.lay(true),
        "draw" => s.desk.act().ed.frame.redraw(),
        _ => return Err(format!("frame: no op {name:?}")),
    }
    if s.laid { let on = s.desk.act().shown; out.insert("laid".into(), json!(on)); }
    if !s.parts.list.is_empty() { out.insert("parts".into(), json!(s.parts.list)); }
    Ok(Value::Object(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sig(count: i64) -> Signature { Signature { count: Some(count), take: None } }

    #[test]
    fn looked_at_when_the_project_moved() {
        let mut f = Frame::default();
        assert_eq!(f.due(sig(1), false, 10.0, false), Due::Read { sure: true }, "a new editor: read");
        assert_eq!(f.due(sig(1), false, 11.0, false), Due::Nothing);
        assert_eq!(f.due(sig(2), false, 12.0, false), Due::Read { sure: false }, "the count moved: if its content did");
        let chosen = Signature { take: Some(1), ..sig(2) };
        assert_eq!(f.due(chosen.clone(), false, 13.0, false), Due::Read { sure: false }, "another take in the MIDI editor");
        f.edited();
        assert_eq!(f.due(chosen.clone(), false, 14.0, false), Due::Read { sure: true }, "an action changed the score");
        // the MIDI editor open: twice a second
        assert_eq!(f.due(chosen.clone(), true, 14.4, false), Due::Nothing);
        assert_eq!(f.due(chosen.clone(), true, 14.6, false), Due::Read { sure: false });
        assert_eq!(f.due(chosen, true, 14.7, false), Due::Nothing);
    }

    #[test]
    fn a_drags_step_reads_nothing() {
        let mut f = Frame::default();
        f.due(sig(1), false, 1.0, false);
        f.dragged();
        assert_eq!(f.due(sig(1), false, 2.0, true), Due::Drag);
        assert_eq!(f.due(sig(1), false, 3.0, true), Due::Nothing);
        f.dragged();
        assert_eq!(f.due(sig(1), false, 4.0, false), Due::Read { sure: true }, "let go meanwhile: read");
        f.edited();
        assert_eq!(f.due(sig(1), false, 5.0, true), Due::Read { sure: true }, "a drag that writes as it goes");
    }

    #[test]
    fn drawn_when_something_shows() {
        let mut f = Frame::default();
        let seen = Seen { window: json!({ "w": 800 }), native: true, dock: 1, updated: false, mouse: None, cap: 0, laid: 1, version: 5, edit: Some(0.0),
                          play: None, autostart: None };
        assert!(f.drawn(seen.clone()) && !f.drawn(seen.clone()));
        assert!(f.drawn(Seen { version: 6, ..seen.clone() }) && f.drawn(Seen { version: 6, play: Some(3), ..seen.clone() }));
        assert!(f.drawn(seen.clone()));
        f.redraw();
        assert!(f.drawn(seen.clone()) && !f.drawn(seen));
    }

    #[test]
    fn the_windows_place_saved_once() {
        let mut f = Frame::default();
        assert_eq!(f.placed(&json!([1, 120, -40, 1000.0, 420])).as_deref(), Some("1 120 -40 1000 420"));
        assert_eq!(f.placed(&json!([1, 120, -40, 1000, 420])), None, "as it was");
        assert_eq!(f.placed(&json!([0, 0, 0, 0, 0])), None, "closed: empty");
        assert_eq!(f.placed(&json!([0, 5, 5, 300, 59])), None);
        assert_eq!(f.placed(&Value::Null), None);
        assert_eq!(f.placed(&json!([0, 5, 5, 300, 60])).as_deref(), Some("0 5 5 300 60"));
    }

    #[test]
    fn the_parts_are_kept_when_asked_for() {
        let mut p = Parts::new(true);
        p.add("a", 0.5);
        p.add("b", 0.25);
        p.add("a", 0.5);
        assert_eq!(p.list, [("a", 1.0), ("b", 0.25)]);
        let mut off = Parts::new(false);
        off.add("a", 0.5);
        assert!(off.list.is_empty());
    }
}
