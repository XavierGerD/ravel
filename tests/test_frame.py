"""The editor's frame loop (core/score_core/src/frame.rs, ScoreCore_EditorFrame: docs/HOSTS.md phase 7
step 3, the twenty-fourth group) in the real script: when the score is read again, laid out as it's
dragged and drawn; what a frame does while playing; what's left as it was when the editor closes.

usage: python tests/test_frame.py"""
import sys
from test_editing import Session, SETUP
from luaenv import to_py

fails = 0


def check(name, ok, detail=""):
    global fails
    print(("PASS " if ok else "FAIL ") + name + ("" if ok else f"  ({detail})"))
    if not ok:
        fails += 1


CAPTURE = '''for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end
 if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end'''


def started(setup=SETUP, page=True):
    s = Session(setup + ('MOCK.ext["ScoreEditor/page"] = "1"\n' if page else ""))
    s.idle(4)
    s.lua.execute(CAPTURE)
    s.lua.execute("MOCK.count_reads()")
    s.idle(2)
    return s


def drawn(s, frames, code=None):
    """how many of these frames were drawn (code: what happens before the first)"""
    count = "(function() local n = 0 for _ in pairs(MOCK.drawn) do n = n + 1 end return n end)()"
    n = s.lua.eval(count)
    if code:
        s.lua.execute(code)
    s.idle(frames)
    return s.lua.eval(count) - n


def reads(s):
    got = to_py(s.lua.eval("MOCK.reads")) or []
    s.lua.execute("MOCK.count_reads()")
    return got


# ---- when it's drawn: once for what changed, then not ----
VIEW_DIALOGS = 'MOCK.ext["ScoreEditor/port_view_dialogs"] = "1"\n'    # (the dialog left open: not answered by the fake REAPER)
s = started(SETUP + VIEW_DIALOGS)
s.lua.execute("gfx.mouse_x, gfx.mouse_y = 600, 400")
s.idle(2)
got = [drawn(s, 30), drawn(s, 5, "gfx.mouse_x, gfx.mouse_y = 700, 500"), drawn(s, 5, "MOCK.cursor = 3"), drawn(s, 5, "gfx.w = gfx.w + 40"),
       drawn(s, 5, "MOCK.ST.show_diff = not MOCK.ST.show_diff"), drawn(s, 5, "MOCK.state_count = MOCK.state_count + 1")]
check("nothing changed, the mouse over the score, REAPER's count alone: not drawn; the cursor, the window, a setting: once", got == [0, 0, 1, 1, 1, 0], got)
open_ = {"a dialog": 'MOCK.PV.act("page_setup")', "Instrument Setup": 'require("score.editor").setup({ op = "open", shown = true })',
         "a message": 'MOCK.PV.say("Hello", "Title")', "a notice": 'require("score.editor").say({ op = "notice", text = "x", secs = 100 })'}
for name, code in open_.items():
    n = drawn(s, 30, code)
    is_open = s.lua.eval("(MOCK.ST.dialog or MOCK.ST.setup or MOCK.ST.said or MOCK.ST.notice) ~= nil")
    check(f"{name} open: drawn as it opens, then not", 1 <= n <= 3 and is_open, (n, is_open))
    s.keys(27)
s.lua.execute("MOCK.ST.radial_menu = true")
x, y = s.heads()[1]
s.frame(f"gfx.mouse_x, gfx.mouse_y, gfx.mouse_cap = {x}, {y}, 2")       # (open while the button is held)
n = drawn(s, 30), s.lua.eval("MOCK.ST.radial ~= nil")
check("the radial menu open: not drawn again and again", n[0] <= 2 and n[1], n)
s.frame("gfx.mouse_cap = 0")
s.idle(2)
n = drawn(s, 20, "MOCK.playing, MOCK.play_pos = true, 1"), drawn(s, 5, "MOCK.playing = false")
check("playing, the play position not moving: once; stopped: once", n == (1, 1), n)

