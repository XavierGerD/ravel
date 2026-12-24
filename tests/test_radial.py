"""Run from the top folder: .venv/bin/python tests/test_radial.py."""
from test_frontend import run, ORCH

CAPTURE = '''
for i = 1, 255 do
  local n, v = debug.getupvalue(MOCK.deferred, i)
  if not n then break end
  if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end
end
local st = MOCK.ST
local h = require("score_query").notes(st.layout, { ids = true })[1]   -- (both pipelines)
local x, y = (h.x1 + h.x2) / 2, (h.y1 + h.y2) / 2
gfx.mouse_x, gfx.mouse_y = require("score_where").screen_of(x, y)
gfx.mouse_cap = 2
'''
AIM = '''
local r = assert(MOCK.radial(), "radial menu did not open")
for i, g in ipairs(r.pages[1]) do
  if g.id == "Dynamic" then
    local a = g.angle
    gfx.mouse_x, gfx.mouse_y = r.x + ((r.inner + r.middle) / 2) * math.cos(a), r.y + ((r.inner + r.middle) / 2) * math.sin(a)
  end
end
'''
PP = '''
local r = MOCK.radial()
for i, e in ipairs(r.group.children) do
  if e.id == "pp" then
    local a = e.angle
    gfx.mouse_x, gfx.mouse_y = r.x + ((r.middle + r.outer) / 2) * math.cos(a), r.y + ((r.middle + r.outer) / 2) * math.sin(a)
  end
end
'''

def scenario(events, native=False):
    setup = ORCH + ('MOCK.ext["ScoreEditor/page"] = "1"; MOCK.native_view()\n' if native else '')
    lua, mock, err = run(setup, frames=40, events={4: CAPTURE, **events})
    assert err is None, err
    return lua, mock

for native in (False, True):
    for group, choice, default in (("Alterations", "Sharp", "Natural"), ("Note value", "Eighth", "Quarter")):
        aim = AIM.replace('"Dynamic"', f'"{group}"')
        choose = PP.replace('"pp"', f'"{choice}"')
        lua, mock = scenario({
            14: 'local r = MOCK.radial(); gfx.mouse_x, gfx.mouse_y = r.x, r.y',
            16: aim,
            18: f'assert(MOCK.radial().group.id == "{group}"); assert(MOCK.radial().group.default.id == "{default}")\n' + choose,
            20: 'MOCK.before = #MOCK.undo', 22: 'gfx.mouse_cap = 0',
        }, native)
        assert mock.before == 0, 'hover edited the score'
        assert len(mock.undo) == 1, 'release must create one undo step'
        assert lua.eval(f'MOCK.ext["ScoreEditor/radial/{group}"]') is None, 'the choice must not be saved'
        print('PASS first-page choice applies on release:', group, choice, 'native:', native)

    lua, mock = scenario({14: AIM, 16: PP, 18: 'MOCK.before = #MOCK.undo', 20: 'gfx.mouse_cap = 0'}, native)
    assert mock.before == 0, 'hover edited the score'
    assert len(mock.undo) == 1, 'release must create one undo step'
    assert lua.eval('MOCK.ext["ScoreEditor/radial/Dynamic"]') is None, 'the choice must not be saved'
    assert mock.last_menu is None, 'hold opened a blocking popup'
    print('PASS release applies pp once without saving it; native:', native)

lua, mock = scenario({14: AIM, 16: 'MOCK.chars = {27}', 20: 'gfx.mouse_cap = 0'})
assert len(mock.undo) == 0 and lua.eval('MOCK.ST.radial') is None
print('PASS Escape cancels')
lua, mock = scenario({14: AIM, 16: 'local r = MOCK.radial(); gfx.mouse_x, gfx.mouse_y = r.x, r.y', 20: 'gfx.mouse_cap = 0'})
assert len(mock.undo) == 0
print('PASS release in centre cancels')
lua, mock = scenario({14: AIM, 16: 'gfx.mouse_cap = 6; local r = MOCK.radial(); gfx.mouse_x, gfx.mouse_y = r.x, r.y',
                      18: 'MOCK.page = MOCK.radial().page', 20: 'gfx.mouse_cap = 0'})
assert mock.page == 2 and len(mock.undo) == 0
print('PASS Ctrl switches pages and clears previous hover')

