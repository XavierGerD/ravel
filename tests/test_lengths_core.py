"""Lengths and ties across items, as the editor makes them (core/score_core/src/value_acts.rs and
edits.rs, by ScoreCore_EditorAct): a tie into the next item (the first is made to hold the tied note)
and a value running into the next item, a note's and a tied note's last piece's (cut there, and said).
Skipped when the core's library isn't built.

usage: python tests/test_lengths_core.py"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
sys.path.insert(0, str(ROOT / "tests"))
from luaenv import BUILD, CRATE, DLL  # noqa: E402

fails = 0


def check(name, ok, detail=""):
    global fails
    print(("PASS " if ok else "FAIL ") + name + ("" if ok else f"  ({detail})"))
    if not ok:
        fails += 1


if not DLL.exists():
    print(f"SKIP: no {DLL} (cargo {' '.join(BUILD)} in {CRATE.relative_to(ROOT).as_posix()})")
    sys.exit(0)

from test_editing import Session  # noqa: E402

CAP = """for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end
  if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end"""


def session(first, second):
    """two items of two seconds one after the other (QN 0 to 4, 4 to 8), their notes"""
    s = Session("""MOCK.setup({ { name = "Piano", items = { { pos = 0, len = 2, ccs = {}, notes = { %s } },
      { pos = 2, len = 2, ccs = {}, notes = { %s } } } } }, {}); MOCK.ext["ScoreEditor/no_smooth"] = "1" """ % (first, second))
    s.idle(3)
    s.lua.execute(CAP)
    return s


def act(s, code):
    s.frame("MOCK.ST.message = nil; " + code)
    s.idle(2)


NOTES = """(function() local a, b, o = MOCK.tracks[1].items[1], MOCK.tracks[1].items[2], {}
  for _, it in ipairs({ a, b }) do local l = {}
    for _, n in ipairs(it.notes) do l[#l + 1] = string.format("%d-%d:%d", n[1], n[2], n[3]) end
    o[#o + 1] = table.concat(l, " ") .. string.format(" len %.6g", it.len) end
  return table.concat(o, " | ") .. " | " .. (MOCK.undo[#MOCK.undo] or "") end)()"""
SAID = "tostring(MOCK.ST.notice and MOCK.ST.notice.text)"

s = session("{ 2880, 3840, 60, true, 90, 0 }", "{ 0, 960, 60, false, 90, 0 }, { 960, 1920, 62, false, 90, 0 }")
act(s, 'MOCK.PV.act("tie")')
got = s.lua.eval(NOTES)
check("a tie into the next item: the item made longer, the tied note in it", got == "2880-4800:60 len 2.5 | 960-1920:62 len 2 | Score Editor: tie", got)

s = session("{ 2880, 3840, 60, true, 90, 0 }", "")
act(s, 'MOCK.PV.act("value", { dur = 1920 })')
got = (s.lua.eval(NOTES), s.lua.eval(SAID))
check("a note's value running into the next item: the item as long as it was, said",
      got[0].startswith("2880-4800:60 len 2 |") and got[1].startswith("The new value runs into the next item"), got)

# (an 8th tied to a half over beat 3: that one selected on its own, made a whole)
s = session("{ 1440, 3840, 60, true, 90, 0 }", "")
ticks = s.lua.eval("""(function() local o = {}; for i, h in ipairs(require("score_query").notes(MOCK.ST.layout, {})) do o[i] = h.ev.tick end
  return table.concat(o, " ") end)()""")
act(s, "MOCK.ST.sel_piece = { tick = 1920 }")
act(s, 'MOCK.PV.act("value", { dur = 3840 })')
got = (ticks, s.lua.eval(NOTES), s.lua.eval(SAID))
check("a tied note's last piece's: the same", got[0] == "1440 1920" and got[1].startswith("1440-5760:60 len 2 |")
      and got[2].startswith("The new value runs into the next item"), got)

print("FAILS:", fails)
sys.exit(1 if fails else 0)
