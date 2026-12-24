"""Regression checks for the roadmap's new reports, in roadmap order."""
from pathlib import Path
from test_editing import Session, SETUP
from luaenv import to_py

CAPTURE = '''for i = 1, 255 do
 local n, v = debug.getupvalue(MOCK.deferred, i)
 if not n then break end
 if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end
end
-- staff si (of the bars selected) pressed at y in bar (0-based), dragged down by so many pixels, let go
function MOCK.drag_staff(si, bar, y, by)
 local st, PV = MOCK.ST, MOCK.PV
 require("score.editor").press({op = "press", facts = {x = 100, y = y, sx = st.scroll_x, sy = st.scroll_y, moved = false, kind = "band", cap = 1, gap = {si, bar}}})
 MOCK.mouse(1, 100, y + by)
 assert(st.mouse_down.kind == "staff_gap", "the staff isn't dragged")
 MOCK.mouse(1, 100, y + by)
 MOCK.mouse(0, 100, y + by)
end'''

# 182 (the Lua engine's L.system_marks; the core's: layout.rs's cargo test
# curly_brace_is_outside_section_bracket)

HIDDEN = '''
MOCK.setup({
 {name = "Flute", items = {{pos = 0, len = 8, notes = {}}}},
 {name = "Oboe", items = {{pos = 0, len = 8, notes = {{0, 960, 72, false}, {960, 1920, 74, false}}}}}
}, {})
MOCK.ext["ScoreEditor/page"] = "1"
MOCK.ext["ScoreEditor/no_smooth"] = "1"
MOCK.projext["ScoreEditor/hide_staves"] = "0:{guid-1}:0"
'''

for native in (False, True):
 s = Session(HIDDEN + ('MOCK.native_view()' if native else ''))
 s.idle()
 s.lua.execute(CAPTURE)
 s.frame('''
local st, PV = MOCK.ST, MOCK.PV
local sy = st.pages.systems[1]
assert(sy.hidden[1] and not sy.hidden[2])
local fold = require("score_where").line_fold(sy, st.layout)
assert(math.abs((st.layout.staves[2].top - fold.dy[2]) - st.layout.staves[1].top) < 0.01,
       "first visible staff should fold to the system's normal top")
local _, _, _, _, ox, oy = require("score_where").system_rect(sy)
MOCK.mx, MOCK.my = ox + st.layout.measures[1].first_x * st.sp + 10, oy + (st.layout.staves[2].top + 2 - fold.dy[2]) * st.sp
gfx.mouse_x, gfx.mouse_y = MOCK.mx, MOCK.my
MOCK.chars = {110}
''')
 s.frame('MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; MOCK.redraw()')
 if native:
  # Native overlay text is hex encoded; it must be in the window's own layer, clipped to no line.
  overlay = s.mock.nv.overlay or ''
  assert 'W\n' in overlay and ' 4234\n' in overlay.split('W\n')[-1], overlay[-1200:]
 else:
  hints = [o for o in to_py(s.mock.ops) if o['op'] == 'text' and o['s'] == 'B4']
  assert len(hints) == 1 and hints[0].get('dest', -1) == -1, hints
 print('PASS 183: input hint stays above folded systems; native:', native)

s = Session(SETUP + 'MOCK.tracks[1].ext["P_EXT:ScoreEditor.clefs"] = "960:bass;"')
s.idle()
s.lua.execute(CAPTURE)
# Create a clef as the editor writes it.
s.frame('require("score_reads").set_clef_change(MOCK.tracks[1], "clefs", 960, "bass"); MOCK.reread()')
s.idle()
a, b = to_py(s.lua.eval('''(function()
 local st = MOCK.ST
 local m
 for _, mk in ipairs(require("score_query").marks(st.layout, {kinds = {clef = true}})) do
  if mk.tick == 960 then m = mk end
 end
 assert(m, "missing clef change")
 local h
 for _, n in ipairs(require("score_query").notes(st.layout, {})) do if n.ev.tick == 2880 then h = n end end
 local PV = MOCK.PV                               -- (on the screen: the long view's or the pages')
 return {{require("score_where").screen_of((m.x1 + m.x2) / 2, (m.y1 + m.y2) / 2)},
         {require("score_where").screen_of((h.x1 + h.x2) / 2, (m.y1 + m.y2) / 2)}}
end)()'''))
s.drag(a, b)
changes = to_py(s.lua.eval('require("score_reads").clef_changes(MOCK.tracks[1], "clefs")'))
assert any(c['tick'] == 2880 and c['clef'] == 'bass' for c in changes), changes
assert not any(c['tick'] == 960 for c in changes), changes
assert to_py(s.mock.undo)[-1] == 'Score Editor: move clef change'
print('PASS 184: dragging a clef moves its change to the destination note')

