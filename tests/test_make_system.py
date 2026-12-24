"""Make into system / Make into page (page mode): the selected bars forced onto one line, or one page,
of their own, from a bar's right-click menu (and Layout). Each part runs in the native view, on the
core's pages (the tools are the core's alone: docs/HOSTS.md phase 6 step 23)."""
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
    """the page's lines: (first bar, last bar, page, width laid out, room), bars 1-based"""
    return [tuple(r) for r in to_py(s.lua.eval('''(function()
        local out = {}
        for _, sy in ipairs(MOCK.ST.pages.systems) do
          out[#out + 1] = { sy.m1, sy.m2, sy.page, sy.xb - sy.xa, sy.room }
        end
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


def make_item(menu):
    return next((it for it in menu_items(menu) if it[1].startswith("Make into system")), None)


def last_undo(s):
    return (to_py(s.mock.undo) or [""])[-1]


for native in (True,):                  # (the core's layout: the tools' only, docs/HOSTS.md phase 6 step 23)
    view = "native view" if native else "Lua view"
    s = session(native)
    plain = systems(s)
    assert len(plain) >= 4 and plain[0][1] < 16, plain
    # bars 3-16 selected on the oboe (a click on bar 3, Shift+click on bar 16): more than a line holds
    s.click(point(s, 2, 2))
    s.click(point(s, 15, 2), cap=9)
    sel = to_py(s.lua.eval("{ MOCK.ST.sel_bars.a.bar, MOCK.ST.sel_bars.b.bar }"))
    assert sel == [2, 15], sel
    # the right-click menu on a selected bar: Make into system for the selection, unchecked
    menu = rclick(s, point(s, 4, 2))
    item = make_item(menu)
    assert item and item[1] == "Make into system (bars 3-16)" and not item[2] and not item[3], (item, menu)
    rclick(s, point(s, 4, 2), item[0])
    want = "1:line " + " ".join(f"{b}:keep" for b in range(2, 15)) + " 15:line"
    assert breaks(s) == " ".join(sorted(want.split())), breaks(s)
    assert last_undo(s) == "Score Editor: make into system", last_undo(s)
    made = systems(s)
    line = next((sy for sy in made if sy[0] == 3), None)
    assert line and line[1] == 16, made
    assert abs(line[3] - line[4]) < 0.01, ("the bars made narrower to fit the line", line)
    assert made[0][:2] == (1, 2) and any(sy[0] == 17 for sy in made), made
    # made narrower: each bar's note and rests (beats 1, 2, 3) still in order, inside their bar
    squeezed = to_py(s.lua.eval('''(function()
        local Q, out, lay = require("score_query"), {}, MOCK.ST.layout
        for mi = 3, 16 do
          local ml, prev = lay.measures[mi], -math.huge
          for beat = 0, 2 do
            local x = Q.x_at(lay, ((mi - 1) * 4 + beat) * 960)
            if x <= prev + 0.5 or x < ml.x or x > ml.x + ml.w then out[#out + 1] = mi end
            prev = x
          end
        end
        return out end)()'''))
    assert not squeezed, ("notes out of their bars or out of order", squeezed)
    print(f"PASS {view}: bars 3-16 selected, right-click > Make into system: one line of their own, made narrower "
          f"to fit it ({line[3]:.1f} of {line[4]:.1f} spaces), one undo point")

    # the menu again: checked; chosen again, the line let go (the lines as before), its own undo point
    menu = rclick(s, point(s, 4, 2))
    item = make_item(menu)
    assert item and item[2], (item, menu)
    rclick(s, point(s, 4, 2), item[0])
    assert breaks(s) == "", breaks(s)
    assert last_undo(s) == "Score Editor: unlock system", last_undo(s)
    assert [sy[:3] for sy in systems(s)] == [sy[:3] for sy in plain], (systems(s), plain)
    # Ctrl+Z: made into a system again
    s.keys(CTRL_Z)
    assert breaks(s) == " ".join(sorted(want.split())), breaks(s)
    assert any(sy[:2] == (3, 16) for sy in systems(s)), systems(s)
    print(f"PASS {view}: chosen again (checked): the bars flow as before; Ctrl+Z brings the system back")

    # a page break before the bars kept, a line break among them gone; Layout > Make into system
    s = session(native, 'MOCK.projext["ScoreEditor/breaks"] = "1:page 4:line"\n')
    s.click(point(s, 2, 2))
    s.click(point(s, 7, 2), cap=9)
    s.lua.execute("MOCK.menu_choice = 0")
    s.frame("MOCK.ribbon('layout')")
    item = make_item(s.mock.last_menu or "")
    assert item and item[1] == "Make into system (bars 3-8)" and not item[3], item
    s.lua.execute(f"MOCK.menu_choice = {item[0]}")
    s.frame("MOCK.ribbon('layout')")
    s.idle()
    assert breaks(s) == "1:page 2:keep 3:keep 4:keep 5:keep 6:keep 7:line", breaks(s)
    got = systems(s)
    line = next(sy for sy in got if sy[0] == 3)
    assert line[1] == 8 and line[2] == 2 and line[2] > got[0][2], got
    print(f"PASS {view}: Layout > Make into system: the page break before the bars kept (the line at the top of page 2), "
          "the line break among them gone")

    # no selection: the bar right-clicked on a line of its own; Layout's item greyed
    s = session(native)
    menu = rclick(s, point(s, 5, 2))
    item = make_item(menu)
    assert item and item[1] == "Make into system (bar 6)", (item, menu)
    rclick(s, point(s, 5, 2), item[0])
    assert breaks(s) == "4:line 5:line", breaks(s)
    assert any(sy[:2] == (6, 6) for sy in systems(s)), systems(s)
    s.lua.execute("MOCK.menu_choice = 0")
    s.frame("MOCK.ribbon('layout')")
    item = make_item(s.mock.last_menu or "")
    assert item and item[3], item
    # the last bar: no break after it; the first: none before it
    s = session(native)
    s.click(point(s, 0, 2))
    s.click(point(s, 3, 2), cap=9)
    rclick(s, point(s, 1, 2), make_item(rclick(s, point(s, 1, 2)))[0])
    assert breaks(s) == "0:keep 1:keep 2:keep 3:line", breaks(s)
    print(f"PASS {view}: no selection: the bar clicked on a line of its own; Layout's item greyed; "
          "no break before bar 1")


# Make into page: 60 bars (two pages and a bit, six lines a page: the staves 2.5 spaces further
# apart than they'd be, the lines 22.5 spaces tall)
LONG = (SETUP.replace("for b = 0, 29 do", "for b = 0, 59 do").replace("len = 60", "len = 120").replace("gfx.w, gfx.h = 1400, 1000", "gfx.w, gfx.h = 2000, 1000")
        + 'MOCK.ext["ScoreEditor/default_staff_gap"] = "2.5"\n')


def page_room(s):
    """a page's height for its lines and a line's height (spaces)"""
    return tuple(to_py(s.lua.eval('''(function()
        local page_h = (297 - 2 * 12) / (MOCK.ST.staff_mm / 4)   -- (spaces: pages.rs's metrics)
        return { page_h, MOCK.ST.layout.height } end)()''')))


def lines_on(s, page):
    """the lines on a page: (y, height) each, spaces (a line with its staves closer: its own height)"""
    return [tuple(r) for r in to_py(s.lua.eval(f'''(function()
        local out = {{}}
        for _, sy in ipairs(MOCK.ST.pages.systems) do
          if sy.page == {page} then out[#out + 1] = {{ sy.y, sy.h or MOCK.ST.layout.height }} end
        end
        return out end)()'''))]


def apart(lines):
    """no line over the one before"""
    return all(b[0] >= a[0] + a[1] - 1e-6 for a, b in zip(lines, lines[1:]))


def make_page_item(menu):
    return next((it for it in menu_items(menu) if it[1].startswith("Make into page")), None)


def holds(s):
    return sorted(int(t.split(":")[0]) for t in breaks(s).split() if t.endswith(":hold"))


for native in (True,):                  # (the core's layout: the tools' only, docs/HOSTS.md phase 6 step 23)
    view = "native view" if native else "Lua view"
    s = session(native, LONG)
    plain = systems(s)
    assert max(sy[2] for sy in plain) == 2 and plain[0][2] == 1, plain
    # bars 5-48 selected (a click on bar 5, Shift+click on bar 48): more lines than a page holds
    s.click(point(s, 4, 2))
    s.click(point(s, 47, 2), cap=9)
    assert to_py(s.lua.eval("{ MOCK.ST.sel_bars.a.bar, MOCK.ST.sel_bars.b.bar }")) == [4, 47]
    menu = rclick(s, point(s, 10, 2))
    item = make_page_item(menu)
    assert item and item[1] == "Make into page (bars 5-48)" and not item[2] and not item[3], (item, menu)
    assert [it[1] for it in menu_items(menu)].index(item[1]) == [it[1] for it in menu_items(menu)].index("Make into system (bars 5-48)") + 1, menu
    rclick(s, point(s, 10, 2), item[0])
    br = breaks(s).split()
    assert holds(s) == list(range(4, 47)) and "3:page" in br and "47:page" in br and len(br) == 45, breaks(s)
    assert last_undo(s) == "Score Editor: make into page", last_undo(s)
    made = systems(s)
    page_h, line_h = page_room(s)
    on = [sy for sy in made if 5 <= sy[0] <= 48]
    assert on[0][0] == 5 and on[-1][1] == 48 and len({sy[2] for sy in on}) == 1, made
    assert all(sy[2] < on[0][2] for sy in made if sy[1] < 5) and all(sy[2] > on[0][2] for sy in made if sy[0] > 48), made
    lines = lines_on(s, on[0][2])
    natural = len(on) * line_h + (len(on) - 1) * 1.5
    assert natural > page_h and lines[-1][0] + lines[-1][1] <= page_h + 1e-6 and lines[0][0] == 0, (lines, page_h, line_h)
    assert apart(lines), ("lines over each other", lines)
    print(f"PASS {view}: bars 5-48 selected, right-click > Make into page: one page of their own ({len(on)} lines, "
          f"{natural:.1f} spaces tall, closer together to fit its {page_h:.1f}, none over another), one undo point")

    # the menu again: checked; chosen again, the pages as before; Ctrl+Z: the page back
    menu = rclick(s, point(s, 10, 2))
    item = make_page_item(menu)
    assert item and item[2], (item, menu)
    rclick(s, point(s, 10, 2), item[0])
    assert breaks(s) == "" and last_undo(s) == "Score Editor: unlock page", (breaks(s), last_undo(s))
    assert [sy[:3] for sy in systems(s)] == [sy[:3] for sy in plain], (systems(s), plain)
    s.keys(CTRL_Z)
    assert holds(s) == list(range(4, 47)), breaks(s)
    print(f"PASS {view}: chosen again (checked): the pages as before; Ctrl+Z brings the page back")

    # a line break among the bars kept, a page break among them gone; Layout > Make into page;
    # a line made into a system inside it still kept together (its own breaks untouched)
    s = session(native, LONG + 'MOCK.projext["ScoreEditor/breaks"] = "9:line 20:page"\n')
    s.click(point(s, 4, 2))
    s.click(point(s, 30, 2), cap=9)
    s.lua.execute("MOCK.menu_choice = 0")
    s.frame("MOCK.ribbon('layout')")
    item = make_page_item(s.mock.last_menu or "")
    assert item and item[1] == "Make into page (bars 5-31)" and not item[3], item
    s.lua.execute(f"MOCK.menu_choice = {item[0]}")
    s.frame("MOCK.ribbon('layout')")
    s.idle()
    br = breaks(s).split()
    assert "9:line" in br and "20:page" not in br and "3:page" in br and "30:page" in br and holds(s) == list(range(4, 30)), breaks(s)
    got = systems(s)
    assert any(sy[0] == 11 for sy in got) and len({sy[2] for sy in got if 5 <= sy[0] <= 31}) == 1, got
    s.frame("MOCK.PV.act('make_system', { m1 = 11, m2 = 15 })")
    s.idle()
    assert "11:keep" in breaks(s).split() and holds(s) == list(range(4, 30)) and any(sy[:2] == (12, 16) for sy in systems(s)), breaks(s)
    print(f"PASS {view}: Layout > Make into page: a line break among the bars kept, a page break among them gone; "
          "Make into system inside it keeps the page")

# far too many lines for a page (four staves a line, every bar made into one page): the room between
# the lines gone, then each line's staves closer (a space apart at the least) instead of the lines
# overlapping
QUARTET = '''
local Q = 960
local function part(p) local out = {} for b = 0, 29 do out[#out + 1] = { b * 4 * Q, b * 4 * Q + Q, p, false } end return out end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 60, notes = part(76) } } },
             { name = "Oboe", items = { { pos = 0, len = 60, notes = part(69) } } },
             { name = "Clarinet", items = { { pos = 0, len = 60, notes = part(62) } } },
             { name = "Bassoon", items = { { pos = 0, len = 60, notes = part(48) } } } }, {})
MOCK.ext["ScoreEditor/space"] = "5"; MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"
gfx.w, gfx.h = 2000, 1000
'''
for native in (True,):                  # (the core's layout: the tools' only, docs/HOSTS.md phase 6 step 23)
    view = "native view" if native else "Lua view"
    s = Session(QUARTET + ("MOCK.native_view()\n" if native else ""))
    s.idle(4)
    s.lua.execute(CAPTURE)
    plain = systems(s)
    s.frame("MOCK.PV.act('make_page', { m1 = 0, m2 = 29 })")
    s.idle()
    got = systems(s)
    page_h, line_h = page_room(s)
    lines = lines_on(s, 1)
    assert max(sy[2] for sy in plain) >= 2 and {sy[2] for sy in got} == {1}, (plain, got)
    assert len(lines) * (line_h + 1.5) - 1.5 > page_h, ("not too many lines for the page", len(lines), line_h, page_h)
    assert apart(lines) and lines[-1][0] + lines[-1][1] <= page_h + 1e-6 and all(h < line_h for _, h in lines), (lines, page_h, line_h)
    # each line's staves as drawn (folded up by its bands): in order, a space apart at the least
    gaps = to_py(s.lua.eval('''(function()
        local st, out = MOCK.ST, {}
        for _, sy in ipairs(st.pages.systems) do
          local fold = require("score_where").line_fold(sy, st.layout)
          for i = 2, #st.layout.staves do
            local a = st.layout.staves[i - 1].top - (fold and fold.dy[i - 1] or 0)
            local b = st.layout.staves[i].top - (fold and fold.dy[i] or 0)
            out[#out + 1] = b - (a + 4)
          end
        end
        return out end)()'''))
    assert min(gaps) >= 1 - 1e-6, gaps
    print(f"PASS {view}: every bar made into one page ({len(lines)} lines of {line_h:.1f} spaces for its {page_h:.1f}): "
          f"the lines' staves closer ({min(gaps):.2f} spaces apart at the least), none over another")

# copied bars carry their holds (as their breaks)
s = session(False, LONG + 'MOCK.projext["ScoreEditor/breaks"] = "3:page 4:hold 5:hold 6:hold 7:page"\n')
s.frame('''local ED = require("score.editor")
ED.bars({ op = "select", staff = 1, bar = 4 }); ED.bars({ op = "bars", m1 = 4, m2 = 7 }); MOCK.PV.act("copy")
ED.bars({ op = "bars", m1 = 20, m2 = 23 }); MOCK.PV.act("paste")''')
assert holds(s) == [4, 5, 6, 20, 21, 22] and "23:page" in breaks(s).split(), breaks(s)
print("PASS copied bars carry their page holds with their breaks")

print("PASS all: Make into system, Make into page")
