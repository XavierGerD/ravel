//! `Host` with no DAW: a project of its own, opened from a MIDI file and saved
//! as one, with a sidecar beside it (`<the file>.rv`) for what a MIDI file can't hold. Its undo keeps
//! the project whole at each step. It makes no sound itself: `pull` says what to send, and when. Under
//! the app that opens files, and the plugin for the DAWs without an API (its state: `state`,
//! `from_state`). No system's functions here.
//!
//! What it answers is what REAPER would (reaper_host): places in seconds, a clip's ticks 960 a quarter,
//! the same names for the numbers (I_FOLDERDEPTH...). What only a DAW has (effects, a MIDI editor,
//! items selected) it has none of; an item's loop is kept but not repeated.

mod import;
mod play;
pub mod smf;
mod song;
mod state;
mod tempo;

use std::cell::{RefCell, RefMut};
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use score_host::{Cc, Clip, Host, Item as HostItem, ItemId, Note, TempoMarker, Track as HostTrack};

pub use play::Out;
use song::{CcEv, Item, Midi, Song, Track, LIVE, TPQ};
use tempo::{Map, Marker};

/// the project's stored values, by section and key
pub(crate) type Project = BTreeMap<(String, String), Vec<u8>>;

/// numbers for the tracks, items and clips (never 0, never used twice), and lasting names
#[derive(Default)]
pub(crate) struct Ids(usize);
impl Ids {
    fn next(&mut self) -> usize { self.0 += 1; self.0 }
    fn guid(&mut self) -> String {
        // (the standard library's randomly keyed hasher)
        let r = || std::collections::hash_map::RandomState::new().build_hasher().finish();
        let (a, b) = (r(), r());
        format!("{{{:08X}-{:04X}-4{:03X}-{:04X}-{:012X}}}", a >> 32, a >> 16 & 0xFFFF, a & 0xFFF, b >> 48 & 0x3FFF | 0x8000, b & 0xFFFF_FFFF_FFFF)
    }
}

/// an undo step: its name, the project after it, what of REAPER's the edit said it keeps (every step here keeps all)
struct Step { name: String, song: Song, flags: i32 }
/// the undo steps kept
const STEPS: usize = 500;

struct Inner {
    song: Song,
    project: Project,
    settings: BTreeMap<String, String>,
    settings_file: Option<PathBuf>,
    ids: Ids,
    /// counts the changes
    rev: i64,
    /// the steps (the first: as opened) and the one the project is at; whether it changed since
    steps: Vec<Step>,
    at: usize,
    changed: bool,
    /// the change it was saved at
    saved: i64,
    path: Option<PathBuf>,
    /// what of the MIDI file is no track's
    extra: Vec<smf::Event>,
    /// a sidecar that couldn't be read, to keep a copy of before it's written over
    unread: bool,
    cursor: f64,
    player: play::Player,
    /// the MIDI played in, oldest first: its number, the message, when
    input: std::collections::VecDeque<(i64, Vec<u8>, f64)>,
    inputs: i64,
}

pub struct FileHost { s: RefCell<Inner>, began: Instant, clock: std::cell::Cell<Option<f64>>, renders: RefCell<Option<Vec<Render>>> }

/// a render asked for (render_audio's, when they're kept: keep_renders): its file, from and to (seconds), the
/// tracks heard alone (by place; none: the mix)
#[derive(Clone, Debug, PartialEq)]
pub struct Render { pub path: String, pub start: f64, pub end: f64, pub solo: Option<Vec<usize>> }

fn no_nul(v: &[u8]) -> &[u8] { &v[..v.iter().position(|&b| b == 0).unwrap_or(v.len())] }
fn text(v: Vec<u8>) -> String { String::from_utf8_lossy(&v).into_owned() }
fn id<T>(p: *mut T) -> usize { p as usize }
fn ptr(id: usize) -> *mut c_void { id as *mut c_void }
/// a value stored (as REAPER's: up to a zero byte; an empty one is none)
fn store(at: &mut song::Store, key: &str, v: &[u8]) {
    let v = no_nul(v);
    if v.is_empty() { at.remove(key); } else { at.insert(key.into(), v.to_vec()); }
}
/// `<the MIDI file>.rv`
pub fn sidecar(midi: &Path) -> PathBuf { beside(midi, ".rv") }
fn beside(midi: &Path, end: &str) -> PathBuf { let mut p = midi.as_os_str().to_owned(); p.push(end); p.into() }
/// a file written whole or not at all
fn write_file(to: &Path, b: &[u8]) -> Result<(), String> {
    let mut tmp = to.as_os_str().to_owned();
    tmp.push(".part");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, b).and_then(|_| std::fs::rename(&tmp, to)).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("{} couldn't be written: {e}", to.display())
    })
}

impl FileHost {
    fn with(song: Song, ids: Ids) -> FileHost {
        let inner = Inner {
            steps: vec![Step { name: String::new(), song: song.clone(), flags: 0 }], song, ids, project: Project::new(), settings: BTreeMap::new(),
            settings_file: None, rev: 1, at: 0, changed: false, saved: 1, path: None, extra: Vec::new(), unread: false, cursor: 0.0,
            player: play::Player::default(), input: Default::default(), inputs: 0,
        };
        FileHost { s: RefCell::new(inner), began: Instant::now(), clock: Default::default(), renders: Default::default() }
    }