s = Session(HIDDEN + "MOCK.native_view()")      # (the core's pages: the drag's room is the core's alone)
s.idle()
s.lua.execute(CAPTURE)
s.frame('''
local st, PV = MOCK.ST, MOCK.PV
local sy = st.pages.systems[1]
local fold = require("score_where").line_fold(sy, st.layout)
local staff = st.layout.staves[2]
local _, _, _, _, ox, oy = require("score_where").system_rect(sy)
local x = ox + (st.layout.measures[1].first_x + 2.5) * st.sp
local y = oy + (staff.top + 2 - fold.dy[2]) * st.sp
st.sel_bars = {a = {staff = 2, bar = 0}, b = {staff = 2, bar = 0}}
-- (pressed there: the staff it takes hold of)
MOCK.mouse(1, x, y)
assert(st.mouse_down.kind == "band", st.mouse_down.kind)
local gap = st.mouse_down.gap
assert(gap[1] == 2, "hidden staff captured the drag")
MOCK.drag_staff(2, gap[2], y, 20)
MOCK.staff_gap_key = "0:" .. require("score_reads").staff_id(staff.track, staff.grand_part)
local gaps = require("score_reads").line_gaps(0)
MOCK.system_gap, MOCK.staff_gap = gaps["0:line"], gaps[MOCK.staff_gap_key]
''')
assert s.mock.system_gap is None or s.mock.system_gap <= 0
assert s.mock.staff_gap > 0
s.idle(3)
moved_top = s.lua.eval('''(function()
 local st, PV = MOCK.ST, MOCK.PV
 local sy = st.pages.systems[1]
 local fold = require("score_where").line_fold(sy, st.layout)
 return st.layout.staves[2].top - fold.dy[2]
end)()''')
base_top = s.lua.eval('MOCK.ST.layout.staves[1].top')
assert moved_top > base_top + 0.5, (moved_top, base_top)
print('PASS 185: first visible hidden-top staff moves without creating a system gap')

HIDDEN_REFLOW = '''
local notes = {}
for bar = 0, 7 do notes[#notes + 1] = {bar * 3840, bar * 3840 + 960, 72, false} end
MOCK.setup({
 {name = "Piccolo", items = {{pos = 0, len = 32, notes = {}}}},
 {name = "Oboe", items = {{pos = 0, len = 32, notes = notes}}}
}, {})
MOCK.ext["ScoreEditor/page"] = "1"
MOCK.ext["ScoreEditor/no_smooth"] = "1"
MOCK.projext["ScoreEditor/breaks"] = "1:line 3:line 5:line"
'''

s = Session(HIDDEN_REFLOW + "MOCK.native_view()")   # (the core's pages: the tools are the core's alone)
s.idle(3)
s.lua.execute(CAPTURE)
s.frame('MOCK.PV.act("fit")')
s.idle(3)
s.lua.execute('''
function MOCK.system_gap(i)
 local st = MOCK.ST
 local a, b = st.pages.systems[i - 1], st.pages.systems[i]
 return b.y - (a.y + (a.h or st.layout.height))
end
''')
before_gap = s.lua.eval('MOCK.system_gap(2)')
assert before_gap > 4, before_gap
s.frame('''
local sy = MOCK.ST.pages.systems[2]
MOCK.PV.act("hide_staves", { m1 = sy.m1 - 1, m2 = sy.m2 - 1, staff = 1 })
''')
s.idle(3)
after_gap = s.lua.eval('MOCK.system_gap(2)')
hidden = s.lua.eval('MOCK.ST.pages.systems[2].hidden and MOCK.ST.pages.systems[2].hidden[1]')
assert hidden, 'top staff did not hide on the fitted line'
assert after_gap < 2.0 and after_gap < before_gap - 2.0, (before_gap, after_gap)
print('PASS hidden staves invalidate stale fitted system gaps')

