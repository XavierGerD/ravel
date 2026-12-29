//! REAPER behind the core's `Host` trait (core/score_host): `ReaperHost`, on REAPER's C API, its
//! functions found by name through `reaper_plugin_info_t`'s `GetFunc` (the extension's entry point
//! hands it over). The tests hand over the same kind of `GetFunc`, whose functions are the fake
//! REAPER's (tests/mock_reaper.lua, through tools/luaenv.py), so the code tested is the code REAPER
//! runs.

use std::ffi::{c_char, c_int, c_void, CString};

use score_host::*;

type GetSetTakeString = unsafe extern "C" fn(*mut c_void, *const c_char, *mut c_char, bool) -> bool;
type GetHash = unsafe extern "C" fn(*mut c_void, bool, *mut c_char, c_int) -> bool;
type CountEvts = unsafe extern "C" fn(*mut c_void, *mut c_int, *mut c_int, *mut c_int) -> c_int;
type GetCc = unsafe extern "C" fn(*mut c_void, c_int, *mut bool, *mut bool, *mut f64, *mut c_int, *mut c_int, *mut c_int, *mut c_int) -> bool;
type GetCcShape = unsafe extern "C" fn(*mut c_void, c_int, *mut c_int, *mut f64) -> bool;
type InsertCc = unsafe extern "C" fn(*mut c_void, bool, bool, f64, c_int, c_int, c_int, c_int) -> bool;
type DeleteCc = unsafe extern "C" fn(*mut c_void, c_int) -> bool;
type SetCcShape = unsafe extern "C" fn(*mut c_void, c_int, c_int, f64, *const bool) -> bool;
type SetCc = unsafe extern "C" fn(*mut c_void, c_int, *const bool, *const bool, *const f64, *const c_int, *const c_int,
                                  *const c_int, *const c_int, *const bool) -> bool;
type Sort = unsafe extern "C" fn(*mut c_void) -> bool;
type SelectAll = unsafe extern "C" fn(*mut c_void, bool);
type TakeTrack = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
type TakeItem = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
type ItemValue = unsafe extern "C" fn(*mut c_void, *const c_char) -> f64;
type TimeToQn = unsafe extern "C" fn(*mut c_void, f64) -> f64;
type PpqQn = unsafe extern "C" fn(*mut c_void, f64) -> f64;
type GetNote = unsafe extern "C" fn(*mut c_void, c_int, *mut bool, *mut bool, *mut f64, *mut f64, *mut c_int, *mut c_int, *mut c_int) -> bool;
type GetSetTrackString = unsafe extern "C" fn(*mut c_void, *const c_char, *mut c_char, bool) -> bool;
type CountItems = unsafe extern "C" fn(*mut c_void) -> c_int;
type TrackItem = unsafe extern "C" fn(*mut c_void, c_int) -> *mut c_void;
type ActiveTake = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
type TakeIsMidi = unsafe extern "C" fn(*mut c_void) -> bool;
type GetProjExt = unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char, *mut c_char, c_int) -> c_int;
type GetExt = unsafe extern "C" fn(*const c_char, *const c_char) -> *const c_char;
type GetAllEvts = unsafe extern "C" fn(*mut c_void, *mut c_char, *mut c_int) -> bool;
type SetAllEvts = unsafe extern "C" fn(*mut c_void, *const c_char, c_int) -> bool;
type SetNote = unsafe extern "C" fn(*mut c_void, c_int, *const bool, *const bool, *const f64, *const f64, *const c_int, *const c_int, *const c_int, *const bool) -> bool;
type ReallocRegister = unsafe extern "C" fn(*mut *mut c_char, *mut c_int) -> c_int;
type ReallocClear = unsafe extern "C" fn(c_int);
type MeasureInfo = unsafe extern "C" fn(*mut c_void, c_int, *mut f64, *mut f64, *mut c_int, *mut c_int, *mut f64) -> f64;
type CountTempo = unsafe extern "C" fn(*mut c_void) -> c_int;
type GetTempo = unsafe extern "C" fn(*mut c_void, c_int, *mut f64, *mut c_int, *mut f64, *mut f64, *mut c_int, *mut c_int, *mut bool) -> bool;
type QnToTime = unsafe extern "C" fn(*mut c_void, f64) -> f64;
type GetTrack = unsafe extern "C" fn(*mut c_void, c_int) -> *mut c_void;
type ParentTrack = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
type TrackName = unsafe extern "C" fn(*mut c_void, *mut c_char, c_int) -> bool;
type FxCount = unsafe extern "C" fn(*mut c_void) -> c_int;
type FxNamedParm = unsafe extern "C" fn(*mut c_void, c_int, *const c_char, *mut c_char, c_int) -> bool;
type FxName = unsafe extern "C" fn(*mut c_void, c_int, *mut c_char, c_int) -> bool;
type FxParam = unsafe extern "C" fn(*mut c_void, c_int, c_int, *mut f64, *mut f64) -> f64;
type CountTracks = unsafe extern "C" fn(*mut c_void) -> c_int;
type MasterTrack = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
type SetProjExt = unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char, *const c_char) -> c_int;
type SetExt = unsafe extern "C" fn(*const c_char, *const c_char, *const c_char, bool);
type TrackValue = unsafe extern "C" fn(*mut c_void, *const c_char) -> f64;
type FxInstrument = unsafe extern "C" fn(*mut c_void) -> c_int;
type EditorActive = unsafe extern "C" fn() -> *mut c_void;
type EditorTake = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
type ValidatePtr = unsafe extern "C" fn(*mut c_void, *const c_char) -> bool;
type EnumSelNotes = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;
type MasterTempo = unsafe extern "C" fn() -> f64;
type TimeSigAt = unsafe extern "C" fn(*mut c_void, f64, *mut c_int, *mut c_int, *mut f64);
type QnToMeasures = unsafe extern "C" fn(*mut c_void, f64, *mut f64, *mut f64) -> c_int;
type SetTempo = unsafe extern "C" fn(*mut c_void, c_int, f64, c_int, f64, f64, c_int, c_int, bool) -> bool;
type DeleteTempo = unsafe extern "C" fn(*mut c_void, c_int) -> bool;
type FindTempo = unsafe extern "C" fn(*mut c_void, f64) -> c_int;
type TempoFlag = unsafe extern "C" fn(*mut c_void, c_int, c_int, bool) -> c_int;
type TempoBasis = unsafe extern "C" fn(*mut c_void, c_int, f64, bool) -> f64;
type SetItemValue = unsafe extern "C" fn(*mut c_void, *const c_char, f64) -> bool;
type UpdateTimeline = unsafe extern "C" fn();
type ItemExtents = unsafe extern "C" fn(*mut c_void, f64, f64) -> bool;
type LoopRange = unsafe extern "C" fn(bool, bool, *mut f64, *mut f64, bool);
type MainCommand = unsafe extern "C" fn(c_int, c_int);
type InsertTrack = unsafe extern "C" fn(c_int, bool);
type NewMidiItem = unsafe extern "C" fn(*mut c_void, f64, f64, *const bool) -> *mut c_void;
type CreateSend = unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_int;
type SetSendValue = unsafe extern "C" fn(*mut c_void, c_int, c_int, *const c_char, f64) -> bool;
type AdjustWindows = unsafe extern "C" fn(bool);
type TimePrecise = unsafe extern "C" fn() -> f64;
type ProjectInfo = unsafe extern "C" fn(*mut c_void, *const c_char, f64, bool) -> f64;
type PlayState = unsafe extern "C" fn() -> c_int;
type OnStop = unsafe extern "C" fn();
type StuffMidi = unsafe extern "C" fn(c_int, c_int, c_int, c_int);
type RecentInput = unsafe extern "C" fn(c_int, *mut c_char, *mut c_int, *mut c_int, *mut c_int, *mut f64, *mut c_int) -> c_int;
type DeviceInfo = unsafe extern "C" fn(*const c_char, *mut c_char, c_int) -> bool;
type UndoBegin = unsafe extern "C" fn(*mut c_void);
type UndoEnd = unsafe extern "C" fn(*mut c_void, *const c_char, c_int);
type UndoPoint = unsafe extern "C" fn(*const c_char, c_int, c_int);
type ChangeCount = unsafe extern "C" fn(*mut c_void) -> c_int;

/// REAPER's `GetFunc`: a function of its API by name (null: none)
pub use score_ffi::app::GetFunc;
/// whether a newer Ravel is out: the extension's version given as it starts (its Cargo.toml's, the release's)
pub use score_ffi::update;
// (the editor's button on REAPER's main toolbar, for the extensions on Windows and Linux)
pub mod toolbar;

