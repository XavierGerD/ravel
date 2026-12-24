"""The editor's window (docs/HOSTS.md, phase 5 step 2; ScoreView_Window, hosts/reaper/score_view/src/editor_window.rs, faked
by the fake REAPER: MOCK.native_view), driven by the editor (core/score_ffi/src/app.rs): opened as it was
(docked or floating, from the saved state); each frame its size and scale taken on; docked and floated;
its close ends the editor, which saves its state; everything drawn in it by the view; its mouse, its keys,
its menus, the dialogs and the clipboard."""
import sys
import zlib

from test_editing import Session
from test_frontend import run
from luaenv import to_py

fails = 0


def check(label, ok, detail=""):
    global fails
    fails += not ok
    print(("PASS " if ok else "FAIL ") + label + (f"  ({detail})" if detail else ""))


LONG = """
local Q = 960
local notes, t = {}, 0
for i = 1, 96 do notes[#notes + 1] = { t, t + Q, 60 + (i * 5) % 12, false }; t = t + Q end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 48, notes = notes } } } }, { 1 })
MOCK.ext["ScoreEditor/page"] = "1"; MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
DOCKED = 'MOCK.ext["ScoreEditor/window"] = "513 40 60 1100 420"\n'
FLOATING = 'MOCK.ext["ScoreEditor/window"] = "512 40 60 1000 450"\n'
CAPTURE = """for i = 1, 255 do
 local n, v = debug.getupvalue(MOCK.deferred, i)
 if not n then break end
 if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end
