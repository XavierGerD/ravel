"""Run the Score Editor and its tests' Lua outside REAPER (Lua 5.4 via lupa): the fake REAPER
(tests/mock_reaper.lua) has the native core's ScoreCore_* functions (MOCK_CORE), loaded with ctypes: on Windows
from the view's DLL (hosts/reaper/score_view, built), elsewhere from REAPER's host's (hosts/reaper/reaper_host, built:
docs/HOSTS.md, phase 0); and the core has the fake REAPER's, the window's side of the extension among them
(HOST_TYPES, _HOST_FUNCS)."""
import ctypes
import os
import platform
import sys
from pathlib import Path
from lupa import lua54

ROOT = Path(__file__).resolve().parent.parent


def core_crate():
    """the crate whose library has the core's ScoreCore_* functions, that library, and the cargo
    arguments that build it (on macOS, for this Python's architecture: an x86_64 Python, under
    Rosetta, can't load an arm64 library)"""
    if sys.platform == "win32":
        crate = ROOT / "hosts" / "reaper" / "score_view"
        return crate, crate / "target" / "release" / "reaper_score_view.dll", ["build", "--release"]
    crate = ROOT / "hosts" / "reaper" / "reaper_host"
    if sys.platform == "darwin":
        target = {"x86_64": "x86_64-apple-darwin", "arm64": "aarch64-apple-darwin"}.get(platform.machine(), "aarch64-apple-darwin")
        return crate, crate / "target" / target / "release" / "libreaper_host.dylib", ["build", "--release", "--target", target]
    return crate, crate / "target" / "release" / "libreaper_host.so", ["build", "--release"]


CRATE, DLL, BUILD = core_crate()
# (a read-only profile for the core's tests: tests/profiles/Sample.json)
os.environ.setdefault("RAVEL_OWN_PROFILES", str(ROOT / "tests" / "profiles"))
_dll = None

# (name, argument types, result type: c_char_p a string, c_int a number, None nothing)
CORE_API = [("SetInput", "ss", "i"), ("SetOrder", "s", None),
            ("SetFonts", "i", None), ("Pages", "", "s"), ("Line", "ii", "s"),
            ("Dialogs", "s", "s"), ("App", "s", "s"), ("Run", "ii", "i"), ("Startup", "i", None), ("Error", "", "s"), ("Reset", "", None),
            ("Layout", "", "s"), ("Hits", "s", "s"), ("Marks", "s", "s"), ("FindNotes", "s", "s"), ("FindMarks", "s", "s"),
            ("NoteAt", "dd", "i"), ("MarkAt", "dd", "i"), ("Pieces", "si", "s"),
            ("XAt", "d", "d"), ("TickAt", "d", "d"),
            ("ProfileFromJson", "s", "s"), ("ProfileToJson", "s", "s"), ("ProfileFiles", "s", "s"),
            ("LayerWrite", "ps", "i"),
            ("SyncLayers", "ppi", "i"), ("SourceNotes", "p", "s"), ("SourceCcs", "pss", "s"), ("SourceTempo", "s", "s"), ("SourceInput", "ps", "s"), ("TrackWrite", "ps", "s"), ("TrackRead", "ps", "s"), ("ProjectRead", "s", "s"), ("ProjectWrite", "s", "s"), ("TakeRead", "ps", "s"), ("SourceTracks", "s", "s"), ("Collect", "s", "s"),
            ("LanesSeed", "ps", "i"), ("LanesWrite", "ps", "i"), ("LanesProfiles", "s", None),
            ("LanesBegin", "", None), ("LanesEnd", "i", "i"),
            ("LanesCount", "ps", "i"),
            ("LanesInsert", "pss", "i"), ("LanesDelete", "psi", "i"), ("LanesSetShape", "psis", "i"), ("LanesSort", "ps", None),
            ("LanesLane", "psii", "s"), ("LanesView", "ps", "s"),
            ("EditorSet", "sdii", "i"), ("EditorVersion", "i", "i"), ("EditorState", "", "s"), ("EditorBars", "s", "s"), ("EditorMark", "s", "s"), ("EditorDialog", "s", "s"), ("EditorSay", "s", "s"), ("EditorSetup", "s", "s"), ("EditorRubato", "s", "s"), ("EditorSel", "s", "s"), ("EditorRadial", "s", "s"), ("EditorRibbon", "s", "s"), ("EditorPress", "s", "s"), ("EditorAct", "s", "s"), ("Reads", "spi", "i"), ("TakeData", "p", "s"), ("Undo", "ssi", "i"), ("UndoProject", "sss", "i"), ("UndoTrack", "pssi", "i"), ("Spacing", "s", "s"), ("Field", "s", "s"), ("Overlays", "s", "s"), ("EditorFrame", "s", "s")]


def core_dll():
    """the view's DLL with its core's functions typed (loaded once)"""
    global _dll
    if _dll is None:
        if not DLL.exists():
            raise RuntimeError(f"SCORE_CORE=1: no {DLL} (cargo {' '.join(BUILD)} in {CRATE.relative_to(ROOT).as_posix()})")
        _dll = ctypes.CDLL(str(DLL))
        types = {"s": ctypes.c_char_p, "i": ctypes.c_int, "d": ctypes.c_double, "p": ctypes.c_void_p}
        for name, args, res in CORE_API:
            f = getattr(_dll, "ScoreCore_" + name)
            f.argtypes, f.restype = [types[a] for a in args], types.get(res)
        _dll.ScoreCore_SetHost.argtypes, _dll.ScoreCore_SetHost.restype = [GET_FUNC], None
    return _dll


