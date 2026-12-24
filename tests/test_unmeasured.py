"""Unmeasured bars (ROADMAP 178): the bars selected made one without a time signature, their notes, the
bars after and what's kept by bar where they were; and measured again.

usage: python tests/test_unmeasured.py"""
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
    print(("PASS " if ok else "FAIL ") + label + (f"  ({detail})" if detail else ""))


# six bars of quarters, 4/4 then 3/4 from bar 5; a key change at bar 5, a line break after bar 4
s = Session("""local notes = {}
for i = 1, 22 do notes[i] = { (i - 1) * 960, i * 960, 60 + (i * 5) % 12, false, 100, 0 } end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 11, notes = notes, ccs = {} } } } }, { 1 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"
MOCK.projext["ScoreEditor/keys"] = "4:2"; MOCK.projext["ScoreEditor/breaks"] = "3:line" """)
s.idle(3)
s.lua.execute("""for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end
  if n == "PV" then MOCK.PV = v elseif n == "st" then MOCK.ST = v end end""")


def act(name, facts):
    n = len(to_py(s.mock.undo) or [])
    s.frame(f'MOCK.ST.notice = nil; MOCK.PV.act("{name}", {facts}) NOTE = (MOCK.ST.notice or {{}}).text')
    s.idle(2)
    return [u.replace("Score Editor: ", "") for u in (to_py(s.mock.undo) or [])[n:]]


def bars(n):
    return to_py(s.lua.eval(f"(function() local l = {{}} for m = 0, {n - 1} do local _, a, _, n, d = reaper.TimeMap_GetMeasureInfo(0, m); l[m + 1] = "
                            "string.format('%g %d/%d', a, n, d) end return l end)()"))


def signatures():
    """where the score shows a time signature: its bars, from 0"""
    return sorted(int(b) for b in to_py(s.lua.eval("(function() local o = {} for _, m in ipairs(require('score_query').marks(MOCK.ST.layout, {})) do if m.kind == 'timesig' then "
                                                   "o[#o + 1] = m.bar end end return o end)()")) or [])


def proj(key):
    return s.lua.eval(f'MOCK.projext["ScoreEditor/{key}"]') or ""


def notes():
    return to_py(s.lua.eval("(function() local o = {} for i, n in ipairs(MOCK.tracks[1].items[1].notes) do o[i] = { n[1], n[3] } end return o end)()"))


act("time_signature", "{ m = 4, num = 3, den = 4 }")
first, played = bars(7), notes()
check("the score to start with", first == ["0 4/4", "4 4/4", "8 4/4", "12 4/4", "16 3/4", "19 3/4", "22 3/4"] and signatures() == [0, 4], (first, signatures()))
got = [act("unmeasured", "{ m1 = 1, m2 = 2 }"), bars(5), signatures()]
check("bars 2 and 3 made one: as long as both, no time signature shown, the next bar's shown again",
      got == [["unmeasured bar"], ["0 4/4", "4 8/4", "12 4/4", "16 3/4", "19 3/4"], [0, 2, 3]], got)
check("...the notes where they were; the key and the break a bar earlier", notes() == played and proj("keys") == "3:2" and proj("breaks") == "2:line",
      (proj("keys"), proj("breaks")))
got = [act("unmeasured", "{ m1 = 1, m2 = 3 }"), bars(4), signatures()]
check("it and the two after it made one: over two time signatures", got == [["unmeasured bar"], ["0 4/4", "4 15/4", "19 3/4", "22 3/4"], [0, 2]], got)
got = [act("unmeasured", "{ m1 = 1, m2 = 1 }"), bars(7), signatures(), proj("unmeasured")]
check("measured again: the bars it was", got == [["measured bars"], first, [0, 4], ""], got)
check("...its notes where they were", notes() == played)
got = [act("unmeasured", "{ m1 = 0, m2 = 0 }"), bars(2), signatures()]
check("the first bar alone: the same length, no time signature, the next bar's shown", got == [["unmeasured bar"], ["0 4/4", "4 4/4"], [1, 4]], got)
got = [act("time_signature", "{ m = 0, num = 5, den = 4 }"), signatures()[:1]]
check("a time signature given to it: a bar like any other", got == [["time signature 5/4"], [0]], got)
got = [act("unmeasured", "{}"), s.lua.eval("NOTE")]
check("no bars selected: said", got == [[], "Unmeasured: select bars first."], got)

print("FAILS:", fails)
sys.exit(1 if fails else 0)
