"""What an action asks before it's done, held by the core with the act it's for (core/score_core/src/asks.rs:
docs/HOSTS.md phase 7 step 5): a dialog's OK and a question's yes do it there; what was typed wrong is said in
the dialog, opened again; the script only does what the act's answer leaves it."""
import os, sys, tempfile
sys.path[:0] = [os.path.join(os.path.dirname(os.path.abspath(__file__)), p) for p in ("", "../tools")]
from test_editing import Session
from luaenv import to_py

SETUP = '''MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 8, notes = { {0,960,72,false}, {960,1920,74,false}, {1920,2880,76,false}, {3840,4800,77,false} } } } } }, {})
gfx.w, gfx.h = 1100, 700
MOCK.ext["ScoreEditor/page"] = "1"
MOCK.ext["ScoreEditor/port_view_dialogs"] = "1"
MOCK.native_view()
'''
CAPTURE = '''for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end
 if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end'''
fails = 0


def check(label, ok, detail=""):
    global fails
    fails += not ok
    print("PASS" if ok else "FAIL", label, "" if ok else f" ({detail})")


def session(more=""):
    s = Session(SETUP + more)
    s.idle(3)
    s.lua.execute(CAPTURE)
    return s


def dialog(s):
    return to_py(s.lua.eval("MOCK.ST.dialog"))


def typed(s, text):
    s.keys(1, cap=4)
    s.keys(*map(ord, text))


undone = lambda s: [u.replace("Score Editor: ", "") for u in to_py(s.mock.undo) or []]

# a dialog opened by the act that asks, a message shown let go; its OK does the act
s = session()
s.lua.execute('''MOCK.PV.say("Said.")
  R = select(2, MOCK.PV.act("time_signature", { m = 1 }))''')
d = dialog(s)
check("an act that asks something: its dialog open, the message gone, nothing done yet",
      s.lua.eval("R.asked") is True and s.lua.eval("R.ask") is None and d["title"] == "Time signature at bar 2" and s.lua.eval("MOCK.ST.said") is None and undone(s) == [], (d, undone(s)))
typed(s, "7/7")
s.keys(13)
d = dialog(s)
check("...typed wrong: said in it, opened again with what was typed, nothing done", d and d["error"] and d["fields"][0]["text"] == "7/7" and undone(s) == [], (d, undone(s)))
typed(s, "3/4")
s.keys(13)
check("...set right: done, closed", undone(s) == ["time signature 3/4"] and dialog(s) is None, (undone(s), dialog(s)))
s.idle(1)
bars = s.lua.eval("#MOCK.ST.layout.measures")
check("...the score read again with it: five bars, not four", bars == 5, bars)

# opened with the button down: its release, or holding it, isn't a press in it
s.idle(2)
s.lua.execute('MOCK.PV.act("page_setup")')
s.idle(2)
ok = next(h for h in dialog(s)["hits"] if h["id"] == "ok")
s.keys(27)
at = f"gfx.mouse_x, gfx.mouse_y = {ok['x'] + 5}, {ok['y'] + 5}; "
s.frame(at + 'gfx.mouse_cap = 1; MOCK.PV.act("page_setup")')
s.frame()
s.frame("gfx.mouse_cap = 0")
check("opened by a press where its OK is: the press isn't one on it", dialog(s) is not None and undone(s) == ["time signature 3/4"], (dialog(s), undone(s)))
s.frame("gfx.mouse_cap = 1")
held = s.lua.eval("MOCK.ST.dialog_held")
s.frame()
down = s.lua.eval("MOCK.ST.mouse_down")
s.frame("gfx.mouse_cap = 0")
check("...pressed again: closed; the press held gets nothing under it, till it's let go", dialog(s) is None and held is True and down is None and not s.lua.eval("MOCK.ST.dialog_held"),
      (dialog(s), held, down))

# a dialog, then a menu: a marking's text typed, its effect picked
s = session()
s.lua.execute('MOCK.menu_choice = 1; MOCK.PV.act("add_marking", { apply = false })')
typed(s, "sul G")
s.keys(13)
kept = s.lua.eval('MOCK.projext["ScoreEditor/custom_markings"]')
check("typed, then picked in a menu: a marking put in the dictionary", kept == "sul G|none" and dialog(s) is None, (kept, dialog(s)))
s.lua.execute('MOCK.PV.act("add_marking", { apply = false })')
typed(s, "sul G")
s.keys(13)
d = dialog(s)
check("...the same again: said in its dialog", d and d["error"] == "That marking is already in the dictionary.", d)
s.keys(27)

# a question: its yes does what it asks of, by the core; no, or another message in its place: nothing
with tempfile.TemporaryDirectory() as tmp:
    s = session(f"MOCK.resource_path = [[{tmp}]]\n")

    def listing(path):
        names = sorted(f for f in os.listdir(path) if os.path.isfile(os.path.join(path, f))) if os.path.isdir(path) else []
        return s.lua.table(*names)
    s.mock.fs = s.lua.table_from({"mkdir": lambda path: os.makedirs(path, exist_ok=True), "list": listing})
    s.lua.execute('MOCK.PV.setup_open(); MOCK.PV.act("setup_cell", { row = 1, col = "midi" }); MOCK.PV.act("midi_new")')
    typed(s, "Mine")
    s.keys(13)
    path = os.path.join(tmp, "ScoreEditor", "MIDI Profiles", "Mine.json")
    made = os.path.exists(path)
    ASK = 'MOCK.PV.act("midi_delete")'
    s.lua.execute(ASK)
    q = to_py(s.lua.eval("MOCK.ST.said"))
    check("MIDI Setup's profile made from its dialog, then to be deleted: asked, not done yet",
          made and q and q["yes"] == "Delete" and '"Mine"' in q["text"] and os.path.exists(path), (made, q))
    s.keys(27)
    no = os.path.exists(path), s.lua.eval("MOCK.ST.said")
    s.lua.execute(ASK + '; MOCK.PV.say("Another.")')
    s.keys(13)
    other = os.path.exists(path), s.lua.eval("MOCK.ST.said")
    check("...Esc, or another message said in its place: kept", no == (True, None) and other == (True, None), (no, other))
    s.lua.execute(ASK)
    s.keys(13)
    check("...Enter: deleted", not os.path.exists(path) and s.lua.eval("MOCK.ST.said") is None, os.path.exists(path))

print("FAILS:", fails)
sys.exit(1 if fails else 0)
