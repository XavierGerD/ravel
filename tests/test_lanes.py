"""The notation lanes (MIDI_PROFILES.md phase 2 step 2): the store in Rust
(core/score_core/src/lanes.rs; its format's own tests are its `cargo test`), reached through the
host (core/score_host), here the fake REAPER's functions (tools/luaenv.py), and S.ccs reading a
take's CCs through the core's view (the store's lanes when it is current, else the MIDI's), an
edit's CC calls staged in the view and mirrored to the MIDI when it ends. Skipped when the core's
library isn't built. (The editor's own edits with the view: SCORE_CORE=1 SCORE_LANES=1 on any suite.)

usage: python tests/test_lanes.py"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
import luaenv  # noqa: E402
from luaenv import BUILD, CRATE, DLL, core_functions, runtime, to_py  # noqa: E402

luaenv.DEFAULT_PROFILE[0] = False        # (None is None here: the profiles are this test's to set)

MOCK = (ROOT / "tests" / "mock_reaper.lua").as_posix()
fails = 0


def check(name, ok, detail=""):
    global fails
    print(("PASS " if ok else "FAIL ") + name + ("" if ok else f"  ({detail})"))
    if not ok:
        fails += 1


if not DLL.exists():
    print(f"SKIP: no {DLL} (cargo {' '.join(BUILD)} in {CRATE.relative_to(ROOT).as_posix()})")
    sys.exit(0)

lua = runtime()
lua.execute(f'MOCK = dofile([[{MOCK}]]); MOCK_PORT = nil; MOCK_LANES = nil')
L = lua.eval
LN_LUA = r'''
  S = require("score_reads"); LN = S.LN
  MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 4,
    notes = { { 0, 960, 72 }, { 960, 1920, 74 }, { 1920, 3840, 76, false, 100, 1 } },
    ccs = { { 0, 15, 3, 0, 0 }, { 0, 11, 70, 1, 0 }, { 960, 11, 100, 0, 0 }, { 1920, 25, 1, 0, 1 }, { 1920, 1, 40, 0, 0 }, { 2400, 7, 90, 0, 0 } } } } } }, { 1 })
  TR = MOCK.tracks[1]; TAKE = TR.items[1].take
  TR.ext["P_EXT:ScoreEditor.midi_profile"] = "Sample"   -- (markings reach the MIDI as they always did)
  WANT = {}
  for _, c in ipairs(S.READ_CCS) do WANT[c] = true end
  DYN = 11
  if DYN then WANT[DYN] = true end
  LIST = S.lane_list(TR)
  function lanes_of(out)
    local o = {}
    for _, side in ipairs({ "v1", "v2" }) do
      local ls = side == "v1" and out or out.v2
      for cc, list in pairs(ls) do
        if cc ~= "v2" then
          for _, e in ipairs(list) do
            if not e.reset then o[#o + 1] = string.format("%s %d@%d=%d/%d%s", side, cc, e.t, e.v, e.shape, e.repeated and "r" or "") end
          end
        end
      end
    end
    table.sort(o)
    return table.concat(o, " ")
  end
  function ids_of(out)
    local o = {}
    local function add(list) for _, e in ipairs(list) do if e.id then o[e.id.lane and "lane" or "index"] = true end end end
    for cc, list in pairs(out) do if cc ~= "v2" then add(list) end end
    for _, list in pairs(out.v2) do add(list) end
    local r = {}
    for k in pairs(o) do r[#r + 1] = k end
    table.sort(r)
    return table.concat(r, ",")
  end
  function read() return S.ccs(0, TR, WANT) end
  function ext(key) return TAKE.ext["P_EXT:" .. key] end
'''
lua.execute(LN_LUA)

midi_read = L("lanes_of(read())")
check("no core: the MIDI read", L("ids_of(read())") == "index" and "v1 15@0=3/0" in midi_read and "v2 25@1920=1/0" in midi_read and "7@" not in midi_read, midi_read)

# the core, with the fake REAPER as its host
core = core_functions(lua)
for name in ("SyncLayers", "SetInput", "SetOrder", "EditorAct",
             "LanesSeed", "LanesWrite", "LanesProfiles", "LanesBegin", "LanesEnd", "LanesCount",
             "LanesInsert", "LanesDelete", "LanesSetShape", "LanesSort", "LanesLane", "LanesView", "EditorState", "Error"):
    lua.globals().reaper["ScoreCore_" + name] = core[name]

n = L("reaper.ScoreCore_LanesSeed(TAKE, LIST)")
stored = L("ext('ScoreEditor.lanes')") or ""
check("seeded from the MIDI through the host: the lanes only, unmuted CC messages, sorted",
      n == 4 and stored.startswith("v1 lanes=") and " 7:" not in stored and " 1:0:1920" not in stored and "15:0:0:3:0" in stored, (n, stored))
check("...with the MIDI's hash beside it", L("ext('ScoreEditor.lanes_hash')") == L("select(2, reaper.MIDI_GetHash(TAKE, false, ''))"))
check("switched off: the MIDI read", L("lanes_of(read())") == midi_read and L("LN.of(TAKE)") is None)

lua.execute('MOCK.ext["ScoreEditor/notation_lanes"] = "1"')
check("switched on, in step with the MIDI: the store read, the same lanes", L("lanes_of(read())") == midi_read, L("lanes_of(read())"))
check("...ids by the view's index", L("ids_of(read())") == "index", L("ids_of(read())"))

ok = L(r'''reaper.ScoreCore_LanesWrite(TAKE, '{"lanes":[' .. LIST:gsub("(%d+)", "%1") .. '],"events":[[15,0,0,0,0],[15,0,960,3,0],[11,0,0,70,1],[11,0,960,100,0],[25,1,1920,1,0]]}')''')
changed = L("lanes_of(read())")
check("a store written apart from the MIDI is what the score reads", ok == 1 and "v1 15@0=0/0" in changed and "v1 15@960=3/0" in changed, (ok, changed))

lua.execute("TR.items[1].ccs[3][3] = 90")         # the MIDI changed elsewhere (the piano roll): its hash too
check("a MIDI changed since: the store is stale, the MIDI read", L("lanes_of(read())") == midi_read.replace("@960=100/", "@960=90/"), L("lanes_of(read())"))

L("reaper.ScoreCore_LanesSeed(TAKE, LIST)")
lua.execute("WANT[1] = true")
check("a CC outside the notation lanes isn't the score's, wanted or not", "1@1920" not in L("lanes_of(read())"), L("lanes_of(read())"))
lua.execute("WANT[1] = nil")
L("reaper.ScoreCore_LanesSeed(TAKE, '11')")
check("a store holding other lanes (the dynamics source changed): the MIDI read", L("lanes_of(read())") == midi_read.replace("@960=100/", "@960=90/"))
lua.execute("TAKE.ext['P_EXT:ScoreEditor.lanes'] = nil")
check("a take not seeded: the MIDI read", L("lanes_of(read())") == midi_read.replace("@960=100/", "@960=90/"))

# an edit's CC calls on the view, then its end: mirrored to the MIDI, the store kept
lua.execute(r'''
  LIST = LN.of(TAKE)
  LN.begin()
  local before = #TR.items[1].ccs
  for _, e in ipairs(LN.lane(TAKE, LIST, 15, false)) do LN.delete(TAKE, LIST, e.index) end        -- the staccato off
  LN.insert(TAKE, LIST, false, false, 480, 0xB0, 1, 25, 1)                                       -- an accent on voice 2
  LN.sort(TAKE, LIST)
  local dyn = LN.lane(TAKE, LIST, 11, false)
  LN.set_shape(TAKE, LIST, dyn[1].index, 1, 0)
  MID = { staged = #TR.items[1].ccs == before, view = LN.count(TAKE, LIST) }
  MID.ended = reaper.ScoreCore_LanesEnd(1)
''')
mid = to_py(L("MID"))
ccs = to_py(L("TR.items[1].ccs"))
check("during the edit the MIDI is untouched; its view has the change", mid["staged"] and mid["view"] == 6, mid)
check("when it ends: mirrored to the MIDI (the staccato off, the accent in, the shape set)",
      mid["ended"] == 1 and not any(c[1] == 15 for c in ccs) and [480, 25, 1, 0, 1] in ccs and any(c[1] == 11 and c[0] == 0 and c[3] == 1 for c in ccs), ccs)
stored = L("ext('ScoreEditor.lanes')") or ""
check("...the store kept, current", " 25:1:480:1:0" in stored and " 15:" not in stored and L("LN.view(TAKE, LIST)") is not None
      and L("select(2, reaper.MIDI_GetHash(TAKE, false, ''))") == L("ext('ScoreEditor.lanes_hash')"), stored)
lua.execute(r'''
  LN.begin()
  LN.insert(TAKE, LIST, false, false, 0, 0xB0, 0, 15, 3)
  FAILED = { before = #TR.items[1].ccs, ended = reaper.ScoreCore_LanesEnd(0), after = #TR.items[1].ccs }
''')
f = to_py(L("FAILED"))
check("a failed edit: nothing written", f["ended"] == 0 and f["before"] == f["after"], f)
lua.execute("LN.insert(TAKE, LIST, false, false, 0, 0xB0, 0, 15, 3)")
check("outside an edit: written at once", any(c[1] == 15 for c in to_py(L("TR.items[1].ccs"))))

# a store longer than the host's first buffer (REAPER hands back a longer one), apart from the MIDI
# (which has none of it): what the score reads is the store's, read whole
lua.execute(r'''
  TR.items[1].ccs = {}
  local ev = {}
  for i = 0, 3999 do ev[#ev + 1] = string.format("[11,0,%d,%d,0]", i * 10, i % 128) end
  LONG_OK = reaper.ScoreCore_LanesWrite(TAKE, '{"lanes":[' .. LIST .. '],"events":[' .. table.concat(ev, ",") .. ']}')
''')
long = L("ext('ScoreEditor.lanes')") or ""
view = to_py(L("LN.view(TAKE, LIST)")) or []
check("a long store (4,000 events, %d bytes) read back whole" % len(long),
      L("LONG_OK") == 1 and len(long) > 4096 * 4 and len(view) == 4000 and view[3999][1:6] == [39990.0, 0, 11, 3999 % 128, 0] and view[3999][6] == 1,
      (len(long), len(view), view[-1:] if view else None))

# the track backup (item 4): a take apart from its MIDI (a staccato the MIDI hasn't got, as in the
# Off mode), split and glued with the editor closed (REAPER gives the new takes none of the data)
lua.execute(r'''
  local function item(pos, len, notes, ccs) return { pos = pos, len = len, notes = notes, ccs = ccs } end
  MOCK.setup({ { name = "Oboe", items = { item(0, 4, { { 0, 480, 60 }, { 1920, 2400, 62 }, { 3840, 4320, 64 }, { 5760, 6240, 65 } },
                                                 { { 0, 11, 80, 0, 0 } }) } } }, { 1 })
  TR = MOCK.tracks[1]; A = TR.items[1].take
  TR.ext["P_EXT:ScoreEditor.midi_profile"] = "Sample"
  DYN = 11; LIST = LN.of(A)
  WANT = {}
  for _, c in ipairs(S.READ_CCS) do WANT[c] = true end
  if DYN then WANT[DYN] = true end
  OK_A = reaper.ScoreCore_LanesWrite(A, '{"lanes":[' .. LIST .. '],"events":[[11,0,0,80,0],[15,0,3840,3,0],[15,0,4800,0,0]]}')
  -- (as an edit in the Off mode leaves it: what was rendered, the MIDI's, hasn't the staccato)
  A.ext["P_EXT:ScoreEditor.lanes_gen"] = "v1 lanes=" .. LIST .. " 11:0:0:80:0"
  function put(it) it.track = TR; it.take = { item = it }; return it end
  function read_track() return lanes_of(S.ccs(0, TR, WANT)) end
''')
backup = L("TR.ext['P_EXT:ScoreEditor.lanes_backup']") or ""
check("a store written: its copy on the track, in project ticks, with its notes",
      L("OK_A") == 1 and backup.startswith("v1 lanes=") and "\nT {take-" in backup and " 3840:64" in backup and " 15:0:3840:3:0" in backup, backup)
before = L("read_track()")
check("...the score reads the store (the staccato)", "v1 15@3840=3/0" in before, before)

lua.execute(r'''
  -- split at 3 quarters (1.5 s): A keeps its data; B, from 3 quarters on, has its MIDI from there
  TR.items[1].len = 1.5
  TR.items[1].notes = { { 0, 480, 60 }, { 1920, 2400, 62 } }
  TR.items[2] = put({ pos = 1.5, len = 2.5, notes = { { 960, 1440, 64 }, { 2880, 3360, 65 } }, ccs = {} })
  MOCK.state_count = (MOCK.state_count or 1) + 1
''')
split = L("read_track()")
check("split with the editor closed: the new take adopts its part from the backup (the staccato kept)",
      "v1 15@3840=3/0" in split and (L("TR.items[2].take.ext['P_EXT:ScoreEditor.lanes']") or "").find(" 15:0:960:3:0") > 0,
      (split, L("TR.items[2].take.ext['P_EXT:ScoreEditor.lanes']")))

lua.execute(r'''
  -- glued into one take: both gone, the new one has neither's data
  TR.items = { put({ pos = 0, len = 4, notes = { { 0, 480, 60 }, { 1920, 2400, 62 }, { 3840, 4320, 64 }, { 5760, 6240, 65 } },
                     ccs = { { 0, 11, 80, 0, 0 } } }) }
  MOCK.state_count = (MOCK.state_count or 1) + 1
''')
glued = L("read_track()")
check("glued with the editor closed: adopted from the gone takes' entries (the staccato kept)", "v1 15@3840=3/0" in glued, glued)
entries = (L("TR.ext['P_EXT:ScoreEditor.lanes_backup']") or "").count("\nT ")
check("...the gone takes' entries dropped, the glued take's kept", entries == 1, L("TR.ext['P_EXT:ScoreEditor.lanes_backup']"))

lua.execute(r'''
  -- an item put where another was, other notes: nothing adopted
  TR.items = { put({ pos = 0, len = 4, notes = { { 0, 480, 70 } }, ccs = {} }) }
  MOCK.state_count = (MOCK.state_count or 1) + 1
''')
check("an unrelated item where one was: its MIDI read, nothing adopted",
      "15@" not in L("read_track()") and L("TR.items[1].take.ext['P_EXT:ScoreEditor.lanes']") is None, L("read_track()"))

# an edit that keeps notation lanes: its undo point keeps the tracks too (the backup undone with it)
lua.execute(r'''
  ACT = require("score_acts")
  -- (what an act said: the banner's place, as the editor's state has it)
  function SAID() return tostring(reaper.ScoreCore_EditorState()):match("Pu[sl][hl][^\"]* MIDI: [^\"]*") end
  function STACCATO(tr) ACT({ tr }, "artic", { name = "staccato", states = { { 15, 3 } } }) end
  TR.items = { put({ pos = 0, len = 4, notes = { { 0, 480, 60, true }, { 960, 1440, 62, true } }, ccs = {} }) }
  ACT({ TR }, "slur")
  FLAGS = MOCK.undo_flags[#MOCK.undo_flags]
''')
check("an edit keeping notation lanes: its undo point keeps the tracks (1) too",
      (L("FLAGS") or 0) & 1 == 1 and (L("TR.ext['P_EXT:ScoreEditor.lanes_backup']") or "").count("\nT ") == 1, L("FLAGS"))

# step 3: what an edit writes to the MIDI, as the mode and the instrument's profile say (a slur:
# Sample's CC19)
import tempfile, os, json
user_dir = tempfile.mkdtemp(prefix="lanes_profiles_")
os.makedirs(os.path.join(user_dir, "ScoreEditor", "MIDI Profiles"))
with open(os.path.join(user_dir, "ScoreEditor", "MIDI Profiles", "Strings.json"), "w") as f:
    json.dump({"format": "ScoreEditor MIDI profile", "name": "Strings", "version": 1,
               "rules": {"slur": {"type": "cc", "cc": 68, "value": 127}}}, f)
lua.globals().MOCK.resource_path = user_dir
lua.execute(r'''
  require("score_profiles").changed()
  function slur_with(profile, mode)
    MOCK.ext["ScoreEditor/link"] = mode or ""
    local it = put({ pos = 0, len = 4, notes = { { 0, 480, 60, true }, { 960, 1440, 62, true } }, ccs = {} })
    TR.items = { it }
    TR.ext["P_EXT:ScoreEditor.midi_profile"] = profile
    TR.ext["P_EXT:ScoreEditor.lanes_backup"] = nil     -- (the same notes in the same place: it would adopt the last case's slur)
    ACT({ TR }, "slur")
    local out = {}
    for _, c in ipairs(it.ccs) do out[#out + 1] = c[2] .. "=" .. c[3] end
    table.sort(out)
    local store = it.take.ext["P_EXT:ScoreEditor.lanes"] or ""
    return table.concat(out, " "), store:find(" 19:0:0:1:0", 1, true) ~= nil
  end
''')
for profile, mode, want, label in [
        ("Sample", "", lambda m: m == "19=0 19=1", "Sample: its CC19, as always"),
        (None, "", lambda m: m == "", "None: nothing in the MIDI"),
        ("Strings", "", lambda m: m == "68=0 68=127", "a user profile: its rule's controller (CC68)"),
        ("Gone", "", lambda m: m == "", "a profile not found: nothing"),
        ("Sample", "off", lambda m: m == "", "Off: the MIDI untouched"),
        ("Sample", "pull", lambda m: m == "", "Pull: the MIDI untouched"),
        ("Sample", "push", lambda m: m == "19=0 19=1", "Push: written")]:
    midi_now, in_score = L("slur_with")(profile, mode)
    check(label + ", the slur in the score", want(midi_now) and in_score, (midi_now, in_score))
lua.execute('MOCK.ext["ScoreEditor/link"] = ""')

# step 4: a MIDI change taken into the score through the profile (Pull, Bidirectional), else
# left in the MIDI (Off, Push): a staccato drawn in the piano roll as the user profile writes it
with open(os.path.join(user_dir, "ScoreEditor", "MIDI Profiles", "Strings.json"), "w") as f:
    json.dump({"format": "ScoreEditor MIDI profile", "name": "Strings", "version": 1,
               "rules": {"slur": {"type": "cc", "cc": 68, "value": 127}, "staccato": {"type": "cc", "cc": 32, "value": 1}}}, f)
lua.execute(r'''
  require("score_profiles").changed()
  function drawn_with(mode)
    slur_with("Strings", "")                       -- (an edit first: the take has its store and snapshot)
    MOCK.ext["ScoreEditor/link"] = mode
    local it = TR.items[1]
    table.insert(it.ccs, { 960, 32, 1, 0, 0 })       -- (the piano roll: CC32 = 1 at the 2nd note)
    MOCK.state_count = (MOCK.state_count or 1) + 1
    local got = lanes_of(S.ccs(0, TR, WANT))
    MOCK.ext["ScoreEditor/link"] = ""
    return got
  end
''')
for mode, want, label in [("", True, "Bidirectional"), ("pull", True, "Pull"), ("push", False, "Push"), ("off", False, "Off")]:
    got = L("drawn_with")(mode)
    check(f"{label}: a staccato drawn in the piano roll (the profile's CC32) is {'taken into' if want else 'not'} the score",
          ("v1 15@960=3/0" in got) == want, got)

# a profile's sfz drawn in the piano roll: an sfz, its marking too
with open(os.path.join(user_dir, "ScoreEditor", "MIDI Profiles", "Sforz.json"), "w") as f:
    json.dump({"format": "ScoreEditor MIDI profile", "name": "Sforz", "version": 1,
               "rules": {"slur": {"type": "cc", "cc": 68, "value": 127}, "accent": {"type": "cc", "cc": 40, "value": 1}, "sfz": {"type": "cc", "cc": 40, "value": 2}}}, f)
lua.execute(r"""
  require("score_profiles").changed()
  function sfz_drawn(v)
    slur_with("Sforz", "")
    table.insert(TR.items[1].ccs, { 960, 40, v, 0, 0 })
    MOCK.state_count = (MOCK.state_count or 1) + 1
    local got = lanes_of(S.ccs(0, TR, WANT))
    return got, TR.items[1].take.ext["P_EXT:ScoreEditor.custom_marks"] or ""
  end
