"""Editing tests: drive "Score Editor.lua" (against the fake REAPER) with clicks and keys and check
the resulting MIDI notes and Sample CC events. Also unit-tests edit.lua's CC-lane logic.
Notehead positions are read from the recorded drawing before every click (edits move things)."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
from luaenv import runtime, to_py  # noqa: E402

MOCK = (ROOT / "tests" / "mock_reaper.lua").as_posix()
SCRIPT = (ROOT / "tests" / "editor.lua").as_posix()
_glyph_rt = runtime()
_glyphs = to_py(_glyph_rt.eval('(require("score_glyphs")).glyphs'))
_music_em = float(_glyph_rt.eval('(require("score_glyphs")).em'))
_music_ascent = float(_glyph_rt.eval('(require("score_glyphs")).ascent')) / _music_em
_text_ascent = float(_glyph_rt.eval('(require("score_glyphs")).dyn.ascent')) / float(_glyph_rt.eval('(require("score_glyphs")).dyn.em'))
_dyn_text = _glyph_rt.eval('(function(s) return require("score_glyphs").dyn_text(s) end)')
_metro_text = _glyph_rt.eval('(function(s) return require("score_glyphs").metro.map[s] end)')
def glyph(name):
    return chr(_glyphs[name]["cp"])
def music_baseline(o):
    return o["y"] + _music_ascent * o["size"]
def music_center(o, name):
    g = _glyphs[name]
    sp = o["size"] / _music_em
    return (o["x"] + (g["x0"] + g["x1"]) * sp / 2,
            music_baseline(o) - (g["y0"] + g["y1"]) * sp / 2)
NOTEHEADS = {glyph("noteheadBlack"), glyph("noteheadHalf"), glyph("noteheadWhole")}
NOTEHEAD_BLACK = glyph("noteheadBlack")
NOTEHEAD_HALF = glyph("noteheadHalf")
REST_QUARTER = glyph("restQuarter")
REST_HALF = glyph("restHalf")
AUG_DOT = glyph("augDot")
SHARP = glyph("sharp")
FLAT = glyph("flat")
CLEF_G = glyph("clefG")
CLEF_F = glyph("clefF")
FLAG8_UP = glyph("flag8Up")
FLAG8_DOWN = glyph("flag8Down")
PEDAL_PED = glyph("pedalPed")
PEDAL_UP = glyph("pedalUp")
ORN_TRILL = glyph("ornamentTrill")
WIGGLE_TRILL = glyph("wiggleTrill")
DOUBLE_SHARP = glyph("doubleSharp")
DOUBLE_FLAT = glyph("doubleFlat")
FERMATA_ABOVE = glyph("fermataAbove")
DYN_P = _dyn_text("p")
DYN_F = _dyn_text("f")
DYN_PP = _dyn_text("pp")
DYN_FF = _dyn_text("ff")
DYN_FP = _dyn_text("fp")
DYN_SFZ = _dyn_text("sfz")
METRO_Q = _metro_text("q")
METRO_H = _metro_text("h")
METRO_DOT = _metro_text(".")
UP, DELETE, CTRL_E = 30064, 6579564, 5
SCORE_LEFT = 220 + 20     # names gutter + note palette: score glyphs are drawn right of this
SEL = [round(v, 2) for v in to_py(_glyph_rt.eval('require("score_theme").sel'))]   # the selection's colour
sys.stdout.reconfigure(errors="replace")   # music-font characters in details
import os  # noqa: E402
SCORE_LEFT = 90       # (pages: no names gutter; the note palette, 80 px, then the pages)
fails = 0


def check(label, ok, detail=""):
    global fails
    fails += not ok
    print(("PASS " if ok else "FAIL ") + label + (f"  ({detail})" if detail else ""))


class Session:
    """The real script running against the fake REAPER, one frame at a time."""

    def __init__(self, setup):
        self.lua = runtime()
        self.mock = self.lua.execute(f"MOCK = dofile([[{MOCK}]]); return MOCK")
        # (right-click on a note: the regular menu the tests pick from, unless the setup says otherwise;
        # the radial one (180) is the editor's default, tested in tests/test_radial.py)
        self.lua.execute('MOCK.ext["ScoreEditor/radial_menu"] = "0"')
        self.lua.execute(setup)
        self.lua.execute("MOCK.max_frames = 1000000")
        self.lua.execute(f"local f = assert(loadfile([[{SCRIPT}]])); f()")

    def frame(self, snippet=None):
        if snippet:
            self.lua.execute(snippet)
        fn = self.mock.deferred
        self.mock.deferred = None
        fn()

    def idle(self, n=2):
        for _ in range(n):
            self.frame()

    def front(self):
        """its score read and laid out again, after another session's was: the core holds one at a time
        (and starting a session clears it: what the script keeps as read is no longer there)"""
        self.lua.execute("MOCK.reread()")
        self.idle()

    def heads(self):
        """screen centres of the drawn noteheads, left to right"""
        self.idle()
        self.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
        ops = to_py(self.mock.ops) or []
        heads = [o for o in ops if o["op"] == "text" and o["face"] == "Leland" and o["s"] in NOTEHEADS
                 and o["x"] > SCORE_LEFT]                    # not the note palette's icons
        return reading_order(self, [music_center(o, "noteheadBlack") for o in heads])

    def click(self, xy, cap=1):
        x, y = xy
        self.frame(f"gfx.mouse_x, gfx.mouse_y = {x:.2f}, {y:.2f}; gfx.mouse_cap = {cap}")
        self.frame("gfx.mouse_cap = 0")
        self.idle()

    def drag(self, a, b, cap=1, record=False):
        """press at a, move to b in a few steps, release; returns the ops drawn just before release"""
        (x1, y1), (x2, y2) = a, b
        self.frame(f"gfx.mouse_x, gfx.mouse_y = {x1:.2f}, {y1:.2f}; gfx.mouse_cap = {cap}")
        for k in range(1, 5):
            t = k / 4
            self.frame(f"gfx.mouse_x, gfx.mouse_y = {x1 + (x2 - x1) * t:.2f}, {y1 + (y2 - y1) * t:.2f}")
        ops = None
        if record:
            self.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
            ops = to_py(self.mock.ops) or []
        self.frame("gfx.mouse_cap = 0")
        self.idle()
        return ops

    def keys(self, *codes, menu=None, cap=0):
        """type keys; cap = modifiers held (8 Shift, 16 Alt)"""
        if menu is not None:
            self.lua.execute(f"MOCK.menu_choice = {menu}")
        self.lua.execute(f"gfx.mouse_cap = {cap}; MOCK.chars = {{" + ", ".join(str(c) for c in codes) + "}")
        self.idle(len(codes) + 2)
        self.lua.execute("gfx.mouse_cap = 0")

    def setup_cell(self, row, col, which="setup"):
        """a cell of Instrument Setup's (or MIDI Setup's, "midi") drawn rows (row: from 1), pressed; its act"""
        self.lua.execute(f'MOCK.PV.act("setup_cell", {{ which = "{which}", row = {row}, col = "{col}" }})')

    def setup_text(self, row, col, which="setup"):
        """what such a cell says, as drawn (None: no such cell); needs MOCK.ST, the script's st"""
        self.idle()
        self.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
        t = "MOCK.ST.setup" + (".midi" if which == "midi" else "")
        c = to_py(self.lua.eval(f'(function() for _, c in ipairs({t} and {t}.cells or {{}}) do if c.row == {row} and c.col == "{col}" then '
                                'return { c.x, c.y, c.w, c.h } end end end)()'))
        said = [o["s"] for o in to_py(self.mock.ops) or [] if c and o["op"] == "text"
                and c[0] <= o["x"] < c[0] + c[2] and c[1] <= o["y"] < c[1] + c[3]]
        return said[-1 if which == "midi" else 0] if said else None

    def notes(self):
        return self.lua.eval("""(function()
            local out = {}
            for _, it in ipairs(MOCK.tracks[1].items) do
              for _, n in ipairs(it.notes) do out[#out + 1] = { n[1], n[2], n[3], n[4] and 1 or 0 } end
            end
            return out end)()""")

    def ccs(self, num):
        out = to_py(self.lua.eval("""(function()
            local out = {}
            for _, it in ipairs(MOCK.tracks[1].items) do
              for _, c in ipairs(it.ccs or {}) do out[#out + 1] = { c[1], c[2], c[3], c[4], c[5] or 0 } end
            end
            return out end)()""")) or []
        return [c for c in out if c[1] == num]

    def kept_clefs(self, t=1, key="clefs"):                  # a staff's clef changes as kept ("qn:clef;..."; B45)
        return self.lua.eval(f"""(function() local o = {{}}
            for _, c in ipairs(require("score_reads").clef_changes(MOCK.tracks[{t}], "{key}")) do
              o[#o + 1] = string.format("%.6g:%s", c.tick / 960, c.clef) end
            return table.concat(o, ";") end)()""") or ""

    def kept_ottavas(self, t=1, key="ottava"):               # its 8va / 8vb lines ("qn1:qn2:dir;...")
        return self.lua.eval(f"""(function() local o = {{}}
            for _, x in ipairs(require("score_reads").ottavas(MOCK.tracks[{t}], "{key}")) do
              o[#o + 1] = string.format("%.6g:%.6g:%d;", x.t1 / 960, x.t2 / 960, x.dir) end
            return table.concat(o) end)()""") or ""


V2_NOTES = """(function() local o = {} for _, n in ipairs(MOCK.tracks[1].items[1].notes) do
  if (n[6] or 0) == 1 then o[#o + 1] = math.floor(n[1]) .. ":" .. n[3] end end table.sort(o) return table.concat(o, " ") end)()"""


def reading_order(sess, pts):
    """points of the score in reading order: left to right, top to bottom where they're level (the
    long view); with the engine off (page mode, the lines wrapped), line by line first
    (MOCK.system_at)"""
    if not pts:
        return sorted(pts, key=lambda p: (p[0], p[1]))
    lines = to_py(sess.lua.eval("(function() return { " + ", ".join(f"MOCK.system_at({x:.3f}, {y:.3f})" for x, y in pts) + " } end)()")) or []
    return [p for _, p in sorted(zip(lines, pts), key=lambda t: (t[0], t[1][0], t[1][1]))]


def names_x(sess):
    """a screen x on the staves' names: the long view's names column, or (the engine off, pages) the
    first line's own names, left of its music"""
    return sess.lua.eval('(require("score_where").system_rect(MOCK.system_of_first())) + 4')


def bar_point(sess, b, at=0.75, staff=1, dy=2):
    """a screen point in bar b (1-based) on a staff, `at` of the way along the bar, dy spaces below its
    top line: from the layout (the long view's or the pages')"""
    return tuple(to_py(sess.lua.eval(f"""(function()
      local st, PV
      for i = 1, 255 do
        local n, v = debug.getupvalue(MOCK.deferred, i)
        if not n then break end
        if n == "st" then st = v elseif n == "PV" then PV = v end
      end
      local m = st.layout.measures[{b}]
      local x, y = require("score_where").screen_of(m.x + m.w * {at}, st.layout.staves[{staff}].top + {dy})
      return {{ x, y }}
    end)()""")))


def staff_tops(sess):
    """each staff's top line on the screen (the first line of bars), from the layout"""
    return to_py(sess.lua.eval("""(function()
      local st, PV
      for i = 1, 255 do
        local n, v = debug.getupvalue(MOCK.deferred, i)
        if not n then break end
        if n == "st" then st = v elseif n == "PV" then PV = v end
      end
      local out, x = {}, st.layout.measures[1] and st.layout.measures[1].x or 0
      for i, ls in ipairs(st.layout.staves) do local _, y = require("score_where").screen_of(x + 1, ls.top); out[i] = y end
      return out
    end)()""")) or []


def staff_cut(sess, i=1):
    """a screen height between staff i and the next (the first line of bars)"""
    tops = staff_tops(sess)
    sp = sess.lua.eval("(function() for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i) if not n then break end "
                       "if n == 'st' then return v.sp end end end)()")
    return (tops[i - 1] + 4 * sp + tops[i]) / 2


def frame_ops_e(sess):
    sess.idle()
    sess.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
    return to_py(sess.mock.ops) or []


TOOLBAR = 94                                            # the ribbon's height


def toolbar_button(sess, prefix):
    """a Lua snippet putting the mouse on the ribbon, found by its label: a tab ("Score"), else a button of
    the tab shown ("Follow")"""
    sess.idle()
    sess.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
    texts = [o for o in to_py(sess.mock.ops) or [] if o["op"] == "text"]
    label = prefix.strip()                              # (the ribbon's drawn last, over the score)
    b = ([o for o in texts if o["y"] < 30 and o["s"] == label] or
         [o for o in reversed(texts) if 30 <= o["y"] < TOOLBAR and o["s"].startswith(label)])[0]
    return f"gfx.mouse_x, gfx.mouse_y = {b['x'] + 3:.2f}, {b['y'] + 3:.2f}; "


def menu_cap(sess):
    """a Lua snippet pressing the mouse to open the menu of the tab toolbar_button found: a right-click"""
    return "gfx.mouse_cap = 2"


def score_button(sess):
    """a Lua snippet putting the mouse on the toolbar's Score button (found by its label)"""
    return toolbar_button(sess, "Score ")


def toolbar_pick(sess, prefix, label, header=None):
    """open the toolbar menu `prefix` and choose its item `label` (in submenu `header`): its number"""
    sess.frame(toolbar_button(sess, prefix) + "MOCK.menu_choice = 0; " + menu_cap(sess)); sess.frame("gfx.mouse_cap = 0"); sess.idle()
    n, inside, num = 0, header is None, None
    for part in (sess.lua.eval("MOCK.last_menu") or "").split("|"):
        if part.startswith(">"):
            inside = header is not None and part[1:].startswith(header)
            continue
        if part == "":
            continue
        n += 1
        if inside and part.lstrip("<!#").startswith(label) and num is None:
            num = n
        if part.lstrip("!#").startswith("<"):               # (a submenu's last item: back in the menu)
            inside = header is None
    sess.frame(toolbar_button(sess, prefix) + f"MOCK.menu_choice = {num or 0}; " + menu_cap(sess)); sess.frame("gfx.mouse_cap = 0"); sess.idle()
    return num


def page_heads(sess):
    """page mode: the noteheads' screen positions (drawn into the lines' images; with the engine
    off, by the native view: Session.heads)"""
    return sess.heads()


def menu_number_of(menu, label):
    n = 0
    for part in menu.split("|"):
        if part == "" or part.startswith(">"):
            continue
        n += 1
        if part.lstrip("<!#").startswith(label):
            return n




def pal(group, row, col):
    """the centre of a note palette button: groups 1 values (whole half / quarter 8th / 16th 32nd /
    64th rest / dot triplet / voices in row 6 / double-dot), 2 accidentals (sharp flat / double sharp double flat / natural respell),
    3 dynamics (ppp pp / p mp / mf f / ff fff / fp sfz / cresc. dim.), 4 beams (together break / over rests flags / auto)"""
    y0 = TOOLBAR + 6 + [0, 7, 10, 16][group - 1] * 30 + (group - 1) * 13
    return (20.5 if col == 1 else 58.5, y0 + (row - 1) * 30 + 13)


# The Link mode's Push (MIDI_PROFILES.md step 5): a note's played tweaks in the piano roll stay
# performance whatever their size, the written layer as the score has it (#31). In Bidirectional,
# the default, a tweak rounding to another 32nd is the score's (tests/test_lanes.py): the sessions
# that check tweaks kept apart are in Push. (Without the notation lanes the mode changes nothing.)
PUSH = '\nMOCK.ext["ScoreEditor/link"] = "push"\n'

SETUP = """
local Q = 960
local notes = {}
for i, p in ipairs({ 72, 74, 76, 77, 79, 81, 83, 84 }) do notes[#notes + 1] = { (i - 1) * Q, i * Q, p, false } end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 8, notes = notes, ccs = {} } } } }, { 1 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""


def main():
    s = Session(SETUP)
    heads = s.heads()
    check("found the 8 noteheads on screen", len(heads) == 8, len(heads))

    # select notes 1-2 (click, shift+click) and add a slur, f, crescendo
    s.click(heads[0])
    s.click(s.heads()[1], cap=1 | 8)
    sel = [n for n in to_py(s.notes()) if n[3]]
    check("click + shift-click selected notes 1 and 2", [n[0] for n in sel] == [0, 960], sel)
    s.keys(ord("s"))
    s.keys(CTRL_E, menu=7)                                   # "#Dynamic" title + ppp..f -> 7 = f
    s.keys(ord("h"))
    cc19, cc11 = s.ccs(19), s.ccs(11)
    check("slur written as CC19 1 (at the item's start: its first note's there, it can't be earlier) ... 0",
          [c[2] for c in cc19] == [1, 0] and cc19[0][0] == 0 and cc19[1][0] == 1919, cc19)
    check("f + crescendo written to CC11 (linear ramp from the f to an implied ff)",
          len(cc11) == 2 and cc11[0][2] == 96 and cc11[0][3] == 1 and cc11[1][2] == 113, cc11)

    # right-click note 4 -> Articulation > Staccato (first menu item)
    s.lua.execute("MOCK.menu_choice = 'Articulation>Staccato'")
    x, y = s.heads()[3]
    s.frame(f"gfx.mouse_x, gfx.mouse_y = {x:.2f}, {y:.2f}; gfx.mouse_cap = 2")
    s.frame("gfx.mouse_cap = 0")
    s.idle()
    cc15 = s.ccs(15)
    check("staccato on note 4 only: CC15 3 before it, back to 0 before note 5",
          [(c[0], c[2]) for c in cc15] == [(2879, 3), (3839, 0)], cc15)

    # select note 5 (G5) and enter C, D in note input (quarter notes) right after it; like Sibelius
    # each letter takes the nearest octave: C6 (5 semitones up) then D6
    s.click(s.heads()[4])
    s.keys(ord("5"), cap=16)                                 # Alt+5: quarter notes
    s.keys(ord("n"))
    s.keys(ord("c"))
    s.keys(ord("d"))
    s.keys(27)                                               # Esc: leave note input
    notes = to_py(s.notes())
    added = sorted((n[0], n[2]) for n in notes if (n[0], n[2]) in ((4800, 84), (5760, 86)))
    check("note input added C6 and D6 after the selected G5", added == [(4800, 84), (5760, 86)], added)
    lane = sorted((c[0], c[2]) for c in s.ccs(15))
    state = [v for t, v in lane if t <= 4800 - 1]
    check("notes added later don't inherit note 4's staccato", state[-1:] == [0], lane)

    # select note 8 (C6, last head) and delete it
    before = len(to_py(s.notes()))
    s.click(s.heads()[-1])
    s.keys(DELETE)
    notes = to_py(s.notes())
    check("Delete removed the selected note", len(notes) == before - 1 and not any(n[0] == 6720 and n[2] == 84 for n in notes),
          (before, len(notes)))

    # select note 1, transpose up, make it an eighth note
    s.click(s.heads()[0])
    s.keys(UP, cap=8)                                    # Shift+Up: a semitone
    s.keys(ord("4"), cap=16)                                 # Alt+4: eighth note
    first = [n for n in to_py(s.notes()) if n[0] == 0][0]
    check("Up transposed note 1 by a semitone, 4 made it an eighth", first[2] == 73 and first[1] == 480, first)

    undo = to_py(s.mock.undo) or []
    check("each edit is one named undo step",
          {"Score Editor: slur", "Score Editor: dynamic f", "Score Editor: crescendo", "Score Editor: staccato",
           "Score Editor: insert note", "Score Editor: delete notes", "Score Editor: transpose",
           "Score Editor: note value"} <= set(undo), undo)

    # number keys: the interval above the highest selected note (Shift: below the lowest), diatonic;
    # the new note is selected, so pressing again stacks another. QWERTY Shift+4 is "$", AZERTY 3 is '"'
    s = Session(SETUP)
    s.click(s.heads()[0])                                    # C5 at 0
    def at0():
        return sorted((n[2], n[3]) for n in to_py(s.notes()) if n[0] == 0)
    s.keys(ord("3"))
    check("3 adds a third above (E5), selected instead of C5", at0() == [(72, 0), (76, 1)], at0())
    s.keys(34)                                               # AZERTY top-row 3, no Shift
    check("again: G5 above the new E5", at0() == [(72, 0), (76, 0), (79, 1)], at0())
    s.keys(36, cap=8)                                        # QWERTY Shift+4 = "$": a fourth below G5
    check("Shift+4: D5, a fourth below the lowest selected note", at0() == [(72, 0), (74, 1), (76, 0), (79, 0)], at0())
    s.keys(ord("8"), cap=8)                                  # AZERTY Shift+8 / numpad: an octave below D5
    first = [n for n in to_py(s.notes()) if n[0] == 0 and n[2] == 62]
    check("Shift+8: an octave below, with the chord's length", len(first) == 1 and first[0][1] == 960 and first[0][3], first)
    check("adding intervals is one undo step each", (to_py(s.mock.undo) or []).count("Score Editor: add interval above") == 2
          and (to_py(s.mock.undo) or []).count("Score Editor: add interval below") == 2, to_py(s.mock.undo))
    s.keys(ord("4"), cap=16)                                 # Alt+4 still sets the value: eighth
    check("Alt+4 makes the selected note an eighth", [n for n in to_py(s.notes()) if n[2] == 62][0][1] == 480, to_py(s.notes())[:5])

    # an added interval has the value the score shows for its note, also when that note's MIDI was
    # tweaked in the piano roll (C5 played 20 ticks late, 600 long: still a quarter in the score)
    s = Session(SETUP + PUSH)
    s.lua.execute("local N = MOCK.tracks[1].items[1].notes; N[1][1] = 20; N[1][2] = 620; MOCK.state_count = MOCK.state_count + 1")
    s.idle(3)
    s.click(s.heads()[0])
    s.keys(ord("3"))
    s.keys(ord("3"))                                         # and a third above the new E5
    at_start = [(n["s"], n["e"] - n["s"], n["p"]) for n in to_py(s.lua.eval(
        '(function() local o = {} for _, n in ipairs((require("score_reads").notes(0, MOCK.tracks[1]))) do '
        'o[#o + 1] = { s = n.s, e = n.e, p = n.p } end return o end)()')) if n["s"] < 960]
    played = sorted((n[0], n[1], n[2]) for n in to_py(s.notes()) if n[0] < 960)
    check("3, 3 on a quarter whose MIDI was tweaked: E5 and G5 are quarters too, and play like the C5",
          sorted(at_start) == [(0, 960, 72), (0, 960, 76), (0, 960, 79)] and played == [(20, 620, 72), (20, 620, 76), (20, 620, 79)],
          (at_start, played))

    # staccato plays short: the MIDI note gets half its written value (staccatissimo a quarter), the
    # written value is kept with the take, so the score still shows it; edits keep the two in step.
    # note menu: 1 staccato, 2 staccatissimo, 6 clear articulations
    s = Session(SETUP)

    def note_menu(idx, choice):                              # (choice: a label, "Articulation>Staccato")
        s.lua.execute(f"MOCK.menu_choice = '{choice}'")
        x, y = s.heads()[idx]
        s.frame(f"gfx.mouse_x, gfx.mouse_y = {x:.2f}, {y:.2f}; gfx.mouse_cap = 2")
        s.frame("gfx.mouse_cap = 0")
        s.idle()

    def midi(start):
        return [(n[1] - n[0], n[2]) for n in to_py(s.notes()) if n[0] == start]

    def shown(start):                                        # what the score reads: (length, pitch)
        ns = to_py(s.lua.eval('(function() local o = {} for _, n in ipairs(require("score_reads").notes(0, MOCK.tracks[1])) do o[#o + 1] = { s = n.s, e = n.e, p = n.p } end return o end)()'))
        return [(n["e"] - n["s"], n["p"]) for n in ns if n["s"] == start]

    note_menu(3, 'Articulation>Staccato')                                          # note 4 (F5 at 2880): staccato
    check("staccato: the MIDI note plays half its value", midi(2880) == [(480, 77)], midi(2880))
    check("staccato: the score still shows a quarter", shown(2880) == [(960, 77)], shown(2880))
    s.keys(ord("6"), cap=16)                                 # Alt+6: half note (note 4 still selected)
    check("a staccato note made a half note plays a quarter, shows a half", midi(2880) == [(960, 77)] and shown(2880) == [(1920, 77)],
          (midi(2880), shown(2880)))
    s.keys(UP, cap=8)                                    # Shift+Up: a semitone
    check("transposing keeps the written value", midi(2880) == [(960, 78)] and shown(2880) == [(1920, 78)], (midi(2880), shown(2880)))
    s.keys(ord("3"))                                         # a third above: the chord note plays like it
    check("an interval added to a staccato note plays and shows like it",
          sorted(midi(2880)) == [(960, 78), (960, 81)] and sorted(shown(2880)) == [(1920, 78), (1920, 81)], (midi(2880), shown(2880)))
    s.click(s.heads()[4])                                    # back to the F# alone (the chord's lower head)
    note_menu(4, 'Articulation>Staccatissimo')                                          # staccatissimo: a quarter of the written half
    check("staccatissimo plays a quarter of the written value", (480, 78) in midi(2880) and (1920, 78) in shown(2880),
          (midi(2880), shown(2880)))
    note_menu(4, 'Articulation>Clear articulations')                                          # clear articulations
    check("clearing the articulation plays the whole value again", (1920, 78) in midi(2880) and (1920, 78) in shown(2880)
          and not any(c[2] for c in s.ccs(15)), (midi(2880), s.ccs(15)))
    written = s.lua.eval("MOCK.tracks[1].items[1].take.ext['P_EXT:ScoreEditor.written']") or ""
    check("the take keeps written values only for shortened notes (the A)", written == "2880:81:1920:960", written)
    s.click(s.heads()[3])
    s.click(s.heads()[4], cap=1 | 8)
    s.keys(DELETE)
    written = s.lua.eval("MOCK.tracks[1].items[1].take.ext['P_EXT:ScoreEditor.written']") or ""
    check("deleting notes drops their written values", "2880:78" not in written and "2880:81" not in written, written)

    # Legacy fix-up: staccato notes that play their whole value (drawn in the MIDI editor)
    # get their short length once their profile is picked; notes no longer staccato get their whole value back
    PROFILE = """MOCK.ext["ScoreEditor/notation_lanes"] = "1"; MOCK.tracks[1].ext["P_EXT:ScoreEditor.midi_profile"] = "Sample"
      for i = 1, 255 do
        local n, v = debug.getupvalue(MOCK.deferred, i)
        if not n then break end
        if n == "PV" then v.act("profile_changed", { tracks = { 0 } }) end
      end"""                                                             # (MIDI Setup: the profile picked)
    LEGACY = SETUP.replace("ccs = {}", "ccs = { {959, 15, 3, 0}, {2879, 15, 0, 0} }")
    s = Session(LEGACY)
    s.lua.execute(PROFILE)
    lens = [n[1] - n[0] for n in sorted(to_py(s.notes()))]
    check("staccato length fix-up: notes 2-3 (staccato) now play an eighth, the rest unchanged",
          lens == [960, 480, 480, 960, 960, 960, 960, 960], lens)
    shown_lens = [n["e"] - n["s"] for n in to_py(s.lua.eval('(function() local o = {} for _, n in ipairs(require("score_reads").notes(0, MOCK.tracks[1])) do o[#o + 1] = { s = n.s, e = n.e, p = n.p } end return o end)()'))]
    check("...and the score still shows quarters", shown_lens == [960] * 8, shown_lens)

    # deleting the staccato dot gives the note its whole value back
    MARK1 = SETUP.replace("ccs = {}", "ccs = { {959, 15, 3, 0}, {1919, 15, 0, 0} }")
    s = Session(MARK1)
    s.lua.execute(PROFILE)
    check("(setup: note 2 plays short)", [n[1] - n[0] for n in sorted(to_py(s.notes()))][1] == 480)
    s.idle()
    s.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
    dotops = [o for o in (to_py(s.mock.ops) or []) if o["op"] == "text" and o["face"] == "Leland" and o["s"] == AUG_DOT and o["x"] > SCORE_LEFT]
    if dotops:
        d = dotops[0]
        s.click((d["x"] + 2, d["y"] + _music_ascent * d["size"] - 1))
        s.keys(DELETE)
    check("deleting the staccato dot: note 2 plays a quarter again", [n[1] - n[0] for n in sorted(to_py(s.notes()))][1] == 960
          and not (s.lua.eval("MOCK.tracks[1].items[1].take.ext['P_EXT:ScoreEditor.written']") or ""), to_py(s.notes())[:3])

    # rests of any value: in note input 0 puts a rest of the current value at the caret, clearing
    # the notes there; 0 (or the palette's rest) on selected notes leaves rests in their place
    s = Session(SETUP)
    s.click(s.heads()[1])                                    # D5 at 960: note input goes on after it
    s.keys(ord("n"))
    s.keys(ord("6"))                                         # half note value (plain number in note input)
    s.keys(ord("0"))                                         # a half rest from 1920: notes 3 and 4 go
    starts = sorted(n[0] for n in to_py(s.notes()))
    check("note input: 0 puts a half rest at the caret, clearing notes 3 and 4", starts == [0, 960, 3840, 4800, 5760, 6720], starts)
    s.keys(ord("4"), ord("c"))                               # the caret moved past the rest: C5 as an eighth at 3840
    added = [n for n in to_py(s.notes()) if n[0] == 3840 and n[2] == 72]
    check("...and the caret moved past it", len(added) == 1 and added[0][1] == 3840 + 480, to_py(s.notes()))
    s.keys(27)
    s.click(s.heads()[0])
    pal_rest = pal(1, 4, 2)                                  # the palette's rest button
    s.click(pal_rest)
    check("palette rest on a selected note: a rest in its place", 0 not in [n[0] for n in to_py(s.notes())], to_py(s.notes())[:3])

    lua3 = runtime()
    lua3.execute(f"MOCK = dofile([[{MOCK}]])")
    lua3.execute("""
      MOCK.setup({ { name = "Piano", items = { { pos = 0, len = 8, notes = {
        { 0, 1920, 72 }, { 0, 1920, 48 }, { 1920, 2400, 74 }, { 2880, 3840, 76 } } } } } }, {})
      MOCK.tracks[1].items[1].take.ext = { ['P_EXT:ScoreEditor.written'] = "1920:74:960:480" }   -- a staccato quarter
      local input = require("score_input")
      input.rest(MOCK.tracks[1], 960, 960)                                       -- upper staff, beat 2
      input.rest(MOCK.tracks[1], 2400, 960)                                      -- upper staff, 2400-3360
    """)
    notes = sorted((n[0], n[1], n[2]) for n in to_py(lua3.eval("MOCK.tracks[1].items[1].notes")))
    check("a rest cuts the note sounding into it, on its own staff only", (0, 960, 72) in notes and (0, 1920, 48) in notes, notes)
    check("a staccato note cut by a rest keeps its share; a note starting in the rest goes",
          (1920, 2160, 74) in notes and not any(n[0] == 2880 for n in notes)
          and lua3.eval("MOCK.tracks[1].items[1].take.ext['P_EXT:ScoreEditor.written']") == "1920:74:480:240", notes)

    # hairpins: H / Shift+H draw a hairpin over the selection without inventing dynamics (the levels
    # its ends imply are written one off the markings' values); a dynamic written at its end is its goal
    def drawn_dyns(sess):
        sess.idle()
        sess.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
        ops = to_py(sess.mock.ops) or []
        dyn = [o["s"] for o in sorted(ops, key=lambda o: o.get("x", 0)) if o["op"] == "text" and o["face"] == "Leland Text" and o["x"] > SCORE_LEFT]
        pins = [o for o in ops if o["op"] == "line" and o["y1"] != o["y2"] and o["x1"] != o["x2"] and o["x1"] > SCORE_LEFT and o["y1"] > TOOLBAR]
        return dyn, len(pins)

    s = Session(SETUP)
    s.click(s.heads()[1])
    s.click(s.heads()[4], cap=1 | 8)
    s.keys(ord("h"))
    dyn, pins = drawn_dyns(s)
    check("crescendo with no dynamics around: a hairpin, no marking added", dyn == [] and pins == 2, (dyn, pins, s.ccs(11)))
    s.click(s.heads()[5])
    s.click(s.heads()[7], cap=1 | 8)
    s.keys(ord("H"), cap=8)
    dyn, pins = drawn_dyns(s)
    check("then a diminuendo: two hairpins, still no marking", dyn == [] and pins == 4, (dyn, pins, s.ccs(11)))

    # click a hairpin to select it; Delete takes it away (its implied end level too)
    s.idle()
    s.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
    lines = [o for o in to_py(s.mock.ops) or [] if o["op"] == "line" and o["y1"] != o["y2"] and o["x1"] != o["x2"] and o["x1"] > SCORE_LEFT
             and o["y1"] > TOOLBAR]
    first = min(lines, key=lambda o: o["x1"])
    s.click(((first["x1"] + first["x2"]) / 2, (first["y1"] + first["y2"]) / 2))
    s.keys(DELETE)
    lane11 = [(c[0], c[2], c[3]) for c in sorted(s.ccs(11))]
    dyn, pins = drawn_dyns(s)
    check("Delete on a selected crescendo: gone (no ramp, no implied end), the diminuendo stays",
          lane11[:1] == [(959, 81, 0)] and not any(t == 3839 for t, _, _ in lane11) and pins == 2 and dyn == [], (lane11, pins, dyn))

    s = Session(SETUP.replace("ccs = {}", "ccs = { {959, 11, 49, 0}, {1919, 11, 70, 0}, {3839, 11, 112, 0} }"))
    s.click(s.heads()[1])                                    # p on note 2, a stray point on note 3, ff on note 5
    s.click(s.heads()[4], cap=1 | 8)
    s.keys(ord("h"))
    lane11 = [(c[0], c[2]) for c in sorted(s.ccs(11))]
    dyn, pins = drawn_dyns(s)
    check("crescendo from a p to a written ff: ramps to it, the point inside goes, both markings stay",
          lane11 == [(959, 49), (3839, 112)] and dyn == [DYN_P, DYN_FF] and pins == 2, (lane11, dyn, pins))

    # sustain pedal: P puts it down just before the first selected note and up just before the last
    # one ends ("Ped." ... star under the staff); P again takes it off; a pedal mark can be deleted
    def pedal_marks(sess):
        sess.idle()
        sess.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
        ops = to_py(sess.mock.ops) or []
        return [(o["s"], o["x"], o["y"] + _music_ascent * o["size"]) for o in ops     # (glyph, x, baseline)
                if o["op"] == "text" and o["face"] == "Leland" and o["s"] in (PEDAL_PED, PEDAL_UP) and o["x"] > SCORE_LEFT]

    s = Session(SETUP)
    s.click(s.heads()[1])
    s.click(s.heads()[3], cap=1 | 8)
    s.keys(ord("p"))
    lane64 = [(c[0], c[2]) for c in sorted(s.ccs(64))]
    marks = pedal_marks(s)
    check("P: pedal down before note 2, up before note 4 ends", lane64 == [(959, 127), (3839, 0)], lane64)
    check("Ped. and the release star drawn under the staff", [m[0] for m in marks] == [PEDAL_PED, PEDAL_UP] and marks[0][2] > s.heads()[0][1],
          marks)
    s.keys(ord("p"))
    check("P again on the pedalled notes: the pedal comes off", not any(v for _, v in sorted((c[0], c[2]) for c in s.ccs(64))[:-1]),
          s.ccs(64))
    s = Session(SETUP.replace("ccs = {}", "ccs = { {959, 64, 127, 0}, {3839, 64, 0, 0} }"))
    m = pedal_marks(s)[0]
    s.click((m[1] + 5, m[2] - 3))                            # on the Ped. glyph, just above its baseline
    s.keys(DELETE)
    check("clicking Ped. + Delete removes the pedal", s.ccs(64) == [] and pedal_marks(s) == [], (s.ccs(64), pedal_marks(s)))
    PIANO_PED = """
MOCK.setup({ { name = "Piano", items = { { pos = 0, len = 8, notes = { {0, 960, 72}, {0, 960, 48}, {960, 1920, 76}, {960, 1920, 43} },
  ccs = { {0, 64, 127, 0}, {1900, 64, 0, 0} } } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    s = Session(PIANO_PED)
    marks = pedal_marks(s)
    heads = s.heads()
    check("grand staff: the pedal marks go under the lower staff", len(marks) == 2 and min(m[2] for m in marks) > max(h[1] for h in heads),
          (marks, heads))

    PIANO_DYN = """
MOCK.setup({ { name = "Piano", items = { { pos = 0, len = 8, notes = { {0, 960, 72}, {0, 960, 48}, {960, 1920, 76}, {960, 1920, 43} },
  ccs = %s } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    def capture(sess):
        sess.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                         'if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end')
    def grand_dyn(sess):
        capture(sess)
        return to_py(sess.lua.eval("""(function()
          local out = {}
          for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {})) do
            if m.kind == "dyn" then out[#out + 1] = { staff = m.staff, tick = m.tick, label = m.label } end
          end
          return out
        end)()"""))
    s = Session(PIANO_DYN % "{ {0, 11, 96, 0} }")
    dyns = grand_dyn(s)
    check("grand staff: an unassigned dynamic is shared but drawn once on the upper staff",
          dyns == [{"staff": 1, "tick": 0, "label": "f"}], dyns)
    s = Session(PIANO_DYN % "{}")
    hs = s.heads()
    mid = (min(h[1] for h in hs) + max(h[1] for h in hs)) / 2       # (the lower staff's: below the middle)
    lower = [h for h in hs if h[1] > mid]
    s.click(lower[0])
    s.keys(CTRL_E, menu=3)
    dyns = grand_dyn(s)
    owner_ticks = s.lua.eval('MOCK.tracks[1].ext["P_EXT:ScoreEditor.dynamics_staff"]')
    check("grand staff: a dynamic created from the lower staff is explicitly owned by the lower staff",
          dyns == [{"staff": 2, "tick": 0, "label": "pp"}] and owner_ticks == "0:2;",
          (dyns, owner_ticks))

    # A split-hand piano's dynamic belongs to the hand whose track supplied the CC, not always
    # the upper staff. It remains attached there after a manual lift and a staff-spacing change.
    DYNAMIC_HANDS = """
MOCK.setup({
  { name = "Piano" },
  { name = "R.H.", parent = 1, items = { { pos = 0, len = 8, notes = { {0, 960, 72}, {960, 1920, 76} }, ccs = {} } } },
  { name = "L.H.", parent = 1, items = { { pos = 0, len = 8, notes = { {0, 960, 48}, {960, 1920, 43} }, ccs = {} } } },
}, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    dh = Session(DYNAMIC_HANDS)
    dh.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                   'if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end')
    def hand_dynamic():
        return to_py(dh.lua.eval("""(function()
            local lay = MOCK.ST.layout
            for _, m in ipairs(require("score_query").marks(lay, {})) do
              if m.kind == "dyn" and m.tick == 0 then
                return { staff = m.staff, x = (m.x1 + m.x2) / 2, y = (m.y1 + m.y2) / 2,
                         top = lay.staves[m.staff].top }
              end
            end
          end)()"""))
    dh.click(dh.heads()[1])
    dh.keys(CTRL_E, menu=3)
    lower_dyn = hand_dynamic()
    dyn_xy = to_py(dh.lua.eval(f'require("score_where").screen_of({lower_dyn["x"]}, {lower_dyn["y"]})'))
    dh.click(tuple(dyn_xy))
    dh.drag(tuple(dyn_xy), (dyn_xy[0], dyn_xy[1] + 2 * dh.lua.eval("MOCK.ST.sp")))
    dh.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                   'if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end')
    lifted_dyn = hand_dynamic()
    lower_offset = dh.lua.eval('MOCK.tracks[3].ext["P_EXT:ScoreEditor.marks_dy"]')
    dh.lua.execute('MOCK.tracks[2].ext["P_EXT:ScoreEditor.gap"] = "2"; MOCK.reread()')
    dh.idle(4)
    spaced_dyn = hand_dynamic()
    owner_ticks = dh.lua.eval('MOCK.tracks[3].ext["P_EXT:ScoreEditor.dynamics_staff"]')
    check("split-hand piano: lower-track dynamic is on the lower staff and follows its manual lift and spacing",
          lower_dyn and lower_dyn["staff"] == 2 and lifted_dyn["staff"] == 2 and spaced_dyn["staff"] == 2
          and lower_offset == "dyn:0:pp=2;"
          and owner_ticks == "0;"
          and abs(spaced_dyn["top"] - lifted_dyn["top"] - 2) < 1e-6
          and abs((spaced_dyn["y"] - lifted_dyn["y"]) - (spaced_dyn["top"] - lifted_dyn["top"])) < 1e-6,
          (lower_dyn, lifted_dyn, spaced_dyn, lower_offset, owner_ticks))

    # unpitched percussion: a one-line staff (notes on the line, stems up, no key), new notes play
    # the instrument's note whatever the letter or height
    t = runtime()
    PERC = """
local Q = 960
MOCK.setup({
  { name = "Flute", items = { { pos = 0, len = 8, notes = { {0, Q, 75, false}, {Q, 2 * Q, 70, false}, {2 * Q, 3 * Q, 63, false} } } } },
  { name = "Triangle", items = { { pos = 0, len = 8, notes = { {0, Q, 81, false}, {Q, Q + Q // 2, 81, false}, {Q + Q // 2, 2 * Q, 81, false} } } } },
}, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    s = Session(PERC)
    s.idle()
    s.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
    ops = to_py(s.mock.ops) or []
    heads = s.heads()
    cut = staff_cut(s)                                        # (between the flute's staff and the triangle's)
    tri = [h for h in heads if h[1] > cut]                   # the triangle's noteheads (lower staff)
    long_lines = sorted({round(o["y"]) for o in ops if o["op"] == "rect" and o["w"] > 300 and o["h"] <= 2})
    lower = [y for y in long_lines if y > max(h[1] for h in heads if h[1] <= cut) + 30]
    check("triangle: one staff line, every notehead on it", len(lower) == 1 and len(tri) == 3
          and all(abs(h[1] - lower[0]) <= 1.5 for h in tri), (lower, tri))
    flats = [o for o in ops if o["op"] == "text" and o["face"] == "Leland" and o["s"] == FLAT and o["x"] > SCORE_LEFT]
    check("no key signature on the triangle (the flute's three flats only)", len(flats) == 3 and all(o["y"] < cut for o in flats),
          [(round(o["x"]), round(o["y"])) for o in flats])
    stems = [o for o in ops if o["op"] == "rect" and o["h"] > 15 and o["w"] <= 2 and abs(o["y"] + o["h"] - lower[0]) <= 3]
    check("triangle stems point up", len(stems) >= 3, len(stems))
    s.click(tri[-1])
    s.keys(ord("n"), ord("d"), ord("g"))                     # any letters: the triangle's note
    s.keys(27)
    added = sorted(n[2] for n in to_py(s.lua.eval("(function() local o = {} for _, n in ipairs(MOCK.tracks[2].items[1].notes) do o[#o + 1] = n end return o end)()")))
    check("note input on the triangle staff plays its note (81) whatever the letter", added == [81] * 5, added)
    # the clef menu turns any staff into a one-line percussion staff (clef 22: Percussion)
    s = Session(PERC)
    fl = s.heads()[0]
    s.lua.execute("MOCK.menu_choice = 22")
    s.frame(f"gfx.mouse_x, gfx.mouse_y = {names_x(s)}, {fl[1]:.2f}; gfx.mouse_cap = 2")
    s.frame("gfx.mouse_cap = 0")
    s.idle()
    check("clef menu: Percussion (one line)", s.lua.eval("MOCK.tracks[1].ext['P_EXT:ScoreEditor.clef']") == "percussion",
          s.lua.eval("MOCK.tracks[1].ext['P_EXT:ScoreEditor.clef']"))

    # clef changes anywhere: from a note (note menu, Clef from here) or at a beat (menu on an empty
    # staff); drawn smaller; the notes after it are placed by the new clef; click + Delete removes it
    def menu_id(menu, header, label):
        """the number REAPER gives `label` in submenu `header` (submenu headers and separators have none)"""
        n, inside = 0, False
        for part in menu.split("|"):
            if part.startswith(">"):
                inside = part[1:] == header or part[1:].startswith(header)
                continue
            if part == "":
                continue
            n += 1
            name = part.lstrip("<!#")
            if inside and name == label:
                return n
            if part.startswith("<"):
                inside = False
        return None

    def rclick(sess, xy, choice):
        sess.lua.execute(f"MOCK.menu_choice = {choice}")
        sess.frame(f"gfx.mouse_x, gfx.mouse_y = {xy[0]:.2f}, {xy[1]:.2f}; gfx.mouse_cap = 2")
        sess.frame("gfx.mouse_cap = 0")
        sess.idle()
        return sess.mock.last_menu or ""

    s = Session(SETUP)
    before = s.heads()
    menu = rclick(s, before[4], 0)                           # note 5 (G5, bar 2 beat 1): look at the menu
    rclick(s, s.heads()[4], menu_id(menu, "Clef from here", "Bass"))
    after = s.heads()
    ext = s.kept_clefs()
    check("note menu: bass clef from bar 2 (kept with the track)", ext == "4:bass", (ext, menu_id(menu, "Clef from here", "Bass")))
    # (relative to bar 1: the whole staff moves down to make room above it)
    rel = lambda hs: [h[1] - hs[0][1] for h in hs]
    check("the notes from bar 2 on are placed by the bass clef (12 steps higher), bar 1 unchanged",
          all(abs(a - b) < 0.5 for a, b in zip(rel(after)[:4], rel(before)[:4]))
          and all(abs((b - a) - 12 * 4.5) < 0.6 for a, b in zip(rel(after)[4:], rel(before)[4:])), (rel(before), rel(after)))
    s.idle()
    s.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
    ops = to_py(s.mock.ops) or []
    small = [o for o in ops if o["op"] == "text" and o["face"] == "Leland" and o["s"] == CLEF_F and o["x"] > SCORE_LEFT]
    full = [o for o in ops if o["op"] == "text" and o["face"] == "Leland" and o["s"] == CLEF_G and o["x"] > SCORE_LEFT]
    check("a smaller bass clef drawn at the start of bar 2", len(small) == 1 and small[0]["size"] < full[0]["size"]
          and before[3][0] < small[0]["x"] < after[4][0], [(o["x"], o["size"]) for o in small])
    # note input in bar 2 clicks by the bass clef: the middle line is D3
    lines = sorted({o["y"] for o in ops if o["op"] == "rect" and o["w"] > 300 and o["h"] <= 2 and o["y"] > TOOLBAR})
    mid_y = lines[2] + 0.5                                   # the staff's middle line
    s.click(after[5])
    s.keys(ord("n"))
    s.click((after[6][0], mid_y))
    added = [n[2] for n in to_py(s.notes()) if n[3]]
    check("note input after the change: the middle line is D3 (bass clef)", added == [50], added)
    s.keys(27)
    # click the small clef, Delete: gone
    s.click((small[0]["x"] + 6, small[0]["y"] + _music_ascent * small[0]["size"] - 4))
    s.keys(DELETE)
    check("click the clef change + Delete removes it", s.kept_clefs() == "", s.kept_clefs())
    # on an empty staff: the bar menu offers a clef change at the nearest beat (here beat 3 of bar 1)
    s = Session(SETUP.replace("notes = notes", "notes = { notes[1], notes[5] }"))   # bar 1: one note, then empty
    hs = s.heads()
    x3 = hs[0][0] + (hs[1][0] - hs[0][0]) * 0.55                # about beat 3 of bar 1
    menu = rclick(s, (x3, hs[0][1]), 0)
    label = next((p[1:] for p in menu.split("|") if p.startswith(">Clef from beat")), "")
    rclick(s, (x3, hs[0][1]), menu_id(menu, label, "Alto"))
    ext = s.kept_clefs()
    check("bar menu: alto clef from beat 3 of bar 1", label == "Clef from beat 3 of bar 1" and ext == "2:alto", (label, ext))

    # notes of one pitch never get mixed up: edits are written back in the raw MIDI, every touched
    # pitch's note-ons and note-offs replaced (strays included), none overlapping the next of its pitch
    def raw_pitch(sess, pitch, track=1, item=1):
        return to_py(sess.lua.eval(f"""(function()
            local take = MOCK.tracks[{track}].items[{item}].take
            local _, buf = reaper.MIDI_GetAllEvts(take, "")
            local out, pos, t = {{}}, 1, 0
            while pos + 8 <= #buf do
              local offs, flag, msg, np = string.unpack("<i4Bs4", buf, pos)
              pos, t = np, t + offs
              local st, d1, d2 = msg:byte(1), msg:byte(2), msg:byte(3)
              if d1 == {pitch} and (st & 0xF0 == 0x80 or st & 0xF0 == 0x90) then
                out[#out + 1] = {{ t, (st & 0xF0 == 0x90 and d2 > 0) and 1 or 0 }}
              end
            end
            return out end)()""")) or []

    STRAY = SETUP.replace("for i, p in ipairs({ 72, 74, 76, 77, 79, 81, 83, 84 })", "for i, p in ipairs({ 72, 72, 76, 77, 79, 81, 83, 84 })") \
        + "MOCK.tracks[1].items[1].raw_extra = { { t = 1500, flag = 0, msg = string.char(0x80, 72, 0), off = true } }\n"
    s = Session(STRAY)                                       # C5 C5 (back to back) ..., a stray C5 note-off at 1500
    s.click(s.heads()[1])
    s.keys(DELETE)                                           # delete the second C5
    ev = raw_pitch(s, 72)
    check("deleting one of two back-to-back C5s: the other keeps its own note-off, the stray goes",
          ev == [[0, 1], [960, 0]], ev)

    OVL = SETUP.replace("notes[#notes + 1] = { (i - 1) * Q, i * Q, p, false } end",
                        "notes[#notes + 1] = { (i - 1) * Q, i * Q, p, false } end; notes[#notes + 1] = { 0, 2 * Q, 74, false }")
    s = Session(OVL)                                         # a held D5 over C5 D5: the second D5 overlaps it
    s.click(s.heads()[2])                                    # the D5 at beat 2 (heads: C5+D5 chord, then D5)
    s.keys(UP, cap=8)                                    # Shift+Up: a semitone
    d5 = sorted((n[0], n[1], n[2]) for n in to_py(s.notes()) if n[2] in (74, 75))
    check("an overlapping pair is untangled before an edit: the held D5 cut where the next one started",
          d5 == [(0, 960, 74), (960, 1920, 75)], d5)

    RUNAWAY = SETUP.replace("for i, p in ipairs({ 72, 74, 76, 77, 79, 81, 83, 84 })", "for i, p in ipairs({ 72, 74, 76, 72, 79, 81, 72, 84 })") \
        .replace("notes[#notes + 1] = { (i - 1) * Q, i * Q, p, false } end",
                 "notes[#notes + 1] = { (i - 1) * Q, i * Q, p, false } end; notes[1][2] = 8 * Q")   # the first C5 runs to the end
    s = Session(RUNAWAY)
    s.keys(1, cap=4)                                         # every note a semitone up: the edit unties the take first
    s.keys(UP, cap=8)
    c5 = sorted((n[0], n[1]) for n in to_py(s.notes()) if n[2] == 73)
    check("an edit of a note running on: it is cut at the next of its pitch",
          c5 == [(0, 2880), (2880, 3840), (5760, 6720)], c5)

    # a keyboard instrument as a folder of hand tracks is one instrument: dynamics, hairpins and the
    # pedal written from either hand go to every hand's track (each plays them), and are shown once;
    # its key applies to both hands
    HANDS = """
local Q = 960
MOCK.setup({
  { name = "Harp" },
  { name = "R.H.", parent = 1, items = { { pos = 0, len = 8, notes = { {0, Q, 72, false}, {Q, 2 * Q, 76, false}, {2 * Q, 3 * Q, 79, false} }, ccs = {} } } },
  { name = "L.H.", parent = 1, items = { { pos = 0, len = 8, notes = { {0, 2 * Q, 48, false}, {2 * Q, 4 * Q, 43, false} }, ccs = %s } } },
}, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    def lane_of(sess, track, num):
        return sorted((c[0], c[2]) for c in to_py(sess.lua.eval(f"MOCK.tracks[{track}].items[1].ccs")) or [] if c[1] == num)

    s = Session(HANDS % "{}")
    hs = s.heads()
    lh = [h for h in hs if h[1] > staff_cut(s)]
    s.click(lh[0])                                           # an L.H. note
    s.keys(CTRL_E, menu=7)                                   # f
    dyns = drawn_dyns(s)[0]
    check("a dynamic given to an L.H. note: on both hands' tracks, shown once", lane_of(s, 2, 11) == [(0, 96)]
          and lane_of(s, 3, 11) == [(0, 96)] and dyns == [DYN_F], (lane_of(s, 2, 11), lane_of(s, 3, 11), dyns))
    s.click(s.heads()[0])                                    # R.H. notes 1-3: crescendo
    s.click(s.heads()[3], cap=1 | 8)
    s.keys(ord("h"))
    check("a hairpin over R.H. notes: the same ramp on L.H.", lane_of(s, 2, 11) == lane_of(s, 3, 11) and len(lane_of(s, 3, 11)) == 2,
          (lane_of(s, 2, 11), lane_of(s, 3, 11)))
    s.click(s.heads()[0])
    s.keys(ord("p"))
    check("a pedal on an R.H. note: on L.H. too", lane_of(s, 2, 64) == lane_of(s, 3, 64) and len(lane_of(s, 3, 64)) == 2,
          (lane_of(s, 2, 64), lane_of(s, 3, 64)))

    s = Session(HANDS % "{ {0, 11, 49, 0} }")                 # an older p on the L.H. track only
    dyns = drawn_dyns(s)[0]
    check("a dynamic stored on one hand only is shown", dyns == [DYN_P], dyns)
    s.idle()
    s.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
    p_op = [o for o in to_py(s.mock.ops) or [] if o["op"] == "text" and o["face"] == "Leland Text" and o["x"] > SCORE_LEFT][0]
    s.click((p_op["x"] + 4, p_op["y"] + _text_ascent * p_op["size"] - 3))
    s.keys(DELETE)
    check("...and deleting it removes it from both hands", lane_of(s, 2, 11) == [] and lane_of(s, 3, 11) == [] and drawn_dyns(s)[0] == [],
          (lane_of(s, 2, 11), lane_of(s, 3, 11)))
    # key signature from the R.H. staff menu (1 automatic, 2-16 Cb..C#: 9 = G major... count: Cb=2 ... C=9, G=10)
    s.lua.execute("MOCK.menu_choice = 10")
    y_rh = s.heads()[0][1]
    s.frame(f"gfx.mouse_x, gfx.mouse_y = {names_x(s)}, {y_rh:.2f}; gfx.mouse_cap = 2")
    s.frame("gfx.mouse_cap = 0")
    s.idle()
    keys = (s.lua.eval("MOCK.tracks[2].ext['P_EXT:ScoreEditor.key']"), s.lua.eval("MOCK.tracks[3].ext['P_EXT:ScoreEditor.key']"))
    check("a key set on one hand applies to both", keys[0] == keys[1] == "1", keys)

    # an instrument may not follow the dynamics CC (a Kontakt piano):
    # a dynamic also sets the velocity of the notes from there to the next dynamic (both hands); a
    # hairpin ramps them
    def vels(sess, track):
        return [(n[0], n[4] if len(n) > 4 and n[4] else 100) for n in sorted(to_py(sess.lua.eval(
            f"(function() local o = {{}} for _, n in ipairs(MOCK.tracks[{track}].items[1].notes) do o[#o + 1] = {{ n[1], n[2], n[3], n[4] or false, n[5] or 100 }} end return o end)()")))]

    s = Session(HANDS % "{}")
    rh = lambda: [h for h in s.heads() if h[1] < staff_cut(s)]       # the R.H. noteheads (upper staff)
    s.click(rh()[1])                                         # R.H. note 2 (beat 2)
    s.keys(CTRL_E, menu=3)                                   # pp
    check("pp on a Kontakt piano: R.H. notes from there play at 33, the earlier one unchanged",
          vels(s, 2) == [(0, 100), (960, 33), (1920, 33)], vels(s, 2))
    check("...and the L.H. notes from there too", vels(s, 3) == [(0, 100), (1920, 33)], vels(s, 3))
    check("...and the pp is shown", drawn_dyns(s)[0] == [DYN_PP], drawn_dyns(s)[0])
    s.click(rh()[0])                                         # R.H. notes 1-3: crescendo p -> (implied) mp
    s.click(rh()[2], cap=1 | 8)
    s.keys(CTRL_E, menu=4)                                   # p on note 1
    s.keys(ord("h"))
    v = [x[1] for x in vels(s, 2)]
    check("a hairpin ramps the velocities of the notes under it", v[0] == 49 and v[0] < v[1] < v[2], vels(s, 2))
    # tremolo (note menu, Tremolo): CC102 strokes on the selected notes only, drawn across the stem;
    # click + Delete takes it away
    def strokes(sess):
        sess.idle()
        sess.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
        return [o for o in to_py(sess.mock.ops) or [] if o["op"] == "tri" and min(o["pts"][1::2]) > TOOLBAR]   # (not the toolbar's)

    s = Session(SETUP)
    base_tri = len(strokes(s))
    menu = rclick(s, s.heads()[2], 0)
    rclick(s, s.heads()[2], menu_id(menu, "Tremolo", "3 strokes (unmeasured)"))
    cc102 = sorted((c[0], c[2]) for c in s.ccs(102))
    tri = strokes(s)
    check("Tremolo, 3 strokes on note 3: CC102 3 before it, back to 0 after it; three strokes drawn",
          cc102 == [(1919, 3), (2879, 0)] and len(tri) - base_tri == 3, (cc102, len(tri) - base_tri))
    new = tri[base_tri:] if len(tri) > base_tri else tri
    xs = [p for o in new for p in o["pts"][0::2]]
    ys = [p for o in new for p in o["pts"][1::2]]
    s.click(((min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2))
    s.keys(DELETE)
    check("click the strokes + Delete: no tremolo", not any(v for _, v in sorted((c[0], c[2]) for c in s.ccs(102))) and
          len(strokes(s)) == base_tri, s.ccs(102))

    # bar selection: a click on the staff between notes selects the bar (its notes too), Shift+click
    # extends it, Left/Right move it (Shift: grow), edits keep the passage, Esc deselects
    def boxes(sess):
        sess.idle()
        sess.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
        return [o for o in to_py(sess.mock.ops) or [] if o["op"] == "rect" and o["f"] == 0
                and [round(v, 2) for v in o["c"]] == SEL + [0.9]]

    def selected_starts(sess, track=1):
        out = to_py(sess.lua.eval(f"""(function()
            local out = {{}}
            for _, it in ipairs(MOCK.tracks[{track}].items) do
              for _, n in ipairs(it.notes) do if n[4] then out[#out + 1] = n[1] end end
            end
            return out end)()""")) or []
        return sorted(out)

    s = Session(SETUP)
    h = s.heads()
    in_bar1 = ((h[0][0] + h[1][0]) / 2, h[0][1])               # the staff between notes 1 and 2
    in_bar2 = ((h[4][0] + h[5][0]) / 2, h[0][1])
    s.click(in_bar1)
    box = boxes(s)
    check("click between notes selects bar 1: its 4 notes, a blue box around them",
          selected_starts(s) == [0, 960, 1920, 2880] and len(box) == 1
          and box[0]["x"] < h[0][0] and h[3][0] < box[0]["x"] + box[0]["w"] < h[4][0], (selected_starts(s), box))
    s.click(in_bar2, cap=1 | 8)
    box = boxes(s)
    check("Shift+click in bar 2: bars 1-2, every note", selected_starts(s) == [i * 960 for i in range(8)]
          and len(box) == 1 and box[0]["x"] + box[0]["w"] > h[7][0], (selected_starts(s), box))
    s.keys(UP, cap=8)                                    # Shift+Up: a semitone
    pitches = sorted(n[2] for n in to_py(s.notes()))
    check("Up transposes the passage, which stays selected",
          pitches == [73, 75, 77, 78, 80, 82, 84, 85] and selected_starts(s) == [i * 960 for i in range(8)]
          and len(boxes(s)) == 1, (pitches, selected_starts(s)))
    s.keys(ord("3"))
    check("3 adds thirds to the whole passage, all of it still selected",
          len(to_py(s.notes())) == 16 and len(selected_starts(s)) == 16 and len(boxes(s)) == 1, len(selected_starts(s)))
    s.keys(27)
    check("Esc: nothing selected, no box", selected_starts(s) == [] and boxes(s) == [], selected_starts(s))

    # zooming: the box drawn on every frame (page mode left it out while zooming: it flickered)
    for page in ("0", "1"):
        # (where to click: from the same score drawn without the image, the notes on the screen)
        z = Session(SETUP + f'MOCK.ext["ScoreEditor/page"] = "{page}"\n')
        zh = z.heads() if page == "0" else page_heads(z)
        z = Session(SETUP + f'MOCK.ext["ScoreEditor/page"] = "{page}"\n')
        z.click(((zh[0][0] + zh[1][0]) / 2, zh[0][1]))
        counts = []
        for k in range(10):
            z.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.mouse_x, gfx.mouse_y = 600, 264; "
                    f"gfx.mouse_cap = 4; gfx.mouse_wheel = {120 if k < 5 else -120}")
            counts.append(len([o for o in to_py(z.mock.ops) or [] if o["op"] == "rect" and o["f"] == 0
                               and [round(v, 2) for v in o["c"]] == SEL + [0.9]]))
        z.lua.execute("gfx.mouse_cap = 0")
        check(f"zooming with a bar selected ({'page mode' if page == '1' else 'scroll view'}): its box drawn on every frame "
              "(no flicker)", counts == [1] * 10, counts)

    s = Session(SETUP)
    s.click(in_bar1)
    s.keys(1919379572)                                       # Right: bar 2
    check("Right moves the selection to bar 2", selected_starts(s) == [3840, 4800, 5760, 6720], selected_starts(s))
    s.keys(1818584692, cap=8)                                # Shift+Left: the end moves back a bar: bars 1-2
    check("Shift+Left grows it to bars 1-2 (anchor bar 2)", selected_starts(s) == [i * 960 for i in range(8)], selected_starts(s))
    s.keys(1919379572)                                       # Right: can't move past the last bar
    s.keys(27)
    s.click(in_bar2)
    s.keys(DELETE)
    left = sorted(n[0] for n in to_py(s.notes()))
    check("Delete empties bar 2 and keeps it selected", left == [0, 960, 1920, 2880] and len(boxes(s)) == 1, (left, boxes(s)))
    s.keys(ord("g"))                                         # a letter in an empty selected bar: input from its start
    s.keys(27)
    added = sorted((n[0], n[2]) for n in to_py(s.notes()) if n[0] >= 3840)
    check("G in the selected empty bar: a note at its start (note input)", [a[0] for a in added] == [3840], added)
    s.click(s.heads()[0])
    check("clicking a note ends the bar selection", boxes(s) == [] and selected_starts(s) == [0], selected_starts(s))
    s.click(s.heads()[0])
    s.click((in_bar1[0], in_bar1[1] + 120))                  # well below the staff: deselects, no bar
    check("a click off the staves deselects without a bar", boxes(s) == [] and selected_starts(s) == [], selected_starts(s))

    # the same bars across staves: click bar 1 of the flute, Shift+click bar 2 of the oboe
    TWO = """
local Q = 960
local function line(ps) local o = {} for i, p in ipairs(ps) do o[#o + 1] = { (i - 1) * Q, i * Q, p, false } end return o end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 12, notes = line({ 72, 74, 76, 77, 79, 81, 83, 84, 86, 88, 89, 91 }), ccs = {} } } },
             { name = "Oboe", items = { { pos = 0, len = 12, notes = line({ 65, 67, 69, 70, 72, 74, 76, 77, 79, 81, 82, 84 }), ccs = {} } } } }, { 1, 2 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    # a selected staff dragged down: the room between it and the staff above grows (the flute's
    # "gap", in spaces), the oboe drawn that much lower; one undo point; a sideways drag: a box
    g = Session(TWO)
    gh = g.heads()
    gob = gh[1::2]
    pt = ((gob[0][0] + gob[1][0]) / 2, gob[0][1])           # the oboe's staff, between its first notes
    g.click(pt)                                              # bar 1 of the oboe selected
    g.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "st" then MOCK.ST = v end end')
    sp = g.lua.eval("MOCK.ST.sp")
    before_y = g.heads()[1][1]
    g.drag(pt, (pt[0], pt[1] + 2 * sp))                      # down two spaces
    gap = g.lua.eval('MOCK.tracks[1].ext["P_EXT:ScoreEditor.gap"]')
    moved = g.heads()[1][1] - before_y
    undo = (to_py(g.mock.undo) or [])[-1:]
    sel_kept = g.lua.eval("MOCK.ST.sel_bars ~= nil")
    prefs = Session(TWO)
    prefs.lua.execute('MOCK.user_input = "6|1.5|4"')
    spacing_choice = toolbar_pick(prefs, "Layout ", "Page setup")
    check("Page setup configures and persists staff size plus default staff and group spacing",
          spacing_choice and prefs.lua.eval('MOCK.ext["ScoreEditor/staff_mm"]') == "6"
          and prefs.lua.eval('MOCK.ext["ScoreEditor/default_staff_gap"]') == "1.5"
          and prefs.lua.eval('MOCK.ext["ScoreEditor/default_group_gap"]') == "4",
          (spacing_choice, prefs.lua.eval('MOCK.ext["ScoreEditor/staff_mm"]'),
           prefs.lua.eval('MOCK.ext["ScoreEditor/default_staff_gap"]'),
           prefs.lua.eval('MOCK.ext["ScoreEditor/default_group_gap"]')))

    # ...in page mode: on that line only (the room kept with the project by the line's first bar and
    # the oboe's staff), the next lines as they were; the flute's own gap untouched
    TWOP = TWO.replace("len = 12", "len = 96").replace(
        "line({ 72, 74, 76, 77, 79, 81, 83, 84, 86, 88, 89, 91 })", "line((function() local t = {} for i = 1, 96 do t[i] = 72 + i % 12 end return t end)())").replace(
        "line({ 65, 67, 69, 70, 72, 74, 76, 77, 79, 81, 82, 84 })", "line((function() local t = {} for i = 1, 96 do t[i] = 64 + i % 8 end return t end)())") + \
        'MOCK.ext["ScoreEditor/page"] = "1"\n'
    # (on the core's pages, as a staff's room is the core's alone since docs/HOSTS.md phase 6 step 23:
    # a staff's spot between the first two notes of line k's first bar, at its middle line)
    TWOPN = TWOP + "MOCK.native_view()\n"
    SPOT = """(function(k, si)
        local st, PV = MOCK.ST, MOCK.PV
        local sy, lay = st.pages.systems[k], st.layout
        local a, z = lay.mticks[sy.m1].start, lay.mticks[sy.m1].start + lay.mticks[sy.m1].len
        local xs = {}
        for _, h in ipairs(require("score_query").notes(lay, { staff = si })) do
          if h.ev.tick >= a and h.ev.tick < z then xs[#xs + 1] = (h.x1 + h.x2) / 2 end
        end
        table.sort(xs)
        local _, _, _, _, ox, oy = require("score_where").system_rect(sy)
        local fold = require("score_where").line_fold(sy, lay)
        return { ox + (xs[1] + xs[2]) / 2 * st.sp, oy + (lay.staves[si].top + 2 - (fold and fold.dy[si] or 0)) * st.sp }
      end)"""
    def staff_spot(sess, k, si):
        sess.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                         'if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end')
        return tuple(to_py(sess.lua.eval(SPOT)(k, si)))

    def line_rooms(sess):                                    # each line: its height over the layout's, its last band's dy
        sess.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "st" then MOCK.ST = v end end')
        return to_py(sess.lua.eval("""(function() local o = {} for k, sy in ipairs(MOCK.ST.pages.systems) do
            o[k] = { (sy.h or MOCK.ST.layout.height) - MOCK.ST.layout.height, sy.bands and sy.bands[#sy.bands].dy or 0 } end return o end)()"""))

    pg = Session(TWOPN)
    pg.idle()
    d0 = line_rooms(pg)
    ppt = staff_spot(pg, 1, 2)                               # (line 1: the oboe's staff, between its first notes)
    pg.click(ppt)
    pg.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "st" then MOCK.ST = v end end')
    psp = pg.lua.eval("MOCK.ST.sp")
    pg.drag(ppt, (ppt[0], ppt[1] + 2 * psp))
    pg.idle()
    d1 = line_rooms(pg)
    lg = pg.lua.eval('MOCK.projext["ScoreEditor/line_gaps"]') or ""
    fgap = pg.lua.eval('MOCK.tracks[1].ext and MOCK.tracks[1].ext["P_EXT:ScoreEditor.gap"]')
    check("page mode: a selected staff dragged down two spaces: the room above it on that line only (kept by the "
          "line's first bar and the staff), the next lines as they were",
          lg == "0:{guid-2}:0=2;" and not fgap and len(d0) >= 2 and d0 == [[0, 0]] * len(d0)
          and d1 == [[2, -2]] + [[0, 0]] * (len(d0) - 1),
          (lg, fgap, d0, d1))
    # ...a line's first staff (the flute on line 2) dragged down: the room over that line (by its first
    # bar and "line"), the line and the ones after it lower on the page, the first where it was
    def line_ys(sess):
        sess.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "st" then MOCK.ST = v end end')
        return to_py(sess.lua.eval("(function() local o = {} for k, sy in ipairs(MOCK.ST.pages.systems) do o[k] = { sy.page, sy.y, sy.m1 } end return o end)()"))
    pf = Session(TWOPN)
    pf.idle()
    y0 = line_ys(pf)
    fpt = staff_spot(pf, 2, 1)                               # (line 2: the flute's staff, between its first notes)
    pf.click(fpt)
    pf.drag(fpt, (fpt[0], fpt[1] + 2 * psp))
    pf.idle()
    y1 = line_ys(pf)
    lg2 = pf.lua.eval('MOCK.projext["ScoreEditor/line_gaps"]') or ""
    want = f"{y0[1][2] - 1}:line=2;"
    check("page mode: a line's first staff dragged down two spaces: the room over that line (by its first bar), "
          "it and the next lines on its page two spaces lower, the first line where it was",
          lg2 == want and y1[0] == y0[0] and abs(y1[1][1] - y0[1][1] - 2) < 1e-6
          and all(abs(b[1] - a[1] - 2) < 1e-6 for a, b in zip(y0[1:], y1[1:]) if a[0] == y0[1][0] and b[0] == a[0]),
          (lg2, want, y0[:3], y1[:3]))

    # page mode, the oboe pulled up close under the flute on line 1: the flute's low C, drawn with its
    # staff past where the bands meet (nothing cut off), still clicked as the flute's (not the oboe's)
    CLOSE = TWOP.replace("t[i] = 72 + i % 12 end", "t[i] = i == 1 and 60 or 72 + i % 12 end") + \
        'MOCK.projext["ScoreEditor/line_gaps"] = "0:{guid-2}:0=-4;"\n'
    cl = Session(CLOSE)
    cl.idle()
    cl.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                   'if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end')
    where = to_py(cl.lua.eval("""(function()
        local st, PV = MOCK.ST, MOCK.PV
        local sy = st.pages.systems[1]
        local fold = require("score_where").line_fold(sy, st.layout)
        local h
        for _, x in ipairs(require("score_query").notes(st.layout, {})) do if x.staff == 1 and x.ev.tick == 0 then h = x end end
        local _, _, _, _, ox, oy = require("score_where").system_rect(sy)
        local yc = (h.y1 + h.y2) / 2
        return { ox + (h.x1 + h.x2) / 2 * st.sp, oy + (yc - fold.dy[1]) * st.sp, require("score_where").folded(sy, yc) == yc - fold.dy[1] }
      end)()"""))
    cl.click((where[0], where[1]))
    picked = [n[0] for n in to_py(cl.notes()) if n[3]]
    oboe = cl.lua.eval("(function() for _, n in ipairs(MOCK.tracks[2].items[1].notes) do if n[4] then return true end end return false end)()")
    check("page mode, staves pulled close: a low note drawn past where the staves' bands meet still clicked as its "
          "own staff's (the flute's, not the oboe's)",
          where[2] is False and picked == [0] and not oboe, (where, picked, oboe))

    # page mode, a line hiding a staff: a dynamic far under its staff (its notes low, many ledger
    # lines down: more than 12 spaces from the staff's middle) still clicked as its own (B42: only the
    # staves within 12 spaces were tried, the one nearest it took it for the other's and let it go)
    FAR = """
local Q = 960
local low, mid = {}, {}
for i = 0, 47 do low[#low + 1] = { i * Q, (i + 1) * Q, 31 + (i % 3), false }; mid[#mid + 1] = { i * Q, (i + 1) * Q, 60 + i % 5, false } end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 48, notes = low, ccs = { {0, 11, 33, 0} } } } },
             { name = "Oboe", items = { { pos = 0, len = 48, notes = { {40 * Q, 41 * Q, 72, false} }, ccs = {} } } },
             { name = "Clarinet", items = { { pos = 0, len = 48, notes = mid, ccs = {} } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"
MOCK.projext["ScoreEditor/hide_staves"] = "0:{guid-2}:0"
MOCK.tracks[1].ext = { ["P_EXT:ScoreEditor.clef"] = "treble" }
"""
    fr = Session(FAR)
    fr.idle()
    fr.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                   'if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end')
    far = to_py(fr.lua.eval("""(function()
        local st, PV = MOCK.ST, MOCK.PV
        local m
        for _, k in ipairs(require("score_query").marks(st.layout, { kinds = { dyn = true } })) do m = m or k end
        local sy = st.pages.systems[1]
        local _, _, _, _, ox, oy = require("score_where").system_rect(sy)
        local fold = require("score_where").line_fold(sy, st.layout)
        local cx, cy = (m.x1 + m.x2) / 2, (m.y1 + m.y2) / 2
        return { ox + cx * st.sp, oy + (cy - fold.dy[m.staff]) * st.sp, cy - (st.layout.staves[m.staff].top + 2), sy.bands ~= nil }
      end)()"""))
    fr.click((far[0], far[1]))
    fsel = fr.lua.eval("MOCK.ST.sel_mark and MOCK.ST.sel_mark.kind")
    check("page mode, a line hiding a staff: a dynamic far under its staff (low notes) still clicked as its own (B42)",
          far[3] is True and far[2] > 12 and fsel == "dyn", (far, fsel))

    # page mode, the staff above hidden on the line: the clarinet (the oboe hidden over it) still
    # dragged down two spaces, the room to the flute two spaces more (B44: nothing happened); dragged
    # far up, no closer than a space to the flute
    UNDER = """
local Q = 960
local fl, ob, cl = {}, {}, {}
for i = 0, 47 do fl[#fl + 1] = { i * Q, (i + 1) * Q, 72 + i % 5, false }; cl[#cl + 1] = { i * Q, (i + 1) * Q, 67 + i % 5, false } end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 48, notes = fl, ccs = {} } } },
             { name = "Oboe", items = { { pos = 0, len = 48, notes = { {40 * Q, 41 * Q, 72, false} }, ccs = {} } } },
             { name = "Clarinet", items = { { pos = 0, len = 48, notes = cl, ccs = {} } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"
MOCK.projext["ScoreEditor/hide_staves"] = "0:{guid-2}:0"
MOCK.native_view()
"""
    un = Session(UNDER)                                      # (the core's pages: a staff's room is the core's alone)
    un.idle()
    un.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                   'if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end')
    LINE_TOPS = """(function()
        local st, PV = MOCK.ST, MOCK.PV
        local sy = st.pages.systems[1]
        local fold = require("score_where").line_fold(sy, st.layout)
        local function top(i) return st.layout.staves[i].top - (fold and fold.dy[i] or 0) end
        return { top(1), top(3), sy.hidden and sy.hidden[2] or false }
      end)()"""
    t0 = to_py(un.lua.eval(LINE_TOPS))
    spot = to_py(un.lua.eval("""(function()
        local st, PV = MOCK.ST, MOCK.PV
        local sy = st.pages.systems[1]
        local lay = st.layout
        local xs = {}
        for _, h in ipairs(require("score_query").notes(lay, { staff = 3 })) do
          if h.x1 >= lay.measures[1].x and h.x2 <= lay.measures[1].x + lay.measures[1].w then xs[#xs + 1] = (h.x1 + h.x2) / 2 end
        end
        table.sort(xs)
        local _, _, _, _, ox, oy = require("score_where").system_rect(sy)
        local fold = require("score_where").line_fold(sy, lay)
        return { ox + (xs[1] + xs[2]) / 2 * st.sp, oy + (lay.staves[3].top + 2 - fold.dy[3]) * st.sp }
      end)()"""))
    un.click((spot[0], spot[1]))
    usp = un.lua.eval("MOCK.ST.sp")
    un.drag((spot[0], spot[1]), (spot[0], spot[1] + 2 * usp))
    t1 = to_py(un.lua.eval(LINE_TOPS))
    ug = un.lua.eval('MOCK.projext["ScoreEditor/line_gaps"]') or ""
    sp1 = (spot[0], spot[1] + (t1[1] - t0[1]) * usp)
    un.click(sp1)
    un.drag(sp1, (sp1[0], sp1[1] - 30 * usp))
    t2 = to_py(un.lua.eval(LINE_TOPS))
    check("page mode, the staff above hidden on the line: the clarinet dragged down two spaces (the room to the flute "
          "two spaces more); dragged far up, a space from the flute (B44)",
          t0[2] is True and ug == "0:{guid-3}:0=2;" and abs((t1[1] - t1[0]) - (t0[1] - t0[0]) - 2) < 1e-6
          and abs(t2[1] - t2[0] - 4 - 1) < 1e-6, (t0, t1, t2, ug))

    # staves only as far apart as what sticks out of them needs (here nothing: a space and a half),
    # not a fixed 6 spaces; dragged up, no closer than a space apart
    tg = Session(TWO)
    tg.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "st" then MOCK.ST = v end end')
    tops = lambda: to_py(tg.lua.eval("(function() local o = {} for k, ls in ipairs(MOCK.ST.layout.staves) do o[k] = ls.top end return o end)()"))
    t0 = tops()
    tgh = tg.heads()
    tob = tgh[1::2]
    tpt = ((tob[0][0] + tob[1][0]) / 2, tob[0][1])
    tg.click(tpt)
    tsp = tg.lua.eval("MOCK.ST.sp")
    tg.drag(tpt, (tpt[0], tpt[1] - 12 * tsp))
    t1 = tops()
    check("staves as close as their notes let them (not a fixed 6 spaces apart); dragged up, no closer than a space",
          t0[1] - t0[0] - 4 < 6,   # (pages: that line's, B44 above)
          (t0, t1))

    # dynamics and articulations are staff-relative too: moving the oboe moves their drawing and hit
    # regions by the same amount, without changing their distance from its staff.
    MARKED_TWO = TWO.replace(
        "notes = line({ 65, 67, 69, 70, 72, 74, 76, 77, 79, 81, 82, 84 }), ccs = {}",
        "notes = line({ 65, 67, 69, 70, 72, 74, 76, 77, 79, 81, 82, 84 }), ccs = { {0, 11, 100, 0}, {0, 15, 3, 0} }",
    )
    mg = Session(MARKED_TWO)
    mg.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "st" then MOCK.ST = v end end')
    marking_positions = lambda: to_py(mg.lua.eval("""(function()
        local out = { top = MOCK.ST.layout.staves[2].top }
        for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {})) do
          if m.staff == 2 and (m.kind == "dyn" or m.kind == "artic") then
            out[m.kind] = { (m.y1 + m.y2) / 2, m.y1 - out.top }
          end
        end
        return out
      end)()"""))
    marks0 = marking_positions()
    marked_heads = mg.heads()[1::2]
    marked_spot = ((marked_heads[0][0] + marked_heads[1][0]) / 2, marked_heads[0][1])
    mg.click(marked_spot)
    mg.drag(marked_spot, (marked_spot[0], marked_spot[1] + 2 * mg.lua.eval("MOCK.ST.sp")))
    mg.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "st" then MOCK.ST = v end end')
    marks1 = marking_positions()
    moved = {k: abs(marks1[k][0] - marks0[k][0] - (marks1["top"] - marks0["top"])) < 1e-6
             and abs(marks1[k][1] - marks0[k][1]) < 1e-6 for k in ("dyn", "artic") if k in marks0 and k in marks1}
    check("dynamics and articulations move with their staff, preserving staff-relative offsets",
          len(moved) == 2 and all(moved.values()), (marks0, marks1, moved))

    s = Session(TWO)
    h = s.heads()                                            # (x, y) pairs: flute above oboe at each x
    fl, ob = h[0::2], h[1::2]
    s.click(((fl[0][0] + fl[1][0]) / 2, fl[0][1]))
    check("bar 1 of the flute only", selected_starts(s, 1) == [0, 960, 1920, 2880] and selected_starts(s, 2) == [],
          (selected_starts(s, 1), selected_starts(s, 2)))
    s.click(((ob[4][0] + ob[5][0]) / 2, ob[0][1]), cap=1 | 8)
    box = boxes(s)
    both = [i * 960 for i in range(8)]
    check("Shift+click bar 2 of the oboe: bars 1-2 of both staves, one box over both",
          selected_starts(s, 1) == both and selected_starts(s, 2) == both and len(box) == 1
          and box[0]["y"] < fl[0][1] and box[0]["y"] + box[0]["h"] > ob[0][1] and box[0]["x"] + box[0]["w"] < fl[8][0],
          (selected_starts(s, 1), selected_starts(s, 2), box))
    s.keys(DELETE)
    rest = (sorted(n[0] for n in to_py(s.notes())),
            sorted(to_py(s.lua.eval("(function() local o = {} for _, n in ipairs(MOCK.tracks[2].items[1].notes) do o[#o + 1] = n[1] end return o end)()")) or []))
    check("Delete empties bars 1-2 of both staves, bar 3 stays", rest == ([7680, 8640, 9600, 10560],) * 2, rest)

    # copy / paste (Ctrl+C / Ctrl+X / Ctrl+V): bars with their notation lanes, over the selected bar
    # (which the pasted bars then are), or notes over the selected note
    COPY, CUT, PASTE = 3, 24, 22

    def ops_text(sess):
        sess.idle()
        sess.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
        return [o for o in to_py(sess.mock.ops) or [] if o["op"] == "text"]

    def starts(sess, track=1):
        return sorted((n[0], n[2]) for n in to_py(sess.lua.eval(
            f"(function() local o = {{}} for _, it in ipairs(MOCK.tracks[{track}].items) do for _, n in ipairs(it.notes) do o[#o + 1] = n end end return o end)()")) or [])

    s = Session(SETUP)
    h = s.heads()
    y = h[0][1]
    def bar_x(b):                                             # (as drawn now: a line of pages spreads its bars anew)
        hh = s.heads()
        return ((hh[4 * b][0] + hh[4 * b + 1][0]) / 2) if b < 2 else None
    note_menu_pick = lambda idx, header, label: rclick(s, s.heads()[idx], menu_id(rclick(s, s.heads()[idx], 0), header, label))
    s.click(h[1])
    note_menu_pick(1, "Articulation", "Staccato")             # note 2 staccato (plays an eighth)
    s.click(h[0])
    s.keys(CTRL_E, menu=7)                                   # f on note 1
    s.click(h[4])
    s.keys(CTRL_E, menu=3)                                   # pp on note 5 (bar 2)
    s.click((bar_x(0), y))
    s.keys(COPY)
    copied = [o["s"] for o in ops_text(s) if o["s"].startswith("Copied")]
    rests = [o for o in ops_text(s) if o["face"] == "Leland" and o["s"] not in NOTEHEADS and o["x"] > h[7][0] + 20]
    s.click((h[7][0] + 60, y))                                # bar 3 (empty): between its rest and the barline
    s.keys(PASTE)
    got = [(t, p) for t, p in starts(s) if t >= 7680]
    lens = {n[0]: n[1] - n[0] for n in to_py(s.notes())}
    cc15 = sorted((c[0], c[2]) for c in s.ccs(15))
    written = s.lua.eval("MOCK.tracks[1].items[1].take.ext['P_EXT:ScoreEditor.written']") or ""
    check("Ctrl+C on bar 1, Ctrl+V on bar 3: bar 1's notes in bar 3, the staccato note short there too",
          copied and got == [(7680, 72), (8640, 74), (9600, 76), (10560, 77)] and lens[8640] == 480
          and (8639, 3) in cc15 and (9599, 0) in cc15 and "8640:74:960:480" in written, (copied, got, cc15, written))
    cc11 = sorted((c[0], c[2]) for c in s.ccs(11))
    check("its f comes along, a tick before its first note, and bar 4 is pp again after it",
          (7679, 96) in cc11 and (11519, 33) in cc11, cc11)
    check("the pasted bar is selected (box and notes)", len(boxes(s)) == 1 and selected_starts(s) == [7680, 8640, 9600, 10560],
          selected_starts(s))
    s.click((bar_x(1), y))                                    # bar 2: paste over its notes
    s.keys(PASTE)
    got = [(t, p) for t, p in starts(s) if 3840 <= t < 7680]
    check("pasting over bar 2 replaces its notes", got == [(3840, 72), (4800, 74), (5760, 76), (6720, 77)], got)
    check("the paste is one undo step", (to_py(s.mock.undo) or []).count("Score Editor: paste") == 2, to_py(s.mock.undo))
    s.click((bar_x(0), y))
    s.keys(CUT)
    check("Ctrl+X on bar 1: copied and emptied", not [t for t, _ in starts(s) if t < 3840], starts(s)[:4])
    s.keys(27)
    s.click(s.heads()[0])                                     # the first note of bar 2: paste the cut bar there
    s.keys(PASTE)
    got = [(t, p) for t, p in starts(s) if 3840 <= t < 7680]
    check("a bar pasted at a selected note: over that span, its notes selected",
          got == [(3840, 72), (4800, 74), (5760, 76), (6720, 77)] and selected_starts(s) == [3840, 4800, 5760, 6720], got)
    # a bar with an f copied before itself: its own f is then not shown (the level is already f);
    # another dynamic given to the pasted bar lasts until the next one shown, so the f doesn't come back
    s2 = Session(SETUP)
    h2 = s2.heads()
    s2.click(h2[4])
    s2.keys(CTRL_E, menu=7)                                  # f on note 5 (bar 2)
    s2.click(((h2[4][0] + h2[5][0]) / 2, y))
    s2.keys(COPY)
    s2.click(((h2[0][0] + h2[1][0]) / 2, y))
    s2.keys(PASTE)                                           # over bar 1
    shown = [o["s"] for o in ops_text(s2) if o["face"] == "Leland Text" and o["s"] in (DYN_F, DYN_PP)]
    s2.click(s2.heads()[0])
    s2.keys(CTRL_E, menu=3)                                  # pp on the pasted bar
    cc11 = sorted((c[0], c[2]) for c in s2.ccs(11))
    check("bar 2 (with an f) pasted over bar 1, then pp on bar 1: pp lasts on into bar 2 (its hidden f gone)",
          96 not in [v for _, v in cc11] and (0, 33) in cc11, (shown, cc11))

    # notes: copy notes 1-2 (C5, D5) and paste them over note 7
    s = Session(SETUP)
    s.click(s.heads()[0])
    s.click(s.heads()[1], cap=1 | 8)
    s.keys(COPY)
    s.click(s.heads()[6])
    s.keys(PASTE)
    got = starts(s)
    check("two notes copied and pasted over note 7: C5 D5 there (notes 7-8 replaced), the rest unchanged",
          got == [(0, 72), (960, 74), (1920, 76), (2880, 77), (3840, 79), (4800, 81), (5760, 72), (6720, 74)]
          and selected_starts(s) == [5760, 6720], (got, selected_starts(s)))

    # two staves: bars 1 of flute and oboe, pasted at bar 3 of the flute: both staves
    s = Session(TWO)
    h = s.heads()
    fl, ob = h[0::2], h[1::2]
    s.click(((fl[0][0] + fl[1][0]) / 2, fl[0][1]))
    s.click(((ob[0][0] + ob[1][0]) / 2, ob[0][1]), cap=1 | 8)
    s.keys(COPY)
    s.click(((fl[8][0] + fl[9][0]) / 2, fl[0][1]))
    s.keys(PASTE)
    check("bar 1 of both staves pasted at the flute's bar 3: both staves get it",
          [t for t in starts(s, 1) if t[0] >= 7680] == [(7680, 72), (8640, 74), (9600, 76), (10560, 77)]
          and [t for t in starts(s, 2) if t[0] >= 7680] == [(7680, 65), (8640, 67), (9600, 69), (10560, 70)]
          and len(boxes(s)) == 1, (starts(s, 1)[-4:], starts(s, 2)[-4:]))

    # R repeats the selection right after itself: bars into the next bars (then selected, so R goes
    # on), a note after itself; in note input the caret follows. The clipboard stays as it was.
    s = Session(SETUP)
    h = s.heads()
    s.click(((h[0][0] + h[1][0]) / 2, h[0][1]))              # bar 1
    s.keys(ord("r"))
    check("R on bar 1: bar 2 becomes a copy of it, and is the selection",
          [t for t in starts(s) if 3840 <= t[0] < 7680] == [(3840, 72), (4800, 74), (5760, 76), (6720, 77)]
          and selected_starts(s) == [3840, 4800, 5760, 6720] and len(boxes(s)) == 1, starts(s))
    s.keys(ord("r"))
    check("R again: bar 3 too", [t for t in starts(s) if t[0] >= 7680] == [(7680, 72), (8640, 74), (9600, 76), (10560, 77)]
          and selected_starts(s) == [7680, 8640, 9600, 10560], starts(s))
    s = Session(SETUP)
    s.click(s.heads()[0])                                    # C5, a quarter
    s.keys(ord("r"))
    got = starts(s)[:3]
    check("R on a note: the same note again right after it (over note 2), selected",
          got == [(0, 72), (960, 72), (1920, 76)] and selected_starts(s) == [960], (got, selected_starts(s)))
    s.click(s.heads()[-1])                                   # the last note (C6 at 6720)
    s.keys(ord("n"))
    s.keys(ord("d"))                                         # D6 at 7680, in note input
    s.keys(ord("r"))                                         # again at 8640, the caret after it
    s.keys(ord("e"))                                         # E6 at 9600
    s.keys(27)
    got = [t for t in starts(s) if t[0] >= 7680]
    check("note input: D, R, E gives D D E (the caret follows the repeat)",
          got == [(7680, 86), (8640, 86), (9600, 88)], got)

    # focus on staves (Ctrl+F / toolbar): only the instruments with selected bars are shown, a
    # keyboard instrument's hands together; again: all. Nothing selected: a notice, nothing hidden
    FOCUS = """
local Q = 960
local function line(ps) local o = {} for i, p in ipairs(ps) do o[#o + 1] = { (i - 1) * Q, i * Q, p, false } end return o end
MOCK.setup({
  { name = "Flute", items = { { pos = 0, len = 8, notes = line({ 72, 74, 76, 77, 79, 81, 83, 84 }), ccs = {} } } },
  { name = "Harp" },
  { name = "R.H.", parent = 2, items = { { pos = 0, len = 8, notes = { {0, Q, 72, false}, {Q, 2 * Q, 76, false}, {2 * Q, 3 * Q, 79, false} }, ccs = {} } } },
  { name = "L.H.", parent = 2, items = { { pos = 0, len = 8, notes = { {0, 2 * Q, 48, false}, {2 * Q, 4 * Q, 43, false} }, ccs = {} } } },
  { name = "Oboe", items = { { pos = 0, len = 8, notes = line({ 65, 67, 69, 70, 72, 74, 76, 77 }), ccs = {} } } },
}, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    FOCUS_KEY = 6                                            # Ctrl+F

    def texts(sess):
        sess.idle()
        sess.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
        return [o for o in to_py(sess.mock.ops) or [] if o["op"] == "text"]

    def names(sess):
        return sorted({o["s"] for o in texts(sess) if o["s"] in ("Flute", "Harp", "Oboe")})

    s = Session(FOCUS)
    s.keys(FOCUS_KEY)
    shown = [o["s"] for o in texts(s)]
    check("Ctrl+F with nothing selected: a notice, every instrument still shown",
          any("first select bars" in t for t in shown) and names(s) == ["Flute", "Harp", "Oboe"], names(s))
    h = s.heads()
    col0 = sorted(p for p in h if abs(p[0] - h[0][0]) < 3)  # the first beat: flute, R.H., L.H., oboe (top to bottom)
    col1_x = min(p[0] for p in h if p[0] > h[0][0] + 5)
    s.click(((h[0][0] + col1_x) / 2, sorted(col0, key=lambda p: p[1])[1][1]))   # R.H., bar 1, between notes
    s.keys(FOCUS_KEY)
    check("Ctrl+F on a R.H. bar: the harp only (both hands), flute and oboe hidden",
          names(s) == ["Harp"] and len(s.heads()) == 5, (names(s), len(s.heads())))
    check("its notes stay selected", selected_starts(s, 3) == [0, 960, 1920], selected_starts(s, 3))
    s.frame("MOCK.ribbon('focus')")
    s.idle()
    check("the ribbon's Focus (View tab) again: every instrument back",
          names(s) == ["Flute", "Harp", "Oboe"] and len(s.heads()) == 21, (names(s), len(s.heads())))

    # cross-staff (piano folder): Ctrl+Shift+Down puts the selected R.H. 16ths on the L.H. staff (kept
    # with the take), Ctrl+Shift+Up brings them back
    CROSS = """
local Q = 960
MOCK.setup({
  { name = "Piano" },
  { name = "R.H.", parent = 1, items = { { pos = 0, len = 8, notes = { {0, 240, 55, false}, {240, 480, 60, false}, {480, 720, 64, false},
                                                                        {720, 960, 67, false}, {960, 4 * Q, 72, false} }, ccs = {} } } },
  { name = "L.H.", parent = 1, items = { { pos = 0, len = 8, notes = { {Q, 4 * Q, 48, false} }, ccs = {} } } },
}, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    s = Session(CROSS)
    before = s.heads()
    s.click(before[0])
    s.click(before[1], cap=1 | 8)
    s.keys(1685026670, cap=4 | 8)                            # Ctrl+Shift+Down
    after = s.heads()
    ext = s.lua.eval("MOCK.tracks[2].items[1].take.ext['P_EXT:ScoreEditor.cross']") or ""
    moved = [round(a[1] - b[1]) for a, b in zip(after[:4], before[:4])]
    c3 = max(after, key=lambda h: h[1])                      # the L.H.'s own C3 (bass clef: 2.5 spaces below its top)
    sp = 9
    check("Ctrl+Shift+Down: G3 and C4 drawn by the L.H. staff's bass clef (top space, ledger line above), the others stay",
          ext == "0:1 240:1" and abs(after[0][1] - (c3[1] - 2 * sp)) < 1 and abs(after[1][1] - (c3[1] - 3.5 * sp)) < 1
          and moved[2] == 0 and moved[3] == 0, (ext, moved, after[:2], c3))
    check("cross to another staff is one undo step", "Score Editor: cross to the staff below" in (to_py(s.mock.undo) or []))
    s.keys(30064, cap=4 | 8)                                 # Ctrl+Shift+Up: back
    ext = s.lua.eval("MOCK.tracks[2].items[1].take.ext['P_EXT:ScoreEditor.cross']") or ""
    back = [round(a[1] - b[1]) for a, b in zip(s.heads()[:4], before[:4])]
    check("Ctrl+Shift+Up: back on their own staff", ext == "" and back == [0, 0, 0, 0], (ext, back))

    # the written layer: the score never changes when the MIDI is changed elsewhere (the piano roll);
    # Differences shows the notes whose MIDI differs in red (and MIDI notes the score hasn't, as red
    # heads); Restore MIDI puts the MIDI back; Score from playback / Take the MIDI as the score
    def top_item(menu, prefix):
        n = 0
        for part in menu.split("|"):
            if part.startswith(">") or part == "":
                continue
            n += 1
            if part.lstrip("<!#").startswith(prefix):
                return n
        return None

    def shown_notes(sess, with_diff=False):                  # what the score reads: (start, length, pitch[, differs])
        out = to_py(sess.lua.eval(
            '(function() local o = {} for _, n in ipairs((require("score_reads").notes(0, MOCK.tracks[1]))) do '
            'o[#o + 1] = { s = n.s, e = n.e, p = n.p, d = n.diff or false } end return o end)()')) or []
        return [(n["s"], n["e"] - n["s"], n["p"]) + ((n["d"],) if with_diff else ()) for n in out]

    def piano_roll(sess, code):                              # an edit in REAPER's MIDI editor
        sess.lua.execute("local N = MOCK.tracks[1].items[1].notes; " + code + "; MOCK.state_count = (MOCK.state_count or 1) + 1")
        sess.idle(3)

    def red_heads(sess):
        sess.idle()
        sess.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
        return [o for o in to_py(sess.mock.ops) or [] if o["op"] == "text" and o["face"] == "Leland" and o["s"] in NOTEHEADS
                and round(o["c"][0], 2) == 0.86]

    def score_heads(sess):                                   # the score's noteheads (not the red MIDI-only ones)
        sess.idle()
        sess.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
        hs = [o for o in to_py(sess.mock.ops) or [] if o["op"] == "text" and o["face"] == "Leland" and o["s"] in NOTEHEADS
              and o["x"] > SCORE_LEFT and not (round(o["c"][0], 2) == 0.86 and o["c"][3] < 1)]
        hs.sort(key=lambda o: (o["x"], o["y"]))
        return [(o["x"] + 0.55 * o["size"] / 4 * 1.37, o["y"] + _music_ascent * o["size"]) for o in hs]

    def toolbar_click(sess, label):                         # a toolbar button, else the Score menu's item
        sess.idle()
        sess.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
        b = [o for o in to_py(sess.mock.ops) or [] if o["op"] == "text" and o["s"] == label]
        if b:
            sess.click((b[0]["x"] + 10, b[0]["y"] + 7))
        else:
            toolbar_pick(sess, "Score ", label)

    s = Session(SETUP)
    layer = s.lua.eval("MOCK.tracks[1].items[1].take.ext['P_EXT:ScoreEditor.layer']") or ""
    check("first sight: the take gets its written layer from the MIDI (start:pitch:length:velocity); more in test_sync.py",
          layer.startswith("v1 0:72:960:100 960:74:960:100") and len(layer.split()) == 9, layer)
    s = Session(SETUP + PUSH)
    s.click(s.heads()[1])
    menu = rclick(s, s.heads()[1], 0)
    rclick(s, s.heads()[1], menu_id(menu, "Articulation", "Staccato"))
    n2 = [n for n in to_py(s.notes()) if n[2] == 74][0]
    check("staccato: plays an 8th, the score keeps the quarter, and that is no difference",
          (n2[0], n2[1]) == (960, 1440) and [g for g in shown_notes(s, True) if g[2] == 74] == [(960, 960, 74, False)],
          (n2, shown_notes(s, True)[:2]))
    piano_roll(s, "N[2][2] = 1300")                          # its played length tweaked in the piano roll
    check("...a piano-roll tweak of it leaves the score alone, and differs",
          [g for g in shown_notes(s, True) if g[2] == 74] == [(960, 960, 74, True)], shown_notes(s, True)[:2])

    # played tweaks kept through score edits and copy / paste; a faint bar shows where a differing
    # note really plays (with Differences)
    s = Session(SETUP + PUSH)
    piano_roll(s, "N[2][1] = 990; N[2][2] = 1710")           # note 2: 30 ticks late, 3/4 of its length
    s.click(score_heads(s)[1])
    s.keys(ord("6"), cap=16)                                 # Alt+6: a half note
    n2 = [n for n in to_py(s.notes()) if n[2] == 74][0]
    got = [g for g in shown_notes(s, True) if g[2] == 74]
    check("a half note given to a tweaked note: written as a half, still played late and at 3/4 of it",
          got == [(960, 1920, 74, True)] and (n2[0], n2[1]) == (990, 990 + 1440), (got, n2))

    def play_bars(sess):
        sess.idle()
        sess.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
        return [o for o in to_py(sess.mock.ops) or [] if o["op"] == "rect" and o["f"] == 1
                and [round(v, 2) for v in o["c"]] == [0.86, 0.12, 0.1, 0.3]]

    check("Differences off: no playback bars", play_bars(s) == [])
    toolbar_click(s, "Differences")
    bars = play_bars(s)
    check("Differences: a faint bar where note 2 really plays (as long as it plays)", len(bars) == 1, bars)
    toolbar_click(s, "Differences")
    s.keys(27)
    h = score_heads(s)
    s.click(((h[0][0] + h[2][0]) / 2 + 2, h[0][1] - 20))     # bar 1 (on the staff, clear of the notes)
    if not boxes(s):
        s.click(((h[2][0] + h[3][0]) / 2, h[0][1] - 20))
    s.keys(COPY)
    s.click((score_heads(s)[-1][0] + 60, h[0][1] - 20))     # past the last note: bar 3
    s.keys(PASTE)
    got = [g for g in shown_notes(s, True) if g[0] >= 7680][:3]
    midi = sorted((n[0], n[1], n[2]) for n in to_py(s.notes()) if n[0] >= 7680)[:3]
    check("bar 1 pasted into bar 3: written as in bar 1, its tweaked note played the same (and still a difference)",
          got[:2] == [(7680, 960, 72, False), (8640, 1920, 74, True)] and midi[1] == (8670, 8670 + 1440, 74), (got, midi))

    # spellings go with the note as written: a respelled note keeps its spelling when its MIDI is
    # nudged in the piano roll; a spelling a few ticks off its note (the MIDI quantized or played
    # again since) still applies; one too far, or a nearby note's own, doesn't
    def spells(sess):
        return {(n["s"], n["p"]): n["sp"] for n in to_py(sess.lua.eval(
            '(function() local o = {} for _, n in ipairs((require("score_reads").notes(0, MOCK.tracks[1]))) do '
            'o[#o + 1] = { s = n.s, p = n.p, sp = n.spell or -1 } end return o end)()'))}

    s = Session(SETUP)
    s.click(s.heads()[4])                                    # G5 at 3840
    menu = rclick(s, s.heads()[4], 0)
    rclick(s, s.heads()[4], top_item(menu, "Respell (enharmonic)"))
    step = spells(s)[(3840, 79)]
    s.lua.execute("local N = MOCK.tracks[1].items[1].notes; N[5][1] = 3850; MOCK.state_count = MOCK.state_count + 1")
    s.idle(3)
    check("a respelled G5 nudged 10 ticks in the piano roll keeps its spelling", step != -1 and spells(s)[(3840, 79)] == step,
          (step, spells(s).get((3840, 79))))
    NEAR = SETUP + 'MOCK.tracks[1].items[1].take.ext = { ["P_EXT:ScoreEditor.spell"] = "3865:79:3 5800:81:4 1000:74:2" }\n'
    s = Session(NEAR)
    sp = spells(s)
    check("a spelling 25 ticks off its G5 still applies (F double sharp), 40 off the D5 at 960 too; one a beat away (A5) doesn't",
          sp[(3840, 79)] == 3 and sp[(4800, 81)] == -1 and sp[(960, 74)] == 2, sp)
    FAR = SETUP + 'MOCK.tracks[1].items[1].take.ext = { ["P_EXT:ScoreEditor.spell"] = "3940:79:3" }\n'
    check("one 100 ticks off (more than a 64th) doesn't", spells(Session(FAR))[(3840, 79)] == -1)

    # two slurs side by side stay two slurs (not one long one, not a "legato" text); a long slur
    # (4 bars) is still a slur
    def slur_regions(sess):
        return to_py(sess.lua.eval('''(function() local ev = {}
            for _, c in ipairs(MOCK.tracks[1].items[1].ccs) do if c[2] == 19 then ev[#ev + 1] = { t = c[1], v = c[3] } end end
            table.sort(ev, function(a, b) return a.t < b.t end)
            local o, open = {}, nil                          -- (on until the next 0, or the end: -1)
            for _, e in ipairs(ev) do
              if e.v ~= 0 and not open then open = e.t
              elseif e.v == 0 and open then o[#o + 1] = { open, e.t }; open = nil end
            end
            if open then o[#o + 1] = { open, -1 } end return o end)()''')) or []

    def italic_texts(sess):
        return [o["s"] for o in texts(sess) if o.get("italic")]

    s = Session(SETUP)
    s.click(s.heads()[0]); s.click(s.heads()[1], cap=1 | 8); s.keys(ord("s"))       # slur notes 1-2
    s.click(s.heads()[2]); s.click(s.heads()[3], cap=1 | 8); s.keys(ord("s"))       # and notes 3-4
    regions = slur_regions(s)
    check("S on notes 1-2, then on 3-4: two slurs (the second on 10 ms (19 ticks) before note 3, the first off a tick before that)",
          regions == [[0, 1900], [1901, 3839]], regions)
    # Ctrl+Shift+number keeps one note of each selected chord, counted from the top (F48)
    CHORDS = """
local Q = 960
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 4, notes = {
  { 0, Q, 72, true }, { 0, Q, 76, true }, { 0, Q, 79, true }, { Q, 2 * Q, 74, true }, { Q, 2 * Q, 77, true }, { Q, 2 * Q, 81, true },
  { 2 * Q, 3 * Q, 72, true }, { 2 * Q, 3 * Q, 77, true }, { 3 * Q, 4 * Q, 79, false } }, ccs = {} } } } }, { 1 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    def selected(sess):
        return sorted((n[0], n[2]) for n in to_py(sess.notes()) if n[3])
    s = Session(CHORDS)
    s.idle()
    s.keys(ord("2"), cap=4 | 8)                                                      # Ctrl+Shift+2
    middle = selected(s)
    s = Session(CHORDS)
    s.idle()
    s.keys(ord("3"), cap=4 | 8)                                                      # Ctrl+Shift+3
    third = selected(s)
    check("Ctrl+Shift+2: the second note from the top of each selected chord; Ctrl+Shift+3: the third (a chord of two: none) (F48)",
          middle == [(0, 76), (960, 77), (1920, 72)] and third == [(0, 72), (960, 74)], (middle, third))
    BAR = CHORDS.replace(", true }", ", false }")
    s = Session(BAR)
    h = s.heads()
    xs = sorted({round(x) for x, _ in h})
    s.click(((xs[0] + xs[1]) / 2, h[0][1] + 20))                                     # the bar (the staff between chords)
    s.keys(ord("2"), cap=4 | 8)
    s.idle(3)
    s.keys(ord("4"), cap=16)                                                         # Alt+4: an 8th (an edit after it)
    eighths = sorted((n[0], n[1] - n[0], n[2]) for n in to_py(s.notes()) if n[1] - n[0] == 480)
    check("...on a selected bar: the second note of each chord, the bar no longer selected (an edit after it: only those notes)",
          selected(s) == [(0, 76), (960, 77), (1920, 72)] and eighths == [(0, 480, 76), (960, 480, 77), (1920, 480, 72)],
          (selected(s), eighths))

    # S on one selected note slurs it to the next note (F55); not over a rest
    s = Session(SETUP)
    s.click(s.heads()[1]); s.keys(ord("s"))                                          # note 2 alone
    one = slur_regions(s)
    s.keys(ord("s"))                                                                 # S again: the slur off
    off = slur_regions(s)
    RESTED = SETUP.replace("notes[#notes + 1] = { (i - 1) * Q, i * Q, p, false }",
                           "notes[#notes + 1] = { (i - 1) * Q, (i - 1) * Q + (i == 2 and Q // 2 or Q), p, false }")
    assert RESTED != SETUP
    s = Session(RESTED)                                                              # (note 2 an 8th, an 8th rest after it)
    s.click(s.heads()[1]); s.keys(ord("s"))
    rested = slur_regions(s)
    check("S on one note: a slur from it to the next note (on 10 ms before note 2, off before note 3 ends); S again: off;"
          " with a rest after the note, not over the rest",
          one == [[941, 2879]] and off == [] and len(rested) == 1 and rested[0][1] < 1440, (one, off, rested))
    s = Session(SETUP)
    s.click(s.heads()[1]); s.click(s.heads()[2], cap=1 | 8); s.keys(ord("s"))       # notes 2-3 (note 3 released before note 4)
    s.keys(ord("s"))
    check("...a slur over two notes taken away again: none left (to its last note's end as written, not as it plays)",
          slur_regions(s) == [] and [n[1] for n in sorted(to_py(s.notes()))][2] == 2880, (slur_regions(s), to_py(s.notes())[:3]))
    LONG = SETUP.replace("for i, p in ipairs({ 72, 74, 76, 77, 79, 81, 83, 84 }) do",
                         "for i, p in ipairs({ 72, 74, 76, 77, 79, 81, 83, 84, 83, 81, 79, 77, 76, 74, 72, 74 }) do")
    s = Session(LONG)
    s.click(s.heads()[0]); s.click(s.heads()[15], cap=1 | 8); s.keys(ord("s"))      # a slur over all 16 (4 bars)
    s.click(s.heads()[0]); s.keys(27)
    check("a slur over 4 bars is drawn as a slur, not 'legato'", "legato" not in italic_texts(s) and len(slur_regions(s)) == 1,
          (italic_texts(s), slur_regions(s)))

    # a "legato" marking (a legato region over 8 bars) can be clicked and deleted: its CC19 points go,
    # the word and its dashes too; a technique text inside its dashes is still clicked by itself
    LEG = SETUP.replace("for i, p in ipairs({ 72, 74, 76, 77, 79, 81, 83, 84 }) do notes[#notes + 1] = { (i - 1) * Q, i * Q, p, false } end",
                        "for i = 1, 40 do notes[#notes + 1] = { (i - 1) * Q, i * Q, 72 + (i % 5), false } end")
    LEG = LEG.replace("pos = 0, len = 8, notes = notes, ccs = {}",
                      "pos = 0, len = 20, notes = notes, ccs = { {1, 19, 1, 0}, {36 * Q - 1, 19, 0, 0}, {6 * Q - 1, 18, 12, 0} }")
    s = Session(LEG)

    def legato_dashes(sess, row_y):                          # the thin horizontal dashes on the legato row
        return [o for o in to_py(sess.mock.ops) or [] if o["op"] == "rect" and o["f"] == 1 and o["h"] <= 2
                and 3 <= o["w"] <= 9 and abs(o["y"] - row_y) < 25]

    drawn = texts(s)
    word = [o for o in drawn if o["s"] == "legato"]
    pizz = [o for o in drawn if o["s"] == "pizz."]
    row_y = word[0]["y"] + 14 if word else 0
    dashes_before = len(legato_dashes(s, row_y))
    check("a 9-bar legato region reads 'legato' with its dashes (and the pizz. inside it)", len(word) == 1 and len(pizz) == 1
          and dashes_before > 3, (len(word), len(pizz), dashes_before))
    s.click((pizz[0]["x"] + 4, pizz[0]["y"] + 8))
    s.keys(DELETE)
    left = sorted((c[0], c[1], c[2]) for c in s.ccs(18)) + sorted((c[0], c[1], c[2]) for c in s.ccs(19))
    check("clicking the pizz. inside the dashes selects the pizz. (Delete takes it, the legato stays)",
          not s.ccs(18) and len(s.ccs(19)) == 2, left)
    word = [o for o in texts(s) if o["s"] == "legato"][0]
    s.click((word["x"] + 6, word["y"] + 8))
    s.keys(DELETE)
    texts(s)
    check("click 'legato' + Delete: its CC19 points gone, no 'legato' and none of its dashes left",
          not s.ccs(19) and not [o for o in texts(s) if o["s"] == "legato"] and legato_dashes(s, row_y) == [],
          (s.ccs(19), len(legato_dashes(s, row_y)), dashes_before))

    # ties go forward: Enter on a notehead ties it to the following note, or unties them when they're
    # tied; a tie keeps both noteheads (one MIDI note, the written pieces kept apart)
    THREE = SETUP.replace("for i, p in ipairs({ 72, 74, 76, 77, 79, 81, 83, 84 }) do",
                          "for i, p in ipairs({ 74, 76, 72, 72, 72, 72, 83, 84 }) do")   # C5 on beats 3, 4 | 1, 2
    s = Session(THREE)
    c5 = lambda: sorted((n[0], n[1]) for n in to_py(s.notes()) if n[2] == 72)
    heads = lambda: sorted(s.heads())                        # (left to right: D5, E5, then the C5s' noteheads)
    s.click(heads()[2]); s.keys(13)                          # the first C5: tied to the second (two quarters, tied)
    check("Enter on a C5: tied to the following C5 (one MIDI note, both noteheads drawn)",
          c5() == [(1920, 3840), (3840, 4800), (4800, 5760)] and len(heads()) == 8, (c5(), len(heads())))
    s.click(heads()[3]); s.keys(13)                          # the second C5's notehead: on to the third, over the barline
    check("Enter on the tied C5's last notehead: tied on to the third C5, over the barline", c5() == [(1920, 4800), (4800, 5760)], c5())
    s.click(heads()[4]); s.keys(13)                          # the third's: and the fourth
    check("...and on again: four C5s tied (one MIDI note)", c5() == [(1920, 5760)], c5())
    s.click(heads()[3]); s.keys(13)                          # the notehead before the barline: untied from the following
    check("Enter on a notehead tied to the following one: untied there (two and two)", c5() == [(1920, 3840), (3840, 5760)], c5())
    s.click(heads()[2]); s.keys(13)                          # the first: untied from the second
    check("...and the first: untied from the second (each C5 on its own, the last two still tied)",
          c5() == [(1920, 2880), (2880, 3840), (3840, 5760)], c5())

    # copy / paste and R carry the passage's clef changes: bar 2 in the bass clef (back to treble at
    # bar 3) pasted into bar 4 (bass there, treble again after it); R on bar 2: bar 3 bass too
    CLEFS = SETUP.replace('MOCK.ext["ScoreEditor/no_smooth"] = "1"',
                          'MOCK.ext["ScoreEditor/no_smooth"] = "1"\nMOCK.tracks[1].ext["P_EXT:ScoreEditor.clefs"] = "4:bass;8:treble"')
    CLEFS = CLEFS.replace("pos = 0, len = 8", "pos = 0, len = 10")
    s = Session(CLEFS)
    clefs = lambda: s.kept_clefs()
    h = s.heads()
    on_staff = h[0][1]                                       # (C5 in bar 1's treble clef: on the staff)
    s.click(((h[4][0] + h[5][0]) / 2, on_staff))             # bar 2 (on the staff, between its notes)
    s.keys(3)                                                # Ctrl+C
    s.click(bar_point(s, 4))                                 # bar 4
    s.keys(22)                                               # Ctrl+V
    check("bar 2 (bass clef) pasted into bar 4: its clef change comes along, treble again after it",
          clefs() == "4:bass;8:treble;12:bass;16:treble", clefs())
    s.keys(27)
    s.click(((h[4][0] + h[5][0]) / 2, on_staff))             # bar 2 again
    s.keys(ord("r"))
    check("R on bar 2: bar 3 gets its bass clef (and treble after it)", clefs() == "4:bass;8:bass;12:bass;16:treble", clefs())

    # clef changes and 8va lines go with the music (B45): bass from bar 2, an 8va over its first half;
    # the item moved a bar later (as dragged in REAPER, or bars taken out before it): both a bar later,
    # drawn there; an 8va over bar 1, R on bar 1: bar 2 has it too
    mv = Session(SETUP)
    mv.idle()
    mv.lua.execute('local S = require("score_reads"); reaper.Undo_BeginBlock2(0); '
                   'require("score_reads").set_clef_change(MOCK.tracks[1], "clefs", 3840, "bass"); require("score_reads").set_ottava(MOCK.tracks[1], "ottava", 3840, 5760, 1); '
                   'reaper.Undo_EndBlock2(0, "t", -1)')
    mv.idle()
    k0 = (mv.kept_clefs(), mv.kept_ottavas())
    mv.lua.execute('reaper.SetMediaItemInfo_Value(reaper.GetTrackMediaItem(MOCK.tracks[1], 0), "D_POSITION", '
                   'reaper.TimeMap2_QNToTime(0, 4)); MOCK.state_count = MOCK.state_count + 1')
    mv.idle(4)
    mv.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                   'if n == "st" then MOCK.ST = v end end')
    k1 = (mv.kept_clefs(), mv.kept_ottavas())
    drawn = to_py(mv.lua.eval('(function() local s = MOCK.ST.layout.staves[1]; local o = {} '
                              'for _, c in ipairs(s.clef_changes or {}) do o[#o + 1] = c.tick end return o end)()')) or []
    rp = Session(SETUP)
    rh = rp.heads()
    rp.click(rh[0]); rp.click(rh[3], cap=1 | 8)                # notes 1-4 (bar 1): 8va
    menu = rclick(rp, rp.heads()[0], 0)
    rclick(rp, rp.heads()[0], menu_id(menu, "8va / 8vb", "8va (written an octave lower)"))
    rp.keys(27)
    rh = rp.heads()
    rp.click(((rh[1][0] + rh[2][0]) / 2, rh[1][1]))          # bar 1 (between its notes)
    rp.keys(ord("r"))
    check("a clef change and an 8va line go with the music: the item moved a bar later, both a bar later (drawn "
          "there); R on a bar under an 8va: the next bar has it too (B45)",
          k0 == ("4:bass", "4:6:1;") and k1 == ("8:bass", "8:10:1;") and drawn == [7680]
          and rp.kept_ottavas() == "0:4:1;4:8:1;", (k0, k1, drawn, rp.kept_ottavas()))

    # R on the music's last bar (its item made longer for it), a clef change and an 8va in it: the
    # copies kept in the item too, so moving it a bar later takes them along (B51: they went to the
    # track, before the item was made longer, and stayed behind)
    re_ = Session(SETUP.replace("len = 8", "len = 4"))
    re_.idle()
    re_.lua.execute('local S = require("score_reads"); reaper.Undo_BeginBlock2(0); '
                    'require("score_reads").set_clef_change(MOCK.tracks[1], "clefs", 4800, "bass"); require("score_reads").set_ottava(MOCK.tracks[1], "ottava", 3840, 5760, 1); '
                    'reaper.Undo_EndBlock2(0, "t", -1)')
    re_.idle()
    rh = re_.heads()
    re_.click(((rh[5][0] + rh[6][0]) / 2, rh[0][1]))         # bar 2, the last
    re_.keys(ord("r"))
    r0 = (re_.kept_clefs(), re_.kept_ottavas())
    re_.lua.execute('reaper.SetMediaItemInfo_Value(reaper.GetTrackMediaItem(MOCK.tracks[1], 0), "D_POSITION", '
                    'reaper.TimeMap2_QNToTime(0, 4)); MOCK.state_count = MOCK.state_count + 1')
    re_.idle(4)
    r1 = (re_.kept_clefs(), re_.kept_ottavas())
    check("R on the music's last bar: its clef change and 8va repeated in the item made longer for it, so moving "
          "the item takes them along (B51)",
          r0 == ("5:bass;9:bass", "4:6:1;8:10:1;") and r1 == ("9:bass;13:bass", "8:10:1;12:14:1;"), (r0, r1))

    # a rest clicked, then Ctrl+V: pasted from that rest's beat, anywhere in a bar (F47): C5 and D5
    # of bar 1 copied, pasted at the quarter rest on beat 2 of bar 2 (after a G5)
    RESTS = """
local Q = 960
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 4, notes = {
  { 0, Q, 72, false }, { Q, 2 * Q, 74, false }, { 2 * Q, 3 * Q, 76, false }, { 3 * Q, 4 * Q, 77, false },
  { 4 * Q, 5 * Q, 79, false } }, ccs = {} } } } }, { 1 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    s = Session(RESTS)
    h = s.heads()
    s.click(h[0]); s.click(h[1], cap=1 | 8)                  # C5, D5
    s.keys(3)                                                # Ctrl+C
    rests = sorted((o["x"] + 0.55 * o["size"] / 4 * 1.37, o["y"] + _music_ascent * o["size"]) for o in frame_ops_e(s)
                   if o["op"] == "text" and o["face"] == "Leland" and o["s"] == REST_QUARTER and o["x"] > SCORE_LEFT)
    s.click(rests[0])                                        # the quarter rest on beat 2 of bar 2
    s.keys(22)                                               # Ctrl+V
    got = sorted((n[0], n[1], n[2]) for n in to_py(s.notes()))
    check("a rest clicked, then Ctrl+V: the notes pasted from its beat (beat 2 of bar 2), selected (F47)",
          len(rests) == 1 and got[4:] == [(3840, 4800, 79), (4800, 5760, 72), (5760, 6720, 74)]
          and [n[0] for n in to_py(s.notes()) if n[3]] == [4800, 5760], (rests, got[4:]))

    # a clef change at a cross-staff note: "Clef from here" on an R.H. note drawn on the L.H. staff
    # changes the L.H. staff's clef there; a clef change clicked + Right / Left moves to the next /
    # previous note drawn on its staff (crossed-in notes too)
    s = Session(CROSS.replace("MOCK.ext[\"ScoreEditor/no_smooth\"] = \"1\"",
                              "MOCK.ext[\"ScoreEditor/no_smooth\"] = \"1\"\n"
                              "MOCK.tracks[2].items[1].take.ext = { [\"P_EXT:ScoreEditor.cross\"] = \"240:1 480:1\" }"))
    clefs_of = lambda t: s.kept_clefs(t)
    hs = s.heads()
    crossed = sorted(hs, key=lambda p: p[0])[1]              # C4 at 240, drawn on the L.H. staff
    menu = rclick(s, crossed, 0)
    rclick(s, crossed, menu_id(menu, "Clef from here", "Treble"))
    check("Clef from here > Treble on a cross-staff R.H. note: the L.H. staff's clef changes there, not the R.H.'s",
          clefs_of(3) == "0.25:treble" and clefs_of(2) == "", (clefs_of(2), clefs_of(3)))

    def clef_glyphs(sess):
        sess.idle()
        sess.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
        return [o for o in to_py(sess.mock.ops) or [] if o["op"] == "text" and o["face"] == "Leland" and o["s"] == CLEF_G]

    g = max(clef_glyphs(s), key=lambda o: o["x"])            # the clef change: the rightmost treble clef
    s.click(music_center(g, "clefG"))
    s.keys(1919379572)                                       # Right: to the next note drawn on the L.H. staff (E4 at 480)
    after_right = clefs_of(3)
    s.keys(1919379572)                                       # Right: then the L.H.'s own C3 at 960
    after_right2 = clefs_of(3)
    s.keys(1818584692)                                       # Left: back to E4
    check("a clef change clicked + Right: to the next note drawn on its staff (a crossed one, then its own), Left: back",
          (after_right, after_right2, clefs_of(3)) == ("0.5:treble", "1:treble", "0.5:treble"), (after_right, after_right2, clefs_of(3)))

    # one piece of a tied note: a click on a notehead of it selects just that piece; a note value or
    # Delete acts on that piece alone (F5 on beat 4 tied over the barline to a quarter in bar 2)
    TIED = """
local Q = 960
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 8, notes = {
  { 0, Q, 72, false }, { Q, 2 * Q, 74, false }, { 2 * Q, 3 * Q, 76, false }, { 3 * Q, 5 * Q, 77, false },
  { 5 * Q, 6 * Q, 79, false } }, ccs = {} } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""

    def sel_heads(sess):
        sess.idle()
        sess.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
        return sorted(o["x"] for o in to_py(sess.mock.ops) or [] if o["op"] == "text" and o["face"] == "Leland"
                      and o["s"] in NOTEHEADS and o["x"] > SCORE_LEFT and [round(v, 2) for v in o["c"][:3]] == SEL)

    def f5(sess):
        return sorted((n[0], n[1]) for n in to_py(sess.notes()) if n[2] == 77)

    s = Session(TIED)
    h = s.heads()
    check("a note tied over the barline: two noteheads", len(h) == 6, len(h))
    s.click(h[4])                                            # F5's second notehead (bar 2)
    sh = sel_heads(s)
    check("clicking the second notehead of a tied note selects that piece only",
          len(sh) == 1 and abs(sh[0] - h[4][0]) < 8, (sh, [x for x, _ in h]))
    s.keys(ord("4"), cap=16)                                 # Alt+4: an eighth
    check("Alt+4 on it: that piece becomes an eighth (the note ends an eighth into bar 2), still selected alone",
          f5(s) == [(2880, 4320)] and len(sel_heads(s)) == 1, (f5(s), sel_heads(s)))
    s.click(s.heads()[3])                                    # the first piece (beat 4 of bar 1)
    s.keys(ord("4"), cap=16)
    check("Alt+4 on the first piece: an eighth, a rest, and the rest of the tie where it was (untied)",
          f5(s) == [(2880, 3360), (3840, 4320)], f5(s))
    written = sorted((n["s"], n["e"], n["d"]) for n in to_py(s.lua.eval(
        '(function() local o = {} for _, n in ipairs((require("score_reads").notes(0, MOCK.tracks[1]))) do '
        'if n.p == 77 then o[#o + 1] = { s = n.s, e = n.e, d = n.diff or false } end end return o end)()')) or [])
    check("...and the score has them written so (nothing differs from the MIDI)",
          written == [(2880, 3360, False), (3840, 4320, False)], written)

    s = Session(TIED)
    s.click(s.heads()[4])
    s.keys(DELETE)
    check("Delete on the second piece: the note ends at the barline, a rest in bar 2",
          f5(s) == [(2880, 3840)] and len(to_py(s.notes())) == 5, f5(s))

    s = Session(TIED)
    s.click(s.heads()[3])
    s.keys(DELETE)
    check("Delete on the first piece: a rest on beat 4, the second piece stays as a note of its own", f5(s) == [(3840, 4800)], f5(s))

    s = Session(TIED)
    h = s.heads()
    s.click(h[0])
    s.click(h[3], cap=1 | 8)                                 # Shift+click the tied note: the notes up to it, it as a whole
    check("Shift+click on a tied note: the notes up to it, the tied note whole (both noteheads)", len(sel_heads(s)) == 5, sel_heads(s))
    s.click(h[4])
    s.click(h[0])
    check("...and a click on another note selects that one as usual", len(sel_heads(s)) == 1, sel_heads(s))

    # a tie on one note of a chord: Enter on the E of C+E | C+E ties only the E (one MIDI note), the
    # C's stay struck; Enter on it again unties it
    CHORDS = SETUP.replace('for i, p in ipairs({ 72, 74, 76, 77, 79, 81, 83, 84 }) do notes[#notes + 1] = { (i - 1) * Q, i * Q, p, false } end',
                           'for i = 0, 1 do for _, p in ipairs({ 72, 76 }) do notes[#notes + 1] = { i * Q, (i + 1) * Q, p, false } end end')
    s = Session(CHORDS)

    def tie_count(sess):
        sess.idle()
        sess.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
        return len([o for o in to_py(sess.mock.ops) or [] if o["op"] == "tri"])

    no_tie = tie_count(s)
    s.click(s.heads()[0])                                    # the E of the first chord (above its C)
    s.keys(13)
    got = sorted((n[0], n[1], n[2]) for n in to_py(s.notes()))
    check("Enter on one note of a chord: only it is tied (one E over both chords), the C's stay",
          got == [(0, 960, 72), (0, 1920, 76), (960, 1920, 72)] and len(s.heads()) == 4 and tie_count(s) > no_tie,
          (got, len(s.heads()), tie_count(s), no_tie))
    s.click(s.heads()[0])
    s.keys(13)
    got = sorted((n[0], n[1], n[2]) for n in to_py(s.notes()))
    check("Enter on it again: untied (two E's)", got == [(0, 960, 72), (0, 960, 76), (960, 1920, 72), (960, 1920, 76)]
          and tie_count(s) == no_tie, (got, tie_count(s)))

    # a tie over the barline into a chord: G5 on beat 4, then E5 G5 C6 in the next bar; the chord's
    # G5 a few ticks late (played in), or at the start of the next item
    def tie_setup(nudge=0, split=False):
        ns = [(0, 960, 72), (960, 1920, 74), (1920, 2880, 76), (2880, 3840, 79),
              (3840 + nudge, 4800, 79), (3840, 4800, 76), (3840, 4800, 84), (4800, 5760, 86)]
        fmt = lambda lst: ", ".join("{%d, %d, %d, false}" % n for n in lst)
        if split:
            a = [n for n in ns if n[0] < 3840]
            b = [(n[0] - 3840, n[1] - 3840, n[2]) for n in ns if n[0] >= 3840]
            items = "{ pos = 0, len = 2, notes = { %s }, ccs = {} }, { pos = 2, len = 6, notes = { %s }, ccs = {} }" % (fmt(a), fmt(b))
        else:
            items = "{ pos = 0, len = 8, notes = { %s }, ccs = {} }" % fmt(ns)
        return 'MOCK.setup({ { name = "Piano", items = { %s } } }, { 1 })\nMOCK.ext["ScoreEditor/no_smooth"] = "1"\n' % items

    def g5s(sess):
        return sorted(tuple(x) for x in to_py(sess.lua.eval("""(function() local o = {} for _, it in ipairs(MOCK.tracks[1].items) do
            for _, n in ipairs(it.notes) do if n[3] == 79 then o[#o + 1] = { math.floor(it.pos * 1920 + 0.5) + n[1],
            math.floor(it.pos * 1920 + 0.5) + n[2] } end end end return o end)()""")) or [])

    for nudge, split, what in ((6, False, "its G5 6 ticks late (played in)"), (0, True, "at the start of the next item")):
        s = Session(tie_setup(nudge, split))
        before = tie_count(s)
        s.click(s.heads()[3])                                # G5 on beat 4
        s.keys(13)
        heads_now = len(s.heads())
        extra = ""
        if split:
            extra = s.lua.eval("MOCK.tracks[1].items[1].len")
        check("Enter on G5 before a chord " + what + ": one G5 held into the chord, the tie drawn, the chord still has three heads",
              g5s(s) == [(2880, 4800)] and tie_count(s) > before and heads_now == 8 and (not split or abs(extra - 2.5) < 1e-9),
              (g5s(s), tie_count(s), before, heads_now, extra))

    # ties: Enter ties the selected note to the same pitch right after it (merged into one MIDI note
    # held over the barline); on a tied note Enter unties it (split at the tie); with nothing after
    # it the note is held for its value again; a different pitch right after blocks it
    TIES = """
local Q = 960
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 16, notes = {
  { 2 * Q, 3 * Q, 74, false }, { 3 * Q, 4 * Q, 72, false }, { 4 * Q, 5 * Q, 72, false }, { 5 * Q, 6 * Q, 76, false },
  { 7 * Q, 8 * Q, 79, false } }, ccs = {} } } } }, { 1 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    s = Session(TIES)
    heads = s.heads()                                        # D5, C5 | C5, E5, ... G5
    s.click(heads[1])
    s.keys(13)
    notes = sorted((n[0], n[1], n[2]) for n in to_py(s.notes()))
    check("Enter: C5 on beat 4 tied over the barline to the next C5 (one MIDI note)",
          (2880, 4800, 72) in notes and not any(n[0] == 3840 for n in notes), notes)
    s.keys(13)                                               # still selected, now shown tied: untie
    notes = sorted((n[0], n[1], n[2]) for n in to_py(s.notes()))
    check("Enter on the tied note: untied again at the barline", (2880, 3840, 72) in notes and (3840, 4800, 72) in notes, notes)
    s.click(s.heads()[-1])                                   # G5 on beat 4 of bar 2: nothing after it
    s.keys(13)
    check("Enter on the last note: held for its value again, over the barline",
          (6720, 8640, 79) in sorted((n[0], n[1], n[2]) for n in to_py(s.notes())), to_py(s.notes()))
    s.click(s.heads()[0])                                    # D5: C5 follows, a different pitch
    s.keys(13)
    check("a different pitch right after: no tie", (1920, 2880, 74) in sorted((n[0], n[1], n[2]) for n in to_py(s.notes())))
    check("tie / untie are named undo steps", {"Score Editor: tie", "Score Editor: untie"} <= set(to_py(s.mock.undo) or []))

    # Shift+click: the notes from the last note clicked to this one; Y: the play cursor to the
    # earliest selected note
    s = Session(SETUP)
    hs = s.heads()
    s.click(hs[5])
    s.click(hs[1], cap=1 | 8)
    check("Shift+click: the notes from the last one clicked to it are selected (notes 2-6)",
          selected_starts(s) == [960, 1920, 2880, 3840, 4800], selected_starts(s))
    s.keys(ord("y"))
    cur = s.lua.eval("reaper.GetCursorPosition()")
    check("Y: the play cursor to the earliest selected note (beat 2: 0.5 s at 120 bpm)", abs(cur - 0.5) < 1e-6, cur)

    # transport buttons: go to start, play, pause, stop, go to end, as REAPER's
    s = Session(SETUP)
    s.idle()
    cmds = []
    for b in ("t_start", "t_play", "t_pause", "t_stop", "t_end"):
        s.click(tuple(to_py(s.lua.eval(f'{{ require("score_where").button("{b}") }}'))))
        cmds.append(s.lua.eval("MOCK.last_command"))
    check("transport buttons: go to start, play, pause, stop, go to end send REAPER's commands",
          cmds == [40042, 1007, 1008, 1016, 40043], cmds)

    # playing with whole bars selected solos their instruments; stopped, the solos are as before
    DUO = SETUP.replace('MOCK.setup({ { name = "Flute"', 'MOCK.setup({ { name = "Cello", items = {} }, { name = "Flute"')
    if DUO:
        s = Session(DUO)
        h = s.heads()
        s.click(((h[0][0] + h[1][0]) / 2, h[0][1]))            # bar 1 of the violins
        s.lua.execute("MOCK.playing = true"); s.idle()
        solo = to_py(s.lua.eval("{ MOCK.tracks[1].I_SOLO or 0, MOCK.tracks[2].I_SOLO or 0 }"))
        s.lua.execute("MOCK.playing = false"); s.idle()
        after = to_py(s.lua.eval("{ MOCK.tracks[1].I_SOLO or 0, MOCK.tracks[2].I_SOLO or 0 }"))
        check("playing with a bar selected solos its instrument (flute), stopped: unsoloed",
              solo == [0, 2] and after == [0, 0], (solo, after))

        # no undo point keeps that solo: edits made while playing are stored with every track's own
        # solo, so Ctrl+Z later doesn't solo them again for good (the playing solo back right after)
        s = Session(DUO)
        h = s.heads()
        s.click(((h[0][0] + h[1][0]) / 2, h[0][1]))            # bar 1 of the flute
        s.lua.execute("MOCK.playing = true"); s.idle()
        s.keys(UP); s.keys(UP)                                 # transposed twice while playing
        during = to_py(s.lua.eval("{ MOCK.tracks[1].I_SOLO or 0, MOCK.tracks[2].I_SOLO or 0 }"))
        kept = s.lua.eval("""(function() local o = {}
            for i = 1, #MOCK.undo_states do local v = MOCK.undo_states[i]
              if v then o[#o + 1] = v[MOCK.tracks[1]].I_SOLO .. "," .. v[MOCK.tracks[2]].I_SOLO end end
            return table.concat(o, " ") end)()""")
        s.lua.execute("MOCK.playing = false"); s.idle()
        s.keys(26)                                             # Ctrl+Z: back to the first transposition
        undone = to_py(s.lua.eval("{ MOCK.tracks[1].I_SOLO or 0, MOCK.tracks[2].I_SOLO or 0 }"))
        check("...edits while playing: the flute soloed meanwhile, the undo points keep no track settings at all"
              " (a transposition: only the items), Ctrl+Z after stopping leaves it unsoloed",
              during == [0, 2] and kept == "" and undone == [0, 0], (during, kept, undone))

    # a barline: click to select it, drag it to widen its bar; right-click: the next bar's signatures, a clef before it
    s = Session(SETUP)
    ops = frame_ops_e(s)
    bars = sorted(o["x"] for o in ops if o["op"] == "rect" and o["f"] == 1 and o["w"] <= 2 and o["h"] > 30 and o["x"] > SCORE_LEFT + 20)
    hs = s.heads()
    bl = [x for x in bars if x > hs[3][0]][0]                 # the end of bar 1
    ymid = sum(y for _, y in hs[:4]) / 4
    mid = s.drag((bl + 1, ymid), (bl + 28, ymid), record=True)   # three spaces right
    live = sorted(o["x"] for o in mid if o["op"] == "rect" and o["f"] == 1 and o["w"] <= 2 and o["h"] > 30 and o["x"] > SCORE_LEFT + 20)
    check("while a barline is dragged, the bar is laid out wider as it goes (its barline under the mouse)",
          any(abs(x - (bl + 28)) <= 3 for x in live) and bl not in live, (bl, live[:4]))
    widths = s.lua.eval('MOCK.projext["ScoreEditor/bar_widths"]') or ""
    check("dragging the end of bar 1's barline 3 spaces right: bar 1 wider (one undo step)",
          widths.startswith("0:") and float(widths.split(":")[1].split(";")[0]) > 1.05
          and (to_py(s.mock.undo) or [])[-1:] == ["Score Editor: bar width"], widths)
    bl2 = [o["x"] for o in frame_ops_e(s) if o["op"] == "rect" and o["f"] == 1 and o["w"] <= 2 and o["h"] > 30 and o["x"] > SCORE_LEFT + 20]
    bl2 = [x for x in sorted(bl2) if x > s.heads()[3][0]][0]
    s.lua.execute("MOCK.menu_choice = 0")
    s.click((bl2 + 1, ymid), cap=2)
    menu = s.lua.eval("MOCK.last_menu") or ""
    check("right-click a barline: the next bar's time / key signature, a clef change before it",
          "Time signature at bar 2" in menu and "Key signature at bar 2" in menu and "Clef change before bar 2" in menu, menu[:120])

    # a key signature change or a time signature: click it, Delete: the one before goes on
    SIGS = SETUP.replace('MOCK.ext["ScoreEditor/no_smooth"] = "1"',
                         'MOCK.ext["ScoreEditor/no_smooth"] = "1"\nMOCK.markers = { { qn = 4, bpm = 120, num = 3, den = 4 } }\n'
                         'MOCK.projext["ScoreEditor/keys"] = "1:2"')
    gls = to_py(runtime().eval("(require(\"score_glyphs\"))"))["glyphs"]
    ch = lambda name: chr(gls[name]["cp"])
    s = Session(SIGS)
    ops = frame_ops_e(s)
    sharp = sorted((o for o in ops if o["op"] == "text" and o["s"] == ch("sharp") and o["x"] > SCORE_LEFT), key=lambda o: o["x"])
    three = [o for o in ops if o["op"] == "text" and o["s"] == ch("time3") and o["face"] == "Leland" and o["x"] > SCORE_LEFT]
    def centre(o, g): return (o["x"] + (gls[g]["x0"] + gls[g]["x1"]) / 2 * 9, o["y"] + _music_ascent * o["size"] - (gls[g]["y0"] + gls[g]["y1"]) / 2 * 9)
    if sharp:
        s.click(centre(sharp[0], "sharp"))
        s.keys(DELETE)
    keys_after = s.lua.eval('MOCK.projext["ScoreEditor/keys"]')
    check("a key change clicked + Delete: gone (the first bar's key goes on)", sharp and keys_after == "", (len(sharp), keys_after))
    ops = frame_ops_e(s)                                    # (the key's room gone: found again)
    three = [o for o in ops if o["op"] == "text" and o["s"] == ch("time3") and o["face"] == "Leland" and o["x"] > SCORE_LEFT]
    if three:
        s.click(centre(three[0], "time3"))
        s.keys(DELETE)
    nums = [m[2] for m in (to_py(s.lua.eval("(function() local o = {} for _, m in ipairs(MOCK.markers or {}) do o[#o+1] = {m.qn or 0, m.pos or 0, m.num or 0} end return o end)()")) or [])]
    ops = frame_ops_e(s)
    check("a time signature clicked + Delete: the one before goes on (4/4, none drawn at bar 2)",
          three and 3 not in nums and not [o for o in ops if o["op"] == "text" and o["s"] == ch("time3") and o["face"] == "Leland"
                                           and o["x"] > SCORE_LEFT], (len(three), nums))

    # a trill line over notes 1-3: each chord under it trilled; its end handle dragged back: notes 1-2
    s = Session(SETUP)
    hs = s.heads()
    s.click(hs[0]); s.click(hs[2], cap=1 | 8)
    rclick(s, s.heads()[0], menu_id(rclick(s, s.heads()[0], 0), "Ornament", "Trill with a line (over the selected notes)"))
    orn = s.lua.eval('MOCK.tracks[1].items[1].take.ext["P_EXT:ScoreEditor.ornament"]') or ""
    gen = (s.lua.eval('MOCK.tracks[1].items[1].take.ext["P_EXT:ScoreEditor.ornnotes"]') or "").split()
    starts = sorted({int(g.split(":")[0]) // 960 for g in gen})
    check("trill line over notes 1-3: stored to their end, every one trilled to its own upper neighbour (E5: F5)",
          orn.startswith("0:tl:2:") and ":2880:" in orn and starts == [0, 1, 2]
          and max(int(g.split(":")[1]) for g in gen if int(g.split(":")[0]) // 960 == 2) == 77
          and max(int(g.split(":")[1]) for g in gen if int(g.split(":")[0]) // 960 == 0) == 74, (orn, starts, gen))
    ops = frame_ops_e(s)
    gls = to_py(runtime().eval("(require(\"score_glyphs\"))"))["glyphs"]
    tr = [o for o in ops if o["op"] == "text" and o["s"] == chr(gls["ornamentTrill"]["cp"]) and o["x"] > SCORE_LEFT]
    dots = [o for o in ops if o["op"] == "rect" and o["f"] == 1 and 1 <= o["w"] <= 3 and 1 <= o["h"] <= 3 and o["x"] > SCORE_LEFT]
    check("...drawn as tr and a dotted line", len(tr) == 1 and len(dots) >= 5, (len(tr), len(dots)))
    if tr:
        s.click((tr[0]["x"] + 4, tr[0]["y"] + _music_ascent * tr[0]["size"] - 4))
        handle = [o for o in frame_ops_e(s) if o["op"] == "circle" and o["f"] == 1 and o["c"][:3] == [1, 1, 1]]
        if handle:
            hx, hy = handle[0]["x"], handle[0]["y"]
            mid = s.drag((hx, hy), (s.heads()[2][0] - 14, hy), record=True)   # back to just before note 3
            dmid = [o for o in mid if o["op"] == "rect" and o["f"] == 1 and 1 <= o["w"] <= 3 and 1 <= o["h"] <= 3 and o["x"] > SCORE_LEFT]
            check("while its end is dragged, the dotted line is drawn that long already", 0 < len(dmid) < len(dots), (len(dmid), len(dots)))
        orn2 = s.lua.eval('MOCK.tracks[1].items[1].take.ext["P_EXT:ScoreEditor.ornament"]') or ""
        gen2 = (s.lua.eval('MOCK.tracks[1].items[1].take.ext["P_EXT:ScoreEditor.ornnotes"]') or "").split()
        starts2 = sorted({int(g.split(":")[0]) // 960 for g in gen2})
        n3 = [n for n in to_py(s.notes()) if n[0] == 1920]
        check("its end handle dragged back to note 3: the line ends there, note 3 plays as written (no trill)",
              handle and ":1920:" in orn2 and starts2 == [0, 1] and n3 and n3[0][1] - n3[0][0] == 960, (orn2, starts2, n3))

    # dragging: a note up one space (two staff steps, in C major), rubber band, Alt+drag pans
    s = Session(SETUP)
    heads = s.heads()
    x, y = heads[2]                                          # E5
    ops = s.drag((x, y), (x + 1, y - 9), record=True)       # 9 px = one space at the default zoom
    ghosts = [o for o in ops if o["op"] == "text" and o["face"] == "Leland" and abs(o["c"][3] - 0.55) < 1e-6]
    moved = [(o["x"] + 0.55 * o["size"] / 4 * 1.37, o["y"] + _music_ascent * o["size"]) for o in ops
             if o["op"] == "text" and o["face"] == "Leland" and o["s"] in NOTEHEADS and o["x"] > SCORE_LEFT]
    near = lambda px, py: [m for m in moved if abs(m[0] - px) < 4 and abs(m[1] - py) < 2.5]
    check("dragging a note: the score shows it moved as it goes (no ghost, nothing left where it was)",
          not ghosts and len(near(x, y - 9)) == 1 and not near(x, y), (len(ghosts), near(x, y - 9), near(x, y)))
    check("dragging a note shows the new pitch", any(o["op"] == "text" and o["s"] == "G5" for o in ops))
    notes = to_py(s.notes())
    check("drag up one space moved E5 to G5 (one undo step)", [n[2] for n in notes if n[0] == 1920] == [79]
          and (to_py(s.mock.undo) or [])[-1:] == ["Score Editor: move notes"], ([n[2] for n in notes if n[0] == 1920], to_py(s.mock.undo)))
    heads = s.heads()
    (x5, y5), (x7, _) = heads[4], heads[6]
    s.drag((x5 - 8, y5 - 40), (x7 + 8, y5 + 40))
    sel = [n[0] // 960 + 1 for n in to_py(s.notes()) if n[3]]
    check("rubber band selected notes 5 to 7", sel == [5, 6, 7], sel)
    s = Session(SETUP + ("gfx.w = 380\n"))   # narrow window: the score can scroll
                                                             # (pages: the page's margin and the palette take more)
    s.click(s.heads()[1])
    seen = {round(h[1]) for h in s.heads()}                  # every note has its own pitch (height)
    s.drag((316, 300), (166, 300), cap=1 | 16)
    sel2 = [n[0] // 960 + 1 for n in to_py(s.notes()) if n[3]]
    now = {round(h[1]) for h in s.heads()}
    check("Alt+drag pans (later notes come into view) without changing the selection",
          sel2 == [2] and len(now - seen) >= 2, (sel2, sorted(seen), sorted(now)))

    # adding notes directly: an empty instrument track is a staff; a double-click adds nothing (it
    # did: note input is N, then a click); note input shows the note a click would add; A-G after a
    # selected note adds it
    s = Session("""
local Q = 960
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 8, notes = { {0, Q, 72, false}, {Q, 2 * Q, 74, false} }, ccs = {} } } },
             { name = "Oboe", instrument = 0, items = {} } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"
""")
    s.idle()
    s.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
    ops = to_py(s.mock.ops) or []
    oboe = [o for o in ops if o["op"] == "text" and o["s"] == "Oboe"]
    check("an instrument track without notes is shown as a staff", len(oboe) == 1, [o["s"] for o in ops if o["op"] == "text" and o["face"] != "Leland"][:8])
    if oboe:
        y_mid = oboe[0]["y"] + oboe[0]["size"] / 2              # the name is centred on the staff
        x0 = s.heads()[0][0]                                      # beat 1 (same time as the flute's first note)
        OBOE = """(function() local out = {}
            for _, it in ipairs(MOCK.tracks[2].items or {}) do for _, n in ipairs(it.notes) do out[#out + 1] = { n[1], n[3] } end end
            return out end)()"""
        s.click((x0, y_mid))
        s.click((x0, y_mid))
        dbl_notes = to_py(s.lua.eval(OBOE)) or []
        dbl_input = s.lua.eval("(function() for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); "
                               "if not n then break end; if n == 'st' then return v.input end end end)()")
        s.keys(ord("n"))
        s.click((x0, y_mid))
        oboe_notes = to_py(s.lua.eval(OBOE)) or []
        check("a double-click on the empty staff adds nothing, nor starts note input; N, then a click: B4 there (new item)",
              dbl_notes == [] and not dbl_input and oboe_notes == [[0, 71]], (dbl_notes, dbl_input, oboe_notes))
        check("...the new item isn't looped (REAPER makes new MIDI items looped by default)",
              s.lua.eval("MOCK.tracks[2].items[1] and MOCK.tracks[2].items[1].loop") == 0,
              s.lua.eval("MOCK.tracks[2].items[1] and MOCK.tracks[2].items[1].loop"))
        s.frame("gfx.mouse_x, gfx.mouse_y = %.2f, %.2f" % (x0 + 60, y_mid - 9))
        s.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
        ops = to_py(s.mock.ops) or []
        ghost = [o for o in ops if o["op"] == "text" and o["face"] == "Leland" and abs(o["c"][3] - 0.75) < 1e-6]
        check("note input previews the note under the mouse", len(ghost) == 1 and any(o["op"] == "text" and o["s"] == "D5" for o in ops),
              [o["s"] for o in ops if o["op"] == "text" and o["face"] != "Leland"][-3:])
        s.keys(46)                                                # . : a dotted value
        s.frame("gfx.mouse_x, gfx.mouse_y = %.2f, %.2f" % (x0 + 61, y_mid - 9))
        s.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
        ops = to_py(s.mock.ops) or []
        ghost = [o for o in ops if o["op"] == "text" and o["face"] == "Leland" and abs(o["c"][3] - 0.75) < 1e-6]
        dot = [o for o in ghost if o["s"] == AUG_DOT]
        head = [o for o in ghost if o["s"] != AUG_DOT]
        check("...a dotted value: the preview has its dot, right of the head, in the space above it (D5 is on a line)",
              len(dot) == 1 and len(head) == 1 and dot[0]["x"] > head[0]["x"] and dot[0]["y"] < head[0]["y"],
              [(o["s"], round(o["x"]), round(o["y"])) for o in ghost])
        s.keys(46)                                                # a second dot
        s.frame("gfx.mouse_x, gfx.mouse_y = %.2f, %.2f" % (x0 + 62, y_mid - 9))
        s.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
        ops = to_py(s.mock.ops) or []
        ghost = [o for o in ops if o["op"] == "text" and o["face"] == "Leland" and abs(o["c"][3] - 0.75) < 1e-6]
        dots = [o for o in ghost if o["s"] == AUG_DOT]
        check("...double-dotted input previews two augmentation dots",
              len(dots) == 2 and dots[0]["x"] < dots[1]["x"],
              [(o["s"], round(o["x"]), round(o["y"])) for o in ghost])
        s.keys(46)                                                # cycle back to plain
        s.keys(27)                                                # leave note input
    s.click(s.heads()[0])                                         # select the flute's C5
    s.keys(ord("e"))
    fl = sorted((n[0], n[2]) for n in to_py(s.notes()))
    check("E typed with a note selected adds E5 after it", (960, 76) in fl, fl)

    # note palette (left edge)
    s = Session(SETUP)
    heads = s.heads()
    s.click(pal(1, 2, 2))                                           # 8th, nothing selected: note input on
    xb3 = heads[-1][0] + 70                                   # into the empty bar 3
    ops_staff = heads[0][1] + 4.5                             # C5 is in the third space: the middle line is half a space lower
    s.click((xb3, ops_staff))
    new = [n for n in to_py(s.notes()) if n[0] >= 7680]
    check("palette 8th + click in the score enters an 8th note (B4 on the middle line)",
          len(new) == 1 and new[0][1] - new[0][0] == 480 and new[0][2] == 71, new)
    s.click(pal(2, 1, 1))                                        # sharp on the selected (new) note
    new = [n for n in to_py(s.notes()) if n[0] >= 7680]
    check("palette sharp makes the selected note B#4", len(new) == 1 and new[0][2] == 72, new)
    s.click(pal(1, 2, 2))                                           # the active value again: note input stays on
    n_before = len(to_py(s.notes()))
    s.click((xb3 + 30, ops_staff))                            # (in pages bar 3 has moved right: a note in bar 2 then)
    check("clicking the active value again keeps note input (a click enters another note)",
          len(to_py(s.notes())) == n_before + 1, [n for n in to_py(s.notes()) if n[0] >= 3840])
    s = Session(SETUP)                                        # a note selected, note input off: the value is its own
    s.click(s.heads()[1])
    s.click(pal(1, 3, 1))                                     # 16th
    ns = sorted((n[0], n[1], n[2]) for n in to_py(s.notes()))
    check("a note selected (not in note input): clicking a value gives it that value (D5 a 16th), the notes after it in place",
          (960, 1200, 74) in ns and (1920, 2880, 76) in ns and len(ns) == 8, ns)

    # triplets from the palette: 8th + triplet, three clicks -> three notes of 320 ticks in a row
    s = Session(SETUP)
    heads = s.heads()
    s.click(pal(1, 2, 2))
    s.click(pal(1, 5, 2))                                        # triplets
    xb3, yl = heads[-1][0] + 70, heads[0][1] + 4.5
    for k in range(3):
        s.click((xb3 + k * 0.1, yl))                          # each click at the caret position snaps to the next third
    trip = sorted((n[0], n[1] - n[0]) for n in to_py(s.notes()) if n[0] >= 7680)
    check("palette triplet: entered 8ths are triplet 8ths (320 ticks)", len(trip) >= 1 and all(d == 320 for _, d in trip), trip)

    # Ctrl+3 / 5 / 6 / 7: the selected notes made a tuplet, once (not a mode): in note input the note
    # just entered becomes the first of a group (the rest of it rests), the next notes plain after it;
    # several selected notes are compressed into one; the score shows the 5 / 7 over the group
    def tuplet_numbers(sess):
        sess.idle()
        sess.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
        return sorted(o["s"] for o in to_py(sess.mock.ops) or [] if o["op"] == "text" and o.get("italic") and o["x"] > SCORE_LEFT)
    def from_bar3(sess):
        return sorted((n[0], n[1] - n[0]) for n in to_py(sess.notes()) if n[0] >= 7680)
    s = Session(SETUP)
    s.click(s.heads()[-1])                                    # G5 at 6720: the caret goes to bar 3 (7680)
    s.keys(ord("n"), ord("4"), ord("c"))                      # note input, an 8th C
    s.keys(ord("5"), cap=4)                                   # Ctrl+5: that 8th the first of a quintuplet
    s.keys(ord("d"), 27)                                      # the next note: a plain 8th, after the group
    q = from_bar3(s)
    check("Ctrl+5 on the note just entered: the first 8th of a quintuplet (384), rests to the end of the group "
          "(two beats), the next note a plain 8th after it", q == [(7680, 384), (9600, 480)], q)
    check("...drawn as a quintuplet (a 5 over the group)", "5" in tuplet_numbers(s), tuplet_numbers(s))
    s = Session(SETUP)
    s.click(s.heads()[-1])
    s.keys(ord("n"), ord("4"), *[ord(ch) for ch in "cdefg"], 27)   # five plain 8ths
    hs = s.heads()
    s.drag((hs[-5][0] - 8, hs[-5][1] - 60), (hs[-1][0] + 8, hs[-5][1] + 60))   # the five selected (rubber band)
    s.keys(ord("5"), cap=4)
    q = from_bar3(s)
    check("five 8ths selected + Ctrl+5: a quintuplet over two beats (384 each), the 8th they no longer take a rest",
          q == [(7680, 384), (8064, 384), (8448, 384), (8832, 384), (9216, 384)], q)
    check("...one undo step", (to_py(s.mock.undo) or [])[-1:] == ["Score Editor: tuplet"], to_py(s.mock.undo))
    s.click(s.heads()[-4])                                    # the quintuplet's second 8th
    s.keys(ord("3"), cap=16)                                  # Alt+3: a 16th
    q = from_bar3(s)
    check("a note inside a quintuplet made a 16th: a 16th of the quintuplet (192), the others in place",
          q == [(7680, 384), (8064, 192), (8448, 384), (8832, 384), (9216, 384)], q)
    check("...still drawn as one quintuplet (over the two beats)", tuplet_numbers(s) == ["5"], tuplet_numbers(s))
    s = Session(SETUP)
    s.click(s.heads()[-1])
    s.keys(ord("n"), ord("3"), *[ord(ch) for ch in "cdefgab"], 27)   # seven plain 16ths
    hs = s.heads()
    s.drag((hs[-7][0] - 8, hs[-7][1] - 60), (hs[-1][0] + 8, hs[-7][1] + 60))
    s.keys(ord("7"), cap=4)
    q = [n for n, _ in from_bar3(s)]
    want = [7680 + round(k * 960 / 7) for k in range(7)]
    check("seven 16ths selected + Ctrl+7: a septuplet in a beat (on its sevenths, rounded to the tick)", q == want, (q, want))
    check("...drawn as a septuplet (a 7 over the group)", "7" in tuplet_numbers(s), tuplet_numbers(s))
    s = Session(SETUP)
    s.click(s.heads()[1])                                     # the quarter D5 at 960, not in note input
    s.keys(ord("3"), cap=4)
    q = sorted((n[0], n[1] - n[0]) for n in to_py(s.notes()) if 960 <= n[0] < 3840)
    check("Ctrl+3 on a clicked quarter: a quarter of a triplet (640), the rest of the group (two beats) rests, "
          "the note after it in place", q == [(960, 640), (2880, 960)], q)

    # hiding a marking (right-click > Hide, or Ctrl+Shift+H): drawn greyed out, still in force
    def dyn_ops(sess):
        sess.idle()
        sess.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
        return [o for o in to_py(sess.mock.ops) or [] if o["op"] == "text" and o["face"] == "Leland Text" and o["x"] > SCORE_LEFT]
    s = Session(SETUP)
    s.click(s.heads()[2])
    s.click(pal(3, 3, 2))                                     # f on note 3
    f = dyn_ops(s)
    fx, fy = f[0]["x"] + 4, f[0]["y"] + 10                     # (inside the f's box)
    s.lua.execute("MOCK.menu_choice = 1")
    s.click((fx, fy), cap=2)                                   # right-click > Hide
    s.lua.execute("MOCK.menu_choice = 0")
    g = dyn_ops(s)
    check("right-click a dynamic > Hide: drawn greyed out", g and [round(v, 2) for v in g[0]["c"][:3]] == [0.62, 0.62, 0.62],
          [o["c"] for o in g])
    check("...still in force (its CC unchanged), kept with the project",
          [c[2] for c in s.ccs(11)] == [96] and "dyn|f|" in (s.lua.eval('MOCK.projext["ScoreEditor/hidden_marks"]') or ""),
          (s.ccs(11), s.lua.eval('MOCK.projext["ScoreEditor/hidden_marks"]')))
    s.click((fx, fy))                                          # select it, then Ctrl+Shift+H: shown again
    s.keys(8, cap=4 | 8)
    g = dyn_ops(s)
    check("...Ctrl+Shift+H on it: shown again (black)", g and [round(v, 2) for v in g[0]["c"][:3]] == [0, 0, 0],
          [o["c"] for o in g])

    # select more: Ctrl+A the whole score (a passage: its notes too), Ctrl+G go to bar; Filter by:
    # every marking of a kind selected in the selected bars, else the whole score
    def sub_number(menu, header, label):
        n, inside = 0, False
        for part in menu.split("|"):
            if part.startswith(">"):
                inside = part[1:].startswith(header)
                continue
            if part == "":
                continue
            n += 1
            if inside and part.lstrip("<!#").startswith(label):
                return n
    s = Session(SETUP)
    s.keys(1, cap=4)                                           # Ctrl+A
    check("Ctrl+A: every note selected (the whole score as the passage)",
          [n[0] for n in to_py(s.notes()) if n[3]] == [i * 960 for i in range(8)], [n[0] for n in to_py(s.notes()) if n[3]])
    s.lua.execute('MOCK.user_input = "2"')
    s.keys(7, cap=4)                                           # Ctrl+G: bar 2
    check("Ctrl+G 2: the edit cursor at bar 2 (2 s)", abs(float(s.lua.eval("MOCK.cursor")) - 2.0) < 1e-6, s.lua.eval("MOCK.cursor"))
    s = Session(SETUP)
    for k, button in ((2, pal(3, 3, 2)), (5, pal(3, 2, 1))):  # f on note 3, p on note 6
        s.click(s.heads()[k])
        s.click(button)
    s.keys(27)
    hide_dyn = toolbar_pick(s, "Filter ", "Dynamics", "Filter by")
    s.keys(8, cap=4 | 8)
    greys = [o for o in dyn_ops(s) if [round(v, 2) for v in o["c"][:3]] == [0.62, 0.62, 0.62]]
    check("Filter by > Dynamics (nothing selected), Ctrl+Shift+H: both dynamics greyed out, still in force",
          hide_dyn and len(greys) == 2 and len(s.ccs(11)) == 2, (hide_dyn, len(greys), s.ccs(11)))
    h = s.heads()
    s.click(((h[4][0] + h[5][0]) / 2, h[0][1]))                # bar 2 selected
    del_dyn = toolbar_pick(s, "Filter ", "Dynamics", "Filter by")
    s.keys(6579564)                                            # Delete
    check("...on bar 2, Delete: its p gone (one undo step), bar 1's f stays",
          del_dyn and [c[0] for c in s.ccs(11)] == [1919] and (to_py(s.mock.undo) or [])[-1:] == ["Score Editor: delete 1 markings"],
          (del_dyn, s.ccs(11), (to_py(s.mock.undo) or [])[-3:]))

    # stem and beam overrides: X flips the selected notes' stems; note menu > Beam breaks / joins
    EIGHTHS = '''
local Q = 960
local notes = {}
for i = 0, 7 do notes[#notes + 1] = { i * Q // 2, (i + 1) * Q // 2, 67 + i, false } end
notes[#notes + 1] = { 4 * Q, 5 * Q, 72, false }
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 8, notes = notes, ccs = {} } } } }, { 1 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"
'''
    def frame_ops(sess):
        sess.idle()
        sess.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
        return to_py(sess.mock.ops) or []
    def beams(ops):                                         # slanted beams: 4-point shapes in the score
        return len([o for o in ops if o["op"] == "tri" and len(o["pts"]) == 8 and o["pts"][0] > SCORE_LEFT])
    def stem_up(ops, head):                                 # the stem by this head: above it?
        st_ = [o for o in ops if o["op"] == "rect" and o["f"] == 1 and o["h"] > 15 and o["w"] <= 2
               and head[0] - 8 <= o["x"] <= head[0] + 8]
        return st_ and st_[0]["y"] + st_[0]["h"] <= head[1] + 4
    s = Session(EIGHTHS)
    before = beams(frame_ops(s))
    q = s.heads()[-1]                                       # the quarter C5 (stem down by default)
    s.click(q)
    up0 = stem_up(frame_ops(s), q)
    s.keys(ord("x"))
    ops = frame_ops(s)
    check("X flips the selected note's stem (C5: down by default, up now), kept with the take",
          up0 is False and stem_up(ops, s.heads()[-1]) is True and ":u" in (s.lua.eval('MOCK.tracks[1].items[1].take.ext["P_EXT:ScoreEditor.notation"]') or ""),
          (up0, stem_up(ops, s.heads()[-1]), s.lua.eval('MOCK.tracks[1].items[1].take.ext["P_EXT:ScoreEditor.notation"]')))
    def note_menu_pick(idx, header, label):
        h = s.heads()[idx]
        s.lua.execute("MOCK.menu_choice = 0"); s.click(h); s.click(h, cap=2)
        n = sub_number(s.lua.eval("MOCK.last_menu") or "", header, label)
        s.lua.execute(f"MOCK.menu_choice = {n}"); s.click(h, cap=2); s.lua.execute("MOCK.menu_choice = 0")
        return n
    s = Session(EIGHTHS)
    note_menu_pick(2, "Beam", "Join")                       # the third 8th joined to the second
    joined = beams(frame_ops(s))
    note_menu_pick(2, "Beam", "Automatic")
    back = beams(frame_ops(s))
    note_menu_pick(1, "Beam", "Break")                      # the second 8th: its pair broken
    broken = beams(frame_ops(s))
    check("Beam > Join on the third 8th: beats 1 and 2 under one beam (one beam fewer); Automatic: as before; "
          "Break on the second 8th: its pair split (one beam fewer, flags)", before >= 2 and joined == before - 1 and back == before and broken == before - 1,
          (before, joined, back, broken))

    # transposing instruments: a Bb clarinet in a transposed score (Score menu) shows written pitch, a
    # major second up, in its written key (2 sharps for C major); what's typed or altered there is
    # the written note, the MIDI stays at concert pitch
    CL = '''
local Q = 960
MOCK.setup({ { name = "Clarinet in Bb", items = { { pos = 0, len = 8, notes = { { 0, Q, 72, false } }, ccs = {} } } },
             { name = "Flute", items = { { pos = 0, len = 8, notes = { { 0, Q, 72, false }, { Q, 2 * Q, 74, false }, { 2 * Q, 3 * Q, 76, false } }, ccs = {} } } } }, { 1 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"
'''
    def sharps_before(sess, head):                       # key signature sharps on the clarinet's staff
        ops = frame_ops(sess)
        return len([o for o in ops if o["op"] == "text" and o["face"] == "Leland" and o["s"] == SHARP
                    and SCORE_LEFT < o["x"] < head[0] - 20 and abs(music_baseline(o) - head[1]) < 60])
    s = Session(CL)
    concert = s.heads()[0]
    s.frame(score_button(s) + "MOCK.menu_choice = 0; " + menu_cap(s)); s.frame("gfx.mouse_cap = 0"); s.idle()
    tr_id = menu_number_of(s.lua.eval("MOCK.last_menu") or "", "Transposed score")
    s.frame(score_button(s) + f"MOCK.menu_choice = {tr_id or 0}; " + menu_cap(s)); s.frame("gfx.mouse_cap = 0"); s.idle()
    written = min(s.heads(), key=lambda h: abs(h[0] - concert[0]) + abs(h[1] - concert[1]))
    check("Score > Transposed score: the Bb clarinet's C5 (concert) drawn a step higher (written D5), its key 2 sharps",
          tr_id and s.lua.eval('MOCK.projext["ScoreEditor/written"]') == "1" and abs((concert[1] - written[1]) - 4.5) < 0.6
          and sharps_before(s, written) == 2, (tr_id, concert, written, sharps_before(s, written)))
    s.click(written)
    s.click(pal(2, 1, 1))                                   # sharp: written D#5 = concert C#5
    cl = sorted((n[0], n[1]) for n in to_py(s.lua.eval("(function() local o = {} for _, n in ipairs(MOCK.tracks[1].items[1].notes) do o[#o+1] = {n[1], n[3]} end return o end)()")))
    check("...a sharp on the written D: D# written, C# (73) in the MIDI", cl == [(0, 73)], cl)
    s.keys(ord("n"), ord("e"), 27)                          # note input after it: a written E = concert D
    cl = sorted((n[0], n[1]) for n in to_py(s.lua.eval("(function() local o = {} for _, n in ipairs(MOCK.tracks[1].items[1].notes) do o[#o+1] = {n[1], n[3]} end return o end)()")))
    check("...E typed: the written E, D5 (74) in the MIDI", (960, 74) in cl, cl)

    # grace notes: "/" on a selected note adds one a step above it, a 32nd before it (played before
    # the beat), drawn small (out of the rhythm), clickable; in note input "/" makes the next note
    # typed a grace note before the caret, then the main note
    s = Session(SETUP)
    s.click(s.heads()[1])                                   # D5 at 960
    s.keys(ord("/"))
    ns = sorted((n[0], n[1] - n[0], n[2]) for n in to_py(s.notes()))
    ops = frame_ops(s)
    small = [o for o in ops if o["op"] == "text" and o["face"] == "Leland" and o["s"] == NOTEHEAD_BLACK and o["x"] > SCORE_LEFT]
    sizes = sorted({o["size"] for o in small})
    check("/ on D5: a grace E5 (76) a 32nd before it (840..960), flagged an acciaccatura, drawn small; the bar's rhythm unchanged",
          (840, 120, 76) in ns and (960, 960, 74) in ns and s.lua.eval('MOCK.tracks[1].items[1].take.ext["P_EXT:ScoreEditor.grace"]') == "840:a"
          and len(sizes) == 2 and sizes[0] < sizes[1] * 0.8 and len(s.heads()) == 9, (ns[:4], sizes, len(s.heads())))   # (8 + its small head)
    g = [o for o in small if o["size"] == sizes[0]][0]
    s.click((g["x"] + 2, g["y"] + _music_ascent * g["size"]))       # the grace note's head
    s.keys(UP)
    ns = sorted((n[0], n[2]) for n in to_py(s.notes()))
    check("...clicked and moved up a step: F5 (77)", (840, 77) in ns, ns[:4])
    s = Session(SETUP)
    s.click(s.heads()[-1])
    s.keys(ord("n"), ord("/"), ord("a"), ord("b"), 27)
    ns = sorted((n[0], n[1] - n[0], n[2]) for n in to_py(s.notes()) if n[0] >= 7000)
    check("note input: / A B: a grace A5 just before the caret, B5 on it", ns == [(7560, 120, 81), (7680, 960, 83)], ns)

    # ornaments (note menu > Ornament): drawn, and played by notes of their own that the score leaves
    # out; the main note plays its first 32nd, its written value kept
    def midi(sess, track=1):
        return sorted(tuple(n) for n in to_py(sess.lua.eval(f"(function() local o = {{}} for _, it in ipairs(MOCK.tracks[{track}].items) do "
                                                             "for _, n in ipairs(it.notes) do o[#o+1] = {n[1], n[2] - n[1], n[3]} end end return o end)()")))
    def pick(sess, idx, header, label):
        h = sess.heads()[idx]
        sess.lua.execute("MOCK.menu_choice = 0"); sess.click(h); sess.click(h, cap=2)
        n = sub_number(sess.lua.eval("MOCK.last_menu") or "", header, label)
        sess.lua.execute(f"MOCK.menu_choice = {n or 0}"); sess.click(h, cap=2); sess.lua.execute("MOCK.menu_choice = 0")
        return n
    s = Session(SETUP)
    pick(s, 1, "Ornament", "Trill")                         # D5 (960..1920): trill
    m = [x for x in midi(s) if 960 <= x[0] < 1920]
    ops = frame_ops(s)
    trs = [o for o in ops if o["op"] == "text" and o["face"] == "Leland" and o["s"] == ORN_TRILL]
    waves = [o for o in ops if o["op"] == "text" and o["face"] == "Leland" and o["s"] == WIGGLE_TRILL]
    check("Trill on D5: played D (a 32nd), then E D E... to its end; the score unchanged (8 notes, a quarter D5), tr and its wavy line drawn",
          m[0] == (960, 120, 74) and [x[2] for x in m[:4]] == [74, 76, 74, 76] and m[-1][0] + m[-1][1] == 1920
          and len(s.heads()) == 8 and len(trs) == 1 and len(waves) >= 1, (m[:5], len(s.heads()), len(trs), len(waves)))
    s.click((trs[0]["x"] + 3, trs[0]["y"] + _music_ascent * trs[0]["size"] - 4))
    s.keys(DELETE)
    m = [x for x in midi(s) if 960 <= x[0] < 1920]
    check("...Delete on the tr: the trill's notes gone, D5 a quarter again", m == [(960, 960, 74)], m)
    pick(s, 1, "Ornament", "Mordent (upper)")
    m = [x for x in midi(s) if 960 <= x[0] < 1920]
    check("Mordent (upper) on D5: D E (32nds) then D to its end", m == [(960, 120, 74), (1080, 120, 76), (1200, 720, 74)], m)
    s = Session('''
local Q = 960
MOCK.setup({ { name = "Piano", items = { { pos = 0, len = 8, notes = { { 0, Q, 60, false }, { 0, Q, 64, false }, { 0, Q, 67, false },
                                                                       { Q, 2 * Q, 72, false }, { 2 * Q, 3 * Q, 76, false } }, ccs = {} } } } }, { 1 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"
''')
    pick(s, 0, "Ornament", "Arpeggio")
    starts = sorted((x[2], x[0]) for x in midi(s) if x[0] < 960)
    check("Arpeggio on C E G: their starts staggered bottom to top (within a 32nd), their ends as written",
          [p for p, _ in starts] == [60, 64, 67] and starts[0][1] == 0 and 0 < starts[1][1] < starts[2][1] <= 120
          and all(x[0] + x[1] == 960 for x in midi(s) if x[2] in (60, 64, 67)), (starts, midi(s)[:4]))
    h = [x for x in s.heads()]
    top_c = max((x for x in h if x[0] > h[0][0] + 10), key=lambda x: -x[1])   # (the C5 after the chord)
    pick(s, h.index(sorted(h, key=lambda x: x[0])[3]), "Ornament", "Glissando")
    run = [x for x in midi(s) if 960 <= x[0] < 1920]
    check("Glissando from C5 to E5: C5 half its value, then C#5 D5 D#5 to the E", [x[2] for x in run] == [72, 73, 74, 75]
          and run[0][1] == 480, run)

    # a second voice: halves C5 E5 over quarters A4 G4 F4 E4 on one staff; the quarters into voice 2
    # (Ctrl+Alt+2): the halves stems up, unbroken; the quarters stems down; the MIDI as it was
    V2 = '''
local Q = 960
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 8, notes = {
  { 0, 2 * Q, 72, false }, { 2 * Q, 4 * Q, 76, false },
  { 0, Q, 69, false }, { Q, 2 * Q, 67, false }, { 2 * Q, 3 * Q, 65, false }, { 3 * Q, 4 * Q, 64, false } }, ccs = {} } } } }, { 1 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"
'''
    def heads_kinds(sess):                                  # (half noteheads, black noteheads) in the score
        ops = frame_ops(sess)
        hs = [o for o in ops if o["op"] == "text" and o["face"] == "Leland" and o["x"] > SCORE_LEFT]
        return len([o for o in hs if o["s"] == NOTEHEAD_HALF]), len([o for o in hs if o["s"] == NOTEHEAD_BLACK])
    def stems(sess):                                        # stems: (x, top y, bottom y)
        return [(o["x"], o["y"], o["y"] + o["h"]) for o in frame_ops(sess) if o["op"] == "rect" and o["f"] == 1
                and o["w"] <= 2 and o["h"] > 15 and o["x"] > SCORE_LEFT]
    s = Session(V2)
    before = heads_kinds(s)
    midi0 = midi(s)
    lows = sorted([h for h in s.heads()], key=lambda h: -h[1])[:4]  # the four lowest heads: the quarters
    s.drag((min(h[0] for h in lows) - 8, max(h[1] for h in lows) + 6), (max(h[0] for h in lows) + 8, min(h[1] for h in lows) - 3))
    sel = sorted(n[2] for n in to_py(s.notes()) if n[3])
    s.keys(ord("2"), cap=4 | 16)                            # Ctrl+Alt+2
    after = heads_kinds(s)
    st_ = stems(s)
    hs = s.heads()
    up = [h for h in hs if any(abs(x - h[0]) < 14 and y2 <= h[1] + 3 for x, y1, y2 in st_)]
    down = [h for h in hs if any(abs(x - h[0]) < 14 and y1 >= h[1] - 3 for x, y1, y2 in st_)]
    check("voice 2: before, one voice (the halves cut at the quarters, tied: no half notes); the quarters into voice 2 (Ctrl+Alt+2): "
          "two half notes stems up over four quarters stems down, the MIDI as it was",
          sel == [64, 65, 67, 69] and before[0] == 0 and after == (2, 4) and midi(s) == midi0
          and len(up) >= 2 and len(down) >= 4, (sel, before, after, len(up), len(down)))

    # T / K / Q: the tempo, time signature and clef menus of the bar (as its right-click menu)
    s = Session(SETUP)
    s.lua.execute("MOCK.menu_choice = 0")
    s.keys(ord("t")); tmenu = s.lua.eval("MOCK.last_menu") or ""
    s.keys(ord("k")); kmenu = s.lua.eval("MOCK.last_menu") or ""
    s.click(s.heads()[1]); s.keys(ord("q")); qmenu = s.lua.eval("MOCK.last_menu") or ""
    check("T: the tempo menu; K: the time signature menu; Q (a note selected): the clef menu",
          "rit." in tmenu and "4/4" in kmenu and "3/4" in kmenu and "Bass" in qmenu and "Treble" in qmenu,
          (tmenu[:60], kmenu[:40], qmenu[:60]))
    s = Session(SETUP)
    s.keys(ord("k"))
    parts = [p for p in (s.lua.eval("MOCK.last_menu") or "").split("|") if p and not p.startswith(">")]
    n = next(i + 1 for i, p in enumerate(parts) if p.lstrip("<!#") == "3/4")
    s.lua.execute(f"MOCK.menu_choice = {n}"); s.keys(ord("k")); s.lua.execute("MOCK.menu_choice = 0")
    check("...K > 3/4: the edit cursor's bar in 3/4", "3/4" in (s.lua.eval("MOCK.last_menu") or "") and
          any(m[2] == 3 for m in (to_py(s.lua.eval("(function() local o = {} for _, m in ipairs(MOCK.markers or {}) do o[#o+1] = {m.qn or 0, m.pos or 0, m.num or 0} end return o end)()")) or [])),
          to_py(s.lua.eval("MOCK.markers")))

    # the voice toggle switches with nothing selected too (the input voice only)
    s = Session(SETUP)
    s.click((1000, 520))                                    # nothing selected
    s.click(pal(1, 6, 2))
    lit = [o for o in frame_ops(s) if o["op"] == "text" and o["s"] == "V2"]
    s.click(pal(1, 6, 1))
    lit1 = [o for o in frame_ops(s) if o["op"] == "text" and o["s"] == "V1"]
    check("voice toggle with nothing selected: V2 lit, then V1 lit (no note needed)",
          lit and lit1 and lit[0]["c"] != [o for o in frame_ops(s) if o["op"] == "text" and o["s"] == "V2"][0]["c"],
          (lit and lit[0]["c"], lit1 and lit1[0]["c"]))

    # the sidebar's voice toggle (under the note values): the voice of the notes entered next; a
    # selected note clicked onto a voice goes into it
    def voice2(sess):
        return sess.lua.eval(V2_NOTES) or ""    # (voice 2: MIDI channel 2)
    s = Session(SETUP)
    s.click(s.heads()[-1])                                  # the caret to bar 3
    s.click(pal(1, 6, 2))                                   # V2: the selected C6 into voice 2, and the input voice
    moved = voice2(s)
    s.click(pal(1, 2, 1))                                   # a quarter: note input
    s.keys(ord("c"), 27)
    v = voice2(s)
    check("V2 in the sidebar: the selected note into voice 2; then the notes entered are in voice 2",
          "6720:84" in moved and "7680:" in v, (moved, v))
    ops = frame_ops(s)
    lit = [o for o in ops if o["op"] == "text" and o["s"] == "V2"]
    check("...the V2 button lit (the selected voice)", bool(lit), lit)
    s.click(s.heads()[-1])
    s.click(pal(1, 6, 1))                                   # V1: back into voice 1
    check("...V1 on a selected voice-2 note: back in voice 1", "7680:" not in voice2(s), voice2(s))

    # a voice-2 note keeps its voice when it's transposed (Up: a step of the key, Shift+Up: a
    # semitone, Ctrl+Up: an octave)
    s = Session(SETUP)
    s.click(s.heads()[1])                                   # D5 (74) at 960
    s.keys(ord("2"), cap=4 | 16)                            # voice 2
    vs = []
    for cap in (0, 8, 4):
        s.keys(UP, cap=cap)
        vs.append(s.lua.eval(V2_NOTES))
    check("a voice-2 note transposed (Up, Shift+Up, Ctrl+Up) stays in voice 2", vs == ["960:76", "960:77", "960:89"], vs)

    # a voice-2 note on a voice-1 note's pitch and time: both stay (voice 2 on channel 2), their
    # noteheads side by side on the same line
    UNI = """
local Q = 960
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 4, notes = {
  { 0, Q, 72, false }, { Q, 2 * Q, 74, false }, { 2 * Q, 3 * Q, 76, false }, { 3 * Q, 4 * Q, 77, false },
  { 0, Q, 74, false, 100, 1 } }, ccs = {} } } } }, { 1 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    def chans(sess):
        return sorted((n[0], n[2], n[5] if len(n) > 5 else 0) for n in to_py(sess.lua.eval(
            "(function() local o = {} for _, n in ipairs(MOCK.tracks[1].items[1].notes) do o[#o + 1] = { n[1], n[2], n[3], 0, 0, n[6] or 0 } end return o end)()")) or [])
    def unison_heads(sess, y_of):
        hs = [h for h in sess.heads() if abs(h[1] - y_of) < 2]
        return sorted(h[0] for h in hs)
    s = Session(UNI)
    hs = s.heads()
    c5 = max(hs, key=lambda h: h[1])                         # (the lowest head: C5, voice 1)
    d5v2 = [h for h in hs if h[0] < c5[0] + 30 and h != c5][0]
    s.click(d5v2)
    s.keys(1685026670)                                      # Down: voice 2's D5 a step down: onto voice 1's C5
    got = chans(s)
    xs = unison_heads(s, c5[1])
    check("a voice-2 note moved onto a voice-1 note's pitch: both kept (C5 on channels 1 and 2), side by side",
          (0, 72, 0) in got and (0, 72, 1) in got and len(xs) == 2 and xs[1] - xs[0] >= 8, (got, xs))
    s = Session(UNI)
    s.click(pal(1, 6, 2))                                   # V2 (nothing selected): the input voice
    s.click(pal(1, 2, 1))                                   # a quarter: note input
    s.click(c5)                                             # C5 added at 0 in voice 2
    got = chans(s)
    check("a voice-2 note entered on a voice-1 note: both kept",
          (0, 72, 0) in got and (0, 72, 1) in got and len([g for g in got if g[1] == 72 and g[0] == 0]) == 2, got)

    # unison notes in two voices are two notes: a value given to one leaves the other's alone
    UNI2 = UNI.replace("{ 0, Q, 74, false, 100, 1 }", "{ 0, Q, 72, false, 100, 1 }")
    lens = lambda sess: sorted((n[0], n[1] - n[0], n[2]) for n in to_py(sess.lua.eval(
        "(function() local o = {} for _, n in ipairs(MOCK.tracks[1].items[1].notes) do if n[1] == 0 then o[#o + 1] = { n[1], n[2], n[6] or 0 } end end return o end)()")) or [])
    for v, pick in ((2, max), (1, min)):                    # voice 2's head (right), then voice 1's (left)
        s = Session(UNI2)
        y0 = max(h[1] for h in s.heads())
        s.click((pick(h[0] for h in s.heads() if abs(h[1] - y0) < 2), y0))
        s.keys(ord("6"), cap=16)                            # Alt+6: a half note
        got = lens(s)
        layer = s.lua.eval('MOCK.tracks[1].items[1].take.ext["P_EXT:ScoreEditor.layer"]') or ""
        want = [(0, 960, 1 - (v - 1)), (0, 1920, v - 1)] if v == 2 else [(0, 960, 1), (0, 1920, 0)]
        check(f"C5 in both voices, voice {v}'s made a half note: only it changes (in the MIDI and the score's layer)",
              sorted(got, key=lambda g: g[2]) == sorted(want, key=lambda g: g[2])
              and ("0:72:1920" in layer) == (v == 1) and ("0:200:1920" in layer) == (v == 2), (got, layer))

    # R on a voice-2 note: repeated in voice 2, over voice 2 only (voice 1's notes there stay);
    # the same for a voice-1 note
    UNI3 = UNI.replace("{ 0, Q, 74, false, 100, 1 }", "{ 0, Q, 69, false, 100, 1 }")
    for v in (2, 1):
        s = Session(UNI3)
        hs = s.heads()
        first = [h for h in hs if h[0] < min(x for x, _ in hs) + 20]
        s.click(max(first, key=lambda h: h[1]) if v == 2 else min(first, key=lambda h: h[1]))   # A4 (v2) / C5 (v1)
        s.keys(ord("r"))
        got = chans(s)
        want = [(0, 69, 1), (0, 72, 0), (960, 69, 1), (960, 74, 0)] if v == 2 else [(0, 69, 1), (0, 72, 0), (960, 72, 0)]
        check(f"R on a voice-{v} note: repeated in voice {v}, the other voice's notes there kept",
              [g for g in got if g[0] < 1920] == want, got)

    # voice 2's rests sit under the voice-1 notes they share time with (low ones here: C4-F4)
    LOW = UNI.replace("72, false }, { Q, 2 * Q, 74", "60, false }, { Q, 2 * Q, 62").replace("2 * Q, 3 * Q, 76", "2 * Q, 3 * Q, 64") \
             .replace("3 * Q, 4 * Q, 77", "3 * Q, 4 * Q, 65").replace("{ 0, Q, 74, false, 100, 1 }", "{ 0, Q, 57, false, 100, 1 }")
    s = Session(LOW)
    ops = frame_ops(s)
    rests = [o for o in ops if o["op"] == "text" and o["face"] == "Leland" and o["x"] > SCORE_LEFT
             and o["s"] in (REST_QUARTER, REST_HALF)]           # quarter, half rests
    hs = s.heads()
    v1 = [h for h in hs if h[0] > min(x for x, _ in hs) + 20]    # (beats 2-4: voice 1's)
    gls = to_py(runtime().eval("(require(\"score_glyphs\"))"))["glyphs"]
    y1 = {REST_QUARTER: gls["restQuarter"]["y1"], REST_HALF: gls["restHalf"]["y1"]}
    tops = [o["y"] + _music_ascent * o["size"] - y1[o["s"]] * 9 for o in rests]   # each rest's top (y down)
    check("voice 2's rests under the voice-1 notes they share time with (their tops below the noteheads)",
          rests and all(t > max(h[1] for h in v1) + 4 for t in tops), (tops, [h[1] for h in v1]))

    # with a second voice, voice 1's slurs go above the notes (its stems are up)
    s = Session(LOW.replace("{ 0, Q, 57, false, 100, 1 }", "{ 0, 4 * Q, 53, false, 100, 1 }"))
    hs = s.heads()
    up = sorted([h for h in hs if h[1] < max(y for _, y in hs) - 1], key=lambda h: h[0])   # voice 1's C4-F4
    s.click(up[0]); s.click(up[2], cap=1 | 8); s.keys(ord("s"))
    ops = frame_ops(s)
    slur = [v for o in ops if o["op"] == "tri" and o["pts"][0] > SCORE_LEFT and len(o["pts"]) == 8 and o["pts"][0] >= up[0][0] - 10
            and o["pts"][0] <= up[2][0] + 10 for v in o["pts"][1::2]]
    check("two voices: a voice-1 slur above its notes", slur and max(slur) < min(y for _, y in up[:3]), (slur[:4], up[:3]))

    # an earlier project's voice 2 (listed in the take's P_EXT ScoreEditor.voice): onto channel 2
    s = Session(SETUP)
    s.lua.execute('MOCK.tracks[1].items[1].take.ext["P_EXT:ScoreEditor.voice"] = "960:74"; MOCK.state_count = MOCK.state_count + 1')
    s.idle(3)
    check("an earlier project's voice-2 notes moved onto MIDI channel 2 (the list cleared)",
          s.lua.eval(V2_NOTES) == "960:74" and not s.lua.eval('MOCK.tracks[1].items[1].take.ext["P_EXT:ScoreEditor.voice"]'),
          (s.lua.eval(V2_NOTES), s.lua.eval('MOCK.tracks[1].items[1].take.ext["P_EXT:ScoreEditor.voice"]')))

    # markings per voice: a voice-2 note's articulations and dynamics on MIDI channel 2, its own;
    # with dynamics of its own, voice 2's go below the staff and voice 1's above
    s = Session(SETUP)
    s.click(s.heads()[1])                                   # D5 at 960
    s.keys(ord("2"), cap=4 | 16)                            # voice 2
    s.keys(CTRL_E, menu=7)                                  # f
    rclick(s, s.heads()[1], menu_id(rclick(s, s.heads()[1], 0), "Articulation", "Staccato"))
    s.click(s.heads()[0])                                   # C5 at 0 (voice 1)
    s.keys(CTRL_E, menu=3)                                  # pp
    dyn = sorted((c[0], c[2], c[4]) for c in s.ccs(11))
    stac = sorted((c[0], c[2], c[4]) for c in s.ccs(15) if c[2])
    check("a voice-2 note's f and staccato on channel 2, voice 1's pp on channel 1",
          (959, 96, 1) in dyn and (0, 33, 0) in dyn and 96 not in [v for _, v, ch in dyn if ch == 0]
          and stac and all(ch == 1 for _, _, ch in stac), (dyn, stac))
    ops = frame_ops(s)
    hs = s.heads()
    dyn_y = {o["s"]: o["y"] for o in ops if o["op"] == "text" and o["face"] == "Leland Text" and o["x"] > SCORE_LEFT}
    dots = [o for o in ops if o["op"] == "text" and o["face"] == "Leland" and o["s"] == AUG_DOT and o["x"] > SCORE_LEFT]
    check("voice 1's pp drawn above the staff, voice 2's f below; one staccato (voice 2's note only)",
          DYN_PP in dyn_y and DYN_F in dyn_y and dyn_y[DYN_PP] < min(h[1] for h in hs) - 20 < max(h[1] for h in hs) + 10 < dyn_y[DYN_F]
          and len(dots) == 1, (dyn_y, [h[1] for h in hs], len(dots)))

    # beams from the sidebar: over rests, flags (no beam), automatic
    RESTS = '''
local Q = 960
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 8, notes = {
  { 0, Q // 2, 72, false }, { Q, Q + Q // 2, 74, false }, { Q + Q // 2, 2 * Q, 76, false } }, ccs = {} } } } }, { 1 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"
'''
    def flags(sess):
        return len([o for o in frame_ops(sess) if o["op"] == "text" and o["face"] == "Leland" and o["s"] in (FLAG8_UP, FLAG8_DOWN)
                    and o["x"] > SCORE_LEFT])
    def beam_span(sess):
        xs = [x for o in frame_ops(sess) if o["op"] == "tri" and len(o["pts"]) == 8 and o["pts"][0] > SCORE_LEFT
              for x in (o["pts"][0], o["pts"][2])]
        xs += [x for o in frame_ops(sess) if o["op"] == "rect" and o["f"] == 1 and 3 <= o["h"] <= 6 and o["w"] > 8
               and o["x"] > SCORE_LEFT and o["y"] < 200 for x in (o["x"], o["x"] + o["w"])]
        return (max(xs) - min(xs)) if xs else 0
    def select_all3(sess):
        hs = sorted(sess.heads())
        sess.drag((hs[0][0] - 8, min(h[1] for h in hs) - 40), (hs[-1][0] + 8, max(h[1] for h in hs) + 30))
    s = Session(RESTS)
    f0, w0 = flags(s), beam_span(s)
    select_all3(s)
    s.click(pal(4, 2, 1))                                   # over rests
    f1, w1 = flags(s), beam_span(s)
    select_all3(s)
    s.click(pal(4, 2, 2))                                   # flags
    f2 = flags(s)
    select_all3(s)
    s.click(pal(4, 3, 1))                                   # automatic
    f3 = flags(s)
    check("sidebar Beams: over rests: the 8th before the rest joins the beam (no flag, a longer beam); flags: each its own; "
          "auto: as it was", f0 == 1 and f1 == 0 and w1 > w0 + 10 and f2 == 3 and f3 == 1, (f0, w0, f1, w1, f2, f3))

    # dynamics from the palette: on the selected notes (as Ctrl+E), hairpins over them (as H)
    s = Session(SETUP)
    s.click(pal(3, 3, 2))                                     # f with nothing selected: nothing
    check("palette f with nothing selected: no dynamic written", s.ccs(11) == [], s.ccs(11))
    s.click(s.heads()[2])
    s.click(pal(3, 3, 2))                                     # f
    check("palette f on a selected note: an f there (CC11 96), one undo step",
          [c[2] for c in s.ccs(11)] == [96] and (to_py(s.mock.undo) or [])[-1:] == ["Score Editor: dynamic f"],
          (s.ccs(11), to_py(s.mock.undo)))
    s = Session(SETUP)
    s.click(s.heads()[0])
    s.click(pal(3, 3, 2))                                     # f
    s.click(s.heads()[2])
    s.click(pal(3, 3, 2))                                     # repeat f as a reminder
    repeated_f = [o["s"] for o in frame_ops(s)
                  if o["op"] == "text" and o["face"] == "Leland Text" and o["s"] == DYN_F and o["x"] > SCORE_LEFT]
    repeat_data = s.lua.eval('MOCK.tracks[1].items[1].take.ext["P_EXT:ScoreEditor.mark_repeats"]')
    check("reapplying the current f writes and displays a repeated dynamic",
          [(c[0], c[2]) for c in s.ccs(11)] == [(0, 96), (1919, 96)]
          and repeat_data == "11:1919.000" and len(repeated_f) == 2,
          (s.ccs(11), repeat_data, repeated_f))
    s = Session(SETUP)
    m = rclick(s, s.heads()[0], 0)
    rclick(s, s.heads()[0], menu_id(m, "Technique", "pizz."))
    m = rclick(s, s.heads()[1], 0)
    rclick(s, s.heads()[1], menu_id(m, "Technique", "pizz."))
    repeated_pizz = [o["s"] for o in frame_ops(s)
                     if o["op"] == "text" and o["s"] == "pizz." and o["x"] > SCORE_LEFT]
    pizz_repeat_data = s.lua.eval('MOCK.tracks[1].items[1].take.ext["P_EXT:ScoreEditor.mark_repeats"]')
    check("reapplying the current pizz. writes and displays a repeated technique",
          [(c[0], c[2]) for c in s.ccs(18)] == [(0, 12), (959, 12)]
          and pizz_repeat_data == "18:959.000" and len(repeated_pizz) == 2,
          (s.ccs(18), pizz_repeat_data, repeated_pizz))
    s.click(((s.heads()[0][0] + s.heads()[1][0]) / 2, s.heads()[0][1])); s.keys(3)             # (bar 1 copied)
    s.click(((s.heads()[4][0] + s.heads()[5][0]) / 2, s.heads()[0][1])); s.keys(22)            # (over bar 2)
    pizz_repeat_data = s.lua.eval('MOCK.tracks[1].items[1].take.ext["P_EXT:ScoreEditor.mark_repeats"]')
    check("copy/paste preserves the repeated technique marking",
          pizz_repeat_data == "18:959.000 18:4799.000" and len(s.ccs(18)) == 4,
          (pizz_repeat_data, s.ccs(18)))
    s = Session(SETUP)
    s.click(s.heads()[0])
    s.click(pal(3, 5, 2))                                     # sfz text, with accent playback
    s.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
    accent_glyphs = [o["s"] for o in (to_py(s.mock.ops) or []) if o["op"] == "text" and o["face"] == "Leland"
                     and o["x"] > SCORE_LEFT]
    check("palette sfz applies the accent CC25 (not a sustained CC11 dynamic)",
          [c[2] for c in s.ccs(25)] == [8, 0] and s.ccs(11) == []
          and (to_py(s.mock.undo) or []) == ["Score Editor: sfz"],
          (s.ccs(25), s.ccs(11), to_py(s.mock.undo)))
    sfz_text = [o["s"] for o in (to_py(s.mock.ops) or []) if o["op"] == "text" and o["x"] > SCORE_LEFT]
    check("sforzando is drawn as sfz text without an accent symbol (written text: 167)",
          "sfz" in sfz_text and glyph("accent") not in accent_glyphs, sfz_text)
    s = Session(SETUP)
    s.click(s.heads()[2])
    s.click(pal(3, 5, 1))                                     # fp
    fp_cc = [(c[2], c[3]) for c in s.ccs(11)]
    fp_points = [(c[0], c[2], c[3]) for c in s.ccs(11)]
    check("palette fp holds CC11 at maximum briefly, then slopes to piano",
          fp_cc == [(127, 0), (127, 1), (49, 0)] and fp_points[1][0] > fp_points[0][0]
          and fp_points[2][0] - fp_points[0][0] == 481
          and (to_py(s.mock.undo) or [])[-1:] == ["Score Editor: dynamic fp"],
          (fp_points, to_py(s.mock.undo)))
    s.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
    fp_marks = [o["s"] for o in (to_py(s.mock.ops) or []) if o["op"] == "text" and o["face"] == "Leland Text"]
    check("forte-piano is drawn as fp", DYN_FP in fp_marks, fp_marks)
    s = Session(SETUP)
    s.click(s.heads()[3])
    s.click(s.heads()[6], cap=1 | 8)
    s.click(pal(3, 6, 2))                                     # diminuendo over notes 4-7
    check("palette > over selected notes: a diminuendo", (to_py(s.mock.undo) or [])[-1:] == ["Score Editor: diminuendo"],
          to_py(s.mock.undo))

    # double sharps / flats: C5 + double sharp is C## (the take keeps the spelling); respell cycles enharmonics
    s = Session(SETUP)
    s.click(s.heads()[0])
    s.click(pal(2, 2, 1))
    first = [n for n in to_py(s.notes()) if n[0] == 0][0]
    spell = s.lua.eval("MOCK.tracks[1].items[1].take.ext['P_EXT:ScoreEditor.spell']")
    s.idle()
    s.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
    glyphs = [o["s"] for o in (to_py(s.mock.ops) or []) if o["op"] == "text" and o["face"] == "Leland" and o["x"] > SCORE_LEFT]
    check("double sharp on C5 gives D's pitch written as C double-sharp", first[2] == 74 and spell == "0:74:0" and DOUBLE_SHARP in glyphs,
          (first, spell))
    s.click(pal(2, 3, 2))                                       # respell: C## -> Ebb (next on the line of fifths, wrapping)
    spell = s.lua.eval("MOCK.tracks[1].items[1].take.ext['P_EXT:ScoreEditor.spell']")
    s.idle()
    s.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
    glyphs = [o["s"] for o in (to_py(s.mock.ops) or []) if o["op"] == "text" and o["face"] == "Leland" and o["x"] > SCORE_LEFT]
    check("respell turns it into E double-flat", spell == "0:74:2" and DOUBLE_FLAT in glyphs, spell)

    # markings: click a staccato dot, a technique text or a dynamic to select it; Delete removes it
    MARKS = """
local Q = 960
local notes = {}
for i, p in ipairs({ 72, 74, 76, 77, 79, 81, 83, 84 }) do notes[#notes + 1] = { (i - 1) * Q, i * Q, p, false } end
MOCK.setup({ { name = "Violins", items = { { pos = 0, len = 8, notes = notes, ccs = {
  {0, 11, 96, 0}, {959, 15, 3, 0}, {%s}, {2879, 18, 12, 0} } } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    G = to_py(runtime().eval('(require("score_glyphs"))'))
    dot = G["glyphs"]["augDot"]

    def dots(sess):
        sess.idle()
        sess.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
        ops = to_py(sess.mock.ops) or []
        found = sorted((o for o in ops if o["op"] == "text" and o["face"] == "Leland" and o["s"] == AUG_DOT and o["x"] > SCORE_LEFT),
                       key=lambda o: o["x"])
        sp = 9
        return ops, [(o["x"] + (dot["x0"] + dot["x1"]) / 2 * sp, o["y"] + _music_ascent * o["size"] - (dot["y0"] + dot["y1"]) / 2 * sp) for o in found]

    # a marking dragged up or down: moved that far (by quarter spaces), live, kept with its track by
    # its kind, tick and name; one undo point; the f up two spaces, the staccato down one and a half;
    # nothing else changes (the dynamics' CC)
    s = Session(MARKS % "1919, 15, 0, 0")
    ops = frame_ops_e(s)
    fd = [o for o in ops if o["op"] == "text" and o["face"] == "Leland Text" and o["x"] > SCORE_LEFT and o["s"] == DYN_F][0]
    fxy = (fd["x"] + 4, fd["y"] + _text_ascent * fd["size"] - 3)
    s.click(fxy)
    s.drag(fxy, (fxy[0], fxy[1] - 18))
    ext = s.lua.eval('MOCK.tracks[1].ext and MOCK.tracks[1].ext["P_EXT:ScoreEditor.marks_dy"]') or ""
    fd2 = [o for o in frame_ops_e(s) if o["op"] == "text" and o["face"] == "Leland Text" and o["x"] > SCORE_LEFT and o["s"] == DYN_F]
    undo = (to_py(s.mock.undo) or [])[-1:]
    _, pts = dots(s)
    s.click(pts[0])
    s.drag(pts[0], (pts[0][0], pts[0][1] + 13.5))
    ext2 = s.lua.eval('MOCK.tracks[1].ext["P_EXT:ScoreEditor.marks_dy"]') or ""
    _, pts2 = dots(s)
    check("a marking dragged up or down: the f up two spaces, the staccato down one and a half, kept with the track "
          "(by kind, tick, name), one undo point each, the dynamics' CC as it was",
          ext == "dyn:0:f=-2;" and len(fd2) == 1 and abs(fd2[0]["y"] - (fd["y"] - 18)) < 1.5 and undo == ["Score Editor: move marking"]
          and ext2 == "artic:960:staccato=1.5;dyn:0:f=-2;" and len(pts2) == 1 and abs(pts2[0][1] - pts[0][1] - 13.5) < 1.5
          and [c[:4] for c in s.ccs(11)] == [[0, 11, 96, 0]],
          (ext, ext2, fd["y"], [o["y"] for o in fd2], pts, pts2, undo, s.ccs(11)))

    # beams and flags: a beam clicked is selected (its first and last stems' ends its anchors);
    # dragged up two spaces it moves whole; its last anchor dragged down a space moves that end only
    # (turning about the first); Delete puts it back. A flag clicked, its anchor (the stem's tip)
    # dragged up a space and a half: the stem that much longer. Kept with the track; one undo point each
    BEAMS = """
local notes = { {0, 480, 72, false}, {480, 960, 76, false}, {960, 1440, 79, false}, {1440, 1920, 74, false},
                {1920, 2400, 77, false} }
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 8, notes = notes, ccs = {} } } } }, { 1 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    bm = Session(BEAMS)
    bm.idle()
    bm.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                   'if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end')
    def bmarks(kind):
        bm.idle()
        return to_py(bm.lua.eval("""(function(kind) local st, PV = MOCK.ST, MOCK.PV; local o = {}
          for _, m in ipairs(require("score_query").marks(st.layout, {})) do if m.kind == kind then
            local a, h = m.anchors, m.hit
            local x1, y1 = require("score_where").screen_of(a[1], a[2])
            local x2, y2 = 0, 0
            if a[3] then x2, y2 = require("score_where").screen_of(a[3], a[4]) end
            local cx, cy = require("score_where").screen_of(h and (h[1] + h[3]) / 2 or (m.x1 + m.x2) / 2, h and (h[2] + h[4]) / 2 or (m.y1 + m.y2) / 2)
            o[#o + 1] = { m.tick, a[2], a[4] or 0, x1, y1, x2, y2, cx, cy }
          end end return o end)""")(kind)) or []
    bsp = bm.lua.eval("MOCK.ST.sp")
    ext_b = lambda: bm.lua.eval('MOCK.tracks[1].ext and MOCK.tracks[1].ext["P_EXT:ScoreEditor.marks_dy"]') or ""
    b0 = bmarks("beam")[0]
    bm.click((b0[7], b0[8]))
    sel_kind = bm.lua.eval("MOCK.ST.sel_mark and MOCK.ST.sel_mark.kind")
    bm.drag((b0[7], b0[8]), (b0[7], b0[8] - 2 * bsp))
    b1 = bmarks("beam")[0]
    e1 = ext_b()
    bm.click((b1[5], b1[6]))                               # (its last anchor: still selected, the beam)
    bm.drag((b1[5], b1[6]), (b1[5], b1[6] + bsp))
    b2 = bmarks("beam")[0]
    e2 = ext_b()
    u2 = (to_py(bm.mock.undo) or [])[-1:]
    bm.keys(DELETE)
    b3 = bmarks("beam")[0]
    e3 = ext_b()
    f0 = bmarks("flag")[0]
    bm.click((f0[7], f0[8]))
    fsel = bm.lua.eval("MOCK.ST.sel_mark and MOCK.ST.sel_mark.kind")
    bm.drag((f0[3], f0[4]), (f0[3], f0[4] - 1.5 * bsp))
    f1 = bmarks("flag")[0]
    e4 = ext_b()
    u4 = (to_py(bm.mock.undo) or [])[-1:]
    t0 = b0[0]
    check("a beam clicked: selected; dragged up two spaces: moved whole; its last anchor down a space: that end only, "
          "the first where it was; Delete: back where it was; a flag's anchor up 1.5 spaces: its stem that much longer",
          sel_kind == "beam" and e1 == f"beam:{t0}:1.1=-2;beam:{t0}:1.2=-2;"
          and abs(b1[1] - b0[1] + 2) < 1e-6 and abs(b1[2] - b0[2] + 2) < 1e-6
          and e2 == f"beam:{t0}:1.1=-2;beam:{t0}:1.2=-1;" and abs(b2[1] - b1[1]) < 1e-6 and abs(b2[2] - b1[2] - 1) < 1e-6
          and u2 == ["Score Editor: move beam"] and e3 == "" and abs(b3[1] - b0[1]) < 1e-6 and abs(b3[2] - b0[2]) < 1e-6
          and fsel == "flag" and e4 == f"stem:{f0[0]}:1=-1.5;" and abs(f1[1] - f0[1] + 1.5) < 1e-6 and u4 == ["Score Editor: move stem"],
          (sel_kind, e1, e2, e3, e4, [b0[1:3], b1[1:3], b2[1:3], b3[1:3]], (f0[1], f1[1]), u2, u4, fsel))

    # a chord with a second on a ledger line (C4 D4, stem up: the D beside it): the C's ledger line
    # only as wide as the C (and a little), not under the D too; A3 B3 (the B beside): the C line
    # under both (both are below it), the A line under the A only
    def ledgers(setup):
        sess = Session(setup)
        ops = frame_ops_e(sess)
        lines = sorted({o["y"] for o in ops if o["op"] == "rect" and o["w"] > 300 and o["h"] <= 2})
        low = max(lines) if lines else 0
        return sorted((round(o["x"]), round(o["y"]), round(o["w"])) for o in ops if o["op"] == "rect" and o["f"] == 1 and o["h"] <= 2
                      and 5 < o["w"] < 60 and low + 3 < o["y"] < low + 60 and o["x"] > SCORE_LEFT)
    CHORD = SETUP.replace("for i, p in ipairs({ 72, 74, 76, 77, 79, 81, 83, 84 }) do notes[#notes + 1] = { (i - 1) * Q, i * Q, p, false } end",
                          "notes = { {0, 4 * Q, 60, false}, {0, 4 * Q, 62, false}, {4 * Q, 8 * Q, 57, false}, {4 * Q, 8 * Q, 59, false} }")
    assert CHORD != SETUP
    lg = ledgers(CHORD)                                       # (x, y, width): the C D's line, then the A B's two
    ab = sorted(lg[1:], key=lambda l: l[1])                   # (the C line, then the A line below it)
    check("a second on a ledger line: the C's ledger only as wide as the C (not under the D beside it); A B: the C "
          "line under both, the A line under the A only",
          len(lg) == 3 and lg[0][2] == ab[1][2] and ab[0][2] > lg[0][2] + 8, lg)

    # a staccato on a chord crossed down onto the lower staff, sitting over it on ledger lines, its
    # stem up to the beam: the dot over the notes, not down among their ledger lines
    XST = """
local Q = 960
MOCK.setup({
  { name = "Piano" },
  { name = "R.H.", parent = 1, items = { { pos = 0, len = 8, notes = { {0, 480, 72, false}, {480, 720, 62, false} }, ccs = {} } } },
  { name = "L.H.", parent = 1, items = { { pos = 0, len = 8, notes = { {Q, 4 * Q, 48, false} }, ccs = {} } } },
}, {})
MOCK.tracks[2].items[1].take.ext = { ["P_EXT:ScoreEditor.cross"] = "480:1" }
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    xs = Session(XST)
    xh = sorted(xs.heads())[1]                               # (the crossed D4: its note menu > staccato)
    xs.lua.execute("MOCK.menu_choice = 'Articulation>Staccato'")
    xs.frame(f"gfx.mouse_x, gfx.mouse_y = {xh[0]:.2f}, {xh[1]:.2f}; gfx.mouse_cap = 2")
    xs.frame("gfx.mouse_cap = 0")
    xs.idle()
    xs.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                   'if n == "st" then MOCK.ST = v end end')
    got = to_py(xs.lua.eval("""(function() local lay, o = MOCK.ST.layout, {}
        for _, m in ipairs(require("score_query").marks(lay, {})) do if m.kind == "artic" and m.name == "staccato" then o.dot = (m.y1 + m.y2) / 2 end end
        for _, h in ipairs(require("score_query").notes(lay, {})) do if h.ev.tick == 480 then o.head = (h.y1 + h.y2) / 2; o.top = lay.staves[2].top end end
        return o end)()""")) or {}
    check("a staccato on a chord crossed down over the lower staff (on ledger lines, its stem up): over the notes, "
          "not among their ledger lines",
          got.get("dot") is not None and got.get("head") is not None and got["head"] < got["top"] - 1 and got["dot"] < got["head"] - 0.5,
          got)

    # let ring (note menu > Technique): from the clicked note on, each note sounds on, two bars from
    # its start or until its pitch is played again (the C to the next C), the score still showing the
    # quarters, "let ring" over them; off again from the third note ("ord."): from there as written
    RING = """
local Q = 960
local notes = {}
for i, p in ipairs({ 72, 74, 76, 77, 72, 81, 83, 84 }) do notes[#notes + 1] = { (i - 1) * Q, i * Q, p, false } end
MOCK.setup({ { name = "Guitar", items = { { pos = 0, len = 16, notes = notes, ccs = {} } } } }, { 1 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    rs = Session(RING)
    def ring_menu(sess, idx, label):
        x, y = sorted(sess.heads())[idx]
        sess.frame(f"gfx.mouse_x, gfx.mouse_y = {x:.2f}, {y:.2f}; gfx.mouse_cap = 2")
        sess.frame("gfx.mouse_cap = 0")
        sess.idle()
        n = menu_number_of(sess.mock.last_menu or "", label)
        sess.frame(f"MOCK.menu_choice = {n or 0}; gfx.mouse_x, gfx.mouse_y = {x:.2f}, {y:.2f}; gfx.mouse_cap = 2")
        sess.frame("gfx.mouse_cap = 0")
        sess.idle()
        return n
    def ring_texts(sess):
        return [o["s"] for o in frame_ops_e(sess) if o["op"] == "text" and o["s"] in ("let ring", "ord.")]
    n_on = ring_menu(rs, 0, "let ring")
    on = sorted((n[0], n[1], n[2]) for n in to_py(rs.notes()))
    heads_on, texts_on = len(rs.heads()), ring_texts(rs)
    undo_on = (to_py(rs.mock.undo) or [])[-1:]
    n_off = ring_menu(rs, 2, "let ring off")
    off = sorted((n[0], n[1], n[2]) for n in to_py(rs.notes()))
    texts_off = ring_texts(rs)
    check("let ring: each note from the clicked one sounds two bars or until its pitch comes again (the C to the next C), "
          "the score still quarters with \"let ring\" over them; off from the third note (\"ord.\"): from there as written",
          n_on and n_off and on[:5] == [(0, 3840, 72), (960, 8640, 74), (1920, 9600, 76), (2880, 10560, 77), (3840, 11520, 72)]
          and heads_on == 8 and texts_on == ["let ring"] and undo_on == ["Score Editor: let ring"]
          and off[:5] == [(0, 3840, 72), (960, 8640, 74), (1920, 2880, 76), (2880, 3840, 77), (3840, 4800, 72)]
          and texts_off == ["let ring", "ord."],
          (n_on, n_off, on[:6], heads_on, texts_on, undo_on, off[:6], texts_off))

    # a staccato left on at an item's end (CC15 = 3, never set back) isn't the next item's: the notes
    # of a later item on the track show no dot (B43: the track's CC lanes read as one, the state ran on)
    TWOITEMS = """
local Q = 960
local a, b = {}, {}
for i = 0, 3 do a[#a + 1] = { i * Q, i * Q + Q // 2, 72 + i, false }; b[#b + 1] = { i * Q, (i + 1) * Q, 76 + i, false } end
MOCK.setup({ { name = "Oboe", items = { { pos = 0, len = 4, notes = a, ccs = { {0, 15, 3, 0} } },
                                         { pos = 4, len = 4, notes = b, ccs = {} } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    ti = Session(TWOITEMS)
    ti.idle()
    ti.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                   'if n == "st" then MOCK.ST = v end end')
    stacc = to_py(ti.lua.eval("""(function() local o = {}
        for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {})) do if m.kind == "artic" and m.name == "staccato" then o[#o + 1] = m.tick end end
        table.sort(o) return o end)()""")) or []
    check("a staccato left on at an item's end isn't the next item's: its notes show no dot (B43)",
          stacc == [0, 960, 1920, 2880], stacc)

    # an articulation flipped by hand (F66): a stem-up note's staccato under its head; clicked, X: over
    # the stem's end ("a" in the chord's notation flags); the stem flipped (X on the note): the dot
    # follows it, under the stem's end; X on the staccato again: back on the head's side, over it
    LOWS = SETUP.replace("{ 72, 74, 76, 77, 79, 81, 83, 84 }", "{ 64, 65, 67, 69, 64, 65, 67, 69 }")
    af = Session(LOWS)
    af.lua.execute("MOCK.menu_choice = 'Articulation>Staccato'")   # note menu > staccato, on the first note
    hx, hy = af.heads()[0]
    af.frame(f"gfx.mouse_x, gfx.mouse_y = {hx:.2f}, {hy:.2f}; gfx.mouse_cap = 2")
    af.frame("gfx.mouse_cap = 0")
    af.idle()
    af.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                   'if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end')
    WHERE = """(function() local lay, o = MOCK.ST.layout, {}
        for _, m in ipairs(require("score_query").marks(lay, {})) do if m.kind == "artic" and m.tick == 0 then o.dot = (m.y1 + m.y2) / 2; o.box = { m.x1, m.y1, m.x2, m.y2 } end end
        for _, h in ipairs(require("score_query").notes(lay, {})) do if h.ev.tick == 0 then o.head = (h.y1 + h.y2) / 2; o.tip = h.ev.tip; o.stem = h.ev.stem end end
        return o end)()"""
    w0 = to_py(af.lua.eval(WHERE))
    def click_dot(sess, w):
        x, y = to_py(sess.lua.eval(f"(function() local x, y = require('score_where').screen_of({(w['box'][0] + w['box'][2]) / 2}, {w['dot']}); return {{ x, y }} end)()"))
        sess.click((x, y))
    click_dot(af, w0)
    sel0 = af.lua.eval("MOCK.ST.sel_mark and MOCK.ST.sel_mark.kind")
    af.keys(ord("x"))
    w1 = to_py(af.lua.eval(WHERE))
    look1 = af.lua.eval('MOCK.tracks[1].items[1].take.ext["P_EXT:ScoreEditor.notation"]') or ""
    af.click(af.heads()[0])
    af.keys(ord("x"))                                         # the stem flipped
    w2 = to_py(af.lua.eval(WHERE))
    click_dot(af, w2)
    af.keys(ord("x"))
    w3 = to_py(af.lua.eval(WHERE))
    check("an articulation flipped by hand: under a stem-up head; X on it: over the stem's end; the stem flipped: under "
          "its end; X again: back on the head's side (F66)",
          sel0 == "artic" and w0["stem"] == "up" and w0["dot"] > w0["head"] and look1 == "0:a"
          and w1["dot"] < w1["tip"] and w2["stem"] == "down" and w2["dot"] > w2["tip"]
          and w3["stem"] == "down" and w3["dot"] < w3["head"],
          (sel0, look1, w0, w1, w2, w3))

    # stems of two voices starting together flipped one at a time (B46: both flipped together): a
    # voice-1 half C5 over a voice-2 quarter A4; X on the C5: its stem down, the A4's as it was; X on
    # the A4: its stem up, the C5's still down
    TWOV = """
local Q = 960
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 8, notes = {
  { 0, 2 * Q, 72, false }, { 2 * Q, 4 * Q, 76, false },
  { 0, Q, 69, false, 90, 1 }, { Q, 2 * Q, 67, false, 90, 1 }, { 2 * Q, 4 * Q, 65, false, 90, 1 } }, ccs = {} } } } }, { 1 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    tv = Session(TWOV)
    tv.idle()
    tv.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                   'if n == "st" then MOCK.ST = v end end')
    STEMS0 = """(function() local o = {}
        for _, h in ipairs(require("score_query").notes(MOCK.ST.layout, {})) do if h.ev.tick == 0 and h.note and h.note.pitch then
          o[tostring(h.note.pitch)] = { h.ev.stem, (h.x1 + h.x2) / 2, (h.y1 + h.y2) / 2 } end end
        return o end)()"""
    def stem_of(sess):
        o = to_py(sess.lua.eval(STEMS0)) or {}
        return {k: v for k, v in o.items()}
    def click_note(sess, p):
        h = stem_of(sess)[str(p)]
        x, y = to_py(sess.lua.eval(f"(function() local PV; for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); "
                                   f"if not n then break end; if n == 'PV' then PV = v end end; local x, y = require('score_where').screen_of({h[1]}, {h[2]}); "
                                   f"return {{ x, y }} end)()"))
        sess.click((x, y))
    v0 = {k: v[0] for k, v in stem_of(tv).items()}
    click_note(tv, 72); tv.keys(ord("x"))
    v1 = {k: v[0] for k, v in stem_of(tv).items()}
    click_note(tv, 69); tv.keys(ord("x"))
    v2 = {k: v[0] for k, v in stem_of(tv).items()}
    check("stems of two voices starting together flipped one at a time: X on voice 1's C5, its stem down (voice 2's "
          "as it was); X on voice 2's A4, its stem up (the C5's still down) (B46)",
          v0 == {"72": "up", "69": "down"} and v1 == {"72": "down", "69": "down"} and v2 == {"72": "down", "69": "up"},
          (v0, v1, v2, tv.lua.eval('MOCK.tracks[1].items[1].take.ext["P_EXT:ScoreEditor.notation"]')))

    # a note shown as the value it was entered as, wherever it starts (B49: a quarter on 6/8's second
    # 8th was a dotted 8th tied to a 16th): 6/8, an 8th, a quarter on the second 8th, a quarter on
    # beat 2, an 8th; bar 2: an 8th, a dotted quarter from its second 8th (over the beat), a quarter;
    # one notehead each, no ties
    SIX8 = """
local Q = 960
MOCK.markers = { { time = 0, bpm = 120, num = 6, den = 8 } }
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 6, notes = {
  { 0, Q // 2, 72, false }, { Q // 2, 3 * Q // 2, 74, false }, { 3 * Q // 2, 5 * Q // 2, 76, false }, { 5 * Q // 2, 3 * Q, 77, false },
  { 3 * Q, 7 * Q // 2, 79, false }, { 7 * Q // 2, 5 * Q, 81, false }, { 5 * Q, 6 * Q, 72, false } }, ccs = {} } } } }, { 1 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    sx = Session(SIX8)
    sx.idle()
    sx.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                   'if n == "st" then MOCK.ST = v end end')
    shown68 = to_py(sx.lua.eval("""(function() local o = {}
        for _, h in ipairs(require("score_query").notes(MOCK.ST.layout, {})) do
          o[#o + 1] = { h.note.pitch, h.ev.tick, h.ev.dur, h.ev.dots or 0 } end
        table.sort(o, function(x, y) return x[2] < y[2] end)
        return o end)()""")) or []
    check("6/8: an 8th, a quarter on the second 8th, a quarter on beat 2, an 8th; a dotted quarter from bar 2's second "
          "8th over its beat: each the value it was entered as, one notehead, no ties (B49)",
          [tuple(x) for x in shown68] == [(72, 0, 480, 0), (74, 480, 960, 0), (76, 1440, 960, 0), (77, 2400, 480, 0),
                                          (79, 2880, 480, 0), (81, 3360, 1440, 1), (72, 4800, 960, 0)], shown68)

    # a bar of two voices: each one's articulations on its stem's side, out of the other's way (B52:
    # both on the notehead side, between the voices, over the other voice's notes): a voice-1 C5 and a
    # voice-2 A4 staccato; the C5's over its stem's end, the A4's under its; voice 2's clicked, X: only
    # it flips (back between them)
    TWOA = """
local Q = 960
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 8, notes = {
  { 0, 2 * Q, 72, false }, { 2 * Q, 4 * Q, 76, false },
  { 0, Q, 69, false, 90, 1 }, { Q, 2 * Q, 67, false, 90, 1 }, { 2 * Q, 4 * Q, 65, false, 90, 1 } },
  ccs = { {0, 15, 3, 0}, {959, 15, 0, 0}, {0, 15, 3, 0, 1}, {959, 15, 0, 0, 1} } } } } }, { 1 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    ta = Session(TWOA)
    ta.idle()
    ta.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                   'if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end')
    DOTS2 = """(function() local o = {}
      for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {})) do if m.kind == "artic" and m.tick == 0 then
        o[m.ev.stem] = { (m.y1 + m.y2) / 2, (m.x1 + m.x2) / 2, m.ev.tip } end end
      return o end)()"""
    d0 = to_py(ta.lua.eval(DOTS2)) or {}
    if "down" in d0:
        dx, dy = to_py(ta.lua.eval(f"(function() local x, y = require('score_where').screen_of({d0['down'][1]}, {d0['down'][0]}); return {{ x, y }} end)()"))
        ta.click((dx, dy))
    selk = ta.lua.eval("MOCK.ST.sel_mark and MOCK.ST.sel_mark.kind")
    ta.keys(ord("x"))
    d1 = to_py(ta.lua.eval(DOTS2)) or {}
    check("a bar of two voices: voice 1's staccato over its stem's end, voice 2's under its; voice 2's clicked, X: "
          "only it flips, back between them (B52)",
          set(d0) == {"up", "down"} and d0["up"][0] < d0["up"][2] and d0["down"][0] > d0["down"][2] and selk == "artic"
          and d1["up"] == d0["up"] and d1["down"][0] < d0["down"][2], (d0, selk, d1))

    # a hairpin's goal (B53): pp on note 1, a crescendo over notes 1-4, ff on note 5 (written before
    # or after the hairpin): the ramp runs straight from pp to the ff (not to an implied p on note 4,
    # then a jump), one hairpin drawn from note 1 to the ff; with no dynamic after it, one level up by
    # its last note; the ff taken away, back to that; a dynamic further on leaves a hairpin as it is
    HPH = """
for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end
TK = MOCK.tracks[1].items[1].take
function SEL(...) reaper.MIDI_SelectAll(TK, false); for _, i in ipairs({...}) do reaper.MIDI_SetNote(TK, i - 1, true) end end
function DYN(i, name) SEL(i); MOCK.PV.act("dynamic", { name = name }) end
function HP(a, b, dir) local l = {} for i = a, b do l[#l + 1] = i end SEL(table.unpack(l)); MOCK.PV.act("hairpin", { dir = dir }) end
function LANE() local o = {} for _, c in ipairs(MOCK.tracks[1].items[1].ccs) do if c[2] == 11 then o[#o + 1] = string.format("%d:%d:%d", c[1], c[3], c[4] or 0) end end
  table.sort(o, function(a, b) return tonumber(a:match("^%d+")) < tonumber(b:match("^%d+")) end) return table.concat(o, " ") end
"""
    def pin_case(steps, delete=None):
        hs = Session(SETUP)
        hs.idle()
        hs.lua.execute(HPH)
        hs.lua.execute('DYN(1, "pp"); ' + steps)
        hs.idle(3)
        if delete:                                 # (the dynamic at that tick, selected and deleted)
            hs.lua.execute(f"""for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {{}})) do
                if m.kind == "dyn" and m.tick == {delete} then MOCK.ST.sel_mark = m end end
              MOCK.PV.act("delete_mark")""")
            hs.idle(3)
        pins = to_py(hs.lua.eval("""(function() local o = {}
            for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {})) do if m.kind == "pin" then o[#o + 1] = { m.tick, m.t2 } end end
            return o end)()""")) or []
        return hs.lua.eval("LANE()"), [tuple(x) for x in pins]
    c1, c2, c3 = pin_case('DYN(5, "ff"); HP(1, 4, 1)'), pin_case('HP(1, 4, 1); DYN(5, "ff")'), pin_case('HP(1, 4, 1)')
    c4 = pin_case('HP(1, 4, 1); DYN(5, "ff")', delete=3839)
    c5 = pin_case('HP(1, 2, 1); DYN(5, "ff")')
    check("a hairpin's goal: pp, crescendo over notes 1-4, ff on note 5 (before or after): one ramp pp to ff, one "
          "hairpin drawn to it; none: one level up by its last note; the ff taken away: that again; a dynamic further "
          "on: the hairpin as it was (B53)",
          c1[0] == c2[0] == "0:33:1 3839:112:0" and c1[1] == c2[1] and len(c1[1]) == 1 and c1[1][0][0] == 0
          and c1[1][0][1] >= 3800 and c3[0] == c4[0] == "0:33:1 2879:50:0" and c5[0] == "0:33:1 959:50:0 3839:112:0",
          (c1, c2, c3, c4, c5))

    # bar numbers (F67): every bar but the first by default; at the start of each page line only; none;
    # one dragged up two spaces: all of them up two spaces (the project's height), one undo point;
    # Delete on one: all back
    BN = """
local Q = 960
local fl = {}
for i = 0, 95 do fl[#fl + 1] = { i * Q, (i + 1) * Q, 72 + i % 5, false } end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 96, notes = fl, ccs = {} } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"
"""
    bn = Session(BN)
    bn.idle()
    bn.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                   'if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end')
    NUMS = """(function() local o = {}
        for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, { kinds = { barnum = true } })) do o[#o + 1] = tonumber(m.name) end
        table.sort(o) return o end)()"""
    starts = to_py(bn.lua.eval("(function() local o = {} for _, sy in ipairs(MOCK.ST.pages.systems) do "
                               "if sy.m1 > 1 then o[#o + 1] = sy.m1 end end return o end)()")) or []
    nums_all = to_py(bn.lua.eval(NUMS)) or []
    last_bar = bn.lua.eval("MOCK.ST.pages.systems[#MOCK.ST.pages.systems].m2")
    bn.lua.execute('MOCK.projext["ScoreEditor/bar_numbers"] = "system"; MOCK.state_count = MOCK.state_count + 1')
    bn.idle(3)
    nums_sys = to_py(bn.lua.eval(NUMS)) or []
    bn.lua.execute('MOCK.projext["ScoreEditor/bar_numbers"] = "none"; MOCK.state_count = MOCK.state_count + 1')
    bn.idle(3)
    nums_none = to_py(bn.lua.eval(NUMS)) or []
    pn = Session(SETUP)                                      # (dragged in the long view)
    pn.idle()
    pn.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                   'if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end')
    BOX = """(function() local m = require("score_query").marks(MOCK.ST.layout, { kinds = { barnum = true } })[1]
        if not m then return nil end
        local x, y = require("score_where").screen_of((m.x1 + m.x2) / 2, (m.y1 + m.y2) / 2) return { x, y, m.y1 } end)()"""
    b0 = to_py(pn.lua.eval(BOX))
    pn.click((b0[0], b0[1]))
    pn.drag((b0[0], b0[1]), (b0[0], b0[1] - 18))
    b1 = to_py(pn.lua.eval(BOX))
    dy1 = pn.lua.eval('MOCK.projext["ScoreEditor/bar_numbers_dy"]')
    undo_bn = (to_py(pn.mock.undo) or [])[-1:]
    pn.click((b1[0], b1[1]))
    pn.keys(DELETE)
    b2 = to_py(pn.lua.eval(BOX))
    check("bar numbers: every bar but the first; the start of each page line only; none; one dragged up two spaces: "
          "all of them (the project's height), one undo point; Delete on one: back (F67)",
          nums_all == list(range(2, last_bar + 1)) and starts and nums_sys == starts and nums_none == [] and dy1 == "-2"
          and abs(b1[2] - b0[2] + 2) < 1e-6 and undo_bn == ["Score Editor: move bar numbers"] and abs(b2[2] - b0[2]) < 1e-6,
          (nums_all, starts, nums_sys, nums_none, b0, b1, dy1, undo_bn, b2))

    # a slur from a note crossed to the other staff, on a beam across the staves (B54: it started from
    # where the note would be on its own staff, over the upper staff): its ends just clear of their
    # notes as drawn (and their stems and beam), a graceful arc above every note, stem and beam it
    # passes; marked as across the staves
    SLX = """
local Q = 960
MOCK.setup({
  { name = "Piano" },
  { name = "R.H.", parent = 1, items = { { pos = 0, len = 8, notes = { {0, 240, 55, false}, {240, 480, 60, false}, {480, 720, 64, false},
                                                                      {720, 960, 67, false}, {960, 4 * Q, 72, false} }, ccs = {} } } },
  { name = "L.H.", parent = 1, items = { { pos = 0, len = 8, notes = { {Q, 4 * Q, 48, false} }, ccs = {} } } },
}, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"
MOCK.tracks[2].items[1].take.ext = { ["P_EXT:ScoreEditor.cross"] = "0:1 240:1" }
"""
    sx2 = Session(SLX)
    sx2.idle()
    sx2.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                    'if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end')
    sx2.lua.execute('TK = MOCK.tracks[2].items[1].take; reaper.MIDI_SelectAll(TK, false); '
                    'for i = 0, 3 do reaper.MIDI_SetNote(TK, i, true) end; MOCK.PV.act("slur")')
    sx2.idle(3)
    slx = to_py(sx2.lua.eval("""(function() local lay = MOCK.ST.layout local o = { heads = {} }
      for _, p in ipairs(MOCK.prims(lay)) do if p.k == "slur" then o.slur = { p.pts[2], p.pts[8], p.fold ~= nil }; o.pts = p.pts end end
      for _, h in ipairs(require("score_query").notes(lay, {})) do if h.staff == 1 then
        o.heads[tostring(h.ev.tick)] = { (h.y1 + h.y2) / 2, h.ev.tip or 1e9, h.ev.stem, h.ev.x, h.ev.stem_x or h.ev.x } end end
      o.lower = lay.staves[2].top
      return o end)()""")) or {}
    def top_of(h): return min(h[0] - 0.9, h[1] - 0.5 if h[2] == "up" else 1e9)   # (a chord's top: its head, its stem's end)
    def bez_y(pts, x):                                       # (the slur's y at x: by bisection on its curve)
        lo, hi = 0.0, 1.0
        for _ in range(40):
            t = (lo + hi) / 2
            bx = (1 - t) ** 3 * pts[0] + 3 * (1 - t) ** 2 * t * pts[2] + 3 * (1 - t) * t * t * pts[4] + t ** 3 * pts[6]
            lo, hi = (t, hi) if bx < x else (lo, t)
        return (1 - t) ** 3 * pts[1] + 3 * (1 - t) ** 2 * t * pts[3] + 3 * (1 - t) * t * t * pts[5] + t ** 3 * pts[7]
    hd = slx.get("heads", {})
    pts = slx.get("pts")
    clear = pts and all(bez_y(pts, hd[k][4]) <= top_of(hd[k]) + 0.05 for k in ("240", "480") if k in hd)
    # (a steep climb over notes: an arch, its top above its higher end, not a line with a bump)
    apex = pts and min((1 - t) ** 3 * pts[1] + 3 * (1 - t) ** 2 * t * pts[3] + 3 * (1 - t) * t * t * pts[5] + t ** 3 * pts[7]
                       for t in [i / 50 for i in range(51)])
    # (...and no taller than it takes: its top within 2 spaces of the highest note it goes over)
    arch = pts and apex < min(pts[1], pts[7]) - 0.3 and apex > min(top_of(hd[k]) for k in ("240", "480", "720") if k in hd) - 2
    check("a slur from a note crossed to the other staff on a beam across the staves: its ends just clear of their notes "
          "as drawn (stems, beam), an arch above every note, stem and beam between, across the staves (B54)",
          slx.get("slur") and abs(slx["slur"][0] - top_of(hd["0"])) < 0.05 and abs(slx["slur"][1] - top_of(hd["720"])) < 0.05
          and clear and arch and slx["slur"][2] is True, slx)

    # the same on a page line with more room between the hands (B54: the line drew its curve with each
    # point moved by the room, under the notes, and the selected slur's pins another curve): its
    # curve made again from its notes as drawn there, over every notehead it passes; the selected
    # slur's overlay that same curve
    SLP = """
local Q = 960
local rh, lh = {}, {}
for b = 0, 11 do
  for k, p in ipairs({ 55, 60, 64, 67 }) do rh[#rh + 1] = { b * 4 * Q + (k - 1) * 240, b * 4 * Q + k * 240, p, false } end
  rh[#rh + 1] = { b * 4 * Q + Q, (b + 1) * 4 * Q, 72, false }; lh[#lh + 1] = { b * 4 * Q + Q, (b + 1) * 4 * Q, 48, false }
end
MOCK.setup({ { name = "Piano" }, { name = "R.H.", parent = 1, items = { { pos = 0, len = 48, notes = rh, ccs = { {0, 19, 127, 0}, {1919, 19, 0, 0} } } } },
             { name = "L.H.", parent = 1, items = { { pos = 0, len = 48, notes = lh, ccs = {} } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"
MOCK.tracks[2].items[1].take.ext = { ["P_EXT:ScoreEditor.cross"] = "0:1 240:1" }
MOCK.projext["ScoreEditor/line_gaps"] = "0:{guid-3}:0=8;"
"""
    sp2 = Session(SLP)
    sp2.idle()
    sp2.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                    'if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end')
    slp = to_py(sp2.lua.eval("""(function()
      local st, lay, sy = MOCK.ST, MOCK.ST.layout, MOCK.ST.pages.systems[1]
      SLUR = require("score_query").marks(lay, { kinds = { slur = true } })[1]
      if not require("score_where").line_fold(sy, lay) then return { err = "no bands" } end
      st.sel_mark = SLUR
      return { heads = {} } end)()""")) or {}
    sp2.idle()
    # (the slurs drawn from the first one's start, as the middles of their bands, in its line's spaces: the line's own,
    # and the selected one over it)
    slp.update(to_py(sp2.lua.eval("""(function()
      local st, lay, sy = MOCK.ST, MOCK.ST.layout, MOCK.ST.pages.systems[1]
      local fold = require("score_where").line_fold(sy, lay)
      local _, _, _, _, ox, oy = require("score_where").system_rect(sy)
      local o = { heads = {}, curves = {} }
      local c                                                -- (a band: its pieces, each from where the last one ends)
      for _, p in ipairs(MOCK.nv_ops()) do
        local q = p.op == "tri" and #p.pts == 8 and p.pts
        if q then
          local x1, y1 = ((q[1] + q[7]) / 2 - ox) / st.sp, ((q[2] + q[8]) / 2 - oy) / st.sp
          if not (c and math.abs(c[#c][1] - x1) + math.abs(c[#c][2] - y1) < 1e-6) then c = { { x1, y1 } }; o.curves[#o.curves + 1] = c end
          c[#c + 1] = { ((q[3] + q[5]) / 2 - ox) / st.sp, ((q[4] + q[6]) / 2 - oy) / st.sp }
        end
      end
      for i = #o.curves, 1, -1 do
        if #o.curves[i] < 12 or math.abs(o.curves[i][1][1] - SLUR.curve.pts[1]) > 0.2 then table.remove(o.curves, i) end
      end
      for _, h in ipairs(require("score_query").notes(lay, {})) do if h.ev.tick < 1920 and h.ev.tick > 0 then
        o.heads[#o.heads + 1] = { h.ev.x + h.ev.hw / 2, (h.y1 + h.y2) / 2 - (fold.dy[h.staff + (h.ev.cross or 0)] or 0) } end end
      st.sel_mark = nil
      return o end)()""")) or {})
    sp2.idle()
    curves = slp.get("curves") or []
    drawn = curves[0] if curves else None
    y_at = lambda c, x: next((p[1] + (q[1] - p[1]) * (x - p[0]) / (q[0] - p[0]) for p, q in zip(c, c[1:]) if p[0] <= x <= q[0]), 1e9)
    # (the same curve, in more steps or fewer)
    over_ok = len(curves) == 2 and all(abs(a - b) < 0.01 for p, q in zip(curves[0][::len(curves[0]) - 1], curves[1][::len(curves[1]) - 1])
                                       for a, b in zip(p, q)) and all(abs(y_at(curves[0], x) - y) < 0.05 for x, y in curves[1][1:-1])
    above = drawn and all(y_at(drawn, hx) < hy - 0.5 for hx, hy in slp.get("heads", []) if drawn[0][0] < hx < drawn[-1][0])
    MOVES = """(function(curve)
      local sy = MOCK.ST.pages.systems[1]
      local _, _, _, _, ox, oy = require("score_where").system_rect(sy)
      local fold = require("score_where").line_fold(sy, MOCK.ST.layout)
      local lp = require("score_query").marks(MOCK.ST.layout, { kinds = { slur = true } })[1].curve.pts
      local function bz(q, t) local u = 1 - t
        return u * u * u * q[1] + 3 * u * u * t * q[3] + 3 * u * t * t * q[5] + t * t * t * q[7],
               u * u * u * q[2] + 3 * u * u * t * q[4] + 3 * u * t * t * q[6] + t * t * t * q[8] end
      -- (where the drawn curve is farthest from the laid-out one, as the line's staves move it)
      local best, bx, by = -1, nil, nil
      for i = 3, #curve - 2 do
        local x, y = curve[i][1], curve[i][2]
        local near = math.huge
        for _, d in pairs(fold.dy) do
          for j = 0, 64 do local qx, qy = bz(lp, j / 64); near = math.min(near, math.sqrt((qx - x) ^ 2 + (qy - y - d) ^ 2)) end
        end
        if near > best then best, bx, by = near, x, y end
      end
      return { ox + bx * MOCK.ST.sp, oy + by * MOCK.ST.sp, best } end)"""
    spot = to_py(sp2.lua.eval(MOVES + "({" + ",".join("{%r,%r}" % (p[0], p[1]) for p in drawn or []) + "})"))
    sp2.click((spot[0], spot[1]))
    picked = sp2.lua.eval("MOCK.ST.sel_mark and MOCK.ST.sel_mark.kind")
    check("a slur from a cross-staff note on a page line with more room between the hands: made again from its notes as "
          "drawn there, over every notehead it passes; the selected slur's overlay that same curve; clicked where it's "
          "drawn: selected (B54)",
          bool(over_ok) and bool(above) and len(slp.get("heads", [])) >= 3 and picked == "slur" and spot[2] > 0.7, (picked, spot, slp))

    # a slur from a crossed chord at a beam across the staves up over five rising 16ths (B54): an arch
    # that clears them all, its top no more than 2 spaces over the highest (it went up past the staff
    # above: its handles a quarter in, the first notes right after its start needed a huge arch)
    ARC = """
local Q = 960
local S = Q // 4
local rh, lh = {}, {}
rh[#rh + 1] = { 0, S, 57, false }; rh[#rh + 1] = { 0, S, 60, false }
for k, p in ipairs({ 74, 76, 77, 79, 81 }) do rh[#rh + 1] = { k * S, (k + 1) * S, p, false } end
rh[#rh + 1] = { 2 * Q, 4 * Q, 72, false }; lh[#lh + 1] = { 0, 4 * Q, 43, false }
MOCK.setup({ { name = "Piano" }, { name = "R.H.", parent = 1, items = { { pos = 0, len = 8, notes = rh,
               ccs = { {0, 19, 127, 0}, {1439, 19, 0, 0} } } } },
             { name = "L.H.", parent = 1, items = { { pos = 0, len = 8, notes = lh, ccs = {} } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"
MOCK.tracks[2].items[1].take.ext = { ["P_EXT:ScoreEditor.cross"] = "0:1" }
"""
    ac = Session(ARC)
    ac.idle()
    ac.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                   'if n == "st" then MOCK.ST = v end end')
    arc = to_py(ac.lua.eval("""(function() local lay = MOCK.ST.layout local o = { tops = {} }
      for _, p in ipairs(MOCK.prims(lay)) do if p.k == "slur" then o.pts = p.pts end end
      for _, h in ipairs(require("score_query").notes(lay, {})) do if h.ev.tick > 0 and h.ev.tick <= 1200 then
        o.tops[#o.tops + 1] = { h.ev.x - 0.1, h.ev.x + h.ev.hw + 0.1, h.y1 } end end
      return o end)()""")) or {}
    apts = arc.get("pts")
    aok, atop = False, None
    if apts and arc.get("tops"):
        atop = min((1 - t) ** 3 * apts[1] + 3 * (1 - t) ** 2 * t * apts[3] + 3 * (1 - t) * t * t * apts[5] + t ** 3 * apts[7]
                   for t in [i / 100 for i in range(101)])
        highest = min(t[2] for t in arc["tops"])
        clear = all(bez_y(apts, x) < y for x1, x2, y in arc["tops"] for x in (x1, x2) if apts[0] < x < apts[6])
        aok = clear and highest - 2 < atop < highest
    check("a slur from a crossed chord at a beam across the staves over five rising 16ths: an arch clear of them all, its "
          "top within 2 spaces of the highest (B54)", aok, (atop, arc))

    # a beam across the staves on a page line with the hands closer together (B56: drawn where the
    # room puts it, it was looked for with its staff, a space and more away: not selectable):
    # clicked where it's drawn, selected; its anchors where it's drawn too
    BMX = """
local Q = 960
local rh, lh = {}, {}
for b = 0, 11 do
  for k, p in ipairs({ 55, 60, 64, 67 }) do rh[#rh + 1] = { b * 4 * Q + (k - 1) * 240, b * 4 * Q + k * 240, p, false } end
  rh[#rh + 1] = { b * 4 * Q + Q, (b + 1) * 4 * Q, 72, false }; lh[#lh + 1] = { b * 4 * Q + Q, (b + 1) * 4 * Q, 48, false }
end
MOCK.setup({ { name = "Piano" }, { name = "R.H.", parent = 1, items = { { pos = 0, len = 48, notes = rh, ccs = {} } } },
             { name = "L.H.", parent = 1, items = { { pos = 0, len = 48, notes = lh, ccs = {} } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"
MOCK.tracks[2].items[1].take.ext = { ["P_EXT:ScoreEditor.cross"] = "0:1 240:1" }
MOCK.projext["ScoreEditor/line_gaps"] = "0:{guid-3}:0=-3;"
"""
    bx = Session(BMX)
    bx.idle()
    bx.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                   'if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end')
    bspot = to_py(bx.lua.eval("""(function()
      local sy = MOCK.ST.pages.systems[1]
      local fold = require("score_where").line_fold(sy, MOCK.ST.layout)
      if not fold then return nil end
      for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, { kinds = { beam = true } })) do
        if m.bm and m.tick == 0 then
          local h = m.hit
          local _, _, _, _, ox, oy = require("score_where").system_rect(sy)
          local x, y = (h[1] + h[3]) / 2, (h[2] + h[4]) / 2
          local d = require("score_where").beam_dy(m, 0.5, fold)
          local staff_d = fold.dy[m.staff] or 0
          return { ox + x * MOCK.ST.sp, oy + (y - d) * MOCK.ST.sp, math.abs(d - staff_d) }
        end
      end end)()"""))
    picked_b = None
    if bspot:
        bx.click((bspot[0], bspot[1]))
        picked_b = bx.lua.eval("MOCK.ST.sel_mark and MOCK.ST.sel_mark.kind")
    check("a beam across the staves on a page line with the hands closer together: clicked where it's drawn (as far "
          "from its staff's place as the room moved it), selected (B56)",
          bspot is not None and bspot[2] > 0.7 and picked_b == "beam", (bspot, picked_b))

    # notes crossed to the other staff stay crossed when copied (B57): a piano's R.H. bar 1, its first
    # two notes on the L.H. staff; R on it: bar 2's first two crossed too; Ctrl+C, Ctrl+V into bar 4:
    # those too; a note pasted over one that was crossed isn't, when the copy's wasn't
    XP = """
local Q = 960
MOCK.setup({
  { name = "Piano" },
  { name = "R.H.", parent = 1, items = { { pos = 0, len = 8, notes = { {0, 240, 55, false}, {240, 480, 60, false}, {480, 720, 64, false},
                                                                      {720, 960, 67, false}, {960, 4 * Q, 72, false},
                                                                      {3 * 4 * Q + 480, 3 * 4 * Q + 720, 62, false} }, ccs = {} } } },
  { name = "L.H.", parent = 1, items = { { pos = 0, len = 8, notes = { {0, 4 * Q, 48, false} }, ccs = {} } } },
}, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"
MOCK.tracks[2].items[1].take.ext = { ["P_EXT:ScoreEditor.cross"] = "0:1 240:1 12000:1" }
"""
    xp = Session(XP)
    xh = xp.heads()
    xcross = lambda: xp.lua.eval('MOCK.tracks[2].items[1].take.ext["P_EXT:ScoreEditor.cross"]') or ""
    xp.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                   'if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end')
    def bar_spot(bar):                                       # (the R.H. staff, in bar `bar`, between its notes)
        return to_py(xp.lua.eval(f"""(function() local lay = MOCK.ST.layout local m = lay.measures[{bar}]
            local x, y = require("score_where").screen_of(m.x + m.w * 0.9, lay.staves[1].top + 1.5) return {{ x, y }} end)()"""))
    sp1 = bar_spot(1)
    xp.click((sp1[0], sp1[1]))
    xp.keys(ord("r"))
    after_r = xcross()
    xp.keys(27)
    sp1 = bar_spot(1)
    xp.click((sp1[0], sp1[1]))
    xp.keys(3)                                               # Ctrl+C
    sp4 = bar_spot(4)
    xp.click((sp4[0], sp4[1]))
    xp.keys(22)                                              # Ctrl+V
    after_v = xcross()
    check("notes crossed to the other staff stay crossed copied: R on bar 1, bar 2's first two crossed; Ctrl+V into bar "
          "4, those too; one pasted over a crossed note, not crossed when the copy's isn't (B57)",
          after_r == "0:1 12000:1 240:1 3840:1 4080:1" and after_v == "0:1 11520:1 11760:1 240:1 3840:1 4080:1",
          (after_r, after_v))

    # Ctrl+S in the editor (F69): the REAPER project saved (File: Save project), nothing else (not S's slur)
    sv = Session(SETUP)
    sv.click(sv.heads()[0]); sv.click(sv.heads()[2], cap=1 | 8)
    sv.lua.execute("MOCK.commands = {}")
    sv.keys(19, cap=4)                                       # Ctrl+S
    cmds = [c["cmd"] for c in (to_py(sv.lua.eval("MOCK.commands")) or [])]
    check("Ctrl+S in the editor: the REAPER project saved, nothing else (no slur) (F69)",
          cmds == [40026] and not sv.ccs(19), (cmds, sv.ccs(19)))

    # bar numbers on a page line hiding the score's first staff (B58: placed over that hidden staff,
    # folded away with it or at another distance, not clickable): over the line's first shown staff,
    # as far above it as on a line showing every staff; clicked where drawn, dragged up: all of them
    NH = """
local Q = 960
local fl, ob, cl = {}, {}, {}
for i = 0, 95 do ob[#ob + 1] = { i * Q, (i + 1) * Q, 69 + i % 5, false }; cl[#cl + 1] = { i * Q, (i + 1) * Q, 67 + i % 5, false } end
for i = 40, 95 do fl[#fl + 1] = { i * Q, (i + 1) * Q, 72 + i % 5, false } end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 96, notes = fl, ccs = {} } } },
             { name = "Oboe", items = { { pos = 0, len = 96, notes = ob, ccs = {} } } },
             { name = "Clarinet", items = { { pos = 0, len = 96, notes = cl, ccs = {} } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"
MOCK.projext["ScoreEditor/hide_staves"] = "0:{guid-1}:0"
"""
    nh = Session(NH)
    nh.idle()
    nh.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                   'if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end')
    NHD = """(function()
      local st, PV, lay = MOCK.ST, MOCK.PV, MOCK.ST.layout
      local out = {}
      for li, sy in ipairs({ st.pages.systems[1], st.pages.systems[#st.pages.systems] }) do
        local fold = require("score_where").line_fold(sy, lay)
        local d = function(i) return fold and fold.dy[i] or 0 end
        for _, m in ipairs(require("score_query").marks(lay, { kinds = { barnum = true } })) do
          local bar = tonumber(m.name)
          if bar > sy.m1 and bar <= sy.m2 and not out[li] then
            local first = sy.hidden and sy.hidden[1] and 2 or 1
            local _, _, _, _, ox, oy = require("score_where").system_rect(sy)
            out[li] = { (lay.staves[first].top - d(first)) - (m.y2 - d(m.staff)), m.staff, sy.hidden and sy.hidden[1] or false,
                        ox + (m.x1 + m.x2) / 2 * st.sp, oy + ((m.y1 + m.y2) / 2 - d(m.staff)) * st.sp, m.y1 }
          end
        end
      end
      return out end)()"""
    n0 = to_py(nh.lua.eval(NHD)) or []
    picked_n = None
    if len(n0) == 2:
        nh.click((n0[0][3], n0[0][4]))
        picked_n = nh.lua.eval("MOCK.ST.sel_mark and MOCK.ST.sel_mark.kind")
        nh.drag((n0[0][3], n0[0][4]), (n0[0][3], n0[0][4] - 2 * nh.lua.eval("MOCK.ST.sp")))
    n1 = to_py(nh.lua.eval(NHD)) or []
    check("bar numbers on a page line hiding the first staff: over its first shown staff, as far above it as on a full "
          "line; clicked where drawn, selected; dragged up two spaces: every one (B58)",
          len(n0) == 2 and n0[0][2] is True and n0[0][1] == 2 and abs(n0[0][0] - n0[1][0]) < 1e-6 and picked_n == "barnum"
          and len(n1) == 2 and abs(n1[0][5] - n0[0][5] + 2) < 1e-6 and abs(n1[1][5] - n0[1][5] + 2) < 1e-6,
          (n0, picked_n, n1))

    # page mode, the second line dragged far up by its first staff (B59: no closer than the two lines'
    # boxes touching): it stops just where something of one line meets something of the other in the
    # same millimetre across, closer than the boxes allowed
    LC = """
local Q = 960
local fl = {}
for i = 0, 95 do fl[#fl + 1] = { i * Q, (i + 1) * Q, 64 + (i * 3) % 17, false } end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 96, notes = fl, ccs = {} } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"
MOCK.native_view()
"""
    lc = Session(LC)                                         # (the core's pages: the least room is the core's alone)
    lc.idle()
    lc.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                   'if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end')
    # (a line's ink as the view draws it: the editor's own Lua measure, kept here since the room's
    # least is the core's alone, spacing.rs, docs/HOSTS.md phase 6 step 23: the check stays apart)
    lc.lua.execute((ROOT / "tests" / "line_ink.lua").read_text())
    LSPOT = """(function()
        local st, PV = MOCK.ST, MOCK.PV
        local sy = st.pages.systems[2]
        local lay = st.layout
        local xs = {}
        for _, h in ipairs(require("score_query").notes(lay, {})) do
          if h.ev.tick >= lay.mticks[sy.m1].start and h.ev.tick < lay.mticks[sy.m1].start + lay.mticks[sy.m1].len then xs[#xs + 1] = (h.x1 + h.x2) / 2 end
        end
        table.sort(xs)
        local _, _, _, _, ox, oy = require("score_where").system_rect(sy)
        return { ox + (xs[1] + xs[2]) / 2 * st.sp, oy + (lay.staves[1].top + 2) * st.sp }
      end)()"""
    GAPNOW = """(function()
        local st, PV = MOCK.ST, MOCK.PV
        local a, b = st.pages.systems[1], st.pages.systems[2]
        local ia, ib = MOCK.line_ink(1, a), MOCK.line_ink(2, b)
        local clear = math.huge
        for c, e in pairs(ia) do local f = ib[c]; if f then clear = math.min(clear, (b.y - a.y) * st.pages.space + f[1] - e[2]) end end
        return { b.y - a.y, clear, (a.h or st.layout.height), a.page == b.page }
      end)()"""
    g0 = to_py(lc.lua.eval(GAPNOW))
    ls = to_py(lc.lua.eval(LSPOT))
    lc.click((ls[0], ls[1]))
    lc.drag((ls[0], ls[1]), (ls[0], ls[1] - 40 * lc.lua.eval("MOCK.ST.sp")))
    g1 = to_py(lc.lua.eval(GAPNOW))
    check("page mode, the second line dragged far up: stopped just where the two lines' notes meet in the same "
          "millimetre across (none closer), closer than their boxes touching (B59)",
          g0[3] and g1[3] and g0[1] > 0.5 and -1e-6 <= g1[1] < 0.05 and g1[0] < g1[2], (g0, g1))

    # a box with no notes in it selects the markings inside: around the f and the pizz. (Delete: both)
    s = Session(MARKS % "1919, 15, 0, 0")
    ops = frame_ops_e(s)
    fd = [o for o in ops if o["op"] == "text" and o["face"] == "Leland Text" and o["x"] > SCORE_LEFT and o["s"] == DYN_F]
    if fd:
        fb = fd[0]["y"] + _text_ascent * fd[0]["size"]
        s.drag((fd[0]["x"] - 12, fb - 22), (fd[0]["x"] + 30, fb + 12))
        fboxes = [o for o in frame_ops_e(s) if o["op"] == "rect" and o["f"] == 0 and o["y"] < fb < o["y"] + o["h"] and o["x"] > SCORE_LEFT]
        s.keys(DELETE)
    check("a box around the f (no notes in it): the f selected, Delete removes it (the notes stay)",
          fd and len(fboxes) >= 1 and s.ccs(11) == [] and len(to_py(s.notes())) == 8, (len(fd), s.ccs(11)))

    # dragging a marking onto another note moves it there: the f (note 1) to note 3; the staccato
    # (note 2) to note 4
    s = Session(MARKS % "1919, 15, 0, 0")
    ops = frame_ops_e(s)
    hs = s.heads()
    fd = [o for o in ops if o["op"] == "text" and o["face"] == "Leland Text" and o["x"] > SCORE_LEFT and o["s"] == DYN_F][0]
    fxy = (fd["x"] + 4, fd["y"] + _text_ascent * fd["size"] - 3)
    s.click(fxy)
    linked = [o for o in frame_ops_e(s) if o["op"] == "line" and abs(o["c"][3] - 0.55) < 1e-6]
    mid = s.drag(fxy, (hs[2][0], fxy[1]), record=True)
    fmid = [o["x"] for o in mid if o["op"] == "text" and o["face"] == "Leland Text" and o["s"] == DYN_F and o["x"] > SCORE_LEFT]
    check("while the f is dragged, the score shows it under note 3 already (not under note 1)",
          len(fmid) == 1 and abs(fmid[0] - fd["x"] - (hs[2][0] - hs[0][0])) < 6, (fmid, fd["x"], hs[2][0] - hs[0][0]))
    dyn = sorted((c[0], c[2]) for c in s.ccs(11))
    check("a selected dynamic shows an arrow to its note; dragged to note 3: the f there (CC11 at 1919), not at note 1",
          linked and dyn == [(1919, 96)], (len(linked), dyn))
    _, pts = dots(s)
    s.click(pts[0])
    mid = s.drag(pts[0], (hs[3][0], pts[0][1]), record=True)
    dmid = [o["x"] for o in mid if o["op"] == "text" and o["face"] == "Leland" and o["s"] == AUG_DOT and o["x"] > SCORE_LEFT]
    check("while the staccato is dragged, its dot is drawn on note 4", len(dmid) == 1 and abs(dmid[0] - (hs[3][0] - 5)) < 8,
          (dmid, hs[3][0]))
    lane15 = sorted((c[0], c[2]) for c in s.ccs(15) if c[2])
    check("the staccato dragged from note 2 to note 4: on note 4 only", lane15 == [(2879, 3)], sorted((c[0], c[2]) for c in s.ccs(15)))

    s = Session(MARKS % "1919, 15, 0, 0")                    # staccato on note 2 only
    ops, pts = dots(s)
    check("one staccato dot drawn (note 2)", len(pts) == 1, len(pts))
    if pts:
        s.click(pts[0])
        s.keys(DELETE)
        lane = sorted((c[0], c[2]) for c in s.ccs(15))
        check("clicking the staccato dot + Delete removes it (the lane goes back to normal)", all(v == 0 for _, v in lane)
              and len(to_py(s.notes())) == 8 and (to_py(s.mock.undo) or [])[-1:] == ["Score Editor: remove staccato"],
              (lane, to_py(s.mock.undo)))
    ops, _ = dots(s)
    pz = [o for o in ops if o["op"] == "text" and o["s"] == "pizz."]
    if pz:
        s.click((pz[0]["x"] + 5, pz[0]["y"] + 10))
        s.keys(DELETE)
    check("clicking pizz. + Delete removes the technique change", s.ccs(18) == [] and len(pz) == 1, s.ccs(18))
    ops, _ = dots(s)
    fd = [o for o in ops if o["op"] == "text" and o["face"] == "Leland Text" and o["x"] > SCORE_LEFT and o["s"] == DYN_F]
    if fd:
        s.click((fd[0]["x"] + 3, fd[0]["y"] + _text_ascent * fd[0]["size"] - 3))
        ops, _ = dots(s)
        base = fd[0]["y"] + _text_ascent * fd[0]["size"]
        box = [o for o in ops if o["op"] == "rect" and o["f"] == 0 and o["x"] <= fd[0]["x"] + 3 <= o["x"] + o["w"]
               and o["y"] < base < o["y"] + o["h"]]
        check("the selected f's box takes in its descender and its top (0.8 spaces below the baseline, 1.9 above)",
              len(box) == 1 and box[0]["y"] + box[0]["h"] >= base + 0.8 * 9 and box[0]["y"] <= base - 1.9 * 9,
              (base, [(o["y"], o["h"]) for o in box]))
        s.keys(DELETE)
    check("clicking the f + Delete removes the dynamic", s.ccs(11) == [] and len(fd) == 1, s.ccs(11))

    s = Session(MARKS % "0, 1, 0, 0")                        # staccato from note 2 on (carried; CC1 is a dummy)
    ops, pts = dots(s)
    check("a carried staccato shows on every following note", len(pts) == 7, len(pts))
    if len(pts) > 1:
        s.click(pts[1])                                       # note 3: inherited
        s.keys(DELETE)
        lane = sorted((c[0], c[2]) for c in s.ccs(15))
        _, pts = dots(s)
        check("Delete on an inherited staccato takes it from that note only (the notes after keep theirs)",
              lane == [(959, 3), (1919, 0), (2879, 3)] and len(pts) == 6, (lane, len(pts)))

    # staccato left on after the last notes of an item (as from before this was fixed, or drawn in
    # the MIDI editor): a note written after them doesn't inherit it; clearing the last notes' doesn't
    # bring it back after them
    LEAK = """
local Q = 960
local notes = {}
for i, p in ipairs({ 72, 74, 76, 77 }) do notes[#notes + 1] = { (i - 1) * Q, i * Q, p, false } end
MOCK.setup({ { name = "R.H.", items = { { pos = 0, len = 8, notes = notes, ccs = { {1919, 15, 3, 0} } } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    s = Session(LEAK)
    s.click(s.heads()[3])                                    # F5, the last note
    s.keys(ord("5"), cap=16)                                 # Alt+5: quarter notes
    s.keys(ord("n"), ord("g"), 27)                           # note input: G5 after it, Esc
    lane = sorted((c[0], c[2]) for c in s.ccs(15))
    _, pts = dots(s)
    check("staccato left on after the last notes: a note written after them isn't staccato (they keep theirs)",
          lane == [(1919, 3), (3839, 0)] and len(pts) == 2 and any(n[0] == 3840 for n in to_py(s.notes())), (lane, len(pts)))

    s = Session(LEAK)
    s.click(s.heads()[3])                                    # F5
    menu = rclick(s, s.heads()[3], 0)
    rclick(s, s.heads()[3], menu_id(menu, "Articulation", "Clear articulations"))
    lane = sorted((c[0], c[2]) for c in s.ccs(15))
    check("Clear articulations on the last note: staccato isn't put back after it", lane == [(1919, 3), (2879, 0)], lane)
    s.click(s.heads()[3])
    s.keys(ord("n"), ord("g"), 27)
    _, pts = dots(s)
    check("...so a note written after it isn't staccato either", len(pts) == 1 and len(to_py(s.notes())) == 5, len(pts))

    # unit tests of the CC-lane rule and item handling
    lua = runtime()
    lua.execute(f"MOCK = dofile([[{MOCK}]])")
    lua.execute("""
      MOCK.setup({ { name = "T", items = { { pos = 0, len = 8, notes = {}, ccs = { {0, 15, 0, 0}, {3000, 15, 3, 0}, {5000, 15, 0, 0} } } } } }, {})
      take = MOCK.tracks[1].items[1].take
    """)

    # articulations stay on the selected notes: notes 2 and 4 selected (not 3) -> two separate runs;
    # a staccato carried from note 6 on is left alone
    lua2 = runtime()
    lua2.execute(f"MOCK = dofile([[{MOCK}]])")
    lua2.execute("""
      local notes = {}
      for i = 1, 8 do notes[i] = { (i - 1) * 960, i * 960, 60 + i, i == 2 or i == 4 } end
      MOCK.setup({ { name = "T", items = { { pos = 0, len = 8, notes = notes, ccs = { {4799, 15, 3, 0} } } } } }, {})
      local act = require("score_acts")
      act({ MOCK.tracks[1] }, "artic", { name = "accent", states = { { 25, 8 } } })
      for _, n in ipairs(notes) do n[4] = (n[1] == 3840) end      -- now note 5 only, just before the staccato
      act({ MOCK.tracks[1] }, "artic", { name = "staccatissimo", states = { { 15, 4 } } })
    """)
    ccs = to_py(lua2.eval("MOCK.tracks[1].items[1].ccs"))
    acc = sorted((c[0], c[2]) for c in ccs if c[1] == 25)
    check("accent on notes 2 and 4 only (off before notes 3 and 5)", acc == [(959, 8), (1919, 0), (2879, 8), (3839, 0)], acc)
    stac = sorted((c[0], c[2]) for c in ccs if c[1] == 15)
    check("staccatissimo on note 5 only; the staccato from note 6 on comes back", stac == [(3839, 4), (4799, 3)], stac)

    summary = """(function() local out = {} for _, it in ipairs(MOCK.tracks[1].items) do
                    out[#out + 1] = { it.pos, it.len, #it.notes } end return out end)()"""
    lua.execute('require("score_input").note(MOCK.tracks[1], 960 * 20, 960, 60)')
    items = to_py(lua.eval(summary))
    check("a note just past the item extends it", len(items) == 1 and abs(items[0][1] - 12.0) < 1e-6 and items[0][2] == 1, items)
    lua.execute('require("score_input").note(MOCK.tracks[1], 960 * 80, 960, 62)')
    items = to_py(lua.eval(summary))
    check("a note far past it gets a new one-bar item", len(items) == 2 and items[1][0] == 40 and items[1][1] == 2, items)

    # tempo map tools: the music keeps its beats (REAPER anchors markers and items in seconds)
    lua = runtime()
    lua.execute(f"MOCK = dofile([[{MOCK}]])")
    lua.execute("""
      MOCK.setup({ { name = "T", items = { { pos = 0, len = 2, notes = {}, ccs = {} }, { pos = 4, len = 2, notes = {}, ccs = {} } } } }, {})
      MOCK.markers = { { qn = 16, bpm = 120, num = 3, den = 4 } }      -- 3/4 from bar 5 (8 s)
      S, act = require("score_reads"), require("score_acts")
      act(MOCK.tracks, "tempo", { m = 1, typed = { "q", "60" } })       -- bar 2 (QN 4): quarter = 60
    """)
    pos2, qn2 = lua.eval("MOCK.tracks[1].items[2].pos"), lua.eval("reaper.TimeMap2_timeToQN(0, MOCK.tracks[1].items[2].pos)")
    len2 = lua.eval("MOCK.tracks[1].items[2].len")
    # QN 0-4 at 120 = 2 s, QN 4-8 at 60 = 4 s: the item at QN 8 now starts at 6 s and lasts 4 s (QN 8-12 at 60)
    check("tempo change: a later item keeps its beat (QN 8, now 6 s) and its length in beats",
          abs(qn2 - 8) < 1e-9 and abs(pos2 - 6) < 1e-9 and abs(len2 - 4) < 1e-9, (pos2, qn2, len2))
    mk = to_py(lua.eval("MOCK.markers"))
    check("tempo change: the later 3/4 marker stays on bar 5 (QN 16)",
          len(mk) == 2 and abs(mk[1]["qn"] - 16) < 1e-9 and mk[1]["num"] == 3, mk)
    check("tempo change: quarter = 60 at bar 2, still 120 before", abs(lua.eval("S.qpm_at(4)") - 60) < 1e-6
          and abs(lua.eval("S.qpm_at(0)") - 120) < 1e-6, (lua.eval("S.qpm_at(4)"), lua.eval("S.qpm_at(0)")))
    lua.execute('act(MOCK.tracks, "time_signature", { m = 2, num = 6, den = 8 })')   # bar 3 (QN 8): 6/8, same tempo
    info = to_py(lua.eval("{ reaper.TimeMap_GetMeasureInfo(0, 2) }"))
    check("time signature: bar 3 is 6/8, tempo unchanged", info[3] == 6 and info[4] == 8 and abs(lua.eval("S.qpm_at(8)") - 60) < 1e-6,
          info)
    check("time signature: items still on their beats", abs(lua.eval("reaper.TimeMap2_timeToQN(0, MOCK.tracks[1].items[2].pos)") - 8) < 1e-9)
    lua.execute('act(MOCK.tracks, "tempo", { m = 1, typed = { "q", "90" } })')   # edit the existing marker at bar 2
    mk = to_py(lua.eval("MOCK.markers"))
    check("tempo change on an existing marker edits it (no duplicate)",
          len(mk) == 3 and abs(lua.eval("S.qpm_at(4)") - 90) < 1e-6 and abs(lua.eval("reaper.TimeMap2_timeToQN(0, MOCK.tracks[1].items[2].pos)") - 8) < 1e-9,
          mk)

    # tempo markings: rit. / accel. write a gradual change into the tempo map, a tempo goes back,
    # a fermata slows its note down; the score reads them back (tempo.rs); the music keeps its beats
    def tempo_rt(markers="{}"):
        rt = Session(f"""
          MOCK.setup({{ {{ name = "T", items = {{ {{ pos = 0, len = 2, notes = {{}}, ccs = {{}} }}, {{ pos = 4, len = 4, notes = {{ {{ 0, 4800, 72, false }}, {{ 4800, 5760, 74, false }} }}, ccs = {{}} }} }} }} }}, {{}})
          MOCK.markers = {markers}
        """)
        rt.idle(3)
        rt.lua.execute("""for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end
          if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end""")
        return rt

    def act(rt, *acts):
        """acts of the editor: each its name and facts (q1, q2: what it's on, as its dialog was asked)"""
        for name, facts in acts:
            rt.lua.execute(f'MOCK.PV.act("{name}", {{ {facts} }})')
            rt.idle(2)

    def remove(rt, name):
        """the tempo marking of that name selected in the score, and deleted"""
        rt.lua.execute(f"""for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {{}})) do
          if m.kind == "tempo" and m.name == "{name}" then MOCK.ST.sel_mark = m end end MOCK.PV.act("delete_mark")""")
        rt.idle(2)

    def marks_of(rt):
        return [(m["kind"], m["tick"] // 960, (m.get("t2") or 0) / 960, m.get("cont"))
                for m in to_py(rt.lua.eval('load(reaper.ScoreCore_SourceTempo("tempo_marks:" .. 960 * 40))()'))]

    def qpm(rt, q):
        return rt.lua.eval(f'require("score_reads").qpm_at({q})')

    rt = tempo_rt("{ { qn = 16, bpm = 120, num = 3, den = 4 } }")
    RIT = ("ramp", 'dir = -1, q1 = 4, q2 = 8, typed = { "60" }')
    act(rt, RIT)                                              # rit. over bar 2 to quarter = 60
    mk = to_py(rt.lua.eval("MOCK.markers"))
    check("rit.: a gradual marker at QN 4 (120), the end at QN 8 (60), the 3/4 still at QN 16",
          [round(m["qn"], 6) for m in mk] == [4, 8, 16] and mk[0].get("lin") and abs(mk[1]["bpm"] - 60) < 1e-6
          and mk[2]["num"] == 3, mk)
    check("rit.: the tempo falls through bar 2 (120 -> 60)",
          abs(qpm(rt, 4) - 120) < 0.01 and 60 < qpm(rt, 6) < 120 and abs(qpm(rt, 8) - 60) < 1e-6,
          (qpm(rt, 4), qpm(rt, 6), qpm(rt, 8)))
    check("rit.: the later item keeps its beat (QN 8)", abs(rt.lua.eval("reaper.TimeMap2_timeToQN(0, MOCK.tracks[1].items[2].pos)") - 8) < 1e-9)
    check("rit. read back: q = 120, then rit. from bar 2 to bar 3 (no q = 60 at its end; the 3/4 marker, which changed nothing, takes the slower tempo)",
          marks_of(rt) == [("metro", 0, 0, None), ("rit", 4, 8, None)], marks_of(rt))
    act(rt, ("a_tempo", "q1 = 12, q2 = 16"))
    check("a tempo at QN 12: back to 120, read back as a tempo",
          abs(qpm(rt, 12) - 120) < 0.01 and marks_of(rt)[-1] == ("atempo", 12, 0, None), marks_of(rt))
    act(rt, ("fermata", "q1 = 13, q2 = 14, factor = 2"))
    t13, t14 = rt.lua.eval("reaper.TimeMap2_QNToTime(0, 13)"), rt.lua.eval("reaper.TimeMap2_QNToTime(0, 14)")
    check("fermata (x2) on QN 13-14: that quarter lasts 1 s instead of 0.5, the tempo is back after it",
          abs((t14 - t13) - 1.0) < 1e-4 and abs(qpm(rt, 14) - 120) < 0.01, (t14 - t13, qpm(rt, 14)))
    check("fermata read back (no tempo change shown for it)", ("fermata", 13, 14, None) in marks_of(rt)
          and not any(k == "metro" and t in (13, 14) for k, t, _, _ in marks_of(rt)), marks_of(rt))
    check("the 3/4 marker still on QN 16 after all that", abs(rt.lua.eval("reaper.TimeMap2_timeToQN(0, MOCK.markers[#MOCK.markers].time)") - 16) < 1e-9
          and rt.lua.eval("MOCK.markers[#MOCK.markers].num") == 3)
    remove(rt, "fermata")
    check("removing the fermata: QN 13-14 back to 0.5 s, nothing shown there",
          abs(rt.lua.eval("reaper.TimeMap2_QNToTime(0, 14) - reaper.TimeMap2_QNToTime(0, 13)") - 0.5) < 1e-4
          and not any(k == "fermata" for k, *_ in marks_of(rt)) and rt.lua.eval('require("score_reads").tempo_text(0)[1]') is None, marks_of(rt))
    remove(rt, "rit")
    check("removing the rit.: 120 all through bar 2 (the a tempo after it has nothing left to do)",
          abs(qpm(rt, 6) - 120) < 1e-6 and abs(qpm(rt, 10) - 120) < 1e-6 and marks_of(rt) == [("metro", 0, 0, None)], marks_of(rt))

    # a fermata at the end of a rit. (the last note): the rit. keeps its course up to the note, the
    # note is held, and the marker after it is no new tempo
    rt = tempo_rt()
    act(rt, RIT, ("fermata", "q1 = 7, q2 = 8, factor = 2"))
    before = qpm(rt, 7 - 2 / 4096)
    check("fermata on the rit.'s last quarter: the rit. runs up to it, the note at half that tempo",
          70 < before < 80 and abs(qpm(rt, 7) - before / 2) < 0.2 and abs(qpm(rt, 8) - 60) < 1e-6, (before, qpm(rt, 7), qpm(rt, 8)))
    check("read back: rit. up to the fermata, the fermata, nothing at its end",
          [m[:2] for m in marks_of(rt)] == [("metro", 0), ("rit", 4), ("fermata", 7)], marks_of(rt))
    act(rt, ("a_tempo", "q1 = 8, q2 = 12"))
    check("a tempo right after that fermata is shown (it doesn't carry the rit. on)",
          [m[:2] for m in marks_of(rt)] == [("metro", 0), ("rit", 4), ("fermata", 7), ("atempo", 8)], marks_of(rt))
    # in the middle of a rit.: it carries on after the fermata (drawn as its continuation)
    rt = tempo_rt()
    act(rt, ("ramp", 'dir = -1, q1 = 4, q2 = 12, typed = { "60" }'), ("fermata", "q1 = 6, q2 = 7, factor = 2"))
    m = marks_of(rt)
    check("fermata inside a rit.: the rit. goes on after it (a continuation, not a new rit.)",
          [x[:2] for x in m] == [("metro", 0), ("rit", 4), ("fermata", 6), ("rit", 7)] and m[-1][3] is True
          and abs(qpm(rt, 12) - 60) < 1e-6 and 60 < qpm(rt, 9) < qpm(rt, 7.01), (m, qpm(rt, 9)))

    # from the score: right-click a note > Tempo > rit. (asks the tempo it reaches), drawn as "rit."
    # with dashes; click + Delete takes it away; Fermata draws the fermata over the note
    s = Session(SETUP)
    h = s.heads()
    s.click(h[4])
    s.click(h[7], cap=1 | 8)                                  # notes 5-8 (bar 2)
    menu = rclick(s, s.heads()[4], 0)
    s.lua.execute('MOCK.user_input = "80"')
    rclick(s, s.heads()[4], menu_id(menu, "Tempo", "rit. (gradually slower)..."))
    drawn = texts(s)
    rit = [o for o in drawn if o["s"] == "rit."]
    dashes = [o for o in to_py(s.mock.ops) or [] if o["op"] == "rect" and o["h"] <= 2 and 3 <= o["w"] <= 8
              and rit and o["x"] > rit[0]["x"] and abs(o["y"] - rit[0]["y"]) < 30]
    check("note menu, rit. to 80 over bar 2: the tempo map ramps 120 -> 80 from QN 4 to 8, 'rit.' and dashes drawn",
          abs(s.lua.eval('require("score_reads").qpm_at(8)') - 80) < 1e-6 and abs(s.lua.eval('require("score_reads").qpm_at(4)') - 120) < 0.01
          and len(rit) == 1 and len(dashes) >= 3, (s.lua.eval('require("score_reads").qpm_at(8)'), len(rit), len(dashes)))
    s.click((rit[0]["x"] + 6, rit[0]["y"] + 10))
    s.keys(DELETE)
    check("click 'rit.' + Delete: gone from the score and the tempo map",
          not [o for o in texts(s) if o["s"] == "rit."] and abs(s.lua.eval('require("score_reads").qpm_at(6)') - 120) < 1e-6,
          s.lua.eval('require("score_reads").qpm_at(6)'))
    # an 8va line over the selected notes (F29): written an octave lower (each head 3.5 spaces down,
    # the others where they were), "8va" drawn, the line kept with the track, the MIDI as it was;
    # None takes it away
    o = Session(SETUP)
    before = o.heads()
    o.click(before[0]); o.click(before[3], cap=1 | 8)           # notes 1-4 (bar 1)
    menu = rclick(o, o.heads()[0], 0)
    rclick(o, o.heads()[0], menu_id(menu, "8va / 8vb", "8va (written an octave lower)"))
    after = o.heads()
    down = [round(a[1] - b[1], 1) for a, b in zip(after, before)]
    has_8va = [t["s"] for t in texts(o) if t["s"] == "8va"]
    kept = o.kept_ottavas()
    pitches = [n[2] for n in sorted(to_py(o.notes()))]
    menu = rclick(o, o.heads()[0], 0)
    rclick(o, o.heads()[0], menu_id(menu, "8va / 8vb", "None (remove the line)"))
    back = [round(a[1] - b[1], 1) for a, b in zip(o.heads(), before)]
    check("8va over notes 1-4: written an octave lower (3.5 spaces down), the others as they were, '8va' drawn, kept, "
          "the MIDI unchanged; None: back (F29)",
          max(down[:4]) - min(down[:4]) <= 1 and min(down[:4]) > 0 and down[4:] == [0.0] * 4 and has_8va and kept == "0:4:1;"
          and pitches == [72, 74, 76, 77, 79, 81, 83, 84] and back == [0.0] * 8, (down, has_8va, kept, pitches, back))

    # lyrics (F27): Ctrl+L on note 1, "Hel" - "lo" Space "world" Esc: kept with the track (a hyphen
    # after Hel), drawn under the staff, centred under their notes, the hyphen between Hel and lo;
    # one undo point; Backspace on an empty syllable steps back
    y = Session(SETUP)
    yh = y.heads()
    y.click(yh[0])
    y.keys(12)                                                # Ctrl+L
    y.keys(*[ord(ch) for ch in "Hel-lo world"])
    y.keys(27)
    kept = y.lua.eval('MOCK.tracks[1].ext["P_EXT:ScoreEditor.lyrics"]') or ""
    drawn = {t["s"]: t for t in texts(y) if t["s"] in ("Hel", "lo", "world")}
    ops = frame_ops_e(y)
    hyph = [o for o in ops if o["op"] == "rect" and o["h"] <= 2 and 3 <= o["w"] <= 12 and "Hel" in drawn and "lo" in drawn
            and drawn["Hel"]["x"] < o["x"] < drawn["lo"]["x"] and abs(o["y"] - drawn["lo"]["y"]) < 30]
    undo = (to_py(y.mock.undo) or [])[-1:]
    under = all(t["y"] > yh[0][1] + 20 for t in drawn.values())
    centred = "lo" in drawn and abs(drawn["lo"]["x"] - (yh[1][0] - 12)) < 20
    check("lyrics: Ctrl+L, Hel-lo world, Esc: kept (a hyphen after Hel), drawn under the staff under their notes, the "
          "hyphen between Hel and lo, one undo point (F27)",
          kept == "0\t-\tHel\n1\t\tlo\n2\t\tworld\n" and len(drawn) == 3 and under and centred and hyph
          and undo == ["Score Editor: lyrics"], (repr(kept), sorted(drawn), under, centred, len(hyph), undo))

    # a tempo on a dotted-note beat (F52): bar 2's menu > Tempo at bar 2..., q. = 60 in 4/4: the tempo
    # map at 90 quarters, the beat kept with the project, drawn "q. = 60"; h. = 30: still 90 quarters,
    # drawn h. = 30 (the marking last drawn: bar 2's)
    def metro(sess):
        tt = texts(sess)
        glyphs = [o["s"] for o in tt if o.get("face") == "Leland" and o["s"] in {METRO_Q, METRO_H, METRO_DOT}
                  and o["x"] > SCORE_LEFT + 60]
        tails = [o["s"] for o in tt if o.get("face") == "Arial" and o["s"] in ("= 60", "= 30") and o["x"] > SCORE_LEFT + 60]
        return glyphs, tails
    t = Session(SETUP)
    th = t.heads()
    staff_pt = ((th[4][0] + th[5][0]) / 2, th[4][1] + 6)        # bar 2, on the staff between its notes
    menu = rclick(t, staff_pt, 0)
    item = menu_number_of(menu, "Tempo at bar 2")
    t.lua.execute('MOCK.user_input = "q.|60"')
    rclick(t, staff_pt, item or 0)
    dotted = (t.lua.eval('require("score_reads").qpm_at(4.5)'), t.lua.eval('MOCK.projext["ScoreEditor/tempo_beats"]'), metro(t))
    t.lua.execute('MOCK.user_input = "h.|30"')
    rclick(t, staff_pt, item or 0)
    half = (t.lua.eval('require("score_reads").qpm_at(4.5)'), t.lua.eval('MOCK.projext["ScoreEditor/tempo_beats"]'), metro(t))
    check("Tempo at bar 2: q. = 60 in 4/4 (90 quarters, the beat kept, drawn q. = 60); then h. = 30 (drawn h. = 30) (F52)",
          item and abs(dotted[0] - 90) < 1e-6 and (dotted[1] or "").startswith("4.000000:1.5")
          and dotted[2][0][-2:] == [METRO_Q, METRO_DOT] and dotted[2][1][-1:] == ["= 60"]
          and abs(half[0] - 90) < 1e-6 and (half[1] or "").startswith("4.000000:3.0")
          and half[2][0][-2:] == [METRO_H, METRO_DOT] and half[2][1][-1:] == ["= 30"],
          (item, dotted, half))

    s.front()                                                         # (after t's)
    s.click(s.heads()[7])
    menu = rclick(s, s.heads()[7], 0)
    rclick(s, s.heads()[7], menu_id(menu, "Tempo", "Fermata (held twice as long)"))
    ferm = [o for o in texts(s) if o["face"] == "Leland" and o["s"] == FERMATA_ABOVE]
    check("note menu, fermata on the last note: drawn over it, the note held twice as long",
          len(ferm) == 1 and abs(s.lua.eval("reaper.TimeMap2_QNToTime(0, 8) - reaper.TimeMap2_QNToTime(0, 7)") - 1.0) < 1e-6,
          (len(ferm), s.lua.eval("reaper.TimeMap2_QNToTime(0, 8) - reaper.TimeMap2_QNToTime(0, 7)")))

    # recorded rubato: the melody of bars 1-2 played in free time on a spare track (slowing from
    # 120 to 85); bars 1-2 selected, its item selected in REAPER, Tempo > Rubato from a recorded take:
    # the bars' tempo follows it, 120 again after them; drawn "rubato (as played)"; Delete: back
    def rec_qpm(beat): return 120 - 40 * beat / 8
    t, times = 0.0, []
    for b in range(8):
        times.append(t)
        t += 60 / rec_qpm(b)
    played = ", ".join("{%d, %d, %d, false}" % (round(tt * 1920), round(tt * 1920) + 900, p)
                       for tt, p in zip(times, (72, 74, 76, 77, 79, 81, 83, 84)))
    REC = SETUP.replace('MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 8, notes = notes, ccs = {} } } } }, { 1 })',
                        'MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 8, notes = notes, ccs = {} } } },\n'
                        '             { name = "Take", items = { { pos = 0, len = 8, notes = { ' + played + ' }, ccs = {} } } } }, {})')
    assert REC != SETUP
    s = Session(REC)
    s.lua.execute("MOCK.selected_items = { MOCK.tracks[2].items[1] }")
    h = s.heads()
    fl = h[0][1]                                             # the flute's first note, C5, on its staff (above the take's)
    fh = sorted([p for p in h if abs(p[1] - fl) < 35], key=lambda p: p[0])
    s.click(((fh[0][0] + fh[1][0]) / 2, fl))                 # bar 1 of the flute
    s.click(((fh[4][0] + fh[5][0]) / 2, fl), cap=1 | 8)      # to bar 2
    spot = ((fh[1][0] + fh[2][0]) / 2, fl)
    menu = rclick(s, spot, 0)
    rclick(s, spot, menu_id(menu, "Tempo (rit., accel., a tempo...)", "Rubato from a recorded take (its item selected in REAPER)"))
    q = lambda x: s.lua.eval(f'require("score_reads").qpm_at({x})')
    check("rubato from a recorded take: the bars follow it (about 120 at the start, about 85 at the end), 120 after them",
          abs(q(0.5) - 120) < 120 * 0.08 and abs(q(7.5) - 85) < 85 * 0.08 and abs(q(8.5) - 120) < 1e-6, (q(0.5), q(7.5), q(8.5)))
    drawn = [o["s"] for o in texts(s)]
    check("drawn as 'rubato (as played)', with no q = marks inside", "rubato (as played)" in drawn and drawn.count("=") <= 1,
          [d for d in drawn if d in ("rubato (as played)", "=")])
    lab = [o for o in texts(s) if o["s"] == "rubato (as played)"][0]
    s.click((lab["x"] + 6, lab["y"] + 10))
    s.keys(DELETE)
    check("click it + Delete: the tempo map it replaced is back (120 all through)",
          abs(q(3.5) - 120) < 1e-6 and abs(q(7.5) - 120) < 1e-6 and "rubato (as played)" not in [o["s"] for o in texts(s)], (q(3.5), q(7.5)))

    # when it can't be done, a message box says why and how it goes: nothing selected in REAPER,
    # several items, or a part of the score selected by mistake (its notes don't fit the bars':
    # no made-up tempo)
    said = """(function() for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i)
      if not n then break end
      if n == "st" then return v.said and v.said.text end end end)()"""

    def rubato_cmd(sess):                                    # (a box, or the banner: PV.say)
        sess.lua.execute("MOCK.message = nil; " + said.replace('if n == "st" then return v.said and v.said.text end',
                                                               'if n == "PV" then v.said_answer(false) end'))
        hh = sess.heads()
        y0 = hh[0][1]
        row = sorted([p for p in hh if abs(p[1] - y0) < 35], key=lambda p: p[0])
        sess.click(((row[0][0] + row[1][0]) / 2, y0))
        sess.click(((row[4][0] + row[5][0]) / 2, y0), cap=1 | 8)
        at = ((row[1][0] + row[2][0]) / 2, y0)
        m = rclick(sess, at, 0)
        rclick(sess, at, menu_id(m, "Tempo (rit., accel., a tempo...)", "Rubato from a recorded take (its item selected in REAPER)"))
        return sess.lua.eval("MOCK.message") or sess.lua.eval(said) or ""

    s = Session(REC)
    msg = rubato_cmd(s)
    check("rubato with nothing selected in REAPER: says so, and how it goes",
          msg.startswith("No item is selected in REAPER.") and "Record yourself playing these bars" in msg
          and "disarm the track you recorded on" in msg, msg[:120])
    s.lua.execute("MOCK.selected_items = { MOCK.tracks[2].items[1], MOCK.tracks[1].items[1] }")
    msg = rubato_cmd(s)
    check("...several items selected: select only the recorded one", msg.startswith("Several items are selected"), msg[:80])

    BLACK = """
local Q = 960
local fl, bs = {}, {}
for i, p in ipairs({ 72, 74, 76, 77, 79, 81, 83, 84 }) do fl[#fl + 1] = { (i - 1) * Q, i * Q, p, false } end
for i, p in ipairs({ 37, 39, 42, 44, 46, 37, 39, 42 }) do bs[#bs + 1] = { (i - 1) * Q, i * Q, p, false } end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 8, notes = fl, ccs = {} } } },
             { name = "Bassoon", items = { { pos = 0, len = 8, notes = bs, ccs = {} } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    s = Session(BLACK)
    s.lua.execute("MOCK.selected_items = { MOCK.tracks[2].items[1] }")      # the bassoon's part, not a recording
    msg = rubato_cmd(s)
    q = lambda x: s.lua.eval(f'require("score_reads").qpm_at({x})')
    check("...a part of the score selected by mistake: none of its notes fit, it says so, the tempo stays",
          msg.startswith("None of the 8 notes of the item selected in REAPER (on Bassoon) fit these bars' notes.")
          and abs(q(3.5) - 120) < 1e-6, (msg[:140], q(3.5)))

    # live rubato: bars 1-2 selected, Tempo > Record rubato, the melody played on the keyboard in
    # free time (slowing from 120 to 85; REAPER stopped, the MIDI input timed to the sample): the
    # bars follow it, done by itself a moment after their last note; the flute's track armed and
    # monitored meanwhile (to hear it), then as before. Esc: nothing changes.
    def record_cmd(sess):
        hh = sess.heads()
        y0 = hh[0][1]
        row = sorted([p for p in hh if abs(p[1] - y0) < 35], key=lambda p: p[0])
        sess.click(((row[0][0] + row[1][0]) / 2, y0))
        sess.click(((row[4][0] + row[5][0]) / 2, y0), cap=1 | 8)
        at = ((row[1][0] + row[2][0]) / 2, y0)
        m = rclick(sess, at, 0)
        rclick(sess, at, menu_id(m, "Tempo (rit., accel., a tempo...)", "Record rubato (play these bars on your keyboard)"))

    def banner(sess):
        return [o["s"] for o in texts(sess) if o["s"].startswith("\u25cf Record rubato")]

    def press(sess, label):                                  # a banner button
        b = [o for o in texts(sess) if o["s"] == label]
        assert b, (label, [o["s"] for o in texts(sess)][-12:])
        sess.click((b[0]["x"] + 4, b[0]["y"] + 6))

    def play_live(sess, pitches, gaps):
        t = sess.lua.eval("reaper.time_precise()") + 0.4
        for pch, gap in zip(pitches, gaps):
            while sess.lua.eval("reaper.time_precise()") < t:
                sess.frame()
            sess.lua.execute(f"MOCK.play({pch}, {t:.6f})")
            t += gap

    s = Session(SETUP)
    record_cmd(s)
    armed = s.lua.eval("MOCK.tracks[1].I_RECARM"), s.lua.eval("MOCK.tracks[1].I_RECMON")
    labels = [o["s"] for o in texts(s)]
    check("Record rubato: a banner says to play (Retry, Done, Cancel), the flute's track armed and monitored to hear it",
          banner(s) and all(b in labels for b in ("Retry", "Done (Enter)", "Cancel (Esc)")) and armed == (1, 1), (banner(s), armed))
    gaps = [60 / rec_qpm(b) for b in range(8)]
    play_live(s, (72, 74, 76, 77, 79, 81, 83, 84), gaps)
    s.idle(3)
    following = banner(s)
    s.idle(int(2.5 / 0.03))                                  # a moment after the last note
    q = lambda x: s.lua.eval(f'require("score_reads").qpm_at({x})')
    check("...the banner follows the playing (8 notes, bar 2)", following and "8 notes, at bar 2" in following[0], following)
    check("...done by itself after the bars' last note: they follow the playing (about 120, then about 85), 120 after",
          abs(q(0.5) - 120) < 120 * 0.08 and abs(q(7.5) - 85) < 85 * 0.08 and abs(q(8.5) - 120) < 1e-6 and not banner(s),
          (q(0.5), q(7.5), q(8.5), banner(s)))
    check("...the flute's track as before (not armed, not monitoring)",
          (s.lua.eval("MOCK.tracks[1].I_RECARM"), s.lua.eval("MOCK.tracks[1].I_RECMON")) == (0, 0),
          (s.lua.eval("MOCK.tracks[1].I_RECARM"), s.lua.eval("MOCK.tracks[1].I_RECMON")))
    result = [o["s"] for o in texts(s) if o["s"].startswith("Rubato from your playing")]
    labels = [o["s"] for o in texts(s)]
    check("...the result stays up, to listen to: Keep or Retry",
          result and result[0].startswith("Rubato from your playing: 8 of 8 notes placed.") and "Keep" in labels and "Retry" in labels,
          (result, labels[-6:]))
    press(s, "Retry")                                        # not like it: the tempo it replaced back, play again
    back = (q(0.5), q(7.5))
    check("...Retry: the tempo it replaced is back (120), and it listens again", back == (120.0, 120.0) and banner(s), (back, banner(s)))
    play_live(s, (72, 74, 76, 77, 79, 81, 83, 84), [1.0] * 8)  # (now at 60 all through)
    s.idle(int(2.5 / 0.03))
    check("...played again at 60: the bars at 60 now", abs(q(1.5) - 60) < 3 and abs(q(6.5) - 60) < 3, (q(1.5), q(6.5)))
    press(s, "Keep")
    check("...Keep: the result banner goes, the tempo stays",
          not [o for o in texts(s) if o["s"].startswith("Rubato from your playing")] and abs(q(3.5) - 60) < 3, q(3.5))

    s = Session(SETUP)
    s.lua.execute("MOCK.tracks[1].I_RECARM = 1")             # (armed before: left so, it would play a second early)
    record_cmd(s)
    play_live(s, (72, 74), [0.5, 0.5])
    press(s, "Retry")                                        # a slip: the bars over
    check("Retry while playing: the bars start over (no notes yet)", banner(s) and "play the selected bars" in banner(s)[0], banner(s))
    play_live(s, (72, 74, 76, 77, 79, 81, 83, 84), [0.5] * 8)
    s.idle(int(2.5 / 0.03))
    q = lambda x: s.lua.eval(f'require("score_reads").qpm_at({x})')
    check("...then played through: only the second go counts (120), and the track ends unarmed although it was armed",
          abs(q(1.5) - 120) < 4 and s.lua.eval("MOCK.tracks[1].I_RECARM") == 0, (q(1.5), s.lua.eval("MOCK.tracks[1].I_RECARM")))

    s = Session(SETUP)
    record_cmd(s)
    play_live(s, (72, 74, 76), [0.6, 0.6, 0.6])
    s.keys(27)                                               # Esc
    q = lambda x: s.lua.eval(f'require("score_reads").qpm_at({x})')
    check("Record rubato, Esc: cancelled, the tempo as it was, the track put back",
          abs(q(1.5) - 120) < 1e-6 and not banner(s) and s.lua.eval("MOCK.tracks[1].I_RECARM") == 0, (q(1.5), banner(s)))

    s = Session(SETUP)
    record_cmd(s)
    play_live(s, (72, 74, 76, 77), [0.5, 0.7, 0.9, 1.1])
    s.keys(13)                                               # Enter before the end: done with what was played
    q = lambda x: s.lua.eval(f'require("score_reads").qpm_at({x})')
    check("Record rubato, Enter after half the bars: their tempo follows what was played (slower and slower)",
          q(0.5) > q(2.5) and not banner(s), (q(0.5), q(2.5)))

    # a slur clicked on its curve is selected (drawn in blue), Delete removes it: its CC19 region
    # goes, the slur after it stays; a click on the staff under a slur still selects the bar
    def slur_point(sess, xa, xb):
        sess.idle()
        sess.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
        mid = (xa + xb) / 2
        tris = [o["pts"] for o in to_py(sess.mock.ops) or [] if o["op"] == "tri"
                and min(o["pts"][0], o["pts"][2]) <= mid <= max(o["pts"][0], o["pts"][2])]
        t = min(tris, key=lambda q: q[1])                    # (above the notes)
        return mid, (t[1] + t[3]) / 2

    s = Session(SETUP)
    s.click(s.heads()[0]); s.click(s.heads()[1], cap=1 | 8); s.keys(ord("s"))       # slur notes 1-2
    s.click(s.heads()[2]); s.click(s.heads()[3], cap=1 | 8); s.keys(ord("s"))       # and notes 3-4
    h = s.heads()                                                     # (the slurs moved the staff down)
    s.click((h[0][0], h[0][1] + 120))                                 # (deselect)
    s.click(((h[0][0] + h[1][0]) / 2, h[0][1]))                      # under the first slur, on the staff
    check("a click on the staff under a slur still selects the bar", len(boxes(s)) == 1, len(boxes(s)))
    s.click((h[0][0], h[0][1] + 120))
    s.click(slur_point(s, h[0][0], h[1][0]))
    s.idle()
    s.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
    blue = [o for o in to_py(s.mock.ops) or [] if o["op"] == "line" and [round(v, 2) for v in o["c"][:3]] == SEL]
    check("a click on a slur's curve selects it (drawn over in the selection colour)", len(blue) > 8, len(blue))
    s.keys(DELETE)
    check("...Delete: it's gone (its CC19 region), the slur after it stays",
          slur_regions(s) == [[1901, 3839]] and (to_py(s.mock.undo) or [])[-1:] == ["Score Editor: remove slur"],
          (slur_regions(s), (to_py(s.mock.undo) or [])[-1:]))

    # a selected slur shows its four control points; dragging one reshapes it (an end pin takes its
    # handle along; Shift moves a quarter as far), kept with the track, undoable; right-click: Reset
    # shape. The slur is a band thinning out to a fine point at both ends.
    def pins(sess):
        sess.idle()
        sess.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
        ops = to_py(sess.mock.ops) or []
        handles = sorted((o["x"], o["y"]) for o in ops if o["op"] == "circle" and o["f"] == 1 and o["c"][:3] == [1, 1, 1])
        ends = sorted((o["x"] + o["w"] // 2, o["y"] + o["h"] // 2) for o in ops if o["op"] == "rect" and o["f"] == 1
                      and o["w"] == 9 and o["h"] == 9 and [round(v, 2) for v in o["c"][:3]] == SEL)
        return ends, handles, ops

    def shape(sess):
        return (sess.lua.eval("MOCK.tracks[1].ext['P_EXT:ScoreEditor.slurs']") or "").split(":", 1)[-1]

    s = Session(SETUP)
    s.click(s.heads()[0]); s.click(s.heads()[2], cap=1 | 8); s.keys(ord("s"))       # a slur over notes 1-3
    h = s.heads()
    s.click((h[0][0], h[0][1] + 120))
    s.click(slur_point(s, h[0][0], h[2][0]))
    ends, handles, ops = pins(s)
    check("a selected slur shows its four control points (two ends, two handles)", len(ends) == 2 and len(handles) == 2,
          (ends, handles))
    quads = sorted((o["pts"] for o in ops if o["op"] == "tri" and [round(v, 2) for v in o["c"][:3]] == SEL), key=lambda q: q[0])
    widths = [((q[0] - q[6]) ** 2 + (q[1] - q[7]) ** 2) ** 0.5 for q in quads]          # (at each quad's start)
    end_w = ((quads[-1][2] - quads[-1][4]) ** 2 + (quads[-1][3] - quads[-1][5]) ** 2) ** 0.5 if quads else None
    check("the slur thins out to a fine point at its ends",
          len(widths) > 10 and widths[0] < 0.3 * max(widths) and end_w < 0.3 * max(widths),
          (len(widths), widths[0], max(widths) if widths else None, end_w))
    if len(handles) == 2 and len(ends) == 2:
        hx, hy = handles[0]
        ink = lambda ops: [o for o in ops if o["op"] == "tri" and [round(v, 2) for v in o["c"][:3]] != SEL]
        still = len(ink(pins(s)[2]))
        mid = s.drag((hx, hy), (hx, hy - 18), record=True)              # its first handle 2 spaces up
        check("while a slur's pin is dragged, the slur isn't drawn where it was too (only the moving one)",
              still > 10 and len(ink(mid)) < still - 10, (still, len(ink(mid))))
        e2, h2, _ = pins(s)
        check("dragging a handle reshapes the slur (kept with the track, undoable)",
              shape(s) == "0,0,0,-2,0,0,0,0" and (to_py(s.mock.undo) or [])[-1:] == ["Score Editor: reshape slur"]
              and h2 and abs(h2[0][1] - (hy - 18)) <= 1.5,
              (shape(s), (to_py(s.mock.undo) or [])[-1:], h2))
        ex, ey = e2[1]
        s.drag((ex, ey), (ex + 36, ey), cap=1 | 8)                      # its end, with Shift: a quarter of 4 spaces
        check("an end pin takes its handle along; Shift moves it a quarter as far",
              shape(s) == "0,0,0,-2,1,0,1,0", shape(s))
        s.lua.execute("MOCK.menu_choice = 1")
        s.click(pins(s)[0][0], cap=2)                                   # right-click a pin: Reset shape
        check("right-click on the slur: Reset shape (its own curve again)",
              shape(s) == "" and "Reset shape|Delete slur" in (s.mock.last_menu or "")
              and (to_py(s.mock.undo) or [])[-1:] == ["Score Editor: reset slur shape"],
              (shape(s), s.mock.last_menu, (to_py(s.mock.undo) or [])[-1:]))
        # the frame where the mouse is let go draws the slur where it was dropped, not where it was
        accent = lambda ops: sorted(round(v) for o in ops if o["op"] == "tri" and [round(c, 2) for c in o["c"][:3]] == SEL
                                    for v in o["pts"][1::2])
        h2x, h2y = pins(s)[1][1]
        s.frame(f"gfx.mouse_x, gfx.mouse_y = {h2x:.2f}, {h2y:.2f}; gfx.mouse_cap = 1")
        for k in range(1, 5):
            s.frame(f"gfx.mouse_x, gfx.mouse_y = {h2x:.2f}, {h2y - 4.5 * k:.2f}")   # 2 spaces up
        s.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.mouse_cap = 0")
        at_release = accent(to_py(s.mock.ops) or [])
        s.idle()
        after = accent(pins(s)[2])
        check("letting go of a slur's pin: the slur stays where it was dropped (no flash of the old shape)",
              at_release and after and min(at_release) == min(after), (at_release[:3], after[:3]))
        # X on the selected slur: to the other side of its notes (kept with the track); X again: back
        heads_y = sum(y for _, y in s.heads()[:3]) / 3
        side = lambda ys: (sum(ys) / len(ys)) - heads_y if ys else None
        before = side(accent(pins(s)[2]))
        s.keys(ord("x"))
        flipped = side(accent(pins(s)[2]))
        flips = s.lua.eval("MOCK.tracks[1].ext['P_EXT:ScoreEditor.slurs_flip']")
        s.keys(ord("x"))
        back = side(accent(pins(s)[2]))
        check("X on a selected slur: to the other side of its notes, one undo step; X again: back",
              before and flipped and before * flipped < 0 and back * before > 0 and flips == "0"
              and "Score Editor: flip slur" in (to_py(s.mock.undo) or []), (before, flipped, back, flips))

    # the score's key (no staff setting its own): detected from the notes until the first edit, which
    # keeps it with the project; entering notes never changes it after that
    s = Session(SETUP)
    h = s.heads()
    s.click(h[-1])
    up = 30064
    s.keys(ord("n"))
    for letter, sharp in (("f", 1), ("c", 1), ("f", 1), ("c", 1), ("f", 1), ("d", 0), ("a", 0), ("f", 1)):
        s.keys(ord(letter))
        if sharp: s.keys(up, cap=8)                                    # Shift+Up: a semitone up (F#, C#)
    kept = s.lua.eval('MOCK.projext["ScoreEditor/score_key"]')
    check("note input: the score's key kept as it was (C major) after F#s and C#s that would read as D major",
          kept == "0,0", kept)
    sharp = s.lua.eval('require("score_glyphs").str("sharp")')
    s = Session(SETUP + '\nMOCK.projext["ScoreEditor/score_key"] = "2,0"')
    hx = s.heads()[0][0]
    s.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
    key_sharps = [o for o in to_py(s.mock.ops) or [] if o["op"] == "text" and o["s"] == sharp and SCORE_LEFT < o["x"] < hx - 10]
    check("...a kept key is the one shown, whatever the notes (D major: two sharps)", len(key_sharps) == 2, len(key_sharps))

    # Up / Down: a step of the key (E5 -> F5 in C major, -> F#5 in D major); Shift: a semitone
    s = Session(SETUP)
    s.click(s.heads()[2]); s.keys(UP)
    up_c = [n[2] for n in to_py(s.notes()) if n[0] == 1920]
    s.keys(UP, cap=8)
    up_semi = [n[2] for n in to_py(s.notes()) if n[0] == 1920]
    s.keys(1685026670)                                               # Down: a step of the key again
    down = [n[2] for n in to_py(s.notes()) if n[0] == 1920]
    s = Session(SETUP + '\nMOCK.projext["ScoreEditor/score_key"] = "2,0"')
    s.click(s.heads()[2]); s.keys(UP)
    up_d = [n[2] for n in to_py(s.notes()) if n[0] == 1920]
    check("Up: a step of the key (E5 -> F5 in C, -> F#5 in D); Shift+Up: a semitone (F5 -> F#5); Down: a step (F#5 -> E5)",
          (up_c, up_semi, down, up_d) == ([77], [78], [76], [78]), (up_c, up_semi, down, up_d))

    # a rest clicked is selected; Delete: the notes after it in its bar move back by its length (its
    # bar ends with that much rest instead), their CCs with them; the next bar stays
    GAP = """
local Q = 960
local notes = { { 0, Q, 72, false }, { 2 * Q, 3 * Q, 76, false }, { 3 * Q, 4 * Q, 77, false },
                { 4 * Q, 5 * Q, 79, false }, { 5 * Q, 6 * Q, 81, false } }
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 8, notes = notes, ccs = { {1919, 15, 3, 0}, {2879, 15, 0, 0} } } } } }, { 1 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    s = Session(GAP)
    rest_glyph = s.lua.eval('require("score_glyphs").str("restQuarter")')
    s.idle(); s.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
    rests = [o for o in to_py(s.mock.ops) or [] if o["op"] == "text" and o["s"] == rest_glyph and o["x"] > SCORE_LEFT]
    if rests:
        r = rests[0]
        s.click((r["x"] + 3, r["y"] + _music_ascent * r["size"] - 0.1 * r["size"]))
        s.keys(DELETE)
    notes = sorted((n[0], n[2]) for n in to_py(s.notes()))
    check("a rest clicked + Delete: the notes after it in its bar move back a quarter, the next bar where it was",
          bool(rests) and notes == [(0, 72), (960, 76), (1920, 77), (3840, 79), (4800, 81)]
          and (to_py(s.mock.undo) or [])[-1:] == ["Score Editor: delete rest"], (len(rests), notes, (to_py(s.mock.undo) or [])[-1:]))
    check("...their CCs with them (the staccato on E5)", sorted((c[0], c[2]) for c in s.ccs(15)) == [(959, 3), (1919, 0)], s.ccs(15))

    # Alt+Right / Left: the selected bars wider / narrower (Shift: finer), their note spacing with
    # them, kept with the project; right-click a bar > Bar width > As the score spaces it: reset
    RIGHT, LEFT = 1919379572, 1818584692
    s = Session(SETUP)
    h = s.heads()
    gap0 = h[1][0] - h[0][0]
    s.click(((h[0][0] + h[1][0]) / 2, h[0][1]))                        # bar 1
    s.keys(RIGHT, cap=16)
    s.keys(RIGHT, cap=16)
    h2 = s.heads()
    widths = s.lua.eval('MOCK.projext["ScoreEditor/bar_widths"]')
    check("Alt+Right twice on bar 1: 1.21 times as wide, its notes spaced out with it",
          widths == "0:1.21" and h2[1][0] - h2[0][0] > gap0 * 1.15, (widths, gap0, h2[1][0] - h2[0][0]))
    s.keys(LEFT, cap=16 | 8)                                          # Shift+Alt+Left: finer
    check("...Shift+Alt+Left: 2 % narrower", s.lua.eval('MOCK.projext["ScoreEditor/bar_widths"]') == "0:1.186",
          s.lua.eval('MOCK.projext["ScoreEditor/bar_widths"]'))
    spot = ((h2[0][0] + h2[1][0]) / 2, h2[0][1] + 4)                  # on the staff between notes 1 and 2
    s.lua.execute("MOCK.menu_choice = 0")
    s.click(spot, cap=2)                                              # right-click the bar: its menu
    reset = menu_id(s.mock.last_menu or "", "Bar width", "As the score spaces it")
    s.lua.execute(f"MOCK.menu_choice = {reset or 0}")
    s.click(spot, cap=2)
    check("...right-click > Bar width > As the score spaces it: as before",
          reset is not None and (s.lua.eval('MOCK.projext["ScoreEditor/bar_widths"]') or "") == "",
          (reset, s.lua.eval('MOCK.projext["ScoreEditor/bar_widths"]')))

    # spacing between notes by hand is gone (208): space saved with a project before isn't read;
    # Alt+Right / Left on a selected note (no bar selected) does nothing (no space before it, and
    # not the edit cursor's bar wider); a note's menu has no Note spacing; a note dragged sideways
    # stays where it is, its pitch too (the radial menu's groups: tests/test_radial.py)
    s = Session(SETUP + 'MOCK.ext["ScoreEditor/radial_menu"] = "0"\n')   # (right-click: the regular menu)
    h = s.heads()
    old = Session(SETUP + 'MOCK.projext["ScoreEditor/note_space"] = "1:0.5;2:2"\n').heads()
    same = lambda a, b: len(a) == len(b) == 8 and all(abs(q[0] - p[0]) < 0.01 for p, q in zip(a, b))   # (8 notes, in place)
    check("space before notes saved with a project before: not read, the notes where the score puts them",
          same(h, old),
          [round(b[0] - a[0], 2) for a, b in zip(h, old)])
    s.front()
    s.click(h[1])
    s.keys(RIGHT, cap=16)
    s.keys(LEFT, cap=16 | 8)
    h2 = s.heads()
    check("Alt+Right / Shift+Alt+Left on a selected note: nothing moves, no space or bar width kept",
          same(h, h2)
          and (s.lua.eval('MOCK.projext["ScoreEditor/note_space"]') or "") == ""
          and (s.lua.eval('MOCK.projext["ScoreEditor/bar_widths"]') or "") == "",
          ([round(b[0] - a[0], 2) for a, b in zip(h, h2)], s.lua.eval('MOCK.projext["ScoreEditor/bar_widths"]')))
    s.lua.execute("MOCK.menu_choice = 0")
    s.click(h2[1], cap=2)
    menu = s.mock.last_menu or ""
    check("...a note's menu: no Note spacing", "Articulation" in menu and "Note spacing" not in menu
          and "space before" not in menu, menu[:200])
    s.click((h[0][0], h[0][1] + 120))                                 # (deselect)
    pitches = sorted(n[2] for n in to_py(s.notes()))
    s.drag(h[2], (h[2][0] + 18, h[2][1] + 1))                         # note 3 dragged 2 spaces right
    hd = s.heads()
    check("a note dragged sideways: nothing moves, no pitch changed, no space kept",
          same(h, hd) and sorted(n[2] for n in to_py(s.notes())) == pitches
          and (s.lua.eval('MOCK.projext["ScoreEditor/note_space"]') or "") == "",
          [round(b[0] - a[0], 1) for a, b in zip(h, hd)])
    s.drag(h[2], (h[2][0] + 18, h[2][1] - 5))                         # (and up half a space: a step higher, as before)
    check("...dragged up as well: its pitch a step higher (E5 to F5)",
          sorted(n[2] for n in to_py(s.notes())) == sorted(pitches[:2] + [77] + pitches[3:]),
          sorted(n[2] for n in to_py(s.notes())))

    # Ctrl+Shift+B: an empty bar after the selected bar (REAPER's Insert empty space at time
    # selection over that bar's length, from its end: everything after moves a bar later); the time
    # selection is put back, one undo step, the new bar selected. No bar selected: the edit cursor's.
    s = Session(SETUP)
    h = s.heads()
    s.lua.execute("MOCK.loop = { 9, 11 }")
    s.click(((h[0][0] + h[1][0]) / 2, h[0][1]))                        # bar 1
    s.keys(2, cap=4 | 8)
    cmd = (to_py(s.mock.commands) or [{}])[-1]
    check("Ctrl+Shift+B: a bar's length of empty space inserted at the end of the selected bar (bar 1: 2 s to 4 s)",
          (cmd.get("cmd"), round(cmd.get("s", -1), 6), round(cmd.get("e", -1), 6)) == (40200, 2.0, 4.0)
          and to_py(s.mock.loop) == [9, 11] and (to_py(s.mock.undo) or [])[-1:] == ["Score Editor: insert bar"],
          (cmd, to_py(s.mock.loop), (to_py(s.mock.undo) or [])[-1:]))
    s.keys(2, cap=4 | 8)
    cmd = (to_py(s.mock.commands) or [{}])[-1]
    check("...again: the new bar was selected, so the next one goes after it (4 s to 6 s)",
          (cmd.get("cmd"), round(cmd.get("s", -1), 6), round(cmd.get("e", -1), 6)) == (40200, 4.0, 6.0), cmd)
    # the music ending with the selected bar (one bar of notes, its item ending at the bar line): the
    # item is made a bar longer, so the new bar is the instrument's
    ONE_BAR = """
local notes = {}
for i = 0, 3 do notes[#notes + 1] = { i * 960, (i + 1) * 960, 72 + i, false } end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 2, notes = notes, ccs = {} } } } }, { 1 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    def bar_count(sess):                       # (bar numbers are shown from bar 2)
        sess.idle()
        sess.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
        nums = [int(o["s"]) for o in to_py(sess.mock.ops) or [] if o["op"] == "text" and o["s"].isdigit()
                and o.get("face") == "Arial" and o["x"] > SCORE_LEFT and o["y"] > TOOLBAR]
        return max(nums + [1])

    s = Session(ONE_BAR)
    before = bar_count(s)
    h = s.heads()
    s.click(((h[0][0] + h[1][0]) / 2, h[0][1]))
    s.keys(2, cap=4 | 8)
    check("one bar of music: shown as that one bar (the score ends with the music)", before == 1, before)
    check("...at the end of the music: its item made a bar longer (0-2 s to 0-4 s), the new bar in the score (2 bars)",
          s.lua.eval("MOCK.tracks[1].items[1].len") == 4 and bar_count(s) == 2,
          (s.lua.eval("MOCK.tracks[1].items[1].len"), bar_count(s)))
    s = Session(ONE_BAR)                                              # note input past the end of the music
    h = s.heads()
    s.click(h[-1])
    s.keys(ord("n"), ord("c"), ord("d"), ord("e"), ord("f"))
    starts = sorted(n[0] for n in to_py(s.notes()))
    check("note input past the end: its notes in a new bar, the item made longer, the score with them (2 bars)",
          starts[4:] == [3840, 4800, 5760, 6720] and s.lua.eval("MOCK.tracks[1].items[1].len") >= 4 and bar_count(s) == 2,
          (starts, s.lua.eval("MOCK.tracks[1].items[1].len"), bar_count(s)))
    s = Session(SETUP + "\nMOCK.cursor = 2.5")
    s.keys(2, cap=4 | 8)
    cmd = (to_py(s.mock.commands) or [{}])[-1]
    check("...with no bar selected: after the edit cursor's bar (bar 2: 4 s to 6 s)",
          (cmd.get("cmd"), round(cmd.get("s", -1), 6), round(cmd.get("e", -1), 6)) == (40200, 4.0, 6.0), cmd)

    # page mode: the score on A4 pages, each line drawn into its own image; a click on a note of
    # the second line selects that note; Staff ... mm sets the staff size (lines broken again);
    # Page turns it off
    PAGED = """
local notes = {}
for i = 0, 95 do notes[#notes + 1] = { i * 960, (i + 1) * 960, 60 + (i * 3) % 14, false } end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 48, notes = notes, ccs = {} } } } }, {})
MOCK.ext["ScoreEditor/page"] = "1"; MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    def page_view(sess):
        # (the native view's drawing: each head's line by the pages)
        ops = frame_ops_e(sess)
        hs = sess.heads()
        ln = to_py(sess.lua.eval("(function() return { " + ", ".join(f"MOCK.system_at({x:.3f}, {y:.3f})" for x, y in hs) + " } end)()")) or []
        return sorted([(x, y, l) for (x, y), l in zip(hs, ln)], key=lambda h: (h[2], h[0])), ops

    def toolbar_label(ops, prefix):
        b = [o for o in ops if o["op"] == "text" and o["y"] < TOOLBAR and o["s"].startswith(prefix)]
        return (b[0]["x"] + 10, b[0]["y"] + 7) if b else None

    s = Session(PAGED)
    heads, ops = page_view(s)
    lines = sorted({h[2] for h in heads})
    check("page mode: the score in lines on pages (each line its own image)", len(lines) >= 2, (len(lines), len(heads)))
    line_blits = [o for o in ops if o["op"] == "blit" and 900 <= o["src"] <= 999]
    if len(lines) >= 2:
        first2 = [h for h in heads if h[2] == lines[1]][0]
        k = len([h for h in heads if h[2] == lines[0]])               # (its note: after the first line's)
        s.click(first2[:2])
        sel = [i for i, n in enumerate(to_py(s.notes())) if n[3]]
        check("page mode: a click on the first note of the second line selects it", sel == [k], (sel, k))
    s.lua.execute('MOCK.user_input = "5|0|3"')
    s.click(toolbar_label(ops, "Page setup"))
    heads5, ops5 = page_view(s)
    lines5 = sorted({h[2] for h in heads5})
    check("Page setup: a staff size of 5 mm, more bars to a line (fewer lines in view, more notes on the first)",
          s.lua.eval('MOCK.ext["ScoreEditor/staff_mm"]') == "5" and toolbar_label(ops5, "Page setup") is not None
          and len([h for h in heads5 if h[2] == lines5[0]]) > len([h for h in heads if h[2] == lines[0]]),
          (s.lua.eval('MOCK.ext["ScoreEditor/staff_mm"]'), len(lines5)))
    # page mode keeps the view: entering a note on a line in view, or playing a line in view, scrolls nothing
    def page_top(sess):
        _, o = page_view(sess)
        p = [r for r in o if r["op"] == "rect" and r["f"] == 1 and r["c"][:3] == [1, 1, 1] and r["h"] > 300 and r["x"] > 10]
        return round(p[0]["y"]) if p else None
    s2 = Session(PAGED)
    for _ in range(6): s2.frame("gfx.mouse_x, gfx.mouse_y = 600, 464; gfx.mouse_wheel = -120")
    top0 = page_top(s2)
    heads2, _ = page_view(s2)
    mid = min(heads2, key=lambda hh: abs(hh[1] - 300))              # a note in the middle of the view
    s2.click(mid[:2]); s2.keys(ord("n"), ord("c"), 27)
    top1 = page_top(s2)
    s2.lua.execute("MOCK.playing = true; MOCK.play_pos = 0.5")
    s2.idle(3); top2 = page_top(s2)
    s2.lua.execute("MOCK.playing = false")
    check("page mode: a note entered on a line in view, then playback, leave the scroll where it was (no jump to the top)",
          top0 is not None and top0 < 50 and top1 == top0, (top0, top1))
    check("...playback jumps only to bring the played line into view", top2 is not None and top2 > top0, (top0, top2))

    # the pages side by side; a page in view top to bottom: the wheel scrolls sideways; playback on a
    # page off to the right brings it into view
    WIDE = PAGED.replace("for i = 0, 95 do", "for i = 0, 399 do").replace("len = 48", "len = 200") + \
        '\nMOCK.ext["ScoreEditor/space"] = "4"; gfx.w, gfx.h = 1100, 900'
    def pages_at(sess):
        _, o = page_view(sess)
        return sorted((round(r["x"]), round(r["y"])) for r in o if r["op"] == "rect" and r["f"] == 1
                      and r["c"][:3] == [1, 1, 1] and r["h"] > 300 and r["x"] > 10)
    s3 = Session(WIDE)
    p0 = pages_at(s3)
    check("page mode: the pages side by side (one row, same top)",
          len(p0) >= 2 and len({y for _, y in p0}) == 1 and p0[1][0] > p0[0][0], p0)
    for _ in range(4): s3.frame("gfx.mouse_x, gfx.mouse_y = 600, 464; gfx.mouse_wheel = -120")
    p1 = pages_at(s3)
    check("...a page in view top to bottom: the wheel scrolls the row sideways (the last page drawn further left, same top)",
          p1 and len(p0) >= 2 and p1[-1][1] == p0[-1][1]                  # (pages a fixed step apart:
          and (p0[0][0] - p1[0][0]) % (p0[1][0] - p0[0][0]) != 0, (p0, p1))  #  the row moved, not by whole pages)
    # instrument names: in full before the lines of the first page, abbreviated on the next pages
    # (their column narrower: the staves start further left)
    s4 = Session(WIDE)                                                # (not scrolled: pages 1 and 2 in view)
    s4.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                   'if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end')
    _, o3 = page_view(s4)
    # (each line by its number, at its band's left)
    blit_x = {i + 1: x for i, x in enumerate(to_py(s4.lua.eval(
        "(function() local o = {} for i, sy in ipairs(MOCK.ST.pages.systems) do o[i] = (require('score_where').system_rect(sy)) end return o end)()")) or [])}
    named = []
    for o in o3:
        if o["op"] == "text" and o["s"] in ("Flute", "Fl."):
            ln = s4.lua.eval(f'MOCK.system_at({o["x"]:.3f}, {o["y"] + o["size"] / 2:.3f})')
            if ln in blit_x: named.append((blit_x[ln], o["s"], o["x"]))
    named.sort()
    pages_x = [x for x, _ in pages_at(s4)]
    on_page = lambda x: sum(1 for px in pages_x if px <= x)
    full = [n for n in named if n[1] == "Flute"]
    short = [n for n in named if n[1] == "Fl."]
    # breaks set by hand: a faint mark at the end of each line ending at one (a return arrow, a page),
    # in the editor (over the lines, not in their images: not exported); a click selects it, Delete
    # takes the break away (one undo point), the other kept
    # (the marks drawn: the Lua view's drawing; the break taken away: on the core's pages, the formatting
    # tools the core's alone since docs/HOSTS.md phase 6 step 23)
    def break_lines(sess):
        sess.idle()
        sess.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
        ops = to_py(sess.mock.ops) or []
        faint = [o for o in ops if o["op"] == "line" and [round(v, 2) for v in o["c"]] == [0.45, 0.45, 0.45, 0.45]]
        return faint, [o for o in faint if 900 <= (o.get("dest") or -1) <= 999]
    bs = Session(PAGED + 'MOCK.projext["ScoreEditor/breaks"] = "1:line 3:page"\n')
    faint, in_images = break_lines(bs)
    bs = Session(PAGED + 'MOCK.projext["ScoreEditor/breaks"] = "1:line 3:page"\nMOCK.native_view()\n')
    bs.idle()
    bs.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                   'if n == "PV" then MOCK.PV = v elseif n == "st" then MOCK.ST = v end end')
    marks0 = to_py(bs.lua.eval('require("score_where").breaks()'))
    bs.click((marks0[0]["x"], marks0[0]["y"]))
    sel = bs.lua.eval("MOCK.ST.sel_break")
    bs.keys(DELETE)
    left = bs.lua.eval('MOCK.projext["ScoreEditor/breaks"]')
    undo = (to_py(bs.mock.undo) or [])[-1:]
    bs.idle()
    marks1 = to_py(bs.lua.eval('require("score_where").breaks()'))
    faint1 = break_lines(bs)[0]
    check("page mode: breaks set by hand marked faintly at their lines' ends (not in the lines' images: not exported); "
          "the line break's clicked: selected, Delete removes it (one undo point), the page break kept",
          len(faint) == 11 and not in_images and [[b["bar"], b["kind"]] for b in marks0] == [[1, "line"], [3, "page"]] and sel == 1 and left == "3:page"
          and undo == ["Score Editor: remove line break"] and [b["kind"] for b in marks1] == ["page"] and len(faint1) == 7,   # (each once, on its own line: an arrow's 4 strokes, a page's 7)
          (len(faint), len(in_images), sel, left, undo, marks0, marks1, len(faint1)))
    check("page mode: the instrument's name in full on the first page's lines, abbreviated on the next pages",
          full and short and all(on_page(n[0]) == 1 for n in full) and all(on_page(n[0]) >= 2 for n in short),
          (pages_x, [(on_page(n[0]), n[1]) for n in named][:8]))
    s5 = Session(WIDE + '\nMOCK.tracks[1].ext["P_EXT:ScoreEditor.abbr"] = "Flt"\n')       # (Score > Instrument setup's)
    _, o5 = page_view(s5)
    texts5 = [o["s"] for o in o5 if o["op"] == "text"]
    check("...an abbreviation set for the instrument is the one used after the first page",
          "Flt" in texts5 and "Fl." not in texts5 and "Flute" in texts5, sorted(set(t for t in texts5 if t.startswith("Fl"))))
    heads3, _ = page_view(s4)
    starts = {}
    for hx, hy, img in heads3: starts[img] = min(starts.get(img, 1e9), hx - blit_x[img])
    first_img = min(blit_x, key=lambda k: blit_x[k])
    later = [k for k in blit_x if on_page(blit_x[k]) >= 2]
    check("...the abbreviated lines' notes start further left in their line (a narrower names column)",
          later and all(starts[k] < starts[first_img] for k in later if k in starts), (starts, first_img, later))
    s3.lua.execute("MOCK.playing = true; MOCK.play_pos = 190")
    s3.idle(20)                                              # (following waits a moment after the wheel)
    p2 = pages_at(s3)
    s3.lua.execute("MOCK.playing = false")
    check("...playback near the end brings its page into view (scrolled right)", p2 and p2[-1][0] < p1[-1][0],
          (p1, p2))

    # where one slur ends and the next begins, the first one's last note plays as written:
    # Sample's own break (played into the next slur's first note, Sample sounds the
    # two together, the first held on over the next); before a note not slurred, 20 ms short (as
    # written, Sample joins that note to it); slurs and joins of older versions re-timed so
    # at the next edit of their notes
    def ends(sess):
        return [n[1] for n in sorted(to_py(sess.notes()))]

    def written(sess):
        return [(n["s"], n["e"] - n["s"], n["d"]) for n in to_py(sess.lua.eval(
            '(function() local o = {} for _, n in ipairs((require("score_reads").notes(0, MOCK.tracks[1]))) do '
            'o[#o + 1] = { s = n.s, e = n.e, d = n.diff or false } end return o end)()')) or []]

    s = Session(SETUP)
    s.click(s.heads()[0]); s.click(s.heads()[1], cap=1 | 8); s.keys(ord("s"))       # slur notes 1-2
    s.click(s.heads()[2]); s.click(s.heads()[3], cap=1 | 8); s.keys(ord("s"))       # and notes 3-4
    check("two slurs side by side: inside each, a note plays 20 ms (38 ticks) into the next (Sample joins "
          "overlapping notes evenly); the first's last note ends where the next one's first starts (played into it, "
          "Sample sounds the two together); the second's last 20 ms short (the note after it isn't slurred); written as before",
          ends(s)[:4] == [998, 1920, 2918, 3802] and written(s)[:4] == [(i * 960, 960, False) for i in range(4)],
          (ends(s)[:4], written(s)[:4]))
    s.click(s.heads()[2]); s.click(s.heads()[3], cap=1 | 8); s.keys(ord("s"))       # the second slur off again
    check("...the next slur taken away: the first still on through its last note, that note 20 ms short now",
          ends(s)[1] == 1882 and slur_regions(s) == [[0, 1900]],
          (ends(s)[:2], slur_regions(s)))
    s.frame(score_button(s) + "MOCK.menu_choice = 0; " + menu_cap(s)); s.frame("gfx.mouse_cap = 0"); s.idle()
    score_menu = s.mock.last_menu or ""
    check("...no Break between slurs in the Score menu (Sample's own break)",
          "Push to MIDI" in score_menu and "Break between slurs" not in score_menu, score_menu[:120])

    s = Session(SETUP)
    s.click(s.heads()[0]); s.click(s.heads()[3], cap=1 | 8); s.keys(ord("s"))       # one slur over notes 1-4
    check("a slur over 4 notes: each plays 20 ms into the next, the last 20 ms short", ends(s)[:4] == [998, 1958, 2918, 3802], ends(s)[:4])
    s.click(s.heads()[1]); s.keys(30064, cap=8)                                       # note 2 up a semitone (an edit inside it)
    check("...an edit inside the slur keeps it timed so", ends(s)[:4] == [998, 1958, 2918, 3802], ends(s)[:4])

    # slurred 8ths, then staccato chords (Flute 1, bars 68-, of a score at 160): the last 8th as
    # written, Sample took the first chord as slurred into and held its top note on (offline:
    # tests/legato/slur_staccato.py in the bridge); 20 ms short, it doesn't. The slur taken away,
    # the 8th as written again
    EIGHTHS = """
local Q = 960
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 8, notes = {
  { 0, Q / 2, 72, false }, { Q / 2, Q, 76, false }, { Q, 3 * Q / 2, 79, false }, { 3 * Q / 2, 2 * Q, 77, false },
  { 2 * Q, 3 * Q, 81, false }, { 2 * Q, 3 * Q, 86, false }, { 3 * Q, 4 * Q, 81, false }, { 3 * Q, 4 * Q, 86, false } },
  ccs = { {1919, 15, 3, 0}, {3839, 15, 0, 0} } } } } }, { 1 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    s = Session(EIGHTHS)
    first_head = min(s.heads())
    s.click(first_head)
    s.click(sorted(s.heads())[3], cap=1 | 8); s.keys(ord("s")); s.keys(27)          # slur the 8ths
    got = sorted(tuple(n[:3]) for n in to_py(s.notes()))
    check("slurred 8ths, then a staccato chord: the last 8th 20 ms short, written as before; the chords as they were",
          [n[1] for n in got[:4]] == [509, 989, 1469, 1882] and written(s)[3] == (1440, 480, False)
          and [n[:2] for n in got[4:]] == [(1920, 2880)] * 2 + [(2880, 3840)] * 2, (got, written(s)[:4]))
    s.click(first_head); s.click(sorted(s.heads())[3], cap=1 | 8); s.keys(ord("s"))  # the slur off again
    check("...the slur taken away: the 8ths as written again", [n[1] for n in sorted(to_py(s.notes()))[:4]] == [480, 960, 1440, 1920],
          sorted(to_py(s.notes()))[:4])

    s = Session(SETUP)
    s.click(s.heads()[2]); s.click(s.heads()[3], cap=1 | 8); s.keys(ord("s"))       # notes 3-4 first
    s.click(s.heads()[0]); s.click(s.heads()[1], cap=1 | 8); s.keys(ord("s"))       # then 1-2, right before it
    check("a slur added right before another: two slurs, the first's last note as written", slur_regions(s) == [[0, 1900], [1901, 3839]] and ends(s)[1] == 1920,
          (slur_regions(s), ends(s)[:2]))

    OLD = SETUP.replace("notes = notes, ccs = {}", "notes = notes, ccs = { {1, 19, 1, 0}, {1919, 19, 0, 0}, {1921, 19, 1, 0}, {3839, 19, 0, 0} }")
    assert OLD != SETUP
    OLD += ('MOCK.tracks[1].items[1].notes[2][2] = 1939\n'                           # (note 2 joined 10 ms into note 3)
            'MOCK.tracks[1].items[1].take.ext = { ["P_EXT:ScoreEditor.written"] = "960:74:960:979" }\n')
    s = Session(OLD)                                                                  # slurs written by older versions
    s.click(s.heads()[3]); s.keys(UP)                                                 # an edit: note 4 up
    check("slurs and a join written by older versions (on a tick after their first note; the last note played into "
          "the next slur): re-timed at the next edit, that note as written",
          slur_regions(s) == [[0, 1900], [1901, 3839]] and ends(s)[1] == 1920 and written(s)[1] == (960, 960, False),
          (slur_regions(s), ends(s)[:2], written(s)[:2]))

    # a note written or clicked is heard: sent to the track (REAPER's virtual keyboard) for its
    # value at the tempo there, after the states in force there; the track armed and monitoring
    # all MIDI input meanwhile, then as it was; a new note stops the one sounding; not while playing
    def stuffed(sess):
        return [(x[1], x[2], x[3], x[4], round(x["at"], 2)) for x in to_py(sess.lua.eval("MOCK.stuffed")) or []]

    def notes_on(sess):
        return [(x[2], x[4]) for x in stuffed(sess) if x[1] == 0x90]

    s = Session(SETUP)
    s.click(s.heads()[2])                                    # E5, a quarter
    on = notes_on(s)
    ccs = [x[2] for x in stuffed(s) if x[1] == 0xB0]
    armed = (s.lua.eval("MOCK.tracks[1].I_RECARM"), s.lua.eval("MOCK.tracks[1].I_RECMON"), s.lua.eval("MOCK.tracks[1].I_RECINPUT"))
    check("clicking a note plays it: its state CCs (articulations, technique, mute, slur off, dynamic) then the note,"
          " the track armed and monitoring all MIDI inputs meanwhile",
          [p for p, _ in on] == [76] and sorted(ccs) == sorted([15, 16, 18, 19, 20, 24, 25, 102, 11]) and armed == (1, 1, 4096 + 63 * 32),
          (on, ccs, armed))
    t_on = on[0][1]
    s.idle(int(0.9 / 0.03))
    offs = [(x[2], x[4]) for x in stuffed(s) if x[1] == 0x80]
    check("...for its value (a quarter at 120: 0.5 s), then the track as it was",
          offs and offs[0][0] == 76 and abs(offs[0][1] - t_on - 0.5) < 0.07
          and (s.lua.eval("MOCK.tracks[1].I_RECARM"), s.lua.eval("MOCK.tracks[1].I_RECMON"), s.lua.eval("MOCK.tracks[1].I_RECINPUT")) == (0, 0, 0),
          (offs, s.lua.eval("MOCK.tracks[1].I_RECARM")))

    s = Session(SETUP)
    s.click(s.heads()[4])                                    # G5
    s.keys(ord("5"), cap=16)                                 # Alt+5: quarter notes
    s.keys(ord("n"), ord("c"))                               # note input: C6 after it
    seq = [(x[1], x[2]) for x in stuffed(s) if x[1] in (0x90, 0x80)]
    check("a note written in note input is heard; it stops the clicked one still sounding",
          seq[:3] == [(0x90, 79), (0x80, 79), (0x90, 84)], seq)
    s.keys(27)

    s = Session(SETUP)
    s.click(s.heads()[0])                                    # C5
    s.idle(int(0.9 / 0.03))
    s.keys(ord("3"))                                         # a third above: E5
    check("an interval added: the chord is heard (C5 and E5 together)",
          sorted(p for p, _ in notes_on(s)[1:]) == [72, 76], notes_on(s))

    s = Session(SETUP)
    s.click(s.heads()[0])                                    # C5: heard
    s.idle(int(0.9 / 0.03))
    s.keys(UP)                                               # a step: D5
    s.keys(UP, cap=8)                                        # a semitone: Eb5
    s.keys(UP, cap=4)                                        # an octave: Eb6
    check("a note transposed is heard at its new pitch, each time (F50)", [p for p, _ in notes_on(s)] == [72, 74, 75, 87], notes_on(s))

    s = Session(SETUP)
    s.lua.execute("MOCK.playing = true")
    s.click(s.heads()[2])
    check("...not while REAPER plays (the track isn't armed then)",
          not notes_on(s) and not s.lua.eval("MOCK.tracks[1].I_RECARM"), (notes_on(s), s.lua.eval("MOCK.tracks[1].I_RECARM")))

    # no undo point keeps a track armed for a note heard: an edit made while one sounds (the next
    # note typed, a transposition) is stored with the track as it was, so Ctrl+Z / Ctrl+Y later
    # don't arm it again for good (B25); the note heard goes on, the track armed again meanwhile
    def rec(sess, track=1):
        return tuple(sess.lua.eval(f"MOCK.tracks[{track}].{k}") or 0 for k in ("I_RECARM", "I_RECMON", "I_RECINPUT"))

    s = Session(SETUP)
    s.click(s.heads()[4])                                    # G5: heard, the track armed
    s.keys(ord("5"), cap=16)                                 # Alt+5: quarter notes
    s.keys(ord("n"), ord("c"), ord("d"))                     # note input: C6, D6 (each one an undo point while armed)
    during = rec(s)
    kept = s.lua.eval("""(function() local n, armed = #MOCK.undo_states, 0
        for _, v in pairs(MOCK.undo_states) do for _, x in pairs(v or {}) do if x.I_RECARM ~= 0 then armed = armed + 1 end end end
        return { n, armed } end)()""")
    kept = (kept[1], kept[2])
    s.idle(int(1.2 / 0.03))
    after = rec(s)
    s.keys(26)                                               # Ctrl+Z: D6 undone
    undone = rec(s)
    s.keys(26)                                               # and C6
    undone2 = rec(s)
    s.keys(25)                                               # Ctrl+Y: redone
    redone = rec(s)
    check("notes typed while one is heard: armed meanwhile, as it was after; Ctrl+Z, Ctrl+Z, Ctrl+Y later leave it unarmed (B25)",
          during == (1, 1, 4096 + 63 * 32) and after == undone == undone2 == redone == (0, 0, 0),
          (during, after, undone, undone2, redone))
    check("...no undo point kept the track armed (points, armed in them)", kept[0] >= 2 and kept[1] == 0, kept)
    s.keys(27)

    s = Session(SETUP)
    s.click(s.heads()[2])                                    # E5: heard
    s.keys(UP); s.keys(UP)                                   # transposed twice while it sounds
    s.idle(int(1.2 / 0.03))
    s.keys(26)                                               # Ctrl+Z: back to the first transposition
    check("a note transposed while heard: Ctrl+Z later leaves its track unarmed (B25)", rec(s) == (0, 0, 0), rec(s))

    s = Session(TWO)
    h = s.heads()                                            # (flute above oboe at each x)
    s.click(h[0])                                            # the flute's C5: heard
    s.click(h[3])                                            # the oboe's G4: heard too (the flute's stopped)
    both = (rec(s, 1), rec(s, 2))
    s.keys(UP); s.keys(UP)
    s.idle(int(1.2 / 0.03))
    after = (rec(s, 1), rec(s, 2))
    s.keys(26)
    check("two tracks heard, an edit meanwhile: both armed then, both as they were after and after Ctrl+Z",
          both == ((1, 1, 6112), (1, 1, 6112)) and after == ((0, 0, 0), (0, 0, 0)) and (rec(s, 1), rec(s, 2)) == ((0, 0, 0), (0, 0, 0)),
          (both, after, (rec(s, 1), rec(s, 2))))

    s = Session(SETUP)
    s.lua.execute("MOCK.tracks[1].I_RECARM, MOCK.tracks[1].I_RECMON, MOCK.tracks[1].I_RECINPUT = 1, 2, 5")   # (armed by the user)
    s.click(s.heads()[2])
    s.keys(UP); s.keys(UP)
    s.idle(int(1.2 / 0.03))
    s.keys(26)
    check("...a track the user armed: its own arm, monitoring and input kept by the undo points and after",
          rec(s) == (1, 2, 5), rec(s))

    # a note clicked is heard however its track was left: one disarmed while the last note sounds
    # (Ctrl+Z of an edit that kept the tracks' settings, unarmed as B25 has them; its arm button)
    # is armed again by the next note clicked, which reaches it
    s = Session(SETUP)
    h = s.heads()
    s.click(h[2])                                            # E5: heard
    s.lua.execute("MOCK.tracks[1].I_RECARM = 0; MOCK.stuffed = {}")   # disarmed meanwhile
    s.click(h[5])                                            # A5, while E5 still sounds
    s.idle(3)
    on = [(x[3], list(x.get("to") or [])) for x in to_py(s.lua.eval("MOCK.stuffed")) or [] if x[2] == 0x90]
    check("a note clicked while its track was disarmed meanwhile (the last one still sounding): armed again, the note reaches it",
          on == [(81, [1])], on)

    # a note clicked, then Record rubato at once: the playing is heard all through (the note's
    # end doesn't put the track back meanwhile), and the track is as it was after
    s = Session(SETUP)
    s.click(s.heads()[2])                                    # E5: heard, the track armed
    record_cmd(s)
    s.idle(int(1.2 / 0.03))                                  # (past the clicked note's end)
    during = rec(s)
    s.keys(27)                                               # Esc: cancelled
    check("a note clicked then Record rubato at once: the track armed and monitoring all through, as it was after",
          during == (1, 1, 4096 + 63 * 32) and rec(s) == (0, 0, 0), (during, rec(s)))

    s = Session(SETUP)
    s.click(s.heads()[2])                                    # E5: heard
    s.lua.execute("MOCK.atexit()")                           # the script closed meanwhile
    check("the script closed while a note is heard: the note stopped, its track as it was",
          (0x80, 76) in [(x[1], x[2]) for x in stuffed(s)] and rec(s) == (0, 0, 0), (stuffed(s)[-1:], rec(s)))

    # a longer value for a note at the end of its item: the item made longer (to the end of that
    # bar), so the note plays and shows its new value (it was cut at the item's end, seemingly
    # unchanged); into the next item on the track it can't: it says so, the next item untouched
    def shown_lens(sess, track=1):
        return [(n["s"], n["e"] - n["s"]) for n in to_py(sess.lua.eval(
            f'(function() local o = {{}} for _, n in ipairs((require("score_reads").notes(0, MOCK.tracks[{track}]))) do '
            f'o[#o + 1] = {{ s = n.s, e = n.e }} end return o end)()')) or []]

    END = SETUP.replace("items = { { pos = 0, len = 8, notes = notes", "items = { { pos = 0, len = 4, loop = 1, notes = notes")
    assert END != SETUP
    s = Session(END)
    s.click(s.heads()[7])                                    # C6, the last note, at the item's end
    s.keys(ord("6"), cap=16)                                 # Alt+6: a half
    check("a half for the last note of an item: shown and played as a half (the item made longer, to the bar's end, unlooped)",
          shown_lens(s)[-1] == (6720, 1920) and abs(s.lua.eval("MOCK.tracks[1].items[1].len") - 6.0) < 1e-6
          and s.lua.eval("MOCK.tracks[1].items[1].loop") == 0,
          (shown_lens(s)[-1], s.lua.eval("MOCK.tracks[1].items[1].len"), s.lua.eval("MOCK.tracks[1].items[1].loop")))
    s.keys(46)                                               # . : dotted
    check("...dotted: a dotted half", shown_lens(s)[-1] == (6720, 2880), shown_lens(s)[-1])

    # a longer value takes over the notes after it (F54): of two quarters, the first dotted puts the
    # second on the off-beat, an 8th; the first made a half removes it; the notes after stay
    def firsts(sess):
        return [(n["s"], n["e"] - n["s"]) for n in to_py(sess.lua.eval(
            '(function() local o = {} for _, n in ipairs((require("score_reads").notes(0, MOCK.tracks[1]))) do '
            'o[#o + 1] = { s = n.s, e = n.e } end return o end)()')) or []][:4]
    s = Session(SETUP)
    s.click(s.heads()[0])
    s.keys(46)                                               # . : the first a dotted quarter
    dotted = firsts(s)
    midi_dotted = [tuple(n[:3]) for n in sorted(to_py(s.notes()))][:3]
    s.keys(ord("6"), cap=16)                                 # Alt+6: a half
    half = firsts(s)
    check("a dotted quarter takes over the next quarter's first half (an 8th on the off-beat); a half, all of it (F54)",
          dotted == [(0, 1440), (1440, 480), (1920, 960), (2880, 960)] and midi_dotted == [(0, 1440, 72), (1440, 1920, 74), (1920, 2880, 76)]
          and half == [(0, 1920), (1920, 960), (2880, 960), (3840, 960)], (dotted, midi_dotted, half))

    # Esc also clears the dotted / tuplet choice (F53): with nothing selected, in note input or not
    def value_next(sess):                                    # (the next note's: its ticks, dots, tuplet)
        sess.idle()
        sess.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "st" then MOCK.ST = v end end')
        return tuple(int(sess.lua.eval(f"MOCK.ST.{k} or 0")) for k in ("dur", "dots", "tuplet"))
    s = Session(SETUP)
    s.click(pal(1, 2, 1))                                    # a quarter: note input
    s.click(pal(1, 5, 1)); s.click(pal(1, 5, 2))             # dot, triplet
    chosen = value_next(s)
    s.keys(27)                                               # Esc: note input ends
    after_input = value_next(s)
    s.keys(46); s.click(pal(1, 5, 2))                        # . and triplet again, not in note input
    again = value_next(s)
    s.keys(27)
    check("Esc clears the dotted / tuplet choice, in note input (which it ends) and out of it (F53)",
          chosen == again == (960, 1, 3) and after_input == value_next(s) == (960, 0, 0), (chosen, after_input, again, value_next(s)))
    s = Session(SETUP)
    s.click(pal(1, 2, 1)); s.click(pal(1, 7, 1))
    check("dedicated double-dot palette button selects a double-dotted value for note input",
          value_next(s) == (960, 2, 0), value_next(s))

    TWOI = """
local Q = 960
local a, b = {}, {}
for i, p in ipairs({ 72, 74, 76, 77 }) do a[#a + 1] = { (i - 1) * Q, i * Q, p, false } end
for i, p in ipairs({ 79, 81, 83, 84 }) do b[#b + 1] = { (i - 1) * Q, i * Q, p, false } end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 2, notes = a, ccs = {} }, { pos = 2, len = 2, notes = b, ccs = {} } } } }, { 1 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    s = Session(TWOI)
    s.click(s.heads()[3])                                    # F5, the first item's last note
    s.keys(ord("6"), cap=16)
    said = [o["s"] for o in texts(s) if "runs into the next item" in o["s"]]
    check("...the first of two items side by side: it can't reach into the next one, and says so (the next item as it was)",
          said and abs(s.lua.eval("MOCK.tracks[1].items[1].len") - 2.0) < 1e-6 and s.lua.eval("MOCK.tracks[1].items[2].pos") == 2,
          (said, s.lua.eval("MOCK.tracks[1].items[1].len")))

    # . on a selected note cycles its own value from plain to dotted, double-dotted, then plain again
    HALF = SETUP.replace("for i, p in ipairs({ 72, 74, 76, 77, 79, 81, 83, 84 }) do notes[#notes + 1] = { (i - 1) * Q, i * Q, p, false } end",
                         "notes = { { 0, Q, 72, false }, { Q, 3 * Q, 74, false }, { 4 * Q, 5 * Q, 76, false } }")
    assert HALF != SETUP
    s = Session(HALF)
    s.click(s.heads()[0]); s.keys(ord("5"), cap=16)          # (quarters chosen, on C5)
    s.click(s.heads()[1]); s.keys(46)                        # . on the half (D5)
    a = [x for x in shown_lens(s) if x[0] == 960]
    s.keys(46)                                               # . again: double-dotted
    b = [x for x in shown_lens(s) if x[0] == 960]
    s.keys(46)                                               # . again: back to undotted
    c = [x for x in shown_lens(s) if x[0] == 960]
    check(". cycles a selected half through dotted, double-dotted and undotted values",
          a == [(960, 2880)] and b == [(960, 3360)] and c == [(960, 1920)], (a, b, c))
    s = Session(SETUP)
    s.click(s.heads()[0]); s.click(pal(1, 7, 1))            # dedicated double-dot palette button
    double_dotted = shown_lens(s)[0]
    s.click(pal(1, 5, 1))                                  # dedicated single-dot button
    dotted = shown_lens(s)[0]
    s.click(pal(1, 5, 1))                                  # single-dot button remains single-dot
    still_dotted = shown_lens(s)[0]
    check("dedicated palette buttons set exactly one or two dots on selected notes",
          double_dotted == (0, 1680) and dotted == still_dotted == (0, 1440),
          (double_dotted, dotted, still_dotted))
    s = Session(SETUP)
    s.click(s.heads()[0]); s.keys(46); s.keys(46)            # double-dot a quarter within its bar
    score_dots = [o for o in frame_ops_e(s) if o["op"] == "text" and o["face"] == "Leland"
                  and o["s"] == AUG_DOT and o["x"] > SCORE_LEFT]
    check("a double-dotted quarter is engraved with two dots", len(score_dots) == 2,
          [(o["x"], o["y"]) for o in score_dots])

    # an edit's undo point keeps the tracks, items and project data, not every plug-in's state
    # (with -1, REAPER stores them all at each edit: slow with many sample-based instruments)
    s = Session(SETUP)
    s.click(s.heads()[0]); s.keys(ord("6"), cap=16)          # a value
    s.keys(UP)                                               # a transposition
    s.keys(ord("s"))                                         # a slur
    flags = to_py(s.lua.eval("MOCK.undo_flags")) or []
    check("edits' undo points leave the plug-ins' states out (no -1, no FX flag)",
          len(flags) >= 3 and all(f is not None and f != -1 and f & 2 == 0 for f in flags), flags)

    # Sample's late instruments (its struck and plucked ones, ~30 ms behind what it reports):
    # the tracks feeding one play their items that much earlier (track media playback offset); a
    # keyboard's hand without Sample Player takes the other hand's instrument; a track with
    # an offset of its own, or a sustained instrument (on time), is left alone; no Score menu switch
    NPS = CROSS + """
local ctrl = function(inst) return { { ident = "JS: Sample/Sample Player.jsfx", params = { [0] = inst } } } end
MOCK.tracks[2].fx = ctrl(65); MOCK.tracks[2].ext["P_EXT:ScoreEditor.midi_profile"] = "Sample"; MOCK.tracks[3].ext["P_EXT:ScoreEditor.midi_profile"] = "Sample"   -- R.H.: the piano (L.H. has none: it goes to R.H.)
local function add(t) t.index = #MOCK.tracks + 1; t.guid = "{guid-" .. t.index .. "}"; t.ext = { ["P_EXT:ScoreEditor.midi_profile"] = "Sample" }; t.I_FOLDERDEPTH = 0
  for _, it in ipairs(t.items) do it.track = t; it.take = { item = it } end
  table.insert(MOCK.tracks, t) end
add({ name = "Flute", fx = ctrl(1), items = { { pos = 0, len = 8, notes = { { 0, 960, 72, false } }, ccs = {} } } })
add({ name = "Harp", fx = ctrl(65), D_PLAY_OFFSET = -0.005, I_PLAY_OFFSET_FLAG = 0,   -- (an offset of its own)
      items = { { pos = 0, len = 8, notes = { { 0, 960, 60, false } }, ccs = {} } } })
add({ name = "Synth", fx = {}, items = { { pos = 0, len = 8, notes = { { 0, 960, 60, false } }, ccs = {} } } })
"""
    s = Session(NPS)
    s.idle(3)
    late = 0.028          # (Sample.json's 65)

    def offs():
        return [(s.lua.eval(f"MOCK.tracks[{i}].D_PLAY_OFFSET") or 0, s.lua.eval(f"MOCK.tracks[{i}].I_PLAY_OFFSET_FLAG") or 0)
                for i in (2, 3, 4, 5, 6)]
    o = offs()
    check("Sample's piano (R.H., and L.H. through it) plays its items earlier by how late it is; the flute, a track with"
          " its own offset and a track without Sample stay as they were",
          late and late > 0.01 and o == [(-late, 0), (-late, 0), (0, 0), (-0.005, 0), (0, 0)], (late, o))
    s.frame(score_button(s) + "MOCK.menu_choice = 0; " + menu_cap(s)); s.frame("gfx.mouse_cap = 0"); s.idle()
    check("...no Sample timing switch in the Score menu (always on)",
          "Sample timing" not in (s.mock.last_menu or ""), (s.mock.last_menu or "")[:120])

    # slow frames logged (ScoreEditor/perf_log): a frame of 50 ms or more is written to the ReaScript console with its
    # parts (to find what makes an edit slow in a given project); nothing while it's off
    BIG = """
local Q, tracks = 960, {}
for t = 1, 8 do
  local notes = {}
  for i = 0, 8 * 4 * 12 - 1 do notes[#notes + 1] = { i * Q // 2, (i + 1) * Q // 2, 60 + (t * 3 + i) % 20, false } end
  tracks[#tracks + 1] = { name = "Track " .. t, items = { { pos = 0, len = 200, notes = notes, ccs = {} } } }
end
MOCK.setup(tracks, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    s = Session(BIG)
    s.click(s.heads()[2]); s.keys(ord("6"), cap=16)
    quiet = s.lua.eval("MOCK.console") or ""
    s = Session(BIG + 'MOCK.ext["ScoreEditor/perf_log"] = "1"')
    s.lua.execute("""assert(reaper.ScoreCore_App(string.format('{"op":"log","on":true,"least":0,"id":%d}', require("score.editor").id())))""")   # (every frame)
    s.click(s.heads()[2]); s.keys(ord("3"), cap=16)        # (a 16th: shorter, no note after it taken over)
    s.idle(35)
    log = s.lua.eval("MOCK.console") or ""
    lines = [l for l in log.splitlines() if "an action took" in l]
    check("Log slow frames: an edit is listed with its parts (the edit, its MIDI written back with it, the rebuild's"
          " model and layout); off: nothing",
          not quiet and lines and any("edit: value" in l and "core: rebuild" in l and "core: layout" in l for l in lines),
          (quiet[:80], lines[-2:]))

    # rebuilt only where needed: a click on a note colours it where it's drawn, nothing read again;
    # an edit reads its own track's MIDI again, not the others'
    s = Session(BIG)
    s.lua.execute("MOCK.count_reads()")
    h = s.heads()
    s.lua.execute("MOCK.count_reads()")
    s.click(h[2])
    clicked, sh = to_py(s.lua.eval("MOCK.reads")) or [], sel_heads(s)
    s.lua.execute("MOCK.count_reads()")
    s.keys(ord("6"), cap=16)                                 # Alt+6: a half note
    edited_reads = to_py(s.lua.eval("MOCK.reads")) or []
    check("a click on a note: coloured at once, the MIDI not read again (no rebuild)",
          clicked == [] and len(sh) == 1 and abs(sh[0] - h[2][0]) < 8, (clicked, sh, h[2]))
    check("an edit: its track's MIDI read again, the others' kept", edited_reads[:1] == ["(score)"]
          and len(edited_reads) == 2 and edited_reads[1].startswith("Track "), edited_reads)
    h2 = s.heads()
    s.lua.execute("MOCK.count_reads()")
    s.click(h2[-1]); s.keys(27)                              # another note, then Esc
    check("...another click, then Esc (deselected): still nothing read again, nothing left coloured",
          (to_py(s.lua.eval("MOCK.reads")) or []) == [] and sel_heads(s) == [], (to_py(s.lua.eval("MOCK.reads")), sel_heads(s)))


    # the same actions in two editors one after the other (each alone on the core, which lays out one
    # score at a time): after each, the same noteheads in the same places and the same MIDI
    CMP = """
local Q = 960
local function line(base, n)
  local notes = {}
  for i = 0, n - 1 do notes[#notes + 1] = { i * Q, (i + 1) * Q, base + (i * 5) % 12, false } end
  return notes
end
local fl = line(72, 60)
fl[4] = { 3 * Q, 5 * Q, 77, false }; table.remove(fl, 5)          -- (a note tied over the first barline)
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 40, notes = fl, ccs = {} } } },
             { name = "Violin", items = { { pos = 0, len = 40, notes = line(64, 64), ccs = {} } } },
             { name = "Cello", items = { { pos = 0, len = 40, notes = line(48, 64), ccs = {} } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"
"""
    LEFT, RIGHT = 1818584692, 1919379572
    steps = [("a click on a note", lambda s, h: s.click(h[2])),
             ("Shift+click on another", lambda s, h: s.click(h[7], cap=1 | 8)),
             ("Ctrl+click on the first (off again)", lambda s, h: s.click(h[2], cap=1 | 4)),
             ("Up (transposed)", lambda s, h: s.keys(UP)),
             ("Alt+4 (an eighth)", lambda s, h: s.keys(ord("4"), cap=16)),
             ("Ctrl+Z", lambda s, h: s.keys(26)),
             ("Esc", lambda s, h: s.keys(27)),
             ("the tied note's second notehead clicked", lambda s, h: s.click(h[4])),
             ("Right (the next note)", lambda s, h: s.keys(RIGHT)),
             ("a click between notes (the bar)", lambda s, h: s.click((h[1][0] + 14, h[1][1]))),
             ("Right (the passage moves on)", lambda s, h: s.keys(RIGHT)),
             ("Up (the passage transposed, its notes selected again)", lambda s, h: s.keys(UP)),
             ("a rubber band", lambda s, h: s.drag((h[0][0] - 8, h[0][1] - 40), (h[5][0] + 8, h[0][1] + 40))),
             ("Delete", lambda s, h: s.keys(DELETE)),
             ("Ctrl+A", lambda s, h: s.keys(1, cap=4)),
             ("a click on empty paper (deselected)", lambda s, h: s.click((h[0][0], 75)))]
    def through():
        sess, seen = Session(CMP), []
        for name, act in steps:
            act(sess, page_heads(sess))
            sess.idle()
            midi = to_py(sess.lua.eval("""(function() local o = {}
              for t, tr in ipairs(MOCK.tracks) do for _, n in ipairs(tr.items[1].notes) do o[#o + 1] = { t, n[1], n[2], n[3], n[4] and 1 or 0 } end end
              return o end)()"""))
            seen.append((name, page_heads(sess), midi))
        return seen
    a, b = through(), through()
    differ = [x[0] for x, y in zip(a, b) if x != y]
    changes = sum(x[2] != y[2] for x, y in zip(a, a[1:]))
    check("the same actions twice: the same score and MIDI after each (clicks, Shift/Ctrl+clicks, arrows, a bar,"
          " a rubber band, edits, undo, Esc, Ctrl+A)", not differ and changes >= 8, (differ, changes))

    # page view: each line draws its own bars' barlines, once each (the one ending the line before
    # sits just before its start: it showed there at some zooms, after the clefs and key)
    wrong = []
    for space in ("5.3", "6.1", "6.9", "7.7", "8.69"):
        s = Session(CMP + f'MOCK.ext["ScoreEditor/space"] = "{space}"; gfx.w, gfx.h = 1400, 4000')
        s.idle(3)
        bars = s.lua.eval('''(function()
          local _, last = require("score_reads").collect(0)
          return #load(reaper.ScoreCore_SourceTempo("measures:" .. last))()
        end)()''')
        count, lines = 0, 0
        # (the native view's lines, in mm: a staff space its scene's)
        nv_lines = list((to_py(s.lua.eval("MOCK.nv.lines")) or {}).values())
        spm = float(s.lua.eval("MOCK.nv.scene").split()[6])
        for text in nv_lines:
            rects = [list(map(float, l.split()[1:5])) for l in text.split("\n") if l.startswith("R ")]
            xs = {round(r[0], 3) for r in rects if r[3] >= 3.9 * spm and r[2] <= 0.6 * spm}
            count, lines = count + len(xs), lines + 1
        # (+ the final barline's thick line, and each line's own system barline at its start: three staves)
        if lines < 2 or count != bars + 1 + lines:
            wrong.append((space, lines, count, bars + 1 + lines))
    check("page view: every line has its own bars' barlines, once each, and none of the line before's (zooms 5.3 to 8.7)",
          not wrong, wrong)

    # an undo point keeps only what its edit changed: a note's value the items (4), a tempo change the
    # tracks' settings and envelopes too (1), a clef change (a track's Score Editor data) as well
    s = Session(SETUP)
    s.click(s.heads()[0]); s.keys(ord("6"), cap=16)
    s.lua.execute("""local U = require("score_undo")
      reaper.Undo_BeginBlock2(0); reaper.SetTempoTimeSigMarker(0, -1, 2.0, -1, -1, 90, 0, 0, false)
      reaper.Undo_EndBlock2(0, "Score Editor: tempo", U.flags())
      reaper.Undo_BeginBlock2(0); require("score_reads").set_clef_change(MOCK.tracks[1], "clefs", 3840, "bass")
      reaper.Undo_EndBlock2(0, "Score Editor: clef change", U.flags())""")
    fl = (to_py(s.lua.eval("MOCK.undo_flags")) or [])[-3:]
    check("undo points keep what their edit changed: a value the items (4), a tempo or a clef change the tracks too (5)",
          fl == [4, 5, 5], fl)

    print("FAILS:", fails)
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
