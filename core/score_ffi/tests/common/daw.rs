//! The host the tests' editor runs on: a FileHost, with what REAPER has besides that the editor reads (the items
//! selected in REAPER, a track's effects and its instrument among them) and the MIDI its frames read, counted.
use std::cell::RefCell;
use std::collections::HashMap;

use file_host::FileHost;
use score_host::{Cc, Clip, Host, Item as HostItem, ItemId, Note, TempoMarker, Track as HostTrack};

/// an effect on a track: its name as REAPER lists it, its parameters' values
#[derive(Clone, Debug, Default)]
pub struct Fx { pub name: String, pub params: Vec<f64> }
pub fn fx(name: &str, params: &[f64]) -> Fx { Fx { name: name.into(), params: params.to_vec() } }

pub struct Daw {
    pub file: &'static FileHost,
    /// the items selected in REAPER, in order
    pub selected: RefCell<Vec<ItemId>>,
    /// each track's effects, and the one that's its instrument (TrackFX_GetInstrument), by its GUID
    pub fx: RefCell<HashMap<String, Vec<Fx>>>,
    pub instrument: RefCell<HashMap<String, i32>>,
    /// the tracks whose notes were read since this was emptied, in the order first read (None: not counted)
    pub read: RefCell<Option<Vec<HostTrack>>>,
    /// REAPER making no send from a track to another
    pub no_sends: std::cell::Cell<bool>,
    /// the take open in REAPER's MIDI editor
    pub editor: std::cell::Cell<Option<Clip>>,
    /// items taken out of the project (glued into another), as REAPER no longer lists them
    pub gone: RefCell<Vec<Clip>>,
    /// how many times a take's data was read
    pub gets: std::cell::Cell<usize>,
}
impl Daw {
    /// a project on its host with REAPER's extras, put in for the core's own calls with no editor open
    pub fn bare(p: &super::Project) -> &'static Daw {
        score_ffi::ScoreCore_Reset();
        let d: &'static Daw = Box::leak(Box::new(Daw::new(Box::leak(Box::new(p.host())))));
        score_ffi::install_any(Some(d));
        d
    }
    pub fn new(file: &'static FileHost) -> Daw {
        Daw { file, selected: Default::default(), fx: Default::default(), instrument: Default::default(), read: Default::default(), no_sends: Default::default(), editor: Default::default(), gone: Default::default(), gets: Default::default() }
    }
    /// an item taken out of the project
    pub fn remove(&self, clip: Clip) { self.gone.borrow_mut().push(clip); self.file.clip_set(clip, "ScoreEditor.gone", "1"); }
    fn here(&self, clip: Clip) -> bool { !self.gone.borrow().contains(&clip) }
    fn guid(&self, t: HostTrack) -> String { self.file.track_guid(t).unwrap_or_default() }
    fn reads(&self, clip: Clip) {
        if let (Some(l), Some(t)) = (self.read.borrow_mut().as_mut(), self.file.clip_track(clip)) { if !l.contains(&t) { l.push(t) } }
    }
}

impl Host for Daw {
    fn selected_items(&self) -> Option<Vec<ItemId>> { Some(self.selected.borrow().clone()) }
    fn track_fx(&self, track: HostTrack) -> Option<Vec<String>> { Some(self.fx.borrow().get(&self.guid(track)).map_or(vec![], |l| l.iter().map(|f| f.name.clone()).collect())) }
    fn track_fx_param(&self, track: HostTrack, fx: i32, param: i32) -> Option<f64> {
        self.fx.borrow().get(&self.guid(track))?.get(usize::try_from(fx).ok()?)?.params.get(usize::try_from(param).ok()?).copied()
    }
    fn track_instrument(&self, track: HostTrack) -> Option<i32> { Some(self.instrument.borrow().get(&self.guid(track)).copied().unwrap_or(-1)) }
    fn notes(&self, clip: Clip) -> Vec<Note> { self.reads(clip); self.file.notes(clip) }
    fn midi_raw(&self, clip: Clip) -> Option<Vec<u8>> { self.reads(clip); self.file.midi_raw(clip) }
    fn midi_send(&self, from: HostTrack, to: HostTrack) -> bool { !self.no_sends.get() && self.file.midi_send(from, to) }
    fn editor_clip(&self) -> Option<Clip> { self.editor.get() }
    fn track_clips(&self, track: HostTrack) -> Vec<Clip> { self.file.track_clips(track).into_iter().filter(|c| self.here(*c)).collect() }
    fn track_items(&self, track: HostTrack) -> Vec<(i32, Clip)> { self.file.track_items(track).into_iter().filter(|c| self.here(c.1)).collect() }
    fn items(&self, track: HostTrack) -> Option<Vec<HostItem>> { Some(self.file.items(track)?.into_iter().filter(|i| i.take.is_none_or(|t| self.here(t.0))).collect()) }

