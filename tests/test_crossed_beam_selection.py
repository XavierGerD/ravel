"""Select beams/flags where their crossed notes draw them, not on their owning staff."""
from test_editing import Session
from luaenv import to_py

CAPTURE = '''for i=1,255 do local n,v=debug.getupvalue(MOCK.deferred,i)
 if not n then break end
 if n=="st" then MOCK.ST=v elseif n=="PV" then MOCK.PV=v end end'''
SETUP = '''
MOCK.setup({{name="Piano",items={{pos=0,len=8,notes={
 {0,240,72,false},{240,480,74,false},{480,720,76,false},{720,960,77,false},
 {1920,2400,72,false},{0,3840,36,false}
}}}}},{1})
MOCK.tracks[1].items[1].take.ext = {["P_EXT:ScoreEditor.cross"]="0:1 240:1 480:1 720:1 1920:1"}
MOCK.ext["ScoreEditor/page"]="1"
MOCK.ext["ScoreEditor/no_smooth"]="1"
'''

SETUP_UP = SETUP.replace('72,false},{240,480,74,false},{480,720,76,false},{720,960,77,false}',
                         '48,false},{240,480,50,false},{480,720,52,false},{720,960,53,false}') \
                .replace('{1920,2400,72,false},{0,3840,36,false}', '{1920,2400,48,false},{0,3840,72,false}') \
                .replace('0:1 240:1 480:1 720:1 1920:1', '0:-1 240:-1 480:-1 720:-1 1920:-1')
for direction, setup, drawn_staff, owner in [('down', SETUP, 2, 'upper'), ('up', SETUP_UP, 1, 'lower')]:
 for native in (False, True):
  for gap in (-6, 6):
   for kind in ('beam', 'flag'):
    s=Session(setup + f'MOCK.projext["ScoreEditor/line_gaps"]="0:{{guid-1}}:2={gap};"' + ('MOCK.native_view()' if native else ''))
    s.idle(); s.lua.execute(CAPTURE)
    # The whole group is crossed to the lower staff. Apply the same staff offset as
    # its drawn primitives rather than deriving coordinates from the hit-testing helper.
    s.lua.execute(f'MOCK.kind = "{kind}"; MOCK.drawn_staff = {drawn_staff}')
    where=to_py(s.lua.eval('''(function()
     local st,PV=MOCK.ST,MOCK.PV
     local m=require("score_query").marks(st.layout,{kinds={[MOCK.kind]=true}})[1]
     assert(m and not m.bm)
     local h=m.hit
     local x=h and (h[1]+h[3])/2 or (m.x1+m.x2)/2
     local y=h and (h[2]+h[4])/2 or (m.y1+m.y2)/2
     local sy=require("score_where").system_of(x)
     local f=require("score_where").line_fold(sy,st.layout)
     local _,_,_,_,ox,oy=require("score_where").system_rect(sy)
     return {ox+x*st.sp,oy+(y-f.dy[MOCK.drawn_staff])*st.sp}
    end)()'''))
    s.click(where)
    assert s.lua.eval('MOCK.ST.sel_mark and MOCK.ST.sel_mark.kind')==kind, (native,gap,kind,where)
    # Endpoint handles must use the same displayed staff after selection.
    anchor=to_py(s.lua.eval('''(function()
     local m=MOCK.ST.sel_mark
     local sy=require("score_where").system_of(m.anchors[1])
     local fold=require("score_where").line_fold(sy,MOCK.ST.layout)
     local _,_,_,_,ox,oy=require("score_where").system_rect(sy)
     return {ox+m.anchors[1]*MOCK.ST.sp,oy+(m.anchors[2]-fold.dy[MOCK.drawn_staff])*MOCK.ST.sp}
    end)()'''))
    s.drag(anchor,(anchor[0],anchor[1]+9))
    assert (to_py(s.mock.undo) or [])[-1]=='Score Editor: move '+('beam' if kind=='beam' else 'stem')
    assert s.lua.eval(f'MOCK.tracks[1].ext["P_EXT:ScoreEditor.marks_dy_{owner}"]'), 'offset must stay with owning staff'
    print('PASS crossed',kind,'selects at its drawn position and its handle drags; native:',native,'gap:',gap,'crossing:',direction)