for native in (False, True):
    for page, cap, group, choice in ((2, 6, "Mute", "straight mute"), (3, 10, "Voice", "Voice 2\tCtrl+Alt+2")):
        aim = AIM.replace('r.pages[1]', f'r.pages[{page}]').replace('"Dynamic"', f'"{group}"')
        choose = PP.replace('"pp"', '"' + choice.replace('\t', '\\t') + '"')
        lua, mock = scenario({
            14: f'gfx.mouse_cap = {cap}; local r = MOCK.radial(); gfx.mouse_x, gfx.mouse_y = r.x, r.y',
            16: aim, 18: choose, 20: 'MOCK.before = #MOCK.undo',
            22: f'MOCK.page = MOCK.radial().page; gfx.mouse_cap = 0',
        }, native)
        assert mock.page == page and mock.before == 0 and len(mock.undo) == 1
        assert lua.eval(f'MOCK.ext["ScoreEditor/radial/{group}"]') is None, 'the choice must not be saved'
        print('PASS modifier page applies once when mouse and modifier release together:', page, 'native:', native)

    lua, mock = scenario({
        14: AIM,
        16: 'gfx.mouse_cap = 14; local r = MOCK.radial(); gfx.mouse_x, gfx.mouse_y = r.x + r.outer - 1, r.y',
        18: 'local r = MOCK.radial(); assert(r.page == 3 and r.group == nil and r.hover == nil); gfx.mouse_cap = 6',
        20: 'local r = MOCK.radial(); assert(r.page == 2 and r.group == nil and r.hover == nil); gfx.mouse_cap = 2',
        22: 'assert(MOCK.radial().page == 1); gfx.mouse_cap = 0',
    }, native)
    assert len(mock.undo) == 0
    pages = lua.eval('MOCK.radial_open(require("score_query").notes(MOCK.ST.layout, { ids = true })[1]).pages')
    ids = [{entry.label for entry in pages[i].values()} for i in (1, 2, 3)]
    assert 'Alterations' in ids[0] and 'Note value' in ids[0]
    assert {'Mute', 'Vibrato', 'Ornament', 'Tempo', 'Written marking'} <= ids[1]
    assert 'Custom marking' not in ids[0] | ids[1] | ids[2], 'one group with Written marking (206)'
    assert {'Beam', 'Voice', '8va / 8vb', 'Respell (enharmonic)', 'Delete'} <= ids[2]
    assert 'Note spacing' not in ids[0] | ids[1] | ids[2], 'note spacing is gone (208)'
    assert not (ids[0] & ids[1] or ids[1] & ids[2] or ids[0] & ids[2])
    assert 'Playback' not in ids[0] | ids[1] | ids[2], 'Push / Pull from MIDI are left to the toolbar (200)'
    assert 'Lyrics' not in ids[0] | ids[1] | ids[2], 'Ctrl+L types them (201)'
    stem = lua.eval('''(function()
      for _, g in ipairs(MOCK.radial_open(require("score_query").notes(MOCK.ST.layout, { ids = true })[1]).pages[1]) do
        if g.id == "Stem" then local t = {}; for _, e in ipairs(g.children) do t[#t + 1] = e.label end; return table.concat(t, "|") end
      end
    end)()''')
    assert sorted(stem.split('|')) == ['Automatic', 'Down', 'Up'], 'X flips the stems (199): ' + str(stem)
    print('PASS logical grouping, Shift priority and modifier transitions; native:', native)

lua, mock = scenario({5: 'gfx.mouse_cap = 0'})
assert mock.last_menu is None and len(mock.undo) == 0
print('PASS quick click in radial mode cancels without a popup')

for native in (False, True):
    lua, mock = scenario({5: 'assert(MOCK.radial()); gfx.mouse_cap = 0'}, native)
    assert mock.last_menu is None
    print('PASS radial opens on the initial right press; native:', native)
    lua, mock = scenario({
        4: CAPTURE + 'MOCK.menu_choice = 1; MOCK.ribbon("view"); MOCK.menu_choice = 0; assert(not MOCK.ST.radial_menu)',
        5: 'assert(MOCK.ST.radial == nil); gfx.mouse_cap = 0',
    }, native)
    assert mock.last_menu and 'Articulation' in mock.last_menu
    assert 'Push to MIDI' in mock.last_menu and 'Pull from MIDI' in mock.last_menu, 'the regular menu keeps Playback'
    assert lua.eval('MOCK.ext["ScoreEditor/radial_menu"]') == '0'
    lua.execute('MOCK.menu_choice = 1; MOCK.ribbon("view"); assert(MOCK.ST.radial_menu)')
    assert lua.eval('MOCK.ext["ScoreEditor/radial_menu"]') == '1'
    print('PASS View toggles regular and radial menus and saves preference; native:', native)

