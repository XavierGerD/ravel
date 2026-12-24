"""The core's own writes and what the editor keeps of REAPER's data (score_core/src/reads.rs,
docs/HOSTS.md phase 7 step 2; was score/source.lua's S.watch_writes): the core writes a take's or
track's data through REAPER's C API (tools/luaenv.py's host calls the fake REAPER's own functions,
as REAPER does), and its writing calls mark what they wrote themselves. After each, a take's data as the editor has it
(S.take_data, its content key) is what a fresh read gives, inside an undo block and outside one:
a written layer, notation lanes changed outside an edit and in one, the layers sync. Skipped when
the core's library isn't built.

usage: python tests/test_core_writes.py"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
import luaenv  # noqa: E402
from luaenv import BUILD, CORE_API, CRATE, DLL, core_functions, runtime  # noqa: E402

luaenv.DEFAULT_PROFILE[0] = True                # (an instrument without a profile: Sample's)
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


def session():
    lua = runtime()
    lua.execute(f'MOCK = dofile([[{MOCK}]]); MOCK_PORT = nil; MOCK_LANES = true')
    core = core_functions(lua)
    for name, _, _ in CORE_API:
        if name.startswith(("Layer", "Lanes", "Notes", "Sync")) or name == "Error":
            lua.globals().reaper["ScoreCore_" + name] = core[name]
    lua.execute('''
      S = require("score_reads"); LN = S.LN
      MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 4, notes = { { 0, 960, 72 }, { 960, 1920, 74 } } },
                                              { pos = 4, len = 4, notes = { { 0, 960, 76 } } } } } }, { 1 })
      TR = MOCK.tracks[1]; TAKE = TR.items[1].take; OTHER = TR.items[2].take
      TR.ext["P_EXT:ScoreEditor.midi_profile"] = "Sample"
      LIST = LN.of(TAKE)
      -- the take's data as the editor keeps it, and as a fresh read gives it (a change from outside:
      -- a new generation)
      function kept_and_fresh(take)
        local kept = S.take_data(take)
        MOCK.state_count = MOCK.state_count + 1
        return kept, S.take_data(take)
      end
      function settle() S.collect(0); S.take_data(TAKE); S.take_data(OTHER) end
    ''')
    return lua


CASES = {
    "a layer written by the core, in an undo block": '''
      reaper.Undo_BeginBlock2(0)
      S.write_layer(TAKE, { { s = 0, p = 72, len = 480 } })
      reaper.Undo_EndBlock2(0, "edit", -1)''',
    "...outside one": '''
      S.write_layer(TAKE, { { s = 0, p = 72, len = 240 } })''',
    "notation lanes changed outside an edit (written at once)": '''
      LN.insert(TAKE, LIST, false, false, 480, 0xB0, 0, S.READ_CCS[1], 3)''',
    "notation lanes changed in an edit (written when it ends)": '''
      reaper.Undo_BeginBlock2(0)
      LN.begin()
      LN.insert(TAKE, LIST, false, false, 960, 0xB0, 0, S.READ_CCS[1], 4)
      LN.finish(true)
      reaper.Undo_EndBlock2(0, "edit", -1)''',
    "the written layers synced by the core (a take seen for the first time), in an undo block": '''
      OTHER.ext = {}
      MOCK.state_count = MOCK.state_count + 1
      settle()
      reaper.Undo_BeginBlock2(0)
      reaper.ScoreCore_SyncLayers(TR, nil, 0)
      reaper.Undo_EndBlock2(0, "sync", -1)''',
}

watched = session()
for name, code in CASES.items():
    watched.execute("settle()")
    watched.execute(code)
    got = [watched.eval(f"(function() return kept_and_fresh({t}) end)()") for t in ("TAKE", "OTHER")]
    check(name + ": what the editor keeps is what's written", all(k == f for k, f in got), got)

# (what does it is the writes marked: a write made behind REAPER's back, its state count not moved,
# goes stale; the test sees it)
watched.execute("settle()")
watched.execute('TAKE.ext["P_EXT:ScoreEditor.voice"] = "behind"')
kept, fresh = watched.eval("(function() return kept_and_fresh(TAKE) end)()")
check("...a write not marked (behind REAPER's back): the editor's data goes stale (the test sees it)", kept != fresh, (kept, fresh))

print("FAILS:", fails)
sys.exit(1 if fails else 0)
