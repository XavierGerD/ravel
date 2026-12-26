"""Dialogs in the view (score/port.lua's step "view_dialogs"): what reaper.GetUserInputs asked, drawn
under the toolbar by Score Editor.lua's PV.input, its fields typed into through the core (field.rs,
ScoreCore_Field), the Lua drawing them: the same in any host and on any platform. While one is open
it takes the keys and the mouse. OK (Enter) gives the values to the dialog's own code, which closes it
or answers a problem, shown in the dialog kept open; Cancel (Esc) closes it. (REAPER's own dialog
as its fallback gone, docs/HOSTS.md phase 6 step 15: the other tests' dialogs answered at once by
the fake REAPER, from MOCK.user_input, unless port_view_dialogs is "1" as here.) The dialogs moved so far: the time signature's Other...; the tempo's (two fields)
and Page setup (five): Tab and Shift+Tab move between the fields, a click focuses one. Ctrl+C, X
and V (Ctrl+Insert, Shift+Delete, Shift+Insert) copy, cut and paste: the system's clipboard through
the score view's extension, else SWS's, else the editor's own. Chunk 4: a custom marking for the
dictionary, a written marking (Fingering...), a rit.'s tempo, the title and credits, Go to bar.
Chunk 5: Instrument Setup's (the name, the abbreviation, the transposition; MIDI Setup's new,
duplicate and rename, a rule's MIDI), over the setup; a press closing a dialog held: nothing under
it gets it. Needs the
core (SCORE_CORE=1)."""
import json
import os
import sys

from test_editing import SETUP, Session, toolbar_pick
from luaenv import to_py

fails = 0
CORE = os.environ.get("SCORE_CORE") != "0"


def check(label, ok, detail=""):
    global fails
    fails += not ok
    print(("PASS " if ok else "FAIL ") + label + (f"  ({detail})" if detail else ""))


CAPTURE = """for i = 1, 255 do
 local n, v = debug.getupvalue(MOCK.deferred, i)
 if not n then break end
 if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end
end"""
TIME_SIG = "Write the time signature as two numbers, e.g. 7/8 (the lower one 1, 2, 4, 8, 16 or 32)."
TITLE = "Time signature at bar 1"
ON = 'MOCK.ext["ScoreEditor/port_view_dialogs"] = "1"\n'
KEY_DELETE, KEY_LEFT, KEY_HOME = 6579564, 1818584692, 1752132965


def session(extra=ON):
    s = Session(SETUP.replace("notes = notes", "notes = { notes[1], notes[5] }") + extra)
    s.idle(3)
    s.lua.execute(CAPTURE)
    return s


def frame_ops(s):
    s.idle()
    s.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
    return to_py(s.mock.ops) or []


def texts(s):
    return [o["s"] for o in frame_ops(s) if o["op"] == "text"]


def said(s):
    return s.lua.eval("(MOCK.ST.said and MOCK.ST.said.text)")


def dialog(s):
    """the dialog open: { title, error, focus, fields = { text, caret, anchor } }, or None"""
    d = s.lua.eval("""(function() local d = MOCK.ST.dialog
        if not d then return nil end
        local fs = {}
        for k, f in ipairs(d.fields) do fs[k] = { text = f.text, caret = f.caret, anchor = f.anchor, label = f.label } end
        return { title = d.title, error = d.error, focus = d.focus, fields = fs } end)()""")
    return to_py(d)


def field(s):
    d = dialog(s)
    return d and (d["fields"][0]["text"], d["fields"][0]["caret"], d["fields"][0]["anchor"])


def other(s):
    """the bar menu (a right-click on bar 1's staff, past its note): Time signature > Other..."""
    hs = s.heads()
    at = (hs[0][0] + (hs[1][0] - hs[0][0]) * 0.55, hs[0][1])
    s.lua.execute("MOCK.menu_choice = 'Time signature at bar 1>Other...'; MOCK.user_input = nil; MOCK.last_input = nil")
    s.click(at, cap=2)
    s.idle()
    s.lua.execute("MOCK.menu_choice = 0")


def typed(s, text, cap=0):
    s.keys(*[ord(ch) if ord(ch) < 256 else 0x75000000 + ord(ch) for ch in text], cap=cap)


def hit(s, id, k=None):
    frame_ops(s)
    for h in to_py(s.lua.eval("MOCK.ST.dialog and MOCK.ST.dialog.hits")) or []:
        if h["id"] == id and (k is None or h.get("k") == k):
            return h
    return None


def press(s, h, dx=None, cap=1):
    x = h["x"] + (h["w"] / 2 if dx is None else dx)
    s.click((x, h["y"] + h["h"] / 2), cap=cap)


def markers(s):
    return [(m.get("num"), m.get("den")) for m in (to_py(s.mock.markers) or []) if m.get("num")]


def overlay_texts(s):
    """the strings in what the native view draws over the lines (T lines: their text in hex, last)"""
    out = []
    for line in str(s.lua.eval("MOCK.nv and MOCK.nv.overlay") or "").splitlines():
        if line.startswith("T "):
            try:
                out.append(bytes.fromhex(line.split()[-1]).decode("utf-8"))
            except ValueError:
                pass
    return out