    /// a new project: an instrument for each name, with `bars` empty bars of 4/4 at 120
    pub fn new(names: &[&str], bars: usize) -> FileHost {
        let mut ids = Ids::default();
        let map = Map::default();
        let len = map.time(map.measure(bars.max(1) - 1).qe);
        let tracks = names.iter().map(|n| {
            let item = Item { id: ids.next(), pos: 0.0, len, offs: 0.0, mute: false, loop_src: 0.0, clip: ids.next(), guid: ids.guid(),
                              store: Default::default(), midi: Default::default() };
            Track { id: ids.next(), guid: ids.guid(), name: n.as_bytes().to_vec(), items: vec![item], ..Track::default() }
        }).collect();
        let master = Track { id: ids.next(), guid: ids.guid(), ..Track::default() };
        FileHost::with(Song { tracks, master, map: Rc::new(map) }, ids)
    }

    /// a MIDI file's project, with what its sidecar keeps; what the user is to know of it, if anything
    pub fn open(path: &Path) -> Result<(FileHost, Option<String>), String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{} couldn't be opened: {e}", path.display()))?;
        // (the first builds' sidecars ended in .ravel: read where there's no other)
        let old = beside(path, ".ravel");
        let from = if !sidecar(path).exists() && old.exists() { old } else { sidecar(path) };
        let kept = match std::fs::read_to_string(from) {
            Ok(t) => Some(Ok(t)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => Some(Err(e.to_string())),
        };
        let (h, said) = FileHost::read(&bytes, kept)?;
        h.s.borrow_mut().path = Some(path.into());
        Ok((h, said))
    }
    /// ...from its bytes and its sidecar's text
    fn read(bytes: &[u8], kept: Option<Result<String, String>>) -> Result<(FileHost, Option<String>), String> {
        let mut ids = Ids::default();
        let mut said = None;
        let mut unread = false;
        let kept = match kept.map(|t| t.and_then(|t| state::read(&t, &mut ids))) {
            Some(Ok(k)) if k.midi == state::hash(bytes) => return Ok((FileHost::kept(k, ids), None)),
            Some(Ok(k)) => {
                said = Some("The MIDI file was changed outside Ravel: its notes and tempo are the file's now, and the score's own settings were kept.".into());
                Some(k)
            }
            Some(Err(e)) => {
                said = Some(format!("The score's own data (the .rv file beside the MIDI file) couldn't be read: {e}. Saving keeps a copy of it."));
                unread = true;
                None
            }
            None => None,
        };
        let (f, cut) = smf::read(bytes)?;
        let got = import::song(&f, &mut ids)?;
        if said.is_none() && cut { said = Some("Part of the MIDI file is damaged: what could be read of it is shown.".into()) }
        if said.is_none() && got.rounded { said = Some("The MIDI file's notes were moved to the nearest 1/960 of a quarter note.".into()) }
        let h = match kept {
            Some(k) => FileHost::kept(state::Read { song: state::merge(k.song, got.song), ..k }, ids),
            None => FileHost::with(got.song, ids),
        };
        { let mut s = h.s.borrow_mut(); s.extra = got.extra; s.unread = unread }
        Ok((h, said))
    }
    fn kept(k: state::Read, ids: Ids) -> FileHost {
        let h = FileHost::with(k.song, ids);
        { let mut s = h.s.borrow_mut(); s.project = k.project; s.extra = k.extra }
        h
    }

    /// the project whole, as text
    pub fn state(&self) -> String { let s = self.s.borrow(); state::write(&s.song, &s.project, &s.extra, "") }
    /// ...and from it
    pub fn from_state(text: &str) -> Result<FileHost, String> {
        let mut ids = Ids::default();
        state::read(text, &mut ids).map(|k| FileHost::kept(k, ids))
    }
    /// what sounds, as a MIDI file
    pub fn midi_file(&self) -> Vec<u8> { let s = self.s.borrow(); smf::write(&import::file(&s.song, &s.extra)) }

    /// saved to a MIDI file (its own from then on) and its sidecar
    pub fn save_as(&self, path: &Path) -> Result<(), String> {
        let midi = self.midi_file();
        let mut s = self.s.borrow_mut();
        let beside = sidecar(path);
        if s.unread && s.path.as_deref() == Some(path) && beside.exists() {
            let mut to = beside.as_os_str().to_owned();
            to.push(".bak");
            std::fs::copy(&beside, &to).map_err(|e| format!("a copy of {} couldn't be made: {e}", beside.display()))?;
        }
        // (the sidecar first: the MIDI file's failing leaves the old one, taken as changed outside)
        write_file(&beside, state::write(&s.song, &s.project, &s.extra, &state::hash(&midi)).as_bytes())?;
        write_file(path, &midi)?;
        (s.path, s.unread, s.saved) = (Some(path.into()), false, s.rev);
        Ok(())
    }
    /// saved where it was opened or last saved (an error with nowhere yet)
    pub fn save(&self) -> Result<(), String> {
        let path = self.path().ok_or("it has no file yet")?;
        self.save_as(&path)
    }
    pub fn path(&self) -> Option<PathBuf> { self.s.borrow().path.clone() }
    /// whether it changed since it was saved
    pub fn unsaved(&self) -> bool { let s = self.s.borrow(); s.rev != s.saved }
    /// what the editor itself wrote on opening it isn't a change of the user's
    pub fn as_saved(&self) { let mut s = self.s.borrow_mut(); s.saved = s.rev }