/// `Host` on REAPER's C API. A function REAPER doesn't have (an older version) leaves its part of
/// the trait answering "nothing" (None, false, no events): the callers then do as before.
#[derive(Clone, Copy, Default)]
pub struct ReaperHost {
    take_string: Option<GetSetTakeString>,
    hash: Option<GetHash>,
    count: Option<CountEvts>,
    get_cc: Option<GetCc>,
    cc_shape: Option<GetCcShape>,
    insert_cc: Option<InsertCc>,
    delete_cc: Option<DeleteCc>,
    set_cc_shape: Option<SetCcShape>,
    set_cc: Option<SetCc>,
    sort: Option<Sort>,
    select_all: Option<SelectAll>,
    take_track: Option<TakeTrack>,
    take_item: Option<TakeItem>,
    item_value: Option<ItemValue>,
    time_to_qn: Option<TimeToQn>,
    ppq_to_qn: Option<PpqQn>,
    qn_to_ppq: Option<PpqQn>,
    get_note: Option<GetNote>,
    track_string: Option<GetSetTrackString>,
    count_items: Option<CountItems>,
    track_item: Option<TrackItem>,
    active_take: Option<ActiveTake>,
    take_is_midi: Option<TakeIsMidi>,
    proj_ext: Option<GetProjExt>,
    ext: Option<GetExt>,
    get_all: Option<GetAllEvts>,
    set_all: Option<SetAllEvts>,
    set_note: Option<SetNote>,
    realloc_register: Option<ReallocRegister>,
    realloc_clear: Option<ReallocClear>,
    measure_info: Option<MeasureInfo>,
    count_tempo: Option<CountTempo>,
    get_tempo: Option<GetTempo>,
    qn_to_time: Option<QnToTime>,
    get_track: Option<GetTrack>,
    parent_track: Option<ParentTrack>,
    track_name: Option<TrackName>,
    fx_count: Option<FxCount>,
    fx_named: Option<FxNamedParm>,
    fx_name: Option<FxName>,
    fx_param: Option<FxParam>,
    count_tracks: Option<CountTracks>,
    track_value: Option<TrackValue>,
    fx_instrument: Option<FxInstrument>,
    editor_active: Option<EditorActive>,
    editor_take: Option<EditorTake>,
    validate: Option<ValidatePtr>,
    take_value: Option<ItemValue>,
    enum_sel: Option<EnumSelNotes>,
    master_tempo: Option<MasterTempo>,
    timesig_at: Option<TimeSigAt>,
    qn_measures: Option<QnToMeasures>,
    set_tempo: Option<SetTempo>,
    delete_tempo: Option<DeleteTempo>,
    find_tempo: Option<FindTempo>,
    tempo_flag: Option<TempoFlag>,
    tempo_basis: Option<TempoBasis>,
    set_item_value: Option<SetItemValue>,
    update_timeline: Option<UpdateTimeline>,
    item_extents: Option<ItemExtents>,
    set_take_value: Option<SetItemValue>,
    loop_range: Option<LoopRange>,
    main_command: Option<MainCommand>,
    insert_track: Option<InsertTrack>,
    set_track_value: Option<SetItemValue>,
    new_midi_item: Option<NewMidiItem>,
    create_send: Option<CreateSend>,
    set_send_value: Option<SetSendValue>,
    adjust_windows: Option<AdjustWindows>,
    master_track: Option<MasterTrack>,
    set_proj_ext: Option<SetProjExt>,
    set_ext: Option<SetExt>,
    time_precise: Option<TimePrecise>,
    play_state: Option<PlayState>,
    cursor: Option<TimePrecise>,
    play_at: Option<TimePrecise>,
    set_cursor: Option<unsafe extern "C" fn(f64, bool, bool)>,
    config_var: Option<unsafe extern "C" fn(*const c_char, *mut c_int) -> *mut c_void>,
    hold_refresh: Option<unsafe extern "C" fn(c_int)>,
    dirty: Option<unsafe extern "C" fn(*mut c_void)>,
    on_stop: Option<OnStop>,
    stuff_midi: Option<StuffMidi>,
    recent_input: Option<RecentInput>,
    device_info: Option<DeviceInfo>,
    count_sel_items: Option<CountTracks>,
    get_sel_item: Option<GetTrack>,
    undo_begin: Option<UndoBegin>,
    undo_end: Option<UndoEnd>,
    undo_point: Option<UndoPoint>,
    change_count: Option<ChangeCount>,
    project_info: Option<ProjectInfo>,
    project_string: Option<GetSetTakeString>,
}
// (REAPER's functions are plain C functions, called on its main thread only)
unsafe impl Send for ReaperHost {}
unsafe impl Sync for ReaperHost {}

/// REAPER's smooth seek as the user has it (on, bars), while it's ours (play_on_from)
static SEEK_KEPT: std::sync::Mutex<Option<(i32, i32)>> = std::sync::Mutex::new(None);

/// a render's format, as REAPER keeps it (RENDER_FORMAT): a WAV file, 16-bit
const WAV16: &str = "ZXZhdxAAAQ==";

/// a stored value's first read: as long as most (REAPER makes the buffer longer when it isn't)
const FIRST_BUFFER: usize = 4096;

impl ReaperHost {
    /// REAPER's functions found through its GetFunc
    ///
    /// # Safety
    /// `get` must be REAPER's `GetFunc` (or one handing out functions of the same signatures).
    pub unsafe fn new(get: GetFunc) -> ReaperHost {
        unsafe fn find<T: Copy>(get: GetFunc, name: &str) -> Option<T> {
            let name = CString::new(name).ok()?;
            let p = get(name.as_ptr());
            // (a function pointer, the same size as the data pointer REAPER hands out)
            if p.is_null() { None } else { Some(std::mem::transmute_copy::<*mut c_void, T>(&p)) }
        }
        ReaperHost {
            take_string: find(get, "GetSetMediaItemTakeInfo_String"),
            hash: find(get, "MIDI_GetHash"),
            count: find(get, "MIDI_CountEvts"),
            get_cc: find(get, "MIDI_GetCC"),
            cc_shape: find(get, "MIDI_GetCCShape"),
            insert_cc: find(get, "MIDI_InsertCC"),
            delete_cc: find(get, "MIDI_DeleteCC"),
            set_cc_shape: find(get, "MIDI_SetCCShape"),
            set_cc: find(get, "MIDI_SetCC"),
            sort: find(get, "MIDI_Sort"),
            select_all: find(get, "MIDI_SelectAll"),
            take_track: find(get, "GetMediaItemTake_Track"),
            take_item: find(get, "GetMediaItemTake_Item"),
            item_value: find(get, "GetMediaItemInfo_Value"),
            time_to_qn: find(get, "TimeMap2_timeToQN"),
            ppq_to_qn: find(get, "MIDI_GetProjQNFromPPQPos"),
            qn_to_ppq: find(get, "MIDI_GetPPQPosFromProjQN"),
            get_note: find(get, "MIDI_GetNote"),
            track_string: find(get, "GetSetMediaTrackInfo_String"),
            count_items: find(get, "CountTrackMediaItems"),
            track_item: find(get, "GetTrackMediaItem"),
            active_take: find(get, "GetActiveTake"),
            take_is_midi: find(get, "TakeIsMIDI"),
            proj_ext: find(get, "GetProjExtState"),
            ext: find(get, "GetExtState"),
            get_all: find(get, "MIDI_GetAllEvts"),
            set_all: find(get, "MIDI_SetAllEvts"),
            set_note: find(get, "MIDI_SetNote"),
            realloc_register: find(get, "realloc_cmd_register_buf"),
            realloc_clear: find(get, "realloc_cmd_clear"),
            measure_info: find(get, "TimeMap_GetMeasureInfo"),
            count_tempo: find(get, "CountTempoTimeSigMarkers"),
            get_tempo: find(get, "GetTempoTimeSigMarker"),
            qn_to_time: find(get, "TimeMap2_QNToTime"),
            get_track: find(get, "GetTrack"),
            parent_track: find(get, "GetParentTrack"),
            track_name: find(get, "GetTrackName"),
            fx_count: find(get, "TrackFX_GetCount"),
            fx_named: find(get, "TrackFX_GetNamedConfigParm"),
            fx_name: find(get, "TrackFX_GetFXName"),
            fx_param: find(get, "TrackFX_GetParam"),
            count_tracks: find(get, "CountTracks"),
            track_value: find(get, "GetMediaTrackInfo_Value"),
            fx_instrument: find(get, "TrackFX_GetInstrument"),
            editor_active: find(get, "MIDIEditor_GetActive"),
            editor_take: find(get, "MIDIEditor_GetTake"),
            validate: find(get, "ValidatePtr"),
            take_value: find(get, "GetMediaItemTakeInfo_Value"),
            enum_sel: find(get, "MIDI_EnumSelNotes"),
            master_tempo: find(get, "Master_GetTempo"),
            timesig_at: find(get, "TimeMap_GetTimeSigAtTime"),
            qn_measures: find(get, "TimeMap_QNToMeasures"),
            set_tempo: find(get, "SetTempoTimeSigMarker"),
            delete_tempo: find(get, "DeleteTempoTimeSigMarker"),
            find_tempo: find(get, "FindTempoTimeSigMarker"),
            tempo_flag: find(get, "GetSetTempoTimeSigMarkerFlag"),
            tempo_basis: find(get, "GetSetTempoTimeSigMarkerBasis"),
            set_item_value: find(get, "SetMediaItemInfo_Value"),
            update_timeline: find(get, "UpdateTimeline"),
            item_extents: find(get, "MIDI_SetItemExtents"),
            set_take_value: find(get, "SetMediaItemTakeInfo_Value"),
            loop_range: find(get, "GetSet_LoopTimeRange"),
            main_command: find(get, "Main_OnCommand"),
            insert_track: find(get, "InsertTrackAtIndex"),
            set_track_value: find(get, "SetMediaTrackInfo_Value"),
            new_midi_item: find(get, "CreateNewMIDIItemInProj"),
            create_send: find(get, "CreateTrackSend"),
            set_send_value: find(get, "SetTrackSendInfo_Value"),
            adjust_windows: find(get, "TrackList_AdjustWindows"),
            master_track: find(get, "GetMasterTrack"),
            set_proj_ext: find(get, "SetProjExtState"),
            set_ext: find(get, "SetExtState"),
            time_precise: find(get, "time_precise"),
            play_state: find(get, "GetPlayState"),
            cursor: find(get, "GetCursorPosition"),
            play_at: find(get, "GetPlayPosition"),
            set_cursor: find(get, "SetEditCurPos"),
            config_var: find(get, "get_config_var"),
            hold_refresh: find(get, "PreventUIRefresh"),
            dirty: find(get, "MarkProjectDirty"),
            on_stop: find(get, "OnStopButton"),
            stuff_midi: find(get, "StuffMIDIMessage"),
            recent_input: find(get, "MIDI_GetRecentInputEvent"),
            device_info: find(get, "GetAudioDeviceInfo"),
            count_sel_items: find(get, "CountSelectedMediaItems"),
            get_sel_item: find(get, "GetSelectedMediaItem"),
            undo_begin: find(get, "Undo_BeginBlock2"),
            undo_end: find(get, "Undo_EndBlock2"),
            undo_point: find(get, "Undo_OnStateChangeEx"),
            change_count: find(get, "GetProjectStateChangeCount"),
            project_info: find(get, "GetSetProjectInfo"),
            project_string: find(get, "GetSetProjectInfo_String"),
        }
    }
}

impl ReaperHost {
    /// one of REAPER's settings, a whole number, where it's kept (none: not this version's)
    fn config_int(&self, name: &str) -> Option<*mut i32> {
        let name = CString::new(name).ok()?;
        let mut size = 0;
        let p = unsafe { (self.config_var?)(name.as_ptr(), &mut size) };
        (!p.is_null() && size as usize == std::mem::size_of::<i32>()).then_some(p as *mut i32)
    }
    /// a string attribute read through one of REAPER's Get/Set*_String functions (obj, parm)
    fn get_string(&self, f: GetSetTakeString, obj: *mut c_void, parm: &str) -> Option<String> {
        self.get_bytes(f, obj, parm).map(|b| String::from_utf8_lossy(&b).into_owned())
    }

