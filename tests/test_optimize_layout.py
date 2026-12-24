"""Run from the top folder: .venv/bin/python tests/test_optimize_layout.py."""
from test_editing import Session
from luaenv import to_py

CAPTURE = '''
for i=1,255 do
 local n,v=debug.getupvalue(MOCK.deferred,i)
 if not n then break end
 if n=="st" then MOCK.ST=v elseif n=="PV" then MOCK.PV=v end
end
'''

SETUP = '''
local tracks={}
for i=1,4 do
 local notes={}
 for bar=0,5 do notes[#notes+1]={bar*3840,bar*3840+480,55+i*5,false} end
 tracks[i]={name="Staff "..i,items={{pos=0,len=24,notes=notes}}}
end
MOCK.setup(tracks,{})
MOCK.ext["ScoreEditor/page"]="1"
MOCK.ext["ScoreEditor/no_smooth"]="1"
MOCK.projext["ScoreEditor/breaks"]="5:page"
'''

HELPERS = '''
local S=require("score_reads")
function MOCK.staff_boxes()
 local sy=MOCK.ST.pages.systems[1]
 local fold=require("score_where").line_fold(sy,MOCK.ST.layout)
 local boxes={}
 for i,s in ipairs(MOCK.ST.layout.staves) do
  if not (sy.hidden and sy.hidden[i]) then
   local top=s.top-(fold and fold.dy[i] or 0)
   if s.clef=="percussion" then boxes[#boxes+1]={top+2,top+2} else boxes[#boxes+1]={top,top+4} end
  end
 end
 return boxes
end
function MOCK.make_uneven()
 local sy=MOCK.ST.pages.systems[1]
 for i,s in ipairs(MOCK.ST.layout.staves) do
  if i>1 then S.set_line_gap(0,(sy.m1-1)..":"..S.staff_id(s.track,s.grand_part),({9,-5,4})[i-1]) end
 end
end
'''

def optimize(s):
    s.frame('MOCK.ribbon("optimize")')
    s.idle(3)
    msg = s.lua.eval('MOCK.ST.message')
    assert not msg or 'failed' not in msg.lower(), msg

def fit_page(s):
    s.frame('MOCK.ribbon("fit_page")')
    s.idle(3)
    msg = s.lua.eval('MOCK.ST.message')
    assert not msg or 'failed' not in msg.lower(), msg

def close_maps(a, b):
    return set(a) == set(b) and all(abs(a[k] - b[k]) < 0.00001 for k in a)

def box_gaps(boxes):
    return [boxes[i + 1][0] - boxes[i][1] for i in range(len(boxes) - 1)]

def close_boxes(a, b):
    return len(a) == len(b) and all(len(x) == len(y) and all(abs(xi - yi) < 0.01 for xi, yi in zip(x, y)) for x, y in zip(a, b))

for native in (True,):                  # (the core's layout: the tools' only, docs/HOSTS.md phase 6 step 23)
    s = Session(SETUP + ('MOCK.native_view()' if native else ''))
    s.idle(3)
    s.lua.execute(CAPTURE + HELPERS)
    s.frame('MOCK.make_uneven()')
    s.idle(3)
    before = to_py(s.lua.eval('MOCK.staff_boxes()'))
    before_gaps = box_gaps(before)
    assert max(before_gaps) - min(before_gaps) > 0.1
    undo0 = len(s.mock.undo)
    optimize(s)
    after = to_py(s.lua.eval('MOCK.staff_boxes()'))
    gaps = box_gaps(after)
    assert abs(after[0][0] - before[0][0]) < 0.01 and abs(after[-1][1] - before[-1][1]) < 0.01, (before, after)
    assert max(gaps) - min(gaps) < 0.02, gaps
    assert len(s.mock.undo) == undo0 + 1
    saved = to_py(s.lua.eval('require("score_reads").line_gaps(0)'))
    optimize(s)
    again = to_py(s.lua.eval('require("score_reads").line_gaps(0)'))
    assert close_maps(again, saved), (saved, again)
    assert len(s.mock.undo) == undo0 + 1
    print('PASS optimizer spaces visible staves equally and keeps endpoints; native:', native)