    /// the user's settings, kept in a file
    pub fn settings(&self, file: &Path) {
        let kept = std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let mut s = self.s.borrow_mut();
        (s.settings, s.settings_file) = (kept, Some(file.into()));
    }

    // ---- the undo ----

    pub fn undo_name(&self) -> Option<String> { let s = self.s.borrow(); (s.at > 0).then(|| s.steps[s.at].name.clone()) }
    /// the steps done, by their names, the first first
    pub fn undo_names(&self) -> Vec<String> { let s = self.s.borrow(); s.steps[1..=s.at].iter().map(|x| x.name.clone()).collect() }
    /// ...the last one's flags (REAPER's undo_end's: what a host that keeps parts would have kept)
    pub fn undo_flags(&self) -> i32 { let s = self.s.borrow(); s.steps[s.at].flags }
    pub fn redo_name(&self) -> Option<String> { let s = self.s.borrow(); s.steps.get(s.at + 1).map(|x| x.name.clone()) }
    /// the last step undone; whether there was one
    pub fn undo(&self) -> bool { let to = self.s.borrow().at.checked_sub(1); self.go_to(to) }
    pub fn redo(&self) -> bool { let to = { let s = self.s.borrow(); Some(s.at + 1).filter(|&i| i < s.steps.len()) }; self.go_to(to) }
    fn go_to(&self, step: Option<usize>) -> bool {
        let (Some(i), mut s) = (step, self.s.borrow_mut()) else { return false };
        let mut to = s.steps[i].song.clone();
        // (what's armed or soloed now stays so)
        for t in to.tracks.iter_mut().chain([&mut to.master]) {
            let now = s.song.track(t.id);
            for k in LIVE {
                match now.and_then(|n| n.values.get(k)) { Some(v) => { t.values.insert(k.into(), *v); } None => { t.values.remove(k); } }
            }
        }
        (s.song, s.at, s.changed) = (to, i, false);
        s.rev += 1;
        true
    }
    fn step(&self, name: &str, flags: i32) {
        let mut s = self.s.borrow_mut();
        if !std::mem::take(&mut s.changed) { return }
        let (at, song) = (s.at, s.song.clone());
        s.steps.truncate(at + 1);
        s.steps.push(Step { name: name.into(), song, flags });
        if s.steps.len() > STEPS { s.steps.remove(0); }
        s.at = s.steps.len() - 1;
    }

    // ---- playing ----

