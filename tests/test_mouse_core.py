"""The mouse at a frame, done whole by the core (core/score_core/src/mouse_acts.rs: docs/HOSTS.md phase 7
step 5): one call a frame, the ribbon's menu left to the script to pick from, a right press in the frame of a
release waiting for the next, the wheel over a dialog let go."""
import os, sys
sys.path[:0] = [os.path.join(os.path.dirname(os.path.abspath(__file__)), p) for p in ("", "../tools")]
from test_editing import Session
from luaenv import to_py

SETUP = '''MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 60, notes = (function() local l = {}; for i = 0, 119 do l[#l + 1] = { i * 960, i * 960 + 960, 72 + i % 7, false } end return l end)() } } } }, {})
gfx.w, gfx.h = 1100, 500
MOCK.ext["ScoreEditor/page"] = "1"
MOCK.ext["ScoreEditor/port_view_dialogs"] = "1"
MOCK.native_view()
'''
CAPTURE = '''for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end
 if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end
CALLS = {}
local real = reaper.ScoreCore_EditorMouse
reaper.ScoreCore_EditorMouse = function(json) local r = real(json); CALLS[#CALLS + 1] = r; return r end'''
NOTE = """(function() local Q, WH = require('score_query'), require('score_where'); local h = Q.notes(MOCK.ST.layout, { ids = true })[%d]
 return { WH.screen_of((h.x1 + h.x2) / 2, (h.y1 + h.y2) / 2) } end)()"""
fails = 0


def check(label, ok, detail=""):
    global fails
    fails += not ok
    print("PASS" if ok else "FAIL", label, "" if ok else f" ({detail})")


def session(more=""):
    s = Session(SETUP + more)
    s.idle(3)
    s.lua.execute(CAPTURE)
    return s


ev = lambda s, t: to_py(s.lua.eval(t))
at = lambda s, x, y, cap, more="": s.frame(f"gfx.mouse_x, gfx.mouse_y, gfx.mouse_cap = {x:.2f}, {y:.2f}, {cap}; {more}")

# 1. a note clicked, dragged a step up, let go: a call a frame, one undo step, nothing left to the script but the edit
s = session()
x, y = ev(s, NOTE % 3)
at(s, x, y, 1); at(s, x, y - 5, 1); at(s, x, y - 5, 1); at(s, x, y - 5, 0)
got = ev(s, "MOCK.ST.mouse_down"), len(ev(s, "MOCK.undo") or [])
check("a note dragged and let go: the press ended, one undo step", got == (None, 1), got)
said = None
try: s.lua.execute("MOCK.ST.mouse_down = { kind = 'band' }")
except Exception as e: said = str(e)
check("st.mouse_down is read only", "is the core's" in (said or ""), said)

# 2. the wheel: the score scrolled; over a dialog: not then, and not once it's closed
s = session()
scroll = lambda: ev(s, "MOCK.ST.scroll_y")
y0 = scroll(); at(s, 600, 300, 0, "gfx.mouse_wheel = -120"); y1 = scroll()
s.lua.execute("MOCK.PV.act('page_setup')"); s.idle()
at(s, 600, 300, 0, "gfx.mouse_wheel = -120"); y2 = scroll()
s.keys(27); s.idle(2); y3 = scroll()
check("the wheel scrolls the score; over a dialog it doesn't, then or once it's closed",
      y1 != y0 and y2 == y1 and y3 == y1 and ev(s, "gfx.mouse_wheel") == 0, (y0, y1, y2, y3))

# 3. the ribbon: a button of it done, and one's menu picked from
s = session()
s.lua.execute("MOCK.menu_choice = 0; WHERE = { require('score_where').button('tab:layout') }")
bx, by = ev(s, "WHERE")
s.click((bx, by))
check("a tab of the ribbon clicked: shown", ev(s, "MOCK.ST.ribbon_tab") == "layout", ev(s, "MOCK.ST.ribbon_tab"))
s.lua.execute("MOCK.menu_log = {}")
at(s, bx, by, 2); at(s, bx, by, 0)
menus = ev(s, "MOCK.menu_log") or []
check("...right-clicked: its menu shown, once", len(menus) == 1, menus)

# 4. a release and a right press in one frame: the release's edit first, the menu at the next frame
s = session()
x, y = ev(s, NOTE % 3)
at(s, x, y, 1); at(s, x, y - 5, 1); at(s, x, y - 5, 1)
s.lua.execute("MOCK.menu_choice = 0; MOCK.last_menu = nil; MOCK.ST.radial_menu = false")
at(s, x, y - 5, 2)
one = len(ev(s, "MOCK.undo") or []), ev(s, "MOCK.last_menu")
at(s, x, y - 5, 2)
two = len(ev(s, "MOCK.undo") or []), ev(s, "MOCK.last_menu") is not None
at(s, x, y - 5, 0)
check("a drag let go as the right button goes down: moved, then the menu at the next frame", one == (1, None) and two == (1, True), (one, two))

# 5. a press held as the window loses the focus while the radial menu is open: closed, nothing done
s = session()
x, y = ev(s, NOTE % 5)
s.lua.execute("MOCK.ST.radial_menu = true")
at(s, x, y, 2); open_ = ev(s, "MOCK.ST.radial ~= nil")
s.lua.execute("MOCK.window_state = 5")
at(s, x, y, 2); gone = ev(s, "MOCK.ST.radial == nil")
s.lua.execute("MOCK.window_state = nil")
at(s, x, y, 0)
check("the radial menu: closed when the window loses the focus, nothing done", open_ and gone and not ev(s, "MOCK.undo"), (open_, gone, ev(s, "MOCK.undo")))

# 6. the scrollbars: the one down the side dragged (the pages follow, nothing selected or undone), one's track pressed
s = session()
s.lua.execute("MOCK.PV.act('page_setup')"); s.keys(27); s.idle(2)
at(s, 1093, 200, 0); at(s, 1093, 200, 1); y0 = scroll()
at(s, 1093, 230, 1); y1 = scroll(); at(s, 1093, 260, 1); y2 = scroll()
kind = ev(s, "MOCK.ST.mouse_down and MOCK.ST.mouse_down.kind")
at(s, 1093, 260, 0); s.idle(2)
check("the scrollbar down the side: held, the pages follow, left there", kind == "scrollbar_y" and y0 < y1 < y2 == scroll(), (kind, y0, y1, y2, scroll()))
across = lambda: ev(s, "MOCK.ST.scroll_x")
x0 = across(); at(s, 1070, 493, 1); x1 = across(); at(s, 1070, 493, 0)
check("...the one across: its track pressed, the pages there", x1 > x0 and scroll() == y2, (x0, x1))
check("...no edit made, nothing selected", not ev(s, "MOCK.undo") and ev(s, "MOCK.ST.mouse_down") is None)

print("FAILS:", fails)
sys.exit(1 if fails else 0)
