"""A keyboard's track split into its hands', the core's (core/score_core/src/edits/tracks.rs, the
act "split_hands": docs/HOSTS.md, phase 4, group 5, and phase 7 step 3; the Lua's own, which this
suite compared it with on random projects, gone since phase 6 step 10):
random projects (one to three tracks, a folder or not, named or not, Sample Player on the
keyboard's track or not; one to three items on it, back to back or apart, looped or not; notes on
both sides of middle C on both channels; CCs; the takes' data; a tempo change or not): each split
made by the core through REAPER's own functions (the editor's Lua track setters aren't called),
each split's undo point keeping the whole project, the notes all in the two hands' tracks. REAPER
making no send: the edit fails, said so. (An empty bar put in: tests/test_editor_state.py.) Skipped
when the core's library isn't built.

usage: python tests/test_tracks_core.py"""
import locale
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
from luaenv import BUILD, CRATE, DLL, core_functions, runtime  # noqa: E402

MOCK = (ROOT / "tests" / "mock_reaper.lua").as_posix()
fails = 0


def check(name, ok, detail=""):
    global fails
    print(("PASS " if ok else "FAIL ") + name + ("" if ok else f"  ({detail})"))
    if not ok:
        fails += 1


locale.setlocale(locale.LC_CTYPE, "C")          # (Lua as REAPER runs it)

if not DLL.exists():
    print(f"SKIP: no {DLL} (cargo {' '.join(BUILD)} in {CRATE.relative_to(ROOT).as_posix()})")
    sys.exit(0)

lua = runtime()
lua.globals().MOCK_CORE = lambda: core_functions(lua)     # (the notes' and lanes' core functions: the mock's)
lua.execute(f'MOCK = dofile([[{MOCK}]]); MOCK_PORT = nil')
lua.execute(r'''
  ACT = require("score_acts"); SR = require("score_reads")
  function clean(t) return (tostring(t):gsub("[\128-\255%z]", function(c) return string.format("\\x%02x", c:byte()) end)) end
  local function pick(R, list) return list[R(1, #list)] end

  -- a keyboard's take: notes around middle C on both channels (some overlapping one of their
  -- pitch), CCs on both channels with shapes, its data
  local function fill(R, it)
    local notes = {}
    for _ = 1, R(0, 16) do
      local s = R(0, 15) * 240
      local len = pick(R, { 240, 480, 960, 120 })
      notes[#notes + 1] = { s, s + len, R(40, 84), R() < 0.4, R(1, 127), R() < 0.2 and 1 or 0 }
      if R() < 0.1 then notes[#notes + 1] = { s + 120, s + len + 240, notes[#notes][3], false, 90, notes[#notes][6] } end
    end
    table.sort(notes, function(a, b) if a[1] ~= b[1] then return a[1] < b[1] end return a[3] < b[3] end)
    it.notes = notes
    it.ccs = {}
    for _ = 1, R(0, 6) do
      it.ccs[#it.ccs + 1] = { R(0, 15) * 240, pick(R, { 11, 1, 15, 16, 64, 20 }), R(0, 127), pick(R, { 0, 0, 1, 2 }), R() < 0.3 and 1 or 0 }
    end
    table.sort(it.ccs, function(a, b) return a[1] < b[1] end)
  end
  local function data(R, it)
    local take = it.take
    take.ext = {}
    local spell, written, voice = {}, {}, {}
    for _, n in ipairs(it.notes) do
      if R() < 0.3 then spell[#spell + 1] = n[1] .. ":" .. n[3] .. ":" .. R(0, 6) end
      if R() < 0.3 then written[#written + 1] = n[1] .. ":" .. SR.kp(n[3], n[6]) .. ":" .. R(1, 1200) .. ":" .. (n[2] - n[1]) end
      if R() < 0.15 then voice[#voice + 1] = n[1] .. ":" .. n[3] end
    end
    if R() < 0.8 then take.ext["P_EXT:ScoreEditor.spell"] = table.concat(spell, " ") end
    if R() < 0.7 then take.ext["P_EXT:ScoreEditor.written"] = table.concat(written, " ") end
    if R() < 0.5 then take.ext["P_EXT:ScoreEditor.voice"] = table.concat(voice, " ") end
    if R() < 0.4 then
      local recs = {}
      for _, n in ipairs(it.notes) do
        if R() < 0.85 then recs[#recs + 1] = { s = n[1], p = SR.kp(n[3], n[6]), len = pick(R, { n[2] - n[1], 480, 120 }) } end
      end
      SR.write_layer(take, recs)
    end
  end

  -- a project (a seed's): the keyboard's track (KEY: its index), others around it
  function project(seed, lanes)
    math.randomseed(seed)
    local R = math.random
    MOCK_LANES = lanes or nil
    local items, at = {}, pick(R, { 0, 0, 2 })
    for i = 1, R(1, 3) do
      local len = pick(R, { 4, 8, 6 })
      items[i] = { pos = at, len = len, loop = R() < 0.5 and 1 or 0, notes = {}, ccs = {} }
      at = at + len + pick(R, { 0, 0, 2 })
    end
    local key = { name = pick(R, { "Piano", "Harp", "" }), items = items }
    if R() < 0.3 then key.fx = { { ident = "Sample Player", params = { [2] = pick(R, { 0, 1, 2 }) } } } end
    local other = { name = "Flute", items = { { pos = 0, len = 4, notes = { { 0, 480, 72, false, 90, 0 } }, ccs = {} } } }
    local layout = R(1, 4)
    local tracks
    if layout == 1 then tracks, KEY = { key }, 1
    elseif layout == 2 then tracks, KEY = { other, key }, 2
    elseif layout == 3 then                                -- (the last of a folder: it closes it)
      tracks, KEY = { { name = "Strings", items = {} }, other, key }, 3
      other.parent, key.parent = 1, 1
    else                                                   -- (a folder itself: not split)
      tracks, KEY = { key, other }, 1
      other.parent = 1
    end
    MOCK.setup(tracks, { KEY })
    MOCK.projext, MOCK.loop, MOCK.commands = {}, { R(0, 3), R(4, 8) }, {}
    for _, it in ipairs(items) do fill(R, it); data(R, it) end
    for _, k in ipairs({ "clef", "clef_upper", "clef_lower", "group", "dynamics_staff" }) do
      if R() < 0.5 then key.ext["P_EXT:ScoreEditor." .. k] = pick(R, { "treble", "bass", "1", "brace" }) end
    end
    MOCK.markers = R() < 0.3 and { { time = pick(R, { 2, 3 }), bpm = pick(R, { 90, 144 }), num = 0, den = 0 } } or {}
    -- (every take's GUID now, in order: the mock gives one when first asked, REAPER when the take is made)
    MOCK.take_guids = 0
    for _, tr in ipairs(MOCK.tracks) do
      for _, it in ipairs(tr.items) do reaper.GetSetMediaItemTakeInfo_String(it.take, "GUID", "", false) end
    end
  end
  -- (a new item's take its GUID when it's made, as in REAPER)
  do
    local new = reaper.CreateNewMIDIItemInProj
    function reaper.CreateNewMIDIItemInProj(...)
      local it = new(...)
      reaper.GetSetMediaItemTakeInfo_String(it.take, "GUID", "", false)
      return it
    end
  end

  -- the seed's split (its transposition as written from the seed), run: whether it went through, its error
  function split(seed)
    math.randomseed(seed * 7919 + 13)
    local shift = pick(math.random, { "none", 0, 12, -12, 5 })
    if shift == "none" then shift = nil end
    return pcall(ACT, { MOCK.tracks[KEY] }, "split_hands", { track = KEY - 1, shift = shift })
  end
  -- the notes of the project's tracks but `but`, each as it plays
  function notes(but)
    local out = {}
    for i, tr in ipairs(MOCK.tracks) do
      if i ~= but then
        for _, it in ipairs(tr.items or {}) do
          for _, n in ipairs(it.notes or {}) do out[#out + 1] = string.format("%.9g %s %s %s %s", it.pos, n[1], n[2], n[3], n[5] or 100) end
        end
      end
    end
    table.sort(out)
    return table.concat(out, "\n")
  end
''')

