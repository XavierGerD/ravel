"""Moving a beam across its notes flips and persists stems without a beam-position jump."""
from test_editing import Session
from luaenv import to_py

CAPTURE = '''for i=1,255 do local n,v=debug.getupvalue(MOCK.deferred,i)
 if not n then break end
 if n=="st" then MOCK.ST=v elseif n=="PV" then MOCK.PV=v end end'''
PLAIN = '''
MOCK.setup({{name="Flute",items={{pos=0,len=8,notes={
 {0,240,60,false},{240,480,62,false},{480,720,64,false},{720,960,65,false}
}}}}},{1})
MOCK.ext["ScoreEditor/no_smooth"]="1"
'''
CROSSED = '''
MOCK.setup({{name="Piano",items={{pos=0,len=8,notes={
 {0,240,72,false},{240,480,74,false},{480,720,76,false},{720,960,77,false},{0,3840,36,false}
}}}}},{1})
MOCK.tracks[1].items[1].take.ext={["P_EXT:ScoreEditor.cross"]="0:1 240:1 480:1 720:1"}
MOCK.ext["ScoreEditor/no_smooth"]="1"
'''


def beam(s):
    return to_py(s.lua.eval('''(function()
 local Q,st,PV=require("score_query"),MOCK.ST,MOCK.PV
 local m=Q.marks(st.layout,{kinds={beam=true}})[1]
 local x1,y1=require("score_where").anchor_screen(m,1)
 local x2,y2=require("score_where").anchor_screen(m,2)
 local first=Q.notes(st.layout,{staff=m.staff,tick=m.tick})[1]
 return {x1,y1,x2,y2,first.ev.stem,m.staff}
 end)()'''))

for native in (False,True):
 for crossed,gap in ((False,0),(True,6),(True,-6),("mixed",6),("mixed",-6)):
  setup=CROSSED if crossed else PLAIN
  if crossed == "mixed": setup=setup.replace("0:1 240:1 480:1 720:1", "240:1 720:1")
  setup+='MOCK.ext["ScoreEditor/page"]="1"\n'
  if crossed: setup+=f'MOCK.projext["ScoreEditor/line_gaps"]="0:{{guid-1}}:2={gap};"\n'
  if native: setup+='MOCK.native_view()\n'
  s=Session(setup);s.idle();s.lua.execute(CAPTURE)
  layout_before=to_py(s.lua.eval('(function() local st=MOCK.ST;local out={} for _,staff in ipairs(st.layout.staves) do out[#out+1]=staff.top end for _,sy in ipairs(st.pages.systems) do out[#out+1]=sy.y;out[#out+1]=sy.h or st.layout.height end return out end)()'))
  before=beam(s)
  x,y=(before[0]+before[2])/2,(before[1]+before[3])/2
  s.click((x,y))
  assert s.lua.eval('MOCK.ST.sel_mark and MOCK.ST.sel_mark.kind')=='beam'
  sp=s.lua.eval('MOCK.ST.sp')
  initial=before[4]
  # Cross to the opposite side, then return to the original side in the same gesture.
  delta=12*sp*(1 if initial=='up' else -1)
  s.frame(f'gfx.mouse_x,gfx.mouse_y={x},{y};gfx.mouse_cap=1')
  for target in (delta,0):
   start=0 if target else delta
   for step in range(1,9):
    amount=start+(target-start)*step/8
    s.frame(f'gfx.mouse_y={y+amount}')
    actual=beam(s)
    layout_now=to_py(s.lua.eval('(function() local st=MOCK.ST;local out={} for _,staff in ipairs(st.layout.staves) do out[#out+1]=staff.top end for _,sy in ipairs(st.pages.systems) do out[#out+1]=sy.y;out[#out+1]=sy.h or st.layout.height end return out end)()'))
    assert layout_now==layout_before, ('drag flip shifted layout',layout_before,layout_now)
    assert abs((actual[1]+actual[3])/2-y-amount)<2, ('beam jumped',native,crossed,initial,amount,before,actual)
   expected=('down' if initial=='up' else 'up') if target else initial
   assert beam(s)[4]==expected, ('stem did not flip',native,crossed,beam(s),expected)
   for _ in range(3): s.frame()
   assert beam(s)[4]==expected, 'stationary beam oscillated'
  s.frame('gfx.mouse_cap=0');s.idle()
  assert len(s.mock.undo)==1, to_py(s.mock.undo)
  assert s.lua.eval("MOCK.undo_flags[#MOCK.undo_flags]")==5
  # The final stem choice is a written override, not only an ephemeral preview.
  flags=s.lua.eval('MOCK.tracks[1].items[1].take.ext["P_EXT:ScoreEditor.notation"]')
  assert (':u' if initial=='up' else ':d') in flags, flags
  assert abs((beam(s)[1]+beam(s)[3])/2-y)<2
  print('PASS beam crosses notes, flips both ways live, stays under mouse and saves one undo; native:',native,'crossed:',crossed)
