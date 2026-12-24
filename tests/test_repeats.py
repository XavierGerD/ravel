"""Repeats (ROADMAP 71): repeat barlines, endings, segno, coda and D.S. put from a bar's menu, drawn, undone,
and followed in playback (the fake REAPER's play position moved a tenth of a second a frame).

usage: python tests/test_repeats.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
sys.path.insert(0, str(Path(__file__).parent.parent / "tools"))
from luaenv import to_py  # noqa: E402
from test_editing import Session, TOOLBAR, frame_ops_e  # noqa: E402

fails = 0


def check(label, ok, detail=""):
    global fails
    fails += not ok
    print(("PASS " if ok else "FAIL ") + label + (f"  ({detail})" if detail and not ok else ""))


# eight bars of two seconds: the flute plays all but bars 5 to 8, two staves
s = Session("""local notes = {}
for b = 0, 3 do notes[#notes + 1] = { b * 3840, (b + 1) * 3840, 72 + b, false, 100, 0 } end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 16, notes = notes, ccs = {} } } },
             { name = "Oboe", items = { { pos = 0, len = 16, notes = {}, ccs = {} } } } }, { 1 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1" """)
s.idle(3)
s.lua.execute("""for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end
  if n == "PV" then MOCK.PV = v elseif n == "st" then MOCK.ST = v end end""")


def act(name, facts):
    n = len(to_py(s.mock.undo) or [])
    s.frame(f'MOCK.PV.act("{name}", {facts})')
    s.idle(2)
    return [u.replace("Score Editor: ", "") for u in (to_py(s.mock.undo) or [])[n:]]


def put(what, m1, m2=None):
    return act("repeat_sign", f'{{ what = "{what}", m1 = {m1}, m2 = {m1 if m2 is None else m2} }}')


def kept():
    return s.lua.eval('MOCK.projext["ScoreEditor/repeats"]') or ""


def drawn():
    """what the pages show: the repeats' glyphs and the texts over the staves (what, x, y), the thick lines (x)"""
    ops = [o for o in frame_ops_e(s) if o.get("x", 0) > 160 and o.get("y", 0) > TOOLBAR]
    signs = {"\ue1e7": "dot", "\ue047": "segno", "\ue048": "coda"}
    return {"glyphs": [(signs[o["s"]], o["x"], o["y"]) for o in ops if o["op"] == "text" and o["s"] in signs],
            "texts": [(o["s"], o["x"], o["y"]) for o in ops if o["op"] == "text" and o["s"] in ("1.", "2.", "To Coda", "D.S. al Coda")],
            "thick": [(o["x"], o["y"]) for o in ops if o["op"] == "rect" and o["h"] > 30 and 3 <= o["w"] <= 6 and o["x"] < 1085]}


before = drawn()
check("nothing to start with: the last barline alone", len(before["thick"]) == 2 and not before["glyphs"] and not before["texts"], before)
got = [put("both", 1, 2), kept()]
d = drawn()
dots = sorted({round(g[1]) for g in d["glyphs"] if g[0] == "dot"})
check("bars 2 and 3 repeated: a thick line and dots inside at each end, on both staves",
      got == [["repeats"], "1:start;2:end2;"] and len(d["thick"]) == 6 and len(d["glyphs"]) == 8 and len(dots) == 2
      and min(d["thick"])[0] < dots[0] < dots[1] < sorted(d["thick"])[2][0], (got, d, dots))
put("ending1", 2)
put("ending2", 3)
put("segno", 0)
put("ds al coda", 4)
put("tocoda", 1)
put("coda", 6)
d = drawn()
check("endings, segno, To Coda, D.S. al Coda and coda written over the top staff",
      sorted(t[0] for t in d["texts"]) == ["1.", "2.", "D.S. al Coda", "To Coda"] and sorted(g[0] for g in d["glyphs"] if g[0] != "dot") == ["coda", "segno"]
      and max(t[2] for t in d["texts"]) < min(t[1] for t in d["thick"]), d)
check("...kept with the project", kept() == "0:segno;1:start,tocoda;2:end2,ending1*1;3:ending2*1;4:ds al coda;6:coda;", kept())
order = kept()