    /// playing from where it paused, else from the cursor
    pub fn play(&self) {
        let now = self.time();
        let s = &mut *self.s.borrow_mut();
        let from = s.player.paused.unwrap_or(s.cursor);
        s.player.start(&s.song, s.rev, now, from);
    }
    pub fn pause(&self) {
        let now = self.time();
        let s = &mut *self.s.borrow_mut();
        if !s.player.on { return }
        let at = s.player.at(now);
        s.player.stop(now);
        s.player.paused = Some(at);
    }
    /// what to send from now to `ahead` seconds on, in order: asked often while the editor is open
    pub fn pull(&self, ahead: f64) -> Vec<Out> {
        let now = self.time();
        let s = &mut *self.s.borrow_mut();
        s.player.pull(&s.song, s.rev, now, ahead)
    }
    /// a message from a MIDI keyboard, come in just now
    pub fn played(&self, msg: &[u8]) { self.played_ago(msg, 0.0) }
    /// ...`ago` seconds ago. Heard through the tracks armed and monitored that listen to keyboards, as a DAW does
    pub fn played_ago(&self, msg: &[u8], ago: f64) {
        let (at, now) = (self.time(), self.time() - ago.max(0.0));
        let mut s = self.s.borrow_mut();
        let heard: Vec<usize> = s.song.tracks.iter()
            .filter(|t| t.value("I_RECARM") > 0.0 && t.value("I_RECMON") > 0.0 && t.value("I_RECINPUT") as i64 == ALL_INPUTS)
            .map(|t| t.send.unwrap_or(t.id)).collect();
        for track in heard { s.player.send(Out { at, track, msg: msg.to_vec() }) }
        s.inputs += 1;
        let n = s.inputs;
        s.input.push_back((n, msg.to_vec(), now));
        if s.input.len() > 1024 { s.input.pop_front(); }
    }
    fn time(&self) -> f64 { self.clock.get().unwrap_or_else(|| self.began.elapsed().as_secs_f64()) }
    /// the clock set by hand (a test's; None: the real one)
    pub fn set_clock(&self, t: Option<f64>) { self.clock.set(t) }
    /// every value a clip keeps, by key (what REAPER copies into an item split off it)
    pub fn clip_values(&self, c: Clip) -> Vec<(String, Vec<u8>)> {
        self.clip(c, |_, _, i| i.store.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default()
    }
    /// renders asked for kept (and each one's file written, empty) instead of refused: there's no mixer here
    pub fn keep_renders(&self) { self.renders.borrow_mut().get_or_insert_with(Vec::new); }
    /// ...those kept so far
    pub fn renders(&self) -> Vec<Render> { self.renders.borrow().clone().unwrap_or_default() }

    // ---- what the host's functions share ----

    /// the project, to change it: counted
    fn change(&self) -> RefMut<'_, Inner> { let mut s = self.s.borrow_mut(); s.rev += 1; s.changed = true; s }
    fn item<T>(&self, of: impl Fn(&Item) -> bool, f: impl FnOnce(&Song, &Track, &Item) -> T) -> Option<T> {
        let s = self.s.borrow();
        let (t, i) = s.song.items().find(|(_, i)| of(i))?;
        Some(f(&s.song, t, i))
    }
    fn clip<T>(&self, c: Clip, f: impl FnOnce(&Song, &Track, &Item) -> T) -> Option<T> { self.item(|i| i.clip == id(c.0), f) }
    fn item_mut<T>(&self, of: impl Fn(&Item) -> bool, f: impl FnOnce(&Map, &mut Item) -> T) -> Option<T> {
        self.item(&of, |_, _, _| ())?;
        let mut s = self.change();
        let map = s.song.map.clone();
        let i = s.song.tracks.iter_mut().flat_map(|t| t.items.iter_mut()).find(|i| of(i))?;
        Some(f(&map, i))
    }
    fn midi_mut<T>(&self, c: Clip, f: impl FnOnce(&mut Midi) -> T) -> Option<T> { self.item_mut(|i| i.clip == id(c.0), |_, i| f(i.edit())) }
    fn track<T>(&self, t: HostTrack, f: impl FnOnce(&Track) -> T) -> Option<T> { self.s.borrow().song.track(id(t.0)).map(f) }
    fn map<T>(&self, f: impl FnOnce(&Map) -> T) -> Option<T> { Some(f(&self.s.borrow().song.map)) }
    fn remap(&self, f: impl FnOnce(&Map, &mut Vec<Marker>) -> bool) -> bool {
        let old = self.s.borrow().song.map.clone();
        let mut ms = old.markers.clone();
        let done = f(&old, &mut ms);
        if done { self.change().song.map = Rc::new(Map::new(ms)) }
        done
    }
}

fn to_cc(index: usize, c: &CcEv) -> Cc {
    Cc { index: index as i32, selected: c.sel, muted: c.muted, ppq: c.t as f64, chanmsg: c.kind as i32, chan: c.chan as i32, msg2: c.d1 as i32, msg3: c.d2 as i32,
         shape: c.shape as i32, tension: c.tension }
}
fn to_note(n: &song::NoteEv) -> Note {
    Note { selected: n.sel, muted: n.muted, start: n.start as f64, end: n.end as f64, chan: n.chan as i32, pitch: n.pitch as i32, vel: n.vel as i32 }
}

impl Host for FileHost {
    fn clip_get(&self, clip: Clip, key: &str) -> Option<String> { self.clip_get_bytes(clip, key).map(text) }
    fn clip_get_bytes(&self, clip: Clip, key: &str) -> Option<Vec<u8>> { self.clip(clip, |_, _, i| i.store.get(key).cloned())? }
    fn clip_set(&self, clip: Clip, key: &str, value: &str) -> bool { self.clip_set_bytes(clip, key, value.as_bytes()) }
    fn clip_set_bytes(&self, clip: Clip, key: &str, value: &[u8]) -> bool {
        self.item_mut(|i| i.clip == id(clip.0), |_, i| store(&mut i.store, key, value)).is_some()
    }
    fn clip_store(&self) -> bool { true }
    fn midi_hash(&self, clip: Clip) -> Option<String> { self.clip(clip, |_, _, i| i.midi.hashes()[0].clone()) }
    fn notes_hash(&self, clip: Clip) -> Option<String> { self.clip(clip, |_, _, i| i.midi.hashes()[1].clone()) }

    fn ccs(&self, clip: Clip) -> Vec<Cc> { self.clip(clip, |_, _, i| i.midi.ccs.iter().enumerate().map(|(k, c)| to_cc(k, c)).collect()).unwrap_or_default() }
    fn cc_insert(&self, clip: Clip, e: &Cc) -> bool {
        let (byte, kind) = (|v: i32| v.clamp(0, 127) as u8, e.chanmsg & 0xF0);
        if !(0xA0..0xF0).contains(&kind) { return false }
        let c = CcEv { t: e.ppq.round() as i64, kind: kind as u8, chan: (e.chan & 15) as u8, d1: byte(e.msg2), d2: byte(e.msg3), sel: e.selected, muted: e.muted, shape: 0, tension: 0.0 };
        self.midi_mut(clip, |m| m.ccs.push(c)).is_some()
    }
    fn cc_delete(&self, clip: Clip, index: i32) -> bool {
        self.midi_mut(clip, |m| (0..m.ccs.len() as i32).contains(&index) && { m.ccs.remove(index as usize); true }).unwrap_or(false)
    }
    fn cc_set_shape(&self, clip: Clip, index: i32, shape: i32, tension: f64) -> bool {
        self.midi_mut(clip, |m| m.ccs.get_mut(index as usize).map(|c| (c.shape, c.tension) = (shape.clamp(0, 5) as u8, tension)).is_some()).unwrap_or(false)
    }
    fn cc_sort(&self, clip: Clip) { self.midi_mut(clip, Midi::sort); }
    fn cc_move(&self, clip: Clip, index: i32, ppq: f64) -> bool {
        self.midi_mut(clip, |m| m.ccs.get_mut(index as usize).map(|c| c.t = ppq.round() as i64).is_some()).unwrap_or(false)
    }