    // (the rest: the file's)
    fn clip_get(&self, clip: Clip, key: &str) -> Option<String> { self.gets.set(self.gets.get() + 1); self.file.clip_get(clip, key) }
    fn clip_get_bytes(&self, clip: Clip, key: &str) -> Option<Vec<u8>> { self.gets.set(self.gets.get() + 1); self.file.clip_get_bytes(clip, key) }
    fn clip_set(&self, clip: Clip, key: &str, value: &str) -> bool { self.file.clip_set(clip, key, value) }
    fn clip_set_bytes(&self, clip: Clip, key: &str, value: &[u8]) -> bool { self.file.clip_set_bytes(clip, key, value) }
    fn clip_store(&self) -> bool { self.file.clip_store() }
    fn midi_hash(&self, clip: Clip) -> Option<String> { self.file.midi_hash(clip) }
    fn notes_hash(&self, clip: Clip) -> Option<String> { self.file.notes_hash(clip) }
    fn ccs(&self, clip: Clip) -> Vec<Cc> { self.file.ccs(clip) }
    fn cc_insert(&self, clip: Clip, e: &Cc) -> bool { self.file.cc_insert(clip, e) }
    fn cc_delete(&self, clip: Clip, index: i32) -> bool { self.file.cc_delete(clip, index) }
    fn cc_set_shape(&self, clip: Clip, index: i32, shape: i32, tension: f64) -> bool { self.file.cc_set_shape(clip, index, shape, tension) }
    fn cc_sort(&self, clip: Clip) { self.file.cc_sort(clip) }
    fn cc_move(&self, clip: Clip, index: i32, ppq: f64) -> bool { self.file.cc_move(clip, index, ppq) }
    fn clip_track(&self, clip: Clip) -> Option<HostTrack> { self.file.clip_track(clip) }
    fn clip_id(&self, clip: Clip) -> Option<String> { self.file.clip_id(clip) }
    fn clip_span(&self, clip: Clip) -> Option<(f64, f64)> { self.file.clip_span(clip) }
    fn clip_qn(&self, clip: Clip, ppq: f64) -> Option<f64> { self.file.clip_qn(clip, ppq) }
    fn clip_ppq(&self, clip: Clip, qn: f64) -> Option<f64> { self.file.clip_ppq(clip, qn) }
    fn clip_muted(&self, clip: Clip) -> bool { self.file.clip_muted(clip) }
    fn clip_value(&self, clip: Clip, key: &str) -> Option<f64> { self.file.clip_value(clip, key) }
    fn clip_value_set(&self, clip: Clip, key: &str, value: f64) -> bool { self.file.clip_value_set(clip, key, value) }
    fn note(&self, clip: Clip, index: i32) -> Option<Note> { self.reads(clip); self.file.note(clip, index) }
    fn selected_notes(&self, clip: Clip) -> Option<Vec<i32>> { self.file.selected_notes(clip) }
    fn note_select(&self, clip: Clip, index: i32, sel: bool) -> bool { self.file.note_select(clip, index, sel) }
    fn select_all(&self, clip: Clip, sel: bool) { self.file.select_all(clip, sel) }
    fn set_midi_raw(&self, clip: Clip, raw: &[u8]) -> bool { self.file.set_midi_raw(clip, raw) }
    fn track_get(&self, track: HostTrack, key: &str) -> Option<String> { self.file.track_get(track, key) }
    fn track_get_bytes(&self, track: HostTrack, key: &str) -> Option<Vec<u8>> { self.file.track_get_bytes(track, key) }
    fn track_set(&self, track: HostTrack, key: &str, value: &str) -> bool { self.file.track_set(track, key, value) }
    fn track_set_bytes(&self, track: HostTrack, key: &str, value: &[u8]) -> bool { self.file.track_set_bytes(track, key, value) }
    fn master_track(&self) -> Option<HostTrack> { self.file.master_track() }
    fn track_count(&self) -> Option<i32> { self.file.track_count() }
    fn track_at(&self, i: i32) -> Option<HostTrack> { self.file.track_at(i) }
    fn render_audio(&self, path: &str, start: f64, end: f64, solo: Option<&[HostTrack]>) -> bool { self.file.render_audio(path, start, end, solo) }
    fn track_valid(&self, track: HostTrack) -> bool { self.file.track_valid(track) }
    fn track_parent(&self, track: HostTrack) -> Option<HostTrack> { self.file.track_parent(track) }
    fn track_name(&self, track: HostTrack) -> Option<String> { self.file.track_name(track) }
    fn track_name_bytes(&self, track: HostTrack) -> Option<Vec<u8>> { self.file.track_name_bytes(track) }
    fn track_name_set(&self, track: HostTrack, name: &[u8]) -> bool { self.file.track_name_set(track, name) }
    fn track_guid(&self, track: HostTrack) -> Option<String> { self.file.track_guid(track) }
    fn track_value(&self, track: HostTrack, key: &str) -> Option<f64> { self.file.track_value(track, key) }
    fn track_value_set(&self, track: HostTrack, key: &str, value: f64) -> bool { self.file.track_value_set(track, key, value) }
    fn track_insert(&self, i: i32) -> Option<HostTrack> { self.file.track_insert(i) }
    fn item_value(&self, item: ItemId, key: &str) -> Option<f64> { self.file.item_value(item, key) }
    fn item_set(&self, item: ItemId, key: &str, v: f64) -> bool { self.file.item_set(item, key, v) }
    fn item_extents(&self, item: ItemId, qs: f64, qe: f64) -> bool { self.file.item_extents(item, qs, qe) }
    fn item_take(&self, item: ItemId) -> Option<(Clip, bool)> { self.file.item_take(item) }
    fn midi_item_new(&self, track: HostTrack, start: f64, end: f64) -> Option<(ItemId, Clip)> { self.file.midi_item_new(track, start, end) }
    fn insert_time(&self, time: f64, len: f64) -> bool { self.file.insert_time(time, len) }
    fn measure(&self, i: i32) -> Option<(f64, f64, i32, i32)> { self.file.measure(i) }
    fn qn_measure(&self, q: f64) -> Option<(i32, f64, f64)> { self.file.qn_measure(q) }
    fn measure_tempo(&self, i: i32) -> Option<f64> { self.file.measure_tempo(i) }
    fn time_qn(&self, t: f64) -> Option<f64> { self.file.time_qn(t) }
    fn qn_time(&self, q: f64) -> Option<f64> { self.file.qn_time(q) }
    fn tempo_markers(&self) -> Option<Vec<(f64, bool)>> { self.file.tempo_markers() }
    fn tempo_count(&self) -> Option<i32> { self.file.tempo_count() }
    fn tempo_marker(&self, i: i32) -> Option<TempoMarker> { self.file.tempo_marker(i) }
    fn tempo_map(&self) -> Option<(f64, i32, Vec<[f64; 7]>)> { self.file.tempo_map() }
    fn tempo_set(&self, i: i32, time: f64, measure: i32, beat: f64, bpm: f64, num: i32, den: i32, lin: bool) -> bool { self.file.tempo_set(i, time, measure, beat, bpm, num, den, lin) }
    fn tempo_delete(&self, i: i32) -> bool { self.file.tempo_delete(i) }
    fn tempo_find(&self, time: f64) -> Option<i32> { self.file.tempo_find(time) }
    fn tempo_flag(&self, i: i32, set: Option<i32>) -> Option<i32> { self.file.tempo_flag(i, set) }
    fn project_get(&self, section: &str, key: &str) -> Option<String> { self.file.project_get(section, key) }
    fn project_get_bytes(&self, section: &str, key: &str) -> Option<Vec<u8>> { self.file.project_get_bytes(section, key) }
    fn project_set_bytes(&self, section: &str, key: &str, value: &[u8]) -> bool { self.file.project_set_bytes(section, key, value) }
    fn project_dirty(&self) { self.file.project_dirty() }
    fn setting_get(&self, section: &str, key: &str) -> Option<String> { self.file.setting_get(section, key) }
    fn setting_set(&self, section: &str, key: &str, value: &str) -> bool { self.file.setting_set(section, key, value) }
    fn now(&self) -> Option<f64> { self.file.now() }
    fn play_state(&self) -> Option<i32> { self.file.play_state() }
    fn edit_cursor(&self) -> Option<f64> { self.file.edit_cursor() }
    fn play_cursor(&self) -> Option<f64> { self.file.play_cursor() }
    fn set_edit_cursor(&self, t: f64, _view: bool, play: bool) { self.file.set_edit_cursor(t, _view, play) }
    fn play_on_from(&self, t: f64, at_end: bool) -> bool { self.file.play_on_from(t, at_end) }
    fn play_on_done(&self) { self.file.play_on_done() }
    fn stop(&self) { self.file.stop() }
    fn midi_out(&self, a: i32, b: i32, c: i32) -> bool { self.file.midi_out(a, b, c) }
    fn midi_in(&self, i: i32) -> Option<(i64, Vec<u8>, i64)> { self.file.midi_in(i) }
    fn sample_rate(&self) -> Option<f64> { self.file.sample_rate() }
    fn undo_end(&self, name: &str, flags: i32) { self.file.undo_end(name, flags) }
    fn undo_point(&self, name: &str, flags: i32) { self.file.undo_point(name, flags) }
    fn change_count(&self) -> Option<i64> { self.file.change_count() }
}
