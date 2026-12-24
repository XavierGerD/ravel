"""The editor's popup menus, shown by its extension (ScoreView_ShowMenu, hosts/reaper/score_view/src/popup.rs): a scenario for
each kind (the slur's, a marking's, the dynamics menu, the custom markings' two, the note's, the bar menu, the
toolbar's: a tab's menu and the ribbon's drop-downs); the fake REAPER logs each menu a scenario shows
(MOCK.menu_log: its text, where)."""
import math
import sys

from test_editing import SEL, SETUP, Session, menu_cap, toolbar_button
from luaenv import to_py

fails = 0


def check(label, ok, detail=""):
    global fails
    fails += not ok
    print(("PASS " if ok else "FAIL ") + label + (f"  ({detail})" if detail else ""))


Q = 960
BAR = 4 * 4 * Q                                     # (bar 5's start)
PINS_TEXT = "P_EXT:ScoreEditor.pins_text"
CAPTURE = """for i = 1, 255 do
 local n, v = debug.getupvalue(MOCK.deferred, i)
 if not n then break end
 if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end
end"""


def last_undo(s):
    return (to_py(s.mock.undo) or [])[-1:]


# the menus logged from here on, the extension's calls counted from here (a scenario that opens a
# menu first to find an item's number starts over after it)
LOG = "MOCK.menu_log = {}; if MOCK.nv then MOCK.nv.calls.ShowMenu = nil end"


# ---- the scenarios: each (extra: the fake REAPER's setup) gives the session and what to check ----

