"""The editor's state owned by the core (core/score_core/src/editor.rs, score/editor.lua:
docs/HOSTS.md phase 7 step 3, its first part): the script's `st` reads and writes the view's
scroll and zoom, the settings and note input's state through the core. What the script sees is
what the core holds, after starting, scrolling, zooming and note input; the keys whose acts change
only that state made by the core (keys.rs) and taken by st; a session started again starts the
core's state again (a field with none: none); two editors side by side each have their own; the user's saved settings read by the core, a
switch turned and saved by it. Skipped when the core isn't built."""
import os
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
os.environ["SCORE_CORE"] = "1"
from luaenv import BUILD, CRATE, DLL, to_py  # noqa: E402

if not DLL.exists():
    print(f"SKIP: no {DLL} (cargo {' '.join(BUILD)} in {CRATE.relative_to(ROOT).as_posix()})")
    sys.exit(0)

from test_editing import Session, pal  # noqa: E402

fails = 0


def check(name, ok, detail=""):
    global fails
    print(("PASS " if ok else "FAIL ") + name + ("" if ok else f"  ({detail})"))
    if not ok:
        fails += 1


def empty():
    """an editor with nothing to show"""
    s = Session("MOCK.setup({}, {})\n")
    s.idle(3)
    s.lua.execute(CAP)
    return s


CAP = """for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end
 if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end"""
SETUP = '''
local Q = 960
local fl = {}
for b = 0, 5 do
  for q = 0, 3 do fl[#fl + 1] = { b * 4 * Q + q * Q, b * 4 * Q + (q + 1) * Q, 72 + (q % 3), false } end
end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 12, notes = fl } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"
'''

# (the script's st, field by field, against the core's state: every field the core owns)
SAME = '''(function()
  local ED = require("score.editor")
  local core = (reaper.ScoreCore_EditorVersion(require('score.editor').id()) and load(reaper.ScoreCore_EditorState()))()
  local off = {}
  for _, k in ipairs(ED.FIELDS) do
    if MOCK.ST[k] ~= core[k] then off[#off + 1] = k .. ":" .. tostring(MOCK.ST[k]) .. "/" .. tostring(core[k]) end
  end
  return table.concat(off, " ")
end)()'''


def same(s):
    return s.lua.eval(SAME)


def started(s):
    s.idle(3)
    s.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                  'if n == "st" then MOCK.ST = v end end')


s = Session(SETUP)
started(s)
check("the core owns st's fields (none of them kept in st itself)",
      s.lua.eval('(function() for _, k in ipairs(require("score.editor").FIELDS) do if rawget(MOCK.ST, k) ~= nil then return k end end return "" end)()') == "")
check("started: what the script sees is what the core holds", same(s) == "", same(s))
check("...the settings read from REAPER's ExtState (the radial menu off for the tests)",
      s.lua.eval("(reaper.ScoreCore_EditorVersion(require('score.editor').id()) and load(reaper.ScoreCore_EditorState()))().radial_menu") is False)

s.lua.execute("MOCK.ST.scroll_y = MOCK.ST.scroll_y + 40; MOCK.ST.sp = MOCK.ST.sp * 1.5")
s.idle(2)
check("scrolled and zoomed: the core has it", same(s) == "", same(s))

s.lua.execute("MOCK.ST.input, MOCK.ST.caret, MOCK.ST.tuplet, MOCK.ST.grace_next = true, 1920, 3, true")
s.idle(1)
check("note input on, its caret, a tuplet and a grace note next: the core has them", same(s) == "", same(s))
s.lua.execute("MOCK.ST.caret, MOCK.ST.tuplet, MOCK.ST.input = nil, nil, false")
check("...let go: none in the core", same(s) == "", same(s))

err = s.lua.eval('(function() local ok, e = pcall(function() MOCK.ST.sp = "big" end) return ok and "" or tostring(e) end)()')
check("a field given what it can't hold: an error, not kept", "editor: st.sp" in err and same(s) == "", (err, same(s)))

# the keys whose acts only change the state the core owns: made by the core (keys.rs), st taking them
s.lua.execute("MOCK.ST.input, MOCK.ST.dots, MOCK.ST.grace_next = true, 0, false")
s.keys(46, 46)
check("in note input, '.' twice: two dots, made by the core, st has them",
      s.lua.eval("MOCK.ST.dots") == 2 and same(s) == "", (s.lua.eval("MOCK.ST.dots"), same(s)))
s.keys(47)
check("'/': a grace note next", s.lua.eval("MOCK.ST.grace_next") is True and same(s) == "", same(s))
s.keys(27)
check("Esc: note input ended, no dot", s.lua.eval("MOCK.ST.input") is False and s.lua.eval("MOCK.ST.dots") == 0 and same(s) == "", same(s))
y0 = s.lua.eval("MOCK.ST.scroll_y")
s.keys(1685026670)
check("the down arrow (nothing selected): scrolled down, as the core says", s.lua.eval("MOCK.ST.scroll_y") > y0 and same(s) == "",
      (y0, s.lua.eval("MOCK.ST.scroll_y"), same(s)))
s.lua.execute("MOCK.ST.caret = 960")
s2 = Session(SETUP)
started(s2)
check("a session started again: the core's state started again (no caret left over)",
      s2.lua.eval("(reaper.ScoreCore_EditorVersion(require('score.editor').id()) and load(reaper.ScoreCore_EditorState()))().caret") is None and same(s2) == "", same(s2))

# (two editors side by side, as the tests run them: each its own state in the core)
s.lua.execute("MOCK.ST.input, MOCK.ST.dots = true, 0")
s.keys(46)
s2.keys(46)
check("two editors side by side: each its own state (one in note input dotted, the other's '.' only that)",
      (s.lua.eval("MOCK.ST.dots"), s2.lua.eval("MOCK.ST.input"), same(s), same(s2)) == (1, False, "", ""),
      (s.lua.eval("MOCK.ST.dots"), s2.lua.eval("MOCK.ST.input"), same(s), same(s2)))

# the user's saved settings read by the core for a new editor; a switch turned and saved by it
s3 = Session(SETUP + 'MOCK.ext["ScoreEditor/space"] = "12"; MOCK.ext["ScoreEditor/show_diff"] = "1"; MOCK.ext["ScoreEditor/palette"] = "0"')
started(s3)
got = s3.lua.eval("MOCK.ST.sp"), s3.lua.eval("MOCK.ST.show_diff"), s3.lua.eval("MOCK.ST.palette"), s3.lua.eval("MOCK.ST.follow")
check("a new editor: the zoom and switches as the user saved them (read by the core)", got == (12, True, False, True) and same(s3) == "", got)
s3.keys(ord("f"))                                       # (F: the toolbar's Follow switch)
got = s3.lua.eval("MOCK.ST.follow"), s3.lua.eval('MOCK.ext["ScoreEditor/follow"]')
check("F: Follow playback turned off, in st and saved \"0\" by the core", got == (False, "0") and same(s3) == "", (got, same(s3)))
s3.keys(ord("f"))
got = s3.lua.eval("MOCK.ST.follow"), s3.lua.eval('MOCK.ext["ScoreEditor/follow"]')
check("...F again: on, saved \"1\"", got == (True, "1"), got)

# page mode zoomed by the core (editor.rs's zoom): "+" zooms in, the zoom saved by it
sp0 = s3.lua.eval("MOCK.ST.sp")
s3.keys(ord("+"))
got = s3.lua.eval("MOCK.ST.sp"), s3.lua.eval('MOCK.ext["ScoreEditor/space"]')
check("'+': zoomed in by the core, saved as the user's zoom", got[0] > sp0 and got[1] is not None and abs(float(got[1]) - got[0]) < 1e-9
      and same(s3) == "", (sp0, got, same(s3)))

# the palette's presses, decided by the core on its state (palette.rs's press): note input's value,
# dots, triplet and voice changed there, st taking them; an edit of the selected notes run by the script
s4 = Session(SETUP)
started(s4)
s4.click(pal(1, 2, 2))                                       # the eighth, nothing selected: note input with it
got = s4.lua.eval("MOCK.ST.input"), s4.lua.eval("MOCK.ST.dur")
check("palette: an eighth, nothing selected: note input started with it (the core's value, st has it)",
      got == (True, 480) and same(s4) == "", (got, same(s4)))
s4.click(pal(1, 5, 2)); s4.click(pal(1, 6, 2)); s4.click(pal(1, 5, 1))   # the triplet, voice 2, a dot
got = s4.lua.eval("MOCK.ST.tuplet"), s4.lua.eval("MOCK.ST.voice"), s4.lua.eval("MOCK.ST.dots")
check("...in note input: the triplet, voice 2 and a dot for the next notes, made by the core",
      got == (3, 2, 1) and same(s4) == "", (got, same(s4)))
s4.click(pal(1, 5, 2))
check("...the triplet again: off", s4.lua.eval("MOCK.ST.tuplet") is None and same(s4) == "", same(s4))
s4.keys(27)
heads = s4.heads()
s4.click(heads[0])                                           # a quarter selected, out of note input
s4.click(pal(1, 1, 2))                                       # the half
first = s4.lua.eval("(function() local n = MOCK.tracks[1].items[1].notes[1]; return n[2] - n[1] end)()")
check("...a note selected, the half pressed: the note made a half (the script's edit), the dots cleared",
      first == 1920 and s4.lua.eval("MOCK.ST.dots") == 0 and s4.lua.eval("MOCK.ST.input") is False and same(s4) == "",
      (first, s4.lua.eval("MOCK.ST.dots"), same(s4)))

# the bar selection (Sibelius's passage), held by the core (sel_bars.rs): st.sel_bars its copy, set by
# staves, moved by the arrows by the core, its notes selected by the script
s5 = Session(SETUP)
started(s5)
BARS = '''(function()
  local b = (reaper.ScoreCore_EditorVersion(require('score.editor').id()) and load(reaper.ScoreCore_EditorState()))().sel_bars
  local c = MOCK.ST.sel_bars
  if (b == nil) ~= (c == nil) then return "differ" end
  if not b then return "none" end
  if b.a.key ~= c.a.key or b.a.bar ~= c.a.bar or b.b.bar ~= c.b.bar then return "differ" end
  return b.a.bar .. "-" .. b.b.bar
end)()'''
SELECTED = ('(function() local out = {} for i, n in ipairs(MOCK.tracks[1].items[1].notes) do '
            'if n[4] then out[#out + 1] = i end end return table.concat(out, ",") end)()')
s5.lua.execute("MOCK.ST.sel_bars = { a = { staff = 1, bar = 1 }, b = { staff = 1, bar = 1 } }")
check("passage: set by staff and bar, the core holds it, st's copy the same", s5.lua.eval(BARS) == "1-1", s5.lua.eval(BARS))
s5.keys(1919379572)                                          # Right
got = s5.lua.eval(BARS), s5.lua.eval(SELECTED)
check("...Right: moved a bar by the core, its notes (bar 3's) selected", got == ("2-2", "9,10,11,12"), got)
s5.keys(1818584692, cap=8)                                   # Shift+Left: its end a bar back
got = s5.lua.eval(BARS), s5.lua.eval(SELECTED)
check("...Shift+Left: its end moved back past its anchor, bars 2 and 3 selected", got == ("2-1", "5,6,7,8,9,10,11,12"), got)
s5.lua.execute("MOCK.ST.sel_bars = { a = { staff = 1, bar = 5 }, b = { staff = 1, bar = 5 } }")
s5.keys(1919379572)
check("...Right on the last bar: not moved", s5.lua.eval(BARS) == "5-5", s5.lua.eval(BARS))
s5.lua.execute("MOCK.ST.sel_bars = nil")
check("...written nil: none in the core", s5.lua.eval(BARS) == "none", s5.lua.eval(BARS))
err = s5.lua.eval('(function() local ok, e = pcall(function() MOCK.ST.sel_bars = { a = { key = "x", bar = 0 }, '
                  'b = { key = "x", bar = 0 } } end) return ok and "" or tostring(e) end)()')
check("...set by key: an error (staves by their place)", "sel_bars set by key" in err, err)
s5.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
               'if n == "PV" then v.act("select_staves", { s1 = 1, s2 = 1 }) end end')
s5.idle(2)
got = s5.lua.eval(BARS), s5.lua.eval(SELECTED).count(",")
check("Select more (staff 1, every bar): the passage over every bar, its notes all selected", got == ("0-5", 23), got)
s5.lua.execute("MOCK.tracks[1].items[1].notes[3][4] = false; MOCK.state_count = (MOCK.state_count or 1) + 1")   # (changed behind it)
s5.idle(2)
check("...a note let go some other way: the passage ends (the core's check)", s5.lua.eval(BARS) == "none", s5.lua.eval(BARS))

# the marking selected and a tied note's piece, held by the core (sel_mark.rs, piece_tick): st.sel_mark
# the layout's record of the place the core keeps, found again after the score is laid out again
s6 = Session(SETUP + 'MOCK.tracks[1].items[1].ccs = { {0, 11, 96, 0}, {7680, 11, 40, 0} }')
started(s6)
CORE_MARK = "(reaper.ScoreCore_EditorVersion(require('score.editor').id()) and load(reaper.ScoreCore_EditorState()))().sel_mark"
s6.lua.execute('MOCK.M = require("score_query").marks(MOCK.ST.layout, { kinds = { dyn = true } }); MOCK.ST.sel_mark = MOCK.M[#MOCK.M]')
got = s6.lua.eval("#MOCK.M"), s6.lua.eval(f"{CORE_MARK} == MOCK.M[#MOCK.M].i"), s6.lua.eval("MOCK.ST.sel_mark == MOCK.M[#MOCK.M]")
check("a marking selected (the second dynamic): the core keeps its place, st.sel_mark is the layout's record", got == (2, True, True), got)
s6.lua.execute("MOCK.L0 = MOCK.ST.layout; MOCK.reread()")
s6.idle(2)
got = (s6.lua.eval("MOCK.ST.layout ~= MOCK.L0"), s6.lua.eval("MOCK.ST.sel_mark and MOCK.ST.sel_mark.kind"),
       s6.lua.eval("MOCK.ST.sel_mark and MOCK.ST.sel_mark.tick"), s6.lua.eval(f"{CORE_MARK} == (MOCK.ST.sel_mark or {{}}).i"))
check("...laid out again: the same dynamic found again in the new layout (the core's)", got == (True, "dyn", 7680, True), got)
s6.lua.execute("MOCK.ST.sel_mark = nil")
check("...written nil: none in the core", s6.lua.eval(CORE_MARK) is None and s6.lua.eval("MOCK.ST.sel_mark") is None)
err = s6.lua.eval('(function() local ok, e = pcall(function() MOCK.ST.sel_mark = { kind = "dyn" } end) return ok and "" or tostring(e) end)()')
check("...a table not the layout's: an error", "isn't one of the layout's markings" in err, err)
s6.lua.execute("MOCK.ST.sel_piece = { tick = 960 }")
got = (s6.lua.eval("(reaper.ScoreCore_EditorVersion(require('score.editor').id()) and load(reaper.ScoreCore_EditorState()))().piece_tick"),
       s6.lua.eval("MOCK.ST.sel_piece.tick"), s6.lua.eval("MOCK.ST.sel_piece == MOCK.ST.sel_piece"))
check("a tied note's piece: its tick the core's, st.sel_piece one table while it stays", got == (960, 960, True), got)
s6.lua.execute("MOCK.ST.sel_piece = nil")
check("...written nil: none", s6.lua.eval("MOCK.ST.sel_piece") is None and same(s6) == "", same(s6))

# the dialog in the view, held by the core (view_dialog.rs): opened by the script, typed into and
# answered there, st.dialog its copy; what OK does the script's (a problem said in it, opened again)
s7 = Session(SETUP)
started(s7)
s7.lua.execute('MOCK.ext["ScoreEditor/port_view_dialogs"] = "1"; '
               'for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "PV" then MOCK.PV = v end end; '
               'MOCK.PV.input("Tempo", { { "BPM", "120" }, { "Unit", "q" } }, function(v) MOCK.got = v[1] .. "|" .. v[2]; '
               'if v[1] == "0" then return "BPM: more than 0." end end)')
CORE_DIALOG = "(reaper.ScoreCore_EditorVersion(require('score.editor').id()) and load(reaper.ScoreCore_EditorState()))().dialog"
got = s7.lua.eval(f"{CORE_DIALOG}.title"), s7.lua.eval("MOCK.ST.dialog.fields[1].text"), s7.lua.eval("MOCK.ST.dialog.fields[1].anchor")
check("dialog: opened by the script, held by the core, its value selected", got == ("Tempo", "120", 0), got)
s7.keys(ord("0"), 9, ord("h"))                               # '0' over the selection, Tab, 'h'
got = s7.lua.eval("MOCK.ST.dialog.fields[1].text"), s7.lua.eval("MOCK.ST.dialog.focus"), s7.lua.eval("MOCK.ST.dialog.fields[2].text")
check("...typed into, Tab to the next field: by the core", got == ("0", 2, "h"), got)
err = s7.lua.eval('(function() local ok, e = pcall(function() MOCK.ST.dialog = nil end) return ok and "" or tostring(e) end)()')
check("...st.dialog read only", "st.dialog is the core's" in err, err)
s7.keys(13)
got = s7.lua.eval("MOCK.got"), s7.lua.eval("MOCK.ST.dialog and MOCK.ST.dialog.error"), s7.lua.eval("MOCK.ST.dialog and MOCK.ST.dialog.fields[1].text")
check("...Enter: the values to the script's on_ok, its problem said in the dialog opened again", got == ("0|h", "BPM: more than 0.", "0"), got)
s7.keys(27)
check("...Esc: closed, none in the core", s7.lua.eval("MOCK.ST.dialog") is None and s7.lua.eval(CORE_DIALOG) is None)

# what the editor says, held by the core (messages.rs): a question's yes done by the script when
# the core says so, a notice let go by the core when its time is past
s8 = Session(SETUP)
started(s8)
s8.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "PV" then MOCK.PV = v end end; '
               'MOCK.PV.ask("Replace the tempo?", "Replace", function() MOCK.replaced = true end)')
CORE = "(reaper.ScoreCore_EditorVersion(require('score.editor').id()) and load(reaper.ScoreCore_EditorState()))()"
got = s8.lua.eval(f"{CORE}.said.yes"), s8.lua.eval("MOCK.ST.said.buttons[1][2]")
check("a question: the core's, its buttons from it", got == ("Replace", "Replace (Enter)"), got)
s8.keys(27)
check("...Esc: gone, its yes not done", s8.lua.eval("MOCK.ST.said") is None and s8.lua.eval("MOCK.replaced") is None)
s8.lua.execute('MOCK.PV.ask("Replace the tempo?", "Replace", function() MOCK.replaced = true end)')
s8.keys(13)
check("...asked again, Enter: its yes done (the core said so)", s8.lua.eval("MOCK.replaced") is True and s8.lua.eval("MOCK.ST.said") is None)
s8.lua.execute('MOCK.PV.ask("Delete?", "Delete", function() MOCK.deleted = true end); MOCK.PV.say("Something else.")')
s8.keys(13)
check("...a message said after a question: Enter answers it, the question's yes not done", s8.lua.eval("MOCK.deleted") is None
      and s8.lua.eval("MOCK.ST.said") is None)
