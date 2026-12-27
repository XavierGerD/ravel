//! The DAW behind a trait (docs/HOSTS.md, phase 2): the core calls `Host`, never a DAW's functions
//! themselves. Each DAW's own version lives with it, under hosts/ (REAPER's: hosts/reaper/reaper_host).

use std::ffi::c_void;

/// a clip (REAPER: an item's take, `MediaItem_Take*`), as the host knows it
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Clip(pub *mut c_void);

/// a track (REAPER: `MediaTrack*`), as the host knows it
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Track(pub *mut c_void);

/// a media item (REAPER: `MediaItem*`), as the host knows it
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ItemId(pub *mut c_void);

/// a tempo / time signature marker (REAPER: `GetTempoTimeSigMarker`)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TempoMarker {
    /// where it is, in seconds
    pub time: f64,
    pub measure: i32,
    pub beat: f64,
    /// its tempo, in its beats a minute (REAPER's beat basis: a quarter unless set otherwise)
    pub bpm: f64,
    /// its time signature (0: none set there)
    pub num: i32,
    pub den: i32,
    /// whether the tempo changes gradually from it to the next
    pub lin: bool,
}

/// a note of a clip (REAPER: `MIDI_GetNote`)
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub selected: bool,
    pub muted: bool,
    /// in the clip's ticks
    pub start: f64,
    pub end: f64,
    pub chan: i32,
    pub pitch: i32,
    pub vel: i32,
}

/// a CC-type MIDI event of a clip (REAPER: `MIDI_GetCC` and `MIDI_GetCCShape`)
#[derive(Clone, Debug, PartialEq)]
pub struct Cc {
    /// its place among the clip's CC events
    pub index: i32,
    pub selected: bool,
    pub muted: bool,
    /// in the clip's ticks
    pub ppq: f64,
    /// the message's kind (0xB0 a controller, 0xE0 pitch bend...)
    pub chanmsg: i32,
    /// 0-15
    pub chan: i32,
    pub msg2: i32,
    pub msg3: i32,
    /// REAPER's CC shape (0 square, 1 linear, ... 5 Bézier)
    pub shape: i32,
    /// a Bézier shape's tension (-1 to 1)
    pub tension: f64,
}

/// what the editor needs of the DAW
pub trait Host {
    /// a clip's stored value by key (REAPER: the take's P_EXT:<key>); None when there's none
    fn clip_get(&self, clip: Clip, key: &str) -> Option<String>;
    /// a clip's stored value as its bytes (clip_get's, not made into text: what isn't UTF-8 kept)
    fn clip_get_bytes(&self, clip: Clip, key: &str) -> Option<Vec<u8>> { self.clip_get(clip, key).map(String::into_bytes) }
    /// a track's stored value as its bytes (track_get's, not made into text)
    fn track_get_bytes(&self, track: Track, key: &str) -> Option<Vec<u8>> { self.track_get(track, key).map(String::into_bytes) }
    /// a clip's stored value set; whether it was
    fn clip_set(&self, clip: Clip, key: &str, value: &str) -> bool;
    /// a clip's stored value written, its bytes as they are (up to a zero byte)
    fn clip_set_bytes(&self, clip: Clip, key: &str, value: &[u8]) -> bool { self.clip_set(clip, key, &String::from_utf8_lossy(value)) }
    /// a text that changes only when the clip's MIDI does (notes, CCs and the rest)
    fn midi_hash(&self, clip: Clip) -> Option<String>;
    /// the clip's CC-type events, in their order
    fn ccs(&self, clip: Clip) -> Vec<Cc>;
    /// a CC-type event added (its place: wherever the host puts it; `cc_sort` after); whether it was
    fn cc_insert(&self, clip: Clip, e: &Cc) -> bool;
    /// the CC-type event at `index` taken out (the later ones move down one); whether it was
    fn cc_delete(&self, clip: Clip, index: i32) -> bool;
    /// the shape of the CC-type event at `index` (not sorted: `cc_sort` after); whether it was set
    fn cc_set_shape(&self, clip: Clip, index: i32, shape: i32, tension: f64) -> bool;
    /// the clip's events put in order again, after changes
    fn cc_sort(&self, clip: Clip);
    /// the CC-type event at `index` moved to `ppq`, the rest of it as it is (not sorted: `cc_sort`
    /// after); whether it was
    fn cc_move(&self, _clip: Clip, _index: i32, _ppq: f64) -> bool { false }

