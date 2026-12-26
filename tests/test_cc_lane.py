"""A MIDI lane showing a controller (the MIDI tab's lane under a staff, its picker set to CC11): its points and the line
through them as the MIDI has them on channel 1; a point dragged up or down, a curve drawn across it, each written to
the MIDI as one step; the Link modes that don't send the score's changes to the MIDI writing nothing; the picker
showing what the lane shows, and changing it.

usage: python tests/test_cc_lane.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
sys.path.insert(0, str(Path(__file__).parent.parent / "tools"))
from luaenv import to_py  # noqa: E402
from test_editing import Session, SCORE_LEFT, frame_ops_e, music_baseline  # noqa: E402

fails = 0


def check(label, ok, detail=""):
    global fails
    fails += not ok
    print(("PASS " if ok else "FAIL ") + label + (f"  ({detail})" if detail and not ok else ""))


Q = 960
CAPTURE = """for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end
  if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end"""
DOT = "\ue1e7"                                                # (a point: the augmentation dot)
sp = 9.0                                                      # (the mock's pixels a space)
per = 4.8 * sp / 127                                          # (pixels a value: the lane's 4.8 spaces of 0 to 127)
# CC11 on channel 1: 40 (held), 100 (towards the next), 60; CC1 and channel 2's CC11 not this lane's
CCS = "{ 0, 11, 40, 0, 0 }, { 1920, 11, 100, 1, 0 }, { 5760, 11, 60, 0, 0 }, { 960, 1, 90, 0, 0 }, { 2880, 11, 5, 0, 1 }"


def session(link=None):
    rows = ", ".join(f"{{ {i * Q}, {(i + 1) * Q}, {72 + 2 * (i % 4)}, false, 90, 0 }}" for i in range(8))
    s = Session(f"""MOCK.setup({{ {{ name = "Flute", items = {{ {{ pos = 0, len = 8, notes = {{ {rows} }}, ccs = {{ {CCS} }} }} }} }} }}, {{ 1 }})
MOCK.ext["ScoreEditor/no_smooth"] = "1" """ + (f'\nMOCK.ext["ScoreEditor/link"] = "{link}"' if link else ""))
    s.idle(3)
    s.lua.execute(CAPTURE)
    s.lua.execute('MOCK.ST.ribbon_tab = "midi"')                  # (the MIDI tab: its pickers shown)
    s.frame('MOCK.PV.act("midi_lane", { staff = 1 })')
    s.idle(2)
    s.frame('MOCK.PV.act("lane_menu", { staff = 1, picked = 6 })')   # (its menu: a heading, Velocity, CC1, CC2, CC7, CC11...)
    s.idle(3)
    return s


def ccs(s, num=11, chan=0):
    """the controller's events on a channel: (ppq, value, shape), in time order"""
    out = to_py(s.lua.eval("MOCK.tracks[1].items[1].ccs")) or []
    return sorted((round(c[0]), c[2], c[3] if len(c) > 3 and c[3] else 0) for c in out if c[1] == num and (c[4] if len(c) > 4 and c[4] else 0) == chan)


def undos(s):
    return [u.replace("Score Editor: ", "") for u in to_py(s.mock.undo) or []]


def setting(s, key="lane"):
    return s.lua.eval(f"(MOCK.tracks[1].ext or {{}})['P_EXT:ScoreEditor.{key}']") or ""


def lane(ops):
    """the lane: its foot (0's line), its points (centre x, y), its line's pieces"""
    ground = [o for o in ops if o["op"] == "rect" and o["x"] > SCORE_LEFT and abs(o["c"][3] - 0.04) < 1e-6 and abs(o["h"] - 6 * sp) < 0.5]
    top = ground[0]["y"]
    foot = top + 6 * sp - 0.6 * sp
    dots = sorted((o["x"] + 0.25 * sp, music_baseline(o)) for o in ops if o["op"] == "text" and o["s"] == DOT and o["x"] > SCORE_LEFT
                  and top <= music_baseline(o) <= top + 6 * sp)
    # (its line's pieces: those sloping drawn as lines, those held as thin rects)
    lines = [o for o in ops if o["op"] == "line" and o["x1"] > SCORE_LEFT and top <= min(o["y1"], o["y2"]) and max(o["y1"], o["y2"]) <= top + 6 * sp]
    lines += [o for o in ops if o["op"] == "rect" and o["x"] > SCORE_LEFT and abs(o["c"][3] - 0.7) < 0.01 and top <= o["y"] <= top + 6 * sp]
    return foot, dots, lines