GRAND = '''
MOCK.setup({
 { name="Piano",items={{pos=0,len=8,notes={{0,3840,72,false},{0,3840,50,false}}}} },
 { name="Cello",items={{pos=0,len=8,notes={{0,3840,43,false}}}} },
 { name="Bass",items={{pos=0,len=8,notes={{0,3840,36,false}}}} },
}, {})
MOCK.ext["ScoreEditor/page"]="1"
MOCK.ext["ScoreEditor/no_smooth"]="1"
'''

s = Session(GRAND + "MOCK.native_view()")
s.idle(3)
s.lua.execute(CAPTURE + '''
local S=require("score_reads")
function MOCK.boxes()
 local sy=MOCK.ST.pages.systems[1]
 local fold=require("score_where").line_fold(sy,MOCK.ST.layout)
 local boxes={}
 for i,staff in ipairs(MOCK.ST.layout.staves) do
  local top=staff.top-(fold and fold.dy[i] or 0)
  if staff.clef=="percussion" then boxes[i]={top+2,top+2} else boxes[i]={top,top+4} end
 end
 return boxes
end
local sy=MOCK.ST.pages.systems[1]
for i,staff in ipairs(MOCK.ST.layout.staves) do
 if i>1 then S.set_line_gap(0,(sy.m1-1)..":"..S.staff_id(staff.track,staff.grand_part),({7,-4,5})[i-1]) end
end
''')
s.idle(3)
inner0 = to_py(s.lua.eval('require("score_reads").line_gaps(0)'))
inner0 = {k: v for k, v in inner0.items() if k.endswith(':2')}
assert inner0, inner0
before = to_py(s.lua.eval('MOCK.boxes()'))
optimize(s)
after = to_py(s.lua.eval('MOCK.boxes()'))
saved = to_py(s.lua.eval('require("score_reads").line_gaps(0)'))
assert all(abs(saved.get(k, 0) - v) < 0.00001 for k, v in inner0.items()), (inner0, saved)
assert abs(after[0][0] - before[0][0]) < 0.01 and abs(after[-1][1] - before[-1][1]) < 0.01, (before, after)
assert abs((after[1][0] - after[0][0]) - (before[1][0] - before[0][0])) < 0.01, (before, after)
gaps = box_gaps([[after[0][0], after[1][1]], after[2], after[3]])
assert max(gaps) - min(gaps) < 0.02, (before, after, gaps)
optimize(s)
again = to_py(s.lua.eval('MOCK.boxes()'))
again_gaps = to_py(s.lua.eval('require("score_reads").line_gaps(0)'))
assert close_boxes(again, after), (after, again)
assert close_maps(again_gaps, saved), (saved, again_gaps)
print('PASS optimizer treats a grand staff as one block, its own spacing kept')

# A piano's hands on two tracks (a folder named Piano): braced as one instrument, spaced as one
# block the same way, its hands' spacing by hand kept.
HANDS = '''
local notes={}
for bar=0,3 do notes[#notes+1]={bar*3840,bar*3840+960,72,false} end
local low={}
for bar=0,3 do low[#low+1]={bar*3840,bar*3840+960,43,false} end
MOCK.setup({
 { name="Flute",items={{pos=0,len=16,notes=notes}} },
 { name="Piano",items={} },
 { name="R.H.",parent=2,items={{pos=0,len=16,notes=notes}} },
 { name="L.H.",parent=2,items={{pos=0,len=16,notes=low}} },
 { name="Cello",items={{pos=0,len=16,notes=low}} },
 { name="Bass",items={{pos=0,len=16,notes=low}} },
}, {})
MOCK.ext["ScoreEditor/page"]="1"
MOCK.ext["ScoreEditor/no_smooth"]="1"
'''