if CORE:
    # 1. Other...: the dialog in the view, not REAPER's; its value selected; drawn under the toolbar
    s = session()
    other(s)
    d = dialog(s)
    drawn = texts(s)
    check("Other...: a dialog in the view, not REAPER's", d and d["title"] == TITLE and not s.lua.eval("MOCK.last_input"),
          (d, to_py(s.lua.eval("MOCK.last_input"))))
    check("its value, selected", field(s) == ("4/4", 3, 0), field(s))
    check("drawn: its title, label, value and buttons",
          all(t in drawn for t in (TITLE, "Time signature (e.g. 7/8)", "4/4", "OK (Enter)", "Cancel (Esc)")), drawn[-8:])

    # 2. typed over the selection, Enter: set, closed
    typed(s, "7/8")
    check("typing replaces the selection", field(s) == ("7/8", 3, 3), field(s))
    s.keys(13)
    check("Enter: the time signature set, the dialog closed", markers(s) == [(7, 8)] and dialog(s) is None
          and "OK (Enter)" not in texts(s), (markers(s), dialog(s)))

    # 3. a time signature that can't be read: the problem in the dialog, kept open to fix; fixed, set
    s = session()
    other(s)
    typed(s, "7/5")
    s.keys(13)
    d = dialog(s)
    drawn = texts(s)
    check("a bad one: said in the dialog, kept open, nothing changed",
          d and d["error"] == TIME_SIG and said(s) is None and not markers(s) and field(s) == ("7/5", 3, 3), (d, said(s), markers(s)))
    check("the problem drawn in it", " ".join(t for t in drawn if t and len(t) > 4 and t in TIME_SIG) == TIME_SIG, drawn[-8:])
    s.keys(8)
    typed(s, "4")
    check("Backspace, then typed", field(s) == ("7/4", 3, 3), field(s))
    s.keys(13)
    check("fixed: set, closed", markers(s) == [(7, 4)] and dialog(s) is None, (markers(s), dialog(s)))

    # 4. Esc: closed, nothing changed
    s = session()
    other(s)
    typed(s, "5/4")
    s.keys(27)
    check("Esc: closed, nothing changed", dialog(s) is None and not markers(s), (dialog(s), markers(s)))

    # 5. the keys go to the dialog, not the score: Delete edits the field, the selected note kept
    s = session()
    s.click(s.heads()[0])
    n = len(s.notes())
    s.lua.execute('MOCK.PV.input("A dialog", { { "Name", "abc" } }, function(v) MOCK.got = v[1] end)')
    s.keys(KEY_HOME, KEY_DELETE)
    check("Delete in the dialog: its text, not the selected note", field(s) == ("bc", 0, 0) and len(s.notes()) == n,
          (field(s), len(s.notes()), n))
    s.keys(KEY_LEFT, cap=0)
    s.keys(1, cap=4)
    check("Ctrl+A: all of it selected", field(s) == ("bc", 2, 0), field(s))
    typed(s, "é€")
    check("characters past ASCII typed", field(s) == ("é€", 2, 2), field(s))
    s.keys(9)
    check("Tab with one field: still that one", dialog(s) and dialog(s)["focus"] == 1, dialog(s))
    s.keys(13)
    check("OK: the values given", s.lua.eval("MOCK.got") == "é€" and dialog(s) is None, s.lua.eval("MOCK.got"))

    # 6. the mouse: a press in the field puts the caret there, a drag selects, Shift extends; the
    # score under the dialog doesn't see it; Cancel and OK clicked
    s = session()
    s.lua.execute('MOCK.PV.input("A dialog", { { "Name", "abcdef" } }, function(v) MOCK.got = v[1] end)')
    f = hit(s, "field", 1)
    check("the field's box", f is not None and f["w"] > 100, f)
    if f:
        press(s, f, dx=2)
        check("a press at its left: the caret at the start", field(s) == ("abcdef", 0, 0), field(s))
        press(s, f, dx=f["w"] - 4)
        check("at its right: at the end", field(s) == ("abcdef", 6, 6), field(s))
        press(s, f, dx=2, cap=9)
        check("Shift+press: the selection to there", field(s) == ("abcdef", 0, 6), field(s))
        x0, y = f["x"] + 2, f["y"] + f["h"] / 2
        s.drag((x0, y), (f["x"] + f["w"] - 4, y))
        check("a drag: the text it crossed selected", field(s) == ("abcdef", 6, 0), field(s))
    heads = s.heads()
    s.click(heads[0])
    check("a click on the score under it: nothing selected, the dialog kept",
          not s.lua.eval("#require(\"score_sel\").selected(MOCK.tracks) > 0") and dialog(s) is not None)
    c = hit(s, "cancel")
    if c:
        press(s, c)
    check("Cancel clicked: closed, nothing given", dialog(s) is None and s.lua.eval("MOCK.got") is None, c)
    s = session()
    other(s)
    typed(s, "3/4")
    o = hit(s, "ok")
    if o:
        press(s, o)
    check("OK clicked: set, closed", markers(s) == [(3, 4)] and dialog(s) is None, (o, markers(s)))

    # 7. a dialog opened over a message: the message gone
    s = session()
    s.lua.execute('MOCK.PV.say("Something.")')
    other(s)
    check("opened over a message: the message gone", said(s) is None and dialog(s) is not None, said(s))

    # 8. the native view (page mode): the dialog in the overlay it draws
    s = session(ON + 'MOCK.ext["ScoreEditor/page"] = "1"\nMOCK.native_view()\n')
    s.lua.execute('MOCK.PV.input("A dialog", { { "Name", "abc" } }, function(v) end)')
    s.idle(2)
    over = overlay_texts(s)
    check("native view: the dialog in the overlay", s.lua.eval("MOCK.nv.attached") and all(t in over for t in ("A dialog", "Name", "abc", "OK (Enter)")),
          over)
    typed(s, "x")
    s.idle(2)
    over = overlay_texts(s)
    check("native view: typed, drawn", "x" in over and "abc" not in over, over)
    s.keys(27)
    s.idle(2)
    check("native view: closed, gone from the overlay", "A dialog" not in overlay_texts(s), overlay_texts(s))