lua, mock, err = run(ORCH + 'MOCK.ext["ScoreEditor/radial_menu"] = "0"', frames=10, events={4: CAPTURE, 5: 'gfx.mouse_cap = 0'})
assert err is None and mock.last_menu and 'Articulation' in mock.last_menu
print('PASS regular menu preference is restored at startup')

lua, mock = scenario({14: AIM, 16: PP, 20: 'gfx.mouse_cap = 0',
    23: CAPTURE, 33: 'for _, g in ipairs(MOCK.radial().pages[1]) do if g.id == "Dynamic" then MOCK.next_default = g.default.id end end'})
assert mock.next_default == 'ff', mock.next_default
print('PASS next menu keeps the default dynamic (ff) after pp was chosen')

lua, mock = scenario({4: 'MOCK.ext["ScoreEditor/radial/Dynamic"] = "pp"\n' + CAPTURE, 14: AIM,
    16: 'MOCK.next_default = MOCK.radial().group.default.id', 20: 'gfx.mouse_cap = 0'})
assert mock.next_default == 'ff', mock.next_default
print('PASS a choice saved by an earlier version is ignored')

lua, mock = scenario({14: AIM, 16: 'gfx.w = gfx.w - 20', 20: 'gfx.mouse_cap = 0'})
assert len(mock.undo) == 0 and lua.eval('MOCK.ST.radial') is None
print('PASS resizing cancels captured target')

lua, mock = scenario({14: AIM, 16: 'MOCK.state_count = MOCK.state_count + 1; MOCK.tracks[2].items[1].notes[1][3] = 75',
                      20: 'gfx.mouse_cap = 0'})
assert len(mock.undo) == 0
print('PASS changed score cancels captured target')

# A menu clamped away from its opening point must not apply anything without pointer movement.
lua, mock = scenario({20: 'gfx.mouse_cap = 0'})
assert len(mock.undo) == 0
print('PASS stationary hold cancels, including clamped menu')


lua, mock = scenario({14: AIM, 16: 'MOCK.window_state = 5', 20: 'gfx.mouse_cap = 0'})
assert len(mock.undo) == 0 and lua.eval('MOCK.ST.radial') is None
print('PASS losing window focus cancels')

# Icons (the treble clef 40 % larger, 202; tremolo strokes as filled bars, 203; 8va / 8vb's None
# as an X): radial.rs's own tests since score/radial_icons.lua went (docs/HOSTS.md phase 6 step 4).

# Clef from here: treble and bass take the middle of the group's fan, the
# shortest move out from it, and hovering there picks them; the C clefs keep the other places.
NEAR = CAPTURE + '''
local r = MOCK.radial_open(require("score_query").notes(MOCK.ST.layout, { ids = true })[1])
local ga, clefs
for _, g in ipairs(r.pages[1]) do if g.id == "Clef from here" then clefs, ga = g.children, g.angle end end
assert(clefs, "no Clef from here group")
local out = { order = {}, dist = {}, hover = {} }
for j, e in ipairs(clefs) do
  local a = e.angle
  out.order[j] = e.label
  out.dist[e.label] = math.abs((a - ga + math.pi) % (math.pi * 2) - math.pi)
  out.hover[e.label] = MOCK.radial_aim("Clef from here", e.label).hover.label
end
gfx.mouse_cap = 0
MOCK.near = out
'''
lua, mock, err = run(ORCH, frames=8, events={4: NEAR})
assert err is None, err
order = list(mock.near['order'].values())
dist = dict(mock.near['dist'].items())
hover = dict(mock.near['hover'].items())
assert sorted(order) == ['Alto', 'Bass', 'Tenor', 'Treble'], order
assert max(dist['Treble'], dist['Bass']) < min(dist['Alto'], dist['Tenor']), dist
assert all(hover[label] == label for label in order), hover
print('PASS treble and bass nearest the clef group:', order)