    fn clip_track(&self, clip: Clip) -> Option<HostTrack> { self.clip(clip, |_, t, _| HostTrack(ptr(t.id))) }
    fn clip_id(&self, clip: Clip) -> Option<String> { self.clip(clip, |_, _, i| i.guid.clone()) }
    fn clip_span(&self, clip: Clip) -> Option<(f64, f64)> { self.clip(clip, |s, _, i| s.span(i)) }
    fn clip_qn(&self, clip: Clip, ppq: f64) -> Option<f64> { self.clip(clip, |s, _, i| s.zero(i) + ppq / TPQ) }
    fn clip_ppq(&self, clip: Clip, qn: f64) -> Option<f64> { self.clip(clip, |s, _, i| (qn - s.zero(i)) * TPQ) }
    fn clip_muted(&self, clip: Clip) -> bool { self.clip(clip, |_, _, i| i.mute).unwrap_or(false) }
    fn clip_value(&self, clip: Clip, key: &str) -> Option<f64> {
        self.clip(clip, |s, _, i| match key {
            "D_STARTOFFS" => { let q = s.map.qn(i.pos); s.map.time(q) - s.map.time(q - i.offs) }
            "D_PLAYRATE" => 1.0,
            _ => 0.0,
        })
    }
    fn clip_value_set(&self, clip: Clip, key: &str, value: f64) -> bool {
        key == "D_STARTOFFS" && self.item_mut(|i| i.clip == id(clip.0), |m, i| i.offs = m.qn(i.pos) - m.qn(i.pos - value)).is_some()
    }

    fn notes(&self, clip: Clip) -> Vec<Note> { self.clip(clip, |_, _, i| i.midi.notes.iter().map(to_note).collect()).unwrap_or_default() }
    fn note(&self, clip: Clip, index: i32) -> Option<Note> { self.clip(clip, |_, _, i| i.midi.notes.get(usize::try_from(index).ok()?).map(to_note))? }
    fn selected_notes(&self, clip: Clip) -> Option<Vec<i32>> {
        self.clip(clip, |_, _, i| i.midi.notes.iter().enumerate().filter(|n| n.1.sel).map(|n| n.0 as i32).collect())
    }
    fn note_select(&self, clip: Clip, index: i32, sel: bool) -> bool {
        self.midi_mut(clip, |m| m.notes.get_mut(index as usize).map(|n| n.sel = sel).is_some()).unwrap_or(false)
    }
    fn select_all(&self, clip: Clip, sel: bool) {
        self.midi_mut(clip, |m| {
            for n in &mut m.notes { n.sel = sel }
            for c in &mut m.ccs { c.sel = sel }
            for x in &mut m.texts { x.flag = x.flag & !1 | sel as u8 }
        });
    }
    fn midi_raw(&self, clip: Clip) -> Option<Vec<u8>> { self.clip(clip, |s, _, i| i.midi.raw(s.end_tick(i))) }
    fn set_midi_raw(&self, clip: Clip, raw: &[u8]) -> bool {
        let Some(mut new) = Midi::from_raw(raw) else { return false };
        self.midi_mut(clip, |m| {
            // (the raw events have no room for a Bézier curve's tension: kept by the CC it's of)
            for c in new.ccs.iter_mut().filter(|c| c.shape == 5) {
                if let Some(was) = m.ccs.iter().find(|w| (w.t, w.kind, w.chan, w.d1, w.shape) == (c.t, c.kind, c.chan, c.d1, 5)) { c.tension = was.tension }
            }
            *m = new;
        }).is_some()
    }

