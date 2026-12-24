"""Remaining roadmap bugs, with SVG export checked last."""
from test_editing import Session
from luaenv import runtime, to_py

# (the Lua engine's model and layout; the core's: layout.rs's cargo test
# cross_staff_stem_overrides_survive_layout)
lua = runtime()

CAPTURE = '''for i = 1, 255 do
 local n, v = debug.getupvalue(MOCK.deferred, i)
 if not n then break end
 if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end
end'''
# the first staff's chords' stems in bar 1 (the eighths at 0 and 480), by tick
STEMS_0 = '''(function() local by, out = {}, {}
 for _, h in ipairs(require("score_query").notes(MOCK.ST.layout, {})) do
  local e = h.ev
  if e.kind == "chord" and e.tick < 960 and h.note and h.note.pitch >= 60 then by[e.tick] = e.stem end
 end
 for _, t in ipairs({ 0, 480 }) do out[#out+1] = by[t] end
 return out end)()'''
for mixed in (False, True):
 s = Session('''MOCK.setup({{name="Piano",items={{pos=0,len=8,notes={
 {0,480,72,true},{480,960,74,false},{0,3840,36,false}}}}}},{1})
 MOCK.ext["ScoreEditor/no_smooth"]="1"''')
 s.idle(); s.lua.execute(CAPTURE)
 s.frame(f'''
 local take = MOCK.tracks[1].items[1].take
 if {str(not mixed).lower()} then
  local _, count = reaper.MIDI_CountEvts(take)
  for i=0,count-1 do local _,_,_,_,_,_,p = reaper.MIDI_GetNote(take,i)
   reaper.MIDI_SetNote(take,i,p>=60) end
 end
 MOCK.PV.act("cross", {{ dir = 1 }})
 local _, count = reaper.MIDI_CountEvts(take)
 for i=0,count-1 do local _,_,_,_,_,_,p = reaper.MIDI_GetNote(take,i)
  reaper.MIDI_SetNote(take,i,p>=60) end
 MOCK.reread()
 ''')
 s.idle()
 s.keys(ord('x'))
 first = to_py(s.lua.eval(STEMS_0))
 s.keys(ord('x'))
 second = to_py(s.lua.eval(STEMS_0))
 assert len(first)==len(second)==2 and all(a!=b for a,b in zip(first,second)), (first,second)
 print('PASS 187: X flips and flips back crossed stems; mixed:', mixed)

HIDDEN = '''
MOCK.setup({
 {name="Flute",items={{pos=0,len=16,notes={}}}},
 {name="Oboe",items={{pos=0,len=16,notes={{0,960,72,false}}}}},
 {name="Clarinet",items={{pos=0,len=16,notes={}}}}
}, {})
MOCK.ext["ScoreEditor/page"]="1"
MOCK.ext["ScoreEditor/no_smooth"]="1"
MOCK.projext["ScoreEditor/hide_staves"]="0:{guid-1}:0"
MOCK.projext["ScoreEditor/line_gaps"]="0:{guid-2}:0=-5;0:{guid-3}:0=3;999:line=-1;"
'''
for native in (True,):                 # (the core's pages: showing a staff is the core's alone, docs/HOSTS.md phase 6 step 23)
 s = Session(HIDDEN + ('MOCK.native_view()' if native else ''))
 s.idle()
 s.lua.execute(CAPTURE)
 s.frame('''local sy = MOCK.ST.pages.systems[1]
 assert(sy.hidden[1]); MOCK.PV.act("show_staff", {line=1,first=1,last=1})''')
 s.idle()
 gaps = to_py(s.lua.eval('require("score_reads").line_gaps(0)'))
 assert '0:{guid-2}:0' not in gaps and gaps['0:{guid-3}:0'] == 3 and gaps['999:line'] == -1, gaps
 assert not s.lua.eval('MOCK.ST.pages.systems[1].hidden and MOCK.ST.pages.systems[1].hidden[1]')
 assert len(s.mock.undo) == 1
 print('PASS 189: showing a staff restores compressed spacing and preserves extra room; native:', native)