s = Session(HIDDEN_REFLOW + "MOCK.native_view()")   # (the core's pages: the tools are the core's alone)
s.idle(3)
s.lua.execute(CAPTURE)
s.frame('''
local st, PV = MOCK.ST, MOCK.PV
local sy = st.pages.systems[2]
PV.act("hide_staves", { m1 = sy.m1 - 1, m2 = sy.m2 - 1, staff = 1 })
''')
s.idle(3)
s.frame('''
local st, PV = MOCK.ST, MOCK.PV
local sy = st.pages.systems[2]
assert(sy.hidden and sy.hidden[1] and not sy.hidden[2], "top staff was not hidden on the later system")
MOCK.drag_staff(2, sy.m1 - 1, 100, 80)
local staff = st.layout.staves[2]
MOCK.drag_gap_key = (sy.m1 - 1) .. ":" .. require("score_reads").staff_id(staff.track, staff.grand_part)
local gaps = require("score_reads").line_gaps(0)
MOCK.page_gap = gaps[(sy.m1 - 1) .. ":line"]
MOCK.drag_gap = gaps[MOCK.drag_gap_key]
''')
assert s.mock.page_gap is None or s.mock.page_gap <= 0, s.mock.page_gap
assert s.mock.drag_gap > 0, (s.mock.drag_gap_key, s.mock.drag_gap)
print('PASS hidden-top system drag edits the folded staff gap, not the page gap')

s = Session(HIDDEN_REFLOW + "MOCK.native_view()")   # (the core's pages: the tools are the core's alone)
s.idle(3)
s.lua.execute(CAPTURE)
s.frame('''
local st, PV = MOCK.ST, MOCK.PV
local sy = st.pages.systems[2]
PV.act("hide_staves", { m1 = sy.m1 - 1, m2 = sy.m2 - 1, staff = 1 })
''')
s.idle(3)
s.frame('MOCK.PV.act("fit")')
s.idle(3)
s.frame('''
local S = require("score_reads")
local st, PV = MOCK.ST, MOCK.PV
local sy = st.pages.systems[2]
local staff = st.layout.staves[2]
MOCK.fit_line_key = (sy.m1 - 1) .. ":line"
MOCK.fit_staff_key = (sy.m1 - 1) .. ":" .. S.staff_id(staff.track, staff.grand_part)
MOCK.fit_line_before = S.line_gaps(0)[MOCK.fit_line_key] or 0
MOCK.drag_staff(2, sy.m1 - 1, 100, -80)
local gaps = S.line_gaps(0)
MOCK.fit_line_after = gaps[MOCK.fit_line_key] or 0
MOCK.fit_staff_after = gaps[MOCK.fit_staff_key] or 0
''')
assert s.mock.fit_line_before > 0, s.mock.fit_line_before
assert s.mock.fit_line_after < s.mock.fit_line_before - 0.5, (s.mock.fit_line_before, s.mock.fit_line_after)
assert abs(s.mock.fit_staff_after) < 0.0001, s.mock.fit_staff_after
print('PASS hidden-top upward drag reduces a fitted page gap')

s = Session(HIDDEN_REFLOW + "MOCK.native_view()")   # (the core's pages: the tools are the core's alone)
s.idle(3)
s.lua.execute(CAPTURE)
s.frame('''
local S = require("score_reads")
local st = MOCK.ST
local a, b = st.pages.systems[1], st.pages.systems[2]
local hide = S.hide_staves(0)
for m = a.m1 - 1, a.m2 - 1 do hide[m .. ":{guid-1}:0"] = true end
S.set_hide_staves(0, hide)
S.set_line_gap(0, (b.m1 - 1) .. ":line", 14)
reaper.SetProjExtState(0, S.EXT, "hidden_line_offsets_repaired", "")
MOCK.legacy_gap_key = (b.m1 - 1) .. ":line"
MOCK.reread()
''')
s.idle(6)
legacy_gap = s.lua.eval('require("score_reads").line_gaps(0)[MOCK.legacy_gap_key]')
marker = s.lua.eval('select(2, reaper.GetProjExtState(0, "ScoreEditor", "hidden_line_offsets_repaired"))')
assert legacy_gap is None, legacy_gap
assert marker == '4', marker
print('PASS legacy hidden-staff system gaps are repaired on first open')