s8.lua.execute('MOCK.ST.message = "No score."')
check("st.message written through to the core", s8.lua.eval(f"{CORE}.message") == "No score.")
s8.lua.execute("MOCK.ST.message = nil")
s8.keys(6, cap=4)                                            # (Ctrl+F: Focus on staves, nothing selected: a notice)
text = s8.lua.eval("MOCK.ST.notice and MOCK.ST.notice.text") or ""
s8.idle(160)                                                 # (4 s at the mock's 0.03 s a frame)
check("a notice (Focus on staves, nothing selected): shown, then let go by the core in its time",
      "Focus on staves" in text and s8.lua.eval("MOCK.ST.notice") is None, (text, s8.lua.eval("MOCK.ST.notice and MOCK.ST.notice.text")))

# Instrument Setup's and MIDI Setup's view, held by the core (setup_view.rs): a cell's press decided
# there, the script acting on it; Esc closing MIDI Setup, then Instrument Setup
s9 = Session(SETUP)
started(s9)
s9.lua.execute('MOCK.ext["ScoreEditor/port_view_dialogs"] = "1"; '
               'for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "PV" then MOCK.PV = v end end; '
               'MOCK.PV.setup_open()')
s9.idle(2)
cell = to_py(s9.lua.eval('(function() for _, c in ipairs(MOCK.ST.setup and MOCK.ST.setup.cells or {}) do if c.col == "name" then '
                         'return { x = c.x, y = c.y, w = c.w, h = c.h, row = c.row } end end end)()'))
check("Instrument Setup: opened, drawn, its cells kept by the core", cell is not None and cell["row"] == 1
      and s9.lua.eval("#MOCK.ST.setup.cells > 0"), cell)
if cell:
    s9.click((cell["x"] + cell["w"] / 2, cell["y"] + cell["h"] / 2))
got = s9.lua.eval("MOCK.ST.dialog and MOCK.ST.dialog.title")
check("...the instrument's name pressed (the core's press): its dialog opened by the script", got == "Instrument name (the track's name)", got)
s9.keys(27)
s9.setup_cell(1, "midi")
s9.idle(2)
check("...MIDI Setup opened over it: its view the core's", s9.lua.eval("MOCK.ST.setup.midi ~= nil"))
s9.keys(27)
got = s9.lua.eval("MOCK.ST.setup ~= nil"), s9.lua.eval("MOCK.ST.setup and MOCK.ST.setup.midi == nil")
check("...Esc: back to Instrument Setup", got == (True, True), got)
s9.keys(27)
check("...Esc again: closed", s9.lua.eval("MOCK.ST.setup") is None)

# The other selections, held by the core (sel_other.rs): a box's markings found again after a
# rebuild; what each selected lets go of; Esc letting go of them, not of the anchor
s10 = Session(SETUP + 'MOCK.tracks[1].items[1].ccs = { {0, 11, 96, 0}, {7680, 11, 40, 0} }')
started(s10)
s10.lua.execute('MOCK.M = require("score_query").marks(MOCK.ST.layout, { kinds = { dyn = true } }); MOCK.ST.sel_mark = MOCK.M[1]; '
                'MOCK.ST.sel_marks = MOCK.M')
got = s10.lua.eval("#MOCK.ST.sel_marks"), s10.lua.eval("MOCK.ST.sel_mark == nil"), s10.lua.eval("MOCK.ST.sel_marks == MOCK.ST.sel_marks")
check("a box's markings: kept by the core, the marking selected let go, read as the same records", got == (2, True, True), got)
s10.lua.execute("MOCK.L0 = MOCK.ST.layout; MOCK.reread()")
s10.idle(2)
got = (s10.lua.eval("MOCK.ST.layout ~= MOCK.L0"), s10.lua.eval("#MOCK.ST.sel_marks"),
       s10.lua.eval("MOCK.ST.sel_marks[2].tick"), s10.lua.eval("MOCK.ST.sel_marks[2] ~= MOCK.M[2]"))
check("...laid out again: both found again in the new layout", got == (True, 2, 7680, True), got)
s10.lua.execute("MOCK.ST.sel_bars = { a = { staff = 1, bar = 0 }, b = { staff = 1, bar = 0 } }; "
                "MOCK.ST.dyn_span = { staff = 1, t1 = 0, t2 = 960, voice = 1, y = 3 }")
got = (s10.lua.eval("MOCK.ST.sel_marks == nil"), s10.lua.eval("MOCK.ST.sel_bars == nil"),
       s10.lua.eval("MOCK.ST.dyn_span.t2"), s10.lua.eval("MOCK.ST.dyn_span.track == MOCK.ST.layout.staves[1].track"))
check("a span in a dynamics row: the markings and the bars let go; read with its staff's track", got == (True, True, 960, True), got)
s10.lua.execute("MOCK.ST.anchor = { staff = 1, tick = 480 }; MOCK.ST.sel_barline = { m = 1, staff = 1 }; MOCK.ST.sel_break = 2")
s10.keys(27)
got = (s10.lua.eval("MOCK.ST.dyn_span == nil"), s10.lua.eval("MOCK.ST.sel_barline == nil"),
       s10.lua.eval("MOCK.ST.anchor and MOCK.ST.anchor.tick"), s10.lua.eval("MOCK.ST.sel_break"))
check("Esc (the core's deselect): the span and the barline let go, the anchor and a break's mark kept", got == (True, True, 480, 2), got)
err = s10.lua.eval('(function() local ok, e = pcall(function() MOCK.ST.sel_marks = { { kind = "dyn" } } end) return ok and "" or tostring(e) end)()')
check("...a box's markings that aren't the layout's: refused", "isn't one of the layout's markings" in err, err)

# The radial note menu open, held by the core (radial_view.rs): its page by the modifiers held as
# it opened, Esc closing it there
s11 = Session(SETUP)
started(s11)
s11.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "PV" then MOCK.PV = v end end; '
                'local h = require("score_query").notes(MOCK.ST.layout, { ids = true })[1]; '
                'MOCK.radial_open(h, true)')
got = s11.lua.eval("MOCK.ST.radial and MOCK.ST.radial.page"), s11.lua.eval("MOCK.radial().page"), s11.lua.eval("MOCK.radial().group == nil")
check("the radial menu opened with Ctrl held: its second page, held by the core, nothing under the mouse", got == (2, 2, True), got)
got = s11.lua.eval("MOCK.radial_aim(MOCK.radial().pages[2][1].label).group.label == MOCK.radial().pages[2][1].label"), s11.lua.eval("MOCK.ST.radial.group") is not None
check("...the mouse taken over a group of it: that one shown, in the script's copy too", got == (True, True), got)
s11.keys(27)
check("...Esc: closed in the core too", s11.lua.eval("MOCK.ST.radial") is None)

# The ribbon's tab, held by the core (ribbon_view.rs): a tab pressed shown and saved as the user's
s12 = Session(SETUP)
started(s12)
s12.idle(2)
tab = to_py(s12.lua.eval('{ require("score_where").button("tab:score") }'))
if tab:
    s12.click(tuple(tab))
got = s12.lua.eval("MOCK.ST.ribbon_tab"), s12.lua.eval('MOCK.ext["ScoreEditor/ribbon_tab"]')
check("the ribbon: the Score tab pressed, shown (the core's) and saved as the user's", tab is not None and got == ("score", "score"), (tab, got))
s12.lua.execute('MOCK.ST.ribbon_tab = "view"')
got = s12.lua.eval("MOCK.ST.ribbon_tab"), s12.lua.eval('MOCK.ext["ScoreEditor/ribbon_tab"]')
check("...st.ribbon_tab written: written through and saved", got == ("view", "view"), got)

# The lyrics typed, held by the core (lyrics.rs): each syllable kept with its track as it's typed, the
# chord it goes under selected, an undo step when it's done
s13 = Session(SETUP)
started(s13)
s13.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "PV" then MOCK.PV = v end end')
kept = lambda: s13.lua.eval('MOCK.tracks[1].ext["P_EXT:ScoreEditor.lyrics"]') or ""
undone = lambda: [u for u in to_py(s13.mock.undo) or [] if u != "Score Editor: layout"]   # (a step a letter too: ROADMAP.md, 230)
selected = lambda s: [n[0] for n in to_py(s.lua.eval("MOCK.tracks[1].items[1].notes")) if n[3]]
s13.keys(12)                                                  # Ctrl+L with nothing selected: a key of no use
check("lyrics: Ctrl+L with no note selected: nothing typed", kept() == "" and undone() == [], (kept(), undone()))
s13.click(s13.heads()[0])
s13.keys(12)                                                  # Ctrl+L
s13.keys(*[ord(ch) for ch in "la"])
one = selected(s13)
check("lyrics: Ctrl+L then la: kept as it's typed, no undo step yet, the notes as they were",
      kept() == "0\t\tla\n" and undone() == [] and len(one) == 1, (kept(), undone(), one))
s13.keys(45)                                                  # -: a hyphen, the next chord
two = selected(s13)
check("...-: a hyphen after it, on to the next chord, selected", kept() == "0\t-\tla\n" and len(two) == 1 and two != one, (kept(), one, two))
s13.keys(ord("x"), 8, 8)                                      # a letter, taken back; Backspace again: the chord before
check("...Backspace: the letter back, then to the chord before", kept() == "0\t-\tla\n" and selected(s13) == one, (kept(), selected(s13)))
s13.keys(8)
check("...its syllable typed on", kept() == "0\t-\tl\n", kept())
s13.keys(95)                                                  # _: an extender in place of the hyphen
check("..._: an extender in place of the hyphen", kept() == "0\t_\tl\n" and selected(s13) == two, kept())
s13.keys(27)
check("...Esc: done, one undo step", undone() == ["Score Editor: lyrics"] and kept() == "0\t_\tl\n", undone())
s13.click(s13.heads()[0])
s13.keys(12, ord("o"), 1818584692)                            # (an arrow: typing done, and that key as usual)
check("...another key: done, and the key as usual (Left: the passage or the note before)", undone()[-1:] == ["Score Editor: lyrics"] and kept() == "0\t_\tlo\n",
      (undone(), kept()))
s13.keys(ord("n"))
check("...a letter after that isn't a syllable's", kept() == "0\t_\tlo\n", kept())
s13.keys(27)
s13.click(s13.heads()[0])
s13.frame('local h = require("score_query").notes(MOCK.ST.layout, { staff = 1, tick = 0, ids = true })[1]; '
          'MOCK.menu_choice = "Lyrics>Remove the selected notes\' lyrics"; MOCK.PV.act("note_menu", { i = h.i }); MOCK.menu_choice = 0')
check("...the selected notes' lyrics removed (the note menu's): one undo step", kept() == "" and undone()[-1:] == ["Score Editor: remove lyrics"], (kept(), undone()))

# More verses (73): Down and Up while typing, the same note's syllable in another verse
UP, DOWN = 30064, 1685026670
s13.lua.execute('MOCK.undo = {}')
s13.click(s13.heads()[0])
s13.keys(12, *[ord(ch) for ch in "la-lo"])
s13.keys(UP)
check("lyrics: Up in the first verse: nothing (no character typed)", kept() == "0\t-\tla\n1\t\tlo\n" and selected(s13) == two, kept())
s13.keys(27)
s13.click(s13.heads()[0])
s13.keys(12, DOWN, DOWN, *[ord(ch) for ch in "mi_ma"])
check("...Down: the second verse's (no third yet), typed on from note to note",
      kept() == "0\t-\tla\n0\t_2\tmi\n1\t\tlo\n1\t2\tma\n" and selected(s13) == two, (kept(), selected(s13)))
s13.keys(UP, ord("w"))
check("...Up: the first verse's at the same note, typed on", kept() == "0\t-\tla\n0\t_2\tmi\n1\t2\tma\n1\t\tlow\n", kept())
s13.keys(DOWN, 8, 8, 8, ord("s"))
check("...Backspace on an empty syllable: the note before, in the same verse",
      sorted(kept().split("\n")) == sorted(["", "0\t-\tla", "0\t_2\tmis", "1\t\tlow"]), kept())
s13.keys(27)
check("...one undo step for all of it", undone() == ["Score Editor: lyrics"] * 2, undone())
s13.click(s13.heads()[0])
s13.frame('local h = require("score_query").notes(MOCK.ST.layout, { staff = 1, tick = 0, ids = true })[1]; '
          'MOCK.menu_choice = "Lyrics>Remove the selected notes\' lyrics"; MOCK.PV.act("note_menu", { i = h.i }); MOCK.menu_choice = 0')
check("...a note's lyrics removed: every verse's, the other notes' kept", kept() == "1\t\tlow\n", kept())

# The mouse's press, held by the core (press_view.rs): a note pressed and dragged up, its steps and
# the notes laid out so there; let go: moved, the press ended
s14 = Session(SETUP)
started(s14)
x, y = s14.heads()[0]
s14.frame(f"gfx.mouse_x, gfx.mouse_y = {x:.2f}, {y:.2f}; gfx.mouse_cap = 1")
got = s14.lua.eval("MOCK.ST.mouse_down and MOCK.ST.mouse_down.kind"), s14.lua.eval("MOCK.ST.mouse_down and MOCK.ST.mouse_down.pitch ~= nil")
check("a note pressed: the press the core's (kind note), its note's pitch with it", got == ("note", True), got)
for k in range(1, 4):
    s14.frame(f"gfx.mouse_x, gfx.mouse_y = {x:.2f}, {y - 12 * k:.2f}")
got = s14.lua.eval("MOCK.ST.mouse_down.moved"), s14.lua.eval("MOCK.ST.mouse_down.steps"), s14.lua.eval("MOCK.ST.drag_steps")
check("...dragged up: moved, its steps and the notes laid out so (the core's)", got[0] is True and got[1] and got[1] > 0 and got[2] == got[1], got)
s14.idle()
moved_y = min(h[1] for h in s14.heads() if abs(h[0] - x) < 1)
check("...the score shows it higher while dragged (the core's rebuild moves it: core.rs)", moved_y < y - 3, (y, moved_y))
undo0 = len(to_py(s14.mock.undo) or [])
s14.frame("gfx.mouse_cap = 0")
s14.idle()
got = s14.lua.eval("MOCK.ST.mouse_down"), s14.lua.eval("MOCK.ST.drag_steps"), len(to_py(s14.mock.undo) or []) - undo0
check("...let go: the press ended, laid out as they are, one undo step (moved)", got == (None, None, 1), got)

# The markings whose MIDI differs, kept by the core with each track's reading (core.rs): a slur put
# on the flute in Off (its MIDI hasn't it) is drawn red with Differences on, still after an edit of
# another instrument (lost then before 2026-12-21: a track not read again had none), and no more
# once pushed to the MIDI
s15 = Session('''
MOCK.setup({
  { name = "Flute", ext = {}, items = { { pos = 0, len = 4, notes = { { 0, 960, 72, true }, { 960, 1920, 74, true } }, ccs = {} } } },
  { name = "Oboe", ext = {}, items = { { pos = 0, len = 4, notes = { { 0, 960, 67, false }, { 960, 1920, 69, false } }, ccs = {} } } },
}, {})
for _, tr in ipairs(MOCK.tracks) do
  tr.ext["P_EXT:ScoreEditor.midi_profile"] = "Sample"; tr.ext["P_EXT:ScoreEditor.midi_profile_seen"] = "1"
end
MOCK.ext["ScoreEditor/notation_lanes"] = "1"; MOCK.ext["ScoreEditor/link"] = "off"
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"; MOCK.ext["ScoreEditor/show_diff"] = "1"
''')
started(s15)
s15.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "PV" then MOCK.PV = v end end')
RED = '(function() local n = 0 for k = 1, #MOCK.ST.pages.systems do if reaper.ScoreCore_Line(k, 1) ~= reaper.ScoreCore_Line(k, 0) then n = n + 1 end end return n > 0 end)()'
before = s15.lua.eval(RED)
s15.lua.execute('MOCK.PV.act("slur")')
s15.idle(3)
slurred = s15.lua.eval(RED)
s15.lua.execute('for _, n in ipairs(MOCK.tracks[2].items[1].notes) do n[3] = n[3] + 1 end; MOCK.state_count = (MOCK.state_count or 1) + 1; MOCK.reread()')
s15.idle(3)
other = s15.lua.eval(RED)
s15.lua.execute('MOCK.PV.act("push", { tracks = { 0 } }); MOCK.state_count = (MOCK.state_count or 1) + 1; MOCK.reread()')
s15.idle(3)
got = before, slurred, other, s15.lua.eval(RED)
check("Differences: a slur the MIDI hasn't drawn red, still after another instrument's edit, not once pushed", got == (False, True, True, False), got)

# Focus on staves and what's shown (shown.rs): the selected note's instrument alone, until it's
# hidden (every other shown, the focus let go); with none left to show, the message why; the
# focus this editor's only
s16 = Session("""
MOCK.setup({
  { name = "Flute", ext = {}, items = { { pos = 0, len = 4, notes = { { 0, 960, 72, false }, { 960, 1920, 74, false } }, ccs = {} } } },
  { name = "Oboe", ext = {}, items = { { pos = 0, len = 4, notes = { { 0, 960, 67, true }, { 960, 1920, 69, false } }, ccs = {} } } },
  { name = "Cello", ext = {}, items = { { pos = 0, len = 4, notes = { { 0, 960, 48, false } }, ccs = {} } } },
}, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"
""")
started(s16)
STAVES = """(function()
  local out = {}
  for _, s in ipairs(MOCK.ST.layout and MOCK.ST.layout.staves or {}) do out[#out + 1] = s.name end
  return (#out > 0 and table.concat(out, " ") or tostring(MOCK.ST.message)) .. (MOCK.ST.focus and " (focus)" or "")
end)()"""


def hide(i, v):
    s16.lua.execute(f'MOCK.tracks[{i}].ext["P_EXT:ScoreEditor.hidden"] = "{v}"; MOCK.state_count = (MOCK.state_count or 1) + 1')
    s16.idle(3)
    return s16.lua.eval(STAVES)


s16.keys(6, cap=4)                                           # (Ctrl+F)
got = [s16.lua.eval(STAVES)]
every = s16.lua.eval('#load(reaper.ScoreCore_Collect("{}"))().tracks')     # (no editor's: every instrument)
got += [hide(2, "1"), hide(1, "1"), hide(3, "1"), hide(2, "")]
check("Focus on staves: the selected note's instrument, until it's hidden; none shown: why; shown again", every == 3 and got == [
    "Oboe (focus)", "Flute Cello", "Cello", "Every instrument is hidden: tick Shown in Score > Instrument setup.", "Oboe"]
    and s16.lua.eval("MOCK.ST.message") is None, (every, got))
s16.keys(6, cap=4)
got = [s16.lua.eval(STAVES)]
s16.lua.execute("MOCK.ST.focus = nil")
got += [hide(1, ""), str(s16.lua.eval("select(2, pcall(function() MOCK.ST.focus = {} end))"))]
check("the focus let go by the script; set only through the core",
      got[:2] == ["Oboe (focus)", "Flute Oboe"] and "its act turns it on" in got[2], got)

