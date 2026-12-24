"""Clear formatting (page mode): the selected bars' layout by hand let go (the toolbar button, Layout,
a selected bar's menu): the breaks after them (line, page, Make into system's bars kept on a line,
Make into page's kept on a page), the room by hand on the lines holding them (Fit to page, Even
layout, drags) and their widths by hand; the rest of the score's kept. Each part runs in the native
view, on the core's pages (the tools are the core's alone: docs/HOSTS.md phase 6 step 23)."""
from test_editing import Session
from luaenv import to_py

CAPTURE = '''for i = 1, 255 do
 local n, v = debug.getupvalue(MOCK.deferred, i)
 if not n then break end
 if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end
end'''
# 30 bars: a quarter note at the head of each on the flute; the oboe rests after bar 1
SETUP = '''
local Q = 960
local fl = {}
for b = 0, 29 do fl[#fl + 1] = { b * 4 * Q, b * 4 * Q + Q, 72, false } end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 60, notes = fl } } },
             { name = "Oboe", items = { { pos = 0, len = 60, notes = { {0, 2 * Q, 67, false} } } } } }, {})
MOCK.ext["ScoreEditor/space"] = "5"; MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"
gfx.w, gfx.h = 1400, 1000
'''
CTRL_Z = 26


def session(native, extra=""):
    s = Session(SETUP + extra + ("MOCK.native_view()\n" if native else ""))
    s.idle(4)
    s.lua.execute(CAPTURE)
    return s


def breaks(s):
    return s.lua.eval('MOCK.projext["ScoreEditor/breaks"] or ""')


def systems(s):
    """the page's lines: (first bar, last bar, page), bars 1-based"""
    return [tuple(r) for r in to_py(s.lua.eval('''(function()
        local out = {}
        for _, sy in ipairs(MOCK.ST.pages.systems) do out[#out + 1] = { sy.m1, sy.m2, sy.page } end
        return out end)()''')) or []]


def point(s, m, si, fx=0.8, dy=3.5):
    """the screen point of bar m (0-based) on staff si, fx of the way across it, dy spaces under
    the staff's top line (the bottom space: clear of the oboe's whole rests)"""
    return tuple(to_py(s.lua.eval(f'''(function()
        local st, PV = MOCK.ST, MOCK.PV
        for _, sy in ipairs(st.pages.systems) do
          if {m + 1} >= sy.m1 and {m + 1} <= sy.m2 then
            local _, _, _, _, ox, oy = require("score_where").system_rect(sy)
            local ml = st.layout.measures[{m + 1}]
            return {{ ox + (ml.x + ml.w * {fx}) * st.sp, oy + (st.layout.staves[{si}].top + {dy}) * st.sp }}
          end
        end end)()''')))


def menu_items(menu):
    """the clickable items of a menu string, numbered as REAPER numbers them: (number, label, checked, grayed)"""
    out, n = [], 0
    for part in menu.split("|"):
        if part == "" or part.startswith(">"):
            continue
        n += 1
        flags = part[:len(part) - len(part.lstrip("<!#"))]
        out.append((n, part.lstrip("<!#"), "!" in flags, "#" in flags))
    return out


def rclick(s, xy, choice=0):
    s.lua.execute(f"MOCK.menu_choice = {choice}")
    s.frame(f"gfx.mouse_x, gfx.mouse_y = {xy[0]:.2f}, {xy[1]:.2f}; gfx.mouse_cap = 2")
    s.frame("gfx.mouse_cap = 0")
    s.idle()
    return s.mock.last_menu or ""


def last_undo(s):
    return (to_py(s.mock.undo) or [""])[-1]

# 30 bars; by hand: line breaks after bars 4, 8 and 23 (1-based), bars 10-12 kept on a line, a page
# break after bar 14 and bar 15 kept on its page with bar 16; room above the lines starting at bars 5,
# 9 and 24, and over the oboe on bar 5's line; bars 6, 8 and 26 wider
BREAKS = "3:line 7:line 9:keep 10:keep 11:line 13:page 14:hold 22:line"
GAPS = "4:line=3;4:{guid-2}:0=2;8:line=1.5;23:line=2.5;"
WIDTHS = "20:1.3;28:1.5;100:1.4"
STATE = (f'MOCK.projext["ScoreEditor/breaks"] = "{BREAKS}"\n'
         f'MOCK.projext["ScoreEditor/line_gaps"] = "{GAPS}"\n'
         f'MOCK.projext["ScoreEditor/bar_widths"] = "{WIDTHS}"\n')


def ext(s, key):
    return s.lua.eval(f'MOCK.projext["ScoreEditor/{key}"] or ""')


def parts(s, key, sep):
    return set(p for p in ext(s, key).split(sep) if p)


def button(s, ident):
    """the screen centre of a toolbar button"""
    b = to_py(s.lua.eval(f'{{ require("score_where").button("{ident}") }}'))
    assert b, f"no {ident} button"
    return tuple(b)


def lines(s):
    """the lines: (first bar, last bar, page, y), bars 1-based"""
    return [tuple(round(v, 3) for v in r) for r in to_py(s.lua.eval('''(function()
        local out = {}
        for _, sy in ipairs(MOCK.ST.pages.systems) do out[#out + 1] = { sy.m1, sy.m2, sy.page, sy.y } end
        return out end)()''')) or []]