for native in (True,):                  # (the core's layout: the tools' only, docs/HOSTS.md phase 6 step 23)
    s = Session(HANDS + ('MOCK.native_view()' if native else ''))
    s.idle(3)
    s.lua.execute(CAPTURE + HELPERS)
    kinds = to_py(s.lua.eval('''(function()
     local out={}
     for i,st in ipairs(MOCK.ST.layout.staves) do out[i]={st.brace or 0, st.group and 1 or 0, st.grand_part or 0} end
     return out
    end)()'''))
    assert len(kinds) == 5 and kinds[1][:2] == [2, 1] and kinds[2][1] == 1 and kinds[1][2] == 0, kinds
    s.frame('''
    local S=require("score_reads")
    local sy=MOCK.ST.pages.systems[1]
    for i,st in ipairs(MOCK.ST.layout.staves) do
     if i>1 then S.set_line_gap(0,(sy.m1-1)..":"..S.staff_id(st.track,st.grand_part),({6,-3,5,-2})[i-1]) end
    end
    ''')
    s.idle(3)
    before = to_py(s.lua.eval('MOCK.staff_boxes()'))
    lh_key = s.lua.eval('''(function()
     local st=MOCK.ST.layout.staves[3]
     return (MOCK.ST.pages.systems[1].m1-1)..":"..require("score_reads").staff_id(st.track,st.grand_part)
    end)()''')
    optimize(s)
    after = to_py(s.lua.eval('MOCK.staff_boxes()'))
    saved = to_py(s.lua.eval('require("score_reads").line_gaps(0)'))
    assert lh_key in saved, (lh_key, saved)          # (-3 by hand: as far as it goes, a space left)
    assert abs(after[0][0] - before[0][0]) < 0.01 and abs(after[-1][1] - before[-1][1]) < 0.01, (before, after)
    assert abs((after[2][0] - after[1][0]) - (before[2][0] - before[1][0])) < 0.01, (before, after)
    gaps = box_gaps([after[0], [after[1][0], after[2][1]], after[3], after[4]])
    assert max(gaps) - min(gaps) < 0.02, (before, after, gaps)
    optimize(s)
    again = to_py(s.lua.eval('MOCK.staff_boxes()'))
    assert close_boxes(again, after), (after, again)
    assert close_maps(to_py(s.lua.eval('require("score_reads").line_gaps(0)')), saved)
    print('PASS optimizer spaces a piano on two tracks as one block, its hands kept; native:', native)

# Every line's boxes as drawn: (first bar, [[top, bottom, staff], ...]) a line, its shown staves
LINES = '''
function MOCK.lines()
 local out={}
 for k,sy in ipairs(MOCK.ST.pages.systems) do
  local fold=require("score_where").line_fold(sy,MOCK.ST.layout)
  local boxes={}
  for i,st in ipairs(MOCK.ST.layout.staves) do
   if not (sy.hidden and sy.hidden[i]) then
    local top=st.top-(fold and fold.dy[i] or 0)
    boxes[#boxes+1]=st.clef=="percussion" and {top+2,top+2,i} or {top,top+4,i}
   end
  end
  out[k]={sy.m1,boxes}
 end
 return out
end
'''

# A page too full (its bars made into one page, room by hand inside the piano on every line): its
# lines' staves drawn closer, each gap by its share, the grand staff's too. Even layout keeps the
# grand staff as drawn, the gaps around it even.
SQUEEZE = HANDS.replace('for bar=0,3 do', 'for bar=0,27 do').replace('len=16', 'len=56')   # (28 bars)
for native in (True,):                  # (the core's layout: the tools' only, docs/HOSTS.md phase 6 step 23)
    s = Session(SQUEEZE + ('MOCK.native_view()' if native else ''))
    s.idle(3)
    s.lua.execute(CAPTURE + LINES)
    natural = to_py(s.lua.eval('MOCK.lines()'))
    s.frame('MOCK.PV.act("make_page", { m1 = 0, m2 = 27 })')
    s.idle(3)
    s.frame('''
    local S=require("score_reads")
    local st=MOCK.ST.layout.staves[3]
    for _,sy in ipairs(MOCK.ST.pages.systems) do S.set_line_gap(0,(sy.m1-1)..":"..S.staff_id(st.track,st.grand_part),4) end
    ''')
    s.idle(3)
    before = to_py(s.lua.eval('MOCK.lines()'))
    pages = to_py(s.lua.eval('''(function()
     local out={}
     for _,sy in ipairs(MOCK.ST.pages.systems) do out[#out+1]=sy.page end
     return out
    end)()'''))
    assert set(pages) == {1} and len(before) >= 3, pages
    inner = natural[0][1][2][0] - natural[0][1][1][0] + 4                # (the room by hand, unsqueezed)
    for _, b in before:
        assert b[2][0] - b[1][0] < inner - 0.1, (natural, before)        # (drawn closer: squeezed)
        assert max(box_gaps(b)) > 1.1, (natural, before)                 # (not all at the least)
    optimize(s)
    after = to_py(s.lua.eval('MOCK.lines()'))
    assert [ln[0] for ln in after] == [ln[0] for ln in before], (before, after)
    for (m1, b), (_, a) in zip(before, after):
        assert [x[2] for x in a] == [x[2] for x in b] == [1, 2, 3, 4, 5], (m1, b, a)
        assert abs(a[0][0] - b[0][0]) < 0.01 and abs(a[-1][1] - b[-1][1]) < 0.01, (m1, b, a)
        assert abs((a[2][0] - a[1][0]) - (b[2][0] - b[1][0])) < 0.01, (m1, b, a)
        gaps = box_gaps([a[0], [a[1][0], a[2][1]], a[3], a[4]])
        assert max(gaps) - min(gaps) < 0.02, (m1, b, a, gaps)
    print('PASS optimizer keeps a squeezed grand staff as drawn on a full page; native:', native)