# The ribbon's "No MIDI profile" warning (core.rs's unplayed_warning): the instruments with markings
# and no profile, still after an edit elsewhere; not in Off, with a profile, hidden or unmarked
s17 = Session('''
MOCK.setup({
  { name = "Flute", ext = {}, items = { { pos = 0, len = 4, notes = { { 0, 960, 72, true }, { 960, 1920, 74, true } }, ccs = {} } } },
  { name = "Oboe", ext = {}, items = { { pos = 0, len = 4, notes = { { 0, 960, 67, true }, { 960, 1920, 69, true } }, ccs = {} } } },
  { name = "Cello", ext = {}, items = { { pos = 0, len = 4, notes = { { 0, 960, 48, false }, { 960, 1920, 50, false } }, ccs = {} } } },
}, {})
for _, tr in ipairs(MOCK.tracks) do tr.ext["P_EXT:ScoreEditor.midi_profile"] = ""; tr.ext["P_EXT:ScoreEditor.midi_profile_seen"] = "1" end
MOCK.ext["ScoreEditor/notation_lanes"] = "1"; MOCK.ext["ScoreEditor/link"] = ""
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"
MOCK.native_view(); gfx.w = 1600
''')
started(s17)
s17.lua.execute("""for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "PV" then MOCK.PV = v end end
function SLUR(t) for i, tr in ipairs(MOCK.tracks) do for _, n in ipairs(tr.items[1].notes) do n[4] = i == t end end; MOCK.PV.act("slur") end""")
WARNED = '''(function()
  for _, o in ipairs(MOCK.nv_ops()) do
    if o.op == "text" then
      local t = o.s:match("^No MIDI profile: ([^(]+) %(") or o.s:match("^No MIDI profile: .*")
      if t then return t end
    end
  end
  return ""
end)()'''


def warned(lua=""):
    s17.lua.execute(lua + "; MOCK.state_count = (MOCK.state_count or 1) + 1; MOCK.reread()")
    s17.idle(3)
    return s17.lua.eval(WARNED)


got = [warned(),
       warned("SLUR(1)"),
       warned("SLUR(2)"),
       warned("for _, n in ipairs(MOCK.tracks[3].items[1].notes) do n[3] = n[3] + 1 end"),
       warned('MOCK.ext["ScoreEditor/link"] = "off"'),
       warned('MOCK.ext["ScoreEditor/link"] = "push"'),
       warned('MOCK.tracks[1].ext["P_EXT:ScoreEditor.midi_profile"] = "Sample"'),
       warned('MOCK.tracks[2].ext["P_EXT:ScoreEditor.hidden"] = "1"')]
check("the ribbon warns of the instruments with markings and no MIDI profile, still after another's edit; not in Off, with a profile or hidden",
      got == ["", "Flute", "Flute, Oboe", "Flute, Oboe", "", "Flute, Oboe", "Oboe", ""], got)
got = [warned('MOCK.tracks[2].ext["P_EXT:ScoreEditor.hidden"] = ""'),
       warned('for _, t in ipairs(MOCK.tracks) do t.ext["P_EXT:ScoreEditor.hidden"] = "1" end')]
check("...shown again: warned of; nothing shown (a message in the score's place): not", got == ["Oboe", ""], (got, s17.lua.eval("MOCK.ST.message")))

# What's being dragged, laid out where it goes by the core (press_view.rs's press_live, core.rs's
# reselect): its steps from the core's last reading, nothing read until it's let go, the note just
# clicked the one that moves; a barline's stretch kept for the bar when let go; a clef change moved
s18 = Session(SETUP + """
require("score_reads").set_clef_change(MOCK.tracks[1], "clefs", 3840, "bass")
""")
started(s18)
s18.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "PV" then MOCK.PV = v end end')


def held(x0, y0, x1, y1, steps=4):
    """dragged there, still held: the readings made meanwhile"""
    s18.frame(f"gfx.mouse_x, gfx.mouse_y = {x0:.2f}, {y0:.2f}; gfx.mouse_cap = 1; MOCK.count_reads()")
    for k in range(1, steps + 1):
        s18.frame(f"gfx.mouse_x, gfx.mouse_y = {x0 + (x1 - x0) * k / steps:.2f}, {y0 + (y1 - y0) * k / steps:.2f}")
    s18.idle()
    return s18.lua.eval("#MOCK.reads")


def let_go():
    s18.frame("gfx.mouse_cap = 0")
    s18.idle(3)


PITCHES = """(function() local o = {}
  for _, h in ipairs(require("score_query").notes(MOCK.ST.layout, {})) do if h.ev.tick < 3840 then o[#o + 1] = h.note.pitch end end
  return table.concat(o, " ") end)()"""
hs = s18.heads()
s18.click(hs[2])                                              # (note 3 selected first, then note 2 dragged)
before = s18.lua.eval(PITCHES)
reads = held(*hs[1], hs[1][0], hs[1][1] - 9)
got = reads, before, s18.lua.eval(PITCHES)
let_go()
got += (s18.lua.eval("MOCK.tracks[1].items[1].notes[2][3]"), s18.lua.eval("MOCK.tracks[1].items[1].notes[3][3]"))
check("a note clicked and dragged up a third at once: that one moves, nothing read until it's let go",
      got == (0, "72 73 74 72", "72 76 74 72", 76, 74), got)

BARLINE = """(function()
  local st, lay = MOCK.ST, MOCK.ST.layout
  local ml = lay.measures[1]
  local x, y = require("score_where").mark_screen_of({ staff = 1, x1 = ml.x, x2 = ml.x + ml.w, y1 = 0, y2 = 1, bar = 0 }, ml.x + ml.w, lay.staves[1].top + 2)
  return { x, y }
end)()"""
x, y = to_py(s18.lua.eval(BARLINE))
w0 = s18.lua.eval("MOCK.ST.layout.measures[1].w")
reads = held(x, y, x + 27, y)
got = [reads, s18.lua.eval("MOCK.ST.drag"), s18.lua.eval("MOCK.ST.mouse_down.kind"), s18.lua.eval("MOCK.ST.layout.measures[1].w") - w0]
f = s18.lua.eval("MOCK.ST.mouse_down.f")
refused = s18.lua.eval("select(2, pcall(function() MOCK.ST.drag = {} end))")
let_go()
got += [s18.lua.eval("MOCK.ST.drag"), s18.lua.eval('MOCK.projext["ScoreEditor/bar_widths"]')]
check("a barline dragged three spaces: its bar wider as it goes, nothing read; let go: the stretch as laid out, one bar's",
      got[:3] == [0, True, "barline"] and got[3] > 1 and got[4] is None and got[5] and got[5].startswith("0:")
      and abs(float(got[5].split(":")[1].split(";")[0]) - f) < 1e-6, (got, f))
check("...st.drag set only through the core", "the core's" in str(refused), refused)

CLEF = """(function()
  for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {})) do
    if m.kind == "clef" then
      local x, y = require("score_where").mark_screen_of(m, (m.x1 + m.x2) / 2, (m.y1 + m.y2) / 2)
      return { m.tick, x, y }
    end
  end
end)()"""
at = to_py(s18.lua.eval(CLEF)) or [None, 0, 0]
to = to_py(s18.lua.eval("""(function()
  local h = require("score_query").notes(MOCK.ST.layout, { tick = 5760 })[1]
  return { require("score_where").mark_screen_of({ staff = 1 }, (h.x1 + h.x2) / 2, (h.y1 + h.y2) / 2) }
end)()"""))                                                   # (bar 2's third note)
reads = held(at[1], at[2], to[0], at[2])
mid = to_py(s18.lua.eval(CLEF)) or [None]
let_go()
end_ = s18.kept_clefs()
check("a clef change dragged onto another note: laid out there with nothing read, kept there when let go",
      at[0] == 3840 and reads == 0 and mid[0] and mid[0] > 3840 and end_ == f"{mid[0] / 960:.6g}:bass", (at, reads, mid, end_))

# The markings selected with a box, found again by the core after a rebuild (their places move)
s19 = Session(SETUP + """
MOCK.tracks[1].items[1].ccs = { { 0, 11, 40, 0 }, { 3839, 11, 96, 0 } }
""")
started(s19)
BOXED = """(function() local o = {} for _, m in ipairs(MOCK.ST.sel_marks or {}) do o[#o + 1] = m.kind .. (m.label or "") .. m.tick end return table.concat(o, " ") end)()"""
s19.lua.execute("""local l = {}
for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {})) do if m.kind == "dyn" and m.tick > 0 then l[#l + 1] = m end end
MOCK.ST.sel_marks = l""")
s19.frame()
got = [s19.lua.eval(BOXED)]
s19.lua.execute('table.remove(MOCK.tracks[1].items[1].ccs, 1); MOCK.state_count = (MOCK.state_count or 1) + 1')
s19.idle(3)
got.append(s19.lua.eval(BOXED))
check("markings selected with a box: still the same ones once one before them is gone", got[0] != "" and got[0] == got[1], got)

# The actions done whole by the core (actions.rs, ScoreCore_EditorAct): written, their undo step, the notice
s20 = Session(SETUP + """
MOCK.tracks[1].items[1].ccs = { { 0, 11, 40, 0 }, { 4800, 11, 96, 0 } }
""")
started(s20)
s20.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "PV" then MOCK.PV = v end end')


def kept(k):
    return s20.lua.eval(f'MOCK.projext["ScoreEditor/{k}"] or ""')


def undone():
    return (to_py(s20.lua.eval("MOCK.undo")) or [""])[-1]


s20.lua.execute("MOCK.cursor = 3")                           # (bar 2: a quarter note half a second)
s20.keys(1919379572, cap=16)                                 # (Alt+Right, nothing selected)
got = kept("bar_widths")
check("Alt+Right with no bar selected: the edit cursor's bar wider (the cursor asked of REAPER by the core)", got.startswith("4:1.") and ";" not in got, got)
s20.lua.execute("MOCK.ST.sel_bars = { a = { staff = 1, bar = 0 }, b = { staff = 1, bar = 0 } }")
s20.frame("MOCK.PV.act('filter', { filter = 'dynamics' })")
got = [s20.lua.eval("MOCK.ST.notice.text"), s20.lua.eval("#(MOCK.ST.sel_marks or {})"), s20.lua.eval("MOCK.ST.sel_bars == nil")]
check("Filter by: the selected bars' dynamics alone selected, the bars let go, the notice said",
      got == ["Selected 1 dynamics in the selected bars.", 1, True], got)
s20.frame("MOCK.PV.act('filter', { filter = 'dynamics' })")
n = s20.lua.eval("#(MOCK.ST.sel_marks or {})")
s20.keys(8, cap=4 | 8)
s20.idle(3)
got = [n, s20.lua.eval("#(MOCK.ST.sel_marks or {})"), len(kept("hidden_marks").split("\n")), undone()]
s20.keys(8, cap=4 | 8)
s20.idle(3)
check("...with no bars, the score's; Ctrl+Shift+H: all hidden in one step, still selected; again: all shown",
      got == [2, 2, 2, "Score Editor: hide 2 markings"] and kept("hidden_marks") == "" and undone() == "Score Editor: show 2 markings",
      (got, kept("hidden_marks"), undone()))
s20.idle(3)
s20.lua.execute("require('score_sel').select({ MOCK.tracks[1] }, {})")
s20.lua.execute("MOCK.ST.sel_bars = { a = { staff = 1, bar = 1 }, b = { staff = 1, bar = 1 } }; MOCK.PV.act('fit')")
asked = s20.lua.eval("MOCK.ST.reselect")
s20.idle(3)
got = (asked, s20.lua.eval("MOCK.ST.reselect"), s20.lua.eval("MOCK.ST.sel_bars ~= nil"),
       s20.lua.eval("(function() local n = 0; for _, x in ipairs(MOCK.tracks[1].items[1].notes) do if x[4] then n = n + 1 end end return n end)()"))
check("a layout action on selected bars: they stay selected, their notes selected again once it's laid out (asked once)",
      got[:3] == (True, False, True) and got[3] > 0, got)
before = (kept("breaks"), undone())
got = to_py(empty().lua.eval("""(function()
  local r = { MOCK.PV.act("clear"), MOCK.PV.act("make_system", { m1 = 0, m2 = 0 }), MOCK.PV.act("bar_width", { by = 2 }) }
  local ok, err = pcall(MOCK.PV.act, "nothing such")
  return { r[1], r[2], r[3], ok, tostring(err) }
end)()"""))
check("no score shown: nothing done; an action it doesn't know: an error", got[:4] == [False] * 4 and "no action" in got[4]
      and (kept("breaks"), undone()) == before, (got, before))

# (bar 2's first note played 19 ticks early, slurred to the next, a dynamic on it: drawn in bar 2, so bar 2's)
sE = Session("""MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 8, ccs = {}, notes = {
    { 0, 960, 60, false, 80, 0 }, { 3821, 4800, 62, true, 80, 0 }, { 4800, 5760, 64, true, 80, 0 } } } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1" """)
started(sE)
sE.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "PV" then MOCK.PV = v end end')
sE.lua.execute("MOCK.PV.act('slur'); MOCK.PV.act('dynamic', { name = 'p' })")
sE.idle(3)
got = []
for kind in ("slurs", "dynamics"):
    for bar in (0, 1):
        sE.lua.execute(f"MOCK.ST.sel_marks = nil; MOCK.ST.sel_bars = {{ a = {{ staff = 1, bar = {bar} }}, b = {{ staff = 1, bar = {bar} }} }}")
        sE.frame(f"MOCK.PV.act('filter', {{ filter = '{kind}' }})")
        got.append(sE.lua.eval("#(MOCK.ST.sel_marks or {})"))
ticks = to_py(sE.lua.eval("(function() local o = {} for _, m in ipairs(require('score_query').marks(MOCK.ST.layout, {})) do if m.kind == 'slur' or m.kind == 'dyn' then o[#o + 1] = m.tick end end return o end)()"))
check("Filter by, a bar whose first note is played early: its slur and dynamic are that bar's, not the bar before's",
      got == [0, 1, 0, 1] and len(ticks) == 2 and max(ticks) < 3840, (got, ticks))

# What was dragged, let go: done with by the core (drops.rs, on desk.rs's edits), one undo step each
s21 = Session(SETUP + """
local act = require("score_acts")
local tr = MOCK.tracks[1]
local tk = tr.items[1].take
local function sel(a, b) for i, n in ipairs(tr.items[1].notes) do n[4] = i >= a and i <= b end end
tk.ext = { ["P_EXT:ScoreEditor.custom_marks"] = "960|73||dolce;" }
for i = 9, 12 do tr.items[1].notes[i][6] = 1 end               -- (bar 3 in voice 2)
sel(5, 7); act({ tr }, "slur")
sel(9, 11); act({ tr }, "dynamic", { name = "p" }); act({ tr }, "hairpin", { dir = 1 })
sel(13, 13); act({ tr }, "artic", { name = "staccato", states = { { 15, 3 } } })
sel(0, 0)
""")
started(s21)
s21.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "PV" then MOCK.PV = v end end')
AT = """(function()
  for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {})) do
    if %s then
      local x, y = (m.x1 + m.x2) / 2, (m.y1 + m.y2) / 2
      if m.curve then local p = m.curve.pts; x, y = (p[1] + 3 * p[3] + 3 * p[5] + p[7]) / 8, (p[2] + 3 * p[4] + 3 * p[6] + p[8]) / 8
      elseif m.anchors then x, y = (m.anchors[1] + m.anchors[3]) / 2, (m.anchors[2] + m.anchors[4]) / 2 end
      x, y = require("score_where").mark_screen_of(m, x, y)
      return { m.tick, x, y }
    end
  end
end)()"""
PIN = """(function()                                   -- (the selected slur's or hairpin's pin)
  local m, k = MOCK.ST.sel_mark, %d
  local p = m.curve and m.curve.pts or m.anchors
  return { require("score_where").mark_screen_of(m, p[2 * k - 1], p[2 * k]) }
end)()"""


def mark_at(which):
    return to_py(s21.lua.eval(AT % which)) or [None, 0, 0]


def note_at(tick):
    return to_py(s21.lua.eval("(function() local h = require('score_query').notes(MOCK.ST.layout, { tick = %d })[1]; "
                              "return { require('score_where').mark_screen_of({ staff = 1 }, (h.x1 + h.x2) / 2, (h.y1 + h.y2) / 2) } end)()" % tick))


def dropped(x0, y0, x1, y1):
    """dragged there and let go: the undo steps it made"""
    n = len(to_py(s21.mock.undo) or [])
    s21.frame(f"gfx.mouse_x, gfx.mouse_y = {x0:.2f}, {y0:.2f}; gfx.mouse_cap = 1")
    for k in range(1, 5):
        s21.frame(f"gfx.mouse_x, gfx.mouse_y = {x0 + (x1 - x0) * k / 4:.2f}, {y0 + (y1 - y0) * k / 4:.2f}")
    s21.idle()
    s21.frame("gfx.mouse_cap = 0")
    s21.idle(3)
    return [u.replace("Score Editor: ", "") for u in (to_py(s21.mock.undo) or [])[n:]]


def ext(key):
    return s21.lua.eval(f'MOCK.tracks[1].items[1].take.ext["P_EXT:ScoreEditor.{key}"]')


def lane(cc):
    return sorted((c[0], c[2], c[4]) for c in s21.ccs(cc))


DOLCE, SLUR, PIN_, STACC = 'm.label == "dolce"', "m.curve", 'm.kind == "pin"', 'm.name == "staccato"'
t, x, y = mark_at(DOLCE)
to = note_at(2880)
got = [t, dropped(x, y, to[0], y), ext("custom_marks"), mark_at(DOLCE)[0], s21.lua.eval("MOCK.ST.sel_mark")]
check("a custom marking dragged onto another note: it's that note's, one step, selected no more",
      got == [960, ["move dolce"], "2880.000|72||dolce", 2880, None], got)
t, x, y = mark_at(DOLCE)
got = [dropped(x, y, x + 8, y), ext("custom_marks")]
check("...let go nearest its own note: nothing done", got == [[], "2880.000|72||dolce"], got)

t, x, y = mark_at(STACC)
to = note_at(15360)
got = [t, lane(15), dropped(x, y, to[0], y), lane(15), [i for i, n in enumerate(to_py(s21.lua.eval("MOCK.tracks[1].items[1].notes")), 1) if n[3]]]
check("an articulation dragged onto another note: off its own, on that one, which is then selected; one step",
      got[0] == 11520 and got[2] == ["move staccato"] and got[3] != got[1] and got[4] == [17], got)
got = [mark_at(STACC)[0]]
check("...drawn there", got == [15360], got)

t, x, y = mark_at(SLUR)
s21.click((x, y))
x, y = to_py(s21.lua.eval(PIN % 2))
got = [t, dropped(x, y, x + 6, y - 12), str(s21.lua.eval('MOCK.tracks[1].ext["P_EXT:ScoreEditor.slurs"]')), s21.lua.eval("MOCK.ST.sel_mark ~= nil")]
x2, y2 = to_py(s21.lua.eval(PIN % 2))
check("a slur's pin dragged: its shape kept with the track, one step, drawn where it was let go, still selected",
      got[1] == ["reshape slur"] and got[2] == f"{got[0] / 960:.6g}:0,0,0.667,-1.333,0,0,0,0" and got[3] is True
      and abs(x2 - x - 6) < 1.5 and abs(y2 - y + 12) < 1.5, (got, (x, y), (x2, y2)))

t, x, y = mark_at(PIN_)
s21.click((x, y))
x, y = to_py(s21.lua.eval(PIN % 2))
to = note_at(10560)
before = lane(11)
got = [t, dropped(x, y, to[0] + 2, y), before, lane(11)]
check("a voice 2 hairpin's end dragged a note later: its own voice's dynamics moved, nothing written in voice 1's",
      got[0] == before[0][0] and got[1] == ["move hairpin endpoint"] and got[3] != before and all(c[2] == 1 for c in got[3]) and len(got[3]) == len(before), got)