SETUP = '''
local notes = {}
for i = 0, 7 do notes[#notes+1] = {i*480,(i+1)*480,72+i%4,true} end
MOCK.setup({{name="Flute",items={{pos=0,len=8,notes=notes}}}}, {1})
MOCK.ext["ScoreEditor/no_smooth"]="1"
'''
s = Session(SETUP)
s.idle()
s.lua.execute(CAPTURE)
s.frame('''
local S = require("score_reads")
local tr, take = MOCK.tracks[1], MOCK.tracks[1].items[1].take
MOCK.PV.act("look", { kind = "stem", value = "d" })
MOCK.PV.act("look", { kind = "beam", value = "together" })
S.set_mark_offset(tr,"marks_dy","beam:0:1.1",-1.25)
S.set_mark_offset(tr,"marks_dy","beam:0:1.2",2.5)
S.set_mark_offset(tr,"marks_dy","stem:960:1",0.75)
S.set_mark_offset(tr,"marks_dy","artic:0:accent",-0.5)
S.toggle_slur_flip(tr,"slurs",0)
S.set_slur_shape(tr,"slurs",0,{0,1,0,2,0,3,0,4})
S.set_lyric(tr,0,"Hel",true,false)
S.set_lyric(tr,480,"lo",false,true)
S.ext_set(tr,"unused", "unchanged")
S.set_hidden_marks(0,{["artic|accent|0|{guid-1}:0"]=true})
reaper.GetSetMediaItemTakeInfo_String(take,"P_EXT:ScoreEditor.spell","0:72:6",true)
MOCK.reread()
''')
s.idle()
s.keys(3)  # copy
s.keys(ord('r'))
s.keys(ord('r'))
for first in (3840, 7680):
 s.lua.execute(f'MOCK.destination = {first}')
 s.lua.execute('''
 local S, tr, t = require("score_reads"), MOCK.tracks[1], MOCK.destination
 local offsets = S.mark_offsets(tr,"marks_dy")
 assert(offsets["beam:"..t..":1.1"] == -1.25)
 assert(offsets["beam:"..t..":1.2"] == 2.5)
 assert(offsets["stem:"..(t+960)..":1"] == 0.75)
 assert(offsets["artic:"..t..":accent"] == -0.5)
 assert(S.slur_flips(tr,"slurs")[t])
 assert(S.slur_shapes(tr,"slurs")[t][8] == 4)
 local lyrics = S.lyrics(tr)
 local found = false
 for _, l in ipairs(lyrics) do if l.tick == t then assert(l.text=="Hel" and l.hyphen); found=true end end
 assert(found)
 assert(S.hidden_marks(0)["artic|accent|"..t.."|{guid-1}:0"])
 local take = MOCK.tracks[1].items[1].take
 assert(S.looks(take)[tostring(t)]:find("d"))
 assert(S.spellings(take)[t..":72"] == 6)
 ''')
print('PASS 190: repeat preserves beam ends, stem/articulation offsets, slur shape/side, lyrics, hidden marks, stems and spelling')
# Paste the clipboard over the first repeated bar: stale destination overrides must disappear.
s.frame('''
local take = MOCK.tracks[1].items[1].take
reaper.MIDI_SelectAll(take,false)
local _, count = reaper.MIDI_CountEvts(take)
for i=0,count-1 do local _,_,_,start = reaper.MIDI_GetNote(take,i)
 if start == 3840 then reaper.MIDI_SetNote(take,i,true) end end
require("score_reads").set_mark_offset(MOCK.tracks[1],"marks_dy","beam:3840:1.1",9)
MOCK.reread()
''')
s.idle()
s.keys(22)
assert s.lua.eval('require("score_reads").mark_offsets(MOCK.tracks[1],"marks_dy")["beam:3840:1.1"]') == -1.25
print('PASS 190: clipboard paste replaces the destination beam geometry')

