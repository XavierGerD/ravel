"""Hairpins written as text: a crescendo or diminuendo can be drawn as "cresc." / "decresc." (italic,
on the dynamics' baseline, after a dynamic at its start) in place of the wedge, its playback (the
CC11 ramp) the same. Kept per hairpin with its track (ScoreEditor.pins_text: where it starts, in
QN; a keyboard's hands: any hand's). Made from the note menu (cresc. (text), decresc. (text)),
switched from the hairpin's right-click menu (Write as text / Write as a hairpin); a hairpin made
again as a wedge, or deleted, is no longer text. Each part runs in the Lua view and the native view
(page mode); with SCORE_CORE=1 the native view's layout comes from the core (run the file both
ways)."""
import os
from test_editing import Session, check, DELETE
from luaenv import to_py
import test_editing

CAPTURE = '''for i = 1, 255 do
 local n, v = debug.getupvalue(MOCK.deferred, i)
 if not n then break end
 if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end
end'''
Q = 960
BAR = 4 * 4 * Q                                     # bar 5's start (the markings' place)
EXT = "P_EXT:ScoreEditor.pins_text"


def cc(t, num, val, shape=0):
    return f"{{ {t}, {num}, {val}, {shape}, 0 }}"


def setup(ccs="", ext=""):
    """12 bars of the flute's quarter notes (page mode); ccs: its CC points, ext: its track's data"""
    return f'''
local Q = 960
local fl = {{}}
for b = 0, 11 do
  for q = 0, 3 do fl[#fl + 1] = {{ b * 4 * Q + q * Q, b * 4 * Q + (q + 1) * Q, 72 + (q % 3), false }} end
end
MOCK.setup({{ {{ name = "Flute", items = {{ {{ pos = 0, len = 24, notes = fl, ccs = {{ {ccs} }} }} }} }} }}, {{}})
for k, v in pairs({{ {ext} }}) do MOCK.tracks[1].ext[k] = v end
MOCK.ext["ScoreEditor/space"] = "5"; MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"
gfx.w, gfx.h = 1400, 1000
'''


HANDS = '''
local Q = 960
local rh, lh = {}, {}
for b = 0, 7 do
  for q = 0, 3 do rh[#rh + 1] = { b * 4 * Q + q * Q, b * 4 * Q + (q + 1) * Q, 72 + (q %% 3), false } end
  lh[#lh + 1] = { b * 4 * Q, b * 4 * Q + 4 * Q, 48, false }
end
local ramp = { { %d, 11, 49, 1, 0 }, { %d, 11, 80, 0, 0 } }
MOCK.setup({
  { name = "Harp" },
  { name = "R.H.", parent = 1, items = { { pos = 0, len = 16, notes = rh, ccs = ramp } } },
  { name = "L.H.", parent = 1, items = { { pos = 0, len = 16, notes = lh, ccs = ramp } } },
}, {})
MOCK.tracks[3].ext["%s"] = "%s"
MOCK.ext["ScoreEditor/space"] = "5"; MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"
gfx.w, gfx.h = 1400, 1000
'''


def session(native, text):
    s = Session(text + ("MOCK.native_view()\n" if native else ""))
    s.idle(4)
    s.lua.execute(CAPTURE)
    return s


def drawn_texts(s, native):
    """the hairpins' words drawn in the score (cresc., decresc.)"""
    s.idle()
    if native:
        dump = s.lua.eval('''(function() local nv, out = MOCK.nv, {}
            for id in (nv.scene or ""):gmatch("\\nI %S+ %S+ %S+ (%d+)") do out[#out + 1] = nv.lines[tonumber(id)] or "" end
            return table.concat(out, "\\n") end)()''') or ""
        out = []
        for line in str(dump).split("\n"):
            if line.startswith("T "):
                try:
                    out.append(bytes.fromhex(line.split()[-1]).decode("utf-8"))
                except ValueError:
                    pass
        return [t for t in out if "cresc" in t]
    s.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
    return [o["s"] for o in to_py(s.mock.ops) or [] if o["op"] == "text" and "cresc" in o["s"]]