# What's deleted: by the core (deletes.rs), one undo step each
def undos():
    return [u.replace("Score Editor: ", "") for u in to_py(s22.mock.undo) or []]


def pressed(code=""):
    """Delete pressed (after code): the undo steps it made"""
    n = len(undos())
    if code:
        s22.lua.execute(code)
    s22.keys(6579564)
    s22.idle(3)
    return undos()[n:]


def starts():
    return [n[0] for n in to_py(s22.lua.eval("MOCK.tracks[1].items[1].notes")) or []]


def kinds():
    return sorted(to_py(s22.lua.eval("(function() local o = {} for _, m in ipairs(require('score_query').marks(MOCK.ST.layout, {})) do "
                                     "if m.kind == 'text' or m.kind == 'dyn' or m.kind == 'artic' then o[#o + 1] = m.kind .. ' ' .. m.tick end end return o end)()")) or [])


s22 = Session("""MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 16, ccs = {}, notes = {
  { 0, 960, 72, false, 80, 0 }, { 960, 1920, 74, false, 80, 0 }, { 1920, 2880, 76, false, 80, 0 }, { 2880, 5760, 77, false, 80, 0 },
  { 7680, 8640, 72, false, 80, 0 }, { 9600, 10560, 74, false, 80, 0 }, { 10560, 11520, 76, false, 80, 0 }, { 11520, 12480, 77, false, 80, 0 } } } } } }, { 1 })""")
started(s22)
s22.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "PV" then MOCK.PV = v end end')
s22.lua.execute("""local S, act = require("score_reads"), MOCK.PV.act
  local take = MOCK.tracks[1].items[1].take
  local function sel(i) reaper.MIDI_SelectAll(take, false); reaper.MIDI_SetNote(take, i - 1, true) end
  sel(1); act("dynamic", { name = "p" })
  sel(2); act("custom", { text = "dolce", effect = "none" }); act("artic", { name = "staccato", states = { { 15, 3 } } })
  sel(5); act("dynamic", { name = "ff" }); act("custom", { text = "largo", effect = "none" })
  require("score_reads").set_clef_change(MOCK.tracks[1], "clefs", 10560, "alto")
  reaper.MIDI_SelectAll(take, false); MOCK.reread()""")
s22.idle(3)
MARK = """for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {})) do if m.label == "%s" then MOCK.ST.sel_mark = m end end"""
got = [kinds(), pressed(MARK % "dolce"), kinds(), s22.lua.eval("MOCK.ST.sel_mark")]
check("a custom marking selected, Delete: gone, one step, the others kept (212)",
      got == [["artic 960", "dyn 0", "dyn 7679", "text 7680", "text 960"], ["remove dolce"], ["artic 960", "dyn 0", "dyn 7679", "text 7680"], None], got)

got = [pressed("""local l = {} for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {})) do
  if m.tick >= 7679 and (m.kind == "text" or m.kind == "dyn") then l[#l + 1] = m end end MOCK.ST.sel_marks = l"""), kinds(), s22.lua.eval("MOCK.ST.sel_marks")]
check("a box's markings, Delete: both gone in one step", got == [["delete 2 markings"], ["artic 960", "dyn 0"], None], got)

FILTER = """MOCK.menu_choice = "Filter by>%s"; MOCK.ribbon("filter"); MOCK.menu_choice = 0; NOTICE = MOCK.ST.notice.text"""
n = len(undos())
s22.lua.execute(FILTER % "Slurs")
got = [s22.lua.eval("NOTICE"), undos()[n:]]
s22.lua.execute(FILTER % "Articulations")
got += [s22.lua.eval("NOTICE"), undos()[n:], pressed(), kinds()]
check("Filter by: none of a kind, said and nothing done; every one of it selected, said, no step; Delete: gone, one step",
      got == ["No slurs in the score.", [], "Selected 1 articulations in the score.", [], ["delete 1 markings"], ["dyn 0"]], got)

xy = to_py(s22.lua.eval("(function() local h = require('score_query').notes(MOCK.ST.layout, { tick = 3840 })[1]; "
                        "return { require('score_where').mark_screen_of({ staff = 1 }, (h.x1 + h.x2) / 2, (h.y1 + h.y2) / 2) } end)()"))
s22.click(xy)
got = [s22.lua.eval("MOCK.ST.sel_piece and MOCK.ST.sel_piece.tick"), pressed(), [tuple(n[:2]) for n in to_py(s22.lua.eval("MOCK.tracks[1].items[1].notes"))][3:5]]
check("a tied note's second notehead clicked, Delete: that piece alone goes", got == [3840, ["delete notes"], [(2880, 3840), (7680, 8640)]], got)

got = [s22.kept_clefs(), pressed("MOCK.ST.sel_bars = { a = { staff = 1, bar = 2 }, b = { staff = 1, bar = 2 } }; MOCK.ST.reselect = true; MOCK.reread()"),
       s22.kept_clefs(), starts()]
check("a bar selected, Delete: its notes and its clef change, one step",
      got[0] != "" and got[1:] == [["delete notes"], "", [0, 960, 1920, 2880, 11520]], got)

# How the selected notes are written: by the core (note_acts.rs), one undo step each. A clarinet in
# B flat shown at written pitch (concert G major: A major written) and a piano on two staves
s23 = Session("""MOCK.setup({ { name = "Clarinet in Bb", items = { { pos = 0, len = 8, ccs = {}, notes = {
    { 0, 960, 64, true, 80, 0 }, { 960, 1920, 69, false, 80, 0 }, { 1920, 5760, 71, false, 80, 0 } } } } },
  { name = "Piano", items = { { pos = 0, len = 8, ccs = {}, notes = {
    { 0, 480, 72, false, 80, 0 }, { 480, 960, 74, false, 80, 0 }, { 960, 1920, 76, false, 80, 0 }, { 0, 3840, 40, false, 80, 0 } } } } } }, {})
MOCK.projext["ScoreEditor/score_key"] = "1,0"; MOCK.projext["ScoreEditor/written"] = "1"
MOCK.ext["ScoreEditor/no_smooth"] = "1" """)
started(s23)
s23.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "PV" then MOCK.PV = v end end')


def written(code="", keys=(), cap=0, pick=None):
    """the notes picked (track, places), the code run or the keys pressed: the undo steps made"""
    if pick:
        s23.frame("""for t = 1, 2 do local k = MOCK.tracks[t].items[1].take
          for i = 0, select(2, reaper.MIDI_CountEvts(k)) - 1 do reaper.MIDI_SetNote(k, i, false) end end
          for _, i in ipairs({ %s }) do reaper.MIDI_SetNote(MOCK.tracks[%d].items[1].take, i - 1, true) end""" % (",".join(map(str, pick[1])), pick[0]))
        s23.idle()
    n = len(to_py(s23.mock.undo) or [])
    if code:
        s23.frame(code)
    if keys:
        s23.keys(*keys, cap=cap)
    s23.idle()
    return [u.replace("Score Editor: ", "") for u in (to_py(s23.mock.undo) or [])[n:]]


def pitches(t, sel=False):
    return [n[2] for n in to_py(s23.lua.eval(f"MOCK.tracks[{t}].items[1].notes")) if n[3] or not sel]


def take_ext(t, key):
    return s23.lua.eval(f'MOCK.tracks[{t}].items[1].take.ext["P_EXT:ScoreEditor.{key}"]') or ""


UP = 30064
got = [written('MOCK.PV.act("accidental", { alter = 0, staff = 1, tick = 0 })', pick=(1, [1])), pitches(1),
       written('MOCK.PV.act("accidental", { alter = 1 })'), pitches(1)]
check("an accidental goes on the written note (concert E, written F sharp): made natural by the note given (a menu's), sharp again by the first selected (the palette's)",
      got == [["natural"], [63, 69, 71], ["sharp"], [64, 69, 71]], got)
got = [written(keys=[UP], pick=(1, [1, 2])), pitches(1), written(keys=[UP], cap=8), pitches(1)]
check("Up: each note onto the next of its key at concert pitch (E to F sharp in G major, A to B); Shift+Up: a semitone",
      got == [["move notes"], [66, 71, 71], ["transpose"], [67, 72, 71]], got)
got = [written('MOCK.PV.act("respell")'), pitches(1), take_ext(1, "spell") != ""]
check("respelled: the same pitch, its spelling kept with the take", got == [["respell"], [67, 72, 71], True], got)

got = [written('MOCK.PV.act("interval", { n = 3, dir = 1 })', pick=(2, [2])), pitches(2), pitches(2, True),
       written('MOCK.PV.act("interval", { n = 8, dir = -1 })'), pitches(2, True)]
check("a third above in the key (D: F sharp), an octave below that: each the selection then",
      got == [["add interval above"], [40, 72, 74, 78, 76], [78], ["add interval below"], [66]], got)

got = [written('MOCK.PV.act("cross", { dir = 1 })', pick=(2, [5])), take_ext(2, "cross"), written('MOCK.PV.act("cross", { dir = -1 })'), take_ext(2, "cross"),
       written('MOCK.PV.act("cross")'), take_ext(2, "cross"), written('MOCK.PV.act("cross")'), take_ext(2, "cross")]
check("a chord to the staff below and back; to its instrument's other staff (no direction) and back",
      got == [["cross to the staff below"], "480:1", ["cross to the staff above"], "", ["cross to the other staff"], "480:1", ["cross to the other staff"], ""], got)
got = [written('MOCK.PV.act("cross")', pick=(1, [2])), take_ext(1, "cross")]
check("...on an instrument of one staff: it stays", got == [["cross to the other staff"], ""], got)

got = [written('MOCK.PV.act("look", { kind = "stem", value = "d" })', pick=(2, [2, 5])), take_ext(2, "notation"),
       written('MOCK.PV.act("look", { kind = "beam", value = "b" })'), take_ext(2, "notation"),
       written('MOCK.PV.act("look", { kind = "stem" }); MOCK.PV.act("look", { kind = "beam" })'), take_ext(2, "notation")]
check("stems down, a beam broken, both automatic again",
      got == [["stem direction"], "0:d 480:d", ["beaming"], "0:db 480:db", ["stem direction", "beaming"], ""], got)

got = [written('MOCK.PV.act("voice", { v = 2 })', pick=(2, [2])), [n[5] for n in to_py(s23.lua.eval("MOCK.tracks[2].items[1].notes"))],
       written('MOCK.PV.act("voice", { v = 1 })'), [n[5] for n in to_py(s23.lua.eval("MOCK.tracks[2].items[1].notes"))]]
check("into voice 2 and back into voice 1", got[0] == ["voice 2"] and sum(got[1]) == 1 and got[2] == ["voice 1"] and sum(got[3]) == 0, got)

got = [written('MOCK.PV.act("artic", { name = "staccato", states = { { 15, 3 } } })', pick=(2, [2])),
       written('MOCK.PV.act("flip_articulations")'), take_ext(2, "notation"),
       written("""for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {})) do if m.kind == "artic" then MOCK.ST.sel_mark = m end end""", keys=[ord("x")],
               pick=(2, [])), take_ext(2, "notation")]
check("a staccato to the other side: the selected notes'; X on the dot itself: back",
      got == [["staccato"], ["flip articulations"], "0:a", ["flip articulations"], ""], got)

got = to_py(s23.lua.eval("""(function()
  local PV, st, n = MOCK.PV, MOCK.ST, #(MOCK.undo or {})
  local unison = PV.act("interval", { n = 1, dir = 1 })      -- (the key 1)
  local none = PV.act("transpose", { by = 1 })               -- (nothing selected)
  return { unison, none, #(MOCK.undo or {}) - n, st.message or "" }
end)()"""))
got.append(empty().lua.eval('(MOCK.PV.act("transpose", { by = 1 }))'))
check("no note selected: no step; no interval of 1; no score shown: nothing done", got == [False, True, 0, "", False], got)

# How long the selected notes are: by the core (value_acts.rs), one undo step each. A flute (from beat
# 2, two notes tied over the barline) and a piano on two staves
s24 = Session("""MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 8, ccs = {}, notes = {
    { 0, 960, 72, false, 80, 0 }, { 960, 1920, 74, false, 80, 0 }, { 1920, 5760, 76, false, 80, 0 }, { 1920, 5760, 79, false, 80, 0 },
    { 7680, 8640, 77, false, 80, 0 } } } } },
  { name = "Piano", items = { { pos = 0, len = 8, ccs = {}, notes = {
    { 0, 480, 72, false, 80, 0 }, { 480, 960, 74, false, 80, 0 }, { 960, 1920, 76, false, 80, 0 }, { 960, 1920, 40, false, 80, 0 } } } } } }, {})
MOCK.projext["ScoreEditor/score_key"] = "0,0"; MOCK.ext["ScoreEditor/no_smooth"] = "1" """)
started(s24)
s24.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "PV" then MOCK.PV = v end end')


def valued(code="", keys=(), cap=0, pick=None):
    """the notes picked (track, places), the code run or the keys pressed: the undo steps made"""
    if pick:
        s24.frame("""for t = 1, 2 do local k = MOCK.tracks[t].items[1].take
          for i = 0, select(2, reaper.MIDI_CountEvts(k)) - 1 do reaper.MIDI_SetNote(k, i, false) end end
          for _, i in ipairs({ %s }) do reaper.MIDI_SetNote(MOCK.tracks[%d].items[1].take, i - 1, true) end
          MOCK.state_count = (MOCK.state_count or 1) + 1""" % (",".join(map(str, pick[1])), pick[0]))
        s24.idle()
    n = len(to_py(s24.mock.undo) or [])
    if code:
        s24.frame(code)
    if keys:
        s24.keys(*keys, cap=cap)
    s24.idle()
    return [u.replace("Score Editor: ", "") for u in (to_py(s24.mock.undo) or [])[n:]]


def spans(t):
    return [tuple(n[:3]) for n in to_py(s24.lua.eval(f"MOCK.tracks[{t}].items[1].notes"))]


def entered():
    return [s24.lua.eval(f"MOCK.ST.{k}") for k in ("dur", "dots")]


def again():
    """the score as it was at first"""
    s24.lua.execute("""for t = 1, 2 do local it = MOCK.tracks[t].items[1]
        if not COPIES then it.first = {}; for i, n in ipairs(it.notes) do it.first[i] = { table.unpack(n) } end end
        it.notes = {}; for i, n in ipairs(it.first) do it.notes[i] = { table.unpack(n) } end
        it.take.ext = {} end
      COPIES = true; MOCK.state_count = (MOCK.state_count or 1) + 1; MOCK.reread()""")
    s24.idle(2)


again()
got = [valued('MOCK.PV.act("value", { dur = 1920 })', pick=(1, [5])), spans(1)[4], entered(),
       valued(keys=[ord(".")]), spans(1)[4], entered(), valued(keys=[ord(".")]), spans(1)[4], entered(),
       valued(keys=[ord(".")]), spans(1)[4], entered(), valued('MOCK.PV.act("value", { dots = "single-dot" })'), spans(1)[4]]
check("a value from the menu: a half, entered then; . a dot, two, none (the note's own); Dotted: one",
      got == [["note value"], (7680, 9600, 77), [1920, 0], ["note value"], (7680, 10560, 77), [1920, 1], ["note value"], (7680, 11040, 77), [1920, 2],
              ["note value"], (7680, 9600, 77), [1920, 0], ["note value"], (7680, 10560, 77)], got)
again()

# (the tied E and G: noteheads at 1920 and 3840)
got = [valued('MOCK.ST.dur, MOCK.ST.dots = 960, 2; MOCK.PV.act("value", { dots = "dot" })', pick=(1, [3])), entered(), spans(1)[2]]
check("a dot on a tied note: the value entered before goes on to its next", got == [["note value"], [960, 0], (1920, 2880, 76)], got)
again()

HEAD = """local h = require("score_query").notes(MOCK.ST.layout, { staff = 1, tick = %d })[1]; MOCK.PV.act("note_menu", { i = h.i })"""
got = [valued(HEAD % 1920 + '; MOCK.PV.act("tie")', pick=(1, [3, 4])), spans(1)[2:6]]
again()
got += [valued(HEAD % 3840 + '; MOCK.PV.act("tie")', pick=(1, [3, 4])), spans(1)[2:4]]
again()
s24.frame(HEAD % 0)                                          # (clicked before the two were selected: not one of them)
got += [valued('MOCK.PV.act("tie")', pick=(1, [3, 4])), spans(1)[2:6]]
again()
cut = [(1920, 3840, 76), (1920, 3840, 79), (3840, 5760, 76), (3840, 5760, 79)]
check("Enter on two tied notes: untied where one's first notehead was clicked; on the last, held for that piece again; elsewhere, untied at their first",
      got == [["untie"], cut, ["tie"], [(1920, 7680, 76), (1920, 7680, 79)], ["untie"], cut], got)

got = [valued('MOCK.PV.act("tuplet", { n = 3 })', pick=(2, [1, 2])), spans(2)]
again()
check("two 8ths of a piano's right hand made a triplet: a third 8th's rest, the left hand's notes kept",
      got == [["tuplet"], [(0, 320, 72), (320, 640, 74), (960, 1920, 40), (960, 1920, 76)]], got)

got = [valued('MOCK.PV.act("tuplet", { n = 3 })', pick=(2, [2, 3])), spans(2), valued('MOCK.PV.act("value", { dur = 240 })', pick=(2, [2])), spans(2)[1]]
again()
check("...from the second 8th on: the upper staff's notes it takes over go, not the lower's; its first note then a 16th: a 16th of the triplet",
      got[0] == ["tuplet"] and (960, 1920, 40) in got[1] and got[2] == ["note value"] and got[3][:2] == (480, 640), got)

got = [valued('MOCK.ST.input, MOCK.ST.caret, MOCK.ST.caret_staff = true, 480, 2; MOCK.PV.act("tuplet", { n = 3 })', pick=(2, [1])), s24.lua.eval("MOCK.ST.caret")]
check("in note input: what's entered next goes after the group", got == [["tuplet"], 960], got)
s24.lua.execute("MOCK.ST.input = false")
again()

again()
HEARD = """(function() for i = #MOCK.stuffed, 1, -1 do local x = MOCK.stuffed[i]; if x[2] == 176 and x[3] == 15 then return x[4] end end end)()"""
valued('MOCK.PV.act("voice", { v = 2 })', pick=(1, [4]))
valued('MOCK.PV.act("artic", { name = "staccato", states = { { 15, 3 } } })')
valued('MOCK.PV.act("value", { dur = 960 })')
xy = to_py(s24.lua.eval("(function() local h = require('score_query').notes(MOCK.ST.layout, { staff = 1, tick = 1920, voice = 1 })[1]; "
                        "return { require('score_where').mark_screen_of({ staff = 1 }, (h.x1 + h.x2) / 2, (h.y1 + h.y2) / 2) } end)()"))
s24.click(xy)
got = s24.lua.eval(HEARD)
check("a note of voice 1 clicked after an edit of voice 2's staccato one with it: heard with voice 1's articulations", got == 0, got)