# Staves hidden above a line's first shown staff, room over it by hand: the line's top stays.
TOP = '''
local notes={}
for bar=0,3 do notes[#notes+1]={bar*3840,bar*3840+960,72,false} end
local later={}
for bar=2,3 do later[#later+1]={bar*3840,bar*3840+960,72,false} end
MOCK.setup({
 { name="Flute",items={{pos=0,len=16,notes=later}} },
 { name="Oboe",items={{pos=0,len=16,notes=notes}} },
 { name="Cello",items={{pos=0,len=16,notes=notes}} },
 { name="Bass",items={{pos=0,len=16,notes=notes}} },
}, {})
MOCK.ext["ScoreEditor/page"]="1"
MOCK.ext["ScoreEditor/no_smooth"]="1"
MOCK.projext["ScoreEditor/breaks"]="1:line"
MOCK.projext["ScoreEditor/hide_staves"]="0"
'''
for native in (True,):                  # (the core's layout: the tools' only, docs/HOSTS.md phase 6 step 23)
    s = Session(TOP + ('MOCK.native_view()' if native else ''))
    s.idle(3)
    s.lua.execute(CAPTURE + LINES)
    s.frame('''
    local S=require("score_reads")
    local ls=MOCK.ST.layout.staves
    local sy=MOCK.ST.pages.systems[1]
    for i,g in pairs({[2]=3,[3]=4,[4]=-2}) do S.set_line_gap(0,(sy.m1-1)..":"..S.staff_id(ls[i].track,ls[i].grand_part),g) end
    ''')
    s.idle(3)
    b = to_py(s.lua.eval('MOCK.lines()'))[0][1]
    assert [x[2] for x in b] == [2, 3, 4], b
    optimize(s)
    a = to_py(s.lua.eval('MOCK.lines()'))[0][1]
    assert abs(a[0][0] - b[0][0]) < 0.01 and abs(a[-1][1] - b[-1][1]) < 0.01, (b, a)
    gaps = box_gaps(a)
    assert max(gaps) - min(gaps) < 0.02, (b, a, gaps)
    print('PASS optimizer keeps a line\'s top under hidden staves; native:', native)

PERC = '''
MOCK.setup({
 { name="Flute",items={{pos=0,len=8,notes={{0,3840,72,false}}}} },
 { name="Triangle",items={{pos=0,len=8,notes={{0,3840,81,false}}}} },
 { name="Cello",items={{pos=0,len=8,notes={{0,3840,43,false}}}} },
}, {})
MOCK.ext["ScoreEditor/page"]="1"
MOCK.ext["ScoreEditor/no_smooth"]="1"
'''

