"""A selected bar transposed (Ctrl+Up: an octave): its notes move up on their staff, the staves and
their barlines stay where they are. The staves were spaced from their notes' ink on every layout,
so the notes kept their place on the page and the staff (its barlines, every staff below it) moved
down under them instead. Scroll view and page view (gfx), and the page view on the native view
(with SCORE_CORE=1, the native core's layout). (The scroll view's first staff still makes room over
the score for notes rising past its top, grow_top: there the second staff's bar is transposed.)"""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from test_editing import Session, UP, SCORE_LEFT, check  # noqa: E402
import test_editing  # noqa: E402
from luaenv import to_py  # noqa: E402

SETUP = """
local Q = 960
local function line(ps) local o = {} for i, p in ipairs(ps) do o[#o + 1] = { (i - 1) * Q, i * Q, p, false } end return o end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 8, notes = line({ 72, 74, 76, 77, 79, 81, 83, 84 }), ccs = {} } } },
             { name = "Oboe", items = { { pos = 0, len = 8, notes = line({ 65, 67, 69, 70, 72, 74, 76, 77 }), ccs = {} } } } }, { 1, 2 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
CAPTURE = '''for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end
 if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end'''
# the staves' tops and each note's notehead (its top, layout units), by staff and tick
PLACES = '''(function()
  local Q = require("score_query")
  local lay = MOCK.ST.layout
  local o = { tops = {}, heads = {} }
  for i, s in ipairs(lay.staves) do o.tops[i] = s.top end
  for _, h in ipairs(Q.notes(lay, { ids = true })) do o.heads[#o.heads + 1] = { h.staff, h.ev.tick, h.y1 } end
  return o end)()'''


def pitches(s, t):
    return list(to_py(s.lua.eval(f"""(function() local o = {{}}
        for _, it in ipairs(MOCK.tracks[{t}].items) do for _, n in ipairs(it.notes) do o[#o + 1] = n[3] end end
        return o end)()""")))


def barlines(s):
    """the drawn barlines, gfx only (scroll view: on the screen; page view: on the page's bitmap):
    thin rects at least a staff tall (the stems before the transposition, 3.5 spaces, aren't); a
    staff space from the staff lines drawn (wide, flat rects)"""
    s.idle()
    s.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
    ops = [o for o in to_py(s.mock.ops) or [] if o["op"] == "rect" and o["x"] > SCORE_LEFT and o["y"] > 94
           and max(o["c"][:3]) < 0.1]   # (under the toolbar; black: not a scrollbar's thumb)
    ys = sorted({round(o["y"], 2) for o in ops if o.get("w", 0) > 100 and o.get("h", 9) < 2})
    space = min(b - a for a, b in zip(ys, ys[1:]) if b - a > 1)
    return {(round(o["x"], 1), round(o["y"], 1), round(o["h"], 1)) for o in ops
            if o.get("w", 9) < 3 and o.get("h", 0) >= 4 * space - 1}


ORIGINAL = {1: [72, 74, 76, 77, 79, 81, 83, 84], 2: [65, 67, 69, 70, 72, 74, 76, 77]}


def run(label, extra, native=False, staff=1):
    s = Session(SETUP + extra + ("MOCK.native_view()\n" if native else ""))
    s.idle()
    s.lua.execute(CAPTURE)
    s.lua.execute(f'''local st, PV = MOCK.ST, MOCK.PV
      local lay = st.layout; local m = lay.measures[1]
      MOCK.mx, MOCK.my = require("score_where").screen_of(m.x + m.w * 0.6, lay.staves[{staff}].top + 2)''')
    s.click((s.lua.eval("MOCK.mx"), s.lua.eval("MOCK.my")))      # bar 1 of that staff selected
    core = bool(s.lua.eval("MOCK.ST.layout.core == true"))
    before = to_py(s.lua.eval(PLACES))
    bars0 = None if native else barlines(s)
    s.keys(UP, cap=4)                                               # Ctrl+Up: an octave
    s.keys(UP, cap=4)                                               # and another
    after = to_py(s.lua.eval(PLACES))
    bars1 = None if native else barlines(s)
    got = {t: pitches(s, t) for t in (1, 2)}
    want = {t: [p + 24 if t == staff and k < 4 else p for k, p in enumerate(ps)] for t, ps in ORIGINAL.items()}
    moved = {(h[0], h[1]): h[2] for h in after["heads"]}
    dy = {(h[0], h[1]): round(h[2] - moved[(h[0], h[1])], 2) for h in before["heads"]}
    rel = [v for (si, tick), v in dy.items() if si == staff and tick < 3840]
    still = [v for (si, tick), v in dy.items() if not (si == staff and tick < 3840)]
    check(f"{label}{' (native core)' if core else ''}: bar 1 of staff {staff} transposed up two octaves: its pitches "
          "24 higher, the staves where they were, its noteheads 14 steps (7 spaces) higher on the staff, the others "
          "unmoved" + ("" if native else ", the barlines unmoved"),
          got == want and after["tops"] == before["tops"] and rel == [7.0] * 4 and all(v == 0 for v in still)
          and (native or (len(bars0) >= 2 and bars0 <= bars1)),
          (got[staff], before["tops"], after["tops"], rel, still, native or (len(bars0), sorted(bars0 - bars1))))


run("scroll view", "", staff=2)
run("page view", 'MOCK.ext["ScoreEditor/page"] = "1"\n')
run("page view", 'MOCK.ext["ScoreEditor/page"] = "1"\n', staff=2)
run("page view, native view", 'MOCK.ext["ScoreEditor/page"] = "1"\n', native=True)
run("page view, native view", 'MOCK.ext["ScoreEditor/page"] = "1"\n', native=True, staff=2)
if os.environ.get("SCORE_CORE") == "0":
    print("(SCORE_CORE=1 to check the native core's layout too)")
print("FAILS:", test_editing.fails)
