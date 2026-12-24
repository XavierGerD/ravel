"""Messages in a banner (score/port.lua's step "banner_messages"): what reaper.MB's box said, shown
under the toolbar by Score Editor.lua's PV.say until its OK, Enter or Esc (or the next message), the
score usable meanwhile (reaper.MB's box as its fallback gone, docs/HOSTS.md phase 6 step 15). The
text wrapped to the window, its own line breaks kept. What a dialog's entry can't be (the time
signature's, the tempo's, the custom markings', a written marking's, the tempo ramp's, Page setup's,
Instrument Setup's) is said in the dialog itself, kept open to fix (the dialogs in the view, as
tests/test_view_dialogs.py tests them); the exports' (REAPER's own dialogs still) in the banner, and
the two questions (PV.ask: a file replaced, a MIDI profile deleted), the banner's yes (Enter) and
Cancel (Esc); the banner over Instrument Setup, its OK clicked there. With
SCORE_CORE=1 the keys are decided by the core (keys.rs), and the native view's run
(MOCK.native_view) checks the banner is in the overlay the score view draws."""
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
TEMPO = "Write the beat (q, q., h, h., e or e.: a dot for a dotted note) and the beats per minute, e.g. q. and 60."


def session(extra=""):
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


def bar_dialog(s, item, answer):
    """the bar menu (a right-click on bar 1's staff, past its note), item picked, the dialog answered"""
    hs = s.heads()
    at = (hs[0][0] + (hs[1][0] - hs[0][0]) * 0.55, hs[0][1])
    s.lua.execute(f"MOCK.menu_choice = '{item}'; MOCK.user_input = '{answer}'")
    s.click(at, cap=2)
    s.idle()
    s.lua.execute("MOCK.menu_choice = 0; MOCK.user_input = nil")


# (the banner's buttons where the core last drew them: above.rs)
BUTTONS = "require('score.editor').say({ op = 'buttons' }).buttons"


def ok_button(s):
    frame_ops(s)
    b = to_py(s.lua.eval(BUTTONS)) or []
    b = [x for x in b if x["id"] == "said_ok"]
    return b[0] if b else None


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


def problem(s):
    """what the dialog open says is wrong with its entry (none: no dialog, or nothing wrong)"""
    return s.lua.eval("MOCK.ST.dialog and MOCK.ST.dialog.error")


def markers(s):
    return [(m.get("num"), m.get("den")) for m in (to_py(s.mock.markers) or []) if m.get("num")]


# 1. A time signature that can't be read: said in the dialog (no box, no banner), kept open; nothing
# changed. A message: in the banner, with its OK
s = session()
bar_dialog(s, "Time signature at bar 1>Other...", "7/5")
check("a bad time signature: said in the dialog, not a box or the banner", problem(s) == TIME_SIG
      and said(s) is None and not s.mock.last_mb, (problem(s), said(s), s.mock.last_mb))
check("nothing changed", not markers(s), markers(s))
s.lua.execute(f'require("score.editor").dialog({{ op = "close" }}); MOCK.PV.say("{TIME_SIG}")')
drawn = texts(s)
check("the banner drawn: the message and its OK", TIME_SIG in drawn and "OK" in drawn, drawn[-6:])

# 2. Its OK clicked: gone, not drawn; the score's own clicks as before
b = ok_button(s)
check("its OK is the banner's button", b is not None and b["y"] > 0, b)
if b:
    s.click((b["x"] + b["w"] / 2, b["y"] + b["h"] / 2))
drawn = texts(s)
check("OK clicked: the message gone", said(s) is None and TIME_SIG not in drawn and "OK" not in drawn, (said(s), drawn[-4:]))
bar_dialog(s, "Time signature at bar 1>Other...", "7/8")
check("then a good one: set, nothing said", markers(s) == [(7, 8)] and said(s) is None, (markers(s), said(s)))

# 3. A tempo that can't be read: said in the dialog; a message: Enter takes it away
s = session()
bar_dialog(s, "Tempo at bar 1...", "w, 60")
check("a bad tempo: said in the dialog", problem(s) == TEMPO and said(s) is None and not s.mock.last_mb,
      (problem(s), said(s), s.mock.last_mb))
