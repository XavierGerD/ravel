"""The score's right-click menus and T, K and Q's, opened and done by the core (docs/HOSTS.md phase 7
step 3, the actions' sixteenth group; score_core/src/score_menus.rs): what each offers for what is under the
mouse or selected, the item picked done as one step, nothing done when the menu is closed. The notes', the
staves' and the bars' items themselves: score_ffi/tests/edit_*.rs, test_radial.py, test_native_menus.py."""
import sys

from test_editing import SETUP, Session, bar_point, names_x
from luaenv import to_py

fails = 0


def check(label, ok, detail=""):
    global fails
    fails += not ok
    print(("PASS " if ok else "FAIL ") + label + (f"  ({detail})" if detail else ""))


CAPTURE = """for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end
  if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end
function UNDO() local o = {} for i, u in ipairs(MOCK.undo or {}) do o[i] = type(u) == "table" and tostring(u.name or u[1]) or tostring(u) end return o end
function METERS() local o = {} for i, m in ipairs(MOCK.markers) do o[i] = string.format("%.6g:%d/%d", m.qn or m.time * 2, m.num or 0, m.den or 0) end return table.concat(o, " ") end
function SAID() local n = MOCK.ST.notice; MOCK.ST.notice = nil; return n and n.text or "" end"""


def session(extra=""):
    s = Session(SETUP + extra)
    s.idle(3)
    s.lua.execute(CAPTURE)
    return s


def pick(s, do, choice):
    """a menu opened by do(), an item of it picked (its labels' path; 0: closed): its text, the steps added"""
    n = len(to_py(s.lua.eval("UNDO()")) or [])
    s.lua.execute("MOCK.last_menu = nil; MOCK.menu_choice = " + (repr(choice) if isinstance(choice, str) else str(choice)))
    do()
    s.idle()
    s.lua.execute("MOCK.menu_choice = 0")
    return s.mock.last_menu or "", (to_py(s.lua.eval("UNDO()")) or [])[n:]


key = lambda s, c: lambda: s.keys(ord(c))
right = lambda s, xy: lambda: s.click(xy, cap=2)

# ---- K: the time signature of the selected note's bar, of the bar after a selected barline; closed: nothing
s = session()
s.click(s.heads()[4])                                       # (note 5: bar 2)
text, undo = pick(s, key(s, "k"), 0)
check("K on a note, its menu closed: nothing done", "3/4" in text and undo == [] and s.lua.eval("METERS()") == "", (text, undo))
text, undo = pick(s, key(s, "k"), "3/4")
check("K, 3/4: at the note's bar (2), one step", s.lua.eval("METERS()").startswith("4:3/4") and len(undo) == 1, (s.lua.eval("METERS()"), undo))

s = session()
s.click(bar_point(s, 1, 1.0))
on = s.lua.eval("MOCK.ST.sel_barline and MOCK.ST.sel_barline.m")
text, undo = pick(s, key(s, "k"), "6/8")
check("K with bar 1's barline selected: 6/8 at bar 2", on == 0 and s.lua.eval("METERS()").startswith("4:6/8") and len(undo) == 1,
      (on, s.lua.eval("METERS()"), undo))

# ---- Q: a clef from the selected note, before the bar after a selected barline; nothing selected: said so
s = session()
s.lua.execute("SAID()")
text, undo = pick(s, key(s, "q"), 0)
said = s.lua.eval("SAID()")
check("Q with nothing selected: no menu, said what to do", text == "" and undo == [] and said == "Q (clef): select a note or a bar first.", (text, said))
s.click(bar_point(s, 1, 1.0))
text, undo = pick(s, key(s, "q"), "Bass")
check("Q with bar 1's barline selected: a bass clef from bar 2, one step", s.kept_clefs() == "4:bass" and len(undo) == 1, (s.kept_clefs(), undo))

# ---- T: the tempo markings on the edit cursor's bar, the fermatas only with notes selected in bars
s = session()
text, undo = pick(s, key(s, "t"), 0)
check("T with nothing selected: the tempo markings, no fermata", "rit." in text and "accel." in text and "Fermata" not in text and undo == [], text)
s.lua.execute('local ED = require("score.editor"); ED.act({ act = "select_staves", shown = true })')
s.idle()
text, _ = pick(s, key(s, "t"), 0)
check("...with every bar and its notes selected: the fermatas too", "Fermata" in text, text)

