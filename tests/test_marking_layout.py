"""Markings take no room (page mode): adding one (a dynamic, a hairpin, a slur, an articulation, a
technique text, a fingering, a breath mark, a pedal, an arpeggio) never moves a staff, a line or a
page, whichever staff it's on; and what then sticks out of a line (a tempo mark over it, a pedal
under its last staff) is drawn past the line's box, not cut off. Each part runs in the Lua view and
the native view; with SCORE_CORE=1 the native view's layout and pages come from the core (run the
file both ways)."""
from test_editing import Session, check
from luaenv import to_py
import test_editing

CAPTURE = '''for i = 1, 255 do
 local n, v = debug.getupvalue(MOCK.deferred, i)
 if not n then break end
 if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end
end'''
Q = 960
BAR = 9 * 4 * Q                                     # bar 10's start (the markings' place)


def setup(fl_ccs="", ob_ccs="", fl_ext="", ob_ext=""):
    """90 bars on 3 pages: the flute's quarter notes in the staff, the oboe's whole notes"""
    return f'''
local Q = 960
local fl, ob = {{}}, {{}}
for b = 0, 89 do
  for q = 0, 3 do fl[#fl + 1] = {{ b * 4 * Q + q * Q, b * 4 * Q + (q + 1) * Q, 72 + (q % 3), false }} end
  ob[#ob + 1] = {{ b * 4 * Q, b * 4 * Q + 4 * Q, 67, false }}
end
MOCK.setup({{ {{ name = "Flute", items = {{ {{ pos = 0, len = 180, notes = fl, ccs = {{ {fl_ccs} }} }} }} }},
             {{ name = "Oboe", items = {{ {{ pos = 0, len = 180, notes = ob, ccs = {{ {ob_ccs} }} }} }} }} }}, {{}})
MOCK.tracks[1].items[1].take.ext = {{ {fl_ext} }}
MOCK.tracks[2].items[1].take.ext = {{ {ob_ext} }}
MOCK.ext["ScoreEditor/space"] = "5"; MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"
gfx.w, gfx.h = 1400, 1000
'''


def session(native, **kw):
    s = Session(setup(**kw) + ("MOCK.native_view()\n" if native else ""))
    s.idle(4)
    s.lua.execute(CAPTURE)
    return s


def placed(s):
    """the staves' tops, the score's height, the lines (bars, page, y), the page count, the markings"""
    return to_py(s.lua.eval('''(function()
        local st, Q = MOCK.ST, require("score_query")
        local tops = {}
        for i, ls in ipairs(st.layout.staves) do tops[i] = ls.top end
        local lines = {}
        for _, sy in ipairs(st.pages.systems) do lines[#lines + 1] = { sy.m1, sy.m2, sy.page, sy.y } end
        local kinds = {}
        for _, m in ipairs(Q.marks(st.layout, {})) do kinds[#kinds + 1] = m.kind .. ":" .. tostring(m.label) end
        table.sort(kinds)
        return { tops = tops, height = st.layout.height, lines = lines, pages = st.pages.count, marks = kinds,
                 x10 = st.layout.measures[10].x, w10 = st.layout.measures[10].w }
      end)()'''))


def cc(t, num, val, shape=0):
    return f"{{ {t}, {num}, {val}, {shape}, 0 }}"


def mark(ppq, pitch, label, cls):
    return f"['P_EXT:ScoreEditor.custom_marks'] = '{ppq:.3f}|{pitch}||{label}|{cls}'"


# (each: the setup's markings, as the editor writes them: CCs, the take's data)
CASES = {
    "a dynamic (the flute's)": dict(fl_ccs=cc(BAR, 11, 96)),
    "a dynamic (the last staff's)": dict(ob_ccs=cc(BAR, 11, 96)),
    "a crescendo": dict(fl_ccs=cc(BAR, 11, 64, 1) + ", " + cc(BAR + 2 * Q - 1, 11, 96)),   # (a linear ramp)
    "a slur": dict(fl_ccs=cc(BAR, 19, 1) + ", " + cc(BAR + 2 * Q - 1, 19, 0)),
    "a staccato": dict(fl_ccs=cc(BAR - 1, 15, 3) + ", " + cc(BAR + Q - 1, 15, 0)),
    "an accent": dict(fl_ccs=cc(BAR - 1, 25, 8) + ", " + cc(BAR + Q - 1, 25, 0)),
    "a technique text (flz.)": dict(fl_ccs=cc(BAR, 18, 17)),
    "a fingering": dict(fl_ext=mark(BAR, 72, "3", "fingering")),
    "a breath mark": dict(fl_ext=mark(BAR, 72, ",", "breath")),
    "a pedal (the last staff's)": dict(ob_ccs=cc(BAR, 64, 127) + ", " + cc(BAR + 3 * Q, 64, 0)),
    "an arpeggio": dict(fl_ext=f"['P_EXT:ScoreEditor.ornament'] = '{BAR}:ar:0:0'"),
}