s.lua.execute(f'require("score.editor").dialog({{ op = "close" }}); MOCK.PV.say("{TEMPO}")')
s.keys(13)
check("Enter: the message gone", said(s) is None and TEMPO not in texts(s), said(s))

# 4. Esc takes the message away, not the selection (the next Esc deselects); the next message
# replaces the one shown
s = session()
s.click(s.heads()[0])
sel = lambda: s.lua.eval("#require(\"score_sel\").selected(MOCK.tracks) > 0")
s.lua.execute('MOCK.PV.say("One.")')
s.lua.execute('MOCK.PV.say("Two.")')
drawn = texts(s)
check("the next message replaces the one shown", said(s) == "Two." and "Two." in drawn and "One." not in drawn, drawn[-4:])
s.keys(27)
check("Esc: the message gone, the note still selected", said(s) is None and sel(), (said(s), sel()))
s.keys(27)
check("the next Esc deselects", not sel(), sel())

# 5. The score usable meanwhile: a note selected under the message
s = session()
s.lua.execute('MOCK.PV.say("Still here.")')
s.click(s.heads()[1])
check("a click on the score under a message: the note selected, the message kept",
      s.lua.eval("#require(\"score_sel\").selected(MOCK.tracks) > 0") and said(s) == "Still here.", said(s))

# 6. A long message wrapped to the window, within it; its own line breaks kept
s = session()
s.lua.execute("gfx.w = 560")
long = ("This export needs a newer Score Editor extension than the one REAPER has loaded: run the install "
        "again, to its end, then restart REAPER.")
s.lua.execute(f'MOCK.PV.say("{long}")')
ops = frame_ops(s)
lines = [o for o in ops if o["op"] == "text" and o["s"] and o["s"] in long and 94 <= o["y"] < 200 and o["s"] != "OK"]
ok = [o for o in ops if o["op"] == "text" and o["s"] == "OK"]
w = s.lua.eval("gfx.w")
check("a long message: wrapped, every word drawn, within the window",
      len(lines) >= 2 and " ".join(o["s"] for o in lines) == long and all(o["x"] + len(o["s"]) * 7 <= w for o in lines)
      and ok and ok[0]["x"] < w and ok[0]["y"] <= lines[0]["y"] + 2, [(o["s"], o["x"], o["y"]) for o in lines + ok])
s.lua.execute('function core_banner(op) return load(reaper.ScoreCore_Dialogs(require("score.wire").json(op)))() end')
got = to_py(s.lua.eval('(function() local r = core_banner({ scale = 1, x = 80, y = 94, w = gfx.w, mouse = { x = 0, y = 0 }, op = "banner", text = "A path\\n\\nThis file already exists.", '
                       'bg = "accent_900", fg = "accent_100", buttons = {} }) local t = {} '
                       'for _, o in ipairs(r.draw) do if o[1] == "text" then t[#t + 1] = o[4] end end return t end)()'))
check("a message's own line breaks kept (the banner's lines, dialogs.rs)", got == ["A path", "", "This file already exists."], got)

# 8. The native view (page mode): the banner in the overlay it draws; its OK clicked as in the gfx view's
if CORE:
    s = session('MOCK.ext["ScoreEditor/page"] = "1"\nMOCK.native_view()\n')
    s.lua.execute(f'MOCK.PV.say("{TIME_SIG}")')            # (its notes not drawn with gfx: no bar menu clicked)
    s.idle(2)
    native = s.lua.eval("MOCK.nv.attached")
    over = overlay_texts(s)
    check("native view: the banner in the score view's overlay", native and said(s) == TIME_SIG
          and TIME_SIG in over and "OK" in over, (native, said(s), over))
    b = ok_button(s)
    if b:
        s.click((b["x"] + b["w"] / 2, b["y"] + b["h"] / 2))
    s.idle(2)
    over = overlay_texts(s)
    check("native view: OK clicked, gone from the overlay", b and said(s) is None and TIME_SIG not in over
          and "OK" not in over, (b, said(s), over))
else:
    print("(the native view's run skipped: SCORE_CORE=1)")


