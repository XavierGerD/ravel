"""What's shown over the score (core/score_core/src/above.rs, ScoreCore_Overlays: docs/HOSTS.md phase 7
step 4) in the editor: in the view's overlay, sent when it changes; the toolbar and the palette in it; which comes over which; its buttons under the mouse.

usage: python tests/test_above.py"""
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
SAY = "require('score.editor').say({ op = 'notice', text = 'Noticed.', s = 60 })"


def started(more=""):
    s = Session(SETUP + 'MOCK.ext["ScoreEditor/page"] = "1"\nMOCK.ext["ScoreEditor/port_view_dialogs"] = "1"\nMOCK.native_view()\n' + more)
    s.idle(4)
    s.lua.execute(CAPTURE)
    return s


def overlay(s, part):
    """the texts (Arial) drawn in the overlay's part (W: the window's; P: a page's)"""
    out, at = [], "P"
    for line in str(s.lua.eval("MOCK.nv.overlay") or "").splitlines():
        w = line.split()
        if w and w[0] in ("P", "W"):
            at = w[0]
        elif w and w[0] == "T" and w[1] == "Arial" and at == part:
            out.append(bytes.fromhex(w[-1]).decode("utf-8"))
    return out


def order(texts, *wanted):
    """whether these texts are drawn, one over the other in this order"""
    at = [next((i for i, t in enumerate(texts) if t.startswith(w)), None) for w in wanted]
    return None not in at and at == sorted(at)


def buttons(s):
    return [b["id"] for b in to_py(s.lua.eval("require('score.editor').say({ op = 'buttons' }).buttons")) or []]


# 1. The notice, Instrument Setup over it, a message over that, the dialog last, the toolbar over them all
s = started()
got = overlay(s, "W")
raw = str(s.lua.eval("MOCK.nv.overlay")).split("W\n")[-1]
last = raw[raw.rindex("\nK "):]
check("the palette first, kept to its place, the toolbar last, kept to its own", raw.startswith("K 0.000 94.000 80.000 ")
      and last.startswith("\nK 0.000 0.000 1100.000 94.000\n") and last.endswith("U\n") and {"Zoom out", "Score", "Layout"} <= set(got), (raw[:80], last[:80], got[-5:]))
s.lua.execute(SAY)
s.idle(2)
got = overlay(s, "W")
check("a notice, then the zoom box, in the view's overlay", order(got, "Noticed.", "Zoom: ") and not buttons(s), got)
s.lua.execute("MOCK.PV.setup_open()")
s.idle(2)
s.lua.execute("MOCK.PV.input('A dialog', { { 'Value', 'typed' } }, function() end); MOCK.PV.say('Said.')")
s.idle(2)
got = overlay(s, "W")
check("Instrument Setup over the notices, a message over it (the notice gone), the dialog over it",
      order(got, "Zoom: ", "Instrument Setup", "Said.", "A dialog", "typed", "Zoom out") and "Noticed." not in got, got)
check("...the message's OK where it's drawn, for the mouse", buttons(s) == ["said_ok"], buttons(s))
b = to_py(s.lua.eval("require('score.editor').say({ op = 'buttons' }).buttons"))[0]
s.lua.execute("require('score.editor').dialog({ op = 'close' })")
s.click((b["x"] + b["w"] / 2, b["y"] + b["h"] / 2))
check("...clicked over Instrument Setup: the message gone, its button with it, Instrument Setup still open",
      s.lua.eval("MOCK.ST.said == nil and MOCK.ST.setup ~= nil") and buttons(s) == [] and "Said." not in overlay(s, "W"), (buttons(s), overlay(s, "W")[-4:]))
s.keys(27)
n = s.lua.eval("MOCK.nv.calls.SetOverlay")
s.frame("gfx.w = gfx.w")
s.idle(4)
check("nothing new to draw: the overlay not sent again", s.lua.eval("MOCK.nv.calls.SetOverlay") == n, n)

# 2. No score: the message on white paper over the whole window, the toolbar over it, no palette
s = Session('MOCK.setup({}, {}); MOCK.native_view()\n')
s.idle(4)
raw, got = str(s.lua.eval("MOCK.nv.overlay")), overlay(s, "W")
size = "%.3f %.3f" % (s.lua.eval("gfx.w"), s.lua.eval("gfx.h"))
check("no score: the message on the window's paper, the toolbar over it", raw.startswith("W\nC 1.000 1.000 1.000 1.000\nR 0.000 0.000 " + size)
      and order(got, "No instrument tracks", "View", "Zoom out") and "K 0.000 94.000" not in raw, (raw[:90], got[:3]))

print("ALL OK" if not fails else f"{fails} FAILED")
sys.exit(1 if fails else 0)