got = to_py(s24.lua.eval("""(function()
  local PV, st, take = MOCK.PV, MOCK.ST, MOCK.tracks[1].items[1].take
  for t = 1, 2 do reaper.MIDI_SelectAll(MOCK.tracks[t].items[1].take, false) end
  local n = #(MOCK.undo or {})
  st.message = nil
  local none = { (PV.act("value")), (PV.act("tie")), (PV.act("tuplet", { n = 5 })) }
  return { none, #(MOCK.undo or {}) - n, st.message or "" }
end)()"""))
got.append(to_py(empty().lua.eval('{ (MOCK.PV.act("value")), (MOCK.PV.act("tie")), (MOCK.PV.act("tuplet", { n = 5 })) }')))
check("no note selected: no step; no score shown: nothing done", got == [[True] * 3, 0, "", [False] * 3], got)

# The markings put on the selected notes: by the core (mark_acts.rs), one undo step each. In G major,
# a flute (its fourth note tied over the barline) and a piano on two staves
s25 = Session("""MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 8, ccs = {}, notes = {
    { 0, 960, 72, false, 80, 0 }, { 960, 1920, 74, false, 80, 0 }, { 1920, 2880, 76, false, 80, 0 }, { 2880, 5760, 78, false, 80, 0 },
    { 5760, 7680, 79, false, 80, 0 } } } } },
  { name = "Piano", items = { { pos = 0, len = 8, ccs = {}, notes = {
    { 0, 960, 72, false, 80, 0 }, { 960, 1920, 74, false, 80, 0 }, { 0, 1920, 40, false, 80, 0 } } } } } }, {})
MOCK.projext["ScoreEditor/score_key"] = "1,0"; MOCK.ext["ScoreEditor/no_smooth"] = "1" """)
started(s25)
s25.lua.execute('''for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "PV" then MOCK.PV = v end end
  for t = 1, 2 do local it = MOCK.tracks[t].items[1]; it.first = {}; for i, n in ipairs(it.notes) do it.first[i] = { table.unpack(n) } end end''')


def marked(code="", keys=(), pick=None):
    """the notes picked (track, their starts and pitches), the code run or the keys pressed: the undo steps made"""
    if pick:
        s25.frame("""for t = 1, 2 do for _, n in ipairs(MOCK.tracks[t].items[1].notes) do n[4] = false
            if t == %d then for _, w in ipairs({ %s }) do if n[1] == w[1] and n[3] == w[2] then n[4] = true end end end end end
          MOCK.state_count = (MOCK.state_count or 1) + 1""" % (pick[0], ", ".join("{ %d, %d }" % x for x in pick[1])))
        s25.idle()
    n = len(to_py(s25.mock.undo) or [])
    if code:
        s25.frame(code)
    if keys:
        s25.keys(*keys)
    s25.idle()
    return [u.replace("Score Editor: ", "") for u in (to_py(s25.mock.undo) or [])[n:]]


def ccs(t, cc):
    return sorted(tuple(int(x) for x in (c[0], c[2], c[3] or 0)) for c in to_py(s25.lua.eval(f"MOCK.tracks[{t}].items[1].ccs")) or [] if c[1] == cc)


def kept_with(t, key):
    return s25.lua.eval(f'MOCK.tracks[{t}].items[1].take.ext["P_EXT:ScoreEditor.{key}"]') or ""


def unmarked():
    """the score as it was at first"""
    s25.lua.execute("""for t = 1, 2 do local tr, it = MOCK.tracks[t], MOCK.tracks[t].items[1]
        it.notes, it.ccs = {}, {}; for i, n in ipairs(it.first) do it.notes[i] = { table.unpack(n) } end
        it.take.ext, tr.ext = {}, tr.ext or {}
        for k in pairs(tr.ext) do if k:find("dynamics_staff") or k:find("pins_text") or k:find("lanes") then tr.ext[k] = nil end end end
      MOCK.state_count = (MOCK.state_count or 1) + 1; MOCK.ST.message = nil; MOCK.reread()""")
    s25.idle()


FL = [(0, 72), (960, 74), (1920, 76), (2880, 78), (5760, 79)]
got = [marked('MOCK.PV.act("artic", { name = "accent", states = { { 25, 8 } } })', pick=(1, [FL[0], FL[2]])), ccs(1, 25)]
check("an accent on two notes apart: on them only", got == [["accent"], [(0, 8, 0), (959, 0, 0), (1919, 8, 0), (2879, 0, 0)]], got)
got = [marked('MOCK.PV.act("state", { name = "pizz.", cc = 18, value = 12 })', pick=(1, [FL[1]])), ccs(1, 18)]
check("a technique: from the note on", got == [["pizz."], [(959, 12, 0)]], got)
got = [marked('MOCK.PV.act("state", { name = "let ring", cc = 103, value = 1 })', pick=(2, [(0, 72)])),
       [n[1] for n in to_py(s25.lua.eval("MOCK.tracks[2].items[1].notes")) if n[0] == 0 and n[2] == 72][0] > 960,
       marked('MOCK.PV.act("state", { name = "let ring off", cc = 103, value = 0 })'),
       [n[1] for n in to_py(s25.lua.eval("MOCK.tracks[2].items[1].notes")) if n[0] == 0 and n[2] == 72][0]]
check("let ring: the note sounds on past its value; off: it stops there again", got == [["let ring"], True, ["let ring off"], 960], got)
unmarked()

got = [marked('MOCK.PV.act("custom", { text = "sempre | stacc.", effect = "staccato" })', pick=(1, [FL[1]])), kept_with(1, "custom_marks").split("|")[2:3], ccs(1, 15),
       marked('MOCK.PV.act("custom", { text = "dolce", effect = "none" })'),
       marked('MOCK.PV.act("custom", { text = "punta", effect = "marcato" })', pick=(1, [FL[4]])), ccs(1, 25)[:1],
       marked('MOCK.PV.act("custom", { text = "sordino", effect = "con_sord" })'), ccs(1, 16),
       marked('MOCK.PV.act("custom", { text = "piano", effect = "p" })'), ccs(1, 11)]
check("the dictionary's markings: an articulation's text in one step; what it plays and the text, too",
      got == [["marking sempre | stacc."], ["staccato"], [(959, 3, 0)], ["custom marking dolce"], ["marking punta"], [(5759, 9, 0)],
              ["custom marking sordino"], [(5759, 55, 0)], ["custom marking piano"], [(5759, 49, 0)]], got)
got = [marked('MOCK.PV.act("text_mark", { text = "3", class = "fingering" })', pick=(1, [FL[0]])), "0|72||3|fingering" in kept_with(1, "custom_marks")]
check("a fingering on a note", got == [["fingering marking 3"], True], (got, kept_with(1, "custom_marks")))
unmarked()

STAFF = '(MOCK.tracks[2].ext or {})["P_EXT:ScoreEditor.dynamics_staff"] or ""'
got = [marked('MOCK.PV.act("dynamic", { name = "f" })', pick=(2, [(0, 40)])), ccs(2, 11), s25.lua.eval(STAFF),
       marked('MOCK.PV.act("dynamic", { name = "mf" })', pick=(2, [(0, 72)])), ccs(2, 11), s25.lua.eval(STAFF),
       marked('MOCK.PV.act("dynamic", { name = "p" })', pick=(2, [(0, 72), (0, 40)])), s25.lua.eval(STAFF),
       [n[4] for n in to_py(s25.lua.eval("MOCK.tracks[2].items[1].notes"))]]
check("a dynamic on a piano's staff: written on the one its notes are on; the notes' velocities follow it",
      got == [["dynamic f"], [(0, 96, 0)], "0:2;", ["dynamic mf"], [(0, 80, 0)], "0:1;", ["dynamic p"], "0:1;", [49, 49, 49]], got)
unmarked()
got = [marked('MOCK.PV.act("dynamic", { name = "sfz" })', pick=(1, [FL[1]])), ccs(1, 25), "|sfz|sfz" in kept_with(1, "custom_marks"),
       marked('MOCK.PV.act("dynamic", { name = "fp" })', pick=(1, [FL[2]])), [v for _, v, _ in ccs(1, 11)]]
check("sfz: an accent and its text, one step; fp: f held a moment, then p", got == [["sfz"], [(959, 8, 0), (1919, 0, 0)], True, ["dynamic fp"], [127, 127, 49]], got)
unmarked()

PIECE = "MOCK.ST.sel_piece = { tick = %d }; "
got = [marked(PIECE % 3840 + 'MOCK.PV.act("dynamic", { name = "f" })', pick=(1, [FL[3]])), ccs(1, 11), marked(keys=[ord("H")]), ccs(1, 11),
       marked(PIECE % 2880 + 'MOCK.PV.act("dynamic", { name = "p" })'), ccs(1, 11)[0]]
check("on a tied note's later piece selected on its own: there, a hairpin along it; on its first: the whole note's",
      got == [["dynamic f"], [(3840, 96, 0)], ["diminuendo"], [(3840, 96, 1), (5759, 81, 0)], ["dynamic p"], (2879, 49, 0)], got)
unmarked()

PIN = """for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {})) do if m.kind == "pin" then PIN = m.i end end; """
got = [marked('MOCK.PV.act("dynamic", { name = "p" })', pick=(1, [FL[0]])), marked(keys=[ord("h")], pick=(1, FL[:3])), ccs(1, 11),
       marked(PIN + 'MOCK.PV.act("hairpin_text", { i = PIN, on = true })'), s25.lua.eval('MOCK.tracks[1].ext["P_EXT:ScoreEditor.pins_text"]'),
       marked(PIN + 'MOCK.PV.act("hairpin_text", { i = PIN, on = false })'), s25.lua.eval('MOCK.tracks[1].ext["P_EXT:ScoreEditor.pins_text"]') or "",
       marked('MOCK.PV.act("hairpin_text", { i = 9999, on = true })')]
check("h: a crescendo from the p over the notes; written as text, then as a wedge again; no such marking: nothing",
      got == [["dynamic p"], ["crescendo"], [(0, 49, 1), (1919, 65, 0)], ["hairpin as text"], "0", ["hairpin as a wedge"], "", []], got)
unmarked()

got = [marked(keys=[ord("s")], pick=(1, FL[:3])), len(ccs(1, 19)), marked(keys=[ord("s")]), [v for _, v, _ in ccs(1, 19) if v],
       marked(keys=[ord("p")], pick=(2, [(0, 72), (960, 74)])), ccs(2, 64), marked(keys=[ord("p")]), [v for _, v, _ in ccs(2, 64) if v]]
check("s and p: a slur, the pedal; again: gone, the step called by what it did",
      got == [["slur"], 2, ["remove slur"], [], ["pedal"], [(0, 127, 0), (1919, 0, 0)], ["remove pedal"], []], got)
unmarked()

got = [marked('MOCK.PV.act("ornament", { kind = "mo" })', pick=(1, [FL[2], FL[4]])), kept_with(1, "ornament"),
       marked('MOCK.PV.act("ornament")'), kept_with(1, "ornament"),
       marked('MOCK.PV.act("trill_line")', pick=(1, FL[2:4])), kept_with(1, "ornament"),
       marked('MOCK.PV.act("ornament")', pick=(1, [FL[2]])), kept_with(1, "ornament")]
check("ornaments with the key's neighbours (G major: E's F sharp and D, G's A and F sharp), taken away; a trill line over two notes, in its key",
      got == [["ornament"], "1920:mo:2:2 5760:mo:2:1", ["remove ornament"], "", ["trill line"], "1920:tl:2:2:5760:1", ["remove ornament"], ""], got)
unmarked()
got = [marked('MOCK.PV.act("grace")', pick=(1, [FL[2]])), [n[2] for n in to_py(s25.lua.eval("MOCK.tracks[1].items[1].notes")) if 1700 < n[0] < 1920]]
check("a grace note: a step of the key above (E: F sharp)", got == [["grace note"], [78]], got)
unmarked()

ACTS = """(function() local PV, o = MOCK.PV, {}
  for i, a in ipairs({ { "artic", { name = "x", states = { { 25, 8 } } } }, { "state", { name = "x", cc = 18, value = 12 } }, { "custom", { text = "x", effect = "none" } },
    { "text_mark", { text = "x" } }, { "dynamic", { name = "f" } }, { "dynamic", { name = "sfz" } }, { "hairpin", { dir = 1 } }, { "slur" }, { "pedal" }, { "ornament", { kind = "tr" } },
    { "trill_line" }, { "grace" } }) do o[i] = PV.act(a[1], a[2]) end
  return o end)()"""
marked(pick=(1, []))
steps = len(to_py(s25.mock.undo) or [])
got = [to_py(s25.lua.eval(ACTS)), s25.lua.eval("MOCK.ST.message or ''")]
got += [to_py(empty().lua.eval(ACTS))]
check("no note selected: no step; no score shown: nothing done", got == [[True] * 12, "", [False] * 12] and len(to_py(s25.mock.undo) or []) == steps, got)
got = [s25.lua.eval('(MOCK.PV.act("dynamic", { name = "loud" }))'), s25.lua.eval("MOCK.ST.message")]
check("a dynamic it doesn't know: said", got == [True, "Edit failed: act: no dynamic \"loud\""], got)

# Clefs, 8va lines, keys, time signatures and the tempo: by the core (bar_acts.rs, tempo_acts.rs), one
# undo step each; what has to be typed asked in the editor's dialog. A flute of quarters (its second
# note's bar 2 a half note), a piano on two staves
s26 = Session("""MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 8, ccs = {}, notes = {
    { 0, 960, 72, false, 80, 0 }, { 960, 1920, 74, false, 80, 0 }, { 1920, 2880, 76, false, 80, 0 }, { 2880, 3840, 77, false, 80, 0 },
    { 3840, 5760, 79, false, 80, 0 }, { 5760, 7680, 81, false, 80, 0 }, { 7680, 11520, 72, false, 80, 0 } } } } },
  { name = "Piano", items = { { pos = 0, len = 8, ccs = {}, notes = {
    { 0, 1920, 84, false, 80, 0 }, { 1920, 3840, 86, false, 80, 0 }, { 0, 3840, 40, false, 80, 0 } } } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1" """)
started(s26)
s26.lua.execute("""for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "PV" then MOCK.PV = v end end
  function ACT(name, facts) local e, r = MOCK.PV.act(name, facts); DID, R = e, r end
  function PICK(t, l) for i, tr in ipairs(MOCK.tracks) do for _, n in ipairs(tr.items[1].notes) do n[4] = false
      if i == t then for _, s in ipairs(l) do if n[1] == s and n[3] > 60 then n[4] = true end end end end end
    MOCK.ST.sel_bars = nil; MOCK.state_count = (MOCK.state_count or 1) + 1 end
  function BARS(s1, s2, b1, b2) local ED = require("score.editor")
    ED.bars({ op = "select", staff = s1, bar = b1, extend = false }); ED.bars({ op = "select", staff = s2, bar = b2, extend = true }) end""")


def acted(code, pick=None):
    """the notes picked (their track, their starts), the code run: the undo steps made"""
    if pick:
        s26.lua.execute("PICK(%d, { %s })" % (pick[0], ", ".join(map(str, pick[1]))))
        s26.idle()
    n = len(to_py(s26.mock.undo) or [])
    s26.frame("MOCK.ST.notice = nil; " + code + " NOTE = (MOCK.ST.notice or {}).text")
    s26.idle(2)
    return [u.replace("Score Editor: ", "") for u in (to_py(s26.mock.undo) or [])[n:]]


def clefs(t, key="clefs"):
    return [(c["tick"], c["clef"]) for c in to_py(s26.lua.eval(f'require("score_reads").clef_changes(MOCK.tracks[{t}], "{key}")')) or []]


def lines(t, key="ottava"):
    return [(x["t1"], x["t2"], x["dir"]) for x in to_py(s26.lua.eval(f'require("score_reads").ottavas(MOCK.tracks[{t}], "{key}")')) or []]


def proj(key):
    return s26.lua.eval(f'MOCK.projext["ScoreEditor/{key}"]') or ""


got = [acted('ACT("clef", { staff = 1, tick = 1920, clef = "bass" })'), clefs(1),
       acted('ACT("clef", { staff = 3, tick = 0, clef = "alto" })'), clefs(2, "clefs_lower"), clefs(2, "clefs_upper")]
check("a clef change: its staff's, one step", got == [["clef change"], [(1920, "bass")], ["clef change"], [(0, "alto")], []], got)
CLEF = """for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {})) do if m.kind == "clef" and m.staff == 1 then MOCK.ST.sel_mark = m end end """
got = [acted(CLEF + 'ACT("move_clef", { dir = 1 })'), s26.lua.eval("R.to"), clefs(1), s26.lua.eval("MOCK.ST.sel_mark and MOCK.ST.sel_mark.tick"),
       acted('ACT("move_clef", { dir = -1 })'), acted('ACT("move_clef", { dir = -1 })'), s26.lua.eval("R.to"), clefs(1),
       acted('ACT("move_clef", { dir = -1 })'), s26.lua.eval("R.to"), clefs(1)]
check("the clef selected moved to the next note, and back twice; never to the very start; still selected",
      got == [["move clef change"], 2880, [(2880, "bass")], 2880, ["move clef change"], ["move clef change"], 960, [(960, "bass")], [], None, [(960, "bass")]], got)
got = [acted('ACT("clef", { staff = 1, tick = 960 })'), clefs(1)]
check("a clef change taken away", got == [["remove clef change"], []], got)

got = [acted('ACT("ottava", { dir = 1 })', pick=(1, [960, 1920])), lines(1), acted('ACT("ottava", { dir = 0 })'), lines(1),
       acted('BARS(2, 3, 0, 1) ACT("ottava", { dir = -1 })'), lines(2, "ottava_lower"), lines(2, "ottava_upper"), lines(1),
       acted('ACT("ottava", { dir = 1 })', pick=(1, [])), s26.lua.eval("NOTE")]
check("8va over two notes, taken away; 8vb over the bars selected, on each of the piano's staves; nothing selected: said",
      got == [["8va"], [(960, 2880, 1)], ["remove 8va / 8vb"], [], ["8vb"], [(0, 7680, -1)], [(0, 7680, -1)], [], [], "8va / 8vb: select notes or bars first."], got)

got = [acted('ACT("key", { m = 1, fifths = -3 })'), proj("keys"), acted('ACT("key", { m = 1 })'), proj("keys")]
check("a key at bar 2, and none there again", got[0] == got[2] == ["key signature"] and "-3" in got[1] and got[3] == "", got)

ASKED = "(MOCK.last_input or {}).title"
got = [acted('ACT("time_signature", { m = 1, num = 3, den = 4 })'), acted('MOCK.user_input = "7/7" ACT("time_signature", { m = 2 })'), s26.lua.eval(ASKED),
       s26.lua.eval("MOCK.ST.dialog ~= nil"), acted('require("score.editor").dialog({ op = "close" }) MOCK.user_input = "5/8" ACT("time_signature", { m = 2 })'),
       s26.lua.eval("MOCK.ST.dialog == nil"), to_py(s26.lua.eval("(function() local l = {} for m = 0, 3 do local _, _, _, n, d = reaper.TimeMap_GetMeasureInfo(0, m); l[m + 1] = n .. '/' .. d end return l end)()"))]
check("a time signature given, one typed (7/7 refused, its dialog left open; 5/8 taken)",
      got == [["time signature 3/4"], [], "Time signature at bar 3", True, ["time signature 5/8"], True, ["4/4", "3/4", "5/8", "5/8"]], got)