# Chunk 2: the custom markings' checks, the tempo ramp's, Page setup's
def note_item(s, choices, answer):
    """a right-click on note 2 (the popup menu), the menus answered in turn, the dialog answered"""
    at = s.heads()[1]
    s.lua.execute(f"MOCK.menu_choices = {{ {', '.join(repr(c) for c in choices)} }}; MOCK.user_input = '{answer}'")
    s.click(at, cap=2)
    s.idle()
    s.lua.execute("MOCK.menu_choices = nil; MOCK.menu_choice = 0; MOCK.user_input = nil")


def dictionary(s):
    return s.lua.eval('MOCK.projext["ScoreEditor/custom_markings"]') or ""


def told_in_dialog(s, label, want, unchanged=True):
    """said in the dialog (kept open to fix), not the banner or a box; then the dialog closed"""
    got = problem(s)
    ok = (got == want if isinstance(want, str) else bool(got) and want(got))
    check(label, ok and said(s) is None and not s.mock.last_mb and unchanged, (got, said(s), s.mock.last_mb, unchanged))
    s.lua.execute('require("score.editor").dialog({ op = "close" })')


def told(s, label, want, unchanged=True):
    got = said(s)
    ok = (got == want if isinstance(want, str) else bool(got) and want(got))
    check(label, ok and not s.mock.last_mb and unchanged, (got, s.mock.last_mb, unchanged))
    s.lua.execute("MOCK.PV.said_answer(true)")


# 9. A custom marking's text too long, then one already in the dictionary
s = session()
note_item(s, ["Custom marking>Add custom marking..."], "x" * 121)
told_in_dialog(s, "a custom marking over 120 characters: said in the dialog, the dictionary unchanged",
     "Marking text must be 120 characters or fewer.", dictionary(s) == "")
note_item(s, ["Custom marking>Add custom marking...", "Pizzicato"], "largo")
kept = dictionary(s)
check("then largo added (Pizzicato): nothing said", "largo" in kept and said(s) is None and problem(s) is None,
      (kept, said(s), problem(s)))
note_item(s, ["Custom marking>Add custom marking...", "Pizzicato"], "largo")
told_in_dialog(s, "largo again: said in the dialog, the dictionary unchanged", "That marking is already in the dictionary.",
     dictionary(s) == kept)

# 10. A written marking's text too long (Fingering...)
s = session()
undo = len(s.mock.undo)
note_item(s, ["Written marking>Fingering..."], "1" * 81)
told_in_dialog(s, "a written marking over 80 characters: said in the dialog, nothing written",
     "Marking text must be 80 characters or fewer.", len(s.mock.undo) == undo)

# 11. A rit. that ends faster than it starts
s = session()
undo = len(s.mock.undo)
bar_dialog(s, "Tempo (rit., accel., a tempo...)>rit. (gradually slower)...", "500")
told_in_dialog(s, "a rit. ending faster: said in the dialog, no tempo change",
     lambda t: t.startswith("A rit. ends slower than the tempo it starts from (") and "write the tempo it reaches" in t,
     not markers(s) and len(s.mock.undo) == undo)

# 12. Page setup: a staff size out of range
s = session()
mm = s.lua.eval('MOCK.ext["ScoreEditor/staff_mm"]')
s.lua.execute('MOCK.user_input = "2|1|1"')
picked = toolbar_pick(s, "Layout ", "Page setup")
s.lua.execute("MOCK.user_input = nil")
told_in_dialog(s, "Page setup with a 2 mm staff: said in the dialog, the staff size unchanged",
     "Enter staff size from 3 to 12 mm, and spacing values from 0 to 12 spaces.",
     picked and s.lua.eval('MOCK.ext["ScoreEditor/staff_mm"]') == mm)


# Chunk 3: Instrument Setup's (the transposition's, the MIDI profiles': said in their dialogs); a
# message in the banner over the setup, its OK clicked there (not what is under it), Enter or Esc
# taking the message away first
TRANS = "Enter a whole number of semitones, + up or - down (a B-flat instrument: 2)."


def setup_open(s):
    s.lua.execute("MOCK.PV.setup_open()")
    s.idle(2)