    // (what not every caller needs: by default nothing, so a fake has only what its tests use)

    /// the clip's track
    fn clip_track(&self, _clip: Clip) -> Option<Track> { None }
    /// a lasting id of the clip (REAPER: the take's GUID)
    fn clip_id(&self, _clip: Clip) -> Option<String> { None }
    /// where the clip is in the project: its start and end in quarter notes
    fn clip_span(&self, _clip: Clip) -> Option<(f64, f64)> { None }
    /// a clip tick's place in the project, in quarter notes
    fn clip_qn(&self, _clip: Clip, _ppq: f64) -> Option<f64> { None }
    /// the clip tick at a place in the project (quarter notes)
    fn clip_ppq(&self, _clip: Clip, _qn: f64) -> Option<f64> { None }
    /// the clip's notes, in their order
    fn notes(&self, _clip: Clip) -> Vec<Note> { Vec::new() }
    /// one of the clip's notes (MIDI_GetNote); None where there's none (by default, from notes())
    fn note(&self, clip: Clip, index: i32) -> Option<Note> {
        usize::try_from(index).ok().and_then(|i| self.notes(clip).into_iter().nth(i))
    }
    /// a track's stored value by key (REAPER: the track's P_EXT:<key>); None when there's none
    fn track_get(&self, _track: Track, _key: &str) -> Option<String> { None }
    /// a track's stored value set; whether it was
    fn track_set(&self, _track: Track, _key: &str, _value: &str) -> bool { false }
    /// the track's clips (REAPER: its items' active MIDI takes), in order
    fn track_clips(&self, _track: Track) -> Vec<Clip> { Vec::new() }
    /// the project's stored value (REAPER: GetProjExtState of the current project)
    fn project_get(&self, _section: &str, _key: &str) -> Option<String> { None }
    /// the project's stored value as its bytes, whatever its length (project_get's, not made into
    /// text: what isn't UTF-8 kept); None when there's none
    fn project_get_bytes(&self, section: &str, key: &str) -> Option<Vec<u8>> { self.project_get(section, key).map(String::into_bytes) }
    /// the project's stored value set, as bytes (REAPER: SetProjExtState of the current project); whether it was
    fn project_set_bytes(&self, _section: &str, _key: &str, _value: &[u8]) -> bool { false }
    /// the project's master track (REAPER: GetMasterTrack of the current project)
    fn master_track(&self) -> Option<Track> { None }
    /// a track's stored value set from its bytes, whatever they are (track_set's, not made into text)
    fn track_set_bytes(&self, track: Track, key: &str, value: &[u8]) -> bool {
        std::str::from_utf8(value).map(|v| self.track_set(track, key, v)).unwrap_or(false)
    }
    /// a setting of the user's (REAPER: GetExtState, kept across sessions); None when there's none
    fn setting_get(&self, _section: &str, _key: &str) -> Option<String> { None }
    /// a setting of the user's saved, kept across sessions (REAPER: SetExtState, persist); whether it was
    fn setting_set(&self, _section: &str, _key: &str, _value: &str) -> bool { false }
    /// the clip's raw MIDI (REAPER: MIDI_GetAllEvts): per event an int32 offset from the one
    /// before, a flags byte, the message with an int32 length; None when it can't be read
    fn midi_raw(&self, _clip: Clip) -> Option<Vec<u8>> { None }
    /// the clip's MIDI replaced by raw events (MIDI_SetAllEvts, then sorted); whether it was
    fn set_midi_raw(&self, _clip: Clip, _raw: &[u8]) -> bool { false }
    /// a note's selection set (MIDI_SetNote with the rest as it is, not sorted); whether it was
    fn note_select(&self, _clip: Clip, _index: i32, _sel: bool) -> bool { false }
    /// a text that changes only when the clip's notes do
    fn notes_hash(&self, _clip: Clip) -> Option<String> { None }
    /// every event of the clip selected or not (MIDI_SelectAll: notes, CCs and the rest)
    fn select_all(&self, _clip: Clip, _sel: bool) {}
    /// whether a clip's stored values can be read and written (clip_get's None then means "none
    /// stored", not "can't tell")
    fn clip_store(&self) -> bool { false }
    /// whether a clip is muted (REAPER: its item's)
    fn clip_muted(&self, _clip: Clip) -> bool { false }
    /// a track's MIDI clips with their place among its items (REAPER: the item's index; its active
    /// take, when MIDI)
    fn track_items(&self, _track: Track) -> Vec<(i32, Clip)> { Vec::new() }
    /// the project's measure `i` (0-based): its start and end in quarter notes and its time
    /// signature (REAPER: TimeMap_GetMeasureInfo); None when it can't be read
    fn measure(&self, _i: i32) -> Option<(f64, f64, i32, i32)> { None }
    /// the measure at a place in the project (quarter notes): its number (from 1), where it starts
    /// and ends in quarter notes (REAPER: TimeMap_QNToMeasures); None when it can't be read
    fn qn_measure(&self, _q: f64) -> Option<(i32, f64, f64)> { None }
    /// the tempo map's markers, in order: where each is (seconds) and whether the tempo changes
    /// gradually from it to the next (REAPER: GetTempoTimeSigMarker); None when it can't be read
    fn tempo_markers(&self) -> Option<Vec<(f64, bool)>> { None }
    /// a time in the project (seconds) in quarter notes (REAPER: TimeMap2_timeToQN)
    fn time_qn(&self, _t: f64) -> Option<f64> { None }
    /// a place in the project (quarter notes) in seconds (REAPER: TimeMap2_QNToTime)
    fn qn_time(&self, _q: f64) -> Option<f64> { None }
    /// the project's track at an index (0-based, in project order)
    fn track_at(&self, _i: i32) -> Option<Track> { None }
    /// the folder track a track is in
    fn track_parent(&self, _track: Track) -> Option<Track> { None }
    /// a track's name as the DAW shows it (REAPER: GetTrackName, "Track 3" for one unnamed)
    fn track_name(&self, _track: Track) -> Option<String> { None }
    /// the track's name as its bytes (track_name's, not made into text)
    fn track_name_bytes(&self, track: Track) -> Option<Vec<u8>> { self.track_name(track).map(String::into_bytes) }
    /// a lasting id of the track (REAPER: its GUID, "{...}")
    fn track_guid(&self, _track: Track) -> Option<String> { None }
    /// a track's effects, in order, each by what identifies it (REAPER: its fx_ident, else its
    /// name); None when they can't be read
    fn track_fx(&self, _track: Track) -> Option<Vec<String>> { None }
    /// an effect's parameter's value
    fn track_fx_param(&self, _track: Track, _fx: i32, _param: i32) -> Option<f64> { None }
    /// how many tracks the project has (REAPER: CountTracks); None when it can't tell
    fn track_count(&self) -> Option<i32> { None }
    /// a track's number (REAPER: GetMediaTrackInfo_Value: "I_FOLDERDEPTH"...); None when it can't
    /// be read
    fn track_value(&self, _track: Track, _key: &str) -> Option<f64> { None }
    /// the track's instrument effect's index, -1 for none (REAPER: TrackFX_GetInstrument); None
    /// when the host can't tell
    fn track_instrument(&self, _track: Track) -> Option<i32> { None }
    /// the clip open in the MIDI editor (REAPER: MIDIEditor_GetActive, MIDIEditor_GetTake,
    /// ValidatePtr); None for none
    fn editor_clip(&self) -> Option<Clip> { None }
    /// a track's items in order, each with its active take, MIDI or not
    fn items(&self, _track: Track) -> Option<Vec<Item>> { None }
    /// a clip's number (REAPER: GetMediaItemTakeInfo_Value: "D_STARTOFFS", "D_PLAYRATE"...)
    fn clip_value(&self, _clip: Clip, _key: &str) -> Option<f64> { None }
    /// the indexes of the clip's selected notes (REAPER: MIDI_EnumSelNotes)
    fn selected_notes(&self, _clip: Clip) -> Option<Vec<i32>> { None }
    /// the tempo map as a whole: the project's tempo, its time signature's numerator at the start,
    /// and every tempo / time signature marker's (time, measure, beat, bpm, num, den, gradual)
    fn tempo_map(&self) -> Option<(f64, i32, Vec<[f64; 7]>)> { None }