# the signs themselves clicked
SIGNS = """(function() local o = {} for i, m in ipairs(require('score_query').marks(MOCK.ST.layout, {})) do if m.kind == 'repeat' then
  local x, y = require('score_where').screen_of((m.x1 + m.x2) / 2, (m.y1 + m.y2) / 2)
  local xe = require('score_where').screen_of(m.x2 - 0.1, m.y1); local xs = require('score_where').screen_of(m.x1 + 0.1, m.y1)
  o[#o + 1] = { m.name, m.label, m.bar, x, y, xs, xe } end end return o end)()"""


def signs():
    return {(g[0], int(g[2])): g for g in to_py(s.lua.eval(SIGNS)) or []}


BOX = """(function() local o, at = {}, require('score_where').screen_of
  for i, m in ipairs(require('score_query').marks(MOCK.ST.layout, {})) do if m.kind == 'repeat' then
    local x1, y1 = at(m.x1, m.y1); local x2, y2 = at(m.x2, m.y2); o[#o + 1] = { m.name, m.bar, x1, y1, x2, y2 } end end return o end)()"""
boxes = {(b[0], int(b[1])): b[2:] for b in to_py(s.lua.eval(BOX))}
d = drawn()
on = {"segno": ("segno", 0), "coda": ("coda", 6), "To Coda": ("tocoda", 1), "D.S. al Coda": ("jump", 4), "1.": ("ending", 2), "2.": ("ending", 3)}
# (a music glyph's y is its font's box's top: how far its foot is under it, by the dots', in the staff's 2nd space; the signs' are 0.7 as large)
sp = (max(t[1] for t in d["thick"]) - min(t[1] for t in d["thick"])) / 5.5
under = min(t[1] for t in d["thick"]) + 1.5 * sp - min(g[2] for g in d["glyphs"] if g[0] == "dot")
inside = [(n, x, y, boxes[on[n]]) for n, x, y in [(n, x, y + 0.7 * under) for n, x, y in d["glyphs"]] + [(n, x, y + 9) for n, x, y in d["texts"]] if n in on]
check("the boxes are where the signs are drawn", len(inside) == 6 and all(b[0] <= x <= b[2] and b[1] <= y <= b[3] for _, x, y, b in inside), inside)
ends = [boxes[("start", 1)], boxes[("end", 2)]]
check("...the repeats' round their thick lines and dots, down both staves", all(sum(b[0] <= x <= b[2] and b[1] - 1 <= y <= b[3] for x, y in d["thick"]) == 2 and
      sum(b[0] <= x <= b[2] and b[1] <= y + under <= b[3] for g, x, y in d["glyphs"] if g == "dot") == 4 for b in ends), (ends, d))

def sel():
    return s.lua.eval("MOCK.ST.sel_mark and MOCK.ST.sel_mark.kind .. ' ' .. MOCK.ST.sel_mark.label or ''")


def undone(f):
    n = len(to_py(s.mock.undo) or [])
    f()
    s.idle(2)
    return [u.replace("Score Editor: ", "") for u in (to_py(s.mock.undo) or [])[n:]]


g = signs()
check("each sign one to be clicked", sorted(g) == [("coda", 6), ("end", 2), ("ending", 2), ("ending", 3), ("jump", 4), ("segno", 0), ("start", 1), ("tocoda", 1)], sorted(g))
for k, label in ((("segno", 0), "segno"), (("coda", 6), "coda"), (("tocoda", 1), "To Coda"), (("jump", 4), "D.S. al Coda"), (("end", 2), "repeat end")):
    was = kept()
    x, y = signs()[k][3:5]
    s.click((x, y))
    picked = sel()
    steps = undone(lambda: s.keys(6579564))                     # (Delete)
    gone = k not in signs() and was != kept()
    after = sel()
    s.keys(26)
    s.idle(2)
    check(f"{label} clicked, deleted alone, undone", picked == f"repeat {label}" and steps == [f"delete {label}"] and gone and after == "" and kept() == was, (picked, steps, gone, after, kept()))
