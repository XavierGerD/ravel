"""The toolbar's four menus (View, Score, Layout, Filter) and the ribbon's buttons, their items' state worked
out and what each does done by the core (docs/HOSTS.md phase 7 step 3, the actions' seventeenth group;
score_core/src/tab_menus.rs): each menu's text on a score, what is checked and greyed out as things change,
an item picked, a button pressed, what only the script does (REAPER's window, dialogs and actions)."""
import sys

from test_editing import SETUP, Session, bar_point
from luaenv import to_py

fails = 0


def check(label, ok, detail=""):
    global fails
    fails += not ok
    print(("PASS " if ok else "FAIL ") + label + (f"  ({detail})" if detail else ""))


LOG = """DID = {}
local function log(name) return function(...) local o = { name }
  for i = 1, select("#", ...) do local v = select(i, ...); if type(v) ~= "table" and type(v) ~= "userdata" then o[#o + 1] = tostring(v) end end
  DID[#DID + 1] = table.concat(o, " ") end end
reaper.Main_OnCommand, reaper.ShowConsoleMsg = log("command"), log("console")
"""
CAPTURE = """for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end
  if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end
function UNDO() local o = {} for i, u in ipairs(MOCK.undo or {}) do o[i] = (type(u) == "table" and tostring(u.name or u[1]) or tostring(u)):gsub("Score Editor: ", "") end return o end"""


def session(extra="", native=True):
    s = Session(SETUP + LOG + ("MOCK.native_view()\n" if native else "") + extra)
    s.idle(3)
    s.lua.execute(CAPTURE)
    return s


def menu(s, tab, choice=0):
    """a tab's menu at the mouse, an item of it picked (its labels' path; 0: closed): its text"""
    s.lua.execute("MOCK.last_menu = nil; MOCK.menu_choice = " + (repr(choice) if isinstance(choice, str) else str(choice)))
    s.frame(f'MOCK.ribbon("{tab}")')
    s.idle(2)
    s.lua.execute("MOCK.menu_choice = 0")
    return s.mock.last_menu or ""


def items(text):
    return [t.replace("<", "", 1) for t in text.split("|") if t and t[0] != ">"]


def did(s, clear=True):
    out = to_py(s.lua.eval("DID")) or []
    if clear: s.lua.execute("DID = {}")
    return out


def steps(s):
    return to_py(s.lua.eval("UNDO()")) or []


ext = lambda s, k: s.lua.eval(f'MOCK.ext["ScoreEditor/{k}"]')
proj = lambda s, k: s.lua.eval(f'MOCK.projext["ScoreEditor/{k}"]') or ""
MARKINGS = ["Dynamics", "Hairpins", "Slurs", "Articulations", "Techniques and text", "Pedal", "Tempo marks", "Ornaments"]

# ---- each menu's text on a score, nothing selected
s = session()
got = menu(s, "view")
check("View's menu", got == "Radial note menu on right-click|!Show note palette|Focus on staves\tCtrl+F|>Score or part|!Score|<Flute|"
      "Go to bar...\tCtrl+G||!Open at startup|Shortcut to open/close the Score Editor...", got)
got = menu(s, "score")
check("Score's menu", got == "Title, subtitle, composer, lyricist...|Instrument setup...|Transposed score|>Bar numbers|!Every bar|"
      "At the start of each line (page mode)|Hidden||#<Back to their usual height|Infer key from notes|Technique and marking dictionary...||"
      "Differences|Push to MIDI|Pull from MIDI|Humanize...||Import MusicXML...|Export...|Export every part...", got)
got = menu(s, "layout")
check("Layout's menu, no bars selected: what needs them greyed out, no Show a hidden staff",
      all(x in items(got) for x in ("Even layout", "Fit to page", "#Make into system", "#Make into page", "#Clear formatting", "Page setup...", "Hide empty staves"))
      and "hidden staff" not in got, got)
got = menu(s, "filter")
check("Filter's menu", got == "Select all\tCtrl+A||>Filter by|" + "|".join(MARKINGS[:-1]) + "|<" + MARKINGS[-1], got)