got = [acted('MOCK.user_input = "q.|60" ACT("tempo", { m = 0 })'), s26.lua.eval(ASKED), proj("tempo_beats"),
       acted('MOCK.user_input = "60" ACT("ramp", { dir = -1, m = 0 })'), s26.lua.eval(ASKED), s26.lua.eval("MOCK.ST.dialog ~= nil"),
       acted('require("score.editor").dialog({ op = "close" }) MOCK.user_input = "40" ACT("ramp", { dir = -1, m = 0 })'),
       acted('MOCK.user_input = nil ACT("ramp", { dir = 1, m = 1 })')]
check("a tempo typed, its beat kept; a rit. typed in that beat (60 isn't slower, 40 is); a dialog cancelled: nothing",
      got == [["tempo 90.0"], "Tempo at bar 1", "0.000000:1.5000;", [], "rit. from 60", True, ["rit."], []], got)
got = [acted('ACT("a_tempo", { m = 2 })'), acted('ACT("a_tempo", { m = 0 })'), s26.lua.eval("NOTE"), acted('ACT("rubato")', pick=(1, [5760])),
       acted('ACT("fermata", { factor = 2 })'), acted('ACT("rubato_take")'), (s26.lua.eval("(MOCK.ST.said or {}).text") or "").split("\n")[0]]
check("a tempo after the rit., none before it: said; rubato and a fermata at the note selected; no item to take rubato from: said",
      got == [["a tempo"], [], "a tempo: there is no rit. or accel. before it to come back from.", ["rubato"], ["fermata"], [], "No item is selected in REAPER."], got)

ACTS = """(function() local PV, o = MOCK.PV, {}
  for i, a in ipairs({ { "clef", { staff = 1, tick = 960, clef = "alto" } }, { "move_clef", { dir = 1 } }, { "ottava", { dir = 1 } }, { "ramp", { dir = 1 } }, { "a_tempo" },
    { "fermata", { factor = 2 } }, { "rubato" }, { "rubato_take" }, { "rubato_record" }, { "rubato_again" } }) do o[i] = (PV.act(a[1], a[2])) end
  return o end)()"""
s26.lua.execute("PICK(1, {})")
s26.idle()
steps = len(to_py(s26.mock.undo) or [])
s26.lua.execute("MOCK.ST.message = nil")
got = [to_py(s26.lua.eval(ACTS))[1:], s26.lua.eval("MOCK.ST.message or ''"), len(to_py(s26.mock.undo) or []) - steps]
check("nothing selected: none of them does anything (but the clef, put where it's told)", got == [[False] * 9, "", 1], got)

# Note input, and the notes heard: by the core (input_acts.rs). A flute of quarters in G major (its
# bar 2 a half note and a half rest), a piano on two staves
s27 = Session("""MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 8, ccs = {}, notes = {
    { 0, 960, 72, false, 80, 0 }, { 960, 1920, 74, false, 80, 0 }, { 1920, 2880, 76, false, 80, 0 }, { 2880, 3840, 79, false, 80, 0 },
    { 3840, 5760, 79, false, 80, 0 } } } } },
  { name = "Piano", items = { { pos = 0, len = 8, ccs = {}, notes = {
    { 0, 1920, 84, false, 80, 0 }, { 1920, 3840, 86, false, 80, 0 }, { 0, 3840, 40, false, 80, 0 } } } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.projext["ScoreEditor/score_key"] = "1,0" """)
started(s27)
s27.lua.execute("""for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "PV" then MOCK.PV = v end end
  function PICK(t, l) for i, tr in ipairs(MOCK.tracks) do for _, n in ipairs(tr.items[1].notes) do n[4] = false
      if i == t then for _, s in ipairs(l) do if n[1] == s and n[3] > 60 then n[4] = true end end end end end
    MOCK.ST.sel_bars = nil; MOCK.state_count = (MOCK.state_count or 1) + 1 end""")


def entered(code, pick=None):
    """the notes picked, the act run: whether it edited, the undo steps made, where the caret is and is kept in view"""
    if pick:
        s27.lua.execute("PICK(%d, { %s })" % (pick[0], ", ".join(map(str, pick[1]))))
        s27.idle()
    n = len(to_py(s27.mock.undo) or [])
    s27.frame("MOCK.stuffed = nil; local e, r = " + code + "; DID, TO = e, r.to")
    s27.idle(3)
    return [s27.lua.eval("DID"), [u.replace("Score Editor: ", "") for u in (to_py(s27.mock.undo) or [])[n:]],
            s27.lua.eval("MOCK.ST.caret"), s27.lua.eval("MOCK.ST.caret_staff"), s27.lua.eval("TO")]


def midi(t, a, b):
    return sorted((n[0], n[1], n[2], n[5] if len(n) > 5 else 0) for n in to_py(s27.lua.eval(f"MOCK.tracks[{t}].items[1].notes")) if a <= n[0] < b)


def heard():
    """the pitches played since, low to high"""
    return sorted(to_py(s27.lua.eval("(function() local o = {} for _, m in ipairs(MOCK.stuffed or {}) do if m[2] == 0x90 then o[#o + 1] = m[3] end end return o end)()")) or [])


ST = lambda k: s27.lua.eval(f"MOCK.ST.{k}")
got = [entered('MOCK.PV.act("input")', pick=(1, [960, 1920])), ST("input"), ST("last_pitch")]
check("note input starts after the last note selected, on its staff, its pitch the one to go near", got == [[False, [], 2880, 1, None], True, 76], got)
s27.lua.execute('MOCK.ST.input = false; require("score.editor").bars({ op = "select", staff = 2, bar = 1, extend = false })')
got = [entered('MOCK.PV.act("input")'), s27.lua.eval("MOCK.ST.sel_bars == nil")]
check("...at the start of the bar selected, let go", got == [[False, [], 3840, 2, None], True], got)
s27.lua.execute("PICK(1, {}) MOCK.cursor = 1.3; MOCK.ST.caret_staff = 9")
s27.idle()
got = entered('MOCK.PV.act("input")')
check("...at the edit cursor on the grid (1.3 s: beat 3.6), on the last staff there is", got == [False, [], 2880, 3, None], got)
got = [entered('MOCK.PV.act("caret", { dir = -1 })'), entered('MOCK.PV.act("caret", { dir = 1 })')]
check("the caret a beat back and on, kept in view", got == [[False, [], 1920, 3, 1920], [False, [], 2880, 3, 2880]], got)

got = [entered('MOCK.PV.act("letter", { letter = "f", start = true })', pick=(1, [1920])), midi(1, 1920, 5760), heard(), ST("last_pitch")]
check("a letter: its note after the one selected, over what's there, in the key (F sharp), heard; the caret after it",
      got == [[True, ["insert note"], 3840, 1, 3840], [(1920, 2880, 76, 0), (2880, 3840, 78, 0), (3840, 5760, 79, 0)], [78], 78], got)
s27.lua.execute("MOCK.ST.voice = 2")
got = [entered('MOCK.PV.act("letter", { letter = "d" })'), midi(1, 3840, 5760)]
check("...in voice 2: added, voice 1's note kept", got == [[True, ["insert note"], 4800, 1, 4800], [(3840, 4800, 74, 1), (3840, 5760, 79, 0)]], got)
s27.lua.execute("MOCK.ST.voice, MOCK.ST.grace_next, MOCK.ST.caret = nil, true, 1920")
got = [entered('MOCK.PV.act("letter", { letter = "c" })'), midi(1, 960, 2880), ST("grace_next"), heard()]
check("a grace note: a 32nd before the caret, which stays; not heard",
      got == [[True, ["grace note"], 1920, 1, None], [(960, 1920, 74, 0), (1800, 1920, 72, 0), (1920, 2880, 76, 0)], False, []], got)
s27.lua.execute("MOCK.ST.caret, MOCK.ST.caret_staff = 960, 2")
got = [entered('MOCK.PV.act("rest")'), midi(2, 0, 3840)]
check("a rest: the piano's upper staff only, the note sounding into it cut",
      got == [[True, ["rest"], 1920, 2, 1920], [(0, 960, 84, 0), (0, 3840, 40, 0), (1920, 3840, 86, 0)]], got)
AT = """local h for _, x in ipairs(require("score_query").notes(MOCK.ST.layout, { ids = true })) do if x.staff == 1 and x.ev.tick == 0 then h = x end end
  local X, Y = (h.x1 + h.x2) / 2, (h.y1 + h.y2) / 2 - 1 """
s27.lua.execute(AT + """local mx, my = require("score_where").screen_of(X, Y)
  GHOST = load(reaper.ScoreCore_Overlays(require("score.wire").json({ id = require("score.editor").id(), how = "lines", mx = mx, my = my, view = MOCK.PV.view() })))()
  GHOST.head = GHOST.lines[1].text:match("E Leland %S+ 0 0 %S+ %S+ (%x+)")""")
g = to_py(s27.lua.eval("GHOST"))
got = [g["hint"], g["head"], entered('(function() ' + AT + 'return MOCK.PV.act("input_note", { staff = 1, x = X, y = Y }) end)()'), midi(1, 0, 960), heard()]
check("a click: the note drawn under the mouse, joined to the chord there (C: E over it)",
      got[:2] == ["E5", "ee82a4"] and got[2:] == [[True, ["insert note"], 960, 1, 960], [(0, 960, 72, 0), (0, 960, 76, 0)], [76]], got)

HIT = """(function() for _, h in ipairs(require("score_query").notes(MOCK.ST.layout, { ids = true })) do if h.staff == 1 and h.ev.tick == 0 and h.note.pitch == 72 then return h.i end end end)()"""
got = [entered(f'MOCK.PV.act("click_note", {{ i = {HIT} }})')[:2], heard(), entered('MOCK.PV.act("steps", { by = 1, hear = true })', pick=(1, [0]))[:2], heard(),
       entered('MOCK.PV.act("interval", { n = 3, dir = 1, hear = true })', pick=(1, [2880]))[:2], heard(), entered('MOCK.PV.act("transpose", { by = 1 })')[1], heard()]
check("heard: a note clicked, alone; the notes moved by a key; a chord with its new interval; a menu's transposition: not",
      got == [[False, []], [72], [True, ["move notes"]], [74, 78], [True, ["add interval above"]], [78, 81], ["transpose"], []], got)

# step input: played on a MIDI keyboard (the mock's input history, a frame 30 ms), in note input
def keyed(pitches, vel=70, frames=6):
    """keys struck together, some frames later: the undo steps made, the caret, what's heard"""
    n = len(to_py(s27.mock.undo) or [])
    s27.frame("MOCK.stuffed = nil; for _, p in ipairs({ %s }) do MOCK.play(p, nil, %d) end" % (", ".join(map(str, pitches)), vel))
    s27.idle(frames)
    return [[u.replace("Score Editor: ", "") for u in (to_py(s27.mock.undo) or [])[n:]], ST("caret"), heard()]


s27.lua.execute("MOCK.ST.input, MOCK.ST.caret, MOCK.ST.caret_staff, MOCK.ST.voice = true, 0, 1, nil")
s27.idle(3)
got = [keyed([67, 60]), midi(1, 0, 960), ST("last_pitch")]
check("step input: a chord played on a MIDI keyboard is entered at the caret, over what's there, in one step, and heard",
      got == [[["insert note"], 960, [60, 67]], [(0, 960, 60, 0), (0, 960, 67, 0)], 67], got)
got = [keyed([62]), midi(1, 960, 1920)]
check("...the next key: at the caret, a value on", got == [[["insert note"], 1920, [62]], [(960, 1920, 62, 0)]], got)
s27.lua.execute("MOCK.playing = true")
s27.idle(2)
got = [keyed([64])]
s27.lua.execute("MOCK.playing = false")
s27.idle(3)
got += [ST("caret")]
check("...played along with REAPER: nothing entered, then or after", got == [[[], 1920, []], 1920], got)
s27.lua.execute("MOCK.ST.input = false")
s27.idle(2)
got = keyed([65])
check("...out of note input: nothing entered", got == [[], 1920, []], got)

ACTS = """(function() local o = {} for i, a in ipairs({ { "input" }, { "letter", { letter = "c" } }, { "rest" }, { "input_note", { staff = 1, x = 9, y = 9 } }, { "click_note", { i = 1 } } }) do
    local e = MOCK.PV.act(a[1], a[2]); o[i] = e end return o end)()"""
none = empty()
got = [to_py(none.lua.eval(ACTS)), len(to_py(none.mock.undo) or [])]
s27.lua.execute("MOCK.ST.caret = nil")
got += [s27.lua.eval('(MOCK.PV.act("letter", { letter = "c" }))'), s27.lua.eval("MOCK.ST.message")]
check("no score shown: nothing done; not entering notes: said", got == [[False] * 5, 0, True, "Edit failed: note input: no caret"], got)

# ---- 28: stems turned over and markings dragged up or down, the core's (stem_acts.rs, lifts.rs)
s28 = Session("""MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 8, ccs = { { 0, 11, 80, 0, 0 } }, notes = {
  { 0, 480, 72, false, 90, 0 }, { 480, 960, 74, false, 90, 0 }, { 960, 1440, 76, false, 90, 0 }, { 1440, 1920, 72, false, 90, 0 },
  { 1920, 2400, 65, false, 90, 0 }, { 3840, 7680, 79, false, 90, 0 } } } } } }, { 1 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"; MOCK.projext["ScoreEditor/score_key"] = "0,0" """)
started(s28)
s28.lua.execute("""for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "PV" then MOCK.PV = v end end
function PICK(which) for i, n in ipairs(MOCK.tracks[1].items[1].notes) do n[4] = false; for _, w in ipairs(which) do if w == i then n[4] = true end end end MOCK.state_count = MOCK.state_count + 1 end
local Q = require("score_query")
-- the first marking of a kind: its record, and where it's drawn (a beam's, a flag's ends)
function FIRST(kind) return Q.marks(MOCK.ST.layout, { kinds = { [kind] = true } })[1] end
function AT(kind)
  local m, st, PV = FIRST(kind), MOCK.ST, MOCK.PV
  local ends = {}
  if kind == "beam" or kind == "flag" then for i = 1, #m.anchors // 2 do ends[i] = { require("score_where").anchor_screen(m, i) } end end
  local x, y = require("score_where").screen_of((m.x1 + m.x2) / 2, (m.y1 + m.y2) / 2)
  return { x, y, ends }
end
function STEMS() local o = {} for _, h in ipairs(Q.notes(MOCK.ST.layout, { ids = true })) do o[#o + 1] = h.ev.stem or "none" end return o end""")


def done(n):
    """the undo steps since the n-th, each with what it keeps (4 the items, 1 the tracks, 8 the project)"""
    names, flags = to_py(s28.mock.undo) or [], to_py(s28.lua.eval("MOCK.undo_flags or {}")) or []
    return [[u.replace("Score Editor: ", ""), k] for u, k in list(zip(names, flags))[n:]]


def pressed(xy, to, up=True):
    """the mouse pressed there and dragged by each of these (spaces across, down): what's kept with the
    track after each; let go (up): the undo steps made"""
    sp, n, kept = s28.lua.eval("MOCK.ST.sp"), len(to_py(s28.mock.undo) or []), []
    s28.frame(f"gfx.mouse_x, gfx.mouse_y = {xy[0]}, {xy[1]}; gfx.mouse_cap = 1")
    for dx, dy in to:
        s28.frame(f"gfx.mouse_x, gfx.mouse_y = {xy[0] + dx * sp}, {xy[1] + dy * sp}")
        kept.append(KEPT())
    if not up: return kept
    s28.frame("gfx.mouse_cap = 0"); s28.idle()
    return [kept, done(n)]


KEPT = lambda: s28.lua.eval('MOCK.tracks[1].ext["P_EXT:ScoreEditor.marks_dy"]') or ""
AT = lambda kind: to_py(s28.lua.eval(f'AT("{kind}")'))
FLAGS = lambda: s28.lua.eval('MOCK.tracks[1].items[1].take.ext["P_EXT:ScoreEditor.notation"]') or ""
s28.frame('MOCK.tracks[1].ext["P_EXT:ScoreEditor.marks_dy"] = "beam:0:1.1=1;"; MOCK.reread()')   # (one end lower, by hand)
s28.idle()
was, stems = AT("beam")[2], to_py(s28.lua.eval("STEMS()"))
s28.frame("PICK({ 2 })"); s28.idle()
n = len(to_py(s28.mock.undo) or [])
s28.frame('OLDLAY = MOCK.ST.layout; DID, R = MOCK.PV.act("flip_stems"); FRESH = MOCK.ST.layout ~= OLDLAY')
got = [s28.lua.eval("DID"), s28.lua.eval("R.laid"), s28.lua.eval("FRESH"), done(n), FLAGS(), stems, to_py(s28.lua.eval("STEMS()"))]
check("X: the stems of the beam the note is under all turned, one step; the score as laid out since read at once",
      got[:4] == [True, True, True, [["flip stems", 5]]] and sorted(got[4].split()) == ["0:u", "480:u"] and got[5] == ["down"] * 4 + ["up", "none"]
      and got[6] == ["up"] * 2 + ["down"] * 2 + ["up", "none"], got)
s28.idle()
heads = to_py(s28.lua.eval('(function() local o = {} for _, h in ipairs(require("score_query").notes(MOCK.ST.layout, { ids = true })) do local _, y = require("score_where").screen_of(h.x1, (h.y1 + h.y2) / 2); o[#o + 1] = y end return o end)()'))
now = AT("beam")[2]
got = [[a[1] - h, h - b[1]] for a, b, h in zip(was, now, heads)]
check("...the beam as far from them over them as it was under them", all(abs(a - b) < 0.01 and a > 20 for a, b in got) and abs(got[0][0] - got[1][0]) > 5, got)
s28.keys(ord("x")); s28.idle()
got = [to_py(s28.lua.eval("STEMS()")) == stems, all(abs(a[1] - b[1]) < 0.01 for a, b in zip(was, AT("beam")[2]))]
check("...X again: back as it was", got == [True, True], got)
s28.frame("PICK({ 6 })"); s28.idle()
n = len(to_py(s28.mock.undo) or [])
got = [s28.lua.eval('select(2, MOCK.PV.act("flip_stems")).laid == nil'), done(n)]
check("a note with no beam or flag: its stem's flag only, nothing laid out in between", got == [True, [["flip stems", 4]]], got)
s28.frame("PICK({}) MOCK.projext['ScoreEditor/x'] = nil"); s28.idle()
n = len(to_py(s28.mock.undo) or [])
s28.frame('MOCK.PV.act("flip_stems")'); s28.idle()
check("no note selected: nothing done", done(n) == [], done(n))
s28.frame('MOCK.tracks[1].ext["P_EXT:ScoreEditor.marks_dy"] = nil; MOCK.tracks[1].items[1].take.ext["P_EXT:ScoreEditor.notation"] = nil; MOCK.reread()'); s28.idle()