g = signs()
x, y = g[("ending", 2)][3:5]
s.click((x + 6, y + 8))
check("an ending clicked under its line", sel() == "repeat 1st ending", sel())
# (its thick line, on a staff: the barline there is taken too, dragged for the bar's width as before)
xe, top = g[("end", 2)][6], min(t[1] for t in drawn()["thick"])
s.click((xe, top + 8))
got = sel(), s.lua.eval("MOCK.ST.sel_barline and MOCK.ST.sel_barline.m")
check("a repeat's thick line clicked: the sign and the barline", got == ("repeat repeat end", 2), got)
steps = undone(lambda: s.drag((xe, top + 8), (xe + 40, top + 8)))
check("...dragged: the bar's width", steps == ["bar width"] and kept() == order, steps)
s.keys(26)
s.idle(2)
x, y = signs()[("jump", 4)][3:5]
steps = undone(lambda: s.drag((x, y), (x + 60, y + 30)))
check("a sign dragged: it stays", steps == [] and kept() == order, steps)


def right(xy):
    s.lua.execute("MOCK.last_menu = nil; MOCK.menu_choice = 0")
    s.click(xy, 2)
    return s.mock.last_menu or ""


g = signs()
menus = [right(g[k][3:5]) for k in (("end", 2), ("segno", 0))] + [right((g[("end", 2)][6], top + 8))]
check("right-clicked: deleted, its times played, the repeats of its bar; on a staff the barline's too",
      menus[0].startswith("Delete repeat end\tDelete|>Times played|!2|3") and "|>Repeats|" in menus[0] and "Hide" not in menus[0]
      and menus[1].startswith("Delete segno\tDelete||>Repeats|") and menus[2].startswith("Delete repeat end\tDelete|>Times played|") and "spaces it" in menus[2], menus)
s.lua.execute("MOCK.menu_choice = 3")                           # (played 3 times)
s.click(signs()[("end", 2)][3:5], 2)
s.idle(2)
check("...played three times: 3x written, one to be clicked", ("times", 2) in signs() and "end3" in kept(), (sorted(signs()), kept()))
s.click(signs()[("times", 2)][3:5])
s.keys(6579564)
s.idle(2)
check("...3x deleted: played twice", kept() == order, kept())
s.keys(27)
s.idle(1)

# bar 1, 2, 3, 2, 4, 5, then from the segno 1, 2, the coda 7, 8
s.lua.execute("""PLAYED = {}; MOCK.cursor = 3; MOCK.playing = true; MOCK.play_pos = 0""")
for _ in range(230):
    s.frame("local b = math.floor(MOCK.play_pos / 2) + 1; if PLAYED[#PLAYED] ~= b then PLAYED[#PLAYED + 1] = b end; MOCK.play_pos = MOCK.play_pos + 0.1")
    if s.lua.eval("MOCK.play_pos") >= 15.8:
        break
got = to_py(s.lua.eval("PLAYED")), s.lua.eval("MOCK.cursor")
check("played: the repeat, its endings, D.S. al Coda, the coda; the edit cursor stays", got == ([1, 2, 3, 2, 4, 5, 1, 2, 7, 8], 3), got)
s.lua.execute("MOCK.playing = false")
s.idle(2)

s.lua.execute('MOCK.projext["ScoreEditor/part"] = "{guid-2}"; MOCK.reread()')
s.idle(2)
multi = {b: n for b, n in enumerate(to_py(s.lua.eval("(function() local o = {} for i, m in ipairs(MOCK.ST.layout.measures) do o[i] = m.multi or 0 end return o end)()")), 1) if n}
check("in a part: a multi-bar rest ends where something is written", multi == {7: 2}, multi)
s.lua.execute('MOCK.projext["ScoreEditor/part"] = ""; MOCK.reread()')
s.idle(2)
act("unmeasured", "{ m1 = 4, m2 = 5 }")
check("two bars made one: the coda with its bar, D.S. at the end of its own", kept() == "0:segno;1:start,tocoda;2:end2,ending1*1;3:ending2*1;5:coda;" or
      kept() == "0:segno;1:start,tocoda;2:end2,ending1*1;3:ending2*1;4:ds al coda;5:coda;", kept())
s.keys(26)
s.idle(2)
check("undone", kept() == order, kept())
got = put("none", 0, 7), kept(), drawn()["texts"]
check("taken off", got == (["repeats"], "", []), got)

print("FAILS:", fails)
sys.exit(1 if fails else 0)