# ---- the host (core/score_host, HOSTS.md phase 2): REAPER's functions as the core calls them,
# here the fake REAPER's (tests/mock_reaper.lua), so the Rust and the Lua read and write one fake
# project. A pointer REAPER would hand over (a take) is a handle: a number for each Lua object.
GET_FUNC = ctypes.CFUNCTYPE(ctypes.c_void_p, ctypes.c_char_p)
_P, _I, _B, _D = ctypes.c_void_p, ctypes.c_int, ctypes.c_bool, ctypes.c_double
_PI, _PB, _PD = ctypes.POINTER(ctypes.c_int), ctypes.POINTER(ctypes.c_bool), ctypes.POINTER(ctypes.c_double)
HOST_TYPES = {
    "GetSetMediaItemTakeInfo_String": ctypes.CFUNCTYPE(_B, _P, ctypes.c_char_p, _P, _B),
    "MIDI_GetHash": ctypes.CFUNCTYPE(_B, _P, _B, _P, _I),
    "MIDI_CountEvts": ctypes.CFUNCTYPE(_I, _P, _PI, _PI, _PI),
    "MIDI_GetCC": ctypes.CFUNCTYPE(_B, _P, _I, _PB, _PB, _PD, _PI, _PI, _PI, _PI),
    "MIDI_GetCCShape": ctypes.CFUNCTYPE(_B, _P, _I, _PI, _PD),
    "MIDI_InsertCC": ctypes.CFUNCTYPE(_B, _P, _B, _B, _D, _I, _I, _I, _I),
    "MIDI_DeleteCC": ctypes.CFUNCTYPE(_B, _P, _I),
    "MIDI_SetCCShape": ctypes.CFUNCTYPE(_B, _P, _I, _I, _D, _PB),
    "MIDI_SetCC": ctypes.CFUNCTYPE(_B, _P, _I, _PB, _PB, _PD, _PI, _PI, _PI, _PI, _PB),
    "MIDI_Sort": ctypes.CFUNCTYPE(_B, _P),
    "MIDI_SelectAll": ctypes.CFUNCTYPE(None, _P, _B),
    "GetMediaItemTake_Track": ctypes.CFUNCTYPE(_P, _P),
    "GetMediaItemTake_Item": ctypes.CFUNCTYPE(_P, _P),
    "GetMediaItemInfo_Value": ctypes.CFUNCTYPE(_D, _P, ctypes.c_char_p),
    "TimeMap2_timeToQN": ctypes.CFUNCTYPE(_D, _P, _D),
    "MIDI_GetProjQNFromPPQPos": ctypes.CFUNCTYPE(_D, _P, _D),
    "MIDI_GetPPQPosFromProjQN": ctypes.CFUNCTYPE(_D, _P, _D),
    "MIDI_GetNote": ctypes.CFUNCTYPE(_B, _P, _I, _PB, _PB, _PD, _PD, _PI, _PI, _PI),
    "GetSetMediaTrackInfo_String": ctypes.CFUNCTYPE(_B, _P, ctypes.c_char_p, _P, _B),
    "CountTrackMediaItems": ctypes.CFUNCTYPE(_I, _P),
    "GetTrackMediaItem": ctypes.CFUNCTYPE(_P, _P, _I),
    "GetActiveTake": ctypes.CFUNCTYPE(_P, _P),
    "TakeIsMIDI": ctypes.CFUNCTYPE(_B, _P),
    "GetProjExtState": ctypes.CFUNCTYPE(_I, _P, ctypes.c_char_p, ctypes.c_char_p, _P, _I),
    "GetExtState": ctypes.CFUNCTYPE(_P, ctypes.c_char_p, ctypes.c_char_p),
    "SetExtState": ctypes.CFUNCTYPE(None, ctypes.c_char_p, ctypes.c_char_p, ctypes.c_char_p, ctypes.c_bool),
    "MIDI_GetAllEvts": ctypes.CFUNCTYPE(_B, _P, _P, _PI),
    "MIDI_SetAllEvts": ctypes.CFUNCTYPE(_B, _P, _P, _I),
    "MIDI_SetNote": ctypes.CFUNCTYPE(_B, _P, _I, _PB, _PB, _PD, _PD, _PI, _PI, _PI, _PB),
    "realloc_cmd_register_buf": ctypes.CFUNCTYPE(_I, ctypes.POINTER(_P), _PI),
    "realloc_cmd_clear": ctypes.CFUNCTYPE(None, _I),
    "TimeMap_GetMeasureInfo": ctypes.CFUNCTYPE(_D, _P, _I, _PD, _PD, _PI, _PI, _PD),
    "CountTempoTimeSigMarkers": ctypes.CFUNCTYPE(_I, _P),
    "GetTempoTimeSigMarker": ctypes.CFUNCTYPE(_B, _P, _I, _PD, _PI, _PD, _PD, _PI, _PI, _PB),
    "TimeMap2_QNToTime": ctypes.CFUNCTYPE(_D, _P, _D),
    "GetTrack": ctypes.CFUNCTYPE(_P, _P, _I),
    "GetParentTrack": ctypes.CFUNCTYPE(_P, _P),
    "GetTrackName": ctypes.CFUNCTYPE(_B, _P, _P, _I),
    "TrackFX_GetCount": ctypes.CFUNCTYPE(_I, _P),
    "TrackFX_GetNamedConfigParm": ctypes.CFUNCTYPE(_B, _P, _I, ctypes.c_char_p, _P, _I),
    "TrackFX_GetFXName": ctypes.CFUNCTYPE(_B, _P, _I, _P, _I),
    "TrackFX_GetParam": ctypes.CFUNCTYPE(_D, _P, _I, _I, _PD, _PD),
    "CountTracks": ctypes.CFUNCTYPE(_I, _P),
    "GetMediaTrackInfo_Value": ctypes.CFUNCTYPE(_D, _P, ctypes.c_char_p),
    "TrackFX_GetInstrument": ctypes.CFUNCTYPE(_I, _P),
    "MIDIEditor_GetActive": ctypes.CFUNCTYPE(_P),
    "MIDIEditor_GetTake": ctypes.CFUNCTYPE(_P, _P),
    "ValidatePtr": ctypes.CFUNCTYPE(_B, _P, ctypes.c_char_p),
    "GetMediaItemTakeInfo_Value": ctypes.CFUNCTYPE(_D, _P, ctypes.c_char_p),
    "MIDI_EnumSelNotes": ctypes.CFUNCTYPE(_I, _P, _I),
    "Master_GetTempo": ctypes.CFUNCTYPE(_D),
    "GetMasterTrack": ctypes.CFUNCTYPE(_P, _P),
    "SetProjExtState": ctypes.CFUNCTYPE(_I, _P, ctypes.c_char_p, ctypes.c_char_p, ctypes.c_char_p),
    "TimeMap_GetTimeSigAtTime": ctypes.CFUNCTYPE(None, _P, _D, _PI, _PI, _PD),
    "TimeMap_QNToMeasures": ctypes.CFUNCTYPE(_I, _P, _D, _PD, _PD),
    "SetTempoTimeSigMarker": ctypes.CFUNCTYPE(_B, _P, _I, _D, _I, _D, _D, _I, _I, _B),
    "DeleteTempoTimeSigMarker": ctypes.CFUNCTYPE(_B, _P, _I),
    "FindTempoTimeSigMarker": ctypes.CFUNCTYPE(_I, _P, _D),
    "GetSetTempoTimeSigMarkerFlag": ctypes.CFUNCTYPE(_I, _P, _I, _I, _B),
    "SetMediaItemInfo_Value": ctypes.CFUNCTYPE(_B, _P, ctypes.c_char_p, _D),
    "UpdateTimeline": ctypes.CFUNCTYPE(None),
    "MIDI_SetItemExtents": ctypes.CFUNCTYPE(_B, _P, _D, _D),
    "SetMediaItemTakeInfo_Value": ctypes.CFUNCTYPE(_B, _P, ctypes.c_char_p, _D),
    "GetSet_LoopTimeRange": ctypes.CFUNCTYPE(None, _B, _B, _PD, _PD, _B),
    "Main_OnCommand": ctypes.CFUNCTYPE(None, _I, _I),
    "InsertTrackAtIndex": ctypes.CFUNCTYPE(None, _I, _B),
    "SetMediaTrackInfo_Value": ctypes.CFUNCTYPE(_B, _P, ctypes.c_char_p, _D),
    "CreateNewMIDIItemInProj": ctypes.CFUNCTYPE(_P, _P, _D, _D, _PB),
    "CreateTrackSend": ctypes.CFUNCTYPE(_I, _P, _P),
    "SetTrackSendInfo_Value": ctypes.CFUNCTYPE(_B, _P, _I, _I, ctypes.c_char_p, _D),
    "TrackList_AdjustWindows": ctypes.CFUNCTYPE(None, _B),
    "time_precise": ctypes.CFUNCTYPE(_D),
    "GetPlayState": ctypes.CFUNCTYPE(_I),
    "GetCursorPosition": ctypes.CFUNCTYPE(_D),
    "GetPlayPosition": ctypes.CFUNCTYPE(_D),
    "SetEditCurPos": ctypes.CFUNCTYPE(None, _D, _B, _B),
    "MarkProjectDirty": ctypes.CFUNCTYPE(None, _P),
    "OnStopButton": ctypes.CFUNCTYPE(None),
    "StuffMIDIMessage": ctypes.CFUNCTYPE(None, _I, _I, _I, _I),
    "MIDI_GetRecentInputEvent": ctypes.CFUNCTYPE(_I, _I, _P, _PI, _PI, _PI, _PD, _PI),
    "GetAudioDeviceInfo": ctypes.CFUNCTYPE(_B, ctypes.c_char_p, _P, _I),
    "CountSelectedMediaItems": ctypes.CFUNCTYPE(_I, _P),
    "GetSelectedMediaItem": ctypes.CFUNCTYPE(_P, _P, _I),
    "Undo_BeginBlock2": ctypes.CFUNCTYPE(None, _P),
    "Undo_EndBlock2": ctypes.CFUNCTYPE(None, _P, ctypes.c_char_p, _I),
    "Undo_OnStateChangeEx": ctypes.CFUNCTYPE(None, ctypes.c_char_p, _I, _I),
    "GetProjectStateChangeCount": ctypes.CFUNCTYPE(_I, _P),
    # the window's side (core/score_ffi/src/app.rs): REAPER's own...
    "GetResourcePath": ctypes.CFUNCTYPE(_P),
    "GetProjectPath": ctypes.CFUNCTYPE(None, _P, _I),
    "EnumProjects": ctypes.CFUNCTYPE(_P, _I, _P, _I),
    "GetUserInputs": ctypes.CFUNCTYPE(_B, ctypes.c_char_p, _I, ctypes.c_char_p, _P, _I),
    "GetUserFileNameForRead": ctypes.CFUNCTYPE(_B, _P, ctypes.c_char_p, ctypes.c_char_p),
    "ShowConsoleMsg": ctypes.CFUNCTYPE(None, ctypes.c_char_p),
    "ShowMessageBox": ctypes.CFUNCTYPE(_I, ctypes.c_char_p, ctypes.c_char_p, _I),
    "my_getViewport": ctypes.CFUNCTYPE(None, _PI, _PI, _B),
    "GetMainHwnd": ctypes.CFUNCTYPE(_P),
    "SectionFromUniqueID": ctypes.CFUNCTYPE(_P, _I),
    "CountActionShortcuts": ctypes.CFUNCTYPE(_I, _P, _I),
    "GetActionShortcutDesc": ctypes.CFUNCTYPE(_B, _P, _I, _I, _P, _I),
    "DoActionShortcutDialog": ctypes.CFUNCTYPE(_B, _P, _P, _I, _I),
    # ...and the extension's
    "ScoreView_Window": ctypes.CFUNCTYPE(_P, ctypes.c_char_p),
    "ScoreView_ShowMenu": ctypes.CFUNCTYPE(_I, _I, _I, ctypes.c_char_p),
    "ScoreView_GetClipboard": ctypes.CFUNCTYPE(_P),
    "ScoreView_SetClipboard": ctypes.CFUNCTYPE(_B, ctypes.c_char_p),
    "ScoreView_Attach": ctypes.CFUNCTYPE(_B),
    "ScoreView_Detach": ctypes.CFUNCTYPE(None),
    "ScoreView_SetRect": ctypes.CFUNCTYPE(None, _I, _I, _I, _I),
    "ScoreView_SetScene": ctypes.CFUNCTYPE(None, ctypes.c_char_p),
    "ScoreView_SetLine": ctypes.CFUNCTYPE(None, _I, ctypes.c_char_p),
    "ScoreView_HasLine": ctypes.CFUNCTYPE(_B, _I),
    "ScoreView_SetOverlay": ctypes.CFUNCTYPE(None, ctypes.c_char_p),
    "ScoreView_SetView": ctypes.CFUNCTYPE(None, _D, _D, _D),
    "ScoreView_GetView": ctypes.CFUNCTYPE(None, _PD, _PD, _PD, _PI),
    "ScoreView_Panning": ctypes.CFUNCTYPE(_B),
    "ScoreEditor_Export": ctypes.CFUNCTYPE(_I, ctypes.c_char_p, ctypes.c_char_p, ctypes.c_char_p, _D),
    "ScoreEditor_ToolbarButton": ctypes.CFUNCTYPE(_I, _I, _B),
    "ScoreEditor_Pinch": ctypes.CFUNCTYPE(_D),
}