    // (the tempo map written, and items moved: edit.lua's tempo edits, edits/tempo.rs)

    /// how many tempo / time signature markers the map has (REAPER: CountTempoTimeSigMarkers)
    fn tempo_count(&self) -> Option<i32> { None }
    /// the map's marker i (from 0); None when there's none, or it can't be read
    fn tempo_marker(&self, _i: i32) -> Option<TempoMarker> { None }
    /// a marker put in (i: -1) or marker i changed (REAPER: SetTempoTimeSigMarker): at `time`
    /// seconds, or where `time` is negative at measure `measure` (from 0), beat `beat`; whether it was
    #[allow(clippy::too_many_arguments)]
    fn tempo_set(&self, _i: i32, _time: f64, _measure: i32, _beat: f64, _bpm: f64, _num: i32, _den: i32, _lin: bool) -> bool { false }
    /// marker i taken out (the later ones move down one); whether it was
    fn tempo_delete(&self, _i: i32) -> bool { false }
    /// the marker in force at a time, seconds (REAPER: FindTempoTimeSigMarker; -1 before the first)
    fn tempo_find(&self, _time: f64) -> Option<i32> { None }
    /// marker i's flags (REAPER: GetSetTempoTimeSigMarkerFlag: &1 a time signature starting a
    /// measure, &2 no tempo...), read (set: None) or set; None where the host has none
    fn tempo_flag(&self, _i: i32, _set: Option<i32>) -> Option<i32> { None }
    /// marker i's beat basis (REAPER: GetSetTempoTimeSigMarkerBasis: 1 a quarter, 0.5 an eighth,
    /// 1.5 a dotted quarter...), read (set: None) or set; None where the host has none
    fn tempo_basis(&self, _i: i32, _set: Option<f64>) -> Option<f64> { None }
    /// the tempo at measure `i`'s start (from 0; REAPER: TimeMap_GetMeasureInfo's)
    fn measure_tempo(&self, _i: i32) -> Option<f64> { None }
    /// an item's number set (REAPER: SetMediaItemInfo_Value: "D_POSITION", "D_LENGTH"...); whether it was
    fn item_set(&self, _item: ItemId, _key: &str, _value: f64) -> bool { false }
    /// the arrangement drawn again after its items moved (REAPER: UpdateTimeline)
    fn update_timeline(&self) {}

