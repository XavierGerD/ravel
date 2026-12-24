"""Dynamics and hairpins anywhere along a note (core/score_core/src/mark_acts.rs, on
edits/dynamics.rs's dynamic_at and hairpin_at): at a place or over a span chosen in a staff's
dynamics row, not on the selected notes. A dynamic on a note's start goes a tick
before it (as set_dynamic writes it), inside a held note (a beat of it, a tied note's later piece) at
the tick itself; a hairpin from one tick to another ramps from the level there to the dynamic written
at its end (else one marking on, implied). The swell on one whole note: pp, crescendo to mf on beat
3, diminuendo back to pp on the next bar, written dynamics first or hairpins first; a dynamic written
inside a hairpin's ramp becomes its goal; a dynamic on a hairpin's start keeps it (its implied ends
moved the way they went); a held note's later piece; the other hand mirrored; a text hairpin. Then the row itself: a click
in a staff's dynamics row picks a beat (query.rs's dyn_spot), a drag along it a span, Ctrl+E a
dynamic there, H / Shift+H a hairpin over it; the score drawn after (three markings, two wedges).
Skipped when the core's library isn't built.

usage: python tests/test_dynamics_at_core.py"""
import locale
import os
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
from luaenv import BUILD, CRATE, DLL, to_py  # noqa: E402

fails = 0


def check(name, ok, detail=""):
    global fails
    print(("PASS " if ok else "FAIL ") + name + ("" if ok else f"  ({detail})"))
    if not ok:
        fails += 1


locale.setlocale(locale.LC_CTYPE, "C")          # (Lua as REAPER runs it)

if not DLL.exists():
    print(f"SKIP: no {DLL} (cargo {' '.join(BUILD)} in {CRATE.relative_to(ROOT).as_posix()})")
    sys.exit(0)

os.environ["SCORE_CORE"] = "1"                     # (the layout the edits are read against: the core's)
import test_editing  # noqa: E402
from test_editing import Session  # noqa: E402

CAPTURE = '''for i = 1, 255 do
 local n, v = debug.getupvalue(MOCK.deferred, i)
 if not n then break end
 if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end
end'''
WHOLE2 = "{ { 0, 3840, 60 }, { 3840, 7680, 62 } }"


def score(notes, hands=False):
    """a violin's notes in the editor, or a piano's two hands (a folder of tracks) with these each"""
    items = "items = { { pos = 0, len = 4, notes = %s, ccs = {} } }" % notes
    tracks = ('{ name = "Piano" }, { name = "R.H.", parent = 1, %s }, { name = "L.H.", parent = 1, %s }' % (items, items) if hands
              else '{ name = "Violin", %s }' % items)
    s = Session('MOCK.setup({ %s }, {}); MOCK.ext["ScoreEditor/no_smooth"] = "1"' % tracks)
    s.idle(3)
    s.lua.execute(CAPTURE)
    return s


def dynamic(s, tick, name):
    """a dynamic at a place of staff 1's row; the undo steps made"""
    n = len(to_py(s.mock.undo) or [])
    s.frame(f'MOCK.ST.dyn_span = {{ staff = 1, t1 = {tick}, t2 = {tick}, voice = 1 }}; MOCK.PV.act("dynamic", {{ name = "{name}" }})')
    s.idle()
    return [u.replace("Score Editor: ", "") for u in (to_py(s.mock.undo) or [])[n:]]


def hairpin(s, t1, t2, dir, text="nil"):
    s.frame(f'MOCK.ST.dyn_span = {{ staff = 1, t1 = {t1}, t2 = {t2}, voice = 1 }}; MOCK.PV.act("hairpin", {{ dir = {dir}, text = {text} }})')
    s.idle()


def lane(s, track=1):
    """the dynamics lane (CC11) of a track: (ppq, value, shape)s in time order"""
    return [tuple(int(v) for v in p) for p in (to_py(s.lua.eval(f"""(function() local out = {{}}
        for _, c in ipairs(MOCK.tracks[{track}].items[1].ccs or {{}}) do if c[2] == 11 then out[#out + 1] = {{ c[1], c[3], c[4] or 0 }} end end
        table.sort(out, function(a, b) return a[1] < b[1] end) return out end)()""")) or [])]


# ---- the swell on one whole note: pp, < to mf on beat 3, > back to pp on the next bar ----
SWELL = [(0, 33, 1), (1920, 80, 1), (3839, 33, 0)]

v = score(WHOLE2)
made = dynamic(v, 0, "pp") + dynamic(v, 1920, "mf") + dynamic(v, 3840, "pp")
check("dynamics at a note's start (a tick before it) and on its third beat (the tick itself), an undo step each",
      made == ["dynamic pp", "dynamic mf", "dynamic pp"] and lane(v) == [(0, 33, 0), (1920, 80, 0), (3839, 33, 0)], (made, lane(v)))