else:
    print("SKIP chunk 1: the dialogs in the view need the core (SCORE_CORE=1)")


# Chunk 2: several fields (the tempo's two, Page setup's five)
TEMPO = "Write the beat (q, q., h, h., e or e.: a dot for a dotted note) and the beats per minute, e.g. q. and 60."
PAGE = "Enter staff size from 3 to 12 mm, and spacing values from 0 to 12 spaces."


def tempo_dialog(s, answer=None):
    """the bar menu (a right-click on bar 1's staff, past its note): Tempo at bar 1..."""
    hs = s.heads()
    at = (hs[0][0] + (hs[1][0] - hs[0][0]) * 0.55, hs[0][1])
    s.lua.execute("MOCK.menu_choice = 'Tempo at bar 1...'; MOCK.last_input = nil; MOCK.user_input = "
                  + (f"'{answer}'" if answer else "nil"))
    s.click(at, cap=2)
    s.idle()
    s.lua.execute("MOCK.menu_choice = 0; MOCK.user_input = nil")


def fields(s):
    d = dialog(s)
    return d and [(f["text"], f["caret"], f["anchor"]) for f in d["fields"]]


def focus(s):
    d = dialog(s)
    return d and d["focus"]


def tempos(s):
    return [round(m["bpm"], 3) for m in (to_py(s.mock.markers) or []) if m.get("bpm")]


def ext(s, key):
    return s.lua.eval(f'MOCK.ext["ScoreEditor/{key}"]')


if CORE:
    # 10. the tempo's: two fields, the first focused with its value selected; Tab to the next (its
    # value selected), typed, Enter from it
    s = session()
    tempo_dialog(s)
    drawn = texts(s)
    check("the tempo's dialog: two fields, the beat's focused and selected",
          fields(s) == [("q", 1, 0), ("120", 3, 0)] and focus(s) == 1 and not s.lua.eval("MOCK.last_input"), (fields(s), focus(s)))
    check("both labels drawn", "Beat (q, q., h, h., e, e.)" in drawn and "Beats per minute" in drawn, drawn[-10:])
    s.keys(9)
    check("Tab: the next field, its value selected", focus(s) == 2 and fields(s)[1] == ("120", 3, 0), (focus(s), fields(s)))
    typed(s, "90")
    s.keys(13)
    check("typed, Enter from the second: the tempo set, closed", tempos(s) == [90] and dialog(s) is None, (tempos(s), dialog(s)))

    # 11. Shift+Tab back; Tab past the last field wraps to the first
    s = session()
    tempo_dialog(s)
    s.keys(9)
    s.keys(9, cap=8)
    check("Shift+Tab: back to the first, its value selected", focus(s) == 1 and fields(s)[0] == ("q", 1, 0), (focus(s), fields(s)))
    typed(s, "q.")
    s.keys(9)
    typed(s, "60")
    s.keys(9)
    check("Tab past the last: the first again", focus(s) == 1, focus(s))
    s.keys(13)
    check("a dotted quarter at 60: 90 quarters a minute", tempos(s) == [90] and dialog(s) is None, (tempos(s), dialog(s)))

    # 12. a tempo that can't be read: said in the dialog, its fields kept; fixed
    s = session()
    tempo_dialog(s)
    typed(s, "w")
    s.keys(13)
    d = dialog(s)
    check("a bad beat: said in the dialog, kept open, its fields kept",
          d and d["error"] == TEMPO and fields(s) == [("w", 1, 1), ("120", 3, 0)] and not tempos(s) and said(s) is None,
          (d, tempos(s)))
    s.keys(1, cap=4)
    typed(s, "q")
    s.keys(9)
    typed(s, "100")
    s.keys(13)
    check("fixed: set, closed", tempos(s) == [100] and dialog(s) is None, (tempos(s), dialog(s)))

    # 13. a click in the second field: focused, the caret where it was clicked
    s = session()
    tempo_dialog(s)
    f2 = hit(s, "field", 2)
    if f2:
        press(s, f2, dx=f2["w"] - 4)
    check("a click in the second field: focused, the caret at its end", focus(s) == 2 and fields(s)[1] == ("120", 3, 3),
          (f2, focus(s), fields(s)))
    s.keys(8)
    typed(s, "5")
    s.keys(13)
    check("then typed: 125", tempos(s) == [125], tempos(s))

    # 14. Page setup: six fields; the third's changed; a staff size out of range said in it
    s = session()
    picked = toolbar_pick(s, "Layout ", "Page setup")
    shown = [f[0] for f in fields(s) or []]                 # (what it opens with: the stored values)
    mm, gap = (shown + [None, None])[:2]
    drawn = texts(s)
    check("Page setup: a dialog of six fields", picked and dialog(s) and len(fields(s)) == 6 and dialog(s)["title"] == "Page setup"
          and all(t in drawn for t in ("Staff size (mm, 3 to 12)", "Default staff spacing (0 to 12 spaces)",
                                       "Default space between groups (0 to 12 spaces)", "Paper (A4, Letter landscape, 230 x 305...)", "Margins (mm, 3 to 40)",
                                       "Cue notes' size (to a note's, 0.2 to 1)")), (picked, fields(s)))
    s.keys(9, 9)
    typed(s, "4")
    s.keys(13)
    check("the space between groups set, the rest kept", ext(s, "default_group_gap") == "4" and ext(s, "staff_mm") == mm
          and ext(s, "default_staff_gap") == gap and dialog(s) is None, (ext(s, "default_group_gap"), ext(s, "staff_mm"), dialog(s)))
    papers = lambda: (ext(s, "paper_w"), ext(s, "paper_h"), ext(s, "margin"))
    toolbar_pick(s, "Layout ", "Page setup")
    was = shown[3:]
    s.keys(9, 9, 9)
    typed(s, "letter landscape")
    s.keys(9)
    typed(s, "15.5")
    s.keys(13)
    check("Letter on its side, wider margins", was == ["A4", "12", "0.35"] and papers() == ("279.4", "215.9", "15.5") and dialog(s) is None, (was, papers(), dialog(s)))
    toolbar_pick(s, "Layout ", "Page setup")
    check("...shown by its name", [f[0] for f in fields(s)][3:] == ["Letter landscape", "15.5", "0.35"], fields(s))
    s.keys(9, 9, 9)
    typed(s, "B9")
    s.keys(13)
    d = dialog(s)
    check("a paper not known: said in the dialog, nothing changed", d and d["error"].startswith("Write the paper as A4") and papers()[0] == "279.4", (d, papers()))
    s.keys(27)
    toolbar_pick(s, "Layout ", "Page setup")
    typed(s, "2")
    s.keys(13)
    d = dialog(s)
    check("a 2 mm staff: said in the dialog, nothing changed", d and d["error"] == PAGE and ext(s, "staff_mm") == mm, (d, ext(s, "staff_mm")))
    s.keys(27)
    check("Esc: closed", dialog(s) is None)