# ---- when it's read: what the project says, and no more ----
s = started()
reads(s)
s.idle(20)
got = [reads(s)]
for code in ("MOCK.state_count = MOCK.state_count + 5",                                       # (a fader, a selection...)
             "MOCK.tracks[1].name = 'Oboe'; MOCK.state_count = MOCK.state_count + 1",
             "MOCK.tracks[1].items[1].notes[1][3] = 70",                                      # (behind REAPER's count)
             "MOCK.state_count = MOCK.state_count + 1"):
    s.lua.execute(code)
    s.idle(3)
    got.append(reads(s))
name = s.lua.eval("MOCK.tracks[1].name")
check("the project's count alone: nothing read; a track's name, a note changed: that track; a change the count doesn't tell: once it moves",
      got == [[], [], ["(score)", name], [], ["(score)", name]], got)
s.lua.execute("MOCK.editor_take = MOCK.tracks[1].items[1].take")
s.idle(3)
reads(s)
s.lua.execute("MOCK.tracks[1].items[1].notes[1][3] = 71")
s.idle(20)
got = reads(s)
s.idle(60)
check("the MIDI editor open: its notes looked at twice a second, read when they changed (the count not moved)", got == ["(score)", name] and reads(s) == [], got)
s.lua.execute("MOCK.editor_take = nil")
s.idle(3)
reads(s)

# ---- a note dragged: laid out where it goes, nothing read; let go: read ----
s = started()
x, y = s.heads()[1]
reads(s)
laid = "(function() local r = {}; for _, h in ipairs(require('score_query').notes(MOCK.ST.layout, { ids = true })) do r[#r + 1] = h.note.pitch end return table.concat(r, ' ') end)()"
before = s.lua.eval(laid)
s.frame(f"gfx.mouse_x, gfx.mouse_y, gfx.mouse_cap = {x}, {y}, 1")
for k in range(1, 5):
    s.frame(f"gfx.mouse_y = {y - 3 * k}")
held, during = s.lua.eval(laid), reads(s)
s.frame("gfx.mouse_cap = 0")
s.idle(3)
check("a note dragged up: shown there at once, nothing read; let go: read once, there", before != held == s.lua.eval(laid) and during == [] and reads(s)[:1] == ["(score)"],
      (before, held, s.lua.eval(laid), during))

# ---- nothing to show, and back ----
hide = "for _, t in ipairs(MOCK.tracks) do t.ext['P_EXT:ScoreEditor.hidden'] = '%s' end; MOCK.state_count = MOCK.state_count + 1"
s.lua.execute(hide % "1")
s.idle(3)
got = [s.lua.eval("MOCK.ST.layout == nil and MOCK.ST.pages == nil"), "hidden" in (s.lua.eval("MOCK.ST.message") or "")]
s.lua.execute(hide % "")
s.idle(3)
got += [s.lua.eval("MOCK.ST.layout ~= nil and MOCK.ST.pages ~= nil"), s.lua.eval("MOCK.ST.message")]
check("every instrument hidden: no score, said why; shown again: the score, nothing said", got == [True, True, True, None], got)

# ---- the score failing to be read: said in its place, and not for ever ----
s = started()
data = """local it = MOCK.tracks[1].items[1]; it.take.ext = it.take.ext or {}; it.take.ext["P_EXT:ScoreEditor.mark_repeats"] = %s
  it.ccs = { { 0, 15, 3, 0 } }; MOCK.state_count = MOCK.state_count + 1"""
s.lua.execute(data % '"15:."')                            # (a marking repeated at no place: the core's own error)
s.idle(3)
got = [s.lua.eval("MOCK.ST.layout == nil"), s.lua.eval("MOCK.ST.message"), drawn(s, 20)]
s.lua.execute(data % "nil")
s.idle(3)
got += [s.lua.eval("MOCK.ST.layout ~= nil"), s.lua.eval("MOCK.ST.message")]
check("a score that can't be read: said why in its place, the editor going on; readable again: there, nothing said",
      got[0] and (got[1] or "").startswith("Error: ") and got[2:] == [0, True, None], got)

