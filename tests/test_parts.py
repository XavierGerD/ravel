"""Parts (ROADMAP 76): an instrument shown alone, with its own breaks and multi-bar rests, its name at the
head of page 1; back to the score, whose layout is as it was; undone and redone.

usage: python tests/test_parts.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
sys.path.insert(0, str(Path(__file__).parent.parent / "tools"))
from luaenv import to_py  # noqa: E402
from test_editing import Session  # noqa: E402

fails = 0


def check(label, ok, detail=""):
    global fails
    fails += not ok
    print(("PASS " if ok else "FAIL ") + label + (f"  ({detail})" if detail and not ok else ""))


# eight bars: the flute plays them all; the piano's hands (a folder) the first and the last one
s = Session("""local all, two = {}, {}
for b = 0, 7 do all[#all + 1] = { b * 3840, (b + 1) * 3840, 72 + b % 5, false, 100, 0 } end
for _, b in ipairs({ 0, 7 }) do two[#two + 1] = { b * 3840, (b + 1) * 3840, 60, false, 100, 0 } end
local function item(notes) return { { pos = 0, len = 16, notes = notes, ccs = {} } } end
MOCK.setup({ { name = "Flute", items = item(all) }, { name = "Piano" },
             { name = "R.H.", parent = 2, items = item(two) }, { name = "L.H.", parent = 2, items = item(two) } }, { 1 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"
MOCK.projext["ScoreEditor/breaks"] = "3:line"; MOCK.projext["ScoreEditor/credit_title"] = "Duo" """)
s.idle(3)
s.lua.execute("""for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end
  if n == "PV" then MOCK.PV = v elseif n == "st" then MOCK.ST = v end end""")


def act(name, facts):
    n = len(to_py(s.mock.undo) or [])
    s.frame(f'MOCK.PV.act("{name}", {facts})')
    s.idle(2)
    return [u.replace("Score Editor: ", "") for u in (to_py(s.mock.undo) or [])[n:]]


def staves():
    return to_py(s.lua.eval("(function() local o = {} for i, x in ipairs(MOCK.ST.layout.staves) do o[i] = x.name end return o end)()"))


def multi():
    """the multi-bar rests: { bar (from 1): how many }"""
    return {b: n for b, n in enumerate(to_py(s.lua.eval("(function() local o = {} for i, m in ipairs(MOCK.ST.layout.measures) do o[i] = m.multi or 0 end return o end)()")), 1) if n}


def lines():
    return [tuple(x) for x in to_py(s.lua.eval("(function() local o = {} for i, y in ipairs(MOCK.ST.pages.systems) do o[i] = { y.m1, y.m2 } end return o end)()"))]


def proj(key):
    return s.lua.eval(f'MOCK.projext["ScoreEditor/{key}"]') or ""


score = staves(), multi(), lines()
check("the score: every staff, every bar, its line break", len(score[0]) == 3 and score[1:] == ({}, [(1, 4), (5, 8)]), score)
got = act("show_part", "{ tracks = { 2, 3 } }"), staves(), multi(), lines()
check("the piano's part: its two staves, its empty bars one rest, without the score's break",
      got[0] == ["show Piano's part"] and len(got[1]) == 2 and got[2:] == ({2: 6}, [(1, 8)]), got)
credits = to_py(s.lua.eval("MOCK.ST.pages.credits"))
check("...its name at the head of the page with the title, not before its lines",
      credits == {"part": "Piano", "title": "Duo"} and s.lua.eval("MOCK.ST.pages.systems[1].names_w") == 0, credits)
got = act("break", '{ bar = 4, kind = "line" }'), multi(), lines()
check("a break of its own, among the empty bars: the rest in two", got == (["line break"], {2: 4, 6: 2}, [(1, 5), (6, 8)]), got)
got = act("show_part", "{ tracks = { 0 } }"), staves(), multi(), lines(), proj("breaks")
check("the flute's: another layout", got[1:] == (["Flute"], {}, [(1, 8)], ""), got)
got = act("show_part", "{ tracks = {} }"), staves(), multi(), lines()
check("the score again, as it was", got == (["show the score"], *score), got)
got = act("show_part", "{ tracks = { 2, 3 } }"), lines()
check("the piano's again: its break kept", got[1] == [(1, 5), (6, 8)], got)
act("unmeasured", "{ m1 = 0, m2 = 1 }")
got = lines()
act("show_part", "{ tracks = {} }")
check("two bars made one in the part: its break and the score's a bar earlier", (got, lines()) == ([(1, 4), (5, 7)], [(1, 3), (4, 7)]), (got, lines()))
s.keys(26)
s.idle(2)
check("undone: the piano's part again", len(staves()) == 2 and lines() == [(1, 4), (5, 7)], (staves(), lines()))
s.keys(25)
s.idle(2)
check("redone: the score", len(staves()) == 3 and proj("part") == "", staves())
act("show_part", "{ tracks = { 0 } }")
s.frame('MOCK.tracks[1].ext["P_EXT:ScoreEditor.hidden"] = "1"; MOCK.reread()')
s.idle(2)
msg = s.lua.eval("MOCK.ST.message") or ""
check("its instrument hidden: said, with the way back", msg.startswith("The part shown is of an instrument"), msg)
got = act("show_part", "{ tracks = {} }"), staves()
check("...and back to the score", got[0] == ["show the score"] and len(got[1]) == 2, got)

print("FAILS:", fails)
sys.exit(1 if fails else 0)