hairpin(v, 0, 1920, 1)
hairpin(v, 1920, 3840, -1)
check("then the hairpins: a crescendo into beat 3's mf, a diminuendo from it to the next bar's pp", lane(v) == SWELL, lane(v))

v = score(WHOLE2)
hairpin(v, 0, 1920, 1)
hairpin(v, 1920, 3840, -1)
first = lane(v)
check("hairpins first, no dynamics around: two ramps, their levels implied (no marking shown)",
      [(p, s) for p, _, s in first] == [(0, 1), (1920, 1), (3839, 0)] and first[1][1] > first[0][1]
      and first[2][1] < first[1][1] and all(v not in (16, 33, 49, 64, 80, 96, 112, 127) for _, v, _ in first), first)
dynamic(v, 0, "pp")
check("pp on the crescendo's start: both hairpins kept, their implied ends moved the way they went",
      lane(v) == [(0, 33, 1), (1920, 50, 1), (3839, 34, 0)], lane(v))
dynamic(v, 1920, "mf")
dynamic(v, 3840, "pp")
check("then mf on beat 3 and pp on the next bar: the same swell", lane(v) == SWELL, lane(v))

# ---- a dynamic inside a hairpin's ramp: its goal; a held note's later piece ----
v = score(WHOLE2)
dynamic(v, 0, "pp")
hairpin(v, 0, 3840, 1)
before = lane(v)
dynamic(v, 1920, "mf")
check("a crescendo over the whole note, then mf on beat 3: the crescendo ends there, on mf",
      before == [(0, 33, 1), (3839, 50, 0)] and lane(v) == [(0, 33, 1), (1920, 80, 0)], (before, lane(v)))

v = score("{ { 0, 5760, 60 }, { 5760, 7680, 62 } }")
dynamic(v, 0, "pp")
dynamic(v, 3840, "f")
check("a note tied over the bar line: f on its second piece, at the bar line itself",
      lane(v) == [(0, 33, 0), (3840, 96, 0)], lane(v))
hairpin(v, 3840, 5760, -1)
check("a diminuendo along that piece to the next note: from f, one marking down, implied",
      lane(v) == [(0, 33, 0), (3840, 96, 1), (5759, 81, 0)], lane(v))

v = score("{ { 0, 960, 60 }, { 960, 4800, 62 }, { 4800, 7680, 64 } }")
dynamic(v, 0, "pp")
hairpin(v, 0, 960, 1)
before = lane(v)
dynamic(v, 2880, "f")
check("a crescendo up to a held note, then f inside it: the crescendo runs on to the f",
      before == [(0, 33, 1), (959, 50, 0)] and lane(v) == [(0, 33, 1), (2880, 96, 0)], (before, lane(v)))

# ---- the other hand mirrored; a text hairpin ----
v = score(WHOLE2, hands=True)
dynamic(v, 1920, "mf")
hairpin(v, 1920, 3840, -1)
check("a keyboard's other hand gets the same points", lane(v, 2) == lane(v, 3) and lane(v, 2)[:1] == [(1920, 80, 1)], (lane(v, 2), lane(v, 3)))

v = score(WHOLE2)
dynamic(v, 0, "p")
dynamic(v, 3840, "f")
hairpin(v, 1920, 3840, 1, "true")
pins = v.lua.eval('MOCK.tracks[1].ext["P_EXT:ScoreEditor.pins_text"]')
check("a text crescendo from beat 3: kept as text where it starts, its ramp to the f",
      pins is not None and abs(float(str(pins).split()[0]) - 2.0) < 1e-6 and (1920, 49, 1) in lane(v) and (3839, 96, 0) in lane(v),
      (pins, lane(v)))
steps = len(to_py(v.mock.undo) or [])
hairpin(v, 1920, 1920, 1)
check("a hairpin at a place, no span: nothing written, it says what it needs",
      len(to_py(v.mock.undo) or []) == steps and "needs a span" in (v.lua.eval("MOCK.ST.notice and MOCK.ST.notice.text") or ""), v.lua.eval("MOCK.ST.notice and MOCK.ST.notice.text"))

# ---- the editor's way in: a click or drag in the dynamics row, then Ctrl+E or H ----
SETUP = '''
local Q = 960
local notes = {}
for b = 0, 7 do notes[#notes + 1] = { b * 4 * Q, (b + 1) * 4 * Q, 72, false } end
MOCK.setup({ { name = "Violin", items = { { pos = 0, len = 16, notes = notes, ccs = {} } } } }, {})
MOCK.ext["ScoreEditor/space"] = "5"; MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"
gfx.w, gfx.h = 1400, 1000
MOCK.native_view()
'''
CTRL_E = 5

s = Session(SETUP)
s.idle(4)
s.lua.execute(CAPTURE)
lay_ok = s.lua.eval("MOCK.ST.layout and MOCK.ST.layout.core and true or false")
check("the score laid out by the core (SCORE_CORE=1)", lay_ok is True, lay_ok)


