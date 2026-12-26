"""A MIDI lane's velocities dragged (the MIDI tab's lane under a staff): a bar taken hold of picks its note, as its
head would; dragged up or down, the selected notes' bars follow it with their value by the mouse; let go, their
velocities are written to the MIDI as one step, undone as one, the score laid out where it was.

usage: python tests/test_velocity_lane.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
sys.path.insert(0, str(Path(__file__).parent.parent / "tools"))
from luaenv import to_py  # noqa: E402
from test_editing import Session, SCORE_LEFT, frame_ops_e  # noqa: E402

fails = 0


def check(label, ok, detail=""):
    global fails
    fails += not ok
    print(("PASS " if ok else "FAIL ") + label + (f"  ({detail})" if detail and not ok else ""))


Q = 960
CAPTURE = """for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end
  if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end"""


def session(vels):
    rows = ", ".join(f"{{ {i * Q}, {(i + 1) * Q}, {72 + 2 * i}, false, {v}, 0 }}" for i, v in enumerate(vels))
    s = Session(f"""MOCK.setup({{ {{ name = "Flute", items = {{ {{ pos = 0, len = 8, notes = {{ {rows} }}, ccs = {{}} }} }} }} }}, {{ 1 }})
MOCK.ext["ScoreEditor/no_smooth"] = "1" """)
    s.idle(3)
    s.lua.execute(CAPTURE)
    return s


def vels(s):
    """the notes' velocities, in time order"""
    return [n[1] for n in sorted((n[0], n[4]) for n in to_py(s.lua.eval("MOCK.tracks[1].items[1].notes")))]


def selected(s):
    return [bool(n[1]) for n in sorted((n[0], n[3]) for n in to_py(s.lua.eval("MOCK.tracks[1].items[1].notes")))]


def undos(s):
    return [u.replace("Score Editor: ", "") for u in to_py(s.mock.undo) or []]


def caps(ops):
    """the lane's velocity bars' caps, left to right: (centre x, top y), from what's drawn"""
    bars = [o for o in ops if o["op"] == "rect" and o["x"] > SCORE_LEFT and abs(o["c"][3] - 0.6) < 1e-6 and o["w"] < 8]
    return sorted((o["x"] + o["w"] / 2, o["y"]) for o in bars)


def over_lane(ops):
    """the lane as drawn again over the score while it's edited (after the page put over it): its bars (centre x, top
    y), whether each is in the accent, its heads' radii; none: not drawn again"""
    cover = [i for i, o in enumerate(ops) if o["op"] == "rect" and o["x"] > SCORE_LEFT and o["c"] == [1.0, 1.0, 1.0, 1.0] and abs(o["h"] - 56) < 0.5]   # (6 spaces and a pixel each side)
    if not cover:
        return None
    after = ops[cover[0]:]
    stems = [o for o in after if o["op"] == "rect" and abs(o["c"][3] - 0.6) < 1e-6 and o["w"] < 8]
    accent = lambda c: c[2] > c[0] + 0.1                     # (the accent's purple)
    return ([(o["x"] + o["w"] / 2, o["y"]) for o in stems], [accent(o["c"]) for o in stems],
            [o["r"] for o in after if o["op"] == "circle"][:len(stems)])


s = session([40, 80, 120, 100])
heads = s.heads()
s.frame('MOCK.PV.act("midi_lane", { staff = 1 })')
s.idle(3)
bars = caps(frame_ops_e(s))
check("a lane: a bar under each head", len(bars) == 4 and all(abs(b[0] - h[0]) < 1.0 for b, h in zip(bars, heads)), (bars, heads))
check("...opening it moved no note", s.heads() == heads)
foot = max(b[1] for b in bars) + 40 / 127 * 4.8 * 9           # (0's line: the softest bar's foot)
sp = 9.0                                                      # (the mock's pixels a space)
per = 4.8 * sp / 127                                          # (pixels a velocity)

# a bar taken hold of: its note picked
s.click((bars[1][0], bars[1][1] + 4))
check("a bar clicked: its note picked, alone", selected(s) == [False, True, False, False], selected(s))
check("...nothing written", vels(s) == [40, 80, 120, 100] and undos(s) == ["layout"], (vels(s), undos(s)))   # (the lane opened)

# dragged up: its velocity, as much as the mouse went, written in one step
x, y = bars[1][0], bars[1][1] + 4
ops = s.drag((x, y), (x, y - 30 * per), record=True)
said = [o["s"] for o in ops if o["op"] == "text" and o["s"].startswith("Velocity")]
check("dragging: its value by the mouse", said == ["Velocity 110 (+30)"], said)
redrawn = over_lane(ops)
check("...the lane drawn again over itself, its bars at their new heights, none where it was",
      redrawn is not None and [round(b[1] - (foot - v * per)) for b, v in zip(redrawn[0], [40, 110, 120, 100])] == [0] * 4, redrawn)
