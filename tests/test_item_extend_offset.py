"""A MIDI item made longer keeps its notes where they were (found 2026-12-01 in the user's project,
menutheme.rpp). Its items start on a tempo change (120 bpm at 6.398976426751 s, after eight
markers a beat apart), where TimeMap2_timeToQN gives a hair under beat 8 (7.99999999999937).
REAPER's MIDI_SetItemExtents, given that as the item's start, began its MIDI a tick earlier: a take
start offset of a tick (SOFFS 0.00075226722232 0.00104166666667), every note a tick early, and those
on its first tick before the item, out of the score. So R on the item's bar, Ctrl+V into the bar
after it or a note written after it (each made the item longer) emptied that bar: a bar of one
chord was gone, the next bars' notes landed a tick late in the MIDI (3841, 7681...). The mock's
MIDI_SetItemExtents does as REAPER did there."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from test_editing import Session, check  # noqa: E402
from luaenv import to_py  # noqa: E402

# the user's tempo map (menutheme.rpp's TEMPOENVEX points) and its horns' item: a bar at 120 bpm
# from beat 8 (bar 3), a chord on its first tick (as Horn 1 at 09:48:32); the violins' empty item
# goes on (as Violins I's), so the score has bars after the horn's
SETUP = """
MOCK.markers = { { time = 0, bpm = 46.9383078816, num = 4, den = 4 },
  { time = 1.278273604395, bpm = 75.6079865153, num = 0 }, { time = 2.071840564253, bpm = 87.1836535367, num = 0 },
  { time = 2.760042968787, bpm = 80.2468177139, num = 0 }, { time = 3.507736169705, bpm = 82.7916623545, num = 0 },
  { time = 4.232446826475, bpm = 83.0821789728, num = 0 }, { time = 4.954623359901, bpm = 83.0821789728, num = 0 },
  { time = 5.676799893326, bpm = 83.0821789728, num = 0 }, { time = 6.398976426751, bpm = 120, num = 0 } }