def pins(sess):
    """a selected slur's two ends and two handles, on the screen"""
    sess.idle()
    sess.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
    ops = to_py(sess.mock.ops) or []
    handles = sorted((o["x"], o["y"]) for o in ops if o["op"] == "circle" and o["f"] == 1 and o["c"][:3] == [1, 1, 1])
    ends = sorted((o["x"] + o["w"] // 2, o["y"] + o["h"] // 2) for o in ops if o["op"] == "rect" and o["f"] == 1
                  and o["w"] == 9 and o["h"] == 9 and [round(v, 2) for v in o["c"][:3]] == SEL)
    return ends, handles


def slur_point(sess, xa, xb):
    """a point on the slur's curve, halfway between two x's"""
    sess.idle()
    sess.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
    mid = (xa + xb) / 2
    tris = [o["pts"] for o in to_py(sess.mock.ops) or [] if o["op"] == "tri"
            and min(o["pts"][0], o["pts"][2]) <= mid <= max(o["pts"][0], o["pts"][2])]
    t = min(tris, key=lambda q: q[1])
    return mid, (t[1] + t[3]) / 2


def shape(sess):
    return (sess.lua.eval("MOCK.tracks[1].ext['P_EXT:ScoreEditor.slurs']") or "").split(":", 1)[-1]


def slur_menu(extra):
    """A slur over notes 1-3, reshaped, then right-clicked with Reset shape picked: its shape before
    and after."""
    s = Session(SETUP + extra)
    s.click(s.heads()[0]); s.click(s.heads()[2], cap=1 | 8); s.keys(ord("s"))
    h = s.heads()
    s.click((h[0][0], h[0][1] + 120))
    s.click(slur_point(s, h[0][0], h[2][0]))
    ends, handles = pins(s)
    if len(ends) != 2 or len(handles) != 2:
        return s, None
    hx, hy = handles[0]
    s.drag((hx, hy), (hx, hy - 18))
    reshaped = shape(s)
    s.lua.execute("MOCK.menu_choice = 'Reset shape'; MOCK.menu_log = {}")
    s.click(pins(s)[0][0], cap=2)
    s.lua.execute("MOCK.menu_choice = 0")
    return s, (reshaped, shape(s))


def hairpin_menu(extra):
    """A crescendo wedge in bar 5 (page mode), right-clicked with Write as text picked: what its track
    keeps after (where a hairpin written as text starts, in QN)."""
    ramp = "{ %d, 11, 49, 1, 0 }, { %d, 11, 80, 0, 0 }" % (BAR, BAR + 2 * Q - 1)
    s = Session(f"""
local Q = 960
local fl = {{}}
for b = 0, 11 do
  for q = 0, 3 do fl[#fl + 1] = {{ b * 4 * Q + q * Q, b * 4 * Q + (q + 1) * Q, 72 + (q % 3), false }} end
end
MOCK.setup({{ {{ name = "Flute", items = {{ {{ pos = 0, len = 24, notes = fl, ccs = {{ {ramp} }} }} }} }} }}, {{}})
MOCK.ext["ScoreEditor/space"] = "5"; MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"
gfx.w, gfx.h = 1400, 1000
""" + extra)
    s.idle(4)
    s.lua.execute(CAPTURE)
    at = to_py(s.lua.eval("""(function()
        for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {})) do
          if m.kind == "pin" then return { require("score_where").mark_screen_of(m, (m.x1 + m.x2) / 2, (m.y1 + m.y2) / 2) } end
        end end)()"""))
    if not at:
        return s, None
    s.lua.execute("MOCK.menu_choice = 'Write as text (cresc.)'; MOCK.menu_log = {}")
    s.click(at, cap=2)
    s.idle()
    s.lua.execute("MOCK.menu_choice = 0")
    return s, s.lua.eval(f"MOCK.tracks[1].ext['{PINS_TEXT}']")


def dynamics_menu(extra):
    """Note 1 selected, Ctrl+E with mf picked: the flute's CC11 points (tick, value)."""
    s = Session(SETUP + extra)
    s.click(s.heads()[0])
    s.lua.execute("MOCK.menu_log = {}")
    s.keys(5, menu="'mf'", cap=4)                   # (Ctrl+E)
    s.lua.execute("MOCK.menu_choice = 0")
    return s, sorted((int(c[0]), int(c[2])) for c in s.ccs(11))


def dictionary_menus(extra):
    """The Score menu (a tab's menu, tab_menus.rs), its Technique and marking dictionary...
    (custom_dictionary_menu), Add marking..., "largo" typed, Pizzicato picked (select_custom_effect):
    the dictionary saved."""
    s = Session(SETUP + extra)
    s.frame(toolbar_button(s, "Score ") + "MOCK.menu_choice = 0; " + menu_cap(s))
    s.frame("gfx.mouse_cap = 0")
    s.idle()
    n = s.lua.eval('MOCK.menu_index(MOCK.last_menu or "", "Technique and marking dictionary...")')
    if not n:
        return s, None
    s.lua.execute(f'MOCK.user_input = "largo"; MOCK.menu_choices = {{ {n}, 1, "Pizzicato" }}; ' + LOG)
    s.frame(toolbar_button(s, "Score ") + menu_cap(s))
    s.frame("gfx.mouse_cap = 0")
    s.idle()
    s.lua.execute("MOCK.menu_choices = nil; MOCK.user_input = nil")
    return s, s.lua.eval('MOCK.projext["ScoreEditor/custom_markings"]')


def note_menu(extra):
    """A right-click on note 2 (the popup menu, not the radial one), Articulation > Staccato picked:
    the flute's CC15 points (tick, value)."""
    s = Session(SETUP + 'MOCK.ext["ScoreEditor/radial_menu"] = "0"\n' + extra)
    at = s.heads()[1]
    s.lua.execute("MOCK.menu_choice = 'Articulation>Staccato'; MOCK.menu_log = {}")
    s.click(at, cap=2)
    s.idle()
    s.lua.execute("MOCK.menu_choice = 0")
    return s, sorted((int(c[0]), int(c[2])) for c in s.ccs(15))


def bar_menu(extra):
    """Bar 1 with one note, then empty: a right-click on the staff at about beat 3, the bar menu
    (popup()), its Clef from beat 3 of bar 1 > Alto picked: the clef changes kept."""
    s = Session(SETUP.replace("notes = notes", "notes = { notes[1], notes[5] }") + extra)
    hs = s.heads()
    at = (hs[0][0] + (hs[1][0] - hs[0][0]) * 0.55, hs[0][1])
    s.lua.execute("MOCK.menu_choice = 0")
    s.click(at, cap=2)
    label = next((p[1:] for p in (s.mock.last_menu or "").split("|") if p.startswith(">Clef from beat")), None)
    if not label:
        return s, None
    s.lua.execute(f"MOCK.menu_choice = '{label}>Alto'; " + LOG)
    s.click(at, cap=2)
    s.idle()
    s.lua.execute("MOCK.menu_choice = 0")
    return s, (label, s.kept_clefs())


def ribbon_texts(s):
    s.idle()
    s.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
    return [o for o in to_py(s.mock.ops) or [] if o["op"] == "text"]


def ribbon_at(s, label):
    t = [o for o in ribbon_texts(s) if o["s"] == label and o["y"] < 94]
    return (t[0]["x"] + 3, t[0]["y"] + 3) if t else None


def ribbon_menu(extra):
    """The ribbon (the core's), its Score tab, its Bar numbers drop-down (the menu PV.handle_mouse shows, below
    the button rather than at the mouse), Hidden picked: the bar numbers kept, the mouse's y."""
    s = Session(SETUP + extra)
    s.idle(4)
    tab = ribbon_at(s, "Score")
    if not tab:
        return s, None
    s.click(tab)
    button = ribbon_at(s, "Bar numbers ▼")
    if not button:
        return s, None
    s.lua.execute("MOCK.menu_choice = 'Hidden'; MOCK.menu_log = {}")
    s.click(button)
    s.lua.execute("MOCK.menu_choice = 0")
    return s, (s.lua.eval('MOCK.projext["ScoreEditor/bar_numbers"]'), button[1])


def shown(s):
    """the menus the scenario showed: (its text, where: x, y as whole pixels)"""
    return [(m["text"], math.floor(m["x"]), math.floor(m["y"])) for m in to_py(s.lua.eval("MOCK.menu_log")) or []]


# each menu: its scenario, how many it opens, how the first begins, what its answer does and whether it did
MENUS = [
    dict(name="a slur's right-click menu", show=slur_menu, menus=1,
         first="Reset shape|Delete slur||Hide\tCtrl+Shift+H", does="Reset shape (the slur's own curve again)",
         done=lambda s, r: r is not None and r[0] != "" and r[1] == "" and last_undo(s) == ["Score Editor: reset slur shape"]),
    dict(name="a marking's right-click menu (a hairpin's)", show=hairpin_menu, menus=1,
         first="Hide\tCtrl+Shift+H|Delete\tDelete|Write as text (cresc.)", does="Write as text (the hairpin kept as cresc.)",
         done=lambda s, r: r == "16" and last_undo(s) == ["Score Editor: hairpin as text"]),
    dict(name="the dynamics menu (Ctrl+E)", show=dynamics_menu, menus=1,
         first="#Dynamics and accent|ppp|pp|p|mp|mf|f|ff|fff|fp|sfz", does="mf on the selected note (its CC11 point)",
         done=lambda s, r: r is not None and (0, 80) in r and last_undo(s) == ["Score Editor: dynamic mf"]),
    dict(name="the Score menu, its dictionary, the custom markings' effects", show=dictionary_menus,
         menus=3, first="Title, subtitle, composer, lyricist...|",
         does="the dictionary, Add marking..., then Pizzicato (largo saved as pizzicato)",
         done=lambda s, r: r == "largo|pizzicato"),
    dict(name="the note's right-click menu (in a submenu: Articulation > Staccato)", show=note_menu, menus=1,
         first=">Alterations|Sharp|Flat|Double sharp|Double flat|<Natural|>Note value|", does="Staccato on note 2 (its CC15 point)",
         done=lambda s, r: r is not None and (959, 3) in r and last_undo(s) == ["Score Editor: staccato"]),
    dict(name="the bar menu (popup(), in a submenu: Clef from beat 3 > Alto)", show=bar_menu, menus=1,
         first="", does="an alto clef from beat 3 of bar 1",
         done=lambda s, r: r == ("Clef from beat 3 of bar 1", "2:alto")),
    dict(name="the ribbon's Bar numbers drop-down", show=ribbon_menu, menus=1,
         first="!Every bar|At the start of each line (page mode)|Hidden|", does="Hidden (bar numbers off)",
         done=lambda s, r: r is not None and r[0] == "none"),
]

def main():
    for m in MENUS:
        name, show, done = m["name"], m["show"], m["done"]
        s, r = show("")
        got = shown(s)
        check(f"{name}: shown", len(got) == m["menus"] and got[0][0].startswith(m["first"]), [(x[0][:50] + "...", x[1:]) for x in got])
        check(f"... its answer: {m['does']}", done(s, r), (r, last_undo(s)))

    # the ribbon's drop-down opens below its button, not at the mouse
    s, r = ribbon_menu("")
    got = shown(s)
    check("the ribbon's drop-down shows below its button (not at the mouse)", r is not None and got and got[-1][2] > r[1], (got[-1][1:] if got else None, r))

    print(f"{fails} failed" if fails else "all passed")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