for native in (False, True):
    view = "native view" if native else "Lua view"
    base = placed(session(native))
    check(f"{view}: the plain score is on several pages", base["pages"] >= 2 and len(base["lines"]) > 4, base["pages"])
    for label, kw in CASES.items():
        got = placed(session(native, **kw))
        new = list(got["marks"])
        for m in base["marks"]:
            if m in new:
                new.remove(m)
        check(f"{view}: {label} is there", len(new) > 0, new)
        same = (got["tops"] == base["tops"] and abs(got["height"] - base["height"]) < 1e-9 and got["pages"] == base["pages"]
                and got["lines"] == base["lines"] and abs(got["w10"] - base["w10"]) < 1e-9)
        check(f"{view}: {label} moves no staff, line or page (nor its bar's width)", same,
              {k: (base[k], got[k]) for k in ("tops", "height", "pages", "w10") if base[k] != got[k]})

# a marking's default distance from its notes (ROADMAP 195: 60% of what it was): the flute's notes
# are in its staff, their stems down reaching 1.5 spaces under it (as counted): its technique text
# 1.3 over the staff (its box 0.4 under the baseline), its f 1.7 under the stems (its box 2.05 over
# the baseline)
for native in (False, True):
    view = "native view" if native else "Lua view"
    s = session(native, fl_ccs=cc(BAR, 11, 96) + ", " + cc(BAR, 18, 17))
    got = to_py(s.lua.eval('''(function()
        local st, Q = MOCK.ST, require("score_query")
        local out = { top = st.layout.staves[1].top }
        for _, m in ipairs(Q.marks(st.layout, { staff = 1 })) do
          if m.kind == "dyn" or m.kind == "text" then out[m.kind] = { m.y1, m.y2 } end
        end
        return out
      end)()'''))
    top = got["top"]
    check(f"{view}: the technique text's baseline is 1.3 spaces over the staff",
          got.get("text") and abs((top - 1.3 + 0.4) - got["text"][1]) < 1e-6, (top, got.get("text")))
    check(f"{view}: the dynamic's baseline is 1.7 spaces under the stems (3.2 under the staff)",
          got.get("dyn") and abs((top + 4 + 1.5 + 1.7 - 2.05) - got["dyn"][0]) < 1e-6, (top, got.get("dyn")))

# what sticks out of a line is drawn past its box, inside its clip: the opening tempo mark over
# the first line, a pedal under the last staff (it has dynamics: under them)
s = session(True, ob_ccs=cc(0, 11, 96) + ", " + cc(0, 64, 127) + ", " + cc(3 * Q, 64, 0))
first = to_py(s.lua.eval('''(function()
    local st = MOCK.ST
    local id = (MOCK.nv.scene or ""):match("\\nI %S+ %S+ %S+ (%d+)")
    return { text = MOCK.nv.lines[tonumber(id)] or "", h = (st.pages.systems[1].h or st.layout.height) * st.pages.space }
  end)()'''))
clip, past = None, {"above": [], "below": []}
for line in first["text"].splitlines():
    p = line.split()
    if p[:1] == ["K"] and clip is None:
        clip = [float(v) for v in p[1:5]]
    elif p[:1] in (["T"], ["E"]) and len(p) >= 7:     # (text, music glyphs: face size bold italic x y hex)
        y = float(p[6])
        if y < 0:
            past["above"].append((y, line[:60]))
        elif y > first["h"]:
            past["below"].append((y, line[:60]))
check("native view: the first line's clip reaches past its box above and below",
      clip is not None and clip[1] < -5 and clip[1] + clip[3] > first["h"] + 5, (clip, first["h"]))
check("native view: the opening tempo mark is drawn over the line, inside its clip",
      past["above"] and clip and all(clip[1] < y for y, _ in past["above"]), past["above"])
check("native view: a pedal under the last staff's dynamics is drawn under the line, inside its clip",
      past["below"] and clip and all(y < clip[1] + clip[3] for y, _ in past["below"]), past["below"])

raise SystemExit(1 if test_editing.fails else 0)