def transposition(s, typed):
    s.lua.execute(f'MOCK.user_input = "{typed}"')
    s.setup_cell(1, "trans")
    s.lua.execute("MOCK.user_input = nil")
    s.idle(2)


def trans(s):
    return s.lua.eval('(function() local t = require("score_reads").transposition(MOCK.tracks[1]); return t and t.semis end)()')


# 13. A transposition that can't be one: said in its dialog, nothing set. A message: over the setup,
# drawn after it
s = session()
setup_open(s)
undo = len(s.mock.undo)
transposition(s, "2.5")
check("Instrument Setup: a transposition of 2.5 said in its dialog, nothing set", problem(s) == TRANS and said(s) is None
      and not s.mock.last_mb and trans(s) is None and len(s.mock.undo) == undo, (problem(s), said(s), s.mock.last_mb, trans(s)))
s.lua.execute(f'require("score.editor").dialog({{ op = "close" }}); MOCK.PV.say("{TRANS}")')
s.idle(2)
ops = frame_ops(s)
order = [o["s"] for o in ops if o["op"] == "text" and o["s"] in (TRANS, "Instrument Setup", "OK")]
check("...the banner drawn over the setup (after it), with its OK",
      "Instrument Setup" in order and TRANS in order and order.index(TRANS) > order.index("Instrument Setup")
      and order[-1] == "OK", order)

# 14. Its OK clicked over the setup: the message gone, the setup still open, nothing under the OK
# clicked; then Esc closes the setup as before
b = ok_button(s)
s.lua.execute("MOCK.last_menu = nil; MOCK.last_input = nil")
if b:
    s.click((b["x"] + b["w"] / 2, b["y"] + b["h"] / 2))
check("...its OK clicked: the message gone, Instrument Setup still open, no menu or dialog opened",
      b is not None and said(s) is None and s.lua.eval("MOCK.ST.setup ~= nil") and trans(s) is None
      and TRANS not in texts(s) and s.mock.last_menu is None and s.mock.last_input is None,
      (b, said(s), s.lua.eval("MOCK.ST.setup ~= nil"), s.mock.last_menu, s.mock.last_input))

# (a press on a setup's cell under a message: the setup's, as before, the message kept)
s.lua.execute('MOCK.PV.say("Kept.")')
s.idle(2)
cell = to_py(s.lua.eval('(function() for _, c in ipairs(MOCK.ST.setup.cells or {}) do if c.col == "clef" then '
                        'return { x = c.x, y = c.y, w = c.w, h = c.h } end end end)()'))
s.lua.execute("MOCK.menu_choice = 0; MOCK.last_menu = nil")
if cell:
    s.click((cell["x"] + cell["w"] / 2, cell["y"] + cell["h"] / 2))
check("...a setting clicked while a message shows: its menu shown as before, the message kept",
      cell and "Treble" in (s.mock.last_menu or "") and said(s) == "Kept.", (cell, s.mock.last_menu, said(s)))
s.lua.execute("MOCK.PV.said_answer(true)")
s.keys(27)
check("...then Esc closes Instrument Setup", s.lua.eval("MOCK.ST.setup == nil"), s.lua.eval("MOCK.ST.setup ~= nil"))

# 15. Enter or Esc with a message over the setup: the message first, the setup kept; the next one
# closes it
s = session()
setup_open(s)
s.lua.execute(f'MOCK.PV.say("{TRANS}")')
s.keys(13)
check("Instrument Setup: Enter takes the message away, the setup kept", said(s) is None and s.lua.eval("MOCK.ST.setup ~= nil"),
      (said(s), s.lua.eval("MOCK.ST.setup ~= nil")))
s.lua.execute(f'MOCK.PV.say("{TRANS}")')
s.keys(27)
check("...Esc too", said(s) is None and s.lua.eval("MOCK.ST.setup ~= nil"), (said(s), s.lua.eval("MOCK.ST.setup ~= nil")))
s.keys(27)
check("...the next Esc closes it", s.lua.eval("MOCK.ST.setup == nil"), s.lua.eval("MOCK.ST.setup ~= nil"))

