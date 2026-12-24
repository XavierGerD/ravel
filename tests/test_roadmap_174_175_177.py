"""Contour-aware cross-staff beams, independent transposition and real layout undo/redo."""
from test_editing import Session

CAPTURE = '''for i=1,255 do local n,v=debug.getupvalue(MOCK.deferred,i)
 if not n then break end
 if n=="st" then MOCK.ST=v elseif n=="PV" then MOCK.PV=v end end'''
SETUP = '''require("score_undo")                             -- (the test's own edits as steps the editor keeps)
MOCK.setup({{name="Clarinet",items={{pos=0,len=8,notes={
 {0,240,60,false},{240,480,62,false},{480,720,64,false},{720,960,65,false}
}}}},{name="Horn",items={{pos=0,len=8,notes={{0,960,60,false}}}}}},{1})
MOCK.ext["ScoreEditor/no_smooth"]="1"
MOCK.ext["ScoreEditor/page"]="1"
'''

# Exercise the actual editor and native undo path; project ExtState itself is deliberately
# absent from mock undo snapshots, just as in REAPER.
s=Session(SETUP);s.idle();s.lua.execute(CAPTURE)
def value(key):
 return s.lua.eval(f'MOCK.projext["ScoreEditor/{key}"] or ""')
def undo():
 s.keys(26)
def redo():
 s.keys(25)
def project_edit(code):
 s.frame(code);s.idle()

original=value('staff_mm')
project_edit('reaper.SetProjExtState(0,"ScoreEditor","staff_mm","6");MOCK.reread()')
assert value('staff_mm')=="6"
undo();assert value('staff_mm')==original
redo();assert value('staff_mm')=="6"
print('PASS page setup is restored by native undo and redo')

# A single drag spanning held frames is one undo step, with all its final settings retained.
n=len(s.mock.undo)
s.frame('''require("score.editor").press({op="press",facts={kind="none",moved=true,cap=1,x=gfx.mouse_x,y=gfx.mouse_y}});gfx.mouse_cap=1
require("score_reads").set_line_gap(0,"0:{guid-2}:0",2)''')
s.frame('require("score_reads").set_line_gap(0,"0:{guid-2}:0",4)')
assert len(s.mock.undo)==n
s.frame('''require("score.editor").press({op="end"});gfx.mouse_cap=0
reaper.Undo_OnStateChangeEx("Score Editor: space between staves",8,-1)''');s.idle()
assert len(s.mock.undo)==n+1
assert '=4;' in value('line_gaps')
undo();assert value('line_gaps')==''
redo();assert '=4;' in value('line_gaps')
print('PASS a held staff-spacing drag makes one undo step and restores project layout')

for key,text in [('line_gaps','0:line=7;'),('breaks','0:page'),('hide_staves','0:{guid-2}:0'),
 ('bar_widths','0:1.4'),('bar_numbers','none'),('bar_numbers_dy','2.5'),
 ('hidden_marks','dynamic|pp|0|{guid-1}:0'),('credit_title','Title: 12;\nSecond line'),
 ('staff_mm','6'),('default_staff_gap','2'),('default_group_gap','5')]:
 old=value(key)
 s.lua.globals().new_layout_value=text
 project_edit(f'reaper.SetProjExtState(0,"ScoreEditor","{key}",new_layout_value)')
 assert value(key)==text,(key,value(key))
 undo();assert value(key)==old,(key,old,value(key))
 redo();assert value(key)==text,(key,text,value(key))
print('PASS system placement, breaks, hidden staves/marks, widths, credits and size/default gaps undo and redo')

# No-op writes must not add history; a new layout edit after undo replaces the redo branch.
n=len(s.mock.undo)
project_edit('require("score_reads").set_line_gap(0,"0:line",7)')
assert len(s.mock.undo)==n
undo();project_edit('require("score_reads").set_line_gap(0,"0:line",3)');branch=value('line_gaps');redo()
assert value('line_gaps')==branch
print('PASS no-op layout writes add no undo, and new edits replace the redo branch')