# Follow-up: every mouse point path must ignore the hidden top staff, including the
# uncollapsed header band above the first visible staff.
for native in (False, True):
 s = Session(HIDDEN + ('MOCK.native_view()' if native else ''))
 s.idle()
 s.lua.execute(CAPTURE)
 points = to_py(s.lua.eval('''(function()
  local st, PV = MOCK.ST, MOCK.PV
  local sy = st.pages.systems[1]
  local _, _, _, _, ox, oy = require("score_where").system_rect(sy)
  local out = {}
  for dy = -1, 5 do
   out[#out + 1] = {ox + (st.layout.measures[1].first_x + 2.5) * st.sp,
                    oy + (st.layout.staves[1].top + dy) * st.sp}
  end
  return out
 end)()'''))
 for xy in points:
  s.click(xy)
  assert not s.lua.eval('MOCK.ST.sel_bars and MOCK.ST.sel_bars.a.key == require("score_query").name_of(MOCK.tracks[1]) .. ":0"')
 print('PASS hidden staff cannot be selected by a click above the visible system; native:', native)

# Inspect a clef drag while the button is still held: layout moves, saved data stays unchanged.
s = Session(SETUP)
s.idle()
s.lua.execute(CAPTURE)
s.frame('require("score_reads").set_clef_change(MOCK.tracks[1], "clefs", 960, "bass"); MOCK.reread()')
s.idle()
a, b = to_py(s.lua.eval('''(function()
 local st = MOCK.ST
 local m
 for _, mk in ipairs(require("score_query").marks(st.layout, {kinds = {clef = true}})) do
  if mk.tick == 960 then m = mk end
 end
 local h
 for _, n in ipairs(require("score_query").notes(st.layout, {})) do if n.ev.tick == 2880 then h = n end end
 local PV = MOCK.PV                               -- (on the screen: the long view's or the pages')
 return {{require("score_where").screen_of((m.x1 + m.x2) / 2, (m.y1 + m.y2) / 2)},
         {require("score_where").screen_of((h.x1 + h.x2) / 2, (m.y1 + m.y2) / 2)}}
end)()'''))
s.frame(f'gfx.mouse_x, gfx.mouse_y = {a[0]}, {a[1]}; gfx.mouse_cap = 1')
s.frame(f'gfx.mouse_x, gfx.mouse_y = {b[0]}, {b[1]}')
s.idle()
preview = to_py(s.lua.eval('MOCK.ST.layout.staves[1].clef_changes'))
saved = to_py(s.lua.eval('require("score_reads").clef_changes(MOCK.tracks[1], "clefs")'))
assert any(c['tick'] == 2880 for c in preview), preview
assert [c['tick'] for c in saved] == [960], saved
assert s.lua.eval('require("score_query").clef_at(MOCK.ST.layout, 1, 1920)') == 'treble'
print('PASS clef and affected pitches update before mouse release, without writing the preview')
s.frame('gfx.mouse_cap = 0')
s.idle()
assert [c['tick'] for c in to_py(s.lua.eval('require("score_reads").clef_changes(MOCK.tracks[1], "clefs")'))] == [2880]
# Select the moved clef's bar by clicking empty staff between its noteheads.
xy = to_py(s.lua.eval('''(function()
 local st = MOCK.ST
 local x = require("score_query").x_at(st.layout, 2400)
 return {require("score_where").screen_of(x, st.layout.staves[1].top + 1)}
end)()'''))
s.click(xy)
assert s.lua.eval('MOCK.ST.sel_bars ~= nil'), 'bar was not selected'
before = len(s.mock.undo)
s.keys(6579564)
assert not to_py(s.lua.eval('require("score_reads").clef_changes(MOCK.tracks[1], "clefs")'))
assert len(s.mock.undo) == before + 1
print('PASS deleting selected bar removes its moved clef in the same undo step')

