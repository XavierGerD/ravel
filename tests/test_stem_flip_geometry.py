"""Stem flips preserve layout and reflect the beam's distance from its noteheads."""
from test_editing import Session
from luaenv import to_py

# (the core's layout: each stemmed event by tick, its stem's side and its length
# past its noteheads, the far one from its tip; > 0 when the stem shows)
# a beam's or a flag's notes (beam_notes), and where one is drawn on the screen (note_screen_y)
NOTES = '''
local Q = require("score_query")
function beam_notes(m, lay)
 local at = Q.notes(lay, {ids=true, staff=m.staff, tick=m.tick, voice=m.voice or 1})
 if m.kind == "flag" or not at[1] then return at end
 local out, last = {}, nil
 for _, mt in ipairs(lay.mticks) do if m.tick >= mt.start and m.tick < mt.start + mt.len then last = mt.start + mt.len end end
 for _, h in ipairs(Q.notes(lay, {ids=true, staff=m.staff, voice=m.voice or 1, t1=m.tick, t2=last})) do
  if h.ev.beam_group == at[1].ev.beam_group then out[#out+1] = h end
 end
 return out
end
function note_screen_y(h)
 local PV, st = MOCK.PV, MOCK.ST
 local x, y = (h.x1 + h.x2) / 2, (h.y1 + h.y2) / 2
 if not (st.page and st.pages) then return select(2, require("score_where").screen_of(x, y)) end
 local sy = require("score_where").system_of(x)
 local fold = require("score_where").line_fold(sy, st.layout)
 local _, _, _, _, _, oy = require("score_where").system_rect(sy)
 return oy + (y - (fold and fold.dy[h.staff + (h.ev.cross or 0)] or 0)) * st.sp
end
'''
STEMS = '''(function()
 local by = {}
 for _,h in ipairs(require("score_query").notes(MOCK.ST.layout, {})) do
  local ev, y = h.ev, (h.y1 + h.y2) / 2
  if ev.stem and ev.tip then
   local e = by[ev.tick] or { tick = ev.tick, stem = ev.stem, tip = ev.tip, lo = y, hi = y }
   e.lo, e.hi = math.min(e.lo, y), math.max(e.hi, y)
   by[ev.tick] = e
  end
 end
 local out = {}
 for _, e in pairs(by) do out[#out+1] = { tick = e.tick, stem = e.stem, h = e.stem == "up" and e.hi - e.tip or e.tip - e.lo } end
 table.sort(out, function(a, b) return a.tick < b.tick end)
 return out end)()'''
CAPTURE = '''for i=1,255 do local n,v=debug.getupvalue(MOCK.deferred,i)
 if not n then break end
 if n=="st" then MOCK.ST=v elseif n=="PV" then MOCK.PV=v end end''' + NOTES
SETUP = '''
MOCK.setup({{name="Flute",items={{pos=0,len=8,notes={
 {0,240,84,true},{240,480,86,true},{480,720,88,true},{720,960,89,true},
 {1920,2400,84,true},{2880,3840,84,true}
}}}}},{1})
MOCK.ext["ScoreEditor/no_smooth"]="1"
'''


def layout(s):
    return to_py(s.lua.eval('''(function()
 local st=MOCK.ST; local out={tops={},systems={}}
 for _,staff in ipairs(st.layout.staves) do out.tops[#out.tops+1]=staff.top end
 for _,sy in ipairs(st.pages and st.pages.systems or {}) do out.systems[#out.systems+1]={sy.page,sy.y,sy.h or st.layout.height} end
 return out end)()'''))


