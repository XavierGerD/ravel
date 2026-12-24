"""S.collect's readings kept between rebuilds (core/score_core/src/collect.rs, ScoreCore_Collect:
each track's reading key; docs/HOSTS.md phase 3): through random changes to everything a reading
depends on (names, folders, items, takes, notes, selections, Score Editor data, a hand's other
hands, the tempo map, Sample Player's dynamics source), S.collect gives what a fresh
reading gives after every change. (The comparisons with the Lua's keyboards, seeds and keys went
with the Lua: docs/HOSTS.md phase 6 step 6.) Skipped when the core's library isn't built.

usage: python tests/test_collect_core.py"""
import locale
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
import luaenv  # noqa: E402
from luaenv import BUILD, CORE_API, CRATE, DLL, core_functions, runtime  # noqa: E402

luaenv.DEFAULT_PROFILE[0] = False

MOCK = (ROOT / "tests" / "mock_reaper.lua").as_posix()
FACTORY = ""                                      # (the editor's own: in the core)
fails = 0


def check(name, ok, detail=""):
    global fails
    print(("PASS " if ok else "FAIL ") + name + ("" if ok else f"  ({detail})"))
    if not ok:
        fails += 1


locale.setlocale(locale.LC_CTYPE, "C")

if not DLL.exists():
    print(f"SKIP: no {DLL} (cargo {' '.join(BUILD)} in {CRATE.relative_to(ROOT).as_posix()})")
    sys.exit(0)

user_dir = tempfile.mkdtemp()
lua = runtime()
lua.execute(f'MOCK = dofile([[{MOCK}]]); MOCK_PORT = nil; MOCK_LANES = true')
core = core_functions(lua)
for name, _, _ in CORE_API:
    if name.startswith(("Lanes", "Source", "Error", "TrackRead", "Collect", "EditorFrame", "EditorState", "Reset", "SetFonts", "Layout", "Pages", "Find", "Hits", "Marks")):
        lua.globals().reaper["ScoreCore_" + name] = core[name]