    fn track_get(&self, track: HostTrack, key: &str) -> Option<String> { self.track_get_bytes(track, key).map(text) }
    fn track_get_bytes(&self, track: HostTrack, key: &str) -> Option<Vec<u8>> { self.track(track, |t| t.store.get(key).cloned())? }
    fn track_set(&self, track: HostTrack, key: &str, value: &str) -> bool { self.track_set_bytes(track, key, value.as_bytes()) }
    fn track_set_bytes(&self, track: HostTrack, key: &str, value: &[u8]) -> bool {
        self.track_valid(track) && self.change().song.track_mut(id(track.0)).map(|t| store(&mut t.store, key, value)).is_some()
    }
    fn master_track(&self) -> Option<HostTrack> { Some(HostTrack(ptr(self.s.borrow().song.master.id))) }
    fn track_clips(&self, track: HostTrack) -> Vec<Clip> { self.track_items(track).into_iter().map(|e| e.1).collect() }
    fn track_items(&self, track: HostTrack) -> Vec<(i32, Clip)> {
        self.track(track, |t| t.items.iter().enumerate().map(|(k, i)| (k as i32, Clip(ptr(i.clip)))).collect()).unwrap_or_default()
    }
    fn items(&self, track: HostTrack) -> Option<Vec<HostItem>> {
        self.track(track, |t| t.items.iter().map(|i| HostItem { id: ItemId(ptr(i.id)), pos: i.pos, len: i.len, mute: i.mute as i32 as f64, loop_src: i.loop_src,
                                                                take: Some((Clip(ptr(i.clip)), true)) }).collect())
    }
    fn track_count(&self) -> Option<i32> { Some(self.s.borrow().song.tracks.len() as i32) }
    fn render_audio(&self, path: &str, start: f64, end: f64, solo: Option<&[HostTrack]>) -> bool {
        if self.renders.borrow().is_none() || std::fs::write(path, b"").is_err() { return false }
        let place = |t: &HostTrack| self.s.borrow().song.tracks.iter().position(|x| HostTrack(ptr(x.id)) == *t);
        let solo = solo.map(|l| l.iter().filter_map(place).collect());
        self.renders.borrow_mut().as_mut().is_some_and(|r| { r.push(Render { path: path.into(), start, end, solo }); true })
    }
    fn track_at(&self, i: i32) -> Option<HostTrack> { self.s.borrow().song.tracks.get(usize::try_from(i).ok()?).map(|t| HostTrack(ptr(t.id))) }
    fn track_valid(&self, track: HostTrack) -> bool { self.track(track, |_| ()).is_some() }
    fn track_parent(&self, track: HostTrack) -> Option<HostTrack> {
        let s = self.s.borrow();
        let mut open: Vec<usize> = Vec::new();
        for t in &s.song.tracks {
            if t.id == id(track.0) { return open.last().map(|&p| HostTrack(ptr(p))) }
            let d = t.value("I_FOLDERDEPTH");
            if d >= 1.0 { open.push(t.id) } else { open.truncate(open.len().saturating_sub(-d as usize)) }
        }
        None
    }
    fn track_name(&self, track: HostTrack) -> Option<String> { self.track_name_bytes(track).map(text) }
    fn track_name_bytes(&self, track: HostTrack) -> Option<Vec<u8>> {
        let s = self.s.borrow();
        if s.song.master.id == id(track.0) { return Some(b"MASTER".to_vec()) }
        let (k, t) = s.song.tracks.iter().enumerate().find(|(_, t)| t.id == id(track.0))?;
        Some(if t.name.is_empty() { format!("Track {}", k + 1).into_bytes() } else { t.name.clone() })
    }
    fn track_name_set(&self, track: HostTrack, name: &[u8]) -> bool {
        self.track_valid(track) && self.change().song.track_mut(id(track.0)).map(|t| t.name = no_nul(name).to_vec()).is_some()
    }
    fn track_guid(&self, track: HostTrack) -> Option<String> { self.track(track, |t| t.guid.clone()) }
    fn track_value(&self, track: HostTrack, key: &str) -> Option<f64> {
        if key == "IP_TRACKNUMBER" {
            let s = self.s.borrow();
            return Some(s.song.tracks.iter().position(|t| t.id == id(track.0)).map_or(-1.0, |k| k as f64 + 1.0))
        }
        self.track(track, |t| t.value(key))
    }
    fn track_value_set(&self, track: HostTrack, key: &str, value: f64) -> bool {
        if !self.track_valid(track) { return false }
        // (armed or soloed: nothing of the project's changes; what plays does)
        let mut s = if LIVE.contains(&key) { self.s.borrow_mut() } else { self.change() };
        if key == "I_SOLO" { s.player.relist() }
        s.song.track_mut(id(track.0)).map(|t| t.values.insert(key.into(), value)).is_some()
    }
    fn track_insert(&self, i: i32) -> Option<HostTrack> {
        let mut s = self.change();
        let t = Track { id: s.ids.next(), guid: s.ids.guid(), ..Track::default() };
        let (n, at) = (t.id, (i.max(0) as usize).min(s.song.tracks.len()));
        s.song.tracks.insert(at, t);
        Some(HostTrack(ptr(n)))
    }
    fn midi_send(&self, from: HostTrack, to: HostTrack) -> bool {
        from != to && self.track_valid(to) && self.track_valid(from) && self.change().song.track_mut(id(from.0)).map(|t| t.send = Some(id(to.0))).is_some()
    }
    fn track_fx(&self, _: HostTrack) -> Option<Vec<String>> { Some(Vec::new()) }
    fn track_instrument(&self, _: HostTrack) -> Option<i32> { Some(-1) }