for native in (False, True):
 # (the Lua's layout, its hits read here, on the native view too: without the core, as the native
 # view was before the core laid out its pages; the Lua engine's, gone with it)
 import os
 was = os.environ.get("SCORE_CORE")
 os.environ["SCORE_CORE"] = "0"
 s = Session(HIDDEN + ('MOCK.native_view()' if native else ''))
 os.environ["SCORE_CORE"] = was or ""
 s.idle()
 s.lua.execute(CAPTURE)
 s.lua.execute('''
 local st, PV = MOCK.ST, MOCK.PV
 local sy = st.pages.systems[1]
 local fold = require("score_where").line_fold(sy, st.layout)
 local _, _, _, _, ox, oy = require("score_where").system_rect(sy)
 local h
 for _, hit in ipairs(require("score_query").notes(st.layout, {})) do if hit.staff == 2 then h = hit; break end end
 local x, y = ox + (h.x1 + h.x2) / 2 * st.sp, oy + ((h.y1 + h.y2) / 2 - fold.dy[2]) * st.sp
 local function box(x1, y1, x2, y2)
  require("score.editor").press({op = "press", facts = {x = x1, y = y1, sx = st.scroll_x, sy = st.scroll_y, moved = true, kind = "band", cap = 1}})
  MOCK.mouse(0, x2, y2)
  return require("score_sel").selected(MOCK.tracks), st.sel_marks or {}
 end
 local refs = box(x - 5, y - 5, x + 5, y + 5)
 assert(#refs == 1 and refs[1].take == MOCK.tracks[2].items[1].take, "box missed visible note")
 local all, markings = box(ox + sy.xa * st.sp, oy, ox + sy.xb * st.sp, oy + sy.h * st.sp)
 assert(#all == 2, "the line's notes: " .. #all)
 for _, ref in ipairs(all) do assert(ref.take ~= MOCK.tracks[1].items[1].take) end
 for _, mark in ipairs(markings) do assert(mark.staff ~= 1) end
 ''')
 print('PASS box selection uses displayed note positions and excludes hidden staves; native:', native)

s = Session(SETUP.replace('notes = notes', 'notes = {}'))
s.idle()
s.lua.execute(CAPTURE)
s.frame('''
 require("score_reads").set_clef_change(MOCK.tracks[1], "clefs", 960, "bass")
 require("score_reads").set_clef_change(MOCK.tracks[1], "clefs", 4800, "alto")
 MOCK.reread()
''')
s.idle()
s.lua.execute('''local at = {staff = 1, bar = 0}
 MOCK.ST.sel_bars = {a = at, b = at}''')
s.keys(6579564)
changes = to_py(s.lua.eval('require("score_reads").clef_changes(MOCK.tracks[1], "clefs")'))
assert [c['tick'] for c in changes] == [4800], changes
assert len(s.mock.undo) == 1
print('PASS deleting empty selected bar removes its clef and preserves the next bar clef')

# A line hiding its top staves draws the next line's bar number past its right edge, folded up with
# its own staves far above it: clipped from the drawing, it must not count as the line's ink. It made
# the least room over the line larger than the room it had, so dragging its first staff up pushed
# the line down, the next one onto a new page (the user's Concerto Test, page 2).
FOLDED_LINES = '''
local tracks = {}
for i = 1, 4 do
  local notes = {}
  for bar = 0, 11 do
    if i >= 3 or bar < 4 or bar >= 8 then notes[#notes + 1] = {bar * 3840, bar * 3840 + 960, 60 + i * 3, false} end
  end
  tracks[i] = {name = "Staff " .. i, items = {{pos = 0, len = 48, notes = notes}}}
end
MOCK.setup(tracks, {})
MOCK.ext["ScoreEditor/page"] = "1"
MOCK.ext["ScoreEditor/no_smooth"] = "1"
MOCK.projext["ScoreEditor/breaks"] = "3:line 7:line"
MOCK.projext["ScoreEditor/hide_staves"] = "4:{guid-1}:0 4:{guid-2}:0"
MOCK.projext["ScoreEditor/bar_numbers"] = "system"
'''
FOLDED_DRAG = '''
local S = require("score_reads")
local st, PV = MOCK.ST, MOCK.PV
local sy = st.pages.systems[MOCK.k]
MOCK.drag_staff(MOCK.si, sy.m1 - 1, 100, MOCK.by * st.sp)
MOCK.after = S.line_gaps(0)[(sy.m1 - 1) .. ":line"] or 0
'''

def folded_drag(s, k, si, by):
    s.lua.execute(f'MOCK.k, MOCK.si, MOCK.by = {k}, {si}, {by}')
    s.frame(FOLDED_DRAG)
    s.idle(3)
    return s.mock.after, s.lua.eval(f'MOCK.ST.pages.systems[{k}].y')