    // (time put in, tracks and items made: edit.lua's E.insert_bar and E.split_hands, edits/tracks.rs)

    /// an item's number (REAPER: GetMediaItemInfo_Value: "D_POSITION", "D_LENGTH"...)
    fn item_value(&self, _item: ItemId, _key: &str) -> Option<f64> { None }
    /// a MIDI item made to span QN qs to qe, its MIDI where it is in the project (REAPER:
    /// MIDI_SetItemExtents); whether it was
    fn item_extents(&self, _item: ItemId, _qs: f64, _qe: f64) -> bool { false }
    /// a clip's number set (REAPER: SetMediaItemTakeInfo_Value: "D_STARTOFFS"...); whether it was
    fn clip_value_set(&self, _clip: Clip, _key: &str, _value: f64) -> bool { false }
    /// empty time put in on every track, `len` seconds from `time`: what starts there or later
    /// moves that much later, the tempo and time signature markers too (REAPER: "Insert empty space
    /// at time selection" on that span, the time selection then put back); whether it was
    fn insert_time(&self, _time: f64, _len: f64) -> bool { false }
    /// a new track put in at index i (from 0), without the DAW's defaults (REAPER: InsertTrackAtIndex)
    fn track_insert(&self, _i: i32) -> Option<Track> { None }
    /// a track's number set (REAPER: SetMediaTrackInfo_Value: "I_FOLDERDEPTH", "B_MAINSEND"...)
    fn track_value_set(&self, _track: Track, _key: &str, _value: f64) -> bool { false }
    /// a track's own name set (REAPER: GetSetMediaTrackInfo_String's P_NAME), its bytes as they are
    fn track_name_set(&self, _track: Track, _name: &[u8]) -> bool { false }
    /// a new MIDI item on a track from `start` to `end` seconds, and its take (REAPER:
    /// CreateNewMIDIItemInProj)
    fn midi_item_new(&self, _track: Track, _start: f64, _end: f64) -> Option<(ItemId, Clip)> { None }
    /// a send of MIDI alone, every channel as it is, from one track to another (REAPER:
    /// CreateTrackSend, its I_SRCCHAN -1 and I_MIDIFLAGS 0); whether it was made
    fn midi_send(&self, _from: Track, _to: Track) -> bool { false }
    /// the track list drawn again after tracks were added (REAPER: TrackList_AdjustWindows)
    fn update_tracks(&self) {}