s = Session(PERC + "MOCK.native_view()")
s.idle(3)
s.lua.execute(CAPTURE + HELPERS)
s.frame('''
local S=require("score_reads")
local sy=MOCK.ST.pages.systems[1]
for i,s in ipairs(MOCK.ST.layout.staves) do
 if i>1 then S.set_line_gap(0,(sy.m1-1)..":"..S.staff_id(s.track,s.grand_part),({8,-3})[i-1]) end
end
''')
s.idle(3)
before = to_py(s.lua.eval('MOCK.staff_boxes()'))
optimize(s)
after = to_py(s.lua.eval('MOCK.staff_boxes()'))
gaps = box_gaps(after)
assert abs(after[0][0] - before[0][0]) < 0.01 and abs(after[-1][1] - before[-1][1]) < 0.01, (before, after)
assert abs(after[1][1] - after[1][0]) < 0.01, after
assert max(gaps) - min(gaps) < 0.02, (before, after, gaps)
print('PASS optimizer spaces one-line percussion by its visible line')

FIT = '''
local notes={}
for bar=0,7 do notes[#notes+1]={bar*3840,bar*3840+960,60,false} end
MOCK.setup({ { name="Flute",items={{pos=0,len=32,notes=notes}}} }, {})
MOCK.ext["ScoreEditor/page"]="1"
MOCK.ext["ScoreEditor/no_smooth"]="1"
MOCK.projext["ScoreEditor/breaks"]="1:line 2:line 3:line"
MOCK.projext["ScoreEditor/line_gaps"]="2:line=8;3:line=-3;"
'''

s = Session(FIT + "MOCK.native_view()")
s.idle(3)
s.lua.execute(CAPTURE + '''
function MOCK.page_tops()
 local out={}
 for _,sy in ipairs(MOCK.ST.pages.systems) do
  if sy.page==1 then out[#out+1]={sy.y, sy.h or MOCK.ST.layout.height, sy.m1} end
 end
 return out
end
function MOCK.page_height()                -- (a page's height for its lines, spaces: pages.rs's metrics)
 return (297 - 2 * 12) / (MOCK.ST.staff_mm / 4)
end
''')
before = to_py(s.lua.eval('MOCK.page_tops()'))
assert len(before) >= 3, before
fit_page(s)
after = to_py(s.lua.eval('MOCK.page_tops()'))
page_h = s.lua.eval('MOCK.page_height()')
assert abs(after[0][0]) < 0.02, after
assert abs(after[-1][0] + after[-1][1] - (page_h - 0.01)) < 0.03, (after, page_h)
gaps = [after[i + 1][0] - (after[i][0] + after[i][1]) for i in range(len(after) - 1)]
assert max(gaps) - min(gaps) < 0.03, (after, gaps)
print('PASS fit-to-page distributes page systems from top to bottom')

# a page each line (an orchestra's system, as the user's menutheme.rpp): nothing to spread between
# lines, so its staves are spread out instead, the same more room above each, the line down to the
# page's foot. Uneven spacing by hand kept (the same more on each gap); a short lone line left alone.
def alone_setup(n, staff_mm, extra=''):
    return f'''
require("score_undo")                             -- (the test's own edits as steps the editor keeps)
local tracks={{}}
for i=1,{n} do
 local notes={{}}
 for bar=0,7 do notes[#notes+1]={{bar*3840,bar*3840+960,55+i*2,false}} end
 tracks[i]={{name="Staff "..i,items={{{{pos=0,len=32,notes=notes}}}}}}
end
MOCK.setup(tracks,{{}})
MOCK.ext["ScoreEditor/page"]="1"
MOCK.ext["ScoreEditor/no_smooth"]="1"
MOCK.ext["ScoreEditor/staff_mm"]="{staff_mm}"
''' + extra

ALONE_HELPERS = '''
function MOCK.lines()
 local out={}
 for _,sy in ipairs(MOCK.ST.pages.systems) do out[#out+1]={sy.page, sy.y, sy.h or MOCK.ST.layout.height} end
 return out
end
function MOCK.tops(k)
 local sy=MOCK.ST.pages.systems[k]
 local fold=require("score_where").line_fold(sy,MOCK.ST.layout)
 local out={}
 for i,s in ipairs(MOCK.ST.layout.staves) do out[i]=s.top-(fold and fold.dy[i] or 0) end
 return out
end
function MOCK.page_height()                -- (a page's height for its lines, spaces: pages.rs's metrics)
 return (297 - 2 * 12) / (MOCK.ST.staff_mm / 4)
end
function MOCK.uneven()
 local S=require("score_reads")
 local sy=MOCK.ST.pages.systems[1]
 for i,s in ipairs(MOCK.ST.layout.staves) do
  if i>1 then S.set_line_gap(0,(sy.m1-1)..":"..S.staff_id(s.track,s.grand_part),({3,-1,2,0,1,0,2})[i-1]) end
 end
end
'''