lua.execute(f'''
  S = require("score_reads"); LN = require("score_reads").LN; PT = require("score.port")
  reaper.ScoreCore_LanesProfiles([[{FACTORY}]] .. "\\n" .. [[{user_dir}]])
  function exact(a, b, seen)
    if type(a) ~= type(b) then return false end
    if type(a) == "number" then return math.type(a) == math.type(b) and a == b end
    if type(a) ~= "table" or rawequal(a, b) then return a == b end
    for k, v in pairs(a) do if not exact(v, b[k]) then return false end end
    for k in pairs(b) do if a[k] == nil then return false end end
    return true
  end
  -- where two values first differ: a path and both sides
  function where(a, b, path)
    path = path or ""
    if type(a) ~= type(b) or type(a) ~= "table" or rawequal(a, b) then
      if exact(a, b) then return nil end
      local function show(v) return tostring(v) .. "(" .. (math.type(v) or type(v)) .. ")" end
      return path .. ": kept " .. show(a) .. " / fresh " .. show(b)
    end
    if a.item and a.take then return nil end                  -- (a take)
    local keys = {{}}
    for k in pairs(a) do keys[k] = true end
    for k in pairs(b) do keys[k] = true end
    for k in pairs(keys) do
      local w = where(a[k], b[k], path .. "." .. tostring(k))
      if w then return w end
    end
  end

  NAMES = {{ "Flute", "Violin 1", "Snare Drum", "Contrabass", "Synth", "Guitar", "Harp", "Timpani", "Lead", "Triangle", "Viola" }}
  CCS = {{ 15, 16, 18, 19, 20, 24, 25, 64, 102, 103, 111, 11, 1, 2, 7 }}
  EFFECTS = {{ "staccato", "staccatissimo", "legato", "tenuto", "mf", "fp", "pizzicato", "none", "bogus", "" }}

  local function random_items(R)
    local items = {{}}
    for k = 1, R(1, 2) do
      local notes, ccs, ext = {{}}, {{}}, {{}}
      local starts = {{}}
      for _ = 1, R(0, 16) do
        local s = R(0, 15) * 240
        if not starts[s] then
          starts[s] = true
          notes[#notes + 1] = {{ s, s + R(1, 4) * 120, R(28, 90), false, 80, R() < 0.2 and 1 or 0 }}
        end
      end
      table.sort(notes, function(a, b) return a[1] < b[1] end)
      for _ = 1, R(0, 14) do
        ccs[#ccs + 1] = {{ R(0, 16) * 240, CCS[R(1, #CCS)], R(0, 127), 0, R() < 0.25 and 1 or 0 }}
      end
      table.sort(ccs, function(a, b) return a[1] < b[1] end)
      if #notes > 0 and R() < 0.4 then
        local vo = {{}}
        for _ = 1, R(1, 3) do local n = notes[R(1, #notes)]; vo[#vo + 1] = n[1] .. ":" .. n[3] end
        ext["P_EXT:ScoreEditor.voice"] = table.concat(vo, " ")
      end
      if R() < 0.5 then
        local m = {{}}
        for _ = 1, R(1, 5) do
          local e = EFFECTS[R(1, #EFFECTS)]
          m[#m + 1] = string.format("%s|%d|%s|%s%s", R() < 0.2 and tostring(R(0, 3000) + 0.5) or tostring(R(0, 15) * 240),
                                    R(40, 80), e, R() < 0.3 and "a%7Cb c" or "txt", R() < 0.3 and "|cls" or "")
        end
        if R() < 0.2 then m[#m + 1] = "x|1|a|b" end
        ext["P_EXT:ScoreEditor.custom_marks"] = table.concat(m, ";") .. ";"
        if R() < 0.5 then ext["P_EXT:ScoreEditor.mark_repeats"] = string.format("15:%d.000 15:%d.000 25:0.000", R(0, 15) * 240, R(0, 15) * 240) end
      end
      items[#items + 1] = {{ pos = (k - 1) * 2, len = 2 + R(), notes = notes, ccs = ccs, mute = R() < 0.1 and 1 or nil, ext = ext }}
    end
    return items
  end

  -- a random project: instruments, and a keyboard or two written as a folder of hands
  function random_project(seed)
    math.randomseed(seed)
    local R = math.random
    MOCK.markers = {{}}
    MOCK.ext["ScoreEditor/link"] = ({{ nil, "off", "push" }})[R(1, 3)]
    local tracks = {{}}
    for _ = 1, R(1, 3) do tracks[#tracks + 1] = {{ name = NAMES[R(1, #NAMES)], items = random_items(R) }} end
    for _ = 1, R(0, 2) do
      local f = #tracks + 1
      tracks[f] = {{ name = R() < 0.5 and "Piano" or "Organ", items = {{}} }}
      local names = R() < 0.5 and {{ "R.H.", "L.H." }} or {{ "Upper", "Lower", "Pedal" }}
      for _, n in ipairs(names) do tracks[#tracks + 1] = {{ name = n, parent = f, items = random_items(R) }} end
    end
    MOCK.setup(tracks, {{}})
    for _, tr in ipairs(MOCK.tracks) do
      local function put(k, v) tr.ext["P_EXT:ScoreEditor." .. k] = v end
      if R() < 0.4 then put("clef", ({{ "grand", "single", "treble", "bass", "alto", "percussion", "bogus" }})[R(1, 7)]) end
      if R() < 0.2 then put("group", "g1") end
      if R() < 0.3 then put("clef_upper", ({{ "treble", "alto", "bogus" }})[R(1, 3)]); put("clef_lower", ({{ "bass", "tenor", "x" }})[R(1, 3)]) end
      if R() < 0.3 then put("key", ({{ "-2", "3", "x", "1.0" }})[R(1, 4)]) end
      if R() < 0.2 then put("perc_pitch", ({{ "38", "x", "40.0" }})[R(1, 3)]) end
      if R() < 0.3 then put("abbr", "Fl.") end
      if R() < 0.4 then put("dynamics_staff", ({{ "480:1;960.4:2;x:1;1440:3;", "0:2;", "3.5:1;7:2", "12" }})[R(1, 4)]) end
      if R() < 0.3 then put("midi_profile", "Sample") end
      if R() < 0.25 then tr.fx = {{ {{ ident = "Sample Player", params = {{ [2] = R(0, 3) }} }} }} end
      for _, it in ipairs(tr.items) do for k, v in pairs(it.ext) do it.take.ext = it.take.ext or {{}}; it.take.ext[k] = v end end
      pcall(function()
        if R() < 0.3 then S.set_lyric(tr, R(0, 8) * 480, "la", R() < 0.5) end
        if R() < 0.3 then S.set_clef_change(tr, "clefs", R(1, 8) * 480, "bass") end
        if R() < 0.3 then S.set_clef_change(tr, "clefs_upper", R(1, 8) * 480, "alto") end
        if R() < 0.3 then S.set_ottava(tr, "ottava", 480, 1920, 1) end
        if R() < 0.3 then S.set_mark_offset(tr, "marks_dy", "dyn|mf|480|", R(1, 4)) end
        if R() < 0.3 then S.set_mark_offset(tr, "marks_dy_upper", "dyn|p|0|", -2) end
        if R() < 0.3 then S.set_transposition(tr, -2, -1) end
        if R() < 0.3 then S.set_text_pin(tr, R(0, 8) * 480, true) end
      end)
    end
  end
  -- the shown tracks and their keyboards, as S.collect finds them
  function staves()
    local tracks = S.tracks(0)
    local hands = {{}}
    for _, tr in ipairs(tracks) do
      local p = reaper.GetParentTrack(tr)
      if p then
        local _, pname = reaper.GetTrackName(p)
        if pname:find("^Piano") or pname:find("^Organ") then
          hands[p] = hands[p] or {{ name = pname }}
          table.insert(hands[p], tr)
        end
      end
    end
    local out = {{}}
    for _, tr in ipairs(tracks) do
      local p = reaper.GetParentTrack(tr)
      out[#out + 1] = {{ tr, p and hands[p] and #hands[p] >= 2 and hands[p] or nil }}
    end
    return out
  end
''')
lua.execute(r'''
  function plain(v)
    if type(v) ~= "table" then return v end
    if v.item and v.ext then return "take" .. tostring(v.item.pos) end
    if v.items and v.ext then return v.name end
    local o = {}
    for k, x in pairs(v) do o[k] = plain(x) end
    return o
  end
  function bump() MOCK.state_count = (MOCK.state_count or 1) + 1 end
  -- the seeds' values of every track
  function seeds()
    local out = {}
    for i, tr in ipairs(MOCK.tracks) do
      out[i] = (tr.ext["P_EXT:ScoreEditor.midi_profile"] or "-") .. "/" .. (tr.ext["P_EXT:ScoreEditor.midi_profile_seen"] or "-")
    end
    return table.concat(out, " ")
  end
  -- a project for the seeds: Sample on a track, in its MIDI, its lanes kept; profiles kept, seen
  local FX = { "JS: Sample Player", "VST3i: Sample (Wallander)", "VST: ReaEQ (Cockos)", "" }
  function seed_project(seed)
    random_project(seed)
    math.randomseed(seed * 7 + 1)
    local R = math.random
    for _, tr in ipairs(MOCK.tracks) do
      tr.ext["P_EXT:ScoreEditor.midi_profile"] = ({ nil, nil, "Sample", "None", "" })[R(1, 5)]
      tr.ext["P_EXT:ScoreEditor.midi_profile_seen"] = ({ nil, nil, nil, "1", "" })[R(1, 5)]
      if R() < 0.4 then
        tr.fx = {}
        for _ = 1, R(1, 2) do tr.fx[#tr.fx + 1] = { ident = FX[R(1, #FX)], params = {} } end
      end
      for _, it in ipairs(tr.items) do
        if R() < 0.15 then it.take.ext = it.take.ext or {}; it.take.ext["P_EXT:ScoreEditor.lanes"] = "x" end
      end
    end
  end

  -- a random change to what a reading depends on (or to nothing it depends on)
  local CHANGES = {
    function(R, tr) tr.name = tr.name .. "x" end,
    function(R, tr) local it = tr.items[1]; if it then it.pos = it.pos + 1 end end,
    function(R, tr) local it = tr.items[1]; if it then it.len = it.len + 0.5 end end,
    function(R, tr) local it = tr.items[1]; if it then it.mute = (it.mute == 1) and 0 or 1 end end,
    function(R, tr) local it = tr.items[1]; if it then it.loop = (it.loop == 1) and 0 or 1 end end,
    function(R, tr) local it = tr.items[1]; if it then it.take.D_PLAYRATE = 2 end end,
    function(R, tr) local it = tr.items[1]; if it then it.soffs = (it.soffs or 0) + 1 end end,
    function(R, tr) local it = tr.items[1]; if it and it.notes[1] then it.notes[1][3] = it.notes[1][3] + 1 end end,
    function(R, tr) local it = tr.items[1]; if it and it.notes[1] then it.notes[1][4] = not it.notes[1][4] end end,
    function(R, tr) local it = tr.items[1]; if it then it.notes[#it.notes + 1] = { 3840, 4080, 60, false, 80, 0 } end end,
    function(R, tr) local it = tr.items[1]; if it then it.take.ext = it.take.ext or {}; it.take.ext["P_EXT:ScoreEditor.spell"] = "0:60:" .. R(0, 6) end end,
    function(R, tr) local it = tr.items[1]; if it then it.take.ext = it.take.ext or {}; it.take.ext["P_EXT:ScoreEditor.other"] = tostring(R()) end end,
    function(R, tr) tr.ext["P_EXT:ScoreEditor.key"] = tostring(R(-3, 3)) end,
    function(R, tr) tr.ext["P_EXT:ScoreEditor.gap"] = tostring(R(1, 9)) end,
    function(R, tr) tr.ext["P_EXT:ScoreEditor.lyrics"] = R(0, 9) .. "\tla\t\t" end,
    function(R, tr) reaper.SetTempoTimeSigMarker(0, -1, R(1, 8), 0, 0, 60 + R(0, 60), 0, 0, false) end,
    function(R, tr) tr.fx = { { ident = "Sample Player", params = { [2] = R(0, 3) } } } end,
    function(R, tr) local p = reaper.GetParentTrack(tr); if p then p.name = p.name == "Piano" and "Pianx" or "Piano" end end,
    function(R, tr) end,
  }
  function change(R)
    local tr = MOCK.tracks[R(1, #MOCK.tracks)]
    local k = R(1, #CHANGES)
    CHANGES[k](R, tr)
    bump()
    return "change " .. k .. " on " .. tr.name
  end
''')