def clear_item(menu):
    return next((it for it in menu_items(menu) if it[1].startswith("Clear formatting")), None)


for native in (True,):                  # (the core's layout: the tools' only, docs/HOSTS.md phase 6 step 23)
    view = "native view" if native else "Lua view"
    s = session(native, STATE)
    before = systems(s)
    starts = {sy[0] for sy in before}
    assert {5, 9, 13, 15, 24} <= starts, before
    # bars 6-14 selected (a click on bar 6, Shift+click on bar 14), then the toolbar's Clear formatting
    s.click(point(s, 5, 2))
    s.click(point(s, 13, 2), cap=9)
    assert to_py(s.lua.eval("{ MOCK.ST.sel_bars.a.bar, MOCK.ST.sel_bars.b.bar }")) == [5, 13]
    undos = len(to_py(s.mock.undo) or [])
    s.click(button(s, "clear_format"))
    # the breaks after bars 6-14 gone; before them (after bar 4) and after them kept
    assert set(breaks(s).split()) == {"3:line", "14:hold", "22:line"}, breaks(s)
    # the room by hand on the lines holding bars 6-14 (starting at bars 5, 9, 13) gone; bar 24's kept
    assert parts(s, "line_gaps", ";") == {"23:line=2.5"}, ext(s, "line_gaps")
    # bars 6 and 8 as the score spaces them; bar 26 still wider
    assert parts(s, "bar_widths", ";") == {"100:1.4"}, ext(s, "bar_widths")
    assert last_undo(s) == "Score Editor: clear formatting" and len(to_py(s.mock.undo)) == undos + 1, to_py(s.mock.undo)
    # the lines as a score with only what's left set by hand lays them out
    want = session(native, STATE.replace(BREAKS, "3:line 14:hold 22:line").replace(GAPS, "23:line=2.5;")
                   .replace(WIDTHS, "100:1.4"))
    assert lines(s) == lines(want), (lines(s), lines(want))
    assert 5 in {sy[0] for sy in systems(s)} and not {9, 13, 15} & {sy[0] for sy in systems(s)}, systems(s)
    print(f"PASS {view}: bars 6-14 selected, toolbar > Clear formatting: their breaks, the room by hand on "
          "their lines and their widths gone (the rest kept), one undo point")

    # Ctrl+Z: all of it back
    s.keys(CTRL_Z)
    assert set(breaks(s).split()) == set(BREAKS.split()), breaks(s)
    assert parts(s, "line_gaps", ";") == set(p for p in GAPS.split(";") if p), ext(s, "line_gaps")
    assert parts(s, "bar_widths", ";") == set(WIDTHS.split(";")), ext(s, "bar_widths")
    assert [sy[:3] for sy in systems(s)] == [sy[:3] for sy in before], (systems(s), before)
    print(f"PASS {view}: Ctrl+Z brings the breaks, room and widths back")

    # a selected bar's menu: Clear formatting for the selection; Layout's the same
    menu = rclick(s, point(s, 8, 2))
    item = clear_item(menu)
    assert item and item[1] == "Clear formatting (bars 6-14)" and not item[3], (item, menu)
    s.lua.execute("MOCK.menu_choice = 0")
    s.frame("MOCK.ribbon('layout')")
    layout_item = clear_item(s.mock.last_menu or "")
    assert layout_item and layout_item[1] == "Clear formatting (bars 6-14)" and not layout_item[3], layout_item
    rclick(s, point(s, 8, 2), item[0])
    assert set(breaks(s).split()) == {"3:line", "14:hold", "22:line"}, breaks(s)
    assert last_undo(s) == "Score Editor: clear formatting", last_undo(s)
    # again: nothing left to clear there, no undo point
    undos = len(to_py(s.mock.undo))
    s.click(button(s, "clear_format"))
    assert len(to_py(s.mock.undo)) == undos and "nothing set by hand on bars 6-14" in s.lua.eval("MOCK.ST.notice and MOCK.ST.notice.text or ''")
    print(f"PASS {view}: a selected bar's menu and Layout > Clear formatting (bars 6-14); "
          "chosen again with nothing to clear: a notice, no undo point")

    # no selection: the button does nothing, greyed out as Layout's item
    s = session(native, STATE)
    s.click(button(s, "clear_format"))
    assert set(breaks(s).split()) == set(BREAKS.split()), breaks(s)
    s.lua.execute("MOCK.menu_choice = 0")
    s.frame("MOCK.ribbon('layout')")
    item = clear_item(s.mock.last_menu or "")
    assert item and item[3], item
    print(f"PASS {view}: no selection: the button greyed out, nothing done, as Layout's item")

    # a system made by hand (Make into system), its bars cleared: they flow again, the line break before kept
    s = session(native)
    plain = systems(s)
    s.frame("MOCK.PV.act('make_system', { m1 = 2, m2 = 15 })")
    s.idle()
    s.click(point(s, 2, 2))
    s.click(point(s, 15, 2), cap=9)
    s.click(button(s, "clear_format"))
    assert breaks(s) == "1:line", breaks(s)
    got = systems(s)
    assert got[0][:2] == (1, 2) and got[1][0] == 3 and len(got) <= len(plain) + 1, (got, plain)
    print(f"PASS {view}: bars made into a system, cleared: their lines as they come (the break before them kept)")

print("PASS all: Clear formatting")