# ---- what is checked follows what is picked, saved as the user's or with the project
menu(s, "view", "Show note palette")
off = ext(s, "palette"), s.lua.eval("MOCK.ST.palette"), "|Show note palette" in menu(s, "view")
menu(s, "view", "Show note palette")
check("the palette picked: off, its room given back, saved; again: on", off == ("0", False, True) and ext(s, "palette") == "1" and s.lua.eval("MOCK.ST.palette") is True, off)
menu(s, "view", "Open at startup")
check("Open at startup: saved off, shown so", ext(s, "autostart") == "0" and "|Open at startup" in menu(s, "view"), ext(s, "autostart"))
menu(s, "score", "Bar numbers>Hidden")
got = menu(s, "score")
check("Bar numbers, Hidden: kept with the project, checked, not Every bar", proj(s, "bar_numbers") == "none" and "|!Hidden" in got and "|Every bar" in got, got)
menu(s, "score", "Transposed score")
check("Transposed score: kept with the project, checked", proj(s, "written") == "1" and "|!Transposed score" in menu(s, "score"), proj(s, "written"))
menu(s, "score", "Differences")
check("Differences: on, saved", s.lua.eval("MOCK.ST.show_diff") is True and ext(s, "show_diff") == "1", ext(s, "show_diff"))
menu(s, "view", "Focus on staves")
menu(s, "view", "Focus on staves")

# ---- the selected bars named, checked once they are a line of their own; picked again: undone
s = session()
s.click(bar_point(s, 1, .5))
s.click(bar_point(s, 2, .5), cap=9)
got = items(menu(s, "layout"))
check("two bars selected: the items name them", all(x in got for x in ("Make into system (bars 1-2)", "Make into page (bars 1-2)", "Clear formatting (bars 1-2)")), got)
n = len(steps(s))
menu(s, "layout", "Make into system (bars 1-2)")
got = proj(s, "breaks"), steps(s)[n:]
check("Make into system picked: those bars on a line of their own, checked", got[0] and "!Make into system (bars 1-2)" in items(menu(s, "layout")), got)
menu(s, "layout", "Make into system (bars 1-2)")
check("...picked again: undone", not proj(s, "breaks") and "Make into system (bars 1-2)" in items(menu(s, "layout")), proj(s, "breaks"))

# ---- what's done outside the core: REAPER's dialogs, actions and window
s = session('MOCK.shortcut = "Ctrl+Shift+S"; reaper.ScoreEditor_ToolbarButton = function(cmd, on) DID[#DID + 1] = "button " .. cmd .. " " .. tostring(on) end\n')
got = menu(s, "view")
check("the editor's shortcut in REAPER named; the button in REAPER's toolbar offered where the extension can",
      "Shortcut to open/close the Score Editor (" in got and "!Button in REAPER's main toolbar" in items(got), got)
menu(s, "view", [i for i in items(got) if i.startswith("Shortcut to")][0])
check("Shortcut: REAPER's own dialog for the editor's action", s.lua.eval("MOCK.shortcut_dialog") == 55555, s.lua.eval("MOCK.shortcut_dialog"))
did(s)
menu(s, "view", "Button in REAPER's main toolbar")
menu(s, "view", "Button in REAPER's main toolbar")
check("the button in REAPER's toolbar: taken away, then put back", did(s) == ["button 55555 false", "button 55555 true"] and ext(s, "toolbar_button") == "1", ext(s, "toolbar_button"))
s.lua.execute('MOCK.PV.act("setting", { name = "perf_log" })')
got = did(s)
check("slow frames logged (in no menu, for diagnostics): on, said in the console, saved", got and got[0].startswith("console Score Editor: frames of 50 ms") and ext(s, "perf_log") == "1"
      , got)