def notice(s):
    return s.lua.eval("MOCK.ST.notice and MOCK.ST.notice.text or ''")

for native in (True,):                  # (the core's layout: the tools' only, docs/HOSTS.md phase 6 step 23)
    s = Session(alone_setup(8, 12) + ('MOCK.native_view()' if native else ''))
    s.idle(3)
    s.lua.execute(CAPTURE + ALONE_HELPERS)
    s.frame('MOCK.uneven()')
    s.idle(3)
    page_h = s.lua.eval('MOCK.page_height()')
    lines = to_py(s.lua.eval('MOCK.lines()'))
    pages = [l[0] for l in lines]
    assert len(lines) >= 2 and pages == list(range(1, len(lines) + 1)), lines      # (a page each line)
    assert all(0.5 * page_h <= l[2] < page_h - 1 for l in lines), (lines, page_h)
    tops0 = [to_py(s.lua.eval(f'MOCK.tops({k + 1})')) for k in range(len(lines))]
    gaps0 = s.lua.eval('MOCK.projext["ScoreEditor/line_gaps"] or ""')
    undo0 = len(s.mock.undo)
    fit_page(s)
    assert len(s.mock.undo) == undo0 + 1 and to_py(s.mock.undo)[-1] == 'Score Editor: fit systems to page', to_py(s.mock.undo)
    lines = to_py(s.lua.eval('MOCK.lines()'))
    assert [l[0] for l in lines] == pages, lines
    for k, l in enumerate(lines):
        assert abs(l[1]) < 0.02 and abs(l[1] + l[2] - (page_h - 0.01)) < 0.03, (k, lines, page_h)
        tops = to_py(s.lua.eval(f'MOCK.tops({k + 1})'))
        assert abs(tops[0] - tops0[k][0]) < 0.01, (tops, tops0[k])
        more = [(tops[i + 1] - tops[i]) - (tops0[k][i + 1] - tops0[k][i]) for i in range(len(tops) - 1)]
        assert min(more) > 1 and max(more) - min(more) < 0.02, (k, more)
    view = 'native' if native else 'Lua'
    print(f'PASS fit-to-page spreads a page\'s only line to its foot, the same more above each staff ({view} view)')

    # again: nothing to move, said so, no undo point
    fit_page(s)
    assert len(s.mock.undo) == undo0 + 1, to_py(s.mock.undo)
    assert notice(s) == 'Fit to page: the pages are filled already.', notice(s)
    # Ctrl+Z: the spacing by hand as it was
    s.keys(26)
    assert s.lua.eval('MOCK.projext["ScoreEditor/line_gaps"] or ""') == gaps0
    assert all(abs(a - b) < 0.01 for a, b in zip(to_py(s.lua.eval('MOCK.tops(1)')), tops0[0]))
    print(f'PASS fit-to-page again: a notice, no undo point; Ctrl+Z puts the spacing back ({view} view)')

    # a short lone line (two staves on a page each): left alone, said why
    s = Session(alone_setup(2, 4, 'MOCK.projext["ScoreEditor/breaks"]="3:page"\n') + ('MOCK.native_view()' if native else ''))
    s.idle(3)
    s.lua.execute(CAPTURE + ALONE_HELPERS)
    lines = to_py(s.lua.eval('MOCK.lines()'))
    assert [l[0] for l in lines] == [1, 2] and all(l[2] < 0.5 * s.lua.eval('MOCK.page_height()') for l in lines), lines
    undo0 = len(s.mock.undo)
    fit_page(s)
    assert len(s.mock.undo) == undo0 and 'only line is spread out once it fills 50%' in notice(s), (to_py(s.mock.undo), notice(s))
    print(f'PASS fit-to-page leaves a short lone line as it is, with a notice ({view} view)')