# 16. MIDI Setup: a profile's name that can't be one (New profile, a blank name), a rule that can't
# be one (said: the profile's own error), the editor's profile renamed (refused)
s = session()
setup_open(s)
s.setup_cell(1, "midi")
s.lua.execute('MOCK.user_input = "   "; MOCK.PV.act("midi_new"); MOCK.user_input = nil')
told_in_dialog(s, "MIDI Setup: a new profile with a blank name, said in the dialog", "Give the profile a name.")
s.lua.execute('MOCK.PV.act("midi_profile", { picked = 2 }); MOCK.PV.act("midi_rename")')
check("...the editor's own profile: no rename asked (nothing said)", said(s) is None and not s.mock.last_mb, said(s))


# Chunk 4: the export's
# 18. Export (page mode): a format it can't write; a file that can't be written
s = session('MOCK.ext["ScoreEditor/page"] = "1"\n')
s.lua.execute('MOCK.user_input = "C:/x/Score|doc"; MOCK.ribbon("export"); MOCK.user_input = nil')
told(s, "Export, a format it can't write: said in the banner", "Give a file and one of the formats (svg or musicxml).")
# (the core's pages: drawn and written by the core, export.rs)
s.lua.execute("MOCK.user_input = [[" + os.path.join(os.path.dirname(os.path.abspath(__file__)), "no such folder", "Score")
              + "|svg]]; MOCK.ribbon('export'); MOCK.user_input = nil")
told(s, "...a file that can't be written: said in the banner", lambda t: t.startswith("Export failed: ") and "Score.svg" in t)

# Chunk 5: the questions (PV.ask): one asked by the test, a MIDI profile deleted
# 19. Asked in the banner with its yes (Enter) and Cancel (Esc); nothing done until answered;
# Cancel, Esc, the next message: nothing; its yes clicked, Enter: done
s = session()
s.lua.execute("MOCK.asked = 0; MOCK.PV.ask('Replace it?', 'Replace', function() MOCK.asked = MOCK.asked + 1 end)")
drawn = texts(s)
asked = lambda: s.lua.eval("MOCK.asked")
check("a question: in the banner with Replace (Enter) and Cancel (Esc), nothing done yet, no box",
      "Replace it?" in drawn and "Replace (Enter)" in drawn and "Cancel (Esc)" in drawn and asked() == 0
      and not s.mock.last_mb, drawn[-5:])
buttons = [b["id"] for b in to_py(s.lua.eval(BUTTONS)) or []]
check("...its buttons: yes, no", buttons == ["said_yes", "said_no"], buttons)


def press(s, id):
    frame_ops(s)
    b = [x for x in to_py(s.lua.eval(BUTTONS)) or [] if x["id"] == id]
    if b:
        s.click((b[0]["x"] + b[0]["w"] / 2, b[0]["y"] + b[0]["h"] / 2))
    return bool(b)


ok = press(s, "said_no")
check("...Cancel clicked: gone, nothing done", ok and said(s) is None and asked() == 0, (ok, said(s), asked()))
s.lua.execute("MOCK.PV.ask('Replace it?', 'Replace', function() MOCK.asked = MOCK.asked + 1 end)")
ok = press(s, "said_yes")
check("...Replace clicked: gone, done once", ok and said(s) is None and asked() == 1, (ok, said(s), asked()))
s.lua.execute("MOCK.PV.ask('Replace it?', 'Replace', function() MOCK.asked = MOCK.asked + 1 end)")
s.keys(27)
check("...Esc: gone, nothing done", said(s) is None and asked() == 1, (said(s), asked()))
s.lua.execute("MOCK.PV.ask('Replace it?', 'Replace', function() MOCK.asked = MOCK.asked + 1 end)")
s.keys(13)
check("...Enter: gone, done", said(s) is None and asked() == 2, (said(s), asked()))
s.lua.execute("MOCK.PV.ask('Replace it?', 'Replace', function() MOCK.asked = MOCK.asked + 1 end); MOCK.PV.say('Other.')")
s.keys(13)
check("...a message said after it: in its place, the question not done", said(s) is None and asked() == 2, (said(s), asked()))

