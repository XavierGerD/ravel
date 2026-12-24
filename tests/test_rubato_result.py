"""A recorded rubato's result (ROADMAP 34): made closer to the playing or smoother from its banner, its tempo's curve
drawn over the bars, the notes given the recording's fine timing and velocities, the score as written.

usage: python tests/test_rubato_result.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
sys.path.insert(0, str(Path(__file__).parent.parent / "tools"))
from luaenv import to_py  # noqa: E402
from test_editing import Session, frame_ops_e  # noqa: E402

fails = 0


def check(label, ok, detail=""):
    global fails
    fails += not ok
    print(("PASS " if ok else "FAIL ") + label + (f"  ({detail})" if detail and not ok else ""))


# two bars of eighths (the last one has none after it to be late against), played on a spare track: every other beat rushed, the off-beats 15 ms late, louder and louder
PITCHES = [72, 74, 76, 77, 79, 81, 83, 84] * 2
t, played = 0.0, []
for beat in range(8):
    lasts = 0.5 if beat % 2 else 0.65
    for k, at in enumerate((t, t + lasts / 2 + 0.015)):
        i = 2 * beat + k
        played.append((round(at * 1920), PITCHES[i], 40 + 4 * i))
    t += lasts
notes = ", ".join(f"{{ {k * 480}, {(k + 1) * 480}, {p}, false, 100, 0 }}" for k, p in enumerate(PITCHES))
take = ", ".join(f"{{ {a}, {a + 200}, {p}, false, {v}, 0 }}" for a, p, v in played)
s = Session(f"""MOCK.setup({{ {{ name = "Flute", items = {{ {{ pos = 0, len = 8, notes = {{ {notes} }}, ccs = {{}} }} }} }},
             {{ name = "Take", items = {{ {{ pos = 0, len = 8, notes = {{ {take} }}, ccs = {{}} }} }} }} }}, {{ 1 }})
MOCK.selected_items = {{ MOCK.tracks[2].items[1] }}
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1" """)
s.idle(3)
s.lua.execute("""for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end
  if n == "PV" then MOCK.PV = v elseif n == "st" then MOCK.ST = v end end""")


def act(name, facts="{}"):
    n = len(to_py(s.mock.undo) or [])
    s.frame(f'MOCK.PV.act("{name}", {facts})')
    s.idle(2)
    return [u.replace("Score Editor: ", "") for u in (to_py(s.mock.undo) or [])[n:]]


def qpm(beat):
    return s.lua.eval(f"60 / (reaper.TimeMap2_QNToTime(0, {beat + 1}) - reaper.TimeMap2_QNToTime(0, {beat}))")


def spread():
    all_ = [qpm(b) for b in range(8)]
    return max(all_) / min(all_)


def flute():
    n = to_py(s.lua.eval("MOCK.tracks[1].items[1].notes"))
    return [(x[0] if isinstance(x, (list, tuple)) else x[1], x[4] if isinstance(x, (list, tuple)) else x[5]) for x in (n.values() if isinstance(n, dict) else n)]


def curve():
    """the tempi written beside the curve"""
    return [o["s"] for o in frame_ops_e(s) if o["op"] == "text" and o["s"].isdigit() and 60 <= int(o["s"]) <= 200]


was = flute()
heads = len(s.heads())
got = act("rubato_take", "{ q1 = 0, q2 = 8 }")
first = spread()
check("the take's tempo written, the result shown", got == ["recorded rubato"] and first > 1.1, (got, first))
lo, hi = min(qpm(b) for b in range(8)), max(qpm(b) for b in range(8))
check("its curve over the bars: its slowest and fastest beats", {f"{lo:.0f}", f"{hi:.0f}"} <= set(curve()), (lo, hi, curve()))
got = act("rubato_smooth", "{ by = -1 }")
closest = spread()
check("closer: every beat as it was played", got == ["recorded rubato"] and abs(closest - 1.3) < 0.02, (got, closest))
check("...no closer than that", act("rubato_smooth", "{ by = -1 }") == [])
smooth = []
for _ in range(4):
    act("rubato_smooth", "{ by = 1 }")
    smooth.append(spread())
check("smoother, a step at a time", closest > smooth[0] > smooth[1] > smooth[2] > smooth[3] and smooth[3] < 1.06, smooth)
whole = s.lua.eval("reaper.TimeMap2_QNToTime(0, 8)")
check("...as long as it was played", abs(whole - t) < 0.04, (whole, t))
check("the notes still where they were", flute() == was, flute()[:4])

for _ in range(3):
    act("rubato_smooth", "{ by = -1 }")
got = act("rubato_timing")
now = flute()
late = [b[0] - a[0] for a, b in zip(was, now)]
check("their timing taken: one step, the off-beats late, the beats on time", got == ["recorded timing"] and max(late[::2]) <= 1 and all(15 < x < 45 for x in late[1:-1:2]), (got, late))
check("...and their velocities", [n[1] for n in now] == [40 + 4 * i for i in range(16)], [n[1] for n in now])
check("...the score as written", len(s.heads()) == heads)
got = act("rubato_smooth", "{ by = 1 }")
check("smoother after it: one step, the timing kept with it", got == ["recorded rubato"] and all(x > 5 for x in [b[0] - a[0] for a, b in zip(was, flute())][1:-1:2]), (got, flute()[:4]))
s.keys(26)
s.idle(2)
check("undone: as it was before", flute() == now, flute()[:4])
s.lua.execute("MOCK.key = 27")
s.keys(27)
s.idle(2)
check("kept (Esc): no curve", not curve(), curve())
print("FAILS:", fails)
sys.exit(fails > 0)