else:
    # without the core: REAPER's dialogs, as before (the tempo's two values apart by a comma)
    s = session()
    tempo_dialog(s, "q., 60")
    li = to_py(s.lua.eval("MOCK.last_input"))
    check("without the core: the tempo in REAPER's dialog, a comma between its values",
          li and li["captions"] == "Beat (q; q.; h; h.; e; e.),Beats per minute,extrawidth=40" and li["defaults"] == "q,120"
          and tempos(s) == [90], (li, tempos(s)))
    tempo_dialog(s, "w, 60")
    check("a bad one: said in the banner", said(s) == TEMPO and tempos(s) == [90], (said(s), tempos(s)))
    s.lua.execute('MOCK.user_input = "5|1|2"')
    toolbar_pick(s, "Layout ", "Page setup")
    s.lua.execute("MOCK.user_input = nil")
    li = to_py(s.lua.eval("MOCK.last_input"))
    check("Page setup in REAPER's dialog, its captions as before",
          li and li["captions"] == "Staff size (mm; 3 to 12),Default staff spacing (0 to 12 spaces),Default space between groups "
          "(0 to 12 spaces),separator=|,extrawidth=80" and (ext(s, "staff_mm"), ext(s, "default_staff_gap"), ext(s, "default_group_gap")) == ("5", "1", "2"),
          (li, ext(s, "staff_mm")))


# Chunk 3: the clipboard
CTRL, SHIFT, KEY_INSERT, KEY_END = 4, 8, 6909555, 6647396


def open_field(s, value):
    s.lua.execute(f'MOCK.got = nil; MOCK.PV.input("A dialog", {{ {{ "Name", "{value}" }} }}, function(v) MOCK.got = v[1] end)')
    s.idle()