s=Session(SETUP);s.idle();s.lua.execute(CAPTURE)
base_key=s.lua.eval("MOCK.ST.layout.staves[1].key")
project_edit('''local S=require("score_reads")
S.set_transposition(MOCK.tracks[1],3,2)
reaper.SetProjExtState(0,"ScoreEditor","written","1")
MOCK.reread()''')
assert s.lua.eval('MOCK.ST.layout.staves[1].trans.semis')==3
assert s.lua.eval('MOCK.ST.layout.staves[1].key')==((base_key-3+7)%12-7)
assert s.lua.eval('MOCK.ST.layout.staves[2].trans.semis')==7
assert s.lua.eval('MOCK.tracks[1].items[1].notes[1][3]')==60
undo();assert s.lua.eval('require("score_reads").transposition(MOCK.tracks[1])') is None
redo();assert s.lua.eval('MOCK.ST.layout.staves[1].trans.semis')==3
project_edit('''require("score_reads").set_transposition(MOCK.tracks[1],0,0)
MOCK.reread()''')
assert s.lua.eval('MOCK.ST.layout.staves[1].trans.semis')==0
project_edit('''require("score_reads").set_transposition(MOCK.tracks[1],nil)
MOCK.reread()''')
assert s.lua.eval('MOCK.ST.layout.staves[1].trans.semis')==2
project_edit('reaper.SetProjExtState(0,"ScoreEditor","written","");MOCK.reread()')
assert s.lua.eval('MOCK.ST.layout.staves[1].trans') is None
assert not s.lua.eval('require("score_reads").set_transposition(MOCK.tracks[1],2.5,1)')
assert s.lua.eval('require("score_reads").transposition(MOCK.tracks[1])') is None
print('PASS independent instrument transposition, automatic/concert override, sounding MIDI and native undo/redo')

# (cross-staff beams' tilt with the contour: the core's cargo test
# cross_staff_beams_follow_staff_relative_pitch_contour, layout.rs)

# The first native undo snapshot can predate the mirror. The persisted original layout
# must restore in that case, including after closing and reopening the editor.
s=Session(SETUP);s.idle();s.lua.execute(CAPTURE)
project_edit('reaper.SetProjExtState(0,"ScoreEditor","staff_mm","6"); MOCK.reread()')
s.lua.execute('MOCK.undo_states[0][MOCK.master].ext["P_EXT:ScoreEditor.layout_state"]=nil')
undo();assert s.lua.eval('MOCK.ST.spacing')==1
redo();assert value('staff_mm')=="6"
saved=s.lua.eval('MOCK.master.ext["P_EXT:ScoreEditor.layout_state"]')
baseline=s.lua.eval('MOCK.projext["ScoreEditor/layout_baseline"]')
import json
s=Session(SETUP+f'''
MOCK.master={{ext={{["P_EXT:ScoreEditor.layout_state"]={json.dumps(saved)}}}}}
MOCK.projext["ScoreEditor/layout_baseline"]={json.dumps(baseline)}
MOCK.projext["ScoreEditor/note_spacing"]="0.3"
''')
s.idle();s.lua.execute(CAPTURE)
assert s.lua.eval('MOCK.ST.spacing')==1
assert value('staff_mm')=="6"
print('PASS first undo before the mirror exists, and reopening with the restored layout')

# Score > Instrument setup's transposition: semitones typed, either way and past an octave (the
# spelling worked out); the instrument's own value again (or empty): from its name again
s=Session(SETUP);s.idle();s.lua.execute(CAPTURE)
s.lua.execute("MOCK.PV.setup_open()")
assert s.setup_text(2,"name")=="Horn" and s.setup_text(3,"name") is None
trans=lambda i: s.lua.eval(f'(function() local t = require("score_reads").transposition(MOCK.tracks[{i}]); return t and (t.semis .. ":" .. t.steps) end)()')
def typed(v, row=1):
    s.lua.execute(f'MOCK.user_input="{v}"');s.setup_cell(row,"trans");s.frame()
typed("3");assert trans(1)=="3:2"
typed("-2");assert trans(1)=="-2:-1"
typed("+19");assert trans(1)=="19:11"
typed("-27");assert trans(1)=="-27:-16"
assert trans(2) is None
text=lambda: s.setup_text(1,"trans")
assert text()=="-27 *", text()
typed("2");assert trans(1) is None and text()=="+2", (trans(1), text())          # (a clarinet's own: B-flat)
typed("-27");typed("");assert trans(1) is None
n=len(s.mock.undo)
typed("2.5")
assert len(s.mock.undo)==n and trans(1) is None
assert s.lua.eval('MOCK.dialog_state() and MOCK.dialog_state().error')   # (said in its dialog)
print('PASS instrument transposition typed in semitones (any size, either way), back to its own value: none set, invalid input rejected')