    // (the live MIDI: recorded rubato and a note heard, live.rs)

    /// a clock in seconds, for timing what happens live (REAPER: time_precise)
    fn now(&self) -> Option<f64> { None }
    /// the transport's state (REAPER: GetPlayState: &1 playing, &2 paused, &4 recording)
    fn play_state(&self) -> Option<i32> { None }
    /// the edit cursor, in seconds (REAPER: GetCursorPosition)
    fn edit_cursor(&self) -> Option<f64> { None }
    /// the play position, as heard, in seconds (REAPER: GetPlayPosition)
    fn play_cursor(&self) -> Option<f64> { None }
    /// the edit cursor moved (view: the arrange view scrolled to it; play: while playing, playback goes on from
    /// there. REAPER: SetEditCurPos)
    fn set_edit_cursor(&self, _t: f64, _view: bool, _play: bool) {}
    /// while playing, playback goes on from `t` (seconds): once the bar being played ends, without a gap
    /// (at_end), else now; the edit cursor stays. False: it can't wait for the bar's end. (REAPER: its smooth
    /// seek, turned on until play_on_done)
    fn play_on_from(&self, _t: f64, _at_end: bool) -> bool { false }
    /// it has (or isn't to any more): the host's own way of seeking back as it was
    fn play_on_done(&self) {}
    /// the project to be saved: it has changed (REAPER: MarkProjectDirty)
    fn project_dirty(&self) {}
    /// the transport stopped (REAPER: OnStopButton)
    fn stop(&self) {}
    /// a MIDI message sent to the tracks armed for the virtual keyboard's input (REAPER:
    /// StuffMIDIMessage, mode 0); whether it was
    fn midi_out(&self, _a: i32, _b: i32, _c: i32) -> bool { false }
    /// the MIDI input history's event `i` back from the newest (REAPER: MIDI_GetRecentInputEvent):
    /// its sequence number (0: none), its bytes, its time offset in samples; None where the host
    /// keeps no history
    fn midi_in(&self, _i: i32) -> Option<(i64, Vec<u8>, i64)> { None }
    /// the audio device's sample rate (REAPER: GetAudioDeviceInfo "SRATE")
    fn sample_rate(&self) -> Option<f64> { None }
    /// the items selected, in order (REAPER: CountSelectedMediaItems, GetSelectedMediaItem)
    fn selected_items(&self) -> Option<Vec<ItemId>> { None }
    /// an item's active take, and whether it's MIDI (REAPER: GetActiveTake, TakeIsMIDI)
    fn item_take(&self, _item: ItemId) -> Option<(Clip, bool)> { None }
    /// whether a track is still in the project (REAPER: ValidatePtr)
    fn track_valid(&self, _track: Track) -> bool { true }

    // (the undo: score_core's undo.rs keeps the steps' nesting and what they keep)