sp = s.lua.eval("MOCK.ST.sp")
s.frame('MOCK.ribbon("zoom_in")')
up = s.lua.eval("MOCK.ST.sp")
s.frame('MOCK.ribbon("zoom_out")')
check("zoomed in by 15 %, and back", abs(up / sp - 1.15) < 1e-6 and abs(s.lua.eval("MOCK.ST.sp") - sp) < 1e-6, (sp, up))
menu(s, "score", "Instrument setup...")
check("Instrument Setup: opened", s.lua.eval("MOCK.ST.setup ~= nil"))
s.keys(27)
s.lua.execute("MOCK.last_input = nil")
menu(s, "score", "Export...")
check("Export: asks where", s.lua.eval("(MOCK.last_input or {}).title") == "Export the score", s.lua.eval("(MOCK.last_input or {}).title"))


# ---- the ribbon: its buttons, their own menus, a tab's right-clicked, the » list
def boxes(s):
    return {b[0]: (b[1], b[2], b[3]) for b in to_py(s.lua.eval(
        "(function() local o = {} for i, b in ipairs(require('score_where').boxes()) do o[i] = { b.id, b.x + b.w / 2, b.y + b.h / 2, b.y + b.h } end return o end)()")) or []}


def press(s, name, cap=1, choice=0):
    s.lua.execute("MOCK.last_menu = nil; MOCK.menu_log = {}; MOCK.menu_choice = " + (repr(choice) if isinstance(choice, str) else str(choice)))
    s.click(boxes(s)[name][:2], cap=cap)
    s.idle(2)
    s.lua.execute("MOCK.menu_choice = 0")
    return s.mock.last_menu or ""


s = session()
s.frame("gfx.w = 1800"); s.idle(2)
did(s)
for b in ("t_start", "t_play", "t_pause", "t_stop", "t_end"): press(s, b)
check("the transport: REAPER's own actions", did(s) == [f"command {c} 0" for c in (40042, 1007, 1008, 1016, 40043)])
press(s, "tab:score")
press(s, "transposed")
check("a button pressed: Transposed score, kept with the project, no menu", proj(s, "written") == "1" and s.mock.last_menu is None, proj(s, "written"))
got = press(s, "bar_numbers", choice="Hidden")
at = to_py(s.lua.eval("{ MOCK.menu_log[1].x, MOCK.menu_log[1].y }"))
check("a button's own menu, just under it; Hidden picked", got.startswith("!Every bar|") and proj(s, "bar_numbers") == "none" and abs(at[1] - boxes(s)["bar_numbers"][2]) < 1, (got, at))
got = press(s, "tab:view", cap=2, choice="Show note palette")
check("another tab right-clicked: its menu, the tab shown kept; the palette picked: off", got.startswith("Radial note menu") and s.lua.eval("MOCK.ST.ribbon_tab") == "score"
      and s.lua.eval("MOCK.ST.palette") is False, got)
got = press(s, "transposed", cap=2)
check("a button right-clicked: nothing", got == "" and proj(s, "written") == "1", got)
press(s, "tab:layout")
got = press(s, "make_system")
check("a greyed out button pressed: nothing", got == "" and not proj(s, "breaks"), proj(s, "breaks"))
press(s, "follow")
check("Follow: off, saved", s.lua.eval("MOCK.ST.follow") is False and ext(s, "follow") == "0", ext(s, "follow"))
press(s, "link", choice=4)
s.frame("gfx.w = 420"); s.idle(3)
got = press(s, "more")
check("a narrow window: the buttons with no room in the » list, checked and greyed out as they are", boxes(s).get("more") and ("Dock" in got or "Undock" in got)
      and "Follow" in got, got)
s = session('MOCK.shortcut = "Ctrl+Shift+S"\n')
press(s, "tab:view")
s.frame("gfx.w = 150"); s.idle(3)
got = press(s, "more", choice="Open at startup")
check("View's » list: the editor's shortcut named; Open at startup picked: off", "Score Editor (Ctrl+Shift+S)..." in got and ext(s, "autostart") == "0", got)

print("FAILS:", fails)
sys.exit(1 if fails else 0)