    /// a string attribute's bytes, as REAPER gives them (None: none, or empty)
    fn get_bytes(&self, f: GetSetTakeString, obj: *mut c_void, parm: &str) -> Option<Vec<u8>> {
        let (reg, clear) = (self.realloc_register?, self.realloc_clear?);
        let parm = CString::new(parm).ok()?;
        // (a "NeedBig" buffer: registered, so that REAPER can hand back a longer one of its own,
        // which realloc_cmd_clear frees once read)
        let mut own = vec![0u8; FIRST_BUFFER];
        let mut ptr = own.as_mut_ptr() as *mut c_char;
        let mut size = own.len() as c_int;
        unsafe {
            let tok = reg(&mut ptr, &mut size);
            let ok = f(obj, parm.as_ptr(), ptr, false);
            let text = if ok && !ptr.is_null() && size > 0 {
                let bytes = std::slice::from_raw_parts(ptr as *const u8, size as usize);
                let end = bytes.iter().position(|&c| c == 0).unwrap_or(bytes.len());
                Some(bytes[..end].to_vec())
            } else {
                None
            };
            clear(tok);
            text.filter(|t| !t.is_empty())
        }
    }
    /// a string attribute set from bytes (up to a NUL: what C passes)
    fn set_bytes(f: GetSetTakeString, obj: *mut c_void, parm: &str, value: &[u8]) -> bool {
        let end = value.iter().position(|&c| c == 0).unwrap_or(value.len());
        let (Ok(parm), Ok(value)) = (CString::new(parm), CString::new(&value[..end])) else { return false };
        unsafe { f(obj, parm.as_ptr(), value.as_ptr() as *mut c_char, true) }
    }
    fn set_string(f: GetSetTakeString, obj: *mut c_void, parm: &str, value: &str) -> bool {
        let (Ok(parm), Ok(value)) = (CString::new(parm), CString::new(value)) else { return false };
        // (set: REAPER copies the string it's given)
        unsafe { f(obj, parm.as_ptr(), value.as_ptr() as *mut c_char, true) }
    }
}

impl Host for ReaperHost {
    fn clip_get(&self, clip: Clip, key: &str) -> Option<String> {
        self.get_string(self.take_string?, clip.0, &format!("P_EXT:{key}"))
    }

    fn clip_get_bytes(&self, clip: Clip, key: &str) -> Option<Vec<u8>> {
        self.get_bytes(self.take_string?, clip.0, &format!("P_EXT:{key}"))
    }

    fn clip_set(&self, clip: Clip, key: &str, value: &str) -> bool {
        let Some(f) = self.take_string else { return false };
        Self::set_string(f, clip.0, &format!("P_EXT:{key}"), value)
    }

    fn clip_set_bytes(&self, clip: Clip, key: &str, value: &[u8]) -> bool {
        let Some(f) = self.take_string else { return false };
        Self::set_bytes(f, clip.0, &format!("P_EXT:{key}"), value)
    }

    fn clip_store(&self) -> bool {
        self.take_string.is_some() && self.realloc_register.is_some() && self.realloc_clear.is_some()
    }

    fn midi_hash(&self, clip: Clip) -> Option<String> {
        let f = self.hash?;
        let mut buf = vec![0u8; 4096];
        unsafe {
            if !f(clip.0, false, buf.as_mut_ptr() as *mut c_char, buf.len() as c_int) { return None; }
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf8_lossy(&buf[..end]).into_owned())
    }

    fn ccs(&self, clip: Clip) -> Vec<Cc> {
        let (Some(count), Some(get)) = (self.count, self.get_cc) else { return Vec::new() };
        let (mut notes, mut ccs, mut texts) = (0, 0, 0);
        unsafe { count(clip.0, &mut notes, &mut ccs, &mut texts) };
        let mut out = Vec::with_capacity(ccs.max(0) as usize);
        for i in 0..ccs {
            let mut e = Cc { index: i, selected: false, muted: false, ppq: 0.0, chanmsg: 0, chan: 0, msg2: 0, msg3: 0, shape: 0, tension: 0.0 };
            let ok = unsafe { get(clip.0, i, &mut e.selected, &mut e.muted, &mut e.ppq, &mut e.chanmsg, &mut e.chan, &mut e.msg2, &mut e.msg3) };
            if !ok { continue; }
            if let Some(shape) = self.cc_shape {
                unsafe { shape(clip.0, i, &mut e.shape, &mut e.tension) };
            }
            out.push(e);
        }
        out
    }

    fn cc_insert(&self, clip: Clip, e: &Cc) -> bool {
        let Some(f) = self.insert_cc else { return false };
        unsafe { f(clip.0, e.selected, e.muted, e.ppq, e.chanmsg, e.chan, e.msg2, e.msg3) }
    }

    fn cc_delete(&self, clip: Clip, index: i32) -> bool {
        let Some(f) = self.delete_cc else { return false };
        unsafe { f(clip.0, index) }
    }

    fn cc_set_shape(&self, clip: Clip, index: i32, shape: i32, tension: f64) -> bool {
        let Some(f) = self.set_cc_shape else { return false };
        let no_sort = true;
        unsafe { f(clip.0, index, shape, tension, &no_sort) }
    }

    fn cc_sort(&self, clip: Clip) {
        if let Some(f) = self.sort { unsafe { f(clip.0) }; }
    }

    fn cc_move(&self, clip: Clip, index: i32, ppq: f64) -> bool {
        let Some(f) = self.set_cc else { return false };
        let no_sort = true;
        let none = std::ptr::null();
        unsafe { f(clip.0, index, std::ptr::null(), std::ptr::null(), &ppq, none, none, none, none, &no_sort) }
    }

    fn clip_track(&self, clip: Clip) -> Option<Track> {
        let p = unsafe { (self.take_track?)(clip.0) };
        (!p.is_null()).then_some(Track(p))
    }

    fn clip_id(&self, clip: Clip) -> Option<String> { self.get_string(self.take_string?, clip.0, "GUID") }

    fn clip_span(&self, clip: Clip) -> Option<(f64, f64)> {
        let item = unsafe { (self.take_item?)(clip.0) };
        if item.is_null() { return None; }
        let (v, q) = (self.item_value?, self.time_to_qn?);
        unsafe {
            let pos = v(item, c"D_POSITION".as_ptr());
            let len = v(item, c"D_LENGTH".as_ptr());
            Some((q(std::ptr::null_mut(), pos), q(std::ptr::null_mut(), pos + len)))
        }
    }

    fn clip_qn(&self, clip: Clip, ppq: f64) -> Option<f64> { unsafe { Some((self.ppq_to_qn?)(clip.0, ppq)) } }

    fn clip_ppq(&self, clip: Clip, qn: f64) -> Option<f64> { unsafe { Some((self.qn_to_ppq?)(clip.0, qn)) } }

    fn notes(&self, clip: Clip) -> Vec<Note> {
        let (Some(count), Some(get)) = (self.count, self.get_note) else { return Vec::new() };
        let (mut notes, mut ccs, mut texts) = (0, 0, 0);
        unsafe { count(clip.0, &mut notes, &mut ccs, &mut texts) };
        let mut out = Vec::with_capacity(notes.max(0) as usize);
        for i in 0..notes {
            let mut n = Note { selected: false, muted: false, start: 0.0, end: 0.0, chan: 0, pitch: 0, vel: 0 };
            let ok = unsafe { get(clip.0, i, &mut n.selected, &mut n.muted, &mut n.start, &mut n.end, &mut n.chan, &mut n.pitch, &mut n.vel) };
            if ok { out.push(n) }
        }
        out
    }

    fn note(&self, clip: Clip, index: i32) -> Option<Note> {
        let get = self.get_note?;
        if index < 0 { return None }
        let mut n = Note { selected: false, muted: false, start: 0.0, end: 0.0, chan: 0, pitch: 0, vel: 0 };
        let ok = unsafe { get(clip.0, index, &mut n.selected, &mut n.muted, &mut n.start, &mut n.end, &mut n.chan, &mut n.pitch, &mut n.vel) };
        ok.then_some(n)
    }

    fn track_get(&self, track: Track, key: &str) -> Option<String> {
        self.get_string(self.track_string?, track.0, &format!("P_EXT:{key}"))
    }

    fn track_get_bytes(&self, track: Track, key: &str) -> Option<Vec<u8>> {
        self.get_bytes(self.track_string?, track.0, &format!("P_EXT:{key}"))
    }

    fn track_set(&self, track: Track, key: &str, value: &str) -> bool {
        let Some(f) = self.track_string else { return false };
        Self::set_string(f, track.0, &format!("P_EXT:{key}"), value)
    }

    fn track_set_bytes(&self, track: Track, key: &str, value: &[u8]) -> bool {
        let Some(f) = self.track_string else { return false };
        Self::set_bytes(f, track.0, &format!("P_EXT:{key}"), value)
    }

    fn master_track(&self) -> Option<Track> {
        let p = unsafe { (self.master_track?)(std::ptr::null_mut()) };
        if p.is_null() { None } else { Some(Track(p)) }
    }

    fn project_set_bytes(&self, section: &str, key: &str, value: &[u8]) -> bool {
        let Some(f) = self.set_proj_ext else { return false };
        let end = value.iter().position(|&c| c == 0).unwrap_or(value.len());
        let (Ok(sec), Ok(key), Ok(value)) = (CString::new(section), CString::new(key), CString::new(&value[..end])) else { return false };
        unsafe { f(std::ptr::null_mut(), sec.as_ptr(), key.as_ptr(), value.as_ptr()) };
        true
    }

    fn project_get(&self, section: &str, key: &str) -> Option<String> {
        self.project_get_bytes(section, key).map(|b| String::from_utf8_lossy(&b).into_owned())
    }