MOCK.setup({ { name = "Horn", items = { { pos = 6.39897642675101, len = 2, loop = 0, ccs = {},
  notes = { { 0, 3840, 65, false }, { 0, 3840, 69, false } } } } },
  { name = "Violins", items = { { pos = 0, len = 20, loop = 0, ccs = {}, notes = {} } } } }, { 1, 2 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
CAPTURE = '''for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end
 if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end'''
COPY, PASTE = 3, 22


def session():
    s = Session(SETUP)
    s.idle()
    s.lua.execute(CAPTURE)
    return s


def bar(s, m):
    """the screen point inside bar m (1-based) of the staff, clear of its notes"""
    s.lua.execute(f'''local st, PV = MOCK.ST, MOCK.PV
      local lay = st.layout; local m = lay.measures[{m}]
      MOCK.mx, MOCK.my = require("score_where").screen_of(m.x + m.w * 0.8, lay.staves[1].top + 2)''')
    return s.lua.eval("MOCK.mx"), s.lua.eval("MOCK.my")


def shown(s):
    """what the score reads: (tick, length, pitch)"""
    out = to_py(s.lua.eval('(function() local o = {} for _, n in ipairs((require("score_reads").notes(0, MOCK.tracks[1]))) do '
                           'o[#o + 1] = { n.s, n.e - n.s, n.p } end return o end)()')) or []
    return sorted(tuple(n) for n in out)


def midi(s):
    """the item's MIDI: (ppq start, pitch), its take start offset (QN) and length (s)"""
    notes = sorted((n[0], n[2]) for n in to_py(s.notes()) or [])
    return notes, round(s.lua.eval("MOCK.tracks[1].items[1].soffs or 0") * 960, 6), s.lua.eval("MOCK.tracks[1].items[1].len")


CHORD3 = [(7680, 3840, 65), (7680, 3840, 69)]                 # bar 3's chord, in the score
CHORD4 = [(11520, 3840, 65), (11520, 3840, 69)]               # bar 4's

s = session()
before = shown(s)
check("the item read: its chord in bar 3 (beat 8), though its start is a hair under it", before == CHORD3, before)

# R on bar 3: bar 4 (past the item's end) a copy of it
s.click(bar(s, 3))
s.keys(ord("r"))
got, (notes, soffs, length) = shown(s), midi(s)
check("R on the item's bar: bar 4 a copy of it, bar 3 still there (it was emptied)",
      got == CHORD3 + CHORD4, got)
check("...the item a bar longer, its MIDI where it was: no start offset, the copy on beat 12's tick (3840)",
      notes == [(0, 65), (0, 69), (3840, 65), (3840, 69)] and soffs == 0 and abs(length - 4) < 1e-9,
      (notes, soffs, length))

# Ctrl+C on bar 3, Ctrl+V on bar 4 (past the item's end)
s = session()
s.click(bar(s, 3))
s.keys(COPY)
s.click(bar(s, 4))
s.keys(PASTE)
got, (notes, soffs, _) = shown(s), midi(s)
check("Ctrl+C on the item's bar, Ctrl+V on the bar after it: both bars the chord", got == CHORD3 + CHORD4, got)
check("...its MIDI where it was (no start offset)", notes == [(0, 65), (0, 69), (3840, 65), (3840, 69)] and soffs == 0,
      (notes, soffs))

# a note written after the bar (note input from the chord: C, a quarter, in bar 4)
s = session()
s.click(s.heads()[0])
s.keys(ord("n"))
s.keys(ord("c"))
s.keys(27)
got, (notes, soffs, _) = shown(s), midi(s)
check("a note written in the bar after the item: bar 3's chord still there, the note on beat 12",
      got[:2] == CHORD3 and [(t, p) for t, _, p in got[2:]] == [(11520, 72)], got)
check("...its MIDI where it was (no start offset), the note on the item's tick 3840",
      notes[:2] == [(0, 65), (0, 69)] and [t for t, _ in notes[2:]] == [3840] and soffs == 0, (notes, soffs))

# an item already off by a tick (as the user's now are: start offset a tick, its notes a tick
# early) made longer stays as it is: not a second tick
s = Session(SETUP + "MOCK.tracks[1].items[1].soffs = 7.99999999999937 - 7679 / 960\n")
s.idle()
s.lua.execute(CAPTURE)
s.click(bar(s, 3))
s.keys(ord("r"))
notes, soffs, _ = midi(s)
check("an item already a tick into its MIDI, made longer: still that tick (its MIDI not moved again)",
      soffs == 1 and notes[:2] == [(0, 65), (0, 69)], (notes, soffs))

# tools/repair_tick_offsets.lua, the repair of items hurt before the fix, as it ran on the user's
# project: a horn-like item a tick into its MIDI (a note hidden before it, one written again on its
# first tick, notes from before a tick early, one written since on the beat); a clarinet-like one
# pasted from it (no offset, notes a tick early); one played in (off the grid elsewhere): left as
# it is, and said so
REPAIR = (Path(__file__).resolve().parent.parent / "tools" / "repair_tick_offsets.lua").as_posix()
DAMAGED = SETUP.split("MOCK.setup(")[0] + """
local pos = 6.39897642675101
local function item(soffs, notes) return { pos = pos, len = 4, loop = 0, soffs = soffs, ccs = {}, notes = notes } end
MOCK.setup({
  { name = "Flute", items = { item(7.99999999999937 - 7679 / 960, { { 0, 320, 67, false }, { 1, 321, 79, false },
      { 320, 640, 83, false }, { 640, 960, 84, false }, { 3841, 4161, 83, false } }) } },
  { name = "Clarinet", items = { item(nil, { { 0, 320, 67, false }, { 319, 639, 71, false }, { 639, 959, 72, false },
      { 3840, 4160, 71, false } }) } },
  { name = "Played", items = { item(nil, { { 0, 300, 60, false }, { 317, 600, 62, false }, { 639, 900, 64, false } }) } },
}, { 1, 2, 3 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""


def ticks(s, t):
    return to_py(s.lua.eval(f'(function() local o = {{}} for _, n in ipairs((require("score_reads").notes(0, MOCK.tracks[{t}]))) do '
                            'o[#o + 1] = { n.s, n.p } end table.sort(o, function(a, b) return a[1] < b[1] end) return o end)()')) or []


s = Session(DAMAGED)
s.idle()
played = ticks(s, 3)
s.lua.execute(f"MOCK.mb_answer = 6; dofile([[{REPAIR}]])")
s.idle()
asked = s.lua.eval("MOCK.last_mb") or ""
flute, clarinet = ticks(s, 1), ticks(s, 2)
raw = sorted((n[0], n[2]) for n in to_py(s.notes()) or [])
check("the repair asks first, naming each item: the flute's two notes a tick early and its silent one, the clarinet's "
      "two, the played-in part left where it is",
      "Flute: 2 notes a tick early, onto the beat; 1 silent note before the item, deleted" in asked
      and "Clarinet: 2 notes a tick early, onto the beat" in asked and "Played: its notes left where they are" in asked, asked)
check("...the flute's and clarinet's notes on the beat (8000, 8320), the note hidden before the flute's item gone",
      flute == [[7680, 79], [8000, 83], [8320, 84], [11520, 83]] and clarinet == [[7680, 67], [8000, 71], [8320, 72], [11520, 71]]
      and raw == [(1, 79), (321, 83), (641, 84), (3841, 83)], (flute, clarinet, raw))
check("...the played-in part as it was", ticks(s, 3) == played, (played, ticks(s, 3)))

print("FAILS:", __import__("test_editing").fails)
sys.exit(1 if __import__("test_editing").fails else 0)