def geometry(s):
    return to_py(s.lua.eval('''(function()
 local PV,st=MOCK.PV,MOCK.ST
 local out={}
 for _,m in ipairs(require("score_query").marks(st.layout,{kinds={beam=true,flag=true}})) do
  local notes=beam_notes(m,st.layout)
  local t1,t2=math.huge,-math.huge
  for _,h in ipairs(notes) do t1=math.min(t1,h.ev.tick);t2=math.max(t2,h.ev.tick) end
  for k=1,#m.anchors/2 do
   local t=k==1 and t1 or t2
   local top,bottom=math.huge,-math.huge
   for _,h in ipairs(notes) do if h.ev.tick==t then
    local y=note_screen_y(h);top=math.min(top,y);bottom=math.max(bottom,y)
   end end
   local _,y=require("score_where").anchor_screen(m,k)
   out[#out+1]={kind=m.kind,tick=m.tick,k=k,head=(top+bottom)/2,distance=y-(top+bottom)/2}
  end
 end
 return out end)()'''))

for page,native in ((False,False),(True,False),(True,True)):
 s=Session(SETUP+f'MOCK.ext["ScoreEditor/page"]="{int(page)}"\n'+('MOCK.native_view()' if native else ''))
 s.idle();s.lua.execute(CAPTURE)
 # Include hand-edited beam height/angle and flag length, not only default engraving.
 s.frame('''local S,tr=require("score_reads"),MOCK.tracks[1]
 S.set_mark_offset(tr,"marks_dy","beam:0:1.1",1.25)
 S.set_mark_offset(tr,"marks_dy","beam:0:1.2",-0.75)
 S.set_mark_offset(tr,"marks_dy","stem:1920:1",2)
 MOCK.reread()''')
 s.idle()
 before=geometry(s); original=layout(s)
 assert len(before)>=3, before
 undo=len(s.mock.undo)
 s.keys(ord('x'))
 after=geometry(s)
 assert layout(s)==original, ('X shifted layout',original,layout(s))
 for a,b in zip(before,after):
  assert abs(a['head']-b['head'])<1e-6
  assert abs(a['distance']+b['distance'])<0.01, ('X failed to mirror',a,b)
 assert len(s.mock.undo)==undo+1
 s.keys(ord('x'))
 restored=geometry(s)
 assert layout(s)==original
 for a,b in zip(before,restored):
  assert abs(a['distance']-b['distance'])<0.01, ('second X failed to restore',a,b)
 print('PASS X mirrors beam/flag distances and a second X restores them without layout movement; native:',native)

# Plain quarter-note stems use the same default length on either side too.
s=Session(SETUP)
s.idle();s.lua.execute(CAPTURE)
def quarter_tip():
 return s.lua.eval('''(function()
  for _,h in ipairs(require("score_query").notes(MOCK.ST.layout, {})) do
   if h.ev.tick==2880 then return h.ev.tip end
  end end)()''')
def quarter_head():
 return s.lua.eval('''(function()
  for _,h in ipairs(require("score_query").notes(MOCK.ST.layout, {})) do if h.ev.tick==2880 then return (h.y1+h.y2)/2 end end
 end)()''')
before=quarter_tip();head=quarter_head();base=layout(s)
s.keys(ord('x'))
assert abs((quarter_tip()-head)+(before-head))<1e-6
assert layout(s)==base
s.keys(ord('x'))
assert abs(quarter_tip()-before)<1e-6
print('PASS quarter-note stem length mirrors without moving its staff')

# Cross-staff endpoints mirror around their own chords under either staff gap.
CROSSED = SETUP.replace('name="Flute"','name="Piano"').replace('84,true','72,true').replace('86,true','74,true').replace('88,true','76,true').replace('89,true','77,true').replace('{2880,3840,72,true}', '{0,3840,36,false}')
for native in (False, True):
 for mixed in (False, True):
  for gap in (-6, 6):
   crosses='240:1 720:1 1920:1' if mixed else '0:1 240:1 480:1 720:1 1920:1'
   setup=CROSSED+f'''MOCK.tracks[1].items[1].take.ext={{["P_EXT:ScoreEditor.cross"]="{crosses}"}}
MOCK.ext["ScoreEditor/page"]="1"
MOCK.projext["ScoreEditor/line_gaps"]="0:{{guid-1}}:2={gap};"
'''+('MOCK.native_view()' if native else '')
   s=Session(setup);s.idle();s.lua.execute(CAPTURE)
   original=layout(s);before=geometry(s)
   s.keys(ord('x'));after=geometry(s)
   assert layout(s)==original
   for a,b in zip(before,after):
    assert abs(a['head']-b['head'])<1e-6
    assert abs(a['distance']+b['distance'])<0.01, (native,mixed,gap,a,b)
   s.keys(ord('x'));restored=geometry(s)
   assert layout(s)==original
   for a,b in zip(before,restored):
    assert abs(a['distance']-b['distance'])<0.01, (native,mixed,gap,a,b)
   print('PASS cross-staff X mirrors twice without moving layout; native:',native,'mixed:',mixed,'gap:',gap)