if CORE:
    # 15. the clipboard, between its dialogs
    s = session()
    open_field(s, "sul tasto")
    s.keys(3, cap=CTRL)
    check("Ctrl+C: what's selected copied, the field kept", s.lua.eval("MOCK.clipboard") == "sul tasto"
          and field(s) == ("sul tasto", 9, 0), (s.lua.eval("MOCK.clipboard"), field(s)))
    s.keys(KEY_END)
    s.keys(22, cap=CTRL)
    check("Ctrl+V: pasted at the caret", field(s) == ("sul tastosul tasto", 18, 18), field(s))
    s.keys(KEY_LEFT, KEY_LEFT, KEY_LEFT, KEY_LEFT, KEY_LEFT, cap=SHIFT)
    s.keys(24, cap=CTRL)
    check("Ctrl+X: the selection cut", field(s) == ("sul tastosul ", 13, 13) and s.lua.eval("MOCK.clipboard") == "tasto",
          (field(s), s.lua.eval("MOCK.clipboard")))
    s.keys(27)
    open_field(s, "")
    s.keys(22, cap=CTRL)
    s.keys(13)
    check("pasted in the next dialog", s.lua.eval("MOCK.got") == "tasto", s.lua.eval("MOCK.got"))
    open_field(s, "abc")
    s.keys(3, cap=CTRL)
    check("Ctrl+C on opening (all of it selected): copied", s.lua.eval("MOCK.clipboard") == "abc")
    s.keys(KEY_END)
    s.keys(3, cap=CTRL)
    s.keys(24, cap=CTRL)
    check("Ctrl+C and X with nothing selected: nothing copied or cut", s.lua.eval("MOCK.clipboard") == "abc"
          and field(s) == ("abc", 3, 3), (s.lua.eval("MOCK.clipboard"), field(s)))
    s.keys(1, cap=CTRL)
    s.keys(KEY_DELETE, cap=SHIFT)
    check("Shift+Delete: cut", field(s) == ("", 0, 0) and s.lua.eval("MOCK.clipboard") == "abc", field(s))
    s.keys(KEY_INSERT, cap=SHIFT)
    check("Shift+Insert: pasted", field(s) == ("abc", 3, 3), field(s))
    s.keys(1, cap=CTRL)
    s.lua.execute('MOCK.clipboard = "x"')
    s.keys(KEY_INSERT, cap=CTRL)
    check("Ctrl+Insert: copied", s.lua.eval("MOCK.clipboard") == "abc", s.lua.eval("MOCK.clipboard"))

    # 16. the extension's clipboard (the system's): the native view's run; its line breaks as spaces
    s = session(ON + 'MOCK.ext["ScoreEditor/page"] = "1"\nMOCK.native_view()\n')
    s.lua.execute('MOCK.clipboard = "pizz.\\r\\narco"')
    open_field(s, "sul tasto")
    s.keys(22, cap=CTRL)
    check("the system's clipboard pasted, on one line, over the selection", field(s) == ("pizz. arco", 10, 10), field(s))
    s.keys(KEY_LEFT, KEY_LEFT, KEY_LEFT, KEY_LEFT, cap=SHIFT)
    s.keys(24, cap=CTRL)
    check("cut to the system's clipboard", s.lua.eval("MOCK.clipboard") == "arco" and field(s) == ("pizz. ", 6, 6),
          (s.lua.eval("MOCK.clipboard"), field(s)))
    s.lua.execute('MOCK.clipboard = ""')
    s.keys(22, cap=CTRL)
    check("an empty clipboard: nothing pasted", field(s) == ("pizz. ", 6, 6), field(s))
    s.keys(27)

    # 17. SWS's clipboard, without the extension (none without it: no score drawn)


# Chunk 4: the score's own small dialogs
def note_menu(s, choices, at=1):
    """a right-click on note at+1 (the popup menu), its menus answered in turn"""
    hs = s.heads()
    s.lua.execute(f"MOCK.menu_choices = {{ {', '.join(repr(c) for c in choices)} }}; MOCK.last_input = nil")
    s.click(hs[at], cap=2)
    s.idle()
    s.lua.execute("MOCK.menu_choices = nil; MOCK.menu_choice = 0")


def bar_menu(s, item, answer=None, bar=1):
    hs = s.heads()
    at = (hs[bar - 1][0] + (hs[1][0] - hs[0][0]) * 0.55, hs[bar - 1][1])
    s.lua.execute(f"MOCK.menu_choice = '{item}'; MOCK.last_input = nil; MOCK.user_input = " + (f"'{answer}'" if answer else "nil"))
    s.click(at, cap=2)
    s.idle()
    s.lua.execute("MOCK.menu_choice = 0; MOCK.user_input = nil")


def dictionary(s):
    return s.lua.eval('MOCK.projext["ScoreEditor/custom_markings"]') or ""


def credits(s):
    return to_py(s.lua.eval('require("score_reads").credits(0)')) or {}


def cursor(s):
    return round(s.lua.eval("reaper.GetCursorPosition()"), 6)