# Cross to the other staff (205): one choice for a keyboard instrument, on the Shift page, in place
# of Cross to the staff below and above. Each chord goes to its instrument's other staff (a piano's
# two tracks under a folder, or one track's two staves), and back when it's drawn crossed. The
# regular menu keeps both directions. Notes found through score/query.lua: both pipelines.
STATE = '''
for i = 1, 255 do
  local n, v = debug.getupvalue(MOCK.deferred, i)
  if not n then break end
  if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end
end
'''
PICK = STATE + '''
local PV, st, Q = MOCK.PV, MOCK.ST, require("score_query")
local h = assert(Q.notes(st.layout, { staff = STAFF, tick = TICK, ids = true })[1], "no note there")
local r = MOCK.radial_open(h)
MOCK.out = MOCK.out or { drawn = {}, ext = {}, pages = {} }
MOCK.out.drawn[#MOCK.out.drawn + 1] = h.ev.cross or 0
for p = 1, 3 do
  for _, g in ipairs(r.pages[p]) do MOCK.out.pages[g.label] = p end
end
MOCK.radial_pick("Cross to the other staff")
MOCK.reread()
'''
KEEP = 'MOCK.out.ext[#MOCK.out.ext + 1] = MOCK.tracks[TRACK].items[1].take.ext["P_EXT:ScoreEditor.cross"] or ""'
REGULAR = STATE + '''
MOCK.menu_choice = 0
MOCK.PV.act("note_menu", { i = require("score_query").notes(MOCK.ST.layout, { staff = 1, tick = 0, ids = true })[1].i })
'''
GROUPED = '''
MOCK.setup({
  { name = "Piano" },
  { name = "R.H.", parent = 1, items = { { pos = 0, len = 8, notes = { {0, 960, 72, false}, {960, 1920, 74, false} }, ccs = {} } } },
  { name = "L.H.", parent = 1, items = { { pos = 0, len = 8, notes = { {0, 960, 48, false}, {960, 1920, 50, false} }, ccs = {} } } },
}, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"
'''
GRAND = '''
MOCK.setup({ { name = "Piano", items = { { pos = 0, len = 8, notes = { {0, 960, 72, false}, {960, 1920, 43, false} }, ccs = {} } } } }, { 1 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"
'''
def pick(staff, tick):
    return PICK.replace('STAFF', str(staff)).replace('TICK', str(tick))

for native in (False, True):
    for name, setup, upper, lower in (("two tracks", GROUPED, 2, 3), ("one track's two staves", GRAND, 1, 1)):
        page = 'MOCK.ext["ScoreEditor/page"] = "1"; MOCK.native_view()\n' if native else ''
        lua, mock, err = run(setup + page, frames=26, events={
            4: pick(1, 0), 8: KEEP.replace('TRACK', str(upper)) + '\n' + pick(1, 0),       # the R.H.'s C5: across, back
            12: KEEP.replace('TRACK', str(upper)) + '\n' + pick(2, 960),                    # the L.H.'s note at beat 2: up
            16: KEEP.replace('TRACK', str(lower)) + '\n' + pick(2, 960),                    # ...drawn above now: back
            20: KEEP.replace('TRACK', str(lower)) + '\n' + REGULAR,
        })
        assert err is None, err
        out = mock.out
        pages, ext, drawn = dict(out['pages'].items()), list(out['ext'].values()), list(out['drawn'].values())
        assert pages.get('Cross to the other staff') == 3, pages
        assert 'Cross to the staff below' not in pages and 'Cross to the staff above' not in pages, pages
        assert ext == ['0:1', '', '960:-1', ''], ext      # (kept with the take: R.H. then L.H.'s, or the one's)
        assert drawn == [0, 1, 0, -1], ('drawn on the other staff before going back', drawn)
        undo = list(mock.undo.values())
        assert undo.count('Score Editor: cross to the other staff') == 4, undo
        menu = mock.last_menu or ''
        assert 'Cross to the staff below' in menu and 'Cross to the staff above' in menu, menu
        assert 'Cross to the other staff' not in menu, menu
        print('PASS one cross-staff choice (Shift page), each way and back:', name, 'native:', native)