# 21. MIDI Setup: a profile of the user's deleted, asked over the setup: Esc keeps it (the setup
# open), Enter deletes it
import tempfile
with tempfile.TemporaryDirectory() as tmp:
    s = session(f"MOCK.resource_path = [[{tmp}]]\n")
    def listing(path):                                      # (the resource folder's files, as test_frontend's)
        names = sorted(f for f in os.listdir(path) if os.path.isfile(os.path.join(path, f))) if os.path.isdir(path) else []
        return s.lua.table(*names)
    s.mock.fs = s.lua.table_from({"mkdir": lambda path: os.makedirs(path, exist_ok=True), "list": listing})
    setup_open(s)
    s.setup_cell(1, "midi")
    s.lua.execute('MOCK.user_input = "Mine"; MOCK.PV.act("midi_new"); MOCK.user_input = nil')
    profile_of = lambda s: s.lua.eval('(MOCK.tracks[1].ext or {})["P_EXT:ScoreEditor.midi_profile"]') or ""
    folder = os.path.join(tmp, "ScoreEditor", "MIDI Profiles")
    made = sorted(os.listdir(folder)) if os.path.isdir(folder) else []
    s.lua.execute("MOCK.PV.act('midi_delete')")
    shown = " ".join(texts(s))
    check("MIDI Setup: Delete... asks over the setup (how many use it), nothing removed yet",
          made == ["Mine.json"] and 'Delete the MIDI profile "Mine"?' in shown and "1 instrument in this project uses it" in shown
          and "Delete (Enter)" in shown and os.listdir(folder) == ["Mine.json"], (made, shown[-200:]))
    s.keys(27)
    check("...Esc: kept, MIDI Setup still open on it", os.listdir(folder) == ["Mine.json"] and said(s) is None
          and s.lua.eval("MOCK.ST.setup ~= nil and MOCK.ST.setup.midi ~= nil"),
          (os.listdir(folder), said(s)))
    s.lua.execute("MOCK.PV.act('midi_delete')")
    s.keys(13)
    check("...Enter: its file removed, the instrument back to None", os.listdir(folder) == [] and said(s) is None
          and "None" in texts(s) and not profile_of(s),
          (os.listdir(folder), said(s), profile_of(s)))

# Chunk 6: the rubato help (what ShowMessageBox said: why it can't be done, then how it goes)
# 22. Rubato from a recorded take with nothing selected in REAPER; Record rubato on a bar of one note
s = session()
bar_dialog(s, "Tempo (rit., accel., a tempo...)>Rubato from a recorded take (its item selected in REAPER)", "")
t = said(s) or ""
ops = frame_ops(s)
w = s.lua.eval("gfx.w")
lines = [o for o in ops if o["op"] == "text" and o["s"] and o["s"] in t and o["s"] != "OK" and 94 <= o["y"] < 400]
check("rubato from a take, nothing selected in REAPER: why, then how it goes, in the banner (no box)",
      t.startswith("No item is selected in REAPER.\n\nRubato from a recorded take gives") and "Record yourself playing" in t
      and not s.mock.message and not s.mock.last_mb, (t[:90], s.mock.message))
check("...drawn wrapped within the window, a line to each of its steps",
      len(lines) >= 6 and all(o["x"] + len(o["s"]) * 7 <= w for o in lines)
      and any(o["s"].startswith("1. Record yourself") for o in lines) and any(o["s"].startswith("2. Select") for o in lines),
      [(o["s"][:30], o["x"], o["y"]) for o in lines][:10])
s.keys(13)
check("...Enter: gone", said(s) is None, said(s))
bar_dialog(s, "Tempo (rit., accel., a tempo...)>Record rubato (play these bars on your keyboard)", "")
t = said(s) or ""
check("Record rubato on a bar of one note: why, then how it goes, in the banner",
      t.startswith("These bars have fewer than two notes to follow.\n\nRecord rubato gives") and not s.mock.message
      and s.lua.eval("MOCK.ST.rubato == nil"), (t[:90], s.mock.message))

print("FAILURES:", fails) if fails else print("ALL PASS")
sys.exit(1 if fails else 0)