def folded_set(s, key, v):
    s.frame(f'require("score_reads").set_line_gap(0, "{key}", {v}); MOCK.reread()')
    s.idle(3)

room = {}
INK = (Path(__file__).resolve().parent / "line_ink.lua").read_text()   # (the tests' own ink measure)
for native in (True,):                  # (the core's pages: the drag's room is the core's alone, docs/HOSTS.md phase 6 step 23)
    s = Session(FOLDED_LINES + ('MOCK.native_view()' if native else ''))
    s.idle(3)
    s.lua.execute(CAPTURE)
    s.lua.execute(INK)
    s.lua.execute('''
local st, PV = MOCK.ST, MOCK.PV
local sy = st.pages.systems[2]
assert(sy.hidden and sy.hidden[1] and sy.hidden[2] and not sy.hidden[3], "the second line should hide its top staves")
assert(st.pages.systems[3].page == 1 and not st.pages.systems[3].hidden, "the third line should show every staff")
local width, top = 210 - 2 * 12, math.huge
for c, e in pairs(MOCK.line_ink(2, sy)) do
  assert(c <= width, "ink past the line's right edge, column " .. c)
  top = math.min(top, e[1])
end
assert(top >= 0, "ink above the line's top, clipped from its drawing: " .. top)
MOCK.room2, MOCK.room3, MOCK.y2 = MOCK.line_room_min(sy), MOCK.line_room_min(st.pages.systems[3]), sy.y
''')
    room[native] = (s.mock.room2, s.mock.room3)
    assert s.mock.room2 < -1, room       # (room to come up: the lines' notes are far apart)
    # dragged half a space up by its first shown staff: the line comes up half a space
    after, y = folded_drag(s, 2, 3, -0.5)
    assert abs(after + 0.5) < 1e-6 and y < s.mock.y2, (after, y, s.mock.y2)
    # already closer than its ink allows (as Fit to page may leave it): dragged up, it stays
    folded_set(s, "4:line", s.mock.room2 - 3)
    after, _ = folded_drag(s, 2, 3, -0.5)
    assert abs(after - (s.mock.room2 - 3)) < 1e-4, (after, s.mock.room2)
    # the same on a line showing its first staff (its "line" gap dragged directly); down, it moves
    folded_set(s, "8:line", s.mock.room3 - 2)
    after, _ = folded_drag(s, 3, 1, -0.5)
    assert abs(after - (s.mock.room3 - 2)) < 1e-4, (after, s.mock.room3)
    after, _ = folded_drag(s, 3, 1, 0.5)
    assert abs(after - (s.mock.room3 - 1.5)) < 1e-4, (after, s.mock.room3)
    print('PASS a line hiding its top staves comes up when dragged up, its clipped ink left out; native:', native)

# A rubber band around one note in page mode, the layout made by the native core (SCORE_CORE=1):
# just that note. The Lua's box asked for the notes in its x range with the box's top and bottom
# open (-math.huge, math.huge); sent as JSON those were null, the core took the box as none, and
# every note of the staff in the band's height was selected, the whole score's.
import os
from luaenv import DLL
if DLL.exists():
    BAND = '''
local notes, t = {}, 0
for i = 1, 96 do notes[#notes + 1] = {t, t + 960, 60 + (i * 5) % 12, false}; t = t + 960 end
MOCK.setup({{name = "Flute", items = {{pos = 0, len = 96, notes = notes}}}}, {1})
MOCK.ext["ScoreEditor/page"] = "1"; MOCK.ext["ScoreEditor/no_smooth"] = "1"
MOCK.native_view()
'''
    was = os.environ.get("SCORE_CORE")
    os.environ["SCORE_CORE"] = "1"
    try:
        s = Session(BAND)
    finally:
        os.environ["SCORE_CORE"] = was or ""
    s.idle(4)
    s.lua.execute(CAPTURE)
    assert s.lua.eval("MOCK.ST.layout.core == true"), "the core should lay out the score"
    x, y, sp, tick = to_py(s.lua.eval('''(function()
     local st, PV = MOCK.ST, MOCK.PV
     local h = require("score_query").notes(st.layout, {ids = true})[6]
     local mid = (h.x1 + h.x2) / 2
     for _, sy in ipairs(st.pages.systems) do
       if mid >= sy.xa and mid <= sy.xb then
         local _, _, _, _, ox, oy = require("score_where").system_rect(sy)
         local fold = require("score_where").line_fold(sy, st.layout)
         return {ox + mid * st.sp, oy + ((h.y1 + h.y2) / 2 - (fold and fold.dy[h.staff] or 0)) * st.sp, st.sp, h.ev.tick}
       end
     end
    end)()'''))
    s.drag((x - 1.2 * sp, y - sp), (x + 1.2 * sp, y + sp))
    sel = [n[0] for n in to_py(s.notes()) if n[3]]
    assert sel == [tick], (len(sel), sel[:8])
    print('PASS a rubber band around one note in page mode (the native core) selects just that note')