RIT = "Tempo (rit., accel., a tempo...)>rit. (gradually slower)..."
A_TEMPO = "Tempo (rit., accel., a tempo...)>a tempo"
if CORE:
    # 18. a custom marking for the dictionary: its dialog, then the effect's menu once it's OK; one
    # already in it said in the dialog, before any menu
    s = session()
    note_menu(s, ["Custom marking>Add custom marking..."])
    d = dialog(s)
    check("Add custom marking...: a dialog in the view", d and d["title"] == "Add technique or marking" and field(s) == ("", 0, 0)
          and not s.lua.eval("MOCK.last_input"), d)
    typed(s, "largo")
    s.lua.execute("MOCK.menu_choices = { 'Pizzicato' }; MOCK.menu_log = {}")
    s.keys(13)
    check("OK: the effect asked, largo in the dictionary", "largo" in dictionary(s) and dialog(s) is None
          and len(to_py(s.lua.eval("MOCK.menu_log")) or []) == 1, (dictionary(s), dialog(s)))
    kept = dictionary(s)
    note_menu(s, ["Custom marking>Add custom marking..."])
    typed(s, "largo")
    s.lua.execute("MOCK.menu_log = {}")
    s.keys(13)
    d = dialog(s)
    check("largo again: said in the dialog, no menu, the dictionary unchanged",
          d and d["error"] == "That marking is already in the dictionary." and not to_py(s.lua.eval("MOCK.menu_log"))
          and dictionary(s) == kept, (d, to_py(s.lua.eval("MOCK.menu_log"))))
    s.keys(27)

    # 19. a written marking (Fingering...): typed, written; one too long said in the dialog
    s = session()
    undo = len(s.mock.undo)
    note_menu(s, ["Written marking>Fingering..."])
    d = dialog(s)
    check("Fingering...: a dialog in the view", d and d["title"] == "Fingering" and d["fields"][0]["label"] == "Fingering", d)
    typed(s, "1" * 81)
    s.keys(13)
    d = dialog(s)
    check("81 characters: said in the dialog, nothing written", d and d["error"] == "Marking text must be 80 characters or fewer."
          and len(s.mock.undo) == undo, d)
    s.keys(1, cap=CTRL)
    typed(s, "3")
    s.keys(13)
    check("3: written, closed", dialog(s) is None and len(s.mock.undo) > undo and "3" in texts(s), (dialog(s), len(s.mock.undo)))

    # 20. a rit.'s tempo: its guess selected; one ending faster said in the dialog; the guess taken
    s = session()
    bar_menu(s, RIT)
    d = dialog(s)
    check("rit.: a dialog in the view, its guess selected", d and d["title"] == "rit. from 120" and field(s) == ("90", 2, 0), d)
    typed(s, "500")
    s.keys(13)
    d = dialog(s)
    check("one ending faster: said in the dialog, no tempo change",
          d and d["error"] and d["error"].startswith("A rit. ends slower") and not tempos(s), (d, tempos(s)))
    s.keys(1, cap=CTRL)
    typed(s, "90")
    s.keys(13)
    check("90: the rit. written, closed", dialog(s) is None and 90 in tempos(s), (dialog(s), tempos(s)))
    # (the beat in force and the tempo to go back to: the core's, bars.rs)
    s = session(ON + 'MOCK.projext["ScoreEditor/tempo_beats"] = "0.000000:1.5000;"\n')
    bar_menu(s, RIT)
    d = dialog(s)
    check("a rit. from a tempo counted in dotted quarters (F52): asked in those", d and d["title"] == "rit. from 80"
          and d["fields"][0]["label"] == "Tempo it reaches (dotted quarter notes per minute)" and field(s)[0] == "60", d)
    s.keys(27)
    bar_menu(s, A_TEMPO, bar=2)
    note = str(s.lua.eval("MOCK.ST.notice and MOCK.ST.notice.text"))
    check("a tempo with no rit. before it: said, nothing written", "there is no rit. or accel." in note and not tempos(s), (note, tempos(s)))
    s = session(ON + "MOCK.markers = { { qn = 0, bpm = 110, num = 4, den = 4, lin = true }, { qn = 4, bpm = 70, num = 0, den = 0 } }\n")
    bar_menu(s, A_TEMPO, bar=2)
    check("a tempo at bar 2, after bar 1's rit.: back to the tempo before it", [round(t) for t in tempos(s)][-1] == 110, tempos(s))

    # 21. the title and credits: four fields, what they hold; Tab to the composer
    s = session()
    s.lua.execute('require("score_reads").set_credits(0, { title = "Old" })')
    picked = toolbar_pick(s, "Score ", "Title, subtitle")
    d = dialog(s)
    check("Title, subtitle...: a dialog of four fields, what they hold",
          picked and d and [f["label"] for f in d["fields"]] == ["Title", "Subtitle", "Composer", "Lyricist"]
          and fields(s)[0] == ("Old", 3, 0), (picked, d))
    typed(s, "Sonata | in C")
    s.keys(9, 9)
    typed(s, "Anon.")
    s.keys(13)
    check("set: the title (a | kept) and the composer", credits(s) == {"title": "Sonata | in C", "composer": "Anon."}
          and dialog(s) is None, credits(s))

    # 22. Go to bar (Ctrl+G): typed, the cursor at the bar's start
    s = session()
    s.keys(7, cap=CTRL)
    d = dialog(s)
    check("Ctrl+G: Go to bar in the view", d and d["title"] == "Go to bar" and d["fields"][0]["label"].startswith("Bar number (1-"), d)
    typed(s, "2")
    s.keys(13)
    check("2: the cursor at bar 2 (2 s at 120 in 4/4)", cursor(s) == 2.0 and dialog(s) is None, cursor(s))