# Attached grace notes and played ornaments keep their notation metadata too.
s = Session('MOCK.setup({{name="Flute",items={{pos=0,len=8,notes={{960,1920,72,true}}}}}},{1})')
s.idle(3); s.lua.execute(CAPTURE); s.lua.execute('MOCK.PV.act("grace")')
s.idle(); s.keys(ord('r'))
assert s.lua.eval('require("score_reads").graces(MOCK.tracks[1].items[1].take)[1800]') == 'a'
s = Session('MOCK.setup({{name="Flute",items={{pos=0,len=8,notes={{0,960,72,true}}}}}},{1})')
s.idle(3); s.lua.execute(CAPTURE); s.lua.execute('MOCK.PV.act("ornament", { kind = "mo" })')
s.idle(); s.keys(ord('r'))
assert s.lua.eval('(require("score_reads").ornaments(MOCK.tracks[1].items[1].take))[960]') == 'mo'
print('PASS 190: attached grace notes and ornaments survive repeat')

s = Session(SETUP)
s.idle(); s.lua.execute(CAPTURE)
s.frame('''local S, tr = require("score_reads"), MOCK.tracks[1]
 S.scale_bar_widths(0,{0},1.5)
 S.set_breaks(0,{[0]="line"})
 S.set_clef_change(tr,"clefs",960,"bass")
 S.set_ottava(tr,"ottava",0,3840,1)
 MOCK.reread()''')
s.idle()
s.lua.execute('local at = {staff=1,bar=0}; MOCK.ST.sel_bars={a=at,b=at}')
s.keys(ord('r'))
assert s.lua.eval('require("score_reads").bar_widths(0)[3840]') == 1.5
assert s.lua.eval('load(reaper.ScoreCore_ProjectRead("breaks"))()[1]') == 'line'
changes = to_py(s.lua.eval('require("score_reads").clef_changes(MOCK.tracks[1],"clefs")'))
assert any(c['tick']==4800 and c['clef']=='bass' for c in changes), changes
ottavas = to_py(s.lua.eval('require("score_reads").ottavas(MOCK.tracks[1],"ottava")'))
assert any(o['t1']==3840 and o['t2']==7680 and o['dir']==1 for o in ottavas), ottavas
print('PASS 190: repeated bars preserve widths, line breaks, clef changes and ottava lines')

# SVG is deliberately last. The core's layout (the Lua engine off): its pages drawn and written by
# the core (export.rs), the live layout left as it was, nothing laid out again.
import tempfile
import xml.etree.ElementTree as ET
from pathlib import Path
with tempfile.TemporaryDirectory() as directory:
 s = Session(SETUP + 'MOCK.ext["ScoreEditor/page"]="1"')
 s.idle()
 s.lua.execute(CAPTURE)
 path = (Path(directory) / 'score').as_posix()
 s.lua.execute(f'MOCK.user_input = "{path}|svg"')
 s.lua.execute('''
 local st = MOCK.ST
 assert(st.layout and st.layout.core, "not the core's layout")
 MOCK.saved_layout, MOCK.saved_pages = st.layout, st.pages
 local frame, layout = reaper.ScoreCore_EditorFrame, reaper.ScoreCore_Layout
 function reaper.ScoreCore_EditorFrame() error("export must not lay the score out again") end
 function reaper.ScoreCore_Layout() error("export must not lay the score out again") end
 MOCK.ribbon('export')
 reaper.ScoreCore_EditorFrame, reaper.ScoreCore_Layout = frame, layout
 assert(st.layout == MOCK.saved_layout and st.pages == MOCK.saved_pages, "export changed the live layout")
 ''')
 file = Path(directory) / 'score.svg'
 assert file.exists(), (s.mock.last_message, s.lua.eval('MOCK.ST.notice and MOCK.ST.notice.text'))
 tree = ET.parse(file)
 ns = {'s': 'http://www.w3.org/2000/svg'}
 assert len(tree.findall('.//s:rect', ns)) > 10
 notehead = chr(int(runtime().eval('(require("score_glyphs")).glyphs.noteheadBlack.cp')))   # (Leland's, SMuFL)
 assert any(notehead in (t.text or '') for t in tree.findall('.//s:text', ns))
 print('PASS 186: SVG export of the core layout, by the core, the live view as it was')
 file.unlink()
 s.lua.execute('''MOCK.user_input=nil; MOCK.ribbon('export')
 assert(MOCK.ST.layout==MOCK.saved_layout and MOCK.ST.pages==MOCK.saved_pages)''')
 assert not file.exists()
 print('PASS 186: cancelling the export writes nothing, the layout as it was')