end"""


def main():
    # ---- docked: opened as the saved state says ----
    lua, mock, err = run(LONG + DOCKED + "gfx.w, gfx.h = 900, 500\n", frames=12)
    check("runs without errors", err is None, err)
    own = to_py(lua.eval("MOCK.own")) or {}
    check("the window opened once, titled Score Editor", own.get("opened") == 1 and own.get("title") == "Score Editor",
          (own.get("opened"), own.get("title")))
    check("opened docked as saved (513: docker 2), with the floating place and inside",
          (own.get("dock"), own.get("x"), own.get("y"), own.get("fw"), own.get("fh")) == (513, 40, 60, 1100, 420),
          (own.get("dock"), own.get("x"), own.get("y"), own.get("fw"), own.get("fh")))
    nv = to_py(lua.eval("MOCK.nv")) or {}
    check("the pages drawn by the view (a scene of pages, lines sent)",
          (nv.get("scene") or "").startswith("G ") and len(nv.get("sent") or []) > 0, len(nv.get("sent") or []))
    check("the score's place: the window but the toolbar and the palette", nv.get("rect") == [80, 94, 820, 406], nv.get("rect"))
    saved = lua.eval('MOCK.ext["ScoreEditor/window"]')
    check("its state saved as it ended (docked, the floating place kept)", saved == "513 40 60 1100 420", saved)

    # ---- the scale taken on: everything half as large again ----
    lua, mock, err = run(LONG + DOCKED + "gfx.w, gfx.h = 900, 500; MOCK.own_scale = 1.5\n", frames=10)
    check("scale 1.5: the score's place takes it on", to_py(lua.eval("MOCK.nv.rect")) == [120, 141, 780, 359], to_py(lua.eval("MOCK.nv.rect")))

    # ---- where it first opens: nothing saved, or a place off every screen: docked, a place that fits kept for floating ----
    for label, saved in (("nothing saved", ""), ("saved off every screen", 'MOCK.ext["ScoreEditor/window"] = "0 9000 9000 1000 450"\n')):
        lua, mock, err = run(LONG + saved, frames=4)
        own = to_py(lua.eval("MOCK.own")) or {}
        check(f"{label}: opened on the screen", err is None and 0 <= own.get("x", -1) < 1920 and 0 <= own.get("y", -1) < 1040 and own.get("fw", 0) >= 400,
              (err, own))

    # ---- docked and floated by its button ----
    s = Session(LONG + DOCKED)
    s.idle(3)
    s.lua.execute(CAPTURE)
    s.lua.execute('MOCK.ribbon("dock")')
    s.idle(2)
    check("Undock: the window told to float", (s.lua.eval("MOCK.own.dock"), s.lua.eval("MOCK.own.docks")) == (512, 1), (s.lua.eval("MOCK.own.dock"), s.lua.eval("MOCK.own.docks")))
    check("...saved so", s.lua.eval('MOCK.ext["ScoreEditor/window"]') == "512 40 60 1100 420", s.lua.eval('MOCK.ext["ScoreEditor/window"]'))

    # ---- floating; resized; closed by the user ----
    s = Session(LONG + FLOATING + "MOCK.native_view(); gfx.w, gfx.h = 1000, 450\n")
    s.idle(3)
    own = to_py(s.lua.eval("MOCK.own")) or {}
    check("floating: opened floating (512: docker 2 last), at its place", (own.get("dock"), own.get("x"), own.get("y"), own.get("fw")) == (512, 40, 60, 1000),
          (own.get("dock"), own.get("x"), own.get("y"), own.get("fw")))
    s.lua.execute(CAPTURE)
    r0 = to_py(s.lua.eval("MOCK.nv.rect"))
    s.lua.execute("gfx.w, gfx.h = 1200, 600; MOCK.own.fw, MOCK.own.fh, MOCK.own.x = 1200, 600, 80")
    s.idle(2)
    r1 = to_py(s.lua.eval("MOCK.nv.rect"))
    check("resized: the score's place follows it (200 wider, 150 taller)",
          r1 and r0 and r1[:2] == r0[:2] and (r1[2] - r0[2], r1[3] - r0[3]) == (200, 150), (r0, r1))
    s.lua.execute("MOCK.own_close()")
    s.frame()
    check("closed by the user: the editor ends (no next frame)", s.mock.deferred is None)
    s.mock.atexit()
    own = to_py(s.lua.eval("MOCK.own")) or {}
    check("closed by the user: not closed again", own.get("closed_by") == "user", own.get("closed_by"))
    check("closed by the user: the view taken away", (to_py(s.lua.eval("MOCK.nv.calls")) or {}).get("Detach", 0) >= 1)
    saved = s.lua.eval('MOCK.ext["ScoreEditor/window"]')
    check("closed by the user: its last state saved (floating, moved and resized)", saved == "512 80 60 1200 600", saved)

    # ---- the editor ending closes it ----
    s = Session(LONG + DOCKED + "MOCK.native_view()\n")
    s.idle(3)
    s.mock.atexit()
    own = to_py(s.lua.eval("MOCK.own")) or {}
    check("the editor's end closes the window", own.get("open") is False and own.get("closed_by") == "editor", (own.get("open"), own.get("closed_by")))

    # ---- chunk 2: everything drawn in it, by the view, which covers it ----
    def sections(text):
        out, cur = {}, None
        for line in (text or "").splitlines():
            if line == "W" or line.startswith("P "):
                cur = line.split()[0]
                out.setdefault(cur, [])
            elif cur:
                out[cur].append(line)
        return out

    def texts(lines):
        res = set()
        for l in lines:
            p = l.split()
            if p and p[0] in ("T", "E") and len(p) >= 8:
                res.add(bytes.fromhex(p[7]).decode("utf-8", "replace"))
        return res

    def ops(lines, tag):
        return [l.split() for l in lines if l.startswith(tag + " ")]

    lua, mock, err = run(LONG + FLOATING + "MOCK.native_view(); gfx.w, gfx.h = 900, 500\n", frames=12)
    nv = to_py(lua.eval("MOCK.nv")) or {}
    sec = sections(nv.get("overlay"))
    w = sec.get("W", [])
    check("chunk 2: the window's drawing sent (the overlay's W, last: over what goes over the pages)",
          err is None and len(w) > 50 and list(sec)[-1] == "W", (err, list(sec), len(w)))
    music = [o for o in ops(w, "E") if o[1] == "Leland"]
    check("chunk 2: the palette's glyphs in the music font", len(music) >= 20, len(music))
    # (a line up or across along its pixels' centres: the rounded boxes' sides; else between two rows)
    def between(o):
        x1, y1, x2, y2 = (float(v) for v in o[1:5])
        return (x1 == x2 and x1 % 1 != 0.5) or (y1 == y2 and y1 % 1 != 0.5)
    off = [o for o in ops(w, "L") if between(o)]
    check("chunk 2: lines up or across on whole pixels (rects, or through the pixels' centres), none between two",
          not off and len(ops(w, "R")) > 20, off[:3])
    calls = nv.get("calls") or {}
    check("chunk 2: the view attached at every frame, the drawing sent only when it changes",
          calls.get("Attach", 0) >= 12 and 1 <= calls.get("SetOverlay", 0) <= 3, (calls.get("Attach"), calls.get("SetOverlay")))
    check("chunk 2: floating, its Dock button says Dock", "Dock" in texts(w) and "Undock" not in texts(w))
    lua, mock, err = run(LONG + DOCKED + "MOCK.native_view(); gfx.w, gfx.h = 900, 500\n", frames=8)
    w = sections(to_py(lua.eval("MOCK.nv.overlay"))).get("W", [])
    check("chunk 2: docked, its Dock button says Undock", "Undock" in texts(w), sorted(texts(w))[:8])
    check("chunk 2, the ribbon: its tabs and buttons in the window's drawing", {"View", "Score", "Layout", "Filter", "Undock"} <= texts(w), sorted(texts(w))[:12])
    # (no score: the message on the paper, the score hidden)
    EMPTY = 'MOCK.setup({}, {}); MOCK.ext["ScoreEditor/page"] = "1"\n'
    lua, mock, err = run(EMPTY + FLOATING + "MOCK.native_view(); gfx.w, gfx.h = 900, 500\n", frames=8)
    nv = to_py(lua.eval("MOCK.nv")) or {}
    w = sections(nv.get("overlay")).get("W", [])
    check("chunk 2, no score: the message drawn in the window, over the paper (the whole window)",
          err is None and any(t.startswith("No instrument tracks yet") for t in texts(w)) and ["R", "0.000", "0.000", "900.000", "500.000"] in ops(w, "R"),
          (err, w[:3]))
    check("chunk 2, no score: no pages sent, the score given no place", not nv.get("scene") and nv.get("rect") == [0, 0, 0, 0], (nv.get("rect"),))
    # ---- chunk 3: the mouse ----
    # what the mouse does (notes clicked, Shift and Ctrl+clicked, dragged; a band; a bar and a passage; the
    # gutter; the wheel, Ctrl+wheel, across; the middle button's and Alt's drags; a note's menu; the radial
    # menu's choice): the project, the editor and the undo points as they were with the editor's script
    # (recorded 2026-12-23 from the last build that had one)
    TWO = """