else:
    # without the core: REAPER's dialogs, their captions as before
    s = session()
    s.lua.execute("MOCK.user_input = '80'")
    bar_menu(s, RIT, "80")
    li = to_py(s.lua.eval("MOCK.last_input"))
    check("rit.: REAPER's dialog, its caption as before",
          li and li["captions"] == "Tempo it reaches (quarter notes per minute),extrawidth=60" and li["defaults"] == "90" and 80 in tempos(s),
          (li, tempos(s)))
    s.lua.execute('MOCK.user_input = "Sonata|Op. 1|Anon.|"')
    toolbar_pick(s, "Score ", "Title, subtitle")
    s.lua.execute("MOCK.user_input = nil")
    li = to_py(s.lua.eval("MOCK.last_input"))
    check("credits: REAPER's dialog, its captions as before",
          li and li["captions"] == "Title,Subtitle,Composer,Lyricist,separator=|,extrawidth=240"
          and credits(s) == {"title": "Sonata", "subtitle": "Op. 1", "composer": "Anon."}, (li, credits(s)))
    s = session()                                           # (no rit. slowing bar 1)
    s.lua.execute('MOCK.user_input = "2"')
    s.lua.execute("MOCK.PV.act('go_to_bar')")
    s.lua.execute("MOCK.user_input = nil")
    li = to_py(s.lua.eval("MOCK.last_input"))
    check("Go to bar: REAPER's dialog", li and li["captions"].startswith("Bar number (1-") and cursor(s) == 2.0, (li, cursor(s)))


# Chunk 5: Instrument Setup's
import tempfile


def setup_open(s):
    s.lua.execute("MOCK.PV.setup_open()")
    s.idle(2)


def setup_dialog(s, col):
    s.lua.execute("MOCK.last_input = nil")
    s.setup_cell(1, col)
    s.idle(2)


def setup_is_open(s):
    return s.lua.eval("MOCK.ST.setup ~= nil")


def trans(s):
    return s.lua.eval('(function() local t = require("score_reads").transposition(MOCK.tracks[1]); return t and t.semis end)()')


def track_name(s):
    return s.lua.eval('select(2, reaper.GetSetMediaTrackInfo_String(MOCK.tracks[1], "P_NAME", "", false))')


def profile(s):
    """the profile MIDI Setup shows: its instrument's"""
    return s.lua.eval('MOCK.tracks[1].ext["P_EXT:ScoreEditor.midi_profile"]')


def profile_session(tmp, extra=ON):
    s = session(f"MOCK.resource_path = [[{tmp}]]\n" + extra)

    def listing(path):
        names = sorted(f for f in os.listdir(path) if os.path.isfile(os.path.join(path, f))) if os.path.isdir(path) else []
        return s.lua.table(*names)
    s.mock.fs = s.lua.table_from({"mkdir": lambda path: os.makedirs(path, exist_ok=True), "list": listing})
    setup_open(s)
    s.setup_cell(1, "midi")
    return s