# ---- a barline's menu: the next bar's signatures, the clef before it, its width; the last one's: its width only
s = session()
text, undo = pick(s, right(s, bar_point(s, 1, 1.0)), 0)
check("a barline right-clicked: selected, its menu", s.lua.eval("MOCK.ST.sel_barline.m") == 0 and "Clef change before bar 2" in text
      and "Bar 1 as the score spaces it" in text and undo == [], text)
last = int(s.lua.eval("#MOCK.ST.layout.measures"))
s.lua.execute(f'MOCK.last_menu = nil; MOCK.PV.act("barline_menu", {{ m = {last - 1}, staff = 1 }})')
check("...the last one's: no bar after it, its repeats and width only",
      s.mock.last_menu.startswith(">Repeats|") and s.mock.last_menu.endswith(f"|<No repeats or signs on bar {last}|Bar {last} as the score spaces it"), s.mock.last_menu)

# ---- a bar's menu: the tempo and signatures anywhere; in page mode its breaks and formatting, checked when set
s = session()
s.lua.execute('MOCK.ST.page = false; MOCK.last_menu = nil; MOCK.PV.act("bar_menu", { m = 1, x = MOCK.ST.layout.measures[2].x + 1, staff = 1 }); MOCK.ST.page = true')
long = s.mock.last_menu
s = session()
at = lambda: bar_point(s, 2, 0.93, dy=5.5)
page, _ = pick(s, right(s, at()), 0)
check("a bar's menu: the breaks and the formatting in page mode only", "Bar width" in long and "Line break" not in long
      and "Bar width" in page and "Line break after this bar" in page and "Make into system (bar 2)" in page, (long, page))
_, undo = pick(s, right(s, at()), "Line break after this bar")
text, _ = pick(s, right(s, at()), 0)
check("...a line break picked: one step, checked in the menu then", len(undo) == 1 and "!Line break after this bar" in text, (undo, text))

# ---- a staff's menu, and what was offered done once only
s = session()
text, undo = pick(s, right(s, (names_x(s), bar_point(s, 1, 0.5)[1])), "Clef>Alto")
check("a staff's name right-clicked, Clef > Alto: the track's", "Hide this instrument" in text
      and s.lua.eval("MOCK.tracks[1].ext['P_EXT:ScoreEditor.clef']") == "alto", text)
again = s.lua.eval("""(function() local ok, e = pcall(MOCK.PV.act, "menu_item", { picked = 1 }); return not ok and tostring(e) or "done" end)()""")
check("...an item once picked: not there to pick again", "no such item in the menu" in again, again)
s.lua.execute("MOCK.PV.act('staff_menu', { staff = 1 })")
gone = s.lua.eval("""(function() local ok, e = pcall(MOCK.PV.act, "menu_item", { picked = 999 }); return not ok and tostring(e) or "done" end)()""")
check("...nor one past the menu's last", "no such item in the menu" in gone, gone)

# ---- the radial menu let go on a group that has choices: its default; on a choice: that one
s = session()
s.lua.execute("H = require('score_query').notes(MOCK.ST.layout, { ids = true })[1]; MOCK.radial_open(H)")
n = len(to_py(s.lua.eval("UNDO()")) or [])
s.lua.execute("MOCK.radial_pick('Dynamic')")
s.idle()
got = (to_py(s.lua.eval("UNDO()")) or [])[n:], s.lua.eval("MOCK.radial() == nil")
s.lua.execute("MOCK.radial_open(H); MOCK.radial_pick('Dynamic', 'pp')")
s.idle()
then = (to_py(s.lua.eval("UNDO()")) or [])[n:]
check("the radial menu: let go on Dynamic: its default, ff, and closed; on its pp: pp; a step each",
      got == (["Score Editor: dynamic ff"], True) and then == ["Score Editor: dynamic ff", "Score Editor: dynamic pp"], (got, then))

print(f"FAILS: {fails}")
sys.exit(1 if fails else 0)