local function line(p) local o = {} for b = 0, 15 do o[#o + 1] = { b * 960, b * 960 + 960, p + b % 5, false } end return o end
MOCK.setup({
  { name = "Flute", items = { { pos = 0, len = 8, notes = line(72) } } },
  { name = "Cello", items = { { pos = 0, len = 8, notes = line(48) } } },
}, {})
MOCK.ext["ScoreEditor/page"] = "1"; MOCK.ext["ScoreEditor/no_smooth"] = "1"
MOCK.native_view()
"""
    HELP = CAPTURE + """
local Q, SEL = require("score_query"), require("score_sel")
function MOCK.note_xy(si, k)
  local h = Q.notes(MOCK.ST.layout, { ids = true, staff = si })[k]
  return require("score_where").screen_of((h.x1 + h.x2) / 2, (h.y1 + h.y2) / 2)
end
function MOCK.between_xy(si, k)
  local hs = Q.notes(MOCK.ST.layout, { ids = true, staff = si })
  local x = ((hs[k].x1 + hs[k].x2) / 2 + (hs[k + 1].x1 + hs[k + 1].x2) / 2) / 2
  return require("score_where").screen_of(x, MOCK.ST.layout.staves[si].top + 1)
end
function MOCK.digest()
  local out = {}
  for i, tr in ipairs(MOCK.tracks) do
    for j, it in ipairs(tr.items) do
      local ns = {}
      for _, n in ipairs(it.notes) do
        local f = {}
        for q = 1, #n do f[q] = tostring(n[q]) end
        ns[#ns + 1] = table.concat(f, ",")
      end
      local tk = {}
      for k, v in pairs(it.take and it.take.ext or {}) do tk[#tk + 1] = k .. "=" .. tostring(v) end
      table.sort(tk)
      out[#out + 1] = i .. " item " .. j .. " " .. table.concat(ns, " ") .. " | " .. table.concat(tk, ";")
    end
  end
  return table.concat(out, "\\n")
end
function MOCK.editor()
  local st, PV = MOCK.ST, MOCK.PV
  local b = st.sel_bars
  return string.format("input %s sel %d bars %s mark %s pitch %s sp %.4f x %.4f y %.4f radial %s",
    tostring(st.input), #SEL.selected(MOCK.shown()), b and (b.a.bar .. "-" .. b.b.bar) or "-",
    st.sel_mark and st.sel_mark.kind or "-", tostring(st.last_pitch), st.sp, st.scroll_x, st.scroll_y, tostring(st.radial ~= nil))
end
"""
    AIM = """
local r = assert(MOCK.radial(), "radial menu did not open")
for i, g in ipairs(r.pages[1]) do
  if g.id == "Dynamic" then
    local a = g.angle
    gfx.mouse_x, gfx.mouse_y = r.x + ((r.inner + r.middle) / 2) * math.cos(a), r.y + ((r.inner + r.middle) / 2) * math.sin(a)
  end
end
"""
    PP = """
local r = MOCK.radial()
for i, e in ipairs(r.group.children) do
  if e.id == "pp" then
    local a = e.angle
    gfx.mouse_x, gfx.mouse_y = r.x + ((r.middle + r.outer) / 2) * math.cos(a), r.y + ((r.middle + r.outer) / 2) * math.sin(a)
  end
end
"""

    def xy(s, expr):
        return tuple(s.lua.eval(f"table.pack({expr})")[i] for i in (1, 2))

    def mouse_flow():
        s = Session(TWO + FLOATING + "gfx.w, gfx.h = 1100, 560\n")
        s.idle(3)
        s.lua.execute(HELP)
        trace = []

        def mark(what):
            s.idle()
            trace.append(what + ": " + s.lua.eval("MOCK.editor()"))

        def wheel(w, cap=0, h=0):
            s.frame(f"gfx.mouse_x, gfx.mouse_y = 400, 224; gfx.mouse_cap = {cap}; gfx.mouse_wheel = {w}; gfx.mouse_hwheel = {h}")
            s.frame("gfx.mouse_cap = 0")
            s.idle()

        s.click(xy(s, "MOCK.note_xy(1, 2)"))
        mark("click")
        s.click(xy(s, "MOCK.note_xy(1, 4)"), cap=9)
        mark("shift click")
        s.click(xy(s, "MOCK.note_xy(2, 3)"), cap=5)
        mark("ctrl click")
        a = xy(s, "MOCK.note_xy(1, 3)")
        s.drag(a, (a[0], a[1] - 14))
        mark("note dragged")
        a, b = xy(s, "MOCK.between_xy(2, 1)"), xy(s, "MOCK.between_xy(1, 3)")
        s.drag((a[0], a[1] + 30), (b[0], b[1] - 30))
        mark("band")
        s.click(xy(s, "MOCK.between_xy(1, 4)"))
        mark("bar")
        s.click(xy(s, "MOCK.between_xy(2, 5)"), cap=9)
        mark("passage")
        s.click((20, 200))
        mark("gutter")
        wheel(120)
        wheel(-240, cap=8)
        wheel(120, cap=4)
        wheel(0, h=120)
        mark("wheel")
        s.drag((500, 150), (440, 130), cap=64)
        s.drag((500, 150), (520, 170), cap=17)
        mark("pans")
        s.lua.execute('MOCK.menu_choice = "Articulation>Staccato"')
        p = xy(s, "MOCK.note_xy(1, 5)")
        s.frame(f"gfx.mouse_x, gfx.mouse_y = {p[0]:.2f}, {p[1]:.2f}; gfx.mouse_cap = 2")
        s.frame("gfx.mouse_cap = 0")
        s.lua.execute("MOCK.menu_choice = 0")
        mark("note menu")
        s.lua.execute("MOCK.ST.radial_menu = true")
        s.frame("gfx.mouse_x, gfx.mouse_y = MOCK.note_xy(2, 4); gfx.mouse_cap = 2")
        s.frame("local r = MOCK.radial(); gfx.mouse_x, gfx.mouse_y = r.x, r.y")
        for snippet in (AIM, AIM, PP, PP, "gfx.mouse_cap = 0"):
            s.frame(snippet)
        s.lua.execute("MOCK.ST.radial_menu = false")
        mark("radial")
        undo = s.lua.eval('table.concat(MOCK.undo, "; ")')
        return s, s.lua.eval("MOCK.digest()") + "\n" + "\n".join(trace), undo

    def as_kept(run, undo):
        """a flow's end: the project's checksum, each step's state, shortened, the undo points"""
        lines = run.split("\n")
        k = next(i for i, l in enumerate(lines) if ": input " in l)
        short = [l.replace("input false ", "").replace(" radial false", "").replace(" mark -", "").replace(".0000", "") for l in lines[k:]]
        return zlib.crc32("\n".join(lines[:k]).encode()), short, undo.replace("Score Editor: ", "")

    def differs(got, want):
        return [(a, b) for a, b in zip([got[0], got[2]] + got[1], [want[0], want[2]] + want[1]) if a != b]

    MOUSE = (3573096440, [
        "click: sel 1 bars - pitch 73.0 sp 9 x 38 y 0",
        "shift click: sel 3 bars - pitch 75.0 sp 9 x 38 y 0",
        "ctrl click: sel 4 bars - pitch 50.0 sp 9 x 38 y 0",
        "note dragged: sel 4 bars - pitch 79.0 sp 9 x 38 y 0",
        "band: sel 4 bars - pitch 79.0 sp 9 x 38 y 0",
        "bar: sel 4 bars 0-0 pitch 79.0 sp 9 x 38 y 0",
        "passage: sel 16 bars 0-1 pitch 79.0 sp 9 x 38 y 0",
        "gutter: sel 16 bars 0-1 pitch 79.0 sp 9 x 38 y 0",
        "wheel: sel 16 bars 0-1 pitch 79.0 sp 9.9000 x 208 y 11",
        "pans: sel 16 bars 0-1 pitch 79.0 sp 9.9000 x 248 y 11",
        "note menu: sel 16 bars 0-1 pitch 79.0 sp 9.9000 x 208 y 11",
        "radial: sel 16 bars 0-1 pitch 79.0 sp 9.9000 x 208 y 11",
    ], "move notes; note value; staccato; dynamic pp")
    _, trace, undo = mouse_flow()
    got = as_kept(trace, undo)
    check("chunk 3: the mouse does what it did", got == MOUSE, differs(got, MOUSE))

    # the window's wheel taken once
    s = Session(TWO + FLOATING + "gfx.w, gfx.h = 1100, 560\n")
    s.idle(3)
    s.lua.execute(HELP)
    y0 = s.lua.eval("MOCK.ST.scroll_y")
    s.lua.execute("MOCK.own_mouse = { x = 400, y = 160, cap = 0, wheel = -120 }")
    s.idle(1)
    y1 = s.lua.eval("MOCK.ST.scroll_y")
    s.idle(2)
    y2 = s.lua.eval("MOCK.ST.scroll_y")
    check("chunk 3: the window's wheel scrolls the score, once", y1 > y0 and y2 == y1, (y0, y1, y2))
    s.lua.execute("MOCK.own_mouse = nil")

    # Ctrl+wheel over a note of a page centred in a wide window (4 mm staves, as the user's): the
    # zoom that makes it wider than the view keeps the note under the mouse (the anchor found from
    # the centred page); while it fits, it stays centred
    WIDE = TWO.replace("b = 0, 15", "b = 0, 63").replace("len = 8", "len = 32") + \
        'MOCK.ext["ScoreEditor/staff_mm"] = "4"; MOCK.ext["ScoreEditor/space"] = "9.5589245313108"\n'
    s = Session(WIDE + FLOATING + "gfx.w, gfx.h = 2354, 1377\n")
    s.idle(3)
    s.lua.execute(HELP + """
function MOCK.near(x) local best, bd
  for k, h in ipairs(Q.notes(MOCK.ST.layout, { ids = true, staff = 1 })) do
    local nx, ny = require("score_where").screen_of((h.x1 + h.x2) / 2, (h.y1 + h.y2) / 2)
    if ny > 0 and ny < gfx.h and (not bd or math.abs(nx - x) < bd) then best, bd = k, math.abs(nx - x) end
  end return best end""")
    k = s.lua.eval("MOCK.near(gfx.w * 0.6)")
    x, y = xy(s, f"MOCK.note_xy(1, {k})")
    left0, sp0 = s.lua.eval("(require('score_where').origin())"), s.lua.eval("MOCK.ST.sp")
    s.frame(f"gfx.mouse_x, gfx.mouse_y = {x:.2f}, {y:.2f}; gfx.mouse_cap = 4; gfx.mouse_wheel = 240")
    s.frame("gfx.mouse_cap = 0")
    s.idle()
    x2, y2 = xy(s, f"MOCK.note_xy(1, {k})")
    check("chunk 3: Ctrl+wheel from a centred page to one wider than the view: the note kept under the mouse",
          s.lua.eval("MOCK.ST.sp") > sp0 * 1.15 and left0 > 100 and abs(x2 - x) <= 1 and abs(y2 - y) <= 1,
          (left0, sp0, s.lua.eval("MOCK.ST.sp"), (x, y), (x2, y2)))
    s.frame(f"gfx.mouse_x, gfx.mouse_y = {x2:.2f}, {y2:.2f}; gfx.mouse_cap = 4; gfx.mouse_wheel = -480")
    s.frame("gfx.mouse_cap = 0")
    s.idle()
    check("chunk 3: zoomed out until the page fits again: centred", s.lua.eval("MOCK.ST.scroll_x") == 0 and s.lua.eval("(require('score_where').origin())") > 100,
          (s.lua.eval("MOCK.ST.scroll_x"), s.lua.eval("(require('score_where').origin())")))

    # the radial menu kept while the window has the focus, closed once it hasn't
    s.lua.execute("MOCK.ST.radial_menu = true")
    s.frame("gfx.mouse_x, gfx.mouse_y = MOCK.note_xy(2, 4); gfx.mouse_cap = 2")
    s.idle(2)
    kept = s.lua.eval("MOCK.ST.radial ~= nil")
    s.lua.execute("MOCK.window_state = 5")
    s.idle(2)
    check("chunk 3: the radial menu kept with the focus in the window, closed when it goes", kept is True and s.lua.eval("MOCK.ST.radial") is None,
          (kept, s.lua.eval("MOCK.ST.radial ~= nil")))
    s.lua.execute("MOCK.window_state = nil; gfx.mouse_cap = 0")

    # ---- chunk 4: the keys ----
    # what the keys do, each a frame: as with the editor's script (recorded the same day)
    KEY_UP, KEY_RIGHT, KEY_DELETE = 30064, 1919379572, 6579564

    def keys_flow():
        s = Session(TWO + FLOATING + "gfx.w, gfx.h = 1100, 560\n")
        s.idle(3)
        s.lua.execute(HELP)
        trace = []

        def mark(what):
            s.idle()
            trace.append(what + ": " + s.lua.eval("MOCK.editor()"))

        s.click(xy(s, "MOCK.note_xy(1, 2)"))
        s.keys(KEY_UP)
        mark("up a step")
        s.keys(26, cap=4)
        mark("Ctrl+Z")
        s.keys(25, cap=4)
        mark("Ctrl+Y")
        s.keys(KEY_UP, cap=8)
        s.keys(KEY_UP, cap=4)
        mark("Shift+Up, Ctrl+Up")
        s.keys(KEY_RIGHT)
        mark("Right")
        s.keys(46)
        mark("a dot")
        s.click(xy(s, "MOCK.note_xy(2, 3)"))
        s.keys(KEY_DELETE)
        mark("Delete")
        s.keys(26, cap=4)
        s.keys(110, 99, 100, 101, 27)
        mark("note input: c d e, Esc")
        s.keys(43, 45, 45)
        mark("zoom")
        undo = s.lua.eval('table.concat(MOCK.undo, "; ")')
        return s, s.lua.eval("MOCK.digest()") + "\n" + "\n".join(trace), undo

    KEYS = (2346253686, [
        "up a step: sel 1 bars - pitch 73.0 sp 9 x 38 y 0",
        "Ctrl+Z: sel 1 bars - pitch 73.0 sp 9 x 38 y 0",
        "Ctrl+Y: sel 1 bars - pitch 73.0 sp 9 x 38 y 0",
        "Shift+Up, Ctrl+Up: sel 1 bars - pitch 73.0 sp 9 x 38 y 0",
        "Right: sel 1 bars - pitch 73.0 sp 9 x 38 y 0",
        "a dot: sel 1 bars - pitch 73.0 sp 9 x 38 y 0",
        "Delete: sel 0 bars - pitch 50.0 sp 9 x 38 y 0",
        "note input: c d e, Esc: sel 1 bars - pitch 51.0 sp 9 x 38 y 0",
        "zoom: sel 1 bars - pitch 51.0 sp 7.8261 x 0 y 0",
    ], "move notes; transpose; transpose; note value; delete notes; insert note; insert note; insert note")
    ks, trace, undo = keys_flow()
    got = as_kept(trace, undo)
    check("chunk 4: the keys do what they did", got == KEYS, differs(got, KEYS))

    # Ctrl+Alt+2 as the window gives it (the digit, Ctrl and Alt held): voice 2, again on another
    # note (each press its own: no press taken as the last one's); Alt+4: an eighth
    def undo_count(s):
        return s.lua.eval("#MOCK.undo")

    ks.click(xy(ks, "MOCK.note_xy(1, 6)"))
    n0 = undo_count(ks)
    ks.keys(50, cap=4 | 16)
    ks.click(xy(ks, "MOCK.note_xy(1, 8)"))
    ks.keys(50, cap=4 | 16)
    names = ks.lua.eval(f'table.concat(MOCK.undo, "; ", {n0 + 1})')
    check("chunk 4: Ctrl+Alt+2 twice (two notes): voice 2 each time", undo_count(ks) == n0 + 2 and names.count("voice 2") == 2, names)
    n0 = undo_count(ks)
    ks.keys(52, cap=16)
    check("chunk 4: Alt+4 (the window gives the digit): the note's value", undo_count(ks) == n0 + 1,
          ks.lua.eval(f'table.concat(MOCK.undo, "; ", {n0 + 1})'))

    # a dialog in the view (the core's: SCORE_CORE=1): Ctrl or Alt with a digit not typed into its
    # field , its characters as they come
    ks.lua.execute('MOCK.ext["ScoreEditor/port_view_dialogs"] = "1"; MOCK.PV.input("Test", { { "Value", "" } }, function() end)')
    ks.idle()
    ks.keys(55, cap=16)
    ks.keys(50, cap=4 | 16)
    ks.keys(64, cap=4 | 16)
    ks.keys(0x75000000 + 0x20AC)
    ks.keys(55)
    field_text = ks.lua.eval("MOCK.ST.dialog and MOCK.ST.dialog.fields[1].text")
    check("chunk 4: a dialog's field: Alt+7 and Ctrl+Alt+2 left out, AltGr's @, a euro sign, a 7 typed", field_text == "@€7",
          (field_text, ks.lua.eval("MOCK.ST.dialog ~= nil")))
    ks.keys(27)

    # ---- chunk 5: menus, dialogs, the clipboard and the messages ----
    # a note's menu, at the mouse
    def note_menu():
        s = Session(TWO + 'MOCK.ext["ScoreEditor/radial_menu"] = "0"\n'
                    + FLOATING + "gfx.w, gfx.h = 1100, 560\n")
        s.idle(3)
        s.lua.execute(HELP + '; MOCK.menu_log = {}; MOCK.menu_choice = "Articulation>Staccato"')
        p = xy(s, "MOCK.note_xy(1, 5)")
        s.frame(f"gfx.mouse_x, gfx.mouse_y = {p[0]:.2f}, {p[1]:.2f}; gfx.mouse_cap = 2")
        s.frame("gfx.mouse_cap = 0")
        s.lua.execute("MOCK.menu_choice = 0")
        s.idle()
        return s, p
    s, p = note_menu()
    log = to_py(s.lua.eval("MOCK.menu_log")) or []
    check("chunk 5: a note's menu at the mouse, picked", len(log) == 1 and abs(log[0]["x"] - p[0]) <= 1 and abs(log[0]["y"] - p[1]) <= 1
          and "staccato" in s.lua.eval('table.concat(MOCK.undo, "; ")'),
          (log, p, s.lua.eval('table.concat(MOCK.undo, "; ")')))

    # a dialog in the view: typed into, its field copied (Ctrl+A, Ctrl+C: the system
    # clipboard), Tab, pasted into the next (Ctrl+V), Enter: its values; a message and a question in
    # the banner answered with Enter
    s = Session(TWO + FLOATING + "gfx.w, gfx.h = 1100, 560\n")
    s.idle(3)
    s.lua.execute(HELP)
    s.lua.execute('MOCK.ext["ScoreEditor/port_view_dialogs"] = "1"; MOCK.clipboard = ""'
                  '; MOCK.PV.input("Probe", { { "Value", "4/4" }, { "Other", "x" } }, function(v) MOCK.got = v[1] .. "|" .. v[2] end)')
    s.idle()
    s.keys(97, 98, 99)
    s.keys(1, 3, cap=4)
    clip = s.lua.eval("MOCK.clipboard")
    s.keys(9)
    s.keys(22, cap=4)
    s.keys(13)
    check("chunk 5: a dialog in the own window: typed, copied (the clipboard), pasted into the next field, Enter",
          clip == "abc" and s.lua.eval("MOCK.got") == "abc|abc" and s.lua.eval("MOCK.ST.dialog") is None,
          (clip, s.lua.eval("MOCK.got"), s.lua.eval("MOCK.ST.dialog ~= nil")))
    s.lua.execute('MOCK.PV.input("Probe", { { "Value", "4/4" } }, function(v) MOCK.got = v[1] end)')
    s.idle()
    s.keys(56)
    ok_hit = next((h for h in to_py(s.lua.eval("MOCK.ST.dialog.hits")) or [] if h["id"] == "ok"), None)
    if ok_hit:
        s.click((ok_hit["x"] + ok_hit["w"] / 2, ok_hit["y"] + ok_hit["h"] / 2))
    check("chunk 5: ... its OK clicked", ok_hit is not None and s.lua.eval("MOCK.got") == "8" and s.lua.eval("MOCK.ST.dialog") is None,
          (ok_hit, s.lua.eval("MOCK.got")))
    s.lua.execute('MOCK.ext["ScoreEditor/port_banner_messages"] = "1"; MOCK.PV.say("A message")')
    s.idle()
    shown = s.lua.eval("(MOCK.ST.said and MOCK.ST.said.text)")
    s.keys(13)
    s.lua.execute('MOCK.PV.ask("A question?", "Do it", function() MOCK.asked = true end)')
    s.idle()
    s.keys(13)
    check("chunk 5: the banner's message closed with Enter, its question answered yes with Enter",
          shown == "A message" and s.lua.eval("MOCK.ST.said") is None and s.lua.eval("MOCK.asked") is True,
          (shown, s.lua.eval("MOCK.ST.said ~= nil"), s.lua.eval("MOCK.asked")))

    # ---- not opened: said, the editor over ----
    try:
        run(LONG + DOCKED + "MOCK.own_fail = true\n", frames=6)
        err = None
    except Exception as e:                                  # (the stand-in's error, in place of REAPER's box)
        err = str(e)
    check("the window not opened: said, no frames", "its window couldn't be made" in (err or ""), err)


main()
print(f"FAILS: {fails}")
sys.exit(1 if fails else 0)