if CORE:
    # 23. the instrument's name: the dialog over Instrument Setup (drawn after it); Enter sets it, the
    # setup kept; Esc closes the dialog, the next Esc the setup
    s = session()
    setup_open(s)
    was = track_name(s)
    setup_dialog(s, "name")
    d = dialog(s)
    order = [o["s"] for o in frame_ops(s) if o["op"] == "text" and o["s"] in ("Instrument Setup", "Instrument name (the track's name)")]
    check("the name: a dialog in the view over Instrument Setup, drawn after it",
          d and field(s) == (was, len(was), 0) and order == ["Instrument Setup", "Instrument name (the track's name)"]
          and not s.lua.eval("MOCK.last_input"), (d, order))
    typed(s, "Oboe")
    s.keys(13)
    check("Enter: the track renamed, the setup kept", track_name(s) == "Oboe" and dialog(s) is None and setup_is_open(s),
          (track_name(s), setup_is_open(s)))
    setup_dialog(s, "name")
    s.keys(27)
    check("Esc: the dialog closed, the setup kept", dialog(s) is None and setup_is_open(s) and track_name(s) == "Oboe")
    s.keys(27)
    check("the next Esc closes the setup", not setup_is_open(s))

    # 24. the transposition: one that can't be one said in the dialog; 2 set
    s = session()
    setup_open(s)
    setup_dialog(s, "trans")
    d = dialog(s)
    check("the transposition: a dialog in the view", d and d["title"] == "Transposition: written pitch minus sounding pitch"
          and field(s) == ("0", 1, 0), d)
    typed(s, "2.5")
    s.keys(13)
    d = dialog(s)
    check("2.5: said in the dialog, nothing set",
          d and d["error"] == "Enter a whole number of semitones, + up or - down (a B-flat instrument: 2)." and trans(s) is None, (d, trans(s)))
    s.keys(1, cap=CTRL)
    typed(s, "2")
    s.keys(13)
    check("2: set, the setup kept", trans(s) == 2 and dialog(s) is None and setup_is_open(s), trans(s))

    # 25. the abbreviation
    setup_dialog(s, "abbr")
    d = dialog(s)
    check("the abbreviation: a dialog in the view", d and d["title"].startswith("Abbreviation (page mode"), d)
    typed(s, "Ob.")
    s.keys(13)
    abbr = s.lua.eval('MOCK.tracks[1].ext["P_EXT:ScoreEditor.abbr"]')
    check("set", abbr == "Ob." and dialog(s) is None, abbr)

    # 26. MIDI Setup: a new profile (a blank name said in the dialog), duplicated, renamed; a rule's
    # MIDI (a note that can't be one said in the dialog)
    with tempfile.TemporaryDirectory() as tmp:
        s = profile_session(tmp)
        folder = os.path.join(tmp, "ScoreEditor", "MIDI Profiles")
        files = lambda: sorted(os.listdir(folder)) if os.path.isdir(folder) else []
        s.lua.execute("MOCK.PV.act('midi_new')")
        typed(s, "   ")
        s.keys(13)
        d = dialog(s)
        check("New profile with a blank name: said in the dialog, nothing made", d and d["error"] == "Give the profile a name."
              and files() == [], (d, files()))
        s.keys(1, cap=CTRL)
        typed(s, "Mine")
        s.keys(13)
        check("Mine: made and shown", files() == ["Mine.json"] and dialog(s) is None
              and profile(s) == "Mine", (files(), dialog(s)))
        s.lua.execute("MOCK.PV.act('midi_duplicate')")
        check("Duplicate...: its name offered", field(s) == ("Mine copy", 9, 0), field(s))
        s.keys(13)
        check("duplicated", files() == ["Mine copy.json", "Mine.json"] and profile(s) == "Mine copy",
              files())
        s.lua.execute("MOCK.PV.act('midi_rename')")
        typed(s, "Mine")
        s.keys(13)
        d = dialog(s)
        check("renamed to a name taken: said in the dialog", d and d["error"] and files() == ["Mine copy.json", "Mine.json"], (d, files()))
        s.keys(1, cap=CTRL)
        typed(s, "Other")
        s.keys(13)
        check("renamed", files() == ["Mine.json", "Other.json"] and dialog(s) is None, files())
        s.lua.execute("MOCK.PV.act('midi_rule', { mark = 'mf', t = 'keyswitch' })")
        d = dialog(s)
        check("a rule's MIDI (a keyswitch): three fields", d and [f["label"] for f in d["fields"]] == ["Note (C1 or 24)", "Velocity", "Channel"],
              d)
        typed(s, "X9")
        s.keys(13)
        d = dialog(s)
        check("a note that can't be one: said in the dialog", d and d["error"], d)
        s.keys(1, cap=CTRL)
        typed(s, "C2")
        s.keys(13)
        rule = json.load(open(os.path.join(folder, "Other.json")))["rules"]["mf"]
        check("C2: the rule set", dialog(s) is None and rule and rule.get("type") == "keyswitch" and rule.get("note") == 36, rule)
        s.lua.execute("MOCK.PV.act('midi_profile', { picked = 4 })")   # (None, Sample, Mine, Other)
        got = profile(s), s.setup_text(7, "type", "midi"), s.setup_text(7, "value", "midi")
        check("the same profile picked again: the rule as its file has it", got == ("Other", "Keyswitch", "C2"), got)

    # 27. a press on OK held a few frames: nothing under it gets it
    s = session()
    s.lua.execute('MOCK.PV.input("A dialog", { { "Name", "x" } }, function(v) MOCK.got = v[1] end)')
    o = hit(s, "ok")
    downs = []
    if o:
        x, y = o["x"] + o["w"] / 2, o["y"] + o["h"] / 2
        s.frame(f"gfx.mouse_x, gfx.mouse_y = {x:.2f}, {y:.2f}; gfx.mouse_cap = 1")
        for _ in range(3):
            s.frame()
            downs.append(s.lua.eval("MOCK.ST.mouse_down ~= nil"))
        s.frame("gfx.mouse_cap = 0")
        s.idle()
    check("OK pressed and held: closed, the score under it not pressed", o and s.lua.eval("MOCK.got") == "x" and dialog(s) is None
          and downs == [False, False, False] and not s.lua.eval("MOCK.ST.dialog_held"), (o, downs))
    s.click(s.heads()[0])
    check("then a click on the score works", s.lua.eval("#require(\"score_sel\").selected(MOCK.tracks) > 0"))
else:
    # without the core: REAPER's dialogs, their captions as before
    with tempfile.TemporaryDirectory() as tmp:
        s = profile_session(tmp)
        s.lua.execute("MOCK.user_input = 'Mine'; MOCK.PV.act('midi_new')")
        s.lua.execute("MOCK.user_input = 'C2|90|2'; MOCK.PV.act('midi_rule', { mark = 'mf', t = 'keyswitch' }); MOCK.user_input = nil")
        li = to_py(s.lua.eval("MOCK.last_input"))
        rule = json.load(open(os.path.join(tmp, "ScoreEditor", "MIDI Profiles", "Mine.json")))["rules"]["mf"]
        check("a rule's MIDI: REAPER's dialog, its captions and commas as before",
              li and li["captions"] == "Note (C1 or 24),Velocity,Channel,extrawidth=60" and rule and rule.get("note") == 36
              and rule.get("velocity") == 90 and rule.get("channel") == 2, (li, rule))
    s = session()
    setup_open(s)
    s.lua.execute('MOCK.user_input = "Oboe"')
    setup_dialog(s, "name")
    s.lua.execute("MOCK.user_input = nil")
    li = to_py(s.lua.eval("MOCK.last_input"))
    check("the name: REAPER's dialog, as before", li and li["captions"] == "Name,extrawidth=200" and track_name(s) == "Oboe",
          (li, track_name(s)))

print(f"\n{fails} failed")
sys.exit(1 if fails else 0)