    fn item_value(&self, item: ItemId, key: &str) -> Option<f64> {
        self.item(|i| i.id == id(item.0), |_, _, i| match key {
            "D_POSITION" => i.pos, "D_LENGTH" => i.len, "B_MUTE" => i.mute as i32 as f64, "B_LOOPSRC" => i.loop_src, _ => 0.0,
        })
    }
    fn item_set(&self, item: ItemId, key: &str, v: f64) -> bool {
        self.item_mut(|i| i.id == id(item.0), |_, i| match key {
            "D_POSITION" => { i.pos = v; true }
            "D_LENGTH" => { i.len = v; true }
            "B_MUTE" => { i.mute = v >= 0.5; true }
            "B_LOOPSRC" => { i.loop_src = v; true }
            _ => false,
        }).unwrap_or(false)
    }
    fn item_extents(&self, item: ItemId, qs: f64, qe: f64) -> bool {
        self.item_mut(|i| i.id == id(item.0), |m, i| {
            i.offs += qs - m.qn(i.pos);                          // (its MIDI stays where it is)
            i.pos = m.time(qs);
            i.len = m.time(qe) - i.pos;
        }).is_some()
    }
    fn item_take(&self, item: ItemId) -> Option<(Clip, bool)> { self.item(|i| i.id == id(item.0), |_, _, i| (Clip(ptr(i.clip)), true)) }
    fn selected_items(&self) -> Option<Vec<ItemId>> { Some(Vec::new()) }
    fn midi_item_new(&self, track: HostTrack, start: f64, end: f64) -> Option<(ItemId, Clip)> {
        if !self.track_valid(track) { return None }
        let mut s = self.change();
        let i = Item { id: s.ids.next(), pos: start, len: end - start, offs: 0.0, mute: false, loop_src: 0.0, clip: s.ids.next(), guid: s.ids.guid(),
                       store: Default::default(), midi: Default::default() };
        let made = (ItemId(ptr(i.id)), Clip(ptr(i.clip)));
        let items = &mut s.song.track_mut(id(track.0))?.items;
        items.push(i);
        items.sort_by(|a, b| a.pos.total_cmp(&b.pos));
        Some(made)
    }
    /// (an item across that time is parted there, each half with what was stored with it: the second's MIDI
    /// keeps its ticks, its start offset making up for what is gone)
    fn insert_time(&self, time: f64, len: f64) -> bool {
        const NEAR: f64 = 1e-9;
        if !(time >= 0.0 && len > 0.0) { return false }
        let s = &mut *self.change();
        let map = s.song.map.clone();
        let q = map.qn(time);
        for t in &mut s.song.tracks {
            let mut parted = Vec::new();
            for i in &mut t.items {
                if i.pos >= time - NEAR { i.pos += len; continue }
                if i.pos + i.len <= time + NEAR { continue }
                let zero = map.qn(i.pos) - i.offs;
                let cut = ((q - zero) * TPQ).round() as i64;
                let mut second = Item { id: s.ids.next(), clip: s.ids.next(), guid: s.ids.guid(), pos: time + len, len: i.pos + i.len - time, offs: q - zero, ..i.clone() };
                i.len = time - i.pos;
                let m = i.edit();
                m.notes.retain(|n| n.start < cut);
                for n in &mut m.notes { n.end = n.end.min(cut) }
                m.ccs.retain(|c| c.t < cut);
                m.texts.retain(|x| x.t < cut);
                let m = second.edit();
                m.notes.retain(|n| n.start >= cut);
                m.ccs.retain(|c| c.t >= cut);
                m.texts.retain(|x| x.t >= cut);
                parted.push(second);
            }
            t.items.extend(parted);
            t.items.sort_by(|a, b| a.pos.total_cmp(&b.pos));
        }
        let mut ms = map.markers.clone();
        for m in ms.iter_mut().filter(|m| m.time >= time - NEAR && m.time > NEAR) { m.time += len }
        s.song.map = Rc::new(Map::new(ms));
        true
    }

    fn measure(&self, i: i32) -> Option<(f64, f64, i32, i32)> { let i = usize::try_from(i).ok()?; self.map(|m| { let x = m.measure(i); (x.qs, x.qe, x.num, x.den) }) }
    fn qn_measure(&self, q: f64) -> Option<(i32, f64, f64)> { self.map(|m| { let (i, x) = m.measure_at(q); (i as i32 + 1, x.qs, x.qe) }) }
    fn measure_tempo(&self, i: i32) -> Option<f64> { let i = usize::try_from(i).ok()?; self.map(|m| m.bpm(m.measure(i).qs)) }
    fn time_qn(&self, t: f64) -> Option<f64> { self.map(|m| m.qn(t)) }
    fn qn_time(&self, q: f64) -> Option<f64> { self.map(|m| m.time(q)) }
    fn tempo_markers(&self) -> Option<Vec<(f64, bool)>> { self.map(|m| m.markers.iter().map(|m| (m.time, m.lin)).collect()) }
    fn tempo_count(&self) -> Option<i32> { self.map(|m| m.markers.len() as i32) }
    fn tempo_marker(&self, i: i32) -> Option<TempoMarker> {
        self.map(|map| {
            let i = usize::try_from(i).ok()?;
            let (m, q) = (map.markers.get(i)?, map.marker_qn(i)?);
            let (k, at) = map.measure_at(q);
            Some(TempoMarker { time: m.time, measure: k as i32, beat: q - at.qs, bpm: m.bpm, num: m.num, den: m.den, lin: m.lin })
        })?
    }
    fn tempo_map(&self) -> Option<(f64, i32, Vec<[f64; 7]>)> {
        let all = (0..self.tempo_count()?).filter_map(|i| self.tempo_marker(i));
        let all = all.map(|m| [m.time, m.measure as f64, m.beat, m.bpm, m.num as f64, m.den as f64, m.lin as i32 as f64]).collect();
        Some((self.measure_tempo(0)?, self.measure(0)?.2, all))
    }
    fn tempo_set(&self, i: i32, time: f64, measure: i32, beat: f64, bpm: f64, num: i32, den: i32, lin: bool) -> bool {
        if !(bpm > 0.0 && bpm.is_finite() && time.is_finite()) { return false }
        self.remap(|map, ms| {
            let time = if time >= 0.0 { time } else {
                let Ok(k) = usize::try_from(measure) else { return false };
                map.time(map.measure(k).qs + beat.max(0.0))
            };
            let (num, den) = if num > 0 && den > 0 { (num, den) } else { (0, 0) };
            let m = Marker { time, bpm, num, den, lin, flag: None };
            match usize::try_from(i) {
                Ok(i) if i < ms.len() => ms[i] = m,
                Ok(_) => return false,
                Err(_) => ms.push(m),
            }
            true
        })
    }
    fn tempo_delete(&self, i: i32) -> bool { self.remap(|_, ms| usize::try_from(i).is_ok_and(|i| i < ms.len() && { ms.remove(i); true })) }
    fn tempo_find(&self, time: f64) -> Option<i32> { self.map(|m| m.markers.partition_point(|m| m.time <= time) as i32 - 1) }
    fn tempo_flag(&self, i: i32, set: Option<i32>) -> Option<i32> {
        let k = usize::try_from(i).ok()?;
        if let Some(f) = set { return self.remap(|_, ms| ms.get_mut(k).map(|m| m.flag = Some(f)).is_some()).then_some(f) }
        self.map(|m| m.markers.get(k).map(|m| m.flag.unwrap_or((m.num > 0) as i32)))?
    }