# (a stem's end, the beam's, a dynamic, the bar numbers)
x, y, ends = AT("flag")
s28.click((x, y))
got = [s28.lua.eval("MOCK.ST.sel_mark and MOCK.ST.sel_mark.kind"), pressed(AT("flag")[2][0], [(0, 0.1), (0, -0.4), (0, -1.6), (3, -1.6)])]
check("a flag's stem by its end: longer as the mouse goes, by quarter spaces; one step, the track's", got == ["flag", [["", "stem:1920:1=-0.5;", "stem:1920:1=-1.5;", "stem:1920:1=-1.5;"], [["move stem", 1]]]], got)
b = AT("beam"); s28.click(((b[2][0][0] + b[2][1][0]) / 2, (b[2][0][1] + b[2][1][1]) / 2))
got = pressed(AT("beam")[2][1], [(0, 1)])
check("a beam's end: that one", got == [["beam:0:1.2=1;stem:1920:1=-1.5;"], [["move beam", 1]]], got)
b = AT("beam")[2]; mid = ((b[0][0] + b[1][0]) / 2, (b[0][1] + b[1][1]) / 2)
got = [pressed(mid, [(0, 0.5), (0, 0)]), pressed(mid, [(0, 0.05)])]
check("...a beam by its middle: both; put back where it was: a step still; not moved a quarter space: none",
      got == [[["beam:0:1.1=0.5;beam:0:1.2=1.5;stem:1920:1=-1.5;", "beam:0:1.2=1;stem:1920:1=-1.5;"], [["move beam", 1]]], [["beam:0:1.2=1;stem:1920:1=-1.5;"], []]], got)
s28.frame('MOCK.tracks[1].ext["P_EXT:ScoreEditor.marks_dy"] = nil; MOCK.reread()'); s28.idle()
b = AT("beam")[2]; mid = ((b[0][0] + b[1][0]) / 2, (b[0][1] + b[1][1]) / 2)
pressed(mid, [(0, -4), (0, -9)], up=False)
at = AT("beam")[2]
got = [abs((at[0][1] + at[1][1]) / 2 - mid[1] + 9 * s28.lua.eval("MOCK.ST.sp")) < 0.01, to_py(s28.lua.eval("STEMS()"))[:4], sorted(FLAGS().split())]
n = len(to_py(s28.mock.undo) or [])
s28.frame("gfx.mouse_cap = 0"); s28.idle()
check("dragged past its notes: their stems turned, the beam where the mouse is; one step, with the items", got + [done(n)] == [True, ["up"] * 2 + ["down"] * 2, ["0:u", "480:u"], [["move beam", 5]]], got + [done(n)])
x, y, _ = AT("dyn")
got = [pressed((x, y), [(0, 2)]), pressed((x, y + 2 * s28.lua.eval("MOCK.ST.sp")), [(2, 0.3)])]
check("a dynamic pulled down: so far down; sideways: not", [got[0][0][0].split(";")[2], got[0][1], got[1][0] == got[0][0]] == ["dyn:0:mf=2", [["move marking", 1]], True], got)
x, y, _ = AT("barnum")
s28.click((x, y))
got = [pressed((x, y), [(0, -1.5)])[1], s28.lua.eval('MOCK.projext["ScoreEditor/bar_numbers_dy"]')]
check("a bar number: all of them, the project's height", got[0][0][0] == "move bar numbers" and got[1] == "-1.5", got)

# ---- 29: copy, cut, paste and repeat, the core's (copy_acts.rs). A flute of quarters, its bars 3 and 4
# empty, a voice-2 half note in bar 2; a piano on two staves, a half note in each hand of bar 1
s29 = Session("""MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 8, ccs = { { 0, 11, 80, 0, 0 }, { 959, 18, 12, 0, 0 } }, notes = {
  { 0, 960, 72, false, 90, 0 }, { 960, 1920, 74, false, 91, 0 }, { 1920, 2880, 76, false, 92, 0 }, { 2880, 3840, 77, false, 93, 0 },
  { 3840, 5760, 79, false, 90, 0 }, { 5760, 7680, 77, false, 90, 0 }, { 3840, 5760, 64, false, 50, 1 } } } } },
  { name = "Piano", items = { { pos = 0, len = 8, ccs = {}, notes = { { 0, 1920, 72, false, 90, 0 }, { 0, 1920, 48, false, 90, 0 }, { 3840, 5760, 50, false, 90, 0 } } } } } }, { 1, 2 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"; MOCK.projext["ScoreEditor/score_key"] = "0,0"
local ext = MOCK.tracks[1].ext
ext["P_EXT:ScoreEditor.marks_dy"] = "dyn:0:mf=2;artic:960:pizz.=-1;junk=1;"
ext["P_EXT:ScoreEditor.lyrics"] = "0\\t-\\tla\\n0\\t2\\tmi\\n1\\t\\tlo\\n"
ext["P_EXT:ScoreEditor.slurs_flip"] = "1"
ext["P_EXT:ScoreEditor.clefs"] = "2:alto;"
ext["P_EXT:ScoreEditor.ottava"] = "2:3:1;"
MOCK.projext["ScoreEditor/breaks"] = "0:page 1:hold"
MOCK.projext["ScoreEditor/hidden_marks"] = "no bars here\\ndyn|mf|0|" .. reaper.GetTrackGUID(MOCK.tracks[1]) .. ":0" """)
started(s29)
s29.lua.execute("""for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "PV" then MOCK.PV = v end end
-- the notes of a track selected by where they start and their pitch (none: no note), no passage nor marking
function PICK(t, which)
  MOCK.ST.sel_bars, MOCK.ST.sel_mark = nil, nil
  for k, tr in ipairs(MOCK.tracks) do for _, it in ipairs(tr.items) do for _, n in ipairs(it.notes) do n[4] = false
    for _, w in ipairs(which) do if k == t and w[1] == n[1] and w[2] == n[3] then n[4] = true end end end end end
  MOCK.state_count = MOCK.state_count + 1
end
function BARS(s1, s2, b1, b2)
  local ED = require("score.editor")
  ED.bars({ op = "select", staff = s1, bar = b1 }); ED.bars({ op = "select", staff = s2, bar = b2, extend = true })
end
-- each note of a track from QN a on: its start, pitch, channel, whether it's selected
function NOTES(t, a)
  local o = {}
  for _, it in ipairs(MOCK.tracks[t].items) do for _, n in ipairs(it.notes) do
    local at = math.floor(it.pos * 960 * 2 + n[1] + 0.5)
    if at >= a * 960 then o[#o + 1] = { at, n[3], n[6] or 0, n[4] and true or false } end end end
  table.sort(o, function(x, y) if x[1] ~= y[1] then return x[1] < y[1] end return x[2] < y[2] end)
  return o
end
function REST(staff, tick)
  for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, { kinds = { rest = true } })) do if m.staff == staff and m.tick == tick then MOCK.ST.sel_mark = m end end
end
-- what a list of a track's has: by the track, then by its takes (their own places as the track's: one item)
function KEEPS(k)
  local o = { MOCK.tracks[1].ext["P_EXT:ScoreEditor." .. k] or "" }
  for _, it in ipairs(MOCK.tracks[1].items) do o[#o + 1] = it.take.ext["P_EXT:ScoreEditor." .. k] end
  return table.concat(o, "")
end
function SAID() local n = MOCK.ST.notice; MOCK.ST.notice = nil; return n and n.text or "" end""")
COPY, PASTE, CUT, AGAIN = 3, 22, 24, ord("r")
made = lambda n: [[u.replace("Score Editor: ", ""), k] for u, k in list(zip(to_py(s29.mock.undo) or [], to_py(s29.lua.eval("MOCK.undo_flags or {}")) or []))[n:]]
steps = lambda: len(to_py(s29.mock.undo) or [])
notes = lambda t, a=0: [tuple(x) for x in to_py(s29.lua.eval(f"NOTES({t}, {a})")) or []]
keeps = lambda k: s29.lua.eval(f'KEEPS("{k}")')
bars = lambda: to_py(s29.lua.eval('(function() local r = require("score.editor").bars({ op = "range" }).range; return r and { r.s1, r.s2, r.m1, r.m2 } or {} end)()')) or []


def key(k):
    """a key pressed: what was said, the undo steps it made"""
    n = steps(); s29.lua.execute("SAID()"); s29.keys(k); said = s29.lua.eval("SAID()"); s29.idle()
    return [said, made(n)]


s29.frame("PICK(1, {})"); s29.idle()
got = [key(COPY), key(CUT), key(PASTE), key(AGAIN)]
check("nothing selected, nothing copied: each says what to do",
      got == [["Copy: select bars (click a staff between notes) or notes first.", []]] * 2
      + [["Paste: copy something first (Ctrl+C).", []], ["R repeats the selection: select bars or notes first.", []]], got)
s29.frame("PICK(1, { { 0, 72 }, { 960, 74 } })"); s29.idle()
got = [key(COPY), notes(1)[:2]]
s29.frame("PICK(1, {})"); s29.idle()
got.append(key(PASTE))
check("notes copied: said how many, nothing changed; nowhere to paste them: said",
      got == [["Copied 2 notes. Ctrl+V pastes it over the selected bar, note or rest.", []], [(0, 72, 0, True), (960, 74, 0, True)],
              ["Paste: select the bar, note or rest to paste at.", []]], got)

s29.frame("PICK(1, {}); BARS(1, 1, 0, 0)"); s29.idle()
got = [key(COPY)]
s29.frame("BARS(1, 1, 2, 2)"); s29.idle()
got += [key(PASTE), notes(1, 8), bars()]
check("bar 1 pasted on bar 3: its notes there, the bar selected; one step, of the items, the track's and the project's data",
      got == [["Copied 1 bar. Ctrl+V pastes it over the selected bar, note or rest.", []], ["", [["paste", 13]]],
              [(7680, 72, 0, True), (8640, 74, 0, True), (9600, 76, 0, True), (10560, 77, 0, True)], [1, 1, 2, 2]], got)
got = [sorted(keeps("marks_dy").split(";")), keeps("lyrics").split("\n"), keeps("slurs_flip"), keeps("clefs"), keeps("ottava"),
       s29.lua.eval('MOCK.projext["ScoreEditor/breaks"]'), sorted(s29.lua.eval('MOCK.projext["ScoreEditor/hidden_marks"]').split("\n"))]
guid = s29.lua.eval("reaper.GetTrackGUID(MOCK.tracks[1])")
check("...with its markings moved and hidden by hand, lyrics, slurs' sides, clefs, 8va lines and breaks; keys not the editor's: not copied, kept",
      got == [["", "artic:8640:pizz.=-1", "artic:960:pizz.=-1", "dyn:0:mf=2", "dyn:7680:mf=2", "junk=1"], ["0\t-\tla", "0\t2\tmi", "1\t\tlo", "8\t-\tla", "8\t2\tmi", "9\t\tlo", ""], "1 9",
              "1920:alto;9600:alto;", "1920:2880:1;9600:10560:1;", "0:page 1:hold 2:page", [f"dyn|mf|0|{guid}:0", f"dyn|mf|7680|{guid}:0", "no bars here"]], got)
got = sorted((round(c[0]), c[1], c[2]) for c in to_py(s29.lua.eval("(function() local o = {} for _, it in ipairs(MOCK.tracks[1].items) do for _, c in ipairs(it.ccs) do o[#o + 1] = { it.pos * 1920 + c[1], c[2], c[3] } end end return o end)()")))
check("...and its lanes: the dynamic and arco from its start, pizz. from its second note", got == [(0, 11, 80), (959, 18, 12), (7679, 11, 80), (7679, 18, 0), (8639, 18, 12)], got)
got = [key(AGAIN), notes(1, 12), bars()]
check("R: the bar again in the next one, then the selection", got[0] == ["", [["paste", 13]]] and [n[:2] for n in got[1]] == [(11520, 72), (12480, 74), (13440, 76), (14400, 77)] and got[2] == [1, 1, 3, 3], got)


# (a part of a grand staff: its own pitches go, not the other's; what's pasted there above middle C is the upper staff's)
s29.frame("PICK(1, {})"); s29.idle(); s29.frame("BARS(1, 1, 1, 1)"); s29.idle(); key(COPY)
s29.frame("BARS(3, 3, 0, 0)"); s29.idle()
got = [key(PASTE)[1], notes(2), bars()]
check("a bar pasted on the lower staff: its notes there gone, the upper staff's not",
      got == [[["paste", 13]], [(0, 64, 1, False), (0, 72, 0, False), (0, 79, 0, False), (1920, 77, 0, False), (3840, 50, 0, False)], [3, 3, 0, 0]], got)
s29.frame("PICK(1, {})"); s29.idle(); s29.frame("BARS(2, 3, 0, 1)"); s29.idle()
got = [key(COPY)[0]]
s29.frame("BARS(2, 2, 2, 2)"); s29.idle()
got += [key(PASTE)[1], notes(2, 8), bars()]
check("two bars of the piano's two staves pasted from the upper one: on both, both bars selected",
      got == ["Copied 2 bars on 2 staves. Ctrl+V pastes it over the selected bar, note or rest.", [["paste", 13]],
              [(7680, 64, 1, True), (7680, 72, 0, True), (7680, 79, 0, True), (9600, 77, 0, True), (11520, 50, 0, True)], [2, 3, 2, 3]], got)

# (the notes of one voice, over that voice alone; on a rest; cut; in note input)
s29.frame("PICK(1, { { 3840, 64 } })"); s29.idle()
got = [key(COPY)[0]]
s29.frame("PICK(1, {})"); s29.idle(); s29.frame("BARS(1, 1, 2, 2)"); s29.idle()
got += [key(PASTE)[1], notes(1, 8)[:5], bars()]
check("a voice's note pasted on a bar: over that voice alone, selected in the bar's place",
      got == ["Copied 1 note. Ctrl+V pastes it over the selected bar, note or rest.", [["paste", 13]],
              [(7680, 64, 1, True), (7680, 72, 0, False), (8640, 74, 0, False), (9600, 76, 0, False), (10560, 77, 0, False)], []], got)
s29.frame("PICK(1, {})"); s29.idle(); s29.frame("REST(3, 5760)")
got = [s29.lua.eval("MOCK.ST.sel_mark.kind"), key(PASTE)[1], [x for x in notes(2) if x[3]], s29.lua.eval("MOCK.ST.sel_mark == nil")]
check("...on a rest: at its beat, the rest no longer selected", got == ["rest", [["paste", 12]], [(5760, 64, 1, True)], True], got)
s29.frame("PICK(1, { { 5760, 77 } })"); s29.idle()
got = [key(CUT), [x for x in notes(1) if x[0] == 5760]]
check("cut: copied, then deleted, one step", got == [["Copied 1 note. Ctrl+V pastes it over the selected bar, note or rest.", [["delete notes", 4]]], []], got)
s29.lua.execute("MOCK.ST.input, MOCK.ST.caret, MOCK.ST.caret_staff = true, 5760, 1")
s29.lua.execute('_, R = MOCK.PV.act("paste")'); s29.idle()
got = [[x for x in notes(1) if x[3]], s29.lua.eval("R.to"), s29.lua.eval("MOCK.ST.caret")]
check("in note input, nothing selected: pasted at the caret, its end kept in view", got == [[(5760, 77, 0, True)], 7680, 5760], got)
n = len(notes(1))
got = [key(AGAIN)[1], [x for x in notes(1) if x[3]], s29.lua.eval("MOCK.ST.caret"), key(PASTE)[1], [x for x in notes(1) if x[3]], len(notes(1)) - n]
check("...R: the note again after itself, the caret after that; Ctrl+V then: over the note selected",
      got == [[["paste", 12]], [(7680, 77, 0, True)], 9600, [["paste", 12]], [(7680, 77, 0, True)], -1], got)

# ---- what is done to whole takes and tracks (take_acts.rs): Push and Pull, a bar put in, a keyboard's
# track split, a MIDI profile changed, an earlier project's second voice
s30 = Session("""MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 8, ccs = { { 0, 11, 80, 0, 0 } }, notes = {
  { 0, 960, 72, false, 90, 0 }, { 960, 1920, 74, false, 90, 0 }, { 1920, 3840, 76, false, 90, 0 }, { 3840, 7680, 77, false, 90, 0 } } } } },
  { name = "Piano", items = { { pos = 0, len = 8, ccs = {}, notes = { { 0, 1920, 72, false, 90, 0 }, { 0, 1920, 48, false, 90, 0 }, { 3840, 5760, 50, false, 90, 0 } } } } } }, { 1, 2 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/notation_lanes"] = "1"; MOCK.ext["ScoreEditor/link"] = "off"; MOCK.projext["ScoreEditor/score_key"] = "0,0"
MOCK.tracks[1].ext["P_EXT:ScoreEditor.midi_profile"] = "Sample"; MOCK.tracks[2].items[1].take.ext = { ["P_EXT:ScoreEditor.voice"] = "3840:50" } """)
started(s30)
s30.lua.execute("""for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "PV" then MOCK.PV = v end end
function PICK(t, which)
  MOCK.ST.sel_bars, MOCK.ST.sel_mark = nil, nil
  for k, tr in ipairs(MOCK.tracks) do for _, it in ipairs(tr.items) do for i, n in ipairs(it.notes) do n[4] = false
    for _, w in ipairs(which) do if k == t and w == i then n[4] = true end end end end end
  MOCK.state_count = MOCK.state_count + 1
end
-- a track's notes as they play, its CCs of one controller
function PLAYS(t) local o = {}; for _, it in ipairs(MOCK.tracks[t].items) do for _, n in ipairs(it.notes) do o[#o + 1] = { n[1], n[2], n[3], n[5], n[7] and true or false, n[6] or 0 } end end return o end
function CC(t, cc) local o = {}; for _, it in ipairs(MOCK.tracks[t].items) do for _, c in ipairs(it.ccs) do if c[2] == cc then o[#o + 1] = { c[1], c[3] } end end end return o end
-- the MIDI changed by hand
function HAND(f) f(MOCK.tracks[1].items[1], MOCK.tracks[2].items[1]); MOCK.state_count = MOCK.state_count + 1 end
function SAID() local n = MOCK.ST.notice; MOCK.ST.notice = nil; return n and n.text or "" end
-- the menu of a staff's first note, or of a staff, the item picked by its labels
function NOTE(k, label) local h = require("score_query").notes(MOCK.ST.layout, { staff = k, tick = 0, ids = true })[1]
  MOCK.menu_choice = label; MOCK.PV.act("note_menu", { i = h.i }); MOCK.menu_choice = 0 end
function STAFF(k, label) MOCK.menu_choice = label; MOCK.PV.act("staff_menu", { staff = k }); MOCK.menu_choice = 0 end
function BARS(b1, b2) local ED = require("score.editor"); ED.bars({ op = "select", staff = 1, bar = b1 }); ED.bars({ op = "select", staff = 1, bar = b2, extend = true }) end""")
plays = lambda t: [tuple(n) for n in to_py(s30.lua.eval(f"PLAYS({t})")) or []]
cc = lambda t, n: [tuple(c) for c in to_py(s30.lua.eval(f"CC({t}, {n})")) or []]
chosen = lambda: to_py(s30.lua.eval('(function() local r = require("score.editor").bars({ op = "range" }).range; return r and { r.m1, r.m2 } or {} end)()')) or []


def done(code):
    """the code run: what was said, the undo steps it made (their names, what they keep)"""
    n = len(to_py(s30.mock.undo) or [])
    s30.lua.execute("SAID()"); s30.frame(code); said = s30.lua.eval("SAID()"); s30.idle(2)
    return [said, [[u.replace("Score Editor: ", ""), k] for u, k in list(zip(to_py(s30.mock.undo) or [], to_py(s30.lua.eval("MOCK.undo_flags or {}")) or []))[n:]]]


got = [to_py(s30.mock.undo), plays(2)[-1][5], s30.lua.eval('MOCK.tracks[2].items[1].take.ext["P_EXT:ScoreEditor.voice"]')]
check("an earlier project's second voice (a list its take keeps): on MIDI channel 2 once it's read, one step, the list gone",
      (got[0] or []).count("Score Editor: voice 2 on MIDI channel 2") == 1 and got[1:] == [1, ""], got)