def marks(s, kind):
    """the layout's markings of a kind: label, tick, box, anchors (a wedge's ends), staff"""
    return to_py(s.lua.eval(f'''(function()
        local out = {{}}
        for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {{}})) do
          if m.kind == "{kind}" then
            out[#out + 1] = {{ label = m.label, tick = m.tick, t2 = m.t2, x1 = m.x1, y1 = m.y1, x2 = m.x2, y2 = m.y2,
                               anchors = m.anchors ~= nil, staff = m.staff }}
          end
        end
        table.sort(out, function(a, b) return a.tick < b.tick end)
        return out
      end)()''')) or []


def screen_of(s, m):
    """a marking's centre on the screen"""
    x, y = to_py(s.lua.eval(f'''(function()
        for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {{}})) do
          if m.kind == "pin" and math.abs(m.tick - {m["tick"]}) < 0.5 then
            return {{ require("score_where").mark_screen_of(m, (m.x1 + m.x2) / 2, (m.y1 + m.y2) / 2) }}
          end
        end
      end)()'''))
    return x, y


def rclick(s, xy, choice):
    s.lua.execute(f"MOCK.menu_choice = {choice}")
    s.frame(f"gfx.mouse_x, gfx.mouse_y = {xy[0]:.2f}, {xy[1]:.2f}; gfx.mouse_cap = 2")
    s.frame("gfx.mouse_cap = 0")
    s.idle()
    s.lua.execute("MOCK.menu_choice = 0")
    return s.mock.last_menu or ""


def item_index(menu, label):
    """the number REAPER gives a top-level menu item (submenu headers and separators have none)"""
    n = 0
    for part in menu.split("|"):
        if part == "" or part.startswith(">"):
            continue
        n += 1
        if part.lstrip("<!#").split("\t")[0] == label:
            return n
    return None


def select(s, first, last):
    """the flute's notes first..last (1-based) selected"""
    s.lua.execute(f'''for i, n in ipairs(MOCK.tracks[1].items[1].notes) do n[4] = i >= {first} and i <= {last} end
        MOCK.state_count = (MOCK.state_count or 1) + 1''')
    s.idle(3)


def note_menu(s, first, last, label):
    """the flute's notes first..last (1-based) selected, the note menu's item `label` chosen"""
    select(s, first, last)
    menu_of = f'''local Q = require("score_query")
        local h = Q.notes(MOCK.ST.layout, {{ ids = true, t1 = {(first - 1) * Q}, t2 = {(first - 1) * Q + 1} }})[1]
        MOCK.PV.act("note_menu", {{ i = h.i }})'''
    s.lua.execute("MOCK.menu_choice = 0\n" + menu_of)
    choice = item_index(s.mock.last_menu or "", label)
    s.lua.execute(f"MOCK.menu_choice = {choice or 0}\n" + menu_of + "\nMOCK.menu_choice = 0")
    s.idle(3)
    s.lua.execute(CAPTURE)
    return choice


def qn(t):
    return f"{t / Q:.10g}"


