"""Notes put in by note input, the core's (core/score_core/src/input_acts.rs, edits.rs: docs/
HOSTS.md, phase 7 step 3): a typed note over what was there (one undo step: the rest under it, the
note, its lanes), one of voice 2 added to it, a grace note, a rest, and a note far from any item (a
new item over its bar, unlooped). Skipped when the core's library isn't built.

usage: python tests/test_inserts_core.py"""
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
lua.execute(r'''INPUT = require("score_input")
  -- a piano's quarters on C4 and D4 (its item 2 s, a bar), then f(track): its notes, the undo steps made
  function DONE(f)
    MOCK.setup({ { name = "Violin", items = { { pos = 0, len = 2, notes = { { 0, 960, 60, false, 90, 0 }, { 960, 1920, 62, false, 90, 0 } }, ccs = {} } } } }, { 1 })
    MOCK.markers = {}
    local take, steps = MOCK.tracks[1].items[1].take, #(MOCK.undo or {})
    take.ext = {}
    f(MOCK.tracks[1])
    local o = {}
    for _, it in ipairs(MOCK.tracks[1].items) do
      local l = {}
      for _, x in ipairs(it.notes) do l[#l + 1] = x[1] .. "-" .. x[2] .. ":" .. x[3] .. (x[6] == 1 and "v2" or "") .. (x[4] and "*" or "") end
      table.sort(l)
      o[#o + 1] = string.format("%g+%g%s ", it.pos, it.len, (it.loop or 1) == 0 and " unlooped" or "") .. table.concat(l, " ")
    end
    for i = steps + 1, #MOCK.undo do o[#o + 1] = MOCK.undo[i] end
    local g = take.ext["P_EXT:ScoreEditor.grace"]
    return table.concat(o, "; ") .. (g and "; grace " .. g or "")
  end''')

for name, code, want in [
        ("a letter's note over what was there", "INPUT.note(tr, 480, 960, 64)", "0+2 0-480:60 480-1440:64*; Score Editor: insert note"),
        ("one of voice 2 added to what's there", "INPUT.note(tr, 480, 960, 64, { voice = 2 })",
         "0+2 0-960:60 480-1440:64v2* 960-1920:62; Score Editor: insert note"),
        ("a grace note before the caret", "INPUT.note(tr, 960, 960, 64, { grace = true })",
         "0+2 0-960:60 840-960:64* 960-1920:62; Score Editor: grace note; grace 840:a"),
        ("a rest", "INPUT.rest(tr, 480, 480)", "0+2 0-480:60 960-1920:62; Score Editor: rest"),
        ("a note far from any item: a new item over its bar (QN 40 to 44), unlooped", "INPUT.note(tr, 960 * 41, 480, 67)",
         "0+2 0-960:60 960-1920:62; 20+2 unlooped 960-1440:67*; Score Editor: insert note")]:
    got = lua.eval(f"DONE(function(tr) {code} end)")
    check(name, got == want, got)

print("FAILS:", fails)
sys.exit(1 if fails else 0)