s30.frame("PICK(1, {})"); s30.idle()
got = [done('MOCK.ribbon("push")'), done('MOCK.ribbon("pull")')]
check("Push and Pull with nothing selected: said, nothing done",
      got == [["Push to MIDI: select notes or bars first.", []], ["Pull from MIDI: select notes or bars first.", []]], got)

BY_HAND = "HAND(function(a) a.notes[1][2] = 700; a.notes[2][5] = 40; a.notes[3][7] = true; a.ccs[1][3] = 33 end)"
s30.frame("PICK(1, { 1, 2, 3 })"); s30.idle()
written, dynamics = plays(1), cc(1, 11)
s30.frame(BY_HAND); s30.idle(2)
got = [done('MOCK.ribbon("push")'), plays(1) == written, done('MOCK.ribbon("push")')]
check("Push: the selected notes as written again (length, velocity, unmuted), how many said, one step; again: they already are",
      got[0][0].startswith("Push to MIDI: 3 note(s)") and got[0][0].endswith(" played as written again.") and [u for u, _ in got[0][1]] == ["push to MIDI"]
      and got[1] and got[2][0] == "Push to MIDI: the selected notes already play as written.", (got, plays(1)))

s30.frame("PICK(1, { 2 })"); s30.idle(); s30.frame("HAND(function(a) a.notes[1][2] = 700; a.notes[2][5] = 40 end)"); s30.idle(2)
got = [done('MOCK.ribbon("pull")'), done("STAFF(1, 'Push to MIDI (this instrument, as written)')"), plays(1)[:2]]
check("Pull on one note, then Push from its staff's menu on all of them: the note pulled keeps the MIDI's, the other as written",
      got[0][0] == "Pull from MIDI: 1 selected note(s) have the MIDI's lengths, timing and velocities now." and [u for u, _ in got[0][1]] == ["pull from MIDI"]
      and [u for u, _ in got[1][1]] == ["push to MIDI"] and got[1][0] == "" and [(n[1], n[3]) for n in got[2]] == [(960, 90), (1920, 40)], got)

s30.frame("PICK(2, { 1 })"); s30.idle(); s30.frame("HAND(function(a, b) a.notes[1][5] = 11; b.notes[1][5] = 12 end)"); s30.idle(2)
got = [done("STAFF(1, 'Pull from MIDI (this instrument, as it plays)')"), done("NOTE(3, 'Playback>Push to MIDI (the selected notes as written)')"), plays(1)[0][3], plays(2)[0][3]]
check("...Pull from a staff's menu: that staff's, whatever is selected; Push from the note menu: the note's, nothing said",
      [[u for u, _ in g[1]] for g in got[:2]] == [["pull from MIDI"], ["push to MIDI"]] and [g[0] for g in got[:2]] == ["", ""] and got[2:] == [11, 90], got)

s30.frame("PICK(1, {})"); s30.idle(); s30.frame("BARS(0, 0)"); s30.idle(); s30.lua.execute("MOCK.commands = {}")
# (REAPER's own Insert empty space at the time selection moves the music: the fake one only notes it)
moved = lambda: [[c["cmd"], c["s"], c["e"]] for c in to_py(s30.lua.eval("MOCK.commands")) or []]
got = [chosen(), done('MOCK.PV.act("insert_bar")'), moved(), chosen()]
check("a bar put in after the bar selected: a bar's space where it ends (2 s, a bar long), the new bar the selection, one step",
      got[0] == [0, 0] and [u for u, _ in got[1][1]] == ["insert bar"] and [m[1:] for m in got[2]] == [[2, 4]] and got[3] == [1, 1], got)
s30.frame('require("score.editor").bars({ op = "clear" }); PICK(1, {}); reaper.SetEditCurPos(2.5, false, false); MOCK.commands = {}'); s30.idle()
got = [chosen(), done('MOCK.PV.act("insert_bar")'), moved(), chosen()]
check("...with none selected: after the edit cursor's bar", got[0] == [] and [u for u, _ in got[1][1]] == ["insert bar"] and [m[1:] for m in got[2]] == [[4, 6]] and got[3] == [], got)

s30.frame("PICK(1, { 2 })"); s30.idle()
s30.frame("""MOCK.ext["ScoreEditor/link"] = ""; MOCK.PV.act("artic", { name = "staccato", states = { { 15, 3 } } })"""); s30.idle(2)
s30.lua.execute("MOCK.PV.setup_open()"); s30.setup_cell(1, "midi")
got = [plays(1)[1][1], bool(cc(1, 15)), done('MOCK.PV.act("midi_profile", { picked = 1 })'), bool(cc(1, 15)),
       done('MOCK.PV.act("midi_profile", { picked = 2 })'), plays(1)[1][1], bool(cc(1, 15))]
s30.keys(27); s30.keys(27)
check("a MIDI profile picked: the staccato's CC gone from the MIDI on None, back on Sample, a step each",
      got[1] and not got[3] and got[6] and got[5] == got[0] == 1440 and all("MIDI profile" in [u for u, _ in g[1]] for g in (got[2], got[4])), got)

before = sorted(n[:4] for n in plays(2))
got = [done("STAFF(2, 'Split into R.H. and L.H. tracks (in a folder)')"), [t["name"] for t in to_py(s30.lua.eval("(function() local o = {}; for i, t in ipairs(MOCK.tracks) do o[i] = { name = t.name } end return o end)()"))]]
hands = [sorted(n[:4] for n in plays(k)) for k in (3, 4)] if len(got[1]) == 4 else []
check("a keyboard's track split from its staff's menu: a folder of two hands' tracks, each note in its own, one step that keeps the whole project",
      got[0][1] == [["split into R.H. and L.H.", -1]] and got[1] == ["Flute", "Piano", "R.H.", "L.H."] and sorted(hands[0] + hands[1]) == before
      and all(n[2] >= 60 for n in hands[0]) and all(n[2] < 60 for n in hands[1]), (got, hands, before))

# What the markings' menus, the dictionary and the settings' dialogs do: by the core (menu_acts.rs), the menu
# shown and the dialog asked by the script (MOCK.menu_choices: what's picked; MOCK.user_input: what's typed)
s31 = Session("""MOCK.setup({ { name = "Clarinet in Bb", items = { { pos = 0, len = 8, ccs = { { 0, 11, 80, 0, 0 } }, notes = {
    { 0, 960, 72, false, 80, 0 }, { 960, 1920, 74, false, 80, 0 }, { 1920, 2880, 76, false, 80, 0 }, { 2880, 3840, 77, false, 80, 0 },
    { 3840, 5760, 79, false, 80, 0 }, { 5760, 7680, 81, false, 80, 0 } } } } },
  { name = "Piano", items = { { pos = 0, len = 8, ccs = {}, notes = { { 0, 1920, 72, false, 80, 0 }, { 0, 1920, 40, false, 80, 0 } } } } } }, {}) """)
started(s31)
s31.lua.execute('''for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "PV" then MOCK.PV = v end end
  function NOTES(...)
    local w = { ... }
    for i, n in ipairs(MOCK.tracks[1].items[1].notes) do n[4] = false; for _, k in ipairs(w) do if k == i then n[4] = true end end end
    MOCK.state_count = (MOCK.state_count or 1) + 1
  end
  function OF(kind) for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {})) do if m.kind == kind then return m.i end end end
  function SAID() local d = MOCK.ST.dialog; local e = d and d.error or ""; if d then require("score.editor").dialog({ op = "close" }) end return e end''')


def did(code="", menus=(), typed=None, keys=()):
    """the code run (or the keys pressed) with these menus' items picked and this typed: the undo steps made, the menus shown, the dialog's problem"""
    n = len(to_py(s31.mock.undo) or [])
    s31.lua.execute("MOCK.menu_log, MOCK.menu_choices, MOCK.user_input = {}, { %s }, %s" % (", ".join(map(str, menus)), "nil" if typed is None else '"%s"' % typed))
    s31.frame(code or None)
    if keys:
        s31.keys(*keys)
    s31.idle()
    shown = [m["text"] for m in to_py(s31.lua.eval("MOCK.menu_log")) or []]
    return [[u.replace("Score Editor: ", "") for u in (to_py(s31.mock.undo) or [])[n:]], shown, s31.lua.eval("SAID()")]


pr = lambda k: s31.lua.eval(f'MOCK.projext["ScoreEditor/{k}"]') or ""
tx = lambda t, k: s31.lua.eval(f'(MOCK.tracks[{t}].ext or {{}})["P_EXT:ScoreEditor.{k}"]') or ""
us = lambda k: s31.lua.eval(f'MOCK.ext["ScoreEditor/{k}"]') or ""

s31.frame("NOTES(1, 2, 3)"); s31.idle()
did('MOCK.PV.act("slur")')
did('MOCK.PV.act("hairpin", { dir = 1 })')
s31.frame("NOTES()"); s31.idle()
got = [did('MOCK.PV.act("mark_menu", { i = OF("pin") })', [0]), s31.lua.eval("MOCK.ST.sel_mark and MOCK.ST.sel_mark.kind"),
       did('MOCK.PV.act("mark_menu", { i = OF("pin") })', [3]), tx(1, "pins_text"), did('MOCK.PV.act("mark_menu", { i = OF("pin") })', [3]), tx(1, "pins_text"),
       did('MOCK.PV.act("mark_menu", { i = OF("pin") })', [1]), did('MOCK.PV.act("mark_menu", { i = OF("pin") })', [1])]
check("a hairpin's menu: it's selected; written as text, then as a wedge; hidden, then shown",
      got[0] == [[], ["Hide\tCtrl+Shift+H|Delete\tDelete|Write as text (cresc.)"], ""] and got[1] == "pin" and got[2][0] == ["hairpin as text"] and got[3] == "0"
      and got[4][:2] == [["hairpin as a wedge"], ["Hide\tCtrl+Shift+H|Delete\tDelete|Write as a hairpin"]] and got[5] == ""
      and [g[0] for g in got[6:]] == [["hide crescendo"], ["show crescendo"]] and got[7][1][0].startswith("Show|"), got)
got = [did('MOCK.PV.act("mark_menu", { i = OF("dyn") })', [2]), s31.lua.eval('OF("dyn")'), did('MOCK.PV.act("mark_menu", { i = 9999 })', [1])]
check("...a dynamic's: deleted from it; a marking that isn't there: no menu",
      got[0][0] and got[0][1] == ["Hide\tCtrl+Shift+H|Delete\tDelete"] and got[1:] == [None, [[], [], ""]], got)

SLUR = """for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {})) do if m.curve then MOCK.ST.sel_mark = m end end; """
got = [did(SLUR + 'MOCK.PV.act("slur_menu")', [0]), did(SLUR, keys=[ord("x")]), tx(1, "slurs_flip") != ""]
s31.lua.execute('require("score_reads").set_slur_shape(MOCK.tracks[1], "slurs", 0, { 0, 1, 0, 2, 0, 3, 0, 4 })'); s31.idle()
got += [did(SLUR + 'MOCK.PV.act("slur_menu")', [1]), did(SLUR + 'MOCK.PV.act("slur_menu")', [3]), did(SLUR + 'MOCK.PV.act("slur_menu")', [2]),
        did('MOCK.PV.act("slur_menu")', [1])]
check("a slur's menu and X: turned over; its shape by hand put back; hidden; deleted; with no slur selected, no menu",
      got[0] == [[], ["#Reset shape|Delete slur||Hide\tCtrl+Shift+H"], ""] and got[1][0] == ["flip slur"] and got[2]
      and got[3][:2] == [["reset slur shape"], ["Reset shape|Delete slur||Hide\tCtrl+Shift+H"]] and got[4][0] == ["hide slur"]
      and got[5][1] == ["Reset shape|Delete slur||Show".replace("Reset", "#Reset", 1)] and len(got[5][0]) == 1 and got[6] == [[], [], ""], got)

got = [did('MOCK.PV.act("dynamics_menu")', [3])]
s31.frame("NOTES(4)"); s31.idle()
got += [did('MOCK.PV.act("dynamics_menu")', [6]), did('MOCK.PV.act("dynamics_menu")', [0])]
check("Ctrl+E's dynamics: no menu with nothing selected; one picked for the note selected",
      got == [[[], [], ""], [["dynamic mf"], ["#Dynamics and accent|ppp|pp|p|mp|mf|f|ff|fff|fp|sfz"], ""], [[], ["#Dynamics and accent|ppp|pp|p|mp|mf|f|ff|fff|fp|sfz"], ""]], got)

FINGER = 'MOCK.PV.act("typed_text", { class = "fingering", title = "Fingering", prompt = "Fingering", default = "" })'
got = [did(FINGER), did(FINGER, typed="  "), did(FINGER, typed="1" * 81), did(FINGER, typed=" 3 ")]
check("a text typed for a note: none on Cancel or with nothing typed, said when too long, else put on it",
      got == [[[], [], ""], [[], [], ""], [[], [], "Marking text must be 80 characters or fewer."], [["fingering marking 3"], [], ""]], got)

s31.lua.execute("MOCK.dirty = 0")
got = [did('MOCK.PV.act("dictionary")', [1, 1], "sempre | p"), pr("custom_markings"), s31.lua.eval("MOCK.dirty"), did('MOCK.PV.act("dictionary")', [1, 0], "dolce")[0], pr("custom_markings"),
       did('MOCK.PV.act("add_marking", { apply = true })', [1], "dolce")[0], pr("custom_markings"), did('MOCK.PV.act("dictionary")', [1, 1], "dolce")[2],
       did('MOCK.PV.act("dictionary")', [1], "x" * 121)[2], did('MOCK.PV.act("dictionary")', [2])[1], pr("custom_markings")]
check("the dictionary: a marking added with its effect, and put on the note; twice or too long: said; one taken out; the project marked as changed",
      got[0][0] == [] and got[0][1][0] == "Add marking..." and got[0][1][1].startswith("No playback effect|") and got[1] == "sempre %7C p|none" and got[2] >= 1 and got[3] == [] and got[4] == got[1]
      and got[5] == ["custom marking dolce"] and got[6] == "sempre %7C p|none\ndolce|none" and got[7] == "That marking is already in the dictionary."
      and got[8] == "Marking text must be 120 characters or fewer." and got[9] == ["Add marking...|Remove: Custom: sempre / p|Remove: Custom: dolce"] and got[10] == "dolce|none", got)

got = [did('MOCK.PV.act("credits")', typed=" Tinnitus | Prelude||"), [pr("credit_" + k) for k in ("title", "subtitle", "composer", "lyricist")],
       did('MOCK.PV.act("credits")')[0], s31.lua.eval("MOCK.last_input.defaults")]
check("the title and credits typed: kept with the project; offered again", got[0][2] == "" and got[1:] == [["Tinnitus", "Prelude", "", ""], [], "Tinnitus|Prelude||"], got)

PAGE = "string.format('%g %g %g', MOCK.ST.staff_mm, MOCK.ST.default_staff_gap, MOCK.ST.default_group_gap)"
got = [did('MOCK.PV.act("page_setup")', typed="6.5|1.25|4")[2], s31.lua.eval(PAGE), [pr(k) for k in ("staff_mm", "default_staff_gap", "default_group_gap")],
       [us(k) for k in ("staff_mm", "default_staff_gap", "default_group_gap")], did('MOCK.PV.act("page_setup")', typed="2|0|3")[2].startswith("Enter staff size"),
       did('MOCK.PV.act("page_setup")', typed="7|x|3")[2].startswith("Enter staff size"), s31.lua.eval(PAGE)]
s31.lua.execute('MOCK.projext["ScoreEditor/staff_mm"], MOCK.projext["ScoreEditor/default_staff_gap"], MOCK.ext["ScoreEditor/default_staff_gap"] = "5", "", "2"')
s31.lua.execute('MOCK.PV.act("page_settings")')
got += [s31.lua.eval(PAGE), pr("default_staff_gap")]
s31.lua.execute('MOCK.PV.act("page_settings", { seed = true })')
got += [s31.lua.eval(PAGE), pr("default_staff_gap")]
check("the page's settings: the project's and the user's; out of bounds or no number: said, nothing changed; read again: the project's, else the user's; when it opens the project given what it lacks",
      got[:7] == ["", "6.5 1.25 4", ["6.5", "1.25", "4"], ["6.5", "1.25", "4"], True, True, "6.5 1.25 4"] and got[7:9] == ["5 2 4", ""] and got[9:] == ["5 2 4", "2.0"], got)

TRANS = 'MOCK.PV.act("transposition", { name = "Clarinet in Bb", tracks = { 0 } })'
got = []
for v in ("3", "2", "-14", "", "2.5", "1e400", None):
    d = did(TRANS, typed=v)
    got.append([tx(1, "transposition"), d[2], s31.lua.eval("MOCK.last_input.defaults")])
bad = got[4][1]
check("a transposition typed: kept with its spelling; its name's, or nothing: automatic; not a whole number of semitones: said",
      [g[0] for g in got] == ["3:2", "", "-14:-8", "", "", "", ""] and "whole number of semitones" in bad and got[5][1] == bad and [g[2] for g in got[:4]] == ["+2", "+3", "+2", "-14"], got)

got = [did('MOCK.PV.act("staff_data", { writes = { { 0, "clef", "alto" }, { 1, "hidden", "1" } } })')[2], tx(1, "clef"), s31.lua.eval("#MOCK.shown()"),
       did('MOCK.PV.act("staff_data", { writes = { { 0, "hidden", "1" } } })')[2], s31.lua.eval("#MOCK.shown()"),
       did('MOCK.PV.act("setup_cell", { row = 1, col = "shown" }); MOCK.PV.act("setup_cell", { row = 2, col = "shown" })')[2],
       tx(1, "hidden"), tx(2, "hidden"), s31.lua.eval("#MOCK.shown()")]
check("a staff's menu's settings kept with its tracks; every instrument hidden: each back from Instrument Setup",
      got == ["", "alto", 1, "", 0, "", "", "", 2], got)

LANE = 'MOCK.PV.act("midi_lane", { staff = %d })'
got = [did(LANE % 1)[2], tx(1, "lane"), did(LANE % 1)[2], tx(1, "lane"), did(LANE % 1)[2], did(LANE % 2)[2], [tx(1, "lane"), tx(2, "lane")],
       did('MOCK.PV.act("close_lanes")')[2], [tx(1, "lane"), tx(2, "lane")]]
check("an Edit MIDI button: its staff's lane kept with its track, shown then hidden; Close all: every lane closed",
      got == ["", "velocity", "", "", "", "", ["velocity", "velocity"], "", ["", ""]], got)

s31.lua.execute('MOCK.ext["ScoreEditor/link"] = "push"')
got = [did('MOCK.PV.act("link_menu")', [0]), us("link"), did('MOCK.PV.act("link_menu")', [3])[1], us("link"), did('MOCK.PV.act("link_menu")', [4])[1], us("link")]
check("the Link mode picked from its menu, the one set checked; Bidirectional: none kept",
      got == [[[], ["Off|!Push (score to MIDI)|Pull (MIDI to score)|Bidirectional"], ""], "push", ["Off|!Push (score to MIDI)|Pull (MIDI to score)|Bidirectional"], "pull",
              ["Off|Push (score to MIDI)|!Pull (MIDI to score)|Bidirectional"], ""], got)

print("FAILS:", fails)
sys.exit(1 if fails else 0)
