"""The editor driven with clicks and keys against the fake REAPER (Session, which the other suites import), and the
editing checks that need what only it has: REAPER's selected items and time selection, a track's effects and playback
offset, the count of MIDI reads. The rest of the editing is checked in core/score_ffi/tests/edit_*.rs (cargo test)."""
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

    def texts(sess):
        sess.idle()
        sess.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
        return [o for o in to_py(sess.mock.ops) or [] if o["op"] == "text"]

    def sel_heads(sess):
        sess.idle()
        sess.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
        return sorted(o["x"] for o in to_py(sess.mock.ops) or [] if o["op"] == "text" and o["face"] == "Leland"
                      and o["s"] in NOTEHEADS and o["x"] > SCORE_LEFT and [round(v, 2) for v in o["c"][:3]] == SEL)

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

    # an empty instrument track is a staff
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

    # rebuilt only where needed: a click on a note colours it where it's drawn, nothing read again;
    # an edit reads its own track's MIDI again, not the others'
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

    print("FAILS:", fails)
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