    fn project_get_bytes(&self, section: &str, key: &str) -> Option<Vec<u8>> {
        let f = self.proj_ext?;
        let (sec, key) = (CString::new(section).ok()?, CString::new(key).ok()?);
        let mut own = vec![0u8; FIRST_BUFFER];
        let mut ptr = own.as_mut_ptr() as *mut c_char;
        let mut size = own.len() as c_int;
        unsafe {
            // (valOutNeedBig: registered, so a longer value comes back whole, in REAPER's buffer;
            // without the registration, the first buffer's worth)
            let reg = self.realloc_register.zip(self.realloc_clear);
            let tok = reg.map(|(r, _)| r(&mut ptr, &mut size));
            f(std::ptr::null_mut(), sec.as_ptr(), key.as_ptr(), ptr, size);
            let text = if !ptr.is_null() && size > 0 {
                let bytes = std::slice::from_raw_parts(ptr as *const u8, size as usize);
                let end = bytes.iter().position(|&c| c == 0).unwrap_or(bytes.len());
                Some(bytes[..end].to_vec())
            } else {
                None
            };
            if let (Some(tok), Some((_, clear))) = (tok, reg) { clear(tok) }
            text.filter(|t| !t.is_empty())
        }
    }

    fn setting_set(&self, section: &str, key: &str, value: &str) -> bool {
        let Some(f) = self.set_ext else { return false };
        let (Ok(sec), Ok(key), Ok(v)) = (CString::new(section), CString::new(key), CString::new(value)) else { return false };
        unsafe { f(sec.as_ptr(), key.as_ptr(), v.as_ptr(), true) };
        true
    }
    fn setting_get(&self, section: &str, key: &str) -> Option<String> {
        let f = self.ext?;
        let (sec, key) = (CString::new(section).ok()?, CString::new(key).ok()?);
        let p = unsafe { f(sec.as_ptr(), key.as_ptr()) };
        if p.is_null() { return None; }
        let t = unsafe { std::ffi::CStr::from_ptr(p) }.to_string_lossy().into_owned();
        Some(t).filter(|t| !t.is_empty())
    }

    fn midi_raw(&self, clip: Clip) -> Option<Vec<u8>> {
        let (f, reg, clear) = (self.get_all?, self.realloc_register?, self.realloc_clear?);
        // (a "NeedBig" buffer, as a stored value's: registered, REAPER handing back a longer one
        // of its own when it needs to; the size given is the buffer's, the one back the data's)
        let mut own = vec![0u8; 65536];
        let mut ptr = own.as_mut_ptr() as *mut c_char;
        let mut cap = own.len() as c_int;
        unsafe {
            let tok = reg(&mut ptr, &mut cap);
            let mut size = cap;
            let ok = f(clip.0, ptr, &mut size);
            let out = (ok && !ptr.is_null() && size >= 0 && size <= cap)
                .then(|| std::slice::from_raw_parts(ptr as *const u8, size as usize).to_vec());
            clear(tok);
            out
        }
    }

    fn set_midi_raw(&self, clip: Clip, raw: &[u8]) -> bool {
        let Some(f) = self.set_all else { return false };
        let ok = unsafe { f(clip.0, raw.as_ptr() as *const c_char, raw.len() as c_int) };
        if ok { if let Some(s) = self.sort { unsafe { s(clip.0) }; } }
        ok
    }