_HANDLE_BASE = [0]
_RUNTIMES = {}                                   # handle base -> (obj, the runtime's fake reaper)
_RAW = {}                                        # handle base -> (raw MIDI's get, set: hex)
_STR = {}                                        # handle base -> (a stored string's get, set: hex)
_PROJ = {}                                       # handle base -> a project's stored value's get (hex)
_NAME = {}                                       # handle base -> a track's name's get (ok, hex)
_MIDI_IN = {}                                    # handle base -> the MIDI input history's event i (seq, hex, ts)


def handles(lua):
    """(handle, obj): a Lua object's number (0 for nil), and the object of a number. Each runtime's
    numbers start at a base of its own (a million apart), so the core, one in the process, reaches
    the take of the runtime it came from (several Sessions live at once)."""
    if lua.eval("rawget(_G, '__HANDLES')") is None:
        _HANDLE_BASE[0] += 1_000_000
        lua.execute("""__HANDLES = { by = setmetatable({}, { __mode = "k" }), obj = {}, n = 0 }
          function __HANDLE(o)
            if o == nil then return 0 end
            local h = __HANDLES.by[o]
            if not h then __HANDLES.n = __HANDLES.n + 1; h = __HANDLES.n; __HANDLES.by[o] = h; __HANDLES.obj[h] = o end
            return h
          end
          function __OBJ(h) return __HANDLES.obj[h] end
          -- (bytes to hex and back through lookup tables: a function call per byte made the core's
          -- reads of big values (raw MIDI, a project's stored layout) cost far more here than in REAPER)
          local HEX, UNHEX = {}, {}
          for i = 0, 255 do
            local c, h = string.char(i), string.format("%02x", i)
            HEX[c], UNHEX[h], UNHEX[h:upper()] = h, c, c
          end
          local function hex(s) return (s:gsub(".", HEX)) end
          local function unhex(h) return (h:gsub("..", UNHEX)) end
          -- (raw MIDI as hex: binary, it can't cross as text)
          function __RAW_GET(take)
            local ok, buf = reaper.MIDI_GetAllEvts(take, "")
            return ok and hex(buf) or nil
          end
          function __RAW_SET(take, h)
            return reaper.MIDI_SetAllEvts(take, unhex(h))
          end
          -- (a stored string as hex both ways: its bytes as REAPER's C API passes them, valid
          -- UTF-8 or not, where Python's strings would replace what isn't)
          function __STR_GET(fn, obj, parm)
            local ok, v = fn(obj, parm, "", false)
            return ok, hex(v or "")
          end
          function __NAME_GET(tr)
            local ok, v = reaper.GetTrackName(tr)
            return ok, hex(v or "")
          end
          function __MIDI_IN(i)
            local seq, msg, ts = reaper.MIDI_GetRecentInputEvent(i)
            return seq, hex(msg or ""), ts
          end
          function __PROJ_GET(sec, key)
            local _, v = reaper.GetProjExtState(0, sec, key)
            return hex(v or "")
          end
          function __STR_SET(fn, obj, parm, h)
            return fn(obj, parm, unhex(h), true)
          end""")
        lua.execute(f"__HANDLES.n = {_HANDLE_BASE[0]}")
        lua.execute(f"__HANDLES.base = {_HANDLE_BASE[0]}")
    _RUNTIMES[int(lua.eval("__HANDLES.base"))] = (lua.eval("__OBJ"), lua.globals().reaper, lua.eval("__HANDLE"))
    _RAW[int(lua.eval("__HANDLES.base"))] = (lua.eval("__RAW_GET"), lua.eval("__RAW_SET"))
    _STR[int(lua.eval("__HANDLES.base"))] = (lua.eval("__STR_GET"), lua.eval("__STR_SET"))
    _PROJ[int(lua.eval("__HANDLES.base"))] = lua.eval("__PROJ_GET")
    _NAME[int(lua.eval("__HANDLES.base"))] = lua.eval("__NAME_GET")
    _MIDI_IN[int(lua.eval("__HANDLES.base"))] = lua.eval("__MIDI_IN")
    return lua.eval("__HANDLE"), lua.eval("__OBJ")