check("...the bar dragged in the accent, the others as they were", redrawn is not None and redrawn[1] == [False, True, False, False], redrawn)
check("...each bar's head round, as wide as 0.7 of a space", redrawn is not None and len(redrawn[2]) == 4 and all(abs(r - 0.35 * sp) < 0.01 for r in redrawn[2]), redrawn)
check("let go: its velocity written, the others as they were", vels(s) == [40, 110, 120, 100], vels(s))
check("...in one step (REAPER's undo takes it back whole: the mock's keeps no notes)", undos(s) == ["layout", "note velocity"], undos(s))
check("...the score where it was", s.heads() == heads)
after = caps(frame_ops_e(s))
check("...its bar drawn at its new height", abs(after[1][1] - (foot - 110 * per)) < 1.5 and [a[0] for a in after] == [b[0] for b in bars], (after, foot))

# the notes selected, dragged by one's bar: each by as much, kept from 1 to 127
s.click(heads[0])
s.click(heads[2], cap=5)
check("two notes selected", selected(s) == [True, False, True, False], selected(s))
bars = caps(frame_ops_e(s))
x, y = bars[2][0], bars[2][1] + 4
s.drag((x, y), (x, y + 50 * per))
check("dragged down by one: both down by as much, kept from 1; the others as they were", vels(s) == [1, 110, 70, 100], vels(s))
check("...one step", undos(s)[-1] == "note velocity" and undos(s).count("note velocity") == 2, undos(s))
bars = caps(frame_ops_e(s))
x, y = bars[2][0], bars[2][1] + 4
s.drag((x, y), (x, y - 200 * per))
check("dragged up past the top: each kept at 127", vels(s) == [127, 110, 127, 100], vels(s))

# a curve drawn across the lane, pressed where it has no bar: each note under it given its velocity there, in one step
s.click(heads[1])
bars = caps(frame_ops_e(s))
x1, x2 = bars[0][0] - 6, bars[3][0] + 6                      # (from before the first bar to past the last)
y1, y2 = foot - 20 * per, foot - 120 * per
n = len(undos(s))
ops = s.drag((x1, y1), (x2, y2), record=True)
want = [round(20 + 100 * (b[0] - x1) / (x2 - x1)) for b in bars]
check("a curve drawn: each note's velocity the curve's at its bar", all(abs(v - w) <= 1 for v, w in zip(vels(s), want)), (vels(s), want))
check("...in one step", undos(s)[n:] == ["note velocity"], undos(s)[n:])
check("...the selection as it was", selected(s) == [False, True, False, False], selected(s))
redrawn = over_lane(ops)
lines = [o for o in ops if o["op"] == "line" and o["x1"] >= x1 - 1 and o["x2"] <= x2 + 1 and min(o["y1"], o["y2"]) >= y2 - 1 and max(o["y1"], o["y2"]) <= y1 + 1]
check("drawing: the curve drawn, the bars under it at its heights, in the accent", redrawn is not None and lines and redrawn[1][:3] == [True] * 3, (redrawn, len(lines)))
said = [o["s"] for o in ops if o["op"] == "text" and o["s"].startswith("Velocity")]
check("...the velocity at the mouse by it", len(said) == 1 and abs(int(said[0].split()[1]) - 120) <= 1, said)
before = vels(s)
s.click((x1, foot - 64 * per))
check("a click in the lane, not dragged: nothing written", vels(s) == before and len(undos(s)) == n + 1, (vels(s), undos(s)))

# the Link modes that don't send the score's changes to the MIDI (Pull, Off): the lane's bars pick their notes, nothing
# is dragged or drawn, and it says why
for mode in ["pull", "off"]:
    u = session([40, 80, 120, 100])
    u.lua.execute(f'MOCK.ext["ScoreEditor/link"] = "{mode}"')
    u.frame('MOCK.PV.act("midi_lane", { staff = 1 })')
    u.idle(3)
    ub = caps(frame_ops_e(u))
    u.drag((ub[1][0], ub[1][1] + 4), (ub[1][0], ub[1][1] - 30 * per))
    u.drag((x1, y1), (x2, y2))
    check(f"Link {mode}: nothing written by a drag or a curve", vels(u) == [40, 80, 120, 100] and "note velocity" not in undos(u), (vels(u), undos(u)))
    check(f"...the bar's note picked", selected(u) == [False, True, False, False], selected(u))
    shown = [o["s"] for o in frame_ops_e(u) if o["op"] == "text" and "Link is" in o["s"]]
    check(f"...and it says why", any(mode.capitalize() in t for t in shown), shown)