    /// an undo step opened: what changes from here is one step, until `undo_end` (REAPER:
    /// Undo_BeginBlock2)
    fn undo_begin(&self) {}
    /// the step opened closed, named; `flags` say what it keeps (REAPER's: 1 the tracks' settings
    /// and envelopes, 4 the items, 8 the project's stored data; -1 everything) (REAPER:
    /// Undo_EndBlock2)
    fn undo_end(&self, _name: &str, _flags: i32) {}
    /// one undo step of what changed since the last, named, keeping what `flags` say (REAPER:
    /// Undo_OnStateChangeEx)
    fn undo_point(&self, _name: &str, _flags: i32) {}
    /// a count that moves whenever the project changes (REAPER: GetProjectStateChangeCount); None
    /// where the host keeps none (what's kept of its data is then read again every time)
    fn change_count(&self) -> Option<i64> { None }
    /// the project's sound from `start` to `end` (seconds) written to `path` (a .wav: 16-bit, stereo, 48 kHz) as
    /// the master mix plays it; `solo`: only those tracks heard (each soloed in place, every other track's solo
    /// cleared for the render). The host's render settings and every solo are put back as they were, and the
    /// project isn't changed. Whether the file was written (false: this host renders no sound, as the app's)
    /// (REAPER: its render, action 42230)
    fn render_audio(&self, _path: &str, _start: f64, _end: f64, _solo: Option<&[Track]>) -> bool { false }
}

/// a track's item (`Host::items`)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item {
    pub id: ItemId,
    pub pos: f64,
    pub len: f64,
    pub mute: f64,
    pub loop_src: f64,
    /// its active take, and whether it's MIDI
    pub take: Option<(Clip, bool)>,
}

/// a host for code run with no DAW (none installed): nothing stored, no MIDI
pub struct NoHost;
impl Host for NoHost {
    fn clip_get(&self, _: Clip, _: &str) -> Option<String> { None }
    fn clip_set(&self, _: Clip, _: &str, _: &str) -> bool { false }
    fn midi_hash(&self, _: Clip) -> Option<String> { None }
    fn ccs(&self, _: Clip) -> Vec<Cc> { Vec::new() }
    fn cc_insert(&self, _: Clip, _: &Cc) -> bool { false }
    fn cc_delete(&self, _: Clip, _: i32) -> bool { false }
    fn cc_set_shape(&self, _: Clip, _: i32, _: i32, _: f64) -> bool { false }
    fn cc_sort(&self, _: Clip) {}
}

/// what a staged write is on
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Target { Track(Track), Clip(Clip), Project(String) }