""")
got = L("sfz_drawn")(2)
check("a profile's sfz drawn: an accent with the sfz marking on its note", "v1 25@960=8/0" in got[0] and "960.000|" in got[1] and "|sfz|sfz" in got[1], got)
got = L("sfz_drawn")(1)
check("...its accent: an accent alone", "v1 25@960=8/0" in got[0] and got[1] == "", got)

# step 6: Differences, Push to MIDI and Pull from MIDI for markings. A slur added in Off: the MIDI
# hasn't it, so it differs (found by the core's reading of the track, kept there with it: its
# marking drawn red, test_editor_state.py); Push to MIDI on the selected
# notes writes it; then a value changed by hand in Push mode differs, and Pull from MIDI takes it
lua.execute(r"""
  -- what the core found differing in its last reading of a track (its answer's diffs)
  READS, DIFFS = 0, {}
  local source_input = reaper.ScoreCore_SourceInput
  reaper.ScoreCore_SourceInput = function(...)
    local text = source_input(...)
    READS, DIFFS = READS + 1, assert(load(text, "=core", "t", {}))().diffs
    return text
  end
  function diffs_now()
    S.collect(0)
    local out = {}
    for _, d in ipairs(DIFFS) do out[#out + 1] = d.cc .. "@" .. d.t end
    table.sort(out)
    return table.concat(out, " ")
  end
  function midi_now(it)
    local out = {}
    for _, c in ipairs(it.ccs) do out[#out + 1] = c[2] .. "=" .. c[3] end
    table.sort(out)
    return table.concat(out, " ")
  end
""")
L("slur_with")("Sample", "off")
off_diffs = L("diffs_now()")
check("Off: a slur added in the score, not in the MIDI, differs (its CC19 on and off)",
      off_diffs.startswith("19@") and off_diffs.count("19@") == 2 and L("midi_now(TR.items[1])") == "", off_diffs)
lua.execute(r"""
  MOCK.ext["ScoreEditor/link"] = "off"
  ACT({ TR }, "push", { say = true })
  PUSHED = SAID()
""")
check("Push to MIDI on the selected notes (in Off): the slur written, nothing differs",
      L("midi_now(TR.items[1])") == "19=0 19=1" and " marking(s) played as written again" in (L("PUSHED") or "") and L("diffs_now()") == "",
      (L("midi_now(TR.items[1])"), L("PUSHED"), L("diffs_now()")))
lua.execute(r"""
  MOCK.ext["ScoreEditor/link"] = "push"
  for _, c in ipairs(TR.items[1].ccs) do if c[2] == 19 and c[3] == 1 then c[3] = 5 end end   -- (changed by hand)
  MOCK.state_count = (MOCK.state_count or 1) + 1
""")
push_diffs = L("diffs_now()")
check("Push: the slur's CC changed by hand in the MIDI differs; the score keeps its own",
      push_diffs.startswith("19@") and push_diffs.count("19@") == 1 and "19:0:0:1:0" in (L("TR.items[1].take.ext['P_EXT:ScoreEditor.lanes']") or ""),
      push_diffs)
lua.execute(r"""
  ACT({ TR }, "pull", { say = true })
  PULLED = SAID()
""")
check("Pull from MIDI on the selected notes: the score takes the hand's value, nothing differs",
      "19:0:0:5:0" in (L("TR.items[1].take.ext['P_EXT:ScoreEditor.lanes']") or "") and "2 selected note(s)" in (L("PULLED") or "") and ", 1 marking(s) the MIDI's." in L("PULLED") and L("diffs_now()") == "",
      (L("TR.items[1].take.ext['P_EXT:ScoreEditor.lanes']"), L("PULLED"), L("diffs_now()")))
# (what differs goes by the profile, which a track's reading key doesn't name the rules of)
lua.execute(r"""
  S.collect(0)
  local n = READS
  S.collect(0)
  KEPT = READS - n
  require("score_profiles").changed()
  S.collect(0)
  AGAIN = READS - n
  MOCK.ext["ScoreEditor/link"] = ""
""")
check("nothing changed: a track isn't read again; a MIDI profile changed: it is", (L("KEPT"), L("AGAIN")) == (0, 1), (L("KEPT"), L("AGAIN")))

# step 5: notes under the Link mode, with the notes' port on (core/score_core/src/notes.rs, sync.rs)
lua.execute(r'''
  MOCK_PORT = { notes = "1" }
  CASE = 0
  function notes_case(profile, mode, fn)
    MOCK.ext["ScoreEditor/link"] = mode or ""
    -- (each case somewhere else: the same notes where the last case's were would adopt its layer)
    CASE = CASE + 1
    local it = put({ pos = CASE * 8, len = 4, notes = { { 0, 960, 60, true, 100 }, { 960, 1920, 62, true, 100 } }, ccs = {} })
    TR.items = { it }
    TR.ext["P_EXT:ScoreEditor.midi_profile"] = profile
    TR.ext["P_EXT:ScoreEditor.lanes_backup"] = nil
    S.sync_layers({ TR })                              -- (its written layer: from its MIDI)
    fn(it.take, it)
    local out = {}
    for _, n in ipairs(it.notes) do out[#out + 1] = string.format("%d-%d", n[1], n[2]) end
    local ccs = {}
    for _, c in ipairs(it.ccs) do ccs[#ccs + 1] = c[2] .. "=" .. c[3] end
    table.sort(ccs)
    MOCK.ext["ScoreEditor/link"] = ""
    return table.concat(out, " "), tostring(it.take.ext["P_EXT:ScoreEditor.layer"]), table.concat(ccs, " ")
  end
  function shorter(take)                               -- (a rest put in its second half)
    require("score_input").rest(TR, math.floor(reaper.MIDI_GetProjQNFromPPQPos(take, 480) * 960 + 0.5), 480)
  end
  function staccato() STACCATO(TR) end
''')
midi, layer, _ = L("notes_case")("Sample", "off", L("shorter"))
check("Off: a note cut by a rest in the score: the written layer has it, the MIDI's notes keep their lengths",
      midi == "0-960 960-1920" and "0:60:480" in layer, (midi, layer))
midi, layer, _ = L("notes_case")("Sample", "", L("shorter"))
check("Bidirectional: written to the MIDI too", midi.startswith("0-480") and "0:60:480" in layer, (midi, layer))
midi, layer, ccs = L("notes_case")("Sample", "", L("staccato"))
check("Sample: a staccato note played shorter", midi.startswith("0-480") and "15=3" in ccs, (midi, ccs))
midi, layer, ccs = L("notes_case")("Strings", "", L("staccato"))
check("a user profile: the staccato's rule (CC32), its notes as written (the library plays them short)",
      midi == "0-960 960-1920" and "32=1" in ccs and "15=" not in ccs, (midi, ccs))
midi, layer, ccs = L("notes_case")(None, "", L("staccato"))
check("None: nothing written, the notes as written", midi == "0-960 960-1920" and ccs == "", (midi, ccs))

lua.execute(r'''
  function longer_in_midi(by)
    return function(take, it)
      it.notes[1][2] = it.notes[1][2] + by              -- (the piano roll: the first note longer)
      MOCK.state_count = (MOCK.state_count or 1) + 1
      S.sync_layers({ TR })
    end
  end
''')
for mode, by, want, label in [("", 480, True, "Bidirectional: a MIDI note made longer by an 8th"), ("pull", 480, True, "Pull: the same"),
                              ("push", 480, False, "Push: not"), ("off", 480, False, "Off: not"),
                              ("", 50, False, "Bidirectional, rounding to the same 32nd (50 ticks): performance, not")]:
    midi, layer, _ = L("notes_case")("Sample", mode, L("longer_in_midi")(by))
    check(f"{label} reaches the written layer, rounded to the nearest 32nd" if want else f"{label}: the written layer as it was",
          ("0:60:" + str(round((960 + by) / 120) * 120)) in layer if want else "0:60:960" in layer, (midi, layer))
# (made 340 long: a dotted 8th, 360, in the score; the MIDI's 340 its performance)
midi, layer, _ = L("notes_case")("Sample", "", L("longer_in_midi")(-620))
check("Bidirectional: a quarter made 340 long in the MIDI is a dotted 8th in the score, not 340", "0:60:360:" in layer and midi.startswith("0-340"), (midi, layer))
lua.execute(r'''
  function longer_open(take, it)
    MOCK.editor_take = take                            -- (the take open in the MIDI editor)
    it.notes[1][2] = it.notes[1][2] + 480
    MOCK.state_count = (MOCK.state_count or 1) + 1
    S.sync_layers({ TR })
    MOCK.editor_take = nil
  end
''')
_, layer, _ = L("notes_case")("Sample", "", L("longer_open"))
check("Bidirectional: a note made longer with the MIDI editor still open reaches the score live", "0:60:1440" in layer, layer)
_, layer, _ = L("notes_case")("Sample", "push", L("longer_open"))
check("Push: the open take left until the MIDI editor closes", "0:60:960" in layer, layer)
lua.execute("MOCK_PORT = nil")

# the warning: an instrument on None whose markings aren't played (its reading says so; the ribbon
# names it while the Link mode sends them: core.rs's unplayed_warning, test_editor_state.py)
lua.execute(r'''
  local function none() return load(reaper.ScoreCore_SourceInput(TR, ""))().no_profile end
  slur_with(nil, "")
  WARN_NONE = none()
  slur_with("Sample", "")
  WARN_NP = none()
  TR.items = { put({ pos = 0, len = 4, notes = { { 0, 480, 60, false } }, ccs = {} }) }
  TR.ext["P_EXT:ScoreEditor.midi_profile"] = nil
  TR.ext["P_EXT:ScoreEditor.lanes_backup"] = nil
  WARN_BARE = none()
''')
check("a reading says an instrument on None has markings; not one on Sample, nor one without markings",
      (L("WARN_NONE"), L("WARN_NP"), L("WARN_BARE")) == (True, False, False), (L("WARN_NONE"), L("WARN_NP"), L("WARN_BARE")))

check("a bad store: not written, the error said", L("reaper.ScoreCore_LanesWrite(TAKE, 'x')") == 0 and "lanes" in (L("reaper.ScoreCore_Error()") or ""))
check("no take: nothing", L("reaper.ScoreCore_LanesView(nil, LIST)") == "return nil" and L("reaper.ScoreCore_LanesSeed(nil, LIST)") == -1)

# step 6, through the score's reading (S.collect, as the editor reads): legato drawn in the piano
# roll in Push stays out of the score; Pull from MIDI on its notes changes only the take's notation
# lanes (not its MIDI), and the score is read again for them: the slur there
lua.execute(r"""
  MOCK.setup({ { name = "Violin", items = { { pos = 0, len = 4, notes = { { 0, 480, 60, true }, { 960, 1440, 62, true } }, ccs = {} } } } }, {})
  local tr = MOCK.tracks[1]
  local take = tr.items[1].take
  tr.ext["P_EXT:ScoreEditor.midi_profile"] = "Sample"
  tr.ext["P_EXT:ScoreEditor.midi_profile_seen"] = "1"
  MOCK.ext["ScoreEditor/link"] = "push"
  reaper.ScoreCore_LanesWrite(take, '{"lanes":[' .. LN.of(take) .. '],"events":[]}')
  S.collect(0)
  ACT({ tr }, "pull")                          -- (its written layer there already, as in a project)
  S.collect(0)
  table.insert(tr.items[1].ccs, { 0, 19, 1, 0, 0 })        -- (legato on, drawn by hand)
  table.insert(tr.items[1].ccs, { 1439, 19, 0, 0, 0 })
  MOCK.state_count = (MOCK.state_count or 1) + 1
  local function slur_on()
    local inputs = S.collect(0)
    for _, e in ipairs(inputs[1].cc[19] or {}) do if e.v ~= 0 and not e.reset then return true end end
    return false
  end
  BEFORE = slur_on()
  ACT({ tr }, "pull")
  AFTER = slur_on()
  MOCK.ext["ScoreEditor/link"] = ""
""")
check("Push: legato drawn in the piano roll isn't the score's; Pull from MIDI on its notes: the slur read into the score",
      not L("BEFORE") and L("AFTER"), (L("BEFORE"), L("AFTER")))

# phase 3: keyswitches. A user profile whose staccato is a keyswitch (C1, 24) and whose ord. is
# another (B0, 23): a staccato on the first note writes C1 before it and B0 where it ends, notes
# the score leaves out; one drawn by hand on C1 is left out too; Off writes none
with open(os.path.join(user_dir, "ScoreEditor", "MIDI Profiles", "Keys.json"), "w") as f:
    json.dump({"format": "ScoreEditor MIDI profile", "name": "Keys", "version": 1,
               "rules": {"staccato": {"type": "keyswitch", "note": 24}, "ord": {"type": "keyswitch", "note": 23}}}, f)
lua.execute(r"""
  require("score_profiles").changed()
  function ks_case(mode)
    MOCK.setup({ { name = "Violin", items = { { pos = 0, len = 4, notes = { { 0, 480, 60, true }, { 960, 1440, 62, false } }, ccs = {} } } } }, {})
    local tr = MOCK.tracks[1]
    local it = tr.items[1]
    tr.ext["P_EXT:ScoreEditor.midi_profile"] = "Keys"
    tr.ext["P_EXT:ScoreEditor.midi_profile_seen"] = "1"
    MOCK.ext["ScoreEditor/link"] = mode
    S.collect(0)
    STACCATO(tr)
    local pitches = {}
    for _, n in ipairs(it.notes) do pitches[#pitches + 1] = n[3] .. "@" .. n[1] end
    table.sort(pitches)
    local inputs = S.collect(0)
    local shown = {}
    for _, n in ipairs(inputs[1].notes) do shown[#shown + 1] = tostring(n.p or n.pitch) end
    table.sort(shown)
    MOCK.ext["ScoreEditor/link"] = ""
    return table.concat(pitches, " "), table.concat(shown, " "), it.take.ext["P_EXT:ScoreEditor.ksnotes"] or ""
  end
""")
midi_bi, shown_bi, flagged = L("ks_case")("")
check("Bidirectional: a staccato's keyswitch (C1) before its note, ord. (B0) where it ends, flagged the editor's",
      "24@" in midi_bi and "23@" in midi_bi and flagged.count(":") == 2 and ":24" in flagged and ":23" in flagged, (midi_bi, flagged))
check("...the keyswitches aren't the score's notes", shown_bi == "60 62", shown_bi)
midi_off, shown_off, flagged_off = L("ks_case")("off")
check("Off: no keyswitch written", "24@" not in midi_off and flagged_off == "", (midi_off, flagged_off))
lua.execute(r"""
  local it = MOCK.tracks[1].items[1]
  table.insert(it.notes, { 1920, 1940, 24 })                 -- (C1 drawn by hand in the piano roll)
  MOCK.state_count = (MOCK.state_count or 1) + 1
  local shown = {}
  for _, n in ipairs(S.collect(0)[1].notes) do shown[#shown + 1] = tostring(n.p or n.pitch) end
  table.sort(shown)
  HAND = table.concat(shown, " ")
""")
check("...a note on the keyswitch's pitch drawn by hand: left out of the score too", L("HAND") == "60 62", L("HAND"))

# phase 3, step 2: keyswitches read back. The staccato's C1 deleted in the piano roll: in Push it
# differs (the score keeps it); in Bidirectional the staccato goes. One drawn by hand in
# Bidirectional: a staccato there
lua.execute(r"""
  function ks_after(mode, change)
    ks_case("")
    local it = MOCK.tracks[1].items[1]
    MOCK.ext["ScoreEditor/link"] = mode
    change(it)
    MOCK.state_count = (MOCK.state_count or 1) + 1
    S.collect(0)
    local store = it.take.ext["P_EXT:ScoreEditor.lanes"] or ""
    local diffs = {}
    for _, d in ipairs(DIFFS) do diffs[#diffs + 1] = d.cc .. "@" .. d.t end
    MOCK.ext["ScoreEditor/link"] = ""
    return store, table.concat(diffs, " ")
  end
  function del_c1(it) for i = #it.notes, 1, -1 do if it.notes[i][3] == 24 then table.remove(it.notes, i) end end end
  function draw_c1(it) table.insert(it.notes, { 959, 979, 24 }) end
""")
store_push, diffs_push = L("ks_after")("push", L("del_c1"))
check("Push: the staccato's keyswitch deleted in the MIDI: the score keeps it, and it differs",
      ":3:0" in store_push and "15@" in diffs_push, (store_push, diffs_push))
store_bi, _ = L("ks_after")("", L("del_c1"))
check("Bidirectional: the staccato's keyswitch deleted in the MIDI takes the staccato out", " 15:0:0:3:0" not in store_bi, store_bi)
store_draw, _ = L("ks_after")("", L("draw_c1"))
check("Bidirectional: C1 drawn before the second note: a staccato there", " 15:0:959:3:0" in store_draw, store_draw)

# found in REAPER (2026-11-08): a rule set in MIDI Setup after the core had read the profile (the
# score redrawn behind the modal) wasn't seen: the core kept the profile as it was read. A profile
# saved now has the core read the profiles again
lua.execute(r"""
  local P = require("score_profiles")
  local prof = assert(P.create("Fresh"))
  MOCK.setup({ { name = "Clarinet", items = { { pos = 0, len = 4, notes = { { 0, 960, 60, false }, { 960, 1920, 62, true } }, ccs = {} } } } }, {})
  local tr = MOCK.tracks[1]
  local it = tr.items[1]
  tr.ext["P_EXT:ScoreEditor.midi_profile"] = "Fresh"
  tr.ext["P_EXT:ScoreEditor.midi_profile_seen"] = "1"
  S.collect(0)                                              -- (the core reads "Fresh": every rule None)
  assert(P.set_rule(prof, "staccato", { type = "keyswitch", note = 24, velocity = 100, channel = 1 }))
  assert(P.set_rule(prof, "ord", { type = "keyswitch", note = 23, velocity = 100, channel = 1 }))
  STACCATO(tr)
  local out = {}
  for _, n in ipairs(it.notes) do out[#out + 1] = n[3] .. "@" .. n[1] end
  table.sort(out)
  FRESH = table.concat(out, " ")
""")
check("a rule set after the core read the profile: seen (the keyswitch written)", "24@" in L("FRESH"), L("FRESH"))

# found in REAPER (2026-11-08): keyswitches follow the notes. Eight quarters (two bars), the last
# two of each bar staccato: ord. before the 1st, staccato before the 3rd and 7th, ord. before the
# 5th, nothing before the repeats. Clearing the 1st bar's: its staccato's keyswitch gone, no extra
# ord. A note entered after the end (an ordinary one): ord. before it
lua.execute(r"""
  function ks_list(it)
    local o = {}
    for _, n in ipairs(it.notes) do if n[3] == 23 or n[3] == 24 then o[#o + 1] = { n[1], n[3] } end end
    table.sort(o, function(a, b) return a[1] < b[1] end)
    local t = {}
    for i, x in ipairs(o) do t[i] = (x[2] == 23 and "ord" or "stacc") .. "@" .. x[1] end
    return table.concat(t, " ")
  end
  local notes = {}
  for k = 0, 7 do notes[#notes + 1] = { k * 960, k * 960 + 960, 60 + k, k == 2 or k == 3 or k == 6 or k == 7 } end
  MOCK.setup({ { name = "Clarinet", items = { { pos = 0, len = 8, notes = notes, ccs = {} } } } }, {})
  local tr = MOCK.tracks[1]
  local it = tr.items[1]
  tr.ext["P_EXT:ScoreEditor.midi_profile"] = "Keys"
  tr.ext["P_EXT:ScoreEditor.midi_profile_seen"] = "1"
  S.collect(0)
  STACCATO(tr)
  KS_STACC = ks_list(it)
  -- the 1st bar's staccatos cleared (they alone selected)
  for _, n in ipairs(it.notes) do if n[3] ~= 23 and n[3] ~= 24 then n[4] = n[1] == 1920 or n[1] == 2880 end end
  MOCK.state_count = (MOCK.state_count or 1) + 1
  S.collect(0)
  ACT({ tr }, "artic", { name = "clear articulations", states = { { 15, 0 }, { 24, 0 }, { 25, 0 } } })
  KS_CLEAR = ks_list(it)
  S.collect(0)
  require("score_input").note(tr, 8 * 960, 960, 71)
  KS_INPUT = ks_list(it)
""")
check("keyswitches by the notes: ord., staccato before the 3rd and 7th (none before the repeats), ord. before the 5th",
      L("KS_STACC") == "ord@0 stacc@1919 ord@3839 stacc@5759", L("KS_STACC"))
check("...the 1st bar's staccatos cleared: their keyswitch gone, no extra ord.", L("KS_CLEAR") == "ord@0 stacc@5759", L("KS_CLEAR"))
check("...an ordinary note entered after the staccatos: ord. before it", L("KS_INPUT") == "ord@0 stacc@5759 ord@7679", L("KS_INPUT"))

# phase 3, step 4: program change rules, as keyswitches (staccato program 2, ord. program 1)
with open(os.path.join(user_dir, "ScoreEditor", "MIDI Profiles", "Programs.json"), "w") as f:
    json.dump({"format": "ScoreEditor MIDI profile", "name": "Programs", "version": 1,
               "rules": {"staccato": {"type": "program", "program": 2}, "ord": {"type": "program", "program": 1}}}, f)
lua.execute(r"""
  require("score_profiles").changed()
  local notes = {}
  for k = 0, 3 do notes[#notes + 1] = { k * 960, k * 960 + 960, 60 + k, k == 1 or k == 2 } end
  MOCK.setup({ { name = "Oboe", items = { { pos = 0, len = 4, notes = notes, ccs = {} } } } }, {})
  local tr = MOCK.tracks[1]
  local it = tr.items[1]
  tr.ext["P_EXT:ScoreEditor.midi_profile"] = "Programs"
  tr.ext["P_EXT:ScoreEditor.midi_profile_seen"] = "1"
  S.collect(0)
  STACCATO(tr)
  local o = {}
  for _, c in ipairs(it.ccs) do if c[6] == 0xC0 then o[#o + 1] = { c[1], c[2] } end end
  table.sort(o, function(a, b) return a[1] < b[1] end)
  local t = {}
  for i, x in ipairs(o) do t[i] = "P" .. (x[2] + 1) .. "@" .. x[1] end
  PROGS = table.concat(t, " ")
  local shown = {}
  for _, n in ipairs(S.collect(0)[1].notes) do shown[#shown + 1] = tostring(n.p or n.pitch) end
  PROG_NOTES = #shown
""")
check("program change rules: program 1 before the 1st note, 2 before the staccatos, 1 after", L("PROGS") == "P1@0 P2@959 P1@2879", L("PROGS"))
check("...the score's notes all there (a program change isn't a note)", L("PROG_NOTES") == 4, L("PROG_NOTES"))

# phase 3, step 7: a profile changed renders its instrument's takes at once (the act profile_changed): the oboe
# above (program changes) put on "Keys" (keyswitches): its program changes gone, keyswitches in, no
# edit of its own; then on None: none of either; one undo step each
lua.execute(r"""
  local tr = MOCK.tracks[1]
  local it = tr.items[1]
  local function now()
    local o = {}
    for _, c in ipairs(it.ccs) do if c[6] == 0xC0 then o[#o + 1] = "P" .. (c[2] + 1) .. "@" .. c[1] end end
    for _, n in ipairs(it.notes) do if n[3] == 23 or n[3] == 24 then o[#o + 1] = (n[3] == 23 and "ord" or "stacc") .. "@" .. n[1] end end
    table.sort(o)
    return table.concat(o, " ")
  end
  local undos = #(MOCK.undo or {})
  tr.ext["P_EXT:ScoreEditor.midi_profile"] = "Keys"
  ACT({ tr }, "profile_changed", { tracks = { 0 } })
  RE_KEYS = now()
  tr.ext["P_EXT:ScoreEditor.midi_profile"] = nil
  ACT({ tr }, "profile_changed", { tracks = { 0 } })
  RE_NONE = now()
  RE_UNDOS = #(MOCK.undo or {}) - undos
""")
check("a profile changed (programs to keyswitches): rendered at once, no edit of its own",
      L("RE_KEYS") == "ord@0 ord@2879 stacc@959", L("RE_KEYS"))   # (sorted as text)
check("...then None: neither program changes nor keyswitches", L("RE_NONE") == "", L("RE_NONE"))
check("...each one undo step", L("RE_UNDOS") == 2, L("RE_UNDOS"))

# found in REAPER (2026-11-08): the Link mode lost on a restart (as project data it had to be
# saved with the project). It's a setting of the user's now, kept across sessions, and setting it
# doesn't mark the project changed
lua.execute(r"""
  MOCK.dirty, MOCK.persisted = 0, {}
  local ED = require("score.editor")
  local function link(k) ED.act({ act = "link_menu", picked = k, shown = false }) end    -- (its menu's items: Off, Push, Pull, Bidirectional)
  link(2)
  LINK_KEPT, LINK_PERSISTED, LINK_DIRTY = reaper.GetExtState("ScoreEditor", "link"), MOCK.persisted["ScoreEditor/link"], MOCK.dirty
  link(4)
""")
check("the Link mode: a setting kept across sessions, the project not marked changed",
      L("LINK_KEPT") == "push" and L("LINK_PERSISTED") == "push" and L("LINK_DIRTY") == 0, (L("LINK_KEPT"), L("LINK_PERSISTED"), L("LINK_DIRTY")))

# the Shorten rule (asked for after a check in REAPER, 2026-11-08): a user profile's staccato
# played 60% of its written length; one with a keyswitch for it: as written; Sample: half
with open(os.path.join(user_dir, "ScoreEditor", "MIDI Profiles", "Short.json"), "w") as f:
    json.dump({"format": "ScoreEditor MIDI profile", "name": "Short", "version": 1,
               "rules": {"staccato": {"type": "shorten", "length": 60}}}, f)
lua.execute(r"""
  require("score_profiles").changed()
  function stacc_len(profile)
    MOCK.setup({ { name = "Horn", items = { { pos = 0, len = 4, notes = { { 0, 960, 60, true }, { 960, 1920, 62, false } }, ccs = {} } } } }, {})
    local tr = MOCK.tracks[1]
    local it = tr.items[1]
    tr.ext["P_EXT:ScoreEditor.midi_profile"] = profile
    tr.ext["P_EXT:ScoreEditor.midi_profile_seen"] = "1"
    S.collect(0)
    STACCATO(tr)
    for _, n in ipairs(it.notes) do if n[3] == 60 then return n[2] - n[1] end end
  end
""")
lens = [L("stacc_len")(p) for p in ("Short", "Keys", "Sample")]
check("Shorten: a staccato quarter played 60% (576) on its profile; as written (960) with a keyswitch; half (480) on Sample",
      lens == [576, 960, 480], lens)

# found in REAPER (2026-11-08): the staccato's rule switched from a keyswitch to Shorten in MIDI
# Setup: the keyswitches went, the notes kept their length. A profile changed applies the
# staccato lengths too (the act profile_changed); back to a keyswitch: as written again
lua.execute(r"""
  local P = require("score_profiles")
  local prof = assert(P.create("Switch"))
  assert(P.set_rule(prof, "staccato", { type = "keyswitch", note = 24, velocity = 100, channel = 1 }))
  MOCK.setup({ { name = "Horn", items = { { pos = 0, len = 4, notes = { { 0, 960, 60, true }, { 960, 1920, 62, false } }, ccs = {} } } } }, {})
  local tr = MOCK.tracks[1]
  local it = tr.items[1]
  tr.ext["P_EXT:ScoreEditor.midi_profile"] = "Switch"
  tr.ext["P_EXT:ScoreEditor.midi_profile_seen"] = "1"
  S.collect(0)
  STACCATO(tr)
  local function len() for _, n in ipairs(it.notes) do if n[3] == 60 then return n[2] - n[1] end end end
  SW_KS = len()
  assert(P.set_rule(prof, "staccato", { type = "shorten", length = 60 }))   -- (MIDI Setup: the rule set, then the act)
  ACT({ tr }, "profile_changed", { tracks = { 0 } })
  SW_SHORT = len()
  assert(P.set_rule(prof, "staccato", { type = "keyswitch", note = 24, velocity = 100, channel = 1 }))
  ACT({ tr }, "profile_changed", { tracks = { 0 } })
  SW_BACK = len()
""")
check("the staccato's rule switched to Shorten: its notes shortened at once (960, then 576); back to a keyswitch: 960",
      (L("SW_KS"), L("SW_SHORT"), L("SW_BACK")) == (960, 576, 960), (L("SW_KS"), L("SW_SHORT"), L("SW_BACK")))

# a profile's tremolo rule Repeated notes: played over and over in the MIDI (left out of the score, as a trill's
# notes are), two chords in turn for a fingered one; the rule another: as written again
lua.execute(r"""
  local P = require("score_profiles")
  local prof = assert(P.create("Trem"))
  assert(P.set_rule(prof, "tremolo_1", { type = "repeat", rate = "8ths" }))
  assert(P.set_rule(prof, "tremolo_2", { type = "repeat", rate = "16ths" }))
  assert(P.set_rule(prof, "tremolo_unmeasured", { type = "repeat", rate = "unmeasured" }))
  local function notes(it) local o = {} for _, n in ipairs(it.notes) do o[#o + 1] = string.format("%d-%d:%d", n[1], n[2], n[3]) end table.sort(o, function(a, b) return tonumber(a:match("^%d+")) < tonumber(b:match("^%d+")) end) return table.concat(o, " ") end
  local function track(list)
    MOCK.setup({ { name = "Violin", items = { { pos = 0, len = 4, notes = list, ccs = {} } } } }, {})
    local tr = MOCK.tracks[1]
    tr.ext["P_EXT:ScoreEditor.midi_profile"] = "Trem"
    tr.ext["P_EXT:ScoreEditor.midi_profile_seen"] = "1"
    S.collect(0)
    return tr, tr.items[1]
  end
  local tr, it = track({ { 0, 960, 60, true }, { 960, 1920, 62, false } })
  local function trem(v) ACT({ tr }, "artic", { name = "tremolo", states = { { 102, v } } }) end
  TREM = {}
  trem(1); TREM[1] = notes(it)
  TREM[2] = it.take.ext["P_EXT:ScoreEditor.ornnotes"] or it.take.ext["ScoreEditor.ornnotes"]
  trem(3); TREM[3] = #it.notes
  assert(P.set_rule(prof, "tremolo_unmeasured", { type = "none" }))
  ACT({ tr }, "profile_changed", { tracks = { 0 } })
  TREM[4] = notes(it)
  trem(2); trem(0); TREM[5] = notes(it)
  tr, it = track({ { 0, 480, 60, true }, { 480, 960, 64, false }, { 960, 1920, 62, false } })
  ACT({ tr }, "state", { name = "tremolo", cc = 102, value = 5 })     -- (the act for one needs the score laid out)
  TREM[6] = notes(it)
""")
tr = to_py(L("TREM"))
check("a tremolo of one stroke: 8ths, the second the editor's own; the next note as it was", tr[0] == "0-479:60 480-960:60 960-1920:62" and "480:60" in (tr[1] or ""), tr)
check("unmeasured at 120: 32nds, 16 a second", tr[2] == 9, tr[2])
check("the rule taken away: the note as written; another tremolo taken off: too", tr[3] == tr[4] == "0-960:60 960-1920:62", (tr[3], tr[4]))
check("fingered: the two notes in turn, 16ths, no other note touched", tr[5] == "0-480:60 480-719:64 720-960:60 960-1920:62", tr[5])

print(f"\n{'all passed' if not fails else str(fails) + ' failed'}")
sys.exit(1 if fails else 0)