# Written marking (206): one group in the radial menu, fingering, chord symbol, rehearsal mark,
# breath mark and caesura, then the custom markings and Add custom marking; the regular menu keeps
# Custom marking and Written marking apart.
WRITTEN = STATE + '''
local PV, st, Q = MOCK.PV, MOCK.ST, require("score_query")
local h = Q.notes(st.layout, { ids = true })[1]
local r = MOCK.radial_open(h)
MOCK.out = { groups = {}, written = {} }
for p = 1, 3 do
  for _, g in ipairs(r.pages[p]) do
    MOCK.out.groups[g.label] = p
    if g.label == "Written marking" then for j, e in ipairs(g.children) do MOCK.out.written[j] = e.label end end
  end
end
MOCK.menu_choice = 0
PV.act("note_menu", { i = h.i })
'''
for native in (False, True):
    page = 'MOCK.ext["ScoreEditor/page"] = "1"; MOCK.native_view()\n' if native else ''
    lua, mock, err = run(ORCH + 'MOCK.projext["ScoreEditor/custom_markings"] = "dolce|none\\nsempre legato|tenuto"\n' + page,
                         frames=8, events={4: WRITTEN})
    assert err is None, err
    groups, written = dict(mock.out['groups'].items()), list(mock.out['written'].values())
    assert groups.get('Written marking') == 2 and 'Custom marking' not in groups, groups
    assert written == ['Fingering...', 'Chord symbol...', 'Rehearsal mark...', 'Breath mark', 'Caesura',
                       'Custom: dolce', 'Custom: sempre legato', 'Add custom marking...'], written
    menu = mock.last_menu or ''
    assert '>Custom marking|' in menu and '>Written marking|' in menu, menu
    print('PASS written and custom markings in one radial group, apart in the regular menu; native:', native)

# Crescendo and diminuendo (204): one Hairpin choice on the Ctrl page, with Crescendo and
# Diminuendo one step out; released on it, always Crescendo (never the last one used). The regular
# menu keeps both.
HAIRPIN = STATE + '''
local PV, st, Q = MOCK.PV, MOCK.ST, require("score_query")
local h = Q.notes(st.layout, { ids = true })[1]
local r = MOCK.radial_open(h)
MOCK.out = { pages = {}, children = {} }
for p = 1, 3 do
  for _, g in ipairs(r.pages[p]) do
    MOCK.out.pages[g.label] = p
    if g.label == "Hairpin" then
      MOCK.out.default = g.default.label
      for j, e in ipairs(g.children) do MOCK.out.children[j] = e.label end
    end
  end
end
require("score.editor").radial({ op = "close" })
MOCK.menu_choice = 0
PV.act("note_menu", { i = h.i })
'''
for native in (False, True):
    lua, mock = scenario({
        14: 'gfx.mouse_cap = 6; local r = MOCK.radial(); gfx.mouse_x, gfx.mouse_y = r.x, r.y',
        16: AIM.replace('r.pages[1]', 'r.pages[2]').replace('"Dynamic"', '"Hairpin"'),
        18: 'MOCK.first = MOCK.radial().group.default.label\n' + PP.replace('"pp"', '"Diminuendo\\tShift+H"'),
        20: 'MOCK.before = #MOCK.undo', 22: 'gfx.mouse_cap = 0', 26: HAIRPIN,
    }, native)
    undo = list(mock.undo.values())
    assert mock.first == 'Crescendo' and mock.before == 0 and undo == ['Score Editor: diminuendo'], (mock.first, undo)
    assert lua.eval('MOCK.ext["ScoreEditor/radial/Hairpin"]') is None, 'the choice must not be saved'
    out = mock.out
    pages, children = dict(out['pages'].items()), list(out['children'].values())
    assert pages.get('Hairpin') == 2 and 'Crescendo' not in pages and 'Diminuendo' not in pages, pages
    assert children == ['Crescendo', 'Diminuendo', 'cresc. (text)', 'decresc. (text)'] and out['default'] == 'Crescendo', (children, out['default'])
    menu = mock.last_menu or ''
    assert 'Crescendo\tH|' in menu and 'Diminuendo\tShift+H|' in menu and 'Hairpin' not in menu, menu
    assert 'cresc. (text)|' in menu and 'decresc. (text)|' in menu, menu
    print('PASS one Hairpin choice (Ctrl page): Diminuendo applied once, Crescendo still the default; native:', native)