# a line folded (an empty staff hidden under the lane's, another under it): the lane drawn again where the score has
# it, moved with its staff, once
rows = ", ".join(f"{{ {i * Q}, {(i + 1) * Q}, {72 + 2 * i}, false, {v}, 0 }}" for i, v in enumerate([40, 80, 120, 100]))
f = Session(f"""MOCK.setup({{ {{ name = "Flute", items = {{ {{ pos = 0, len = 8, notes = {{ {rows} }}, ccs = {{}} }} }} }},
  {{ name = "Oboe", items = {{ {{ pos = 0, len = 8, notes = {{}}, ccs = {{}} }} }} }},
  {{ name = "Cello", items = {{ {{ pos = 0, len = 8, notes = {{ {{ 0, 3840, 48, false, 90, 0 }} }}, ccs = {{}} }} }} }} }}, {{ 1 }})
MOCK.ext["ScoreEditor/no_smooth"] = "1"
MOCK.projext["ScoreEditor/hide_staves"] = "0:{{guid-2}}:0" """)
f.idle(3)
f.lua.execute(CAPTURE)
f.frame('MOCK.PV.act("midi_lane", { staff = 1 })')
f.idle(3)
fb = caps(frame_ops_e(f))
x, y = fb[1][0], fb[1][1] + 4
f.click((x, y))
ops = f.drag((x, y), (x, y - 30 * per), record=True)
redrawn = over_lane(ops)
check("folded: the lane drawn again once, each bar but the dragged one where the score has it",
      redrawn is not None and len(redrawn[0]) == 4 and all(abs(a[0] - b[0]) < 0.01 and abs(a[1] - b[1]) < 0.01 for k, (a, b) in enumerate(zip(redrawn[0], fb)) if k != 1),
      (redrawn and redrawn[0], fb))
covers = [o for o in ops if o["op"] == "rect" and o["c"] == [1.0, 1.0, 1.0, 1.0] and abs(o["h"] - 56) < 0.5]
foot_f = max(st["y"] + st["h"] for st in ops if st["op"] == "rect" and abs(st["c"][3] - 0.6) < 1e-6 and st["w"] < 8 and st["x"] > SCORE_LEFT)
check("...its ground where the score's is", covers and all(abs(c["y"] + 1 + 6 * sp - 0.6 * sp - foot_f) < 0.6 for c in covers), ([c["y"] for c in covers], foot_f))
check("...written", [n[1] for n in sorted((n[0], n[4]) for n in to_py(f.lua.eval("MOCK.tracks[1].items[1].notes")))] == [40, 110, 120, 100])

# a section's barlines through the lane (a violin and a viola in a folder, the lane under the violin): still drawn
# while it's edited, over the page put on it
g = Session(f"""MOCK.setup({{ {{ name = "Strings" }},
  {{ name = "Violin", parent = 1, items = {{ {{ pos = 0, len = 8, notes = {{ {rows} }}, ccs = {{}} }} }} }},
  {{ name = "Viola", parent = 1, items = {{ {{ pos = 0, len = 8, notes = {{ {{ 0, 3840, 60, false, 90, 0 }} }}, ccs = {{}} }} }} }} }}, {{ 1 }})
MOCK.ext["ScoreEditor/no_smooth"] = "1" """)
g.idle(3)
g.lua.execute(CAPTURE)
g.frame('MOCK.PV.act("midi_lane", { staff = 1 })')
g.idle(3)
gops = frame_ops_e(g)
gb = caps(gops)
cover_y = [o for o in gops if o["op"] == "rect" and abs(o["c"][3] - 0.04) < 1e-6 and abs(o["h"] - 6 * sp) < 0.5][0]["y"]
lines = sorted({round(o["x"], 2) for o in gops if o["op"] == "rect" and o["x"] > SCORE_LEFT and o["w"] < 6 and o["c"][3] == 1.0
                and o["y"] < cover_y and o["y"] + o["h"] > cover_y + 6 * sp})
x, y = gb[1][0], gb[1][1] + 4
g.click((x, y))
ops = g.drag((x, y), (x, y - 30 * per), record=True)
cover = [i for i, o in enumerate(ops) if o["op"] == "rect" and o["c"] == [1.0, 1.0, 1.0, 1.0] and abs(o["h"] - 56) < 0.5]
over = sorted({round(o["x"], 2) for o in ops[cover[0]:] if o["op"] == "rect" and o["c"][3] == 1.0 and o["w"] < 6 and abs(o["h"] - 56) < 0.5}) if cover else []
check("a section: its barlines through the lane", len(lines) >= 2, lines)
spans = [(o["x"], o["x"] + o["w"]) for o in ops[cover[0]:] if o["op"] == "rect" and o["c"] == [1.0, 1.0, 1.0, 1.0] and abs(o["h"] - 56) < 0.5] if cover else []
under = [x for x in lines if any(a - 0.01 <= x <= b for a, b in spans)]   # (the line's own barline is left of it)
check("...still drawn there while it's edited, where they are", len(under) >= 2 and over == under, (over, under))

# no lane: the same place is the score's
t = session([40, 80, 120, 100])
t.click((bars[1][0], bars[1][1] + 4))
check("no lane: no note picked there", selected(t) == [False] * 4, selected(t))

print("FAILS:", fails)
sys.exit(1 if fails else 0)