    fn notes_hash(&self, clip: Clip) -> Option<String> {
        let f = self.hash?;
        let mut buf = vec![0u8; 4096];
        unsafe { if !f(clip.0, true, buf.as_mut_ptr() as *mut c_char, buf.len() as c_int) { return None; } }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf8_lossy(&buf[..end]).into_owned())
    }

    fn select_all(&self, clip: Clip, sel: bool) {
        if let Some(f) = self.select_all { unsafe { f(clip.0, sel) } }
    }

    fn note_select(&self, clip: Clip, index: i32, sel: bool) -> bool {
        let Some(f) = self.set_note else { return false };
        let no_sort = true;
        let n = std::ptr::null();
        unsafe { f(clip.0, index, &sel, n as *const bool, n as *const f64, n as *const f64, n as *const c_int, n as *const c_int, n as *const c_int, &no_sort) }
    }

    fn track_clips(&self, track: Track) -> Vec<Clip> { self.track_items(track).into_iter().map(|(_, c)| c).collect() }

    fn track_items(&self, track: Track) -> Vec<(i32, Clip)> {
        let (Some(count), Some(item), Some(take)) = (self.count_items, self.track_item, self.active_take) else { return Vec::new() };
        let mut out = Vec::new();
        unsafe {
            for i in 0..count(track.0) {
                let it = item(track.0, i);
                if it.is_null() { continue; }
                let tk = take(it);
                if tk.is_null() || self.take_is_midi.is_some_and(|m| !m(tk)) { continue; }
                out.push((i, Clip(tk)));
            }
        }
        out
    }

    fn clip_muted(&self, clip: Clip) -> bool {
        let (Some(item_of), Some(v)) = (self.take_item, self.item_value) else { return false };
        unsafe {
            let item = item_of(clip.0);
            !item.is_null() && v(item, c"B_MUTE".as_ptr()) >= 0.5
        }
    }

    fn measure(&self, i: i32) -> Option<(f64, f64, i32, i32)> {
        let f = self.measure_info?;
        let (mut qs, mut qe, mut num, mut den, mut tempo) = (0.0, 0.0, 0, 0, 0.0);
        unsafe { f(std::ptr::null_mut(), i, &mut qs, &mut qe, &mut num, &mut den, &mut tempo) };
        Some((qs, qe, num, den))
    }

    fn qn_measure(&self, q: f64) -> Option<(i32, f64, f64)> {
        let f = self.qn_measures?;
        let (mut qs, mut qe) = (0.0, 0.0);
        let m = unsafe { f(std::ptr::null_mut(), q, &mut qs, &mut qe) };
        Some((m, qs, qe))
    }

    fn tempo_markers(&self) -> Option<Vec<(f64, bool)>> {
        let (count, get) = (self.count_tempo?, self.get_tempo?);
        let n = unsafe { count(std::ptr::null_mut()) };
        let mut out = Vec::with_capacity(n.max(0) as usize);
        for i in 0..n {
            let (mut time, mut meas, mut beat, mut bpm, mut num, mut den, mut lin) = (0.0, 0, 0.0, 0.0, 0, 0, false);
            unsafe { get(std::ptr::null_mut(), i, &mut time, &mut meas, &mut beat, &mut bpm, &mut num, &mut den, &mut lin) };
            out.push((time, lin));
        }
        Some(out)
    }

    fn time_qn(&self, t: f64) -> Option<f64> { unsafe { Some((self.time_to_qn?)(std::ptr::null_mut(), t)) } }

    fn qn_time(&self, q: f64) -> Option<f64> { unsafe { Some((self.qn_to_time?)(std::ptr::null_mut(), q)) } }

    fn track_at(&self, i: i32) -> Option<Track> {
        let t = unsafe { (self.get_track?)(std::ptr::null_mut(), i) };
        (!t.is_null()).then_some(Track(t))
    }

    fn track_parent(&self, track: Track) -> Option<Track> {
        let t = unsafe { (self.parent_track?)(track.0) };
        (!t.is_null()).then_some(Track(t))
    }

    fn track_name(&self, track: Track) -> Option<String> {
        self.track_name_bytes(track).map(|b| String::from_utf8_lossy(&b).into_owned())
    }

    fn track_name_bytes(&self, track: Track) -> Option<Vec<u8>> {
        let f = self.track_name?;
        let mut buf = vec![0u8; 4096];
        if !unsafe { f(track.0, buf.as_mut_ptr() as *mut c_char, buf.len() as c_int) } { return None }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        buf.truncate(end);
        Some(buf)
    }

    fn track_guid(&self, track: Track) -> Option<String> {
        self.get_string(self.track_string?, track.0, "GUID").filter(|g| !g.is_empty())
    }

    fn track_fx(&self, track: Track) -> Option<Vec<String>> {
        let (count, name) = (self.fx_count?, self.fx_name?);
        let text = |buf: &[u8]| { let e = buf.iter().position(|&c| c == 0).unwrap_or(buf.len()); String::from_utf8_lossy(&buf[..e]).into_owned() };
        let mut out = Vec::new();
        for fx in 0..unsafe { count(track.0) } {
            let mut buf = vec![0u8; 4096];
            let ok = self.fx_named.is_some_and(|f| unsafe { f(track.0, fx, c"fx_ident".as_ptr(), buf.as_mut_ptr() as *mut c_char, buf.len() as c_int) });
            let mut ident = if ok { text(&buf) } else { String::new() };
            if ident.is_empty() {
                let mut buf = vec![0u8; 4096];
                unsafe { name(track.0, fx, buf.as_mut_ptr() as *mut c_char, buf.len() as c_int) };
                ident = text(&buf);
            }
            out.push(ident);
        }
        Some(out)
    }

    fn track_fx_param(&self, track: Track, fx: i32, param: i32) -> Option<f64> {
        let (mut lo, mut hi) = (0.0, 0.0);
        Some(unsafe { (self.fx_param?)(track.0, fx, param, &mut lo, &mut hi) })
    }

    fn track_count(&self) -> Option<i32> { Some(unsafe { (self.count_tracks?)(std::ptr::null_mut()) }) }

    fn track_value(&self, track: Track, key: &str) -> Option<f64> {
        let key = CString::new(key).ok()?;
        Some(unsafe { (self.track_value?)(track.0, key.as_ptr()) })
    }

    fn track_instrument(&self, track: Track) -> Option<i32> { Some(unsafe { (self.fx_instrument?)(track.0) }) }

    fn editor_clip(&self) -> Option<Clip> {
        let editor = unsafe { (self.editor_active?)() };
        if editor.is_null() { return None }
        let take = unsafe { (self.editor_take?)(editor) };
        if take.is_null() { return None }
        // (a take the editor is closing on: REAPER's own check, as the Lua's ValidatePtr)
        if let Some(v) = self.validate {
            if !unsafe { v(take, c"MediaItem_Take*".as_ptr()) } { return None }
        }
        Some(Clip(take))
    }


    fn items(&self, track: Track) -> Option<Vec<Item>> {
        let (count, item, take, v) = (self.count_items?, self.track_item?, self.active_take?, self.item_value?);
        let mut out = Vec::new();
        unsafe {
            for i in 0..count(track.0) {
                let it = item(track.0, i);
                if it.is_null() { continue; }
                let val = |k: &std::ffi::CStr| v(it, k.as_ptr());
                let tk = take(it);
                let midi = !tk.is_null() && self.take_is_midi.is_none_or(|m| m(tk));
                out.push(Item { id: ItemId(it), pos: val(c"D_POSITION"), len: val(c"D_LENGTH"), mute: val(c"B_MUTE"), loop_src: val(c"B_LOOPSRC"),
                                take: (!tk.is_null()).then_some((Clip(tk), midi)) });
            }
        }
        Some(out)
    }

    fn clip_value(&self, clip: Clip, key: &str) -> Option<f64> {
        let key = CString::new(key).ok()?;
        Some(unsafe { (self.take_value?)(clip.0, key.as_ptr()) })
    }

    fn selected_notes(&self, clip: Clip) -> Option<Vec<i32>> {
        let f = self.enum_sel?;
        let mut out = Vec::new();
        let mut i = unsafe { f(clip.0, -1) };
        while i >= 0 && out.len() < 10_000_000 {
            out.push(i);
            i = unsafe { f(clip.0, i) };
        }
        Some(out)
    }

    fn tempo_map(&self) -> Option<(f64, i32, Vec<[f64; 7]>)> {
        let (count, get) = (self.count_tempo?, self.get_tempo?);
        let bpm = unsafe { (self.master_tempo?)() };
        let (mut num, mut den, mut tempo) = (0, 0, 0.0);
        unsafe { (self.timesig_at?)(std::ptr::null_mut(), 0.0, &mut num, &mut den, &mut tempo) };
        let n = unsafe { count(std::ptr::null_mut()) };
        let mut out = Vec::with_capacity(n.max(0) as usize);
        for i in 0..n {
            let (mut time, mut meas, mut beat, mut b, mut nu, mut de, mut lin) = (0.0, 0, 0.0, 0.0, 0, 0, false);
            unsafe { get(std::ptr::null_mut(), i, &mut time, &mut meas, &mut beat, &mut b, &mut nu, &mut de, &mut lin) };
            out.push([time, meas as f64, beat, b, nu as f64, de as f64, lin as i32 as f64]);
        }
        Some((bpm, num, out))
    }

    fn tempo_count(&self) -> Option<i32> { Some(unsafe { (self.count_tempo?)(std::ptr::null_mut()) }) }

    fn tempo_marker(&self, i: i32) -> Option<TempoMarker> {
        let get = self.get_tempo?;
        let mut m = TempoMarker { time: 0.0, measure: 0, beat: 0.0, bpm: 0.0, num: 0, den: 0, lin: false };
        let ok = unsafe { get(std::ptr::null_mut(), i, &mut m.time, &mut m.measure, &mut m.beat, &mut m.bpm, &mut m.num, &mut m.den, &mut m.lin) };
        ok.then_some(m)
    }

    fn tempo_set(&self, i: i32, time: f64, measure: i32, beat: f64, bpm: f64, num: i32, den: i32, lin: bool) -> bool {
        let Some(f) = self.set_tempo else { return false };
        unsafe { f(std::ptr::null_mut(), i, time, measure, beat, bpm, num, den, lin) }
    }

    fn tempo_delete(&self, i: i32) -> bool {
        let Some(f) = self.delete_tempo else { return false };
        unsafe { f(std::ptr::null_mut(), i) }
    }

    fn tempo_find(&self, time: f64) -> Option<i32> { Some(unsafe { (self.find_tempo?)(std::ptr::null_mut(), time) }) }

    fn tempo_flag(&self, i: i32, set: Option<i32>) -> Option<i32> {
        Some(unsafe { (self.tempo_flag?)(std::ptr::null_mut(), i, set.unwrap_or(0), set.is_some()) })
    }

    fn tempo_basis(&self, i: i32, set: Option<f64>) -> Option<f64> {
        Some(unsafe { (self.tempo_basis?)(std::ptr::null_mut(), i, set.unwrap_or(0.0), set.is_some()) })
    }

    fn measure_tempo(&self, i: i32) -> Option<f64> {
        let f = self.measure_info?;
        let (mut qs, mut qe, mut num, mut den, mut tempo) = (0.0, 0.0, 0, 0, 0.0);
        unsafe { f(std::ptr::null_mut(), i, &mut qs, &mut qe, &mut num, &mut den, &mut tempo) };
        Some(tempo)
    }

    fn item_set(&self, item: ItemId, key: &str, value: f64) -> bool {
        let (Some(f), Ok(key)) = (self.set_item_value, CString::new(key)) else { return false };
        unsafe { f(item.0, key.as_ptr(), value) }
    }

    fn update_timeline(&self) {
        if let Some(f) = self.update_timeline { unsafe { f() } }
    }

    fn item_value(&self, item: ItemId, key: &str) -> Option<f64> {
        let key = CString::new(key).ok()?;
        Some(unsafe { (self.item_value?)(item.0, key.as_ptr()) })
    }

    fn item_extents(&self, item: ItemId, qs: f64, qe: f64) -> bool {
        let Some(f) = self.item_extents else { return false };
        unsafe { f(item.0, qs, qe) }
    }

    fn clip_value_set(&self, clip: Clip, key: &str, value: f64) -> bool {
        let (Some(f), Ok(key)) = (self.set_take_value, CString::new(key)) else { return false };
        unsafe { f(clip.0, key.as_ptr(), value) }
    }

    fn insert_time(&self, time: f64, len: f64) -> bool {
        let (Some(range), Some(cmd)) = (self.loop_range, self.main_command) else { return false };
        let (mut s0, mut e0) = (0.0, 0.0);
        unsafe {
            range(false, false, &mut s0, &mut e0, false);
            let (mut s, mut e) = (time, time + len);
            range(true, false, &mut s, &mut e, false);
            cmd(40200, 0);                       // (Time selection: Insert empty space at time selection)
            range(true, false, &mut s0, &mut e0, false);
        }
        true
    }

    fn track_insert(&self, i: i32) -> Option<Track> {
        unsafe { (self.insert_track?)(i, false) };
        self.track_at(i)
    }

    fn track_value_set(&self, track: Track, key: &str, value: f64) -> bool {
        let (Some(f), Ok(key)) = (self.set_track_value, CString::new(key)) else { return false };
        unsafe { f(track.0, key.as_ptr(), value) }
    }

    fn track_name_set(&self, track: Track, name: &[u8]) -> bool {
        let (Some(f), Ok(name)) = (self.track_string, CString::new(name)) else { return false };
        // (set: REAPER copies the string it's given)
        unsafe { f(track.0, c"P_NAME".as_ptr(), name.as_ptr() as *mut c_char, true) }
    }

    fn midi_item_new(&self, track: Track, start: f64, end: f64) -> Option<(ItemId, Clip)> {
        let qn = false;
        let item = unsafe { (self.new_midi_item?)(track.0, start, end, &qn) };
        if item.is_null() { return None }
        let take = unsafe { (self.active_take?)(item) };
        (!take.is_null()).then_some((ItemId(item), Clip(take)))
    }

    fn midi_send(&self, from: Track, to: Track) -> bool {
        let (Some(create), Some(set)) = (self.create_send, self.set_send_value) else { return false };
        unsafe {
            let send = create(from.0, to.0);
            if send < 0 { return false }
            set(from.0, 0, send, c"I_SRCCHAN".as_ptr(), -1.0);     // (MIDI only)
            set(from.0, 0, send, c"I_MIDIFLAGS".as_ptr(), 0.0);    // (every channel, as it is)
        }
        true
    }

    fn update_tracks(&self) {
        if let Some(f) = self.adjust_windows { unsafe { f(false) } }
    }

    fn now(&self) -> Option<f64> { Some(unsafe { (self.time_precise?)() }) }

    fn play_state(&self) -> Option<i32> { Some(unsafe { (self.play_state?)() }) }

    fn edit_cursor(&self) -> Option<f64> { Some(unsafe { (self.cursor?)() }) }
    fn play_cursor(&self) -> Option<f64> { Some(unsafe { (self.play_at?)() }) }

    fn set_edit_cursor(&self, t: f64, view: bool, play: bool) {
        if let Some(f) = self.set_cursor { unsafe { f(t, view, play) } }
    }
    fn play_on_from(&self, t: f64, at_end: bool) -> bool {
        let (Some(set), Some(cursor)) = (self.set_cursor, self.cursor) else { return false };
        if at_end {
            // (as SWS's region playlist does: REAPER's option "smooth seek", for one bar, until play_on_done puts it back)
            let (Some(on), Some(bars)) = (self.config_int("smoothseek"), self.config_int("smoothseekmeas")) else { return false };
            let mut kept = SEEK_KEPT.lock().unwrap();
            unsafe {
                if kept.is_none() { *kept = Some((*on, *bars)) }
                (*on, *bars) = (1, 1);
            }
        }
        let hold = |by: c_int| if let Some(f) = self.hold_refresh { unsafe { f(by) } };
        hold(1);
        unsafe {
            let was = cursor();
            set(t, false, true);
            set(was, false, false);
        }
        hold(-1);
        true
    }
    fn play_on_done(&self) {
        if let (Some(was), Some(on), Some(bars)) = (SEEK_KEPT.lock().unwrap().take(), self.config_int("smoothseek"), self.config_int("smoothseekmeas")) {
            unsafe { (*on, *bars) = was }
        }
    }
    fn project_dirty(&self) {
        if let Some(f) = self.dirty { unsafe { f(std::ptr::null_mut()) } }
    }

    fn stop(&self) {
        if let Some(f) = self.on_stop { unsafe { f() } }
    }

    fn midi_out(&self, a: i32, b: i32, c: i32) -> bool {
        let Some(f) = self.stuff_midi else { return false };
        unsafe { f(0, a, b, c) };
        true
    }

    fn midi_in(&self, i: i32) -> Option<(i64, Vec<u8>, i64)> {
        let f = self.recent_input?;
        let mut buf = [0u8; 256];
        let (mut size, mut ts, mut dev, mut pos, mut loops) = (buf.len() as c_int, 0, 0, 0.0, 0);
        let seq = unsafe { f(i, buf.as_mut_ptr() as *mut c_char, &mut size, &mut ts, &mut dev, &mut pos, &mut loops) };
        let n = (size.max(0) as usize).min(buf.len());
        Some((seq as i64, buf[..n].to_vec(), ts as i64))
    }

    fn render_audio(&self, path: &str, start: f64, end: f64, solo: Option<&[Track]>) -> bool {
        let (Some(num), Some(text), Some(cmd)) = (self.project_info, self.project_string, self.main_command) else { return false };
        // (the settings read whole, or none changed: one read short would be put back empty)
        if self.realloc_register.is_none() || self.realloc_clear.is_none() { return false }
        let file = std::path::Path::new(path);
        let (Some(dir), Some(stem)) = (file.parent().and_then(|d| d.to_str()), file.file_stem().and_then(|s| s.to_str())) else { return false };
        if !file.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav")) || end.partial_cmp(&start) != Some(std::cmp::Ordering::Greater) { return false }
        // (REAPER asks before writing over a file)
        let _ = std::fs::remove_file(file);
        let proj = std::ptr::null_mut();
        // what the render is: the master mix of the range given, nothing added to the project, no normalizing or
        // fades, no second format
        let nums: [(&std::ffi::CStr, f64); 9] = [(c"RENDER_SETTINGS", 0.0), (c"RENDER_BOUNDSFLAG", 0.0), (c"RENDER_STARTPOS", start),
            (c"RENDER_ENDPOS", end), (c"RENDER_SRATE", 48000.0), (c"RENDER_CHANNELS", 2.0), (c"RENDER_TAILFLAG", 0.0),
            (c"RENDER_ADDTOPROJ", 0.0), (c"RENDER_NORMALIZE", 0.0)];
        let texts: [(&str, &str); 4] = [("RENDER_FILE", dir), ("RENDER_PATTERN", stem), ("RENDER_FORMAT", WAV16), ("RENDER_FORMAT2", "")];
        let nums_were: Vec<f64> = nums.iter().map(|(k, _)| unsafe { num(proj, k.as_ptr(), 0.0, false) }).collect();
        let texts_were: Vec<Vec<u8>> = texts.iter().map(|(k, _)| self.get_bytes(text, proj, k).unwrap_or_default()).collect();
        // every track's solo, and the part's alone
        let solos_were: Vec<(Track, f64)> = match solo {
            Some(_) => (0..self.track_count().unwrap_or(0)).filter_map(|i| self.track_at(i)).map(|t| (t, self.track_value(t, "I_SOLO").unwrap_or(0.0))).collect(),
            None => vec![],
        };
        let hold = |by: c_int| if let Some(f) = self.hold_refresh { unsafe { f(by) } };
        hold(1);
        if let Some(only) = solo {
            for (t, was) in &solos_were { if *was != 0.0 { self.track_value_set(*t, "I_SOLO", 0.0); } }
            for t in only { self.track_value_set(*t, "I_SOLO", 2.0); }
        }
        unsafe {
            for (k, v) in &nums { num(proj, k.as_ptr(), *v, true); }
            for (k, v) in &texts { Self::set_string(text, proj, k, v); }
        }
        hold(-1);
        // (File: Render project, using the most recent render settings, auto-close render dialog: it returns once written)
        unsafe { cmd(42230, 0) };
        hold(1);
        unsafe {
            for ((k, _), v) in nums.iter().zip(&nums_were) { num(proj, k.as_ptr(), *v, true); }
            for ((k, _), v) in texts.iter().zip(&texts_were) { Self::set_bytes(text, proj, k, v); }
        }
        for (t, was) in &solos_were { self.track_value_set(*t, "I_SOLO", *was); }
        hold(-1);
        file.is_file()
    }

    fn sample_rate(&self) -> Option<f64> {
        let f = self.device_info?;
        let mut buf = [0u8; 64];
        if !unsafe { f(c"SRATE".as_ptr(), buf.as_mut_ptr() as *mut c_char, buf.len() as c_int) } { return None }
        let e = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        std::str::from_utf8(&buf[..e]).ok()?.trim().parse().ok()
    }

    fn selected_items(&self) -> Option<Vec<ItemId>> {
        let (count, get) = (self.count_sel_items?, self.get_sel_item?);
        let n = unsafe { count(std::ptr::null_mut()) };
        Some((0..n).map(|i| unsafe { get(std::ptr::null_mut(), i) }).filter(|p| !p.is_null()).map(ItemId).collect())
    }

    fn item_take(&self, item: ItemId) -> Option<(Clip, bool)> {
        let take = unsafe { (self.active_take?)(item.0) };
        if take.is_null() { return None }
        Some((Clip(take), unsafe { (self.take_is_midi?)(take) }))
    }

    fn track_valid(&self, track: Track) -> bool {
        match self.validate {
            Some(v) => unsafe { v(track.0, c"MediaTrack*".as_ptr()) },
            None => !track.0.is_null(),
        }
    }

    fn undo_begin(&self) {
        if let Some(f) = self.undo_begin { unsafe { f(std::ptr::null_mut()) } }
    }

    fn undo_end(&self, name: &str, flags: i32) {
        let (Some(f), Ok(name)) = (self.undo_end, CString::new(name.replace('\0', ""))) else { return };
        unsafe { f(std::ptr::null_mut(), name.as_ptr(), flags) }
    }

    fn undo_point(&self, name: &str, flags: i32) {
        let (Some(f), Ok(name)) = (self.undo_point, CString::new(name.replace('\0', ""))) else { return };
        unsafe { f(name.as_ptr(), flags, -1) }
    }

    fn change_count(&self) -> Option<i64> { Some(unsafe { (self.change_count?)(std::ptr::null_mut()) } as i64) }
}

