"""Beam drags follow screen coordinates on folded and expanded page systems."""
from test_editing import Session
from luaenv import to_py

CAPTURE = '''for i=1,255 do local n,v=debug.getupvalue(MOCK.deferred,i)
 if not n then break end
 if n=="st" then MOCK.ST=v elseif n=="PV" then MOCK.PV=v end end'''
SETUP = '''
MOCK.setup({{name="Piano",items={{pos=0,len=8,notes={
 {0,240,72,false},{240,480,74,false},{480,720,76,false},{720,960,77,false},{0,3840,36,false}
}}}}},{1})
MOCK.tracks[1].items[1].take.ext = {["P_EXT:ScoreEditor.cross"]="240:1 720:1"}
MOCK.ext["ScoreEditor/page"]="1"
MOCK.ext["ScoreEditor/no_smooth"]="1"
'''

def beam(s):
    return to_py(s.lua.eval('''(function()
 local st,PV=MOCK.ST,MOCK.PV
 local found
 for _,m in ipairs(require("score_query").marks(st.layout,{kinds={beam=true}})) do
  if m.bm then found=m; break end end
 assert(found,"missing cross-staff beam")
 local x1,y1=require("score_where").anchor_screen(found,1)
 local x2,y2=require("score_where").anchor_screen(found,2)
 local h=found.hit
 local x,y=(h[1]+h[3])/2,(h[2]+h[4])/2
 local sy=require("score_where").system_of(x)
 local fold=require("score_where").line_fold(sy,st.layout)
 local _,_,_,_,ox,oy=require("score_where").system_rect(sy)
 return {x1,y1,x2,y2,ox+x*st.sp,oy+(y-(fold and require("score_where").beam_dy(found,0.5,fold) or 0))*st.sp}
 end)()'''))

for native in (False,True):
 for gap in (-6,0,6):
    s=Session(SETUP + f'MOCK.projext["ScoreEditor/line_gaps"]="0:{{guid-1}}:2={gap};"' + ('MOCK.native_view()' if native else ''))
    s.idle();s.lua.execute(CAPTURE)
    before=beam(s)
    s.click((before[4],before[5]))
    assert s.lua.eval('MOCK.ST.sel_mark and MOCK.ST.sel_mark.kind')=='beam'
    delta=18
    # A diagonal body drag still controls height. Check each held frame, not only release.
    s.frame(f"gfx.mouse_x,gfx.mouse_y={before[4]},{before[5]};gfx.mouse_cap=1")
    for step in range(1,5):
      amount=delta*step/4
      s.frame(f"gfx.mouse_x,gfx.mouse_y={before[4]+step*8},{before[5]+amount}")
      live=beam(s)
      for end in (1,3):
        assert abs(live[end]-before[end]-amount)<1.5, ('live beam',native,gap,before,live,amount)
    s.frame("gfx.mouse_cap=0");s.idle()
    after=beam(s)
    for end in (1,3):
      assert abs(after[end]-before[end]-delta)<1.5, ('whole beam',native,gap,before,after)
    # Moving just the last endpoint keeps the first endpoint in place.
    s.drag((after[2],after[3]),(after[2],after[3]-12))
    tilted=beam(s)
    assert abs(tilted[1]-after[1])<1.5, ('fixed anchor moved',native,gap,after,tilted)
    assert abs(tilted[3]-after[3]+12)<1.5, ('anchor did not track mouse',native,gap,after,tilted)
    assert (to_py(s.mock.undo) or [])[-2:]==['Score Editor: move beam']*2
    print('PASS cross-staff beam and endpoint follow the mouse; native:',native,'gap:',gap)