s = session()
check("the picker: CC11 shown in the lane, kept by its track", setting(s) == "cc:11", setting(s))
foot, dots, lines = lane(frame_ops_e(s))
check("its points: channel 1's CC11, none of another controller's or channel's", len(dots) == 3, dots)
check("...each at its value", [round((foot - d[1]) / per) for d in dots] == [40, 100, 60], [round((foot - d[1]) / per, 1) for d in dots])
check("...a line through them: held, then towards the next, then held to the end", len(lines) >= 4, len(lines))
said = [o["s"] for o in frame_ops_e(s) if o["op"] == "text" and o["x"] < SCORE_LEFT + 200 and "CC11" in o["s"]]
check("its picker says what it shows", said == ["CC11"], said)

# a point dragged up: its value, written to the MIDI as one step, its place and shape as they were
x, y = dots[1]
n = len(undos(s))
ops = s.drag((x, y), (x, y - 20 * per), record=True)
said = [o["s"] for o in ops if o["op"] == "text" and o["s"].startswith("CC11 ")]
check("dragging a point: its value by the mouse", said == ["CC11 120 (+20)"], said)
check("let go: written, the others as they were", ccs(s) == [(0, 40, 0), (1920, 120, 1), (5760, 60, 0)], ccs(s))
check("...in one step", undos(s)[n:] == ["CC11"], undos(s)[n:])
check("...another controller's and channel's untouched", ccs(s, 1) == [(960, 90, 0)] and ccs(s, 11, 1) == [(2880, 5, 0)], (ccs(s, 1), ccs(s, 11, 1)))
foot, dots, lines = lane(frame_ops_e(s))
check("...drawn at its new value", round((foot - dots[1][1]) / per) == 120, dots)

# a curve drawn across the lane, from past the first point to before the last: the points under it in place of those
x1, x2 = dots[0][0] + 12, dots[2][0] - 12
n = len(undos(s))
ops = s.drag((x1, foot - 20 * per), (x2, foot - 110 * per), record=True)
got = ccs(s)
inner = [c for c in got if 0 < c[0] < 5760]
check("a curve drawn: the point under it gone, its own there, rising", (1920, 120, 1) not in got and len(inner) >= 3
      and all(b[1] >= a[1] for a, b in zip(inner, inner[1:])) and abs(inner[0][1] - 20) <= 3 and abs(inner[-1][1] - 110) <= 3, got)
check("...towards each next, its last held", all(c[2] == 1 for c in inner[:-1]) and inner[-1][2] == 0, inner)
check("...the points outside it as they were", got[0] == (0, 40, 0) and got[-1] == (5760, 60, 0), got)
check("...in one step", undos(s)[n:] == ["CC11"], undos(s)[n:])
redrawn = [o for o in ops if o["op"] == "rect" and o["c"] == [1.0, 1.0, 1.0, 1.0] and abs(o["h"] - 56) < 0.5]
check("drawing: the lane drawn again over itself", len(redrawn) >= 1, len(redrawn))

# a click in it, not dragged: nothing
before = ccs(s)
s.click((x1, foot - 64 * per))
check("a click, not dragged: nothing written", ccs(s) == before, ccs(s))

# closed and opened again: as it was
s.frame('MOCK.PV.act("midi_lane", { staff = 1 })')
s.idle(2)
check("closed: none open, what it showed kept", setting(s) == "" and setting(s, "lane_last") == "cc:11", (setting(s), setting(s, "lane_last")))
s.frame('MOCK.PV.act("midi_lane", { staff = 1 })')
s.idle(2)
check("opened again: CC11", setting(s) == "cc:11", setting(s))

# its picker clicked: its menu, the velocities picked
ops = frame_ops_e(s)
label = [o for o in ops if o["op"] == "text" and o["s"] == "CC11" and o["x"] < SCORE_LEFT + 200][0]
s.lua.execute("MOCK.last_menu = nil; MOCK.menu_choice = 2")
s.click((label["x"] + 4, label["y"] + 4))
menu = s.mock.last_menu or ""
check("its picker's menu: the velocities, the named controllers, CC11 ticked", "Velocity" in menu and "!CC11 Expression" in menu and "CC1 Modulation" in menu, menu)
check("...Velocity picked: the lane shows them", setting(s) == "velocity", setting(s))

# Link Pull: nothing written, it says why
u = session("pull")
foot, dots, _ = lane(frame_ops_e(u))
x, y = dots[1]
u.drag((x, y), (x, y - 20 * per))
u.drag((dots[0][0] + 12, foot - 20 * per), (dots[2][0] - 12, foot - 110 * per))
check("Link Pull: nothing written by a point dragged or a curve", ccs(u) == [(0, 40, 0), (1920, 100, 1), (5760, 60, 0)], ccs(u))
shown = [o["s"] for o in frame_ops_e(u) if o["op"] == "text" and "Link is Pull" in o["s"]]
check("...and it says why", len(shown) == 1, shown)

print("FAILS:", fails)
sys.exit(1 if fails else 0)