def _rt(h):
    """(the Lua object of a handle, its runtime's fake reaper, that runtime's handle function)"""
    obj, reaper, handle = _RUNTIMES[(h // 1_000_000) * 1_000_000]
    return obj(h), reaper, handle


# (an instrument with no profile, as the core sees it: Sample with SCORE_LANES=1, so that
# the suites' markings reach the MIDI as before; a test of None's own sets it to None)
DEFAULT_PROFILE = [os.environ.get("SCORE_LANES") == "1"]

_REGS = {}                                       # realloc_cmd_register_buf's: token -> [char** ptr, int* size, buffers made]


def _string_fn(name):
    """a Get/Set*_String function of the fake REAPER, with REAPER's NeedBig buffers"""
    def f(obj_h, parm, buf, set_):
        return _get_set_string(name, obj_h, parm, buf, set_)
    return f


def _get_set_string(name, obj_h, parm, buf, set_):
    t, reaper, _ = _rt(obj_h)
    # (REAPER's own, not what the editor's Lua wraps it in: the extension calls the C API)
    native = reaper["__native"]
    fn = (native and native[name]) or reaper[name]
    str_get, str_set = _STR[(obj_h // 1_000_000) * 1_000_000]
    if set_:
        ok = str_set(fn, t, parm.decode(), ctypes.string_at(buf).hex())
        return bool(ok[0] if isinstance(ok, tuple) else ok)
    got = str_get(fn, t, parm.decode())
    ok, value = got if isinstance(got, tuple) else (got, "")
    value = bytes.fromhex(value or "")
    # (SCORE_LANES=1: an instrument with no profile renders as Sample for the core, so the
    # suites' markings reach the MIDI as they always did; the editor itself still sees None)
    if name == "GetSetMediaTrackInfo_String" and parm == b"P_EXT:ScoreEditor.midi_profile" and not value and DEFAULT_PROFILE[0]:
        ok, value = True, b"Sample"
    data = value + b"\0"
    reg = next((r for r in reversed(_REGS.values()) if r[0][0] == buf), None)
    if reg is None:
        raise RuntimeError(f"{parm}: a NeedBig buffer not registered")
    if len(data) > reg[1][0]:                    # (REAPER's: a longer buffer of its own, freed by realloc_cmd_clear)
        big = ctypes.create_string_buffer(data, len(data))
        reg[2].append(big)
        reg[0][0], reg[1][0] = ctypes.addressof(big), len(data)
    else:
        ctypes.memmove(buf, data, len(data))
    return bool(ok)


def _get_hash(take, notesonly, out, size):
    t, reaper, _ = _rt(take)
    got = reaper.MIDI_GetHash(t, notesonly, "")
    h = ((got[1] if isinstance(got, tuple) else "") or "").encode()[:max(0, size - 1)] + b"\0"
    ctypes.memmove(out, h, len(h))
    return True


def _count(take, n, c, x):
    t, reaper, _ = _rt(take)
    got = reaper.MIDI_CountEvts(t)
    for p, v in zip((n, c, x), got[1:4]):
        if p:
            p[0] = int(v or 0)
    return int(got[0] or 0)


def _get_cc(take, i, sel, muted, ppq, msg, chan, m2, m3):
    t, reaper, _ = _rt(take)
    got = reaper.MIDI_GetCC(t, i)
    if not got or not got[0]:
        return False
    _, s_, mu, pp, cm, ch, a, b = got
    sel[0], muted[0], ppq[0], msg[0], chan[0], m2[0], m3[0] = bool(s_), bool(mu), float(pp), int(cm), int(ch), int(a), int(b)
    return True


def _cc_shape(take, i, shape, tension):
    t, reaper, _ = _rt(take)
    got = reaper.MIDI_GetCCShape(t, i)
    shape[0], tension[0] = int(got[1] or 0), float(got[2] or 0)
    return bool(got[0])


def _insert_cc(take, sel, muted, ppq, msg, chan, m2, m3):
    t, reaper, _ = _rt(take)
    return bool(reaper.MIDI_InsertCC(t, sel, muted, ppq, msg, chan, m2, m3))


def _delete_cc(take, i):
    t, reaper, _ = _rt(take)
    return bool(reaper.MIDI_DeleteCC(t, i))


def _set_cc_shape(take, i, shape, tension, nosort):
    t, reaper, _ = _rt(take)
    return bool(reaper.MIDI_SetCCShape(t, i, shape, tension, bool(nosort and nosort[0])))


def _set_cc(take, i, sel, muted, ppq, msg, chan, m2, m3, nosort):
    t, reaper, _ = _rt(take)
    def v(p, f): return f(p[0]) if p else None
    return bool(reaper.MIDI_SetCC(t, i, v(sel, bool), v(muted, bool), v(ppq, float), v(msg, int), v(chan, int), v(m2, int),
                                  v(m3, int), bool(nosort and nosort[0])))


def _handle_of(h, f):
    """a handle for what f(object, reaper) gives back (a Lua object), 0 for none"""
    t, reaper, handle = _rt(h)
    return handle(f(t, reaper)) or None


def _item_value(item, key):
    t, reaper, _ = _rt(item)
    return float(reaper.GetMediaItemInfo_Value(t, key.decode()) or 0)


def _time_to_qn(_proj, t):
    return float(_latest().TimeMap2_timeToQN(None, t))


_CURRENT = [None]                                # (the handle base of the runtime that last called the core)


def _current():
    """the runtime the core was called from (no project handle in what it asks: REAPER's one
    project is that runtime's fake one; several Sessions live at once, each its own project)"""
    rt = _RUNTIMES.get(_CURRENT[0]) if _CURRENT[0] is not None else None
    return rt or list(_RUNTIMES.values())[-1]


def _latest():
    return _current()[1]


def _qn_to_time(_proj, q):
    return float(_latest().TimeMap2_QNToTime(None, q))


def _measure_info(_proj, i, qs, qe, num, den, tempo):
    got = _latest().TimeMap_GetMeasureInfo(None, i)
    out = (qs, qe, num, den, tempo)
    for p, v, kind in zip(out, got[1:], (float, float, int, int, float)):
        if p:
            p[0] = kind(v)
    return float(got[0])


def _qn_measures(_proj, q, qs, qe):
    got = _latest().TimeMap_QNToMeasures(None, q)
    for p, v in zip((qs, qe), got[1:]):
        if p:
            p[0] = float(v)
    return int(got[0])


def _count_tempo(_proj):
    return int(_latest().CountTempoTimeSigMarkers(None))


def _get_tempo(_proj, i, time, meas, beat, bpm, num, den, lin):
    got = _latest().GetTempoTimeSigMarker(None, i)
    if not got or not got[0]:
        return False
    for p, v, kind in zip((time, meas, beat, bpm, num, den, lin), got[1:], (float, int, float, float, int, int, bool)):
        if p:
            p[0] = kind(v or 0)
    return True


def _native(reaper, name):
    """REAPER's own function, not what the tests' Lua wraps it in (tests/score_undo.lua):
    the extension calls the C API"""
    native = reaper["__native"]
    return (native and native[name]) or reaper[name]


def _set_tempo(_proj, i, t, meas, beat, bpm, num, den, lin):
    return bool(_native(_latest(), "SetTempoTimeSigMarker")(None, i, t, meas, beat, bpm, num, den, bool(lin)))


def _tempo_flag(_proj, i, flag, set_):
    return int(_native(_latest(), "GetSetTempoTimeSigMarkerFlag")(None, i, flag, bool(set_)) or 0)


def _set_item_value(item, key, v):
    t, reaper, _ = _rt(item)
    return bool(_native(reaper, "SetMediaItemInfo_Value")(t, key.decode(), v))


def _set_value(name):
    """a Set*Info_Value function of the fake REAPER: on an item, a take or a track"""
    def f(obj, key, v):
        t, reaper, _ = _rt(obj)
        return bool(_native(reaper, name)(t, key.decode(), v))
    return f


def _loop_range(set_, loop, s_, e_, seek):
    reaper = _latest()
    if set_:
        reaper.GetSet_LoopTimeRange(True, bool(loop), s_[0], e_[0], bool(seek))
        return
    got = reaper.GetSet_LoopTimeRange(False, bool(loop), 0, 0, bool(seek))
    s_[0], e_[0] = float(got[0] or 0), float(got[1] or 0)


def _new_midi_item(track, start, end, qn):
    t, reaper, handle = _rt(track)
    return handle(reaper.CreateNewMIDIItemInProj(t, start, end, bool(qn and qn[0]))) or None


def _create_send(src, dst):
    t, reaper, _ = _rt(src)
    return int(_native(reaper, "CreateTrackSend")(t, _rt(dst)[0]))


def _send_value(track, cat, i, key, v):
    t, reaper, _ = _rt(track)
    return bool(_native(reaper, "SetTrackSendInfo_Value")(t, cat, i, key.decode(), v))


def _put_text(buf, size, text):
    v = (text or "").encode()[:max(0, size - 1)] + b"\0"
    ctypes.memmove(buf, v, len(v))


def _get_track(_proj, i):
    _, reaper, handle = _current()
    tr = reaper.GetTrack(None, i)
    return (handle(tr) or None) if tr is not None else None


def _master_track(_proj):
    _, reaper, handle = _current()
    tr = reaper.GetMasterTrack(None)
    return (handle(tr) or None) if tr is not None else None


def _set_proj_ext(_proj, sec, key, value):
    # (REAPER's own, past tests/score_undo.lua's shim: the value's bytes as they are)
    _native(_latest(), "SetProjExtState")(0, sec.decode(), key.decode(), value or b"")
    return 1


def _count_tracks(_proj):
    return int(_latest().CountTracks(None))


def _track_value(track, key):
    t, reaper, _ = _rt(track)
    return float(reaper.GetMediaTrackInfo_Value(t, key.decode()) or 0)


def _fx_instrument(track):
    t, reaper, _ = _rt(track)
    f = reaper.TrackFX_GetInstrument
    return int(f(t)) if f else -1


def _get_selected_item(_proj, i):
    _, reaper, handle = _current()
    it = reaper.GetSelectedMediaItem(None, i)
    return (handle(it) or None) if it is not None else None


def _editor_active():
    return 1 if _latest().MIDIEditor_GetActive() else None


def _editor_take(_editor):
    _, reaper, handle = _current()
    take = reaper.MIDIEditor_GetTake("editor")
    return (handle(take) or None) if take is not None else None


def _take_value(take, key):
    t, reaper, _ = _rt(take)
    return float(reaper.GetMediaItemTakeInfo_Value(t, key.decode()) or 0)


def _timesig_at(_proj, t, num, den, tempo):
    got = _latest().TimeMap_GetTimeSigAtTime(None, t)
    for p, v, kind in zip((num, den, tempo), got, (int, int, float)):
        if p:
            p[0] = kind(v)


def _track_name(track, buf, size):
    # (the name's bytes, as REAPER's C API gives them: UTF-8 or not)
    t, _, _ = _rt(track)
    ok, hexed = _NAME[(track // 1_000_000) * 1_000_000](t)
    v = bytes.fromhex(hexed or "")[:max(0, size - 1)] + b"\0"
    ctypes.memmove(buf, v, len(v))
    return bool(ok)


def _fx_count(track):
    t, reaper, _ = _rt(track)
    return int(reaper.TrackFX_GetCount(t))


def _fx_named(track, fx, parm, buf, size):
    t, reaper, _ = _rt(track)
    got = reaper.TrackFX_GetNamedConfigParm(t, fx, parm.decode())
    _put_text(buf, size, got[1] if isinstance(got, tuple) else "")
    return bool(got[0] if isinstance(got, tuple) else got)


def _fx_name(track, fx, buf, size):
    t, reaper, _ = _rt(track)
    got = reaper.TrackFX_GetFXName(t, fx, "")
    _put_text(buf, size, got[1] if isinstance(got, tuple) else "")
    return bool(got[0] if isinstance(got, tuple) else got)


def _fx_param(track, fx, p, lo, hi):
    t, reaper, _ = _rt(track)
    got = reaper.TrackFX_GetParam(t, fx, p)
    return float(got[0] if isinstance(got, tuple) else got)


def _ppq_to_qn(take, ppq):
    t, reaper, _ = _rt(take)
    return float(reaper.MIDI_GetProjQNFromPPQPos(t, ppq))


def _qn_to_ppq(take, qn):
    t, reaper, _ = _rt(take)
    return float(reaper.MIDI_GetPPQPosFromProjQN(t, qn))


def _get_note(take, i, sel, muted, s_, e_, chan, pitch, vel):
    t, reaper, _ = _rt(take)
    got = reaper.MIDI_GetNote(t, i)
    if not got or not got[0]:
        return False
    _, a, b, c, d, ch, p, v = got
    sel[0], muted[0], s_[0], e_[0], chan[0], pitch[0], vel[0] = bool(a), bool(b), float(c), float(d), int(ch), int(p), int(v)
    return True


def _count_items(track):
    t, reaper, _ = _rt(track)
    return int(reaper.CountTrackMediaItems(t))


def _proj_ext(_proj, sec, key, buf, size):
    # (the value's bytes, as REAPER's C API gives them; a registered NeedBig buffer: a longer one
    # of its own when the value doesn't fit)
    get = _PROJ.get(_CURRENT[0]) or list(_PROJ.values())[-1]
    data = bytes.fromhex(get(sec.decode(), key.decode()))
    reg = next((r for r in reversed(_REGS.values()) if r[0][0] == buf), None)
    if reg is not None and len(data) + 1 > reg[1][0]:
        big = ctypes.create_string_buffer(data, len(data) + 1)
        reg[2].append(big)
        reg[0][0], reg[1][0] = ctypes.addressof(big), len(data) + 1
        return len(data)
    v = data[:max(0, size - 1)] + b"\0"
    ctypes.memmove(buf, v, len(v))
    return len(v) - 1


_EXT_BUF = [None]                                # (GetExtState's answer, kept until the next: REAPER's own lasts as long)


def _ext(sec, key):
    got = _latest().GetExtState(sec.decode(), key.decode()) or ""
    _EXT_BUF[0] = ctypes.create_string_buffer(got.encode())
    return ctypes.addressof(_EXT_BUF[0])


# ---- the window's side: the fake REAPER's functions of the same names (the extension's: MOCK.native_view) ----

_KEPT = {}                                       # name -> the text last given (kept while the core reads it)


def _text(v):
    return v.encode("utf-8", "surrogateescape") if isinstance(v, str) else (v or b"")


def _kept(name, v):
    """a text answered by pointer"""
    _KEPT[name] = ctypes.create_string_buffer(_text(v))
    return ctypes.addressof(_KEPT[name])


def _into(buf, size, v):
    """a text written into the buffer handed over"""
    data = _text(v)[:max(0, size - 1)] + b"\0"
    ctypes.memmove(buf, data, len(data))


def _enum_projects(i, buf, size):
    _, path = _latest().EnumProjects(i)
    _into(buf, size, path)
    return None


def _user_inputs(title, n, captions, buf, size):
    got = _latest().GetUserInputs(title.decode(), n, captions.decode(), ctypes.string_at(buf).decode())
    ok, typed = got if isinstance(got, tuple) else (got, "")
    if ok:
        _into(buf, size, typed)
    return bool(ok)


def _user_file(buf, title, ext):
    got = _latest().GetUserFileNameForRead("", title.decode(), ext.decode())
    ok, path = got if isinstance(got, tuple) else (got, "")
    if ok:
        _into(buf, 4096, path)
    return bool(ok)


def _viewport(out, at, work):
    for k, v in enumerate(_latest().my_getViewport(0, 0, 0, 0, at[0], at[1], at[2], at[3], bool(work))):
        out[k] = int(v)


def _shortcut_desc(section, cmd, i, buf, size):
    ok, desc = _latest().GetActionShortcutDesc(None, cmd, i, "")
    _into(buf, size, desc)
    return bool(ok)


def _get_view(x, y, sp, changed):
    got = _latest().ScoreView_GetView()
    x[0], y[0], sp[0], changed[0] = float(got[0]), float(got[1]), float(got[2]), int(got[3])


_HANDED = 0x1000                                 # (a pointer that's only handed back: a window, a section)
SHELL = {
    "GetResourcePath": lambda: _kept("resources", _latest().GetResourcePath()),
    "GetProjectPath": lambda buf, size: _into(buf, size, _latest().GetProjectPath("")),
    "EnumProjects": _enum_projects, "GetUserInputs": _user_inputs,
    "GetUserFileNameForRead": _user_file,
    "ShowConsoleMsg": lambda t: _latest().ShowConsoleMsg(t.decode()),
    "ShowMessageBox": lambda t, title, kind: int(_latest().ShowMessageBox(t.decode(), title.decode(), kind)),
    "my_getViewport": _viewport, "GetMainHwnd": lambda: _HANDED, "SectionFromUniqueID": lambda i: _HANDED,
    "CountActionShortcuts": lambda s, cmd: int(_latest().CountActionShortcuts(None, cmd)), "GetActionShortcutDesc": _shortcut_desc,
    "DoActionShortcutDialog": lambda w, s, cmd, i: bool(_latest().DoActionShortcutDialog(None, None, cmd, i)),
    "ScoreView_Window": lambda op: _kept("window", _latest().ScoreView_Window(op.decode())),
    "ScoreView_ShowMenu": lambda x, y, t: int(_latest().ScoreView_ShowMenu(x, y, t.decode("utf-8", "surrogateescape"))),
    "ScoreView_GetClipboard": lambda: _kept("clipboard", _latest().ScoreView_GetClipboard()),
    "ScoreView_SetClipboard": lambda t: bool(_latest().ScoreView_SetClipboard(t.decode("utf-8", "surrogateescape"))),
    "ScoreView_Attach": lambda: bool(_latest().ScoreView_Attach()), "ScoreView_Detach": lambda: _latest().ScoreView_Detach(),
    "ScoreView_SetRect": lambda *r: _latest().ScoreView_SetRect(*r), "ScoreView_SetScene": lambda t: _latest().ScoreView_SetScene(t.decode()),
    "ScoreView_SetLine": lambda i, t: _latest().ScoreView_SetLine(i, t.decode()), "ScoreView_HasLine": lambda i: bool(_latest().ScoreView_HasLine(i)),
    "ScoreView_SetOverlay": lambda t: _latest().ScoreView_SetOverlay(t.decode()),
    "ScoreView_SetView": lambda x, y, sp: _latest().ScoreView_SetView(x, y, sp), "ScoreView_GetView": _get_view,
    "ScoreView_Panning": lambda: bool(_latest().ScoreView_Panning()),
    "ScoreEditor_Export": lambda a, b, f, dpi: int(_latest().ScoreEditor_Export(a.decode(), b.decode(), f.decode(), dpi)),
    "ScoreEditor_ToolbarButton": lambda cmd, add: int(_latest().ScoreEditor_ToolbarButton(cmd, bool(add)) or 0),
    "ScoreEditor_Pinch": lambda: float(_latest().ScoreEditor_Pinch()),
}
_RAISED = []                                     # (what the fake REAPER's side raised, for the call the core was in)


def _shelled(name, f):
    """f, an error of the fake REAPER's (a menu's item not found...) kept for core_functions: it can't cross the core"""
    def g(*a):
        try:
            return f(*a)
        except Exception as e:                   # noqa: BLE001
            _RAISED.append(e)
            return {"ScoreView_Window": lambda: _kept("window", '{"open":false}'), "ScoreView_GetClipboard": lambda: _kept("clipboard", "")}.get(name, lambda: 0)()
    return g


def _get_all(take, buf, size):
    t, _, _ = _rt(take)
    get, _ = _RAW[(take // 1_000_000) * 1_000_000]
    hexed = get(t)
    if hexed is None:
        return False
    data = bytes.fromhex(hexed)
    reg = next((r for r in reversed(_REGS.values()) if r[0][0] == buf), None)
    if reg is not None and len(data) > reg[1][0]:   # (REAPER's: a longer buffer of its own)
        big = ctypes.create_string_buffer(data, len(data))
        reg[2].append(big)
        reg[0][0], reg[1][0] = ctypes.addressof(big), len(data)
    elif len(data) <= size[0]:
        ctypes.memmove(buf, data, len(data))
    else:
        return False
    size[0] = len(data)
    return True


def _set_all(take, buf, size):
    t, _, _ = _rt(take)
    _, put = _RAW[(take // 1_000_000) * 1_000_000]
    return bool(put(t, ctypes.string_at(buf, size).hex()))


def _set_note(take, i, sel, muted, s_, e_, chan, pitch, vel, nosort):
    t, reaper, _ = _rt(take)
    v = lambda p: p[0] if p else None              # (a null pointer: as it is)
    return bool(reaper.MIDI_SetNote(t, i, v(sel), v(muted), v(s_), v(e_), v(chan), v(pitch), v(vel), v(nosort)))


def _sort(take):
    t, reaper, _ = _rt(take)
    reaper.MIDI_Sort(t)
    return True


def _register(ptr, size):
    tok = max(_REGS, default=0) + 1
    _REGS[tok] = [ptr, size, []]
    return tok


def _clear(tok):
    for k in [k for k in _REGS if k >= tok]:
        del _REGS[k]


def _recent_input(i, buf, size, ts, dev, pos, loops):
    seq, msg, t = _MIDI_IN.get(_CURRENT[0], list(_MIDI_IN.values())[-1])(i)   # (its bytes as hex: binary)
    data = bytes.fromhex(msg or "")[:max(0, size[0])]
    if buf and data:
        ctypes.memmove(buf, data, len(data))
    size[0] = len(data)
    if ts:
        ts[0] = int(t or 0)
    return int(seq or 0)


def _device_info(attr, buf, size):
    got = _latest().GetAudioDeviceInfo(attr.decode())
    ok, v = (got[0], got[1]) if isinstance(got, tuple) else (got, "")
    data = (v or "").encode()[:max(0, size - 1)] + b"\0"
    ctypes.memmove(buf, data, len(data))
    return bool(ok)


def _on_stop():
    f = _latest().OnStopButton
    if f:
        f()


_HOST_FUNCS = {name: HOST_TYPES[name](f) for name, f in {
    "GetSetMediaItemTakeInfo_String": _string_fn("GetSetMediaItemTakeInfo_String"),
    "GetSetMediaTrackInfo_String": _string_fn("GetSetMediaTrackInfo_String"),
    "GetMediaItemTake_Track": lambda h: _handle_of(h, lambda t, r: r.GetMediaItemTake_Track(t)),
    "GetMediaItemTake_Item": lambda h: _handle_of(h, lambda t, r: r.GetMediaItemTake_Item(t)),
    "GetMediaItemInfo_Value": _item_value, "TimeMap2_timeToQN": _time_to_qn,
    "MIDI_GetProjQNFromPPQPos": _ppq_to_qn, "MIDI_GetPPQPosFromProjQN": _qn_to_ppq, "MIDI_GetNote": _get_note,
    "CountTrackMediaItems": _count_items,
    "GetTrackMediaItem": lambda h, i: _handle_of(h, lambda t, r: r.GetTrackMediaItem(t, i)),
    "GetActiveTake": lambda h: _handle_of(h, lambda t, r: r.GetActiveTake(t)),
    "TakeIsMIDI": lambda h: bool(_rt(h)[1].TakeIsMIDI(_rt(h)[0])), "GetProjExtState": _proj_ext, "GetExtState": _ext, "SetExtState": lambda sec, key, v, p: _latest().SetExtState(sec.decode(), key.decode(), v.decode(), bool(p)),
    "MIDI_GetAllEvts": _get_all, "MIDI_SetAllEvts": _set_all, "MIDI_SetNote": _set_note,
    "MIDI_GetHash": _get_hash, "MIDI_CountEvts": _count,
    "MIDI_GetCC": _get_cc, "MIDI_GetCCShape": _cc_shape, "MIDI_InsertCC": _insert_cc, "MIDI_DeleteCC": _delete_cc,
    "MIDI_SetCCShape": _set_cc_shape, "MIDI_SetCC": _set_cc, "MIDI_Sort": _sort, "MIDI_SelectAll": lambda h, sel: _rt(h)[1].MIDI_SelectAll(_rt(h)[0], bool(sel)), "realloc_cmd_register_buf": _register, "realloc_cmd_clear": _clear,
    "TimeMap_GetMeasureInfo": _measure_info, "CountTempoTimeSigMarkers": _count_tempo, "GetTempoTimeSigMarker": _get_tempo,
    "TimeMap2_QNToTime": _qn_to_time, "GetTrack": _get_track,
    "GetParentTrack": lambda h: _handle_of(h, lambda t, r: r.GetParentTrack(t)), "GetTrackName": _track_name,
    "TrackFX_GetCount": _fx_count, "TrackFX_GetNamedConfigParm": _fx_named, "TrackFX_GetFXName": _fx_name,
    "TrackFX_GetParam": _fx_param, "CountTracks": _count_tracks, "GetMediaTrackInfo_Value": _track_value,
    "TrackFX_GetInstrument": _fx_instrument,
    "MIDIEditor_GetActive": _editor_active, "MIDIEditor_GetTake": _editor_take,
    "ValidatePtr": lambda p, _t: bool(p), "GetMediaItemTakeInfo_Value": _take_value,
    "MIDI_EnumSelNotes": lambda h, i: int(_rt(h)[1].MIDI_EnumSelNotes(_rt(h)[0], i)),
    "Master_GetTempo": lambda: float(_latest().Master_GetTempo()), "TimeMap_GetTimeSigAtTime": _timesig_at,
    "TimeMap_QNToMeasures": _qn_measures, "SetTempoTimeSigMarker": _set_tempo,
    "DeleteTempoTimeSigMarker": lambda _p, i: bool(_native(_latest(), "DeleteTempoTimeSigMarker")(None, i)),
    "FindTempoTimeSigMarker": lambda _p, t: int(_latest().FindTempoTimeSigMarker(None, t)),
    "GetSetTempoTimeSigMarkerFlag": _tempo_flag, "SetMediaItemInfo_Value": _set_item_value,
    "UpdateTimeline": lambda: _latest().UpdateTimeline(),
    "MIDI_SetItemExtents": lambda h, qs, qe: bool(_rt(h)[1].MIDI_SetItemExtents(_rt(h)[0], qs, qe)),
    "SetMediaItemTakeInfo_Value": _set_value("SetMediaItemTakeInfo_Value"), "GetSet_LoopTimeRange": _loop_range,
    "Main_OnCommand": lambda cmd, flag: _latest().Main_OnCommand(cmd, flag),
    "InsertTrackAtIndex": lambda i, defaults: _native(_latest(), "InsertTrackAtIndex")(i, bool(defaults)),
    "SetMediaTrackInfo_Value": _set_value("SetMediaTrackInfo_Value"), "CreateNewMIDIItemInProj": _new_midi_item,
    "CreateTrackSend": _create_send, "SetTrackSendInfo_Value": _send_value,
    "TrackList_AdjustWindows": lambda minor: _latest().TrackList_AdjustWindows(bool(minor)),
    "GetMasterTrack": _master_track, "SetProjExtState": _set_proj_ext,
    "time_precise": lambda: float(_latest().time_precise()), "GetPlayState": lambda: int(_latest().GetPlayState()),
    "GetCursorPosition": lambda: float(_latest().GetCursorPosition()), "GetPlayPosition": lambda: float(_latest().GetPlayPosition()),
    "SetEditCurPos": lambda t, view, play: _latest().SetEditCurPos(t, bool(view), bool(play)),
    "MarkProjectDirty": lambda proj: _latest().MarkProjectDirty(0),
    "OnStopButton": _on_stop, "StuffMIDIMessage": lambda mode, a, b, c: _latest().StuffMIDIMessage(mode, a, b, c),
    "MIDI_GetRecentInputEvent": _recent_input, "GetAudioDeviceInfo": _device_info,
    "CountSelectedMediaItems": lambda _p: int(_latest().CountSelectedMediaItems(None)),
    "GetSelectedMediaItem": _get_selected_item,
    # (REAPER's own undo, past tests/score_undo.lua's shims: the core's undo calls them, undo.rs)
    "Undo_BeginBlock2": lambda _p: _native(_latest(), "Undo_BeginBlock2")(None),
    "Undo_EndBlock2": lambda _p, name, flags: _native(_latest(), "Undo_EndBlock2")(None, name.decode(), flags),
    "Undo_OnStateChangeEx": lambda name, flags, tr: _native(_latest(), "Undo_OnStateChangeEx")(name.decode(), flags, tr),
    "GetProjectStateChangeCount": lambda _p: int(_latest().GetProjectStateChangeCount(None)),
    **{name: _shelled(name, f) for name, f in SHELL.items()}}.items()}


@GET_FUNC
def _get_func(name):
    name = name.decode()
    f = _HOST_FUNCS.get(name)
    if name in SHELL and not _latest()[name]:    # (what the fake REAPER hasn't: macOS's, or the extension not there)
        return None
    return ctypes.cast(f, ctypes.c_void_p).value if f else None


def host_get_func(lua):
    """the GetFunc handing out the fake REAPER's functions (one for the process; each call reaches
    the runtime its take is of)"""
    handles(lua)
    return _get_func


def core_functions(lua):
    """the core's functions as REAPER's ReaScript has them (strings in and out), a fresh core"""
    dll = core_dll()
    dll.ScoreCore_Reset()
    dll.ScoreCore_SetFonts(1)                    # (text measured as the fake REAPER does)
    dll.ScoreCore_SetHost(host_get_func(lua))    # (the fake REAPER's functions: HOSTS.md phase 2)
    handle, _ = handles(lua)
    base = int(lua.eval("__HANDLES.base"))
    t = lua.table()
    for name, args, res in CORE_API:
        f = getattr(dll, "ScoreCore_" + name)

        def call(*a, f=f, args=args, res=res):
            _CURRENT[0] = base
            conv = [(x.encode() if isinstance(x, str) else (x or b"")) if k == "s" else
                    (float(x or 0) if k == "d" else (handle(x) or None) if k == "p" else int(x or 0))
                    for k, x in zip(args, a)]
            _RAISED.clear()
            r = f(*conv)
            if _RAISED:
                raise _RAISED.pop(0)
            if isinstance(r, bytes):
                try:
                    return r.decode()
                except UnicodeDecodeError:          # (bytes that aren't UTF-8: to Lua as they are)
                    return r
            return r
        t[name] = call
    return t


def runtime():
    lua = lua54.LuaRuntime(unpack_returned_tuples=True)
    # (tests/score_reads.lua: what the tests read beside the editor)
    tests = (Path(__file__).resolve().parent.parent / "tests").as_posix()
    lua.execute(f'package.path = [[{tests}/?.lua;]] .. package.path')
    lua.globals().MOCK_CORE = lambda: core_functions(lua)
    # (SCORE_LANES=1: ExtState ScoreEditor/notation_lanes on, the notation lanes read where a take
    # has them: MIDI_PROFILES.md, phase 2)
    if os.environ.get("SCORE_LANES") == "1":
        lua.globals().MOCK_LANES = True
    # (SCORE_LINK=off|push|pull: the project's Link mode where a test sets none; Bidirectional else)
    if os.environ.get("SCORE_LINK"):
        lua.globals().MOCK_LINK = os.environ["SCORE_LINK"]
    return lua


def to_py(obj):
    """Convert Lua tables to Python dicts/lists recursively."""
    if lua54.lua_type(obj) != "table":
        return obj
    keys = list(obj.keys())
    if keys and all(isinstance(k, int) for k in keys) and sorted(keys) == list(range(1, len(keys) + 1)):
        return [to_py(obj[k]) for k in sorted(keys)]
    return {k: to_py(obj[k]) for k in keys}


def to_lua(lua, obj):
    if isinstance(obj, dict):
        t = lua.table()
        for k, v in obj.items():
            t[k] = to_lua(lua, v)
        return t
    if isinstance(obj, (list, tuple)):
        t = lua.table()
        for i, v in enumerate(obj, 1):
            t[i] = to_lua(lua, v)
        return t
    return obj