# the core makes the tracks, items and sends through REAPER's own functions, not the editor's
# wrapped ones, and each split's undo point keeps the whole project
r = lua.eval(r'''(function()
  local lua_calls, saved = 0, {}
  for _, name in ipairs({ "InsertTrackAtIndex", "SetMediaTrackInfo_Value", "CreateTrackSend", "SetTrackSendInfo_Value" }) do
    local f = reaper[name]
    saved[name] = f
    reaper[name] = function(...) lua_calls = lua_calls + 1; return f(...) end
  end
  local n, folders, bad = 0, 0, nil
  local function wrong(seed, what) bad = bad or ("seed " .. seed .. ": " .. what) end
  for seed = 1, 400 do
    project(seed)
    local count, undos, c0 = #MOCK.tracks, #(MOCK.undo_flags or {}), lua_calls
    local folder = reaper.GetMediaTrackInfo_Value(MOCK.tracks[KEY], "I_FOLDERDEPTH") >= 1
    local ok, err = split(seed)
    local flags = MOCK.undo_flags or {}
    if not ok then wrong(seed, tostring(err))
    elseif folder then
      folders = folders + 1
      if #MOCK.tracks ~= count or #flags ~= undos then wrong(seed, "a folder split") end
    else
      n = n + 1
      if #MOCK.tracks ~= count + 2 then wrong(seed, (#MOCK.tracks - count) .. " tracks made") end
      if lua_calls > c0 then wrong(seed, (lua_calls - c0) .. " Lua setter calls") end
      if #flags ~= undos + 1 or flags[#flags] ~= -1 then wrong(seed, "undo flags " .. tostring(flags[#flags])) end
    end
  end
  for name, f in pairs(saved) do reaper[name] = f end
  return bad == nil and n > 100 and folders > 20,
         clean(bad or (n .. " splits, each the core's, none through the Lua's setters, each undo point the whole project; " .. folders .. " folders left as they are"))
end)()''')
check("the core makes the tracks itself, the undo point keeps the project; a folder isn't split", r[0], r[1])

# REAPER making no send: the edit fails, the message where the score would be saying it
r = lua.eval(r'''(function()
  local seed, native = 1, reaper.__native
  local real = native.CreateTrackSend
  project(seed)
  while reaper.GetMediaTrackInfo_Value(MOCK.tracks[KEY], "I_FOLDERDEPTH") >= 1 do seed = seed + 1; project(seed) end
  function native.CreateTrackSend() return -1 end
  local ok, err = split(seed)
  native.CreateTrackSend = real
  local said = tostring(reaper.ScoreCore_EditorState()):match("Edit failed: [^\"]*") or ""
  return ok and said:find("send", 1, true) ~= nil, clean(tostring(ok) .. " " .. tostring(err) .. " " .. said)
end)()''')
check("REAPER makes no send: the edit fails, and it's said", r[0], r[1])

print("FAILS:", fails)
sys.exit(1 if fails else 0)