r = lua.eval(r'''(function()
  local reads = 0
  for seed = 1, 120 do
    seed_project(seed)
    math.randomseed(seed * 3 + 2)
    local R = math.random
    for step = 1, 8 do
      local did = step > 1 and change(R) or "start"
      local inputs, _, tracks = S.collect(0)
      for i, st in ipairs(staves()) do
        if tracks[i] ~= st[1] then return false, "seed " .. seed .. ": the tracks" end
        local w = where(plain(inputs[i]), plain((S.read_input(0, st[1], st[2]))))
        if w then return false, "seed " .. seed .. " step " .. step .. " (" .. did .. "), " .. st[1].name .. w end
        reads = reads + 1
      end
    end
  end
  return true, reads .. " inputs"
end)()''')
check("S.collect: after every change, what a fresh reading gives", r[0], r[1])

# the editor's frame (frame.rs, score_ffi's read_score): a track read again only when what it's read from
# changed; the score laid out with the readings kept is the one everything read afresh gives
r = lua.eval(r'''(function()
  local function laid()
    local r = PT.chunk(reaper.ScoreCore_EditorFrame('{"id":77,"op":"lay","log":true}'), "ScoreCore_EditorFrame")
    if not r.laid then return "no score: " .. tostring(load(reaper.ScoreCore_EditorState())().message) end
    local notes = PT.chunk(reaper.ScoreCore_FindNotes("{}"), "ScoreCore_FindNotes")
    local marks = PT.chunk(reaper.ScoreCore_FindMarks("{}"), "ScoreCore_FindMarks")
    return table.concat({ reaper.ScoreCore_Layout(), reaper.ScoreCore_Pages() or "-", reaper.ScoreCore_Hits(table.concat(notes, " ")) or "-",
                          reaper.ScoreCore_Marks(table.concat(marks, " ")) or "-" }, "\n")
  end
  local scores, moved = 0, 0
  for seed = 1, 25 do
    reaper.ScoreCore_Reset()
    seed_project(seed)
    math.randomseed(seed * 5 + 3)
    local last = laid()
    for step = 1, 6 do
      local did = change(math.random)
      if step % 3 == 0 then did = did .. ", " .. change(math.random) end
      local kept = laid()
      reaper.ScoreCore_Reset()
      local fresh = laid()
      if kept ~= fresh then
        local i = 1
        while kept:byte(i) == fresh:byte(i) do i = i + 1 end
        return false, "seed " .. seed .. " step " .. step .. " (" .. did .. "): kept " .. kept:sub(i - 60, i + 60) .. " / fresh " .. fresh:sub(i - 60, i + 60)
      end
      scores = scores + 1
      if kept ~= last then moved = moved + 1 end
      last = kept
    end
  end
  return moved > scores * 0.4, scores .. " scores, " .. moved .. " of them moved by the change"
end)()''')
check(f"the editor's frame: the readings kept give the score read afresh ({r[1]})", r[0], r[1])
if r[0]:
    print("     (" + r[1] + ")")

print("FAILS:", fails)
sys.exit(1 if fails else 0)