def row_point(sess, tick, below=2.0):
    """the screen point at `tick` in staff 1's dynamics row (layout units under the staff's bottom line)"""
    return tuple(to_py(sess.lua.eval(f'''(function()
      local Q = require("score_query")
      local lay = MOCK.ST.layout
      local x = Q.x_at(lay, {tick})
      local t = lay.staves and lay.staves[1] and lay.staves[1].top or 0
      local sx, sy = require("score_where").screen_of(x, t + 4 + {below})
      return {{ sx, sy }} end)()''')))


def spot(sess, tick, below=2.0):
    return to_py(sess.lua.eval(f'''(function()
      local Q, st = require("score_query"), MOCK.ST
      local lay = st.layout
      local t = lay.staves and lay.staves[1] and lay.staves[1].top or 0
      -- (pressed there and let go: the place chosen)
      st.dyn_span = nil
      require("score.editor").press({{ op = "press", facts = {{ x = 0, y = 0, sx = 0, sy = 0, moved = false, kind = "band", cap = 1 }} }})
      local at = {{ x = Q.x_at(lay, {tick}) + 0.3, y = t + 4 + {below}, staff = 1 }}
      MOCK.PV.act("click_band", at)
      require("score.editor").press({{ op = "release", layout = true, mx = 0, my = 0, x = at.x, y = at.y, staff = 1 }})
      require("score.editor").press({{ op = "end" }})
      local r = st.dyn_span
      st.dyn_span = nil
      return r and {{ r.t1, r.voice }} or false end)()'''))


sp = spot(s, 1920)
check("dyn_spot: a point just right of beat 3 under the staff is beat 3, voice 1", sp == [1920, 1], sp)
sp = spot(s, 1920, below=-2.0)
check("dyn_spot: inside the staff, nothing", sp is False, sp)


def dyn_at(sess, tick, name):
    sess.click(row_point(sess, tick))
    sess.keys(CTRL_E, menu=f"'{name}'", cap=4)


def drawn(sess):
    """the layout's dynamics and hairpins: their ticks"""
    sess.idle()
    out = to_py(sess.lua.eval('''(function() local out = { dyn = {}, pin = {} }
      for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {})) do
        if out[m.kind] then out[m.kind][#out[m.kind] + 1] = m.tick end
      end
      table.sort(out.dyn); table.sort(out.pin)
      return out end)()''')) or {}
    return out.get("dyn") or [], out.get("pin") or []


dyn_at(s, 0, "pp")
dyn_at(s, 1920, "mf")
dyn_at(s, 3840, "pp")
lane_s = [(int(c[0]), int(c[2]), int(c[3])) for c in sorted(s.ccs(11))]
check("clicks in the dynamics row and Ctrl+E: pp, mf on beat 3, pp on the next bar",
      lane_s == [(0, 33, 0), (1920, 80, 0), (3839, 33, 0)], lane_s)


def mark_point(sess, tick):
    """the screen centre of staff 1's dynamic marking at `tick`"""
    return tuple(to_py(sess.lua.eval(f'''(function()
      for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {{}})) do
        if m.kind == "dyn" and math.abs(m.tick - {tick}) < 0.5 then
          return {{ require("score_where").mark_screen_of(m, (m.x1 + m.x2) / 2, (m.y1 + m.y2) / 2) }}
        end
      end end)()''')))


def span_of(sess):
    return to_py(sess.lua.eval("MOCK.ST.dyn_span and { MOCK.ST.dyn_span.t1, MOCK.ST.dyn_span.t2 } or false"))


s.click(mark_point(s, 0))
s.click(mark_point(s, 1920), cap=1 | 8)
span1 = span_of(s)
s.keys(ord("h"))
s.click(mark_point(s, 1920))
s.click(mark_point(s, 3839), cap=1 | 8)
span2 = span_of(s)
s.keys(ord("H"), cap=8)
lane_s = [(int(c[0]), int(c[2]), int(c[3])) for c in sorted(s.ccs(11))]
check("a dynamic clicked, Shift+click on the next: the span between them; H, Shift+H: the swell",
      span1 == [0, 1920] and span2 == [1920, 3839] and lane_s == SWELL, (span1, span2, lane_s))
dyn, pins = drawn(s)
check("laid out: the three markings, a hairpin from each of the first two",
      dyn == [0, 1920, 3839] and pins == [0, 1920], (dyn, pins))

s.drag(row_point(s, 7680), row_point(s, 9600))
span3 = span_of(s)
s.keys(ord("h"))
lane_s = [(int(c[0]), int(c[2]), int(c[3])) for c in sorted(s.ccs(11))]
check("a drag along the row where nothing is written: that span; H: a crescendo from bar 3's note to its beat 3",
      span3 == [7680, 9600] and lane_s[3:] == [(7679, 33, 1), (9600, 50, 0)], (span3, lane_s))

print("all passed" if not fails else f"{fails} failed")
sys.exit(1 if fails else 0)