# ---- the trackpad's pinch: about the mouse; not with something open over the score ----
s = started('function reaper.ScoreEditor_Pinch() local z = MOCK.pinch; MOCK.pinch = nil; return z or 1 end\n' + SETUP + VIEW_DIALOGS)
sp = s.lua.eval("MOCK.ST.sp")
s.frame("gfx.mouse_x, gfx.mouse_y, MOCK.pinch = 600, 400, 1.25")
s.idle(2)
wide = s.lua.eval("MOCK.ST.sp")
s.lua.execute('MOCK.PV.act("page_setup")')
s.idle(2)
s.frame("MOCK.pinch = 1.25")
s.idle(2)
check("a pinch: zoomed by it; a dialog open: not", abs(wide / sp - 1.25) < 1e-6 and s.lua.eval("MOCK.ST.dialog ~= nil") and s.lua.eval("MOCK.ST.sp") == wide, (sp, wide, s.lua.eval("MOCK.ST.sp")))
s.keys(27)

# ---- playing with bars selected: their instruments soloed; paused: as they were ----
s = started()
two = s.lua.eval("#MOCK.tracks")
s.lua.execute("MOCK.tracks[1].I_SOLO = 1; require('score.editor').bars({ op = 'select', staff = 1, bar = 0, extend = false })")
solo = "table.concat({ " + ", ".join(f"MOCK.tracks[{i + 1}].I_SOLO or 0" for i in range(two)) + " }, ' ')"
was = s.lua.eval(solo)
s.lua.execute("MOCK.playing = true")
s.idle(3)
playing = s.lua.eval(solo)
s.lua.execute("function reaper.GetPlayState() return 2 end")
s.idle(2)
nums = lambda t: [float(x) for x in t.split()]
check("playing with a bar selected: its instrument soloed, no other; paused: each as it was", nums(playing) == [2.0] + [0.0] * (two - 1) and nums(s.lua.eval(solo)) == nums(was),
      (was, playing, s.lua.eval(solo)))

# ---- the window's place: saved when it moved, once; the editor closed ----
s = started()
s.lua.execute("SAVES = 0; local f = reaper.SetExtState; reaper.SetExtState = function(sec, key, ...) if key == 'window' then SAVES = SAVES + 1 end return f(sec, key, ...) end")
first = s.lua.eval('MOCK.ext["ScoreEditor/window"]')
s.idle(10)
a = s.lua.eval("SAVES")
s.lua.execute("gfx.w, gfx.h = 1234, 567; MOCK.own.fw, MOCK.own.fh = 1234, 567")
s.idle(10)
got = [first is not None, a, s.lua.eval("SAVES"), s.lua.eval('MOCK.ext["ScoreEditor/window"]')]
s.lua.execute("MOCK.own_close(); MOCK.atexit()")
got.append(s.lua.eval('MOCK.ext["ScoreEditor/window"]'))
check("the window's place saved when it moved, once; closed (it reports nothing then): the last one kept", got == [True, 0, 1, "1 120 120 1234 567", "1 120 120 1234 567"], got)

# ---- an undo in REAPER of the layout's own step: the settings taken up, the score laid out with them ----
s = started()
s.lua.execute('MOCK.PV.act("page_setup")')
s.idle(2)
s.keys(27)
size = s.lua.eval("MOCK.ST.staff_mm")
s.lua.execute('MOCK.said_input = MOCK.user_input')
s.lua.execute('require("score.editor").act({ act = "page_setup", shown = true, typed = { "4", "0", "0" } })')
s.idle(3)
small = s.lua.eval("MOCK.ST.staff_mm")
s.lua.execute("reaper.Main_OnCommand(40029, 0)")                 # (REAPER's own Edit > Undo, not the editor's key)
s.idle(3)
check("the staff size typed, then undone in REAPER: as it was", small == 4 and s.lua.eval("MOCK.ST.staff_mm") == size, (size, small, s.lua.eval("MOCK.ST.staff_mm")))

print("FAILS:", fails)
sys.exit(1 if fails else 0)