# A selected slur over the first shown staff of a line hiding the staves above it: its pins are drawn
# moved up with their staff (fold.dy), but were looked for where require("score_where").screen_of folds each point, which
# holds a point over that staff's top line to the line, so no pin could be grabbed. The same for a
# selected trill line's end handle.
HIDDEN_SLUR = '''
MOCK.setup({
 {name = "Flute", items = {{pos = 0, len = 8, notes = {}}}},
 {name = "Oboe", items = {{pos = 0, len = 8, notes = {{0, 960, 79, false}, {960, 1920, 81, false}},
                           ccs = {{0, 19, 1, 0, 0}, {1919, 19, 0, 0, 0}}}}}
}, {})
MOCK.tracks[2].items[1].take.ext = {["P_EXT:ScoreEditor.ornament"] = "0:tl:2:0:1920"}
MOCK.ext["ScoreEditor/page"] = "1"
MOCK.ext["ScoreEditor/no_smooth"] = "1"
MOCK.projext["ScoreEditor/hide_staves"] = "0:{guid-1}:0"
'''
for native in (False, True):
    s = Session(HIDDEN_SLUR + ('MOCK.native_view()' if native else ''))
    s.idle()
    s.lua.execute(CAPTURE)
    pin1 = to_py(s.lua.eval('''(function()
     local st, PV = MOCK.ST, MOCK.PV
     local sy = st.pages.systems[1]
     assert(sy.hidden and sy.hidden[1], "the flute should be hidden")
     local fold = require("score_where").line_fold(sy, st.layout)
     local _, _, _, _, ox, oy = require("score_where").system_rect(sy)
     local m
     for _, mk in ipairs(require("score_query").marks(st.layout, {kinds = {slur = true}})) do m = mk end
     assert(m and m.staff == 2 and not m.curve.fold, "a slur on the oboe's staff")
     assert(m.curve.pts[2] < st.layout.staves[2].top, "the slur's start should be over the oboe's staff")
     st.sel_mark = m
     return {ox + m.curve.pts[1] * st.sp, oy + (m.curve.pts[2] - fold.dy[2]) * st.sp}   -- (as over.rs draws it)
    end)()'''))
    s.drag(pin1, (pin1[0], pin1[1] - 30))
    shape = s.lua.eval('(function() local o = require("score_reads").slur_shapes(MOCK.tracks[2], "slurs")[0]'
                       ' return o and table.concat(o, ",") end)()')
    dy = [float(v) for v in shape.split(",")] if shape else []
    assert len(dy) == 8 and dy[1] < -1 and dy[3] < -1 and dy[5] == 0 and dy[7] == 0, shape
    print('PASS a slur on the first shown staff, the staves above it hidden: its start pin drags (with its handle); native:', native)
    ok = s.lua.eval('''(function()
     local st, PV = MOCK.ST, MOCK.PV
     local sy = st.pages.systems[1]
     local fold = require("score_where").line_fold(sy, st.layout)
     local _, _, _, _, ox, oy = require("score_where").system_rect(sy)
     local m
     for _, mk in ipairs(require("score_query").marks(st.layout, {})) do if mk.name == "tl" then m = mk end end
     assert(m and m.hx and m.staff == 2, "a trill line on the oboe's staff")
     st.sel_mark = m
     MOCK.mouse(1, ox + m.hx * st.sp, oy + (m.hy - fold.dy[2]) * st.sp)
     local kind = st.mouse_down.kind
     gfx.mouse_cap = 0
     require("score.editor").press({op = "end"})
     return kind == "trill_end"
    end)()''')
    assert ok, 'trill line handle not found where it is drawn'
    print('PASS a trill line on the first shown staff, the staves above it hidden: its end handle is found where drawn; native:', native)