core = os.environ.get("SCORE_CORE") != "0"
for native in (False, True):
    view = ("native view" + (" (core)" if core else "")) if native else "Lua view"

    # a crescendo from a p to an mf, kept as text: "cresc." after the p, no wedge
    ramp = cc(BAR, 11, 49, 1) + ", " + cc(BAR + 2 * Q - 1, 11, 80)
    s = session(native, setup(ramp, f'["{EXT}"] = "{qn(BAR)}"'))
    texts, pins, dyns = drawn_texts(s, native), marks(s, "pin"), marks(s, "dyn")
    p = [d for d in dyns if d["label"] == "p"]
    if native and core:
        check(f"{view}: the layout is the core's", s.lua.eval("MOCK.ST.layout.core") is True)
    check(f"{view}: a crescendo kept as text is drawn as cresc.", "cresc." in texts and len(pins) == 1, (texts, pins))
    check(f"{view}: ...its marking is the word's box, no wedge ends to drag",
          pins and not pins[0]["anchors"] and abs((pins[0]["y2"] - pins[0]["y1"]) - 1.9) < 1e-6
          and abs((pins[0]["x2"] - pins[0]["x1"]) - (6 * 0.8 + 0.2)) < 1e-6 and pins[0]["label"] == "crescendo", pins)
    check(f"{view}: ...after the p at its start, on its baseline",
          pins and p and pins[0]["x1"] >= p[0]["x2"] and abs((pins[0]["y2"] - 0.4) - (p[0]["y2"] - 0.95)) < 1e-6,
          (pins, p))

    # a diminuendo kept as text: "decresc."
    s = session(native, setup(cc(BAR, 11, 80, 1) + ", " + cc(BAR + 2 * Q - 1, 11, 49), f'["{EXT}"] = "{qn(BAR)}"'))
    texts, pins = drawn_texts(s, native), marks(s, "pin")
    check(f"{view}: a diminuendo kept as text is drawn as decresc.",
          "decresc." in texts and len(pins) == 1 and not pins[0]["anchors"] and pins[0]["label"] == "diminuendo", (texts, pins))

    # the same crescendo not kept as text: a wedge (its ends to drag), no word
    s = session(native, setup(ramp))
    texts, pins = drawn_texts(s, native), marks(s, "pin")
    check(f"{view}: otherwise a wedge, no word", "cresc." not in texts and len(pins) == 1 and pins[0]["anchors"], (texts, pins))

    # its right-click menu: Write as text (cresc.), then Write as a hairpin; one undo step each
    undo0 = len(to_py(s.mock.undo) or [])
    menu = rclick(s, screen_of(s, pins[0]), 3)
    texts, pins = drawn_texts(s, native), marks(s, "pin")
    kept = s.lua.eval(f"MOCK.tracks[1].ext['{EXT}']")
    check(f"{view}: right-click a wedge: Write as text (cresc.) writes it as text",
          menu.endswith("|Write as text (cresc.)") and kept == qn(BAR) and "cresc." in texts and pins and not pins[0]["anchors"],
          (menu, kept, texts, pins))
    undo = list(to_py(s.mock.undo) or [])
    check(f"{view}: ...one undo step", len(undo) == undo0 + 1 and undo[-1] == "Score Editor: hairpin as text", undo)
    menu = rclick(s, screen_of(s, pins[0]), 3)
    texts, pins = drawn_texts(s, native), marks(s, "pin")
    kept = s.lua.eval(f"MOCK.tracks[1].ext['{EXT}']")
    check(f"{view}: right-click the word: Write as a hairpin puts the wedge back",
          menu.endswith("|Write as a hairpin") and kept == "" and "cresc." not in texts and pins and pins[0]["anchors"],
          (menu, kept, texts, pins))

    # the note menu: cresc. (text) over notes 17-19 (bar 5's first three); H over them again makes
    # it a wedge; a dynamic's menu has no such item
    s = session(native, setup())
    choice = note_menu(s, 17, 19, "cresc. (text)")
    texts, pins = drawn_texts(s, native), marks(s, "pin")
    kept = s.lua.eval(f"MOCK.tracks[1].ext['{EXT}']")
    start = BAR - 1                                         # (the ramp starts just before the first note)
    check(f"{view}: note menu, cresc. (text): a crescendo written as text",
          choice and kept == qn(start) and "cresc." in texts and len(pins) == 1 and not pins[0]["anchors"]
          and pins[0]["tick"] == start, (choice, kept, texts, pins))
    lane = sorted((c[0], c[2], c[3]) for c in to_py(s.lua.eval("MOCK.tracks[1].items[1].ccs")) or [] if c[1] == 11)
    check(f"{view}: ...its playback the crescendo's (a linear ramp)", len(lane) == 2 and lane[0][2] == 1 and lane[1][1] > lane[0][1], lane)
    note_menu(s, 17, 19, "Crescendo")
    texts, pins = drawn_texts(s, native), marks(s, "pin")
    check(f"{view}: ...Crescendo over the same notes: a wedge again",
          s.lua.eval(f"MOCK.tracks[1].ext['{EXT}']") == "" and "cresc." not in texts and pins and pins[0]["anchors"], (texts, pins))
    note_menu(s, 21, 23, "decresc. (text)")
    texts = drawn_texts(s, native)
    check(f"{view}: note menu, decresc. (text): a diminuendo written as text", "decresc." in texts, texts)

    # deleting a hairpin written as text: its ramp and its text setting go
    pins = [m for m in marks(s, "pin") if not m["anchors"]]
    x, y = screen_of(s, pins[0])
    s.click((x, y))
    s.keys(DELETE)
    texts = drawn_texts(s, native)
    check(f"{view}: Delete on it: gone, no longer kept as text",
          "decresc." not in texts and s.lua.eval(f"MOCK.tracks[1].ext['{EXT}']") == "", texts)

    # copy / paste carries it: notes 17-19 with their cresc. (text, starting a tick before note 17),
    # pasted over note 25 (bar 7's first)
    s = session(native, setup())
    note_menu(s, 17, 19, "cresc. (text)")
    s.keys(3)                                               # Ctrl+C
    select(s, 25, 25)
    s.keys(22)                                              # Ctrl+V
    s.idle(3)
    s.lua.execute(CAPTURE)
    kept = s.lua.eval(f"MOCK.tracks[1].ext['{EXT}']")
    texts = drawn_texts(s, native)
    check(f"{view}: copied and pasted, a hairpin written as text is pasted as text",
          kept == f"{qn(BAR - 1)} {qn(BAR + 8 * Q - 1)}" and texts.count("cresc.") == 2, (kept, texts))

    # a keyboard written as a folder of tracks: the hairpin (on both hands) kept as text on the L.H.
    # track only is drawn as text once, on the R.H. staff (it shows the instrument's dynamics)
    s = session(native, HANDS % (BAR // 2, BAR // 2 + 2 * Q - 1, EXT, qn(BAR // 2)))
    texts, pins = drawn_texts(s, native), marks(s, "pin")
    check(f"{view}: a keyboard's hairpin kept as text on one hand: drawn as text once",
          texts.count("cresc.") == 1 and len(pins) == 1 and not pins[0]["anchors"] and pins[0]["staff"] == 1, (texts, pins))
    rclick(s, screen_of(s, pins[0]), 3)
    check(f"{view}: ...Write as a hairpin clears it on every hand",
          s.lua.eval(f"MOCK.tracks[3].ext['{EXT}']") == "" and (s.lua.eval(f"MOCK.tracks[2].ext['{EXT}']") or "") == ""
          and marks(s, "pin")[0]["anchors"], marks(s, "pin"))


# Playback: a cresc. / decresc. runs on to the next dynamic marking, one linear ramp (no steps), the
# notes up to it spread along it (their velocities too, on an instrument without Sample
# Control: the mock's); a marking there that doesn't go its way (lower or equal for a cresc.,
# higher or equal for a decresc.) is a slip: one level on, by the last note before it. Made over
# notes 17-19 (bar 5's first three), the marking on note 25 (bar 7's first). (The editing is the
# same in every view: the Lua view only.)
CTRL_E = 5
P1, P25 = BAR - 1, BAR + 8 * Q - 1                   # (a dynamic sits a tick before its note)
P24 = BAR + 7 * Q - 1


def lane11(s):
    return sorted((int(c[0]), c[2], c[3] or 0) for c in to_py(s.lua.eval("MOCK.tracks[1].items[1].ccs")) or [] if c[1] == 11)


def vels(s, first, last):
    v = to_py(s.lua.eval("(function() local o = {} for _, n in ipairs(MOCK.tracks[1].items[1].notes) do "
                         "o[#o + 1] = n[5] or 100 end return o end)()"))
    return v[first - 1:last]


def text_case(ccs, label="cresc. (text)", before=None):
    s = session(False, setup(ccs))
    if before:
        before(s)
    note_menu(s, 17, 19, label)
    return s


s = text_case(cc(P1, 11, 49) + ", " + cc(BAR + 4 * Q - 1, 11, 65) + ", " + cc(P25, 11, 96))
pins, lane = marks(s, "pin"), lane11(s)
check("cresc. from a p, an f on note 25: one linear ramp from the p to the f (the point between gone)",
      lane == [(P1, 49, 1), (P25, 96, 0)], lane)
check("...drawn as cresc. from the p to the f, both markings kept",
      drawn_texts(s, False) == ["cresc."] and len(pins) == 1 and pins[0]["tick"] == P1 and pins[0]["t2"] == P25
      and [d["label"] for d in marks(s, "dyn")] == ["p", "f"], (pins, marks(s, "dyn")))
v = vels(s, 17, 25)
steps = [b - a for a, b in zip(v, v[1:])]
check("...its notes' velocities spread evenly from p to f (49 on note 17, 96 on note 25)",
      v[0] == 49 and v[-1] == 96 and all(d > 0 for d in steps) and max(steps[:-1]) - min(steps[:-1]) <= 1, v)

s = text_case(cc(P1, 11, 49) + ", " + cc(P25, 11, 33))
check("cresc. from a p, a pp on note 25 (a slip): one level up (an implied mp) by note 24, then the pp",
      lane11(s) == [(P1, 49, 1), (P24, 65, 0), (P25, 33, 0)], lane11(s))
check("...drawn as cresc., the pp kept", drawn_texts(s, False) == ["cresc."]
      and [d["label"] for d in marks(s, "dyn")] == ["p", "pp"], marks(s, "dyn"))


def p_on_25(s):                                        # (a p written again on note 25: Ctrl+E, p)
    select(s, 25, 25)
    s.keys(CTRL_E, menu=4)


s = text_case(cc(P1, 11, 49), before=p_on_25)
check("cresc. from a p, a p written again on note 25 (equal: a slip): one level up by note 24, then the p",
      lane11(s) == [(P1, 49, 1), (P24, 65, 0), (P25, 49, 0)] and [d["label"] for d in marks(s, "dyn")] == ["p", "p"],
      (lane11(s), marks(s, "dyn")))

s = text_case(cc(P1, 11, 96) + ", " + cc(P25, 11, 49), "decresc. (text)")
v = vels(s, 17, 25)
check("decresc. from an f, a p on note 25: one linear ramp down to the p, the velocities with it",
      lane11(s) == [(P1, 96, 1), (P25, 49, 0)] and drawn_texts(s, False) == ["decresc."]
      and v[0] == 96 and v[-1] == 49 and all(b < a for a, b in zip(v, v[1:])), (lane11(s), v))
s = text_case(cc(P1, 11, 96) + ", " + cc(P25, 11, 112), "decresc. (text)")
check("decresc. from an f, an ff on note 25 (a slip): one level down (an implied mf) by note 24, then the ff",
      lane11(s) == [(P1, 96, 1), (P24, 81, 0), (P25, 112, 0)], lane11(s))

s = text_case(cc(P1, 11, 49))
check("cresc. with no marking after it: over the selection, one level up (as a hairpin)",
      lane11(s) == [(P1, 49, 1), (BAR + 2 * Q - 1, 65, 0)] and drawn_texts(s, False) == ["cresc."], lane11(s))


def fp_on_25(s):                                       # (an fp on note 25: Ctrl+E, fp)
    select(s, 25, 25)
    s.keys(CTRL_E, menu=10)


s = text_case(cc(P1, 11, 49), before=fp_on_25)
lane = lane11(s)
check("cresc. from a p to an fp: up to f just before it, the fp kept (and still shown as fp)",
      lane[:3] == [(P1, 49, 1), (P25 - 1, 97, 0), (P25, 127, 0)] and [d["label"] for d in marks(s, "dyn")] == ["p", "fp"]
      and drawn_texts(s, False) == ["cresc."], (lane, marks(s, "dyn")))

# a wedge written as text from its right-click menu: its ramp then runs on to the next marking;
# written as a wedge again, it keeps that ramp (drawn to the marking)
s = session(False, setup(cc(P1, 11, 49) + ", " + cc(P25, 11, 96)))
note_menu(s, 17, 19, "Crescendo")
before_lane = lane11(s)
rclick(s, screen_of(s, marks(s, "pin")[0]), 3)
check("a wedge over notes 17-19 (to an implied mp), Write as text: its ramp runs on to the f on note 25",
      before_lane == [(P1, 49, 1), (BAR + 2 * Q - 1, 65, 0), (P25, 96, 0)] and lane11(s) == [(P1, 49, 1), (P25, 96, 0)]
      and drawn_texts(s, False) == ["cresc."], (before_lane, lane11(s)))
undo = list(to_py(s.mock.undo) or [])
check("...one undo step", undo[-1:] == ["Score Editor: hairpin as text"], undo)
rclick(s, screen_of(s, marks(s, "pin")[0]), 3)
pins = marks(s, "pin")
check("...Write as a hairpin: the wedge, drawn to the f, the ramp kept",
      lane11(s) == [(P1, 49, 1), (P25, 96, 0)] and pins and pins[0]["anchors"] and pins[0]["t2"] == P25, (lane11(s), pins))

print("\nall passed" if test_editing.fails == 0 else f"\n{test_editing.fails} FAILED")