# Previously written stem overrides on unselected chords must not defeat a beam flip.
# Check actual stem rectangles as well as anchors: a negative height makes a stem vanish.
for page,native in ((False,False),(True,False),(True,True)):
 for override in ('u','d'):
  for selected in (0,1):
   setup='''MOCK.setup({{name="Flute",items={{pos=0,len=8,notes={
    {0,480,72,false},{480,960,74,false},{1920,2400,76,false},{2400,2880,77,false}
   }}}}},{1})
   MOCK.ext["ScoreEditor/no_smooth"]="1"
   '''+f'''MOCK.ext["ScoreEditor/page"]="{int(page)}"
   MOCK.tracks[1].items[1].notes[{selected+1}][4]=true
   MOCK.tracks[1].items[1].take.ext={{["P_EXT:ScoreEditor.notation"]="0:{override} 480:{override}"}}
   '''+('MOCK.native_view()' if native else '')
   # (the Lua's layout, its prims read here, on the native view too: without the core, as the
   # native view was before the core laid out its pages; the Lua engine's, gone with it)
   import os
   if not page:                    # (pages only: the long view goes with the Lua engine)
    continue
   was=os.environ.get("SCORE_CORE");os.environ["SCORE_CORE"]=(was or "")
   s=Session(setup)
   os.environ["SCORE_CORE"]=was or ""
   s.idle();s.lua.execute(CAPTURE)
   def stems():
    # (the core's layout: each chord's stem, from its events)
    return to_py(s.lua.eval(STEMS)) or []
   before=geometry(s);base=layout(s);initial=stems();undo=len(s.mock.undo)
   assert len(initial)==4, initial
   for turn in (1,2):
    s.keys(ord('x'))
    actual=stems();distances=geometry(s)
    assert len(actual)==len(initial)
    for old,new in zip(initial,actual):
     assert new['h']>0, ('stem disappeared',page,native,override,selected,turn,new)
     if old['tick']<960:
      expected=('down' if old['stem']=='up' else 'up') if turn==1 else old['stem']
     else: expected=old['stem']
     assert new['stem']==expected,(old,new,turn)
    for old,new in zip(before,distances):
     sign=-1 if old['tick']==0 and turn==1 else 1
     assert abs(new['distance']-sign*old['distance'])<0.01,(old,new)
    assert layout(s)==base
    assert len(s.mock.undo)==undo+turn
    assert [n[3] for n in to_py(s.notes())]==[selected==0,selected==1,False,False]
 print('PASS X keeps stems visible with prior overrides and a partial beam selection; page:',page,'native:',native)

# A tied source note can participate in chords with different automatic directions.
# Flipping the shared notation flag must not invert the geometry of an unchanged piece.
s=Session('''MOCK.setup({{name="Flute",items={{pos=0,len=8,notes={
 {960,1200,50,true},{720,1680,79,false},{720,960,88,true},{1920,2880,70,true},
 {240,720,55,false},{960,1920,60,true},{720,1200,86,true}
}}}}},{1});MOCK.ext["ScoreEditor/no_smooth"]="1"''')
s.idle();s.lua.execute(CAPTURE)
for _ in range(2):
 s.keys(ord('x'))
 # (the core's layout: every stemmed event's stem past its heads)
 got = to_py(s.lua.eval(STEMS)) or []
 assert got and all(e['h'] > 0 for e in got), ('a tied piece lost its stem after X', got)
print('PASS tied pieces retain visible stems when their shared override changes')