/// REAPER's functions, found through its GetFunc, for the editor and its core (score_ffi), from now on (the
/// extension's entry point, before the core's API is registered)
///
/// # Safety
/// `get` must be REAPER's GetFunc, or one handing out functions of REAPER's signatures (the tests').
pub unsafe fn install(get: GetFunc) {
    score_ffi::app::shell(Some(get));
    score_ffi::install_any(Some(Box::leak(Box::new(ReaperHost::new(get)))));
}
/// install for the tests (tools/luaenv.py: the fake REAPER's functions; none: no host); not registered with REAPER
#[no_mangle]
pub unsafe extern "C" fn ScoreCore_SetHost(get: Option<GetFunc>) {
    match get { Some(g) => install(g), None => { score_ffi::app::shell(None); score_ffi::install_any(None) } }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    // A REAPER of its own: one take, its P_EXT and CCs, with REAPER's NeedBig buffers (a value
    // longer than the buffer handed back in a new one, freed by realloc_cmd_clear).
    thread_local! {
        static EXT: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
        static REG: RefCell<Vec<(*mut *mut c_char, *mut c_int, Option<Vec<u8>>)>> = const { RefCell::new(Vec::new()) };
    }
    unsafe extern "C" fn take_string(_: *mut c_void, parm: *const c_char, buf: *mut c_char, set: bool) -> bool {
        let parm = std::ffi::CStr::from_ptr(parm).to_string_lossy().into_owned();
        if set {
            let v = std::ffi::CStr::from_ptr(buf).to_string_lossy().into_owned();
            EXT.with(|e| e.borrow_mut().insert(parm, v));
            return true;
        }
        let v = EXT.with(|e| e.borrow().get(&parm).cloned()).unwrap_or_default();
        REG.with(|r| {
            let mut r = r.borrow_mut();
            let reg = r.iter_mut().rev().find(|x| *x.0 == buf).expect("an unregistered NeedBig buffer");
            let mut bytes = v.into_bytes();
            bytes.push(0);
            if bytes.len() > *reg.1 as usize {
                let mut big = bytes.clone();
                *reg.0 = big.as_mut_ptr() as *mut c_char;
                *reg.1 = big.len() as c_int;
                reg.2 = Some(big);
            } else {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), buf as *mut u8, bytes.len());
            }
        });
        true
    }
    unsafe extern "C" fn proj_ext(_: *mut c_void, _: *const c_char, key: *const c_char, buf: *mut c_char, sz: c_int) -> c_int {
        // (a value as long as its key says: "len:<n>", bytes 1..=n; registered buffers as REAPER's)
        let key = std::ffi::CStr::from_ptr(key).to_string_lossy().into_owned();
        let n: usize = key.strip_prefix("len:").and_then(|n| n.parse().ok()).unwrap_or(0);
        let mut bytes: Vec<u8> = (0..n).map(|i| (i % 255 + 1) as u8).collect();
        bytes.push(0);
        REG.with(|r| {
            let mut r = r.borrow_mut();
            match r.iter_mut().rev().find(|x| *x.0 == buf) {
                Some(reg) if bytes.len() > *reg.1 as usize => {
                    let mut big = bytes.clone();
                    *reg.0 = big.as_mut_ptr() as *mut c_char;
                    *reg.1 = big.len() as c_int;
                    reg.2 = Some(big);
                }
                _ => std::ptr::copy_nonoverlapping(bytes.as_ptr(), buf as *mut u8, bytes.len().min(sz as usize)),
            }
        });
        n as c_int
    }
    unsafe extern "C" fn register(p: *mut *mut c_char, s: *mut c_int) -> c_int {
        REG.with(|r| { r.borrow_mut().push((p, s, None)); r.borrow().len() as c_int - 1 })
    }
    unsafe extern "C" fn clear(tok: c_int) { REG.with(|r| r.borrow_mut().truncate(tok as usize)); }
    unsafe extern "C" fn hash(_: *mut c_void, _: bool, out: *mut c_char, sz: c_int) -> bool {
        let h = b"abc\0";
        std::ptr::copy_nonoverlapping(h.as_ptr(), out as *mut u8, h.len().min(sz as usize));
        true
    }
    unsafe extern "C" fn count(_: *mut c_void, n: *mut c_int, c: *mut c_int, t: *mut c_int) -> c_int { *n = 0; *c = 2; *t = 0; 2 }
    unsafe extern "C" fn get_cc(_: *mut c_void, i: c_int, sel: *mut bool, muted: *mut bool, ppq: *mut f64, msg: *mut c_int,
                                chan: *mut c_int, m2: *mut c_int, m3: *mut c_int) -> bool {
        *sel = false; *muted = i == 1; *ppq = 960.0 * i as f64; *msg = 0xB0; *chan = i; *m2 = 11; *m3 = 64 + i;
        true
    }
    unsafe extern "C" fn get_func(name: *const c_char) -> *mut c_void {
        match std::ffi::CStr::from_ptr(name).to_bytes() {
            b"GetSetMediaItemTakeInfo_String" => take_string as *mut c_void,
            b"realloc_cmd_register_buf" => register as *mut c_void,
            b"realloc_cmd_clear" => clear as *mut c_void,
            b"MIDI_GetHash" => hash as *mut c_void,
            b"MIDI_CountEvts" => count as *mut c_void,
            b"MIDI_GetCC" => get_cc as *mut c_void,
            b"GetProjExtState" => proj_ext as *mut c_void,
            _ => std::ptr::null_mut(),
        }
    }

    #[test]
    fn reaper_host_on_reapers_functions() {
        let h = unsafe { ReaperHost::new(get_func) };
        let clip = Clip(std::ptr::null_mut());
        assert!(h.clip_store(), "a clip's stored values reachable");
        assert_eq!(h.clip_get(clip, "ScoreEditor.lanes"), None);
        assert!(h.clip_set(clip, "ScoreEditor.lanes", "short"));
        assert_eq!(h.clip_get(clip, "ScoreEditor.lanes").as_deref(), Some("short"));
        let long = "x".repeat(FIRST_BUFFER * 3 + 7);
        assert!(h.clip_set(clip, "ScoreEditor.lanes", &long));
        assert_eq!(h.clip_get(clip, "ScoreEditor.lanes"), Some(long), "a value longer than the first buffer");
        REG.with(|r| assert!(r.borrow().is_empty(), "every registration cleared"));
        assert_eq!(h.project_get_bytes("ScoreEditor", "len:0"), None);
        assert_eq!(h.project_get_bytes("ScoreEditor", "len:3"), Some(vec![1, 2, 3]));
        let long = h.project_get_bytes("ScoreEditor", &format!("len:{}", FIRST_BUFFER * 2 + 5)).unwrap();
        assert_eq!((long.len(), long[300], long[FIRST_BUFFER * 2]), (FIRST_BUFFER * 2 + 5, 46, ((FIRST_BUFFER * 2) % 255 + 1) as u8),
                   "a project value longer than the first buffer, whole, its bytes as they are");
        REG.with(|r| assert!(r.borrow().is_empty(), "every registration cleared"));
        assert_eq!(h.midi_hash(clip).as_deref(), Some("abc"));
        let ccs = h.ccs(clip);
        assert_eq!(ccs.len(), 2);
        assert_eq!((ccs[1].index, ccs[1].muted, ccs[1].ppq, ccs[1].chan, ccs[1].msg3, ccs[1].shape), (1, true, 960.0, 1, 65, 0));
    }

    #[test]
    fn missing_functions_answer_nothing() {
        unsafe extern "C" fn none(_: *const c_char) -> *mut c_void { std::ptr::null_mut() }
        let h = unsafe { ReaperHost::new(none) };
        let clip = Clip(std::ptr::null_mut());
        assert!(!h.clip_store(), "no clip store: a None from clip_get can't be told from none kept");
        assert_eq!(h.clip_get(clip, "k"), None);
        assert!(!h.clip_set(clip, "k", "v"));
        assert_eq!(h.midi_hash(clip), None);
        assert!(h.ccs(clip).is_empty());
        assert_eq!((h.tempo_count(), h.tempo_marker(0), h.tempo_find(1.0), h.tempo_flag(0, None), h.tempo_basis(0, Some(1.5))),
                   (None, None, None, None, None), "no tempo map");
        assert!(!h.tempo_set(-1, 0.0, -1, -1.0, 120.0, 0, 0, false) && !h.tempo_delete(0));
        assert!(!h.item_set(ItemId(std::ptr::null_mut()), "D_POSITION", 1.0));
        h.update_timeline();
        let (item, track) = (ItemId(std::ptr::null_mut()), Track(std::ptr::null_mut()));
        assert_eq!((h.item_value(item, "D_POSITION"), h.track_insert(0), h.midi_item_new(track, 0.0, 1.0)), (None, None, None));
        assert!(!h.item_extents(item, 0.0, 4.0) && !h.clip_value_set(clip, "D_STARTOFFS", 0.0) && !h.insert_time(1.0, 2.0));
        assert!(!h.track_value_set(track, "I_FOLDERDEPTH", 1.0) && !h.track_name_set(track, b"R.H.") && !h.midi_send(track, track));
        h.update_tracks();
        assert!(!h.render_audio("/tmp/x.wav", 0.0, 1.0, None));
    }

    // the tempo map's functions: what each is given, and its answers
    thread_local! {
        static CALLS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }
    unsafe extern "C" fn set_tempo(_: *mut c_void, i: c_int, t: f64, m: c_int, b: f64, bpm: f64, num: c_int, den: c_int, lin: bool) -> bool {
        CALLS.with(|c| c.borrow_mut().push(format!("set {i} {t} {m} {b} {bpm} {num}/{den} {lin}")));
        true
    }
    unsafe extern "C" fn flag(_: *mut c_void, i: c_int, f: c_int, set: bool) -> c_int {
        CALLS.with(|c| c.borrow_mut().push(format!("flag {i} {f} {set}")));
        if set { f } else { 3 }
    }
    unsafe extern "C" fn basis(_: *mut c_void, i: c_int, b: f64, set: bool) -> f64 {
        CALLS.with(|c| c.borrow_mut().push(format!("basis {i} {b} {set}")));
        if set { b } else { 1.0 }
    }
    unsafe extern "C" fn find_tempo(_: *mut c_void, t: f64) -> c_int { if t < 1.0 { -1 } else { 2 } }
    unsafe extern "C" fn tempo_funcs(name: *const c_char) -> *mut c_void {
        match std::ffi::CStr::from_ptr(name).to_bytes() {
            b"SetTempoTimeSigMarker" => set_tempo as *mut c_void,
            b"GetSetTempoTimeSigMarkerFlag" => flag as *mut c_void,
            b"GetSetTempoTimeSigMarkerBasis" => basis as *mut c_void,
            b"FindTempoTimeSigMarker" => find_tempo as *mut c_void,
            _ => std::ptr::null_mut(),
        }
    }

    #[test]
    fn tempo_map_writers() {
        let h = unsafe { ReaperHost::new(tempo_funcs) };
        assert!(h.tempo_set(-1, 2.5, -1, -1.0, 90.5, 3, 4, true));
        assert_eq!(h.tempo_flag(1, None), Some(3), "read");
        assert_eq!(h.tempo_flag(1, Some(5)), Some(5), "set");
        assert_eq!(h.tempo_basis(2, None), Some(1.0));
        assert_eq!(h.tempo_basis(2, Some(1.5)), Some(1.5));
        assert_eq!((h.tempo_find(0.5), h.tempo_find(3.0)), (Some(-1), Some(2)));
        assert_eq!(CALLS.with(|c| c.borrow().clone()),
                   ["set -1 2.5 -1 -1 90.5 3/4 true", "flag 1 0 false", "flag 1 5 true", "basis 2 0 false", "basis 2 1.5 true"]);
    }

    // time put in, tracks and items made: what each REAPER function is given
    fn call(s: String) { CALLS.with(|c| c.borrow_mut().push(s)) }
    unsafe extern "C" fn loop_range(set: bool, is_loop: bool, s: *mut f64, e: *mut f64, seek: bool) {
        if set { call(format!("range {} {} {is_loop} {seek}", *s, *e)) } else { *s = 7.0; *e = 9.0; call(format!("range? {is_loop}")) }
    }
    unsafe extern "C" fn main_command(cmd: c_int, flag: c_int) { call(format!("command {cmd} {flag}")) }
    unsafe extern "C" fn insert_track(i: c_int, defaults: bool) { call(format!("insert {i} {defaults}")) }
    unsafe extern "C" fn get_track(_: *mut c_void, i: c_int) -> *mut c_void { (0x100 + i as usize) as *mut c_void }
    unsafe extern "C" fn new_item(tr: *mut c_void, s: f64, e: f64, qn: *const bool) -> *mut c_void {
        call(format!("item {:x} {s} {e} {}", tr as usize, *qn));
        0x500 as *mut c_void
    }
    unsafe extern "C" fn active_take(item: *mut c_void) -> *mut c_void { (item as usize + 1) as *mut c_void }
    unsafe extern "C" fn create_send(from: *mut c_void, to: *mut c_void) -> c_int { call(format!("send {:x} {:x}", from as usize, to as usize)); 2 }
    unsafe extern "C" fn set_send(tr: *mut c_void, cat: c_int, i: c_int, key: *const c_char, v: f64) -> bool {
        call(format!("send {:x} {cat} {i} {} {v}", tr as usize, std::ffi::CStr::from_ptr(key).to_str().unwrap()));
        true
    }
    unsafe extern "C" fn set_value(obj: *mut c_void, key: *const c_char, v: f64) -> bool {
        call(format!("value {:x} {} {v}", obj as usize, std::ffi::CStr::from_ptr(key).to_str().unwrap()));
        true
    }
    unsafe extern "C" fn track_string(tr: *mut c_void, key: *const c_char, v: *mut c_char, set: bool) -> bool {
        call(format!("string {:x} {} {:?} {set}", tr as usize, std::ffi::CStr::from_ptr(key).to_str().unwrap(), std::ffi::CStr::from_ptr(v)));
        true
    }
    unsafe extern "C" fn extents(item: *mut c_void, qs: f64, qe: f64) -> bool { call(format!("extents {:x} {qs} {qe}", item as usize)); true }
    unsafe extern "C" fn adjust(minor: bool) { call(format!("adjust {minor}")) }
    unsafe extern "C" fn track_funcs(name: *const c_char) -> *mut c_void {
        match std::ffi::CStr::from_ptr(name).to_bytes() {
            b"GetSet_LoopTimeRange" => loop_range as *mut c_void,
            b"Main_OnCommand" => main_command as *mut c_void,
            b"InsertTrackAtIndex" => insert_track as *mut c_void,
            b"GetTrack" => get_track as *mut c_void,
            b"CreateNewMIDIItemInProj" => new_item as *mut c_void,
            b"GetActiveTake" => active_take as *mut c_void,
            b"CreateTrackSend" => create_send as *mut c_void,
            b"SetTrackSendInfo_Value" => set_send as *mut c_void,
            b"SetMediaTrackInfo_Value" | b"SetMediaItemTakeInfo_Value" => set_value as *mut c_void,
            b"GetSetMediaTrackInfo_String" => track_string as *mut c_void,
            b"MIDI_SetItemExtents" => extents as *mut c_void,
            b"TrackList_AdjustWindows" => adjust as *mut c_void,
            _ => std::ptr::null_mut(),
        }
    }

    static mut SEEK: [i32; 2] = [0, 4];
    unsafe extern "C" fn config_var(name: *const c_char, size: *mut c_int) -> *mut c_void {
        *size = 4;
        let k = match std::ffi::CStr::from_ptr(name).to_bytes() { b"smoothseek" => 0, b"smoothseekmeas" => 1, _ => return std::ptr::null_mut() };
        std::ptr::addr_of_mut!(SEEK).cast::<i32>().add(k).cast()
    }
    unsafe extern "C" fn cursor() -> f64 { 1.5 }
    unsafe extern "C" fn set_cursor(t: f64, view: bool, play: bool) { call(format!("cursor {t} {view} {play} smooth {:?}", std::ptr::addr_of!(SEEK).read())) }
    unsafe extern "C" fn seek_funcs(name: *const c_char) -> *mut c_void {
        match std::ffi::CStr::from_ptr(name).to_bytes() {
            b"get_config_var" => config_var as *mut c_void,
            b"GetCursorPosition" => cursor as *mut c_void,
            b"SetEditCurPos" => set_cursor as *mut c_void,
            _ => std::ptr::null_mut(),
        }
    }

    // a render: REAPER's settings and solos as the fake keeps them, and what the render sees of them
    thread_local! {
        static RENDER: RefCell<(std::collections::BTreeMap<String, f64>, std::collections::BTreeMap<String, String>, [f64; 3])> =
            RefCell::new(Default::default());
    }
    unsafe extern "C" fn project_info(_: *mut c_void, k: *const c_char, v: f64, set: bool) -> f64 {
        let k = std::ffi::CStr::from_ptr(k).to_str().unwrap().to_string();
        RENDER.with(|r| { let m = &mut r.borrow_mut().0; if set { m.insert(k, v); v } else { *m.get(&k).unwrap_or(&0.0) } })
    }
    unsafe extern "C" fn project_string(_: *mut c_void, k: *const c_char, v: *mut c_char, set: bool) -> bool {
        let k = std::ffi::CStr::from_ptr(k).to_str().unwrap().to_string();
        RENDER.with(|r| {
            let m = &mut r.borrow_mut().1;
            if set { m.insert(k, std::ffi::CStr::from_ptr(v).to_str().unwrap().into()); } else {
                let b = m.get(&k).cloned().unwrap_or_default();
                std::ptr::copy_nonoverlapping(b.as_ptr(), v as *mut u8, b.len());
                *v.add(b.len()) = 0;
            }
        });
        true
    }
    unsafe extern "C" fn reg_own(_: *mut *mut c_char, _: *mut c_int) -> c_int { 0 }
    unsafe extern "C" fn clear_own(_: c_int) {}
    unsafe extern "C" fn count_three(_: *mut c_void) -> c_int { 3 }
    unsafe extern "C" fn solo_of(tr: *mut c_void, key: *const c_char) -> f64 {
        assert_eq!(std::ffi::CStr::from_ptr(key).to_bytes(), b"I_SOLO");
        RENDER.with(|r| r.borrow().2[tr as usize - 0x100])
    }
    unsafe extern "C" fn solo_set(tr: *mut c_void, key: *const c_char, v: f64) -> bool {
        assert_eq!(std::ffi::CStr::from_ptr(key).to_bytes(), b"I_SOLO");
        RENDER.with(|r| r.borrow_mut().2[tr as usize - 0x100] = v);
        true
    }
    unsafe extern "C" fn render_command(cmd: c_int, _: c_int) {
        assert_eq!(cmd, 42230);
        RENDER.with(|r| {
            let r = r.borrow();
            let file = std::path::Path::new(&r.1["RENDER_FILE"]).join(format!("{}.wav", r.1["RENDER_PATTERN"]));
            call(format!("render {} {}..{} {} {} solos {:?} {:?} {:?}", r.1["RENDER_FORMAT"], r.0["RENDER_STARTPOS"], r.0["RENDER_ENDPOS"],
                         r.0["RENDER_SRATE"], r.0["RENDER_NORMALIZE"], r.2, r.1.get("RENDER_FORMAT2"), file.file_name().unwrap()));
            std::fs::write(file, b"RIFF").unwrap();
        })
    }
    unsafe extern "C" fn render_funcs(name: *const c_char) -> *mut c_void {
        match std::ffi::CStr::from_ptr(name).to_bytes() {
            b"GetSetProjectInfo" => project_info as *mut c_void,
            b"GetSetProjectInfo_String" => project_string as *mut c_void,
            b"realloc_cmd_register_buf" => reg_own as *mut c_void,
            b"realloc_cmd_clear" => clear_own as *mut c_void,
            b"Main_OnCommand" => render_command as *mut c_void,
            b"CountTracks" => count_three as *mut c_void,
            b"GetTrack" => get_track as *mut c_void,
            b"GetMediaTrackInfo_Value" => solo_of as *mut c_void,
            b"SetMediaTrackInfo_Value" => solo_set as *mut c_void,
            _ => std::ptr::null_mut(),
        }
    }

    #[test]
    fn a_render_and_everything_put_back() {
        let h = unsafe { ReaperHost::new(render_funcs) };
        let dir = std::env::temp_dir().join(format!("reaper_host_render_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("Flute.wav");
        // (the user's: an MP3 render of the whole project, normalized, a second format; the first track soloed)
        let users = |r: &mut (std::collections::BTreeMap<String, f64>, std::collections::BTreeMap<String, String>, [f64; 3])| {
            r.0 = [("RENDER_BOUNDSFLAG", 1.0), ("RENDER_SRATE", 44100.0), ("RENDER_NORMALIZE", 513.0), ("RENDER_STARTPOS", 0.0)]
                .into_iter().map(|(k, v)| (k.to_string(), v)).collect();
            r.1 = [("RENDER_FILE", "/mixes"), ("RENDER_PATTERN", "$project"), ("RENDER_FORMAT", "bDNwbQ=="), ("RENDER_FORMAT2", "Z2dvdg==")]
                .into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            r.2 = [1.0, 0.0, 0.0];
        };
        RENDER.with(|r| users(&mut r.borrow_mut()));
        let kept = RENDER.with(|r| r.borrow().clone());
        CALLS.with(|c| c.borrow_mut().clear());
        assert!(h.render_audio(wav.to_str().unwrap(), 2.0, 34.0, Some(&[Track(0x102 as *mut c_void)])), "written");
        assert!(h.render_audio(wav.to_str().unwrap(), 0.0, 4.0, None), "written over, the whole mix");
        assert_eq!(CALLS.with(|c| c.borrow().clone()),
                   ["render ZXZhdxAAAQ== 2..34 48000 0 solos [0.0, 0.0, 2.0] Some(\"\") \"Flute.wav\"",
                    "render ZXZhdxAAAQ== 0..4 48000 0 solos [1.0, 0.0, 0.0] Some(\"\") \"Flute.wav\""],
                   "the part's track alone, soloed in place; the user's solo cleared, then left as it is");
        let now = RENDER.with(|r| r.borrow().clone());
        assert_eq!((now.1, now.2), (kept.1, kept.2), "the user's render settings and solos, as they were");
        assert!(kept.0.iter().all(|(k, v)| now.0[k] == *v), "{:?}", now.0);
        assert!(!h.render_audio(dir.join("Flute.mp3").to_str().unwrap(), 0.0, 4.0, None) && !h.render_audio(wav.to_str().unwrap(), 4.0, 4.0, None),
                "a WAV, of some length");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn playback_sent_on_at_the_bars_end() {
        let h = unsafe { ReaperHost::new(seek_funcs) };
        CALLS.with(|c| c.borrow_mut().clear());
        assert!(h.play_on_from(8.0, true) && h.play_on_from(9.0, true));
        h.play_on_done();
        h.play_on_done();
        assert!(h.play_on_from(2.0, false));
        let done = CALLS.with(|c| c.borrow().clone());
        assert_eq!(done, ["cursor 8 false true smooth [1, 1]", "cursor 1.5 false false smooth [1, 1]", "cursor 9 false true smooth [1, 1]",
                          "cursor 1.5 false false smooth [1, 1]", "cursor 2 false true smooth [0, 4]", "cursor 1.5 false false smooth [0, 4]"]);
    }

    #[test]
    fn track_and_item_writers() {
        let h = unsafe { ReaperHost::new(track_funcs) };
        CALLS.with(|c| c.borrow_mut().clear());
        assert!(h.insert_time(2.0, 1.5), "the time selection set, the action run, the selection put back");
        assert_eq!(h.track_insert(3), Some(Track(0x103 as *mut c_void)));
        let tr = Track(0x103 as *mut c_void);
        assert_eq!(h.midi_item_new(tr, 1.0, 3.0), Some((ItemId(0x500 as *mut c_void), Clip(0x501 as *mut c_void))));
        assert!(h.midi_send(tr, Track(0x104 as *mut c_void)));
        assert!(h.track_value_set(tr, "I_FOLDERDEPTH", -1.0) && h.track_name_set(tr, b"L.H."));
        assert!(h.item_extents(ItemId(0x500 as *mut c_void), 4.0, 8.0) && h.clip_value_set(Clip(0x501 as *mut c_void), "D_STARTOFFS", 0.25));
        h.update_tracks();
        assert_eq!(CALLS.with(|c| c.borrow().clone()),
                   ["range? false", "range 2 3.5 false false", "command 40200 0", "range 7 9 false false",
                    "insert 3 false", "item 103 1 3 false", "send 103 104", "send 103 0 2 I_SRCCHAN -1", "send 103 0 2 I_MIDIFLAGS 0",
                    "value 103 I_FOLDERDEPTH -1", "string 103 P_NAME \"L.H.\" true", "extents 500 4 8", "value 501 D_STARTOFFS 0.25",
                    "adjust false"]);
    }
}