    fn project_get(&self, section: &str, key: &str) -> Option<String> { self.project_get_bytes(section, key).map(text) }
    fn project_get_bytes(&self, section: &str, key: &str) -> Option<Vec<u8>> { self.s.borrow().project.get(&(section.into(), key.into())).cloned() }
    fn project_set_bytes(&self, section: &str, key: &str, value: &[u8]) -> bool {
        let (mut s, k, v) = (self.s.borrow_mut(), (section.to_string(), key.to_string()), no_nul(value));
        s.rev += 1;                                              // (not a step's: undo.rs mirrors what is on the master track)
        if v.is_empty() { s.project.remove(&k); } else { s.project.insert(k, v.to_vec()); }
        true
    }
    fn project_dirty(&self) { self.s.borrow_mut().rev += 1 }
    fn setting_get(&self, section: &str, key: &str) -> Option<String> { self.s.borrow().settings.get(&format!("{section}/{key}")).filter(|v| !v.is_empty()).cloned() }
    fn setting_set(&self, section: &str, key: &str, value: &str) -> bool {
        let mut s = self.s.borrow_mut();
        if s.settings.insert(format!("{section}/{key}"), value.into()).as_deref() == Some(value) { return true }
        match (&s.settings_file, serde_json::to_string_pretty(&s.settings)) { (Some(f), Ok(t)) => write_file(f, t.as_bytes()).is_ok(), _ => true }
    }

    fn now(&self) -> Option<f64> { Some(self.time()) }
    fn play_state(&self) -> Option<i32> { let s = self.s.borrow(); Some(s.player.on as i32 | (s.player.paused.is_some() as i32) << 1) }
    fn edit_cursor(&self) -> Option<f64> { Some(self.s.borrow().cursor) }
    fn play_cursor(&self) -> Option<f64> {
        let (now, s) = (self.time(), self.s.borrow());
        Some(if s.player.on { s.player.at(now) } else { s.player.paused.unwrap_or(s.cursor) })
    }
    fn set_edit_cursor(&self, t: f64, _view: bool, play: bool) {
        let now = self.time();
        let mut s = self.s.borrow_mut();
        s.cursor = t.max(0.0);
        let to = s.cursor;
        if play && s.player.on { s.player.goto_now(now, to) }
    }
    fn play_on_from(&self, t: f64, at_end: bool) -> bool {
        let now = self.time();
        let s = &mut *self.s.borrow_mut();
        if !s.player.on { return false }
        if !at_end { s.player.goto_now(now, t); return true }
        let bar = s.song.map.measure_at(s.song.map.qn(s.player.at(now)) + 1e-9).1;
        s.player.go_on_from(s.song.map.time(bar.qe), t);
        true
    }
    fn play_on_done(&self) { self.s.borrow_mut().player.no_jump() }
    fn stop(&self) { let now = self.time(); self.s.borrow_mut().player.stop(now) }
    /// (to the tracks armed)
    fn midi_out(&self, a: i32, b: i32, c: i32) -> bool {
        let (at, s) = (self.time(), &mut *self.s.borrow_mut());
        let mut msg = vec![a as u8, b as u8 & 0x7F, c as u8 & 0x7F];
        msg.truncate(1 + smf::data_len(a as u8));
        let armed: Vec<usize> = s.song.tracks.iter().filter(|t| t.value("I_RECARM") > 0.0).map(|t| t.send.unwrap_or(t.id)).collect();
        for track in armed { s.player.send(Out { at, track, msg: msg.clone() }) }
        true
    }
    fn midi_in(&self, i: i32) -> Option<(i64, Vec<u8>, i64)> {
        let (now, s) = (self.time(), self.s.borrow());
        let Some((n, msg, at)) = usize::try_from(i).ok().and_then(|i| s.input.iter().rev().nth(i)) else { return Some((0, Vec::new(), 0)) };
        Some((*n, msg.clone(), ((at - now) * RATE).round() as i64))
    }
    fn sample_rate(&self) -> Option<f64> { Some(RATE) }

    fn undo_end(&self, name: &str, flags: i32) { self.step(name, flags) }
    fn undo_point(&self, name: &str, flags: i32) { self.step(name, flags) }
    fn change_count(&self) -> Option<i64> { Some(self.s.borrow().rev) }
}
/// what the input's times are counted in, a second
const RATE: f64 = 48000.0;
/// a track's input (I_RECINPUT): every MIDI input, every channel
const ALL_INPUTS: i64 = 4096 + (63 << 5);

#[cfg(test)]
mod tests;