/// A host whose stored values read as a run of writes not yet made would leave them: a writer
/// works out its writes from what the ones before it wrote, and the caller makes them all at once
/// (through code that watches the writes: the editor's undo). Everything else is the host's.
pub struct Staged<'a> {
    pub host: &'a dyn Host,
    /// the writes, in the order first made: (on, key, value)
    writes: std::cell::RefCell<Vec<(Target, String, Vec<u8>)>>,
}
impl<'a> Staged<'a> {
    pub fn new(host: &'a dyn Host) -> Staged<'a> { Staged { host, writes: Default::default() } }
    /// a write staged (a later one to the same key: in the first one's place)
    pub fn stage(&self, on: Target, key: &str, value: Vec<u8>) {
        let mut w = self.writes.borrow_mut();
        match w.iter_mut().find(|e| e.0 == on && e.1 == key) {
            Some(e) => e.2 = value,
            None => w.push((on, key.to_string(), value)),
        }
    }
    fn staged(&self, on: &Target, key: &str) -> Option<Option<Vec<u8>>> {
        self.writes.borrow().iter().find(|e| e.0 == *on && e.1 == key).map(|e| Some(e.2.clone()).filter(|v| !v.is_empty()))
    }
    /// the writes staged, each key's last value, in the order first written
    pub fn writes(self) -> Vec<(Target, String, Vec<u8>)> { self.writes.into_inner() }
}
impl Host for Staged<'_> {
    fn clip_get(&self, clip: Clip, key: &str) -> Option<String> {
        self.clip_get_bytes(clip, key).map(|b| String::from_utf8_lossy(&b).into_owned())
    }
    fn clip_get_bytes(&self, clip: Clip, key: &str) -> Option<Vec<u8>> {
        self.staged(&Target::Clip(clip), key).unwrap_or_else(|| self.host.clip_get_bytes(clip, key))
    }
    fn track_get(&self, track: Track, key: &str) -> Option<String> {
        self.track_get_bytes(track, key).map(|b| String::from_utf8_lossy(&b).into_owned())
    }
    fn track_get_bytes(&self, track: Track, key: &str) -> Option<Vec<u8>> {
        self.staged(&Target::Track(track), key).unwrap_or_else(|| self.host.track_get_bytes(track, key))
    }
    fn project_get(&self, section: &str, key: &str) -> Option<String> {
        self.project_get_bytes(section, key).map(|b| String::from_utf8_lossy(&b).into_owned())
    }
    fn project_get_bytes(&self, section: &str, key: &str) -> Option<Vec<u8>> {
        self.staged(&Target::Project(section.to_string()), key).unwrap_or_else(|| self.host.project_get_bytes(section, key))
    }
    fn clip_set(&self, clip: Clip, key: &str, value: &str) -> bool { self.stage(Target::Clip(clip), key, value.as_bytes().to_vec()); true }
    fn track_set(&self, track: Track, key: &str, value: &str) -> bool { self.stage(Target::Track(track), key, value.as_bytes().to_vec()); true }
    fn project_set_bytes(&self, section: &str, key: &str, value: &[u8]) -> bool {
        self.stage(Target::Project(section.to_string()), key, value.to_vec());
        true
    }
    fn midi_hash(&self, clip: Clip) -> Option<String> { self.host.midi_hash(clip) }
    fn ccs(&self, clip: Clip) -> Vec<Cc> { self.host.ccs(clip) }
    fn cc_insert(&self, clip: Clip, e: &Cc) -> bool { self.host.cc_insert(clip, e) }
    fn cc_delete(&self, clip: Clip, index: i32) -> bool { self.host.cc_delete(clip, index) }
    fn cc_set_shape(&self, clip: Clip, index: i32, shape: i32, tension: f64) -> bool { self.host.cc_set_shape(clip, index, shape, tension) }
    fn cc_sort(&self, clip: Clip) { self.host.cc_sort(clip) }
    fn cc_move(&self, clip: Clip, index: i32, ppq: f64) -> bool { self.host.cc_move(clip, index, ppq) }
    fn clip_track(&self, clip: Clip) -> Option<Track> { self.host.clip_track(clip) }
    fn clip_id(&self, clip: Clip) -> Option<String> { self.host.clip_id(clip) }
    fn clip_span(&self, clip: Clip) -> Option<(f64, f64)> { self.host.clip_span(clip) }
    fn clip_qn(&self, clip: Clip, ppq: f64) -> Option<f64> { self.host.clip_qn(clip, ppq) }
    fn clip_ppq(&self, clip: Clip, qn: f64) -> Option<f64> { self.host.clip_ppq(clip, qn) }
    fn notes(&self, clip: Clip) -> Vec<Note> { self.host.notes(clip) }
    fn note(&self, clip: Clip, index: i32) -> Option<Note> { self.host.note(clip, index) }
    fn track_clips(&self, track: Track) -> Vec<Clip> { self.host.track_clips(track) }
    fn setting_get(&self, section: &str, key: &str) -> Option<String> { self.host.setting_get(section, key) }
    fn setting_set(&self, section: &str, key: &str, value: &str) -> bool { self.host.setting_set(section, key, value) }
    fn midi_raw(&self, clip: Clip) -> Option<Vec<u8>> { self.host.midi_raw(clip) }
    fn set_midi_raw(&self, clip: Clip, raw: &[u8]) -> bool { self.host.set_midi_raw(clip, raw) }
    fn note_select(&self, clip: Clip, index: i32, sel: bool) -> bool { self.host.note_select(clip, index, sel) }
    fn notes_hash(&self, clip: Clip) -> Option<String> { self.host.notes_hash(clip) }
    fn select_all(&self, clip: Clip, sel: bool) { self.host.select_all(clip, sel) }
    fn clip_store(&self) -> bool { self.host.clip_store() }
    fn clip_muted(&self, clip: Clip) -> bool { self.host.clip_muted(clip) }
    fn track_items(&self, track: Track) -> Vec<(i32, Clip)> { self.host.track_items(track) }
    fn change_count(&self) -> Option<i64> { self.host.change_count() }
    fn render_audio(&self, path: &str, start: f64, end: f64, solo: Option<&[Track]>) -> bool { self.host.render_audio(path, start, end, solo) }
    fn measure(&self, i: i32) -> Option<(f64, f64, i32, i32)> { self.host.measure(i) }
    fn qn_measure(&self, q: f64) -> Option<(i32, f64, f64)> { self.host.qn_measure(q) }
    fn tempo_markers(&self) -> Option<Vec<(f64, bool)>> { self.host.tempo_markers() }
    fn time_qn(&self, t: f64) -> Option<f64> { self.host.time_qn(t) }
    fn qn_time(&self, q: f64) -> Option<f64> { self.host.qn_time(q) }
    fn track_at(&self, i: i32) -> Option<Track> { self.host.track_at(i) }
    fn track_parent(&self, track: Track) -> Option<Track> { self.host.track_parent(track) }
    fn track_name(&self, track: Track) -> Option<String> { self.host.track_name(track) }
    fn track_name_bytes(&self, track: Track) -> Option<Vec<u8>> { self.host.track_name_bytes(track) }
    fn track_guid(&self, track: Track) -> Option<String> { self.host.track_guid(track) }
    fn track_fx(&self, track: Track) -> Option<Vec<String>> { self.host.track_fx(track) }
    fn track_fx_param(&self, track: Track, fx: i32, param: i32) -> Option<f64> { self.host.track_fx_param(track, fx, param) }
    fn track_count(&self) -> Option<i32> { self.host.track_count() }
    fn track_value(&self, track: Track, key: &str) -> Option<f64> { self.host.track_value(track, key) }
    fn track_instrument(&self, track: Track) -> Option<i32> { self.host.track_instrument(track) }
    fn editor_clip(&self) -> Option<Clip> { self.host.editor_clip() }
    fn items(&self, track: Track) -> Option<Vec<Item>> { self.host.items(track) }
    fn clip_value(&self, clip: Clip, key: &str) -> Option<f64> { self.host.clip_value(clip, key) }
    fn selected_notes(&self, clip: Clip) -> Option<Vec<i32>> { self.host.selected_notes(clip) }
    fn tempo_map(&self) -> Option<(f64, i32, Vec<[f64; 7]>)> { self.host.tempo_map() }
    fn tempo_count(&self) -> Option<i32> { self.host.tempo_count() }
    fn tempo_marker(&self, i: i32) -> Option<TempoMarker> { self.host.tempo_marker(i) }
    fn tempo_set(&self, i: i32, time: f64, measure: i32, beat: f64, bpm: f64, num: i32, den: i32, lin: bool) -> bool {
        self.host.tempo_set(i, time, measure, beat, bpm, num, den, lin)
    }
    fn tempo_delete(&self, i: i32) -> bool { self.host.tempo_delete(i) }
    fn tempo_find(&self, time: f64) -> Option<i32> { self.host.tempo_find(time) }
    fn tempo_flag(&self, i: i32, set: Option<i32>) -> Option<i32> { self.host.tempo_flag(i, set) }
    fn tempo_basis(&self, i: i32, set: Option<f64>) -> Option<f64> { self.host.tempo_basis(i, set) }
    fn measure_tempo(&self, i: i32) -> Option<f64> { self.host.measure_tempo(i) }
    fn item_set(&self, item: ItemId, key: &str, value: f64) -> bool { self.host.item_set(item, key, value) }
    fn update_timeline(&self) { self.host.update_timeline() }
    fn item_value(&self, item: ItemId, key: &str) -> Option<f64> { self.host.item_value(item, key) }
    fn item_extents(&self, item: ItemId, qs: f64, qe: f64) -> bool { self.host.item_extents(item, qs, qe) }
    fn clip_value_set(&self, clip: Clip, key: &str, value: f64) -> bool { self.host.clip_value_set(clip, key, value) }
    fn insert_time(&self, time: f64, len: f64) -> bool { self.host.insert_time(time, len) }
    fn track_insert(&self, i: i32) -> Option<Track> { self.host.track_insert(i) }
    fn track_value_set(&self, track: Track, key: &str, value: f64) -> bool { self.host.track_value_set(track, key, value) }
    fn track_name_set(&self, track: Track, name: &[u8]) -> bool { self.host.track_name_set(track, name) }
    fn midi_item_new(&self, track: Track, start: f64, end: f64) -> Option<(ItemId, Clip)> { self.host.midi_item_new(track, start, end) }
    fn midi_send(&self, from: Track, to: Track) -> bool { self.host.midi_send(from, to) }
    fn update_tracks(&self) { self.host.update_tracks() }
}
