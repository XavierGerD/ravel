"""Score / MIDI sync tests (ROADMAP 31): the real script against the fake REAPER.

The score keeps its own performance when the MIDI is changed elsewhere (the piano roll): a note's
exact length, a small shift of its start, its velocity. Those show as differences (red, with a bar
where the note really plays) and are synced with Push to MIDI / Pull from MIDI. Everything else of
the MIDI is the score's at once: a note deleted, added, transposed or moved far there.

usage: python tests/test_sync.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
sys.path.insert(0, str(Path(__file__).parent.parent / "tools"))
sys.stdout.reconfigure(errors="replace")
from luaenv import to_py  # noqa: E402
from test_editing import Session as _Session, SETUP, SCRIPT, NOTEHEADS, SCORE_LEFT, DELETE, UP, PUSH, toolbar_pick, music_center  # noqa: E402


def Session(setup):
    """a session in the Link mode's Push: these are #31's checks, a note's played tweaks kept apart
    from the score whatever their size (in Bidirectional, the default, a tweak rounding to another
    32nd is the score's: tests/test_lanes.py)"""
    return _Session(setup + PUSH)

fails = 0


def check(label, ok, detail=""):
    global fails
    fails += not ok
    print(("PASS " if ok else "FAIL ") + label + (f"  ({detail})" if detail else ""))


# ----------------------------------------------------------------------------------- helpers --
def shown(s, track=1):
    """what the score reads: (start, length, pitch, differs, selectable)"""
    return [(n["s"], n["e"] - n["s"], n["p"], n["d"], n["id"]) for n in to_py(s.lua.eval(
        f'(function() local o = {{}} for _, n in ipairs((require("score_reads").notes(0, MOCK.tracks[{track}]))) do '
        f'o[#o + 1] = {{ s = n.s, e = n.e, p = n.p, d = n.diff or false, id = n.id ~= nil }} end return o end)()')) or []]


def midi(s, track=1):
    """the MIDI: (start, end, pitch, velocity)"""
    return sorted(tuple(x) for x in to_py(s.lua.eval(
        f"""(function() local o = {{}} for _, it in ipairs(MOCK.tracks[{track}].items) do for _, n in ipairs(it.notes) do
        o[#o + 1] = {{ math.floor(it.pos * 1920 + 0.5) + n[1], math.floor(it.pos * 1920 + 0.5) + n[2], n[3], n[5] or 100 }} end end
        return o end)()""")) or [])


def layer(s, track=1, item=1):
    return (s.lua.eval(f"MOCK.tracks[{track}].items[{item}].take.ext['P_EXT:ScoreEditor.layer']") or "").split()[1:]


def piano_roll(s, code, track=1, item=1):
    """an edit in REAPER's MIDI editor: code on N = the item's notes ({s, e, pitch, sel, vel})"""
    s.lua.execute(f"local N = MOCK.tracks[{track}].items[{item}].notes; " + code +
                  "; table.sort(N, function(a, b) return a[1] < b[1] end); MOCK.state_count = (MOCK.state_count or 1) + 1")
    s.idle(3)


def ops(s):
    s.idle()
    s.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
    return to_py(s.mock.ops) or []


def heads(s):
    """the score's noteheads, left to right (x, y)"""
    hs = [o for o in ops(s) if o["op"] == "text" and o["face"] == "Leland" and o["s"] in NOTEHEADS and o["x"] > SCORE_LEFT]
    hs.sort(key=lambda o: (o["x"], o["y"]))
    return [music_center(o, "noteheadBlack") for o in hs]


def red_heads(s):
    return [o for o in ops(s) if o["op"] == "text" and o["face"] == "Leland" and o["s"] in NOTEHEADS
            and round(o["c"][0], 2) == 0.86]


def play_bars(s):
    return [o for o in ops(s) if o["op"] == "rect" and o["f"] == 1 and [round(v, 2) for v in o["c"]] == [0.86, 0.12, 0.1, 0.3]]


def toolbar(s, label):                                    # a toolbar button, else the Score menu's item
    b = [o for o in ops(s) if o["op"] == "text" and o["s"] == label]
    if b:
        s.click((b[0]["x"] + 10, b[0]["y"] + 7))
    else:
        toolbar_pick(s, "Score ", label)


def menu_pick(s, xy, header, label, cap=2):
    """right-click at xy, pick `label` (in submenu `header`, or at the top level when header is None)"""
    s.lua.execute("MOCK.menu_choice = 0")
    s.frame(f"gfx.mouse_x, gfx.mouse_y = {xy[0]:.2f}, {xy[1]:.2f}; gfx.mouse_cap = {cap}")
    s.frame("gfx.mouse_cap = 0")
    s.idle()
    n, depth, inside, pick = 0, 0, False, None
    for part in (s.mock.last_menu or "").split("|"):
        if part.startswith(">"):
            depth += 1
            if depth == 1:
                inside = header is not None and part[1:].startswith(header)
            continue
        if part == "":
            continue
        n += 1
        here = inside if header is not None else depth == 0
        if here and part.lstrip("<!#").startswith(label) and pick is None:
            pick = n
        if part.startswith("<"):
            depth -= 1
            if depth == 0:
                inside = False
    assert pick, (label, s.mock.last_menu)
    s.lua.execute(f"MOCK.menu_choice = {pick}")
    s.frame(f"gfx.mouse_x, gfx.mouse_y = {xy[0]:.2f}, {xy[1]:.2f}; gfx.mouse_cap = {cap}")
    s.frame("gfx.mouse_cap = 0")
    s.idle()


C5, D5, E5, F5, G5, A5, B5, C6 = 72, 74, 76, 77, 79, 81, 83, 84
WRITTEN = [(i * 960, 960, p, False, True) for i, p in enumerate((C5, D5, E5, F5, G5, A5, B5, C6))]

# ------------------------------------------------------------- score edits reach the MIDI --
s = Session(SETUP)
s.click(heads(s)[2])
s.keys(DELETE)
check("delete a note in the score: gone from the MIDI, the score and the written layer",
      not [m for m in midi(s) if m[2] == E5] and not [n for n in shown(s) if n[2] == E5] and not [r for r in layer(s) if ":76:" in r],
      (midi(s)[:3], shown(s)[:3]))

s = Session(SETUP)
h = heads(s)
s.click(((h[0][0] + h[1][0]) / 2, h[0][1]))                 # bar 1
s.keys(DELETE)
check("delete a bar in the score: its notes gone everywhere", [n[0] for n in shown(s)] == [3840, 4800, 5760, 6720]
      and [m[0] for m in midi(s)] == [3840, 4800, 5760, 6720], shown(s))

s = Session(SETUP)
piano_roll(s, "N[3][1] = 1940")                              # E5 nudged 20 ticks late in the piano roll
s.click(heads(s)[2])
s.keys(DELETE)
check("delete a nudged note in the score: gone everywhere (nothing left behind, unselectable)",
      not [m for m in midi(s) if m[2] == E5] and not [n for n in shown(s) if n[2] == E5], (midi(s)[:3], shown(s)[:3]))

s = Session(SETUP)
piano_roll(s, "N[2][2] = 1600")                              # D5 played at 2/3 of its length
s.click(heads(s)[1])
s.keys(UP, cap=8)                                    # Shift+Up: a semitone
d = [n for n in shown(s) if n[0] == 960]
check("transpose a tweaked note in the score: up a semitone in both, its tweak kept (still a difference)",
      d == [(960, 960, 75, True, True)] and (960, 1600, 75, 100) in midi(s), (d, midi(s)[:3]))

# ------------------------------------------------------- MIDI edits: what reaches the score --
s = Session(SETUP)
piano_roll(s, "table.remove(N, 3)")                          # E5 deleted in the piano roll
check("delete a note in the MIDI: gone from the score at once", [n[2] for n in shown(s)] == [C5, D5, F5, G5, A5, B5, C6], shown(s))
check("...and from the written layer", not [r for r in layer(s) if r.startswith("1920:")], layer(s))

s = Session(SETUP)
piano_roll(s, "N[#N + 1] = { 480, 960, 79, false, 90 }")      # a G5 added on beat 1.5
got = [n for n in shown(s) if n[0] == 480]
check("add a note in the MIDI: in the score as it is (selectable, no difference), written into the layer",
      got == [(480, 480, G5, False, True)] and "480:79:480:90" in layer(s), (got, layer(s)[:3]))

s = Session(SETUP)
piano_roll(s, "N[4][3] = 78")                                # F5 -> F#5 in the piano roll
got = [n for n in shown(s) if n[0] == 2880]
check("change a pitch in the MIDI: the score follows (no difference), and the layer",
      got == [(2880, 960, 78, False, True)] and "2880:78:960:100" in layer(s), (got, layer(s)))

s = Session(SETUP)
piano_roll(s, "N[6][1] = 5280; N[6][2] = 6240")             # A5 moved half a beat late
got = [n for n in shown(s) if n[2] == A5]
check("move a note far (half a beat) in the MIDI: the score follows", got == [(5280, 960, A5, False, True)], got)

s = Session(SETUP)
piano_roll(s, "N[3][1] = 1940; N[5][2] = 4320; N[7][5] = 60")  # E5 20 ticks late, G5 an 8th, B5 softer
got = shown(s)
check("nudge, shorten, soften in the MIDI: the score keeps them as written, and says they differ",
      [n[:3] for n in got] == [w[:3] for w in WRITTEN] and [n[3] for n in got] == [False, False, True, False, True, False, True, False],
      got)
check("Differences off: nothing red, no bars", red_heads(s) == [] and play_bars(s) == [])
toolbar(s, "Differences")
check("Differences: those three in red, a bar where each plays (B5 plays as written: only its velocity differs)",
      len(red_heads(s)) == 3 and len(play_bars(s)) == 3, (len(red_heads(s)), len(play_bars(s))))
toolbar(s, "Differences")

# the MIDI editor open on the take: the score shows it at once, the layer catches up afterwards
s = Session(SETUP)
s.lua.execute("MOCK.editor_take = MOCK.tracks[1].items[1].take")
piano_roll(s, "table.remove(N, 2); N[#N + 1] = { 7200, 7680, 86, false, 90 }")
check("MIDI editor open: a note deleted and one added there show in the score at once",
      [n[2] for n in shown(s)] == [C5, E5, F5, G5, A5, B5, C6, 86], shown(s))
check("...the layer waits while it is open (a note just drawn is often resized next)", "960:74:960:100" in layer(s), layer(s)[:3])
piano_roll(s, "N[#N][2] = 7440")                             # the new D6 resized while still open
s.lua.execute("MOCK.editor_take = nil; MOCK.state_count = MOCK.state_count + 1")
s.idle(3)
check("...and catches up when it closes: D5 gone, the new D6 written as it was left (a 16th)",
      "960:74:960:100" not in layer(s) and "7200:86:240:90" in layer(s), layer(s))  # (240 ticks: a 16th)

# --------------------------------------------------------------------------- Push / Pull --
# the toolbar's Push / Pull act on the selected notes or bars, never the whole score at once
s = Session(SETUP)
piano_roll(s, "N[3][1] = 1940; N[5][2] = 4320; N[7][5] = 60; N[4][3] = 78; table.remove(N, 2)")
before = midi(s)
toolbar(s, "Push to MIDI")
check("Push to MIDI with nothing selected: nothing changes, it says to select notes or bars",
      midi(s) == before and [o for o in ops(s) if o["op"] == "text" and "select notes or bars first" in o["s"]], midi(s))
h = heads(s)                                                 # C5 E5 F#5 | G5 A5 B5 C6 (D5 deleted)
s.click(((h[3][0] + h[4][0]) / 2, h[0][1]))                 # bar 2
toolbar(s, "Push to MIDI")
m = midi(s)
check("Push to MIDI on bar 2: G5 and B5 play as written again, bar 1's nudged E5 is left alone",
      (3840, 4800, G5, 100) in m and (5760, 6720, B5, 100) in m and (1940, 2880, E5, 100) in m, m)
s.click(((h[0][0] + h[1][0]) / 2, h[0][1]), cap=1 | 8)      # Shift+click bar 1: bars 1-2
toolbar(s, "Push to MIDI")
m = midi(s)
check("Push to MIDI on bars 1-2: the nudged, shortened and softened notes play as written again",
      (1920, 2880, E5, 100) in m and (3840, 4800, G5, 100) in m and (5760, 6720, B5, 100) in m, m)
check("...what isn't performance stays as the MIDI has it (F#5 stays, the deleted D5 stays deleted)",
      (2880, 3840, 78, 100) in m and not [x for x in m if x[2] == D5], m)
check("...and nothing differs any more", not any(n[3] for n in shown(s)), shown(s))

s = Session(SETUP)
piano_roll(s, "N[3][1] = 1940; N[5][2] = 4320; N[7][5] = 60")
before = layer(s)
toolbar(s, "Pull from MIDI")
check("Pull from MIDI with nothing selected: the score is left as written", layer(s) == before, layer(s))
h = heads(s)
s.click(((h[4][0] + h[5][0]) / 2, h[0][1]))                 # bar 2
toolbar(s, "Pull from MIDI")
got = shown(s)
check("Pull from MIDI on bar 2: G5 written an 8th, bar 1's E5 still written on the beat (and differs)",
      (3840, 480, G5, False, True) in got and (1920, 960, E5, True, True) in got, got)
s.click(((h[0][0] + h[1][0]) / 2, h[0][1]), cap=1 | 8)      # bars 1-2
toolbar(s, "Pull from MIDI")
got = shown(s)
check("Pull from MIDI on bars 1-2: the score takes the MIDI's performance (E5 late, G5 an 8th), nothing differs",
      (1940, 940, E5, False, True) in got and (3840, 480, G5, False, True) in got and not any(n[3] for n in got), got)
check("...B5's velocity is the score's now", "5760:83:960:60" in layer(s), layer(s))

s = Session(SETUP)
piano_roll(s, "N[3][2] = 2400; N[5][2] = 4320")             # E5 and G5 shorter
h = heads(s)
s.click(h[2])                                                # E5 only
menu_pick(s, heads(s)[2], "Playback", "Push to MIDI (the selected notes as written)")
m = midi(s)
check("note menu, Push to MIDI on E5: only E5 plays as written again", (1920, 2880, E5, 100) in m and (3840, 4320, G5, 100) in m, m)
s.click(heads(s)[4])                                         # G5 only
menu_pick(s, heads(s)[4], "Playback", "Pull from MIDI (the selected notes as they play)")
got = [n for n in shown(s) if n[2] in (E5, G5)]
check("note menu, Pull from MIDI on G5: only G5 written as it plays", got == [(1920, 960, E5, False, True), (3840, 480, G5, False, True)], got)

# one instrument of two (its menu: right-click its name)
TWO = """
local Q = 960
local function line(ps) local o = {} for i, p in ipairs(ps) do o[#o + 1] = { (i - 1) * Q, i * Q, p, false } end return o end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 4, notes = line({ 72, 74, 76, 77 }), ccs = {} } } },
             { name = "Oboe", items = { { pos = 0, len = 4, notes = line({ 65, 67, 69, 70 }), ccs = {} } } } }, { 1, 2 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
s = Session(TWO)
piano_roll(s, "N[1][2] = 480", track=1)
piano_roll(s, "N[1][2] = 480", track=2)
fy = heads(s)[0][1]
menu_pick(s, (100, fy), None, "Push to MIDI (this instrument")
check("instrument menu, Push to MIDI on the flute: the flute's C5 a quarter again, the oboe's F4 still short",
      (0, 960, 72, 100) in midi(s, 1) and (0, 480, 65, 100) in midi(s, 2), (midi(s, 1)[:1], midi(s, 2)[:1]))
menu_pick(s, (100, fy), None, "Pull from MIDI (this instrument")
check("...Pull from MIDI on the flute: nothing to take (it plays as written), the oboe still differs",
      not any(n[3] for n in shown(s, 1)) and shown(s, 2)[0][3], (shown(s, 1)[:1], shown(s, 2)[:1]))

# staccato: its share is no difference; Push keeps it; Pull reads a played length through it
s = Session(SETUP)
s.click(heads(s)[1])
menu_pick(s, heads(s)[1], "Articulation", "Staccato")
check("staccato D5: plays an 8th, written a quarter, no difference", (960, 1440, D5, 100) in midi(s)
      and [n for n in shown(s) if n[2] == D5] == [(960, 960, D5, False, True)], midi(s)[:2])
piano_roll(s, "N[2][2] = 1300")                              # its played length tweaked
toolbar(s, "Push to MIDI")
check("Push to MIDI on a tweaked staccato note: back to its staccato share (an 8th)", (960, 1440, D5, 100) in midi(s), midi(s)[:2])
piano_roll(s, "N[2][2] = 1200")
toolbar(s, "Pull from MIDI")
check("Pull from MIDI on it: written twice what it plays (a staccato note plays half): 480 ticks",
      [n for n in shown(s) if n[2] == D5][:1] == [(960, 480, D5, False, True)], [n for n in shown(s) if n[2] == D5])

# ------------------------------------------------------------------------------- humanize --
def humanized(s, code, answer):
    s.lua.execute(f"MOCK.user_input = {answer!r}" if answer else "MOCK.user_input = nil")
    code(s)
    s.idle(3)
    s.lua.execute("MOCK.user_input = nil")


for link in ("push", "bi"):
    s = _Session(SETUP + (PUSH if link == "push" else ""))
    was, notes = layer(s), midi(s)
    humanized(s, lambda s: toolbar(s, "Humanize..."), "12|6|8|10|6")
    check(f"{link}: Humanize with nothing selected: nothing changes", midi(s) == notes, midi(s))
    h = heads(s)
    s.click(((h[0][0] + h[1][0]) / 2, h[0][1]))             # bar 1
    n0 = len(to_py(s.mock.undo) or [])
    humanized(s, lambda s: toolbar(s, "Humanize..."), "40|0|0|x|6")
    s.keys(27)                                               # (said in the dialog, still open)
    check(f"{link}: ...a word for a number: nothing changes", midi(s) == notes, midi(s))
    humanized(s, lambda s: toolbar(s, "Humanize..."), "40|10|8|20|10")
    m = midi(s)
    late = [a[0] - b[0] for a, b in zip(m[:4], notes[:4])]
    check(f"{link}: Humanize on bar 1: its notes a little late, by less than half a 32nd, as long as before; bar 2 as it was",
          all(0 <= x < 60 for x in late) and any(late) and [a[1] - a[0] for a in m] == [b[1] - b[0] for b in notes] and m[4:] == notes[4:], (late, m))
    check(f"{link}: ...their velocities changed, one undo step, the score and its written layer as they were",
          [a[3] for a in m[:4]] != [b[3] for b in notes[:4]] and len(to_py(s.mock.undo) or []) - n0 == 1 and layer(s) == was
          and [n[:3] for n in shown(s)] == [n[:3] for n in WRITTEN], (m[:4], layer(s), shown(s)))
    first = m
    humanized(s, lambda s: toolbar(s, "Humanize..."), "40|10|8|20|10")
    m = midi(s)
    check(f"{link}: ...again: another playing, from the written notes (no later than before)",
          m != first and all(0 <= a[0] - b[0] < 60 for a, b in zip(m[:4], notes[:4])) and layer(s) == was, m)
    toolbar(s, "Push to MIDI")
    check(f"{link}: ...Push to MIDI: as written again", midi(s) == notes and layer(s) == was, midi(s))

# (what stays in its place: a slurred passage, a staccato note keeps its share)
s = _Session(SETUP)
s.click(heads(s)[1])
menu_pick(s, heads(s)[1], "Articulation", "Staccato")
h = heads(s)
s.click(((h[4][0] + h[5][0]) / 2, h[4][1]))                  # bar 2 slurred
s.keys(ord("s"))
was, notes, seen = layer(s), midi(s), [n[:3] for n in shown(s)]
humanized(s, lambda s: menu_pick(s, (100, heads(s)[0][1]), None, "Humanize this instrument"), "40|20|0|0|0")
m = midi(s)
d5 = [n for n in m if n[2] == D5][0]
check("Humanize on an instrument: a staccato note late, still its share; the slurred bar's starts and lengths kept; the score the same",
      d5[0] > 960 and d5[1] - d5[0] == 480 and [n[:3] for n in m[4:]] == [n[:3] for n in notes[4:]]
      and [n[:3] for n in shown(s)] == seen and layer(s) == was, (m, notes, layer(s)))

# ----------------------------------------------------------------- split by articulation --
def tracks(s):
    """each track's name and its first item's notes (start, pitch)"""
    n = int(s.lua.eval("#MOCK.tracks"))
    return [(str(s.lua.eval(f"MOCK.tracks[{i}].name")), [(m[0], m[2]) for m in midi(s, i)]) for i in range(1, n + 1)]


SPLIT = """
local Q = 960
local notes = {}
for i, p in ipairs({ 72, 74, 76, 77, 79, 81, 83, 84 }) do notes[i] = { (i - 1) * Q, i * Q, p, false } end
MOCK.setup({ { name = "Violin", items = { { pos = 0, len = 8, notes = notes, ccs = {} } } },
             { name = "Oboe", items = { { pos = 0, len = 4, notes = { { 0, Q, 65, false } }, ccs = {} } } } }, { 1, 2 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
s = Session(SPLIT)
menu_pick(s, (100, heads(s)[0][1]), None, "Split into tracks by articulation")
check("split by articulation, every note plain: nothing changes, and it's said",
      [t[0] for t in tracks(s)] == ["Violin", "Oboe"] and [o for o in ops(s) if o["op"] == "text" and "all played the same way" in o["s"]], tracks(s))
h = heads(s)                                                 # (C5, the oboe's F4, D5...)
s.click(h[2])
menu_pick(s, h[2], "Articulation", "Staccato")
s.click(heads(s)[5])
s.click(heads(s)[7], cap=1 | 8)                             # G5 to B5 under a slur
s.keys(ord("s"))
before, whole = shown(s), tracks(s)
menu_pick(s, (100, heads(s)[0][1]), None, "Split into tracks by articulation")
got = tracks(s)
check("split by articulation: the plain notes stay, the staccato and the slurred ones on tracks of their own below",
      got == [("Violin", [(0, C5), (1920, E5), (2880, F5), (6720, C6)]), ("Violin staccato", [(960, D5)]),
              ("Violin legato", [(3840, G5), (4800, A5), (5760, B5)]), ("Oboe", [(0, 65)])], (whole, got))
check("...written as they were, nothing differs",
      sorted(shown(s, 1) + shown(s, 2) + shown(s, 3)) == sorted(before), (shown(s, 1), shown(s, 2), shown(s, 3), before))
check("...the two play through the violin's instrument, not into the master",
      [int(s.lua.eval(f"reaper.GetMediaTrackInfo_Value(MOCK.tracks[{i}], 'B_MAINSEND')")) for i in (2, 3)] == [0, 0])
ccs = [to_py(s.lua.eval(f"(function() local o = {{}} for _, c in ipairs(MOCK.tracks[{i}].items[1].ccs) do o[#o + 1] = c[2] .. ':' .. c[3] end return o end)()")) or []
       for i in (2, 3)]
check("...with their markings", "15:3" in ccs[0] and any(c.startswith("19:") and c != "19:0" for c in ccs[1]), ccs)

# ------------------------------------------------------------------------------ the report --
# pooled copies: a note deleted from one copy in the score is gone from the other's MIDI too; that
# copy's score drops it (nothing left on the score that can't be selected)
POOL = """
local Q = 960
local function line(ps) local o = {} for i, p in ipairs(ps) do o[#o + 1] = { (i - 1) * Q, i * Q, p, false } end return o end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 2, notes = line({ 72, 74, 76, 77 }), ccs = {} },
                                         { pos = 2, len = 2, notes = line({ 72, 74, 76, 77 }), ccs = {} } } } }, { 1 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
s = Session(POOL)
s.click(heads(s)[2])
s.keys(DELETE)
piano_roll(s, "table.remove(N, 3)", item=2)                  # REAPER takes it out of the pooled copy too
got = [n for n in shown(s) if n[2] == E5]
check("pooled copy: E5 deleted in the first, gone from the second's MIDI: no E5 left on the score", got == [], got)
check("...and every note on the score can be selected", all(n[4] for n in shown(s)), shown(s))

# a score edit after a piano-roll delete doesn't bring the deleted note back
s = Session(SETUP)
piano_roll(s, "table.remove(N, 3)")
s.click(heads(s)[0])
s.keys(UP, cap=8)                                    # Shift+Up: a semitone
check("a score edit after a note was deleted in the MIDI: it stays deleted", not [n for n in shown(s) if n[2] == E5]
      and not [m for m in midi(s) if m[2] == E5], shown(s))

# ------------------------------------------------------------------- split and glued items --
# REAPER gives an item split off another (or glued from others) a copy of the MIDI but none of the
# Score Editor's data: what the track's other takes wrote for those notes (written values,
# spellings, staccato lengths) comes along, so the score doesn't change
ITEMS = """
function MOCK_split(tr, i, at)          -- item i of track tr split at `at` seconds: the right part a new item
  local it = tr.items[i]
  local off = (at - it.pos) * 1920      -- (120 bpm: 2 QN a second, 960 ppq)
  local right = { pos = at, len = it.pos + it.len - at, notes = {}, ccs = {}, track = tr }
  right.take = { item = right }
  local keep, keepcc = {}, {}
  for _, n in ipairs(it.notes) do
    if n[1] >= off then right.notes[#right.notes + 1] = { n[1] - off, n[2] - off, n[3], false, n[5] } else keep[#keep + 1] = n end
  end
  for _, c in ipairs(it.ccs) do
    if c[1] >= off - 1 then right.ccs[#right.ccs + 1] = { c[1] - off, c[2], c[3], c[4] } else keepcc[#keepcc + 1] = c end
  end
  it.notes, it.ccs, it.len = keep, keepcc, at - it.pos
  table.insert(tr.items, i + 1, right)
  MOCK.state_count = MOCK.state_count + 1
end
function MOCK_glue(tr, i)               -- items i and i + 1 glued: one new item
  local a, b = tr.items[i], tr.items[i + 1]
  local g = { pos = a.pos, len = b.pos + b.len - a.pos, notes = {}, ccs = {}, track = tr }
  g.take = { item = g }
  local off = (b.pos - a.pos) * 1920
  for _, n in ipairs(a.notes) do g.notes[#g.notes + 1] = { n[1], n[2], n[3], false, n[5] } end
  for _, n in ipairs(b.notes) do g.notes[#g.notes + 1] = { n[1] + off, n[2] + off, n[3], false, n[5] } end
  for _, c in ipairs(a.ccs) do g.ccs[#g.ccs + 1] = c end
  for _, c in ipairs(b.ccs) do g.ccs[#g.ccs + 1] = { c[1] + off, c[2], c[3], c[4] } end
  tr.items[i] = g
  table.remove(tr.items, i + 1)
  MOCK.state_count = MOCK.state_count + 1
end
"""


def score(s, track=1):
    """the score's notes with their spellings: (start, length, pitch, differs, spelled step)"""
    return [(n["s"], n["e"] - n["s"], n["p"], n["d"], n["sp"]) for n in to_py(s.lua.eval(
        f'(function() local o = {{}} for _, n in ipairs((require("score_reads").notes(0, MOCK.tracks[{track}]))) do '
        f'o[#o + 1] = {{ s = n.s, e = n.e, p = n.p, d = n.diff or false, sp = n.spell or -1 }} end return o end)()')) or []]


def prepared():
    """bar 2 played freely in the MIDI (G5 late, A5 short, B5 soft), A5 spelled G##, C6 staccato"""
    s = Session(SETUP + ITEMS)
    piano_roll(s, "N[5][1] = 3870; N[6][2] = 5300; N[7][5] = 60")
    s.lua.execute('MOCK.tracks[1].items[1].take.ext["P_EXT:ScoreEditor.spell"] = "4800:81:4"; MOCK.state_count = MOCK.state_count + 1')
    s.idle(3)
    s.click(heads(s)[7])
    menu_pick(s, heads(s)[7], "Articulation", "Staccato")
    s.keys(27)                                           # (deselect: left of the pages is the note palette)
    return s


def restart(s):
    s.lua.execute('for k in pairs(package.loaded) do if k:find("^score%.") then package.loaded[k] = nil end end')
    s.lua.execute(f"local f = assert(loadfile([[{SCRIPT}]])); f()")
    s.idle(4)


s = prepared()
before = score(s)
check("prepared: bar 2 written as before, its played notes differing, A5 spelled G##, C6 a staccato quarter",
      [n[:3] for n in before] == [w[:3] for w in WRITTEN] and [n[3] for n in before] == [False] * 4 + [True, True, True, False]
      and before[5][4] == 4, before)
s.lua.execute("MOCK_split(MOCK.tracks[1], 1, 2.0)")         # split at bar 2
s.idle(3)
after = score(s)
check("split at bar 2: the score is unchanged (bar 2's written values, the spelling, the staccato: all kept)",
      after == before, after)
check("...the new item got them as its own (its written layer, spellings, staccato length)",
      layer(s, item=2)[:3] == ["0:79:960:100", "960:81:960:100", "1920:83:960:100"]
      and s.lua.eval("MOCK.tracks[1].items[2].take.ext['P_EXT:ScoreEditor.spell']") == "960:81:4"
      and s.lua.eval("MOCK.tracks[1].items[2].take.ext['P_EXT:ScoreEditor.written']") == "2880:84:960:480",
      (layer(s, item=2), s.lua.eval("MOCK.tracks[1].items[2].take.ext['P_EXT:ScoreEditor.spell']"),
       s.lua.eval("MOCK.tracks[1].items[2].take.ext['P_EXT:ScoreEditor.written']")))
s.lua.execute("MOCK_glue(MOCK.tracks[1], 1)")               # and glued back into one
s.idle(3)
check("glued back into one item: the score is unchanged still", score(s) == before, score(s))

s = prepared()
before = score(s)
s.lua.execute("MOCK.max_frames = 0")                         # (the editor closed: nothing runs)
s.lua.execute("MOCK_split(MOCK.tracks[1], 1, 2.0)")
s.lua.execute("MOCK.max_frames = 1000000")
restart(s)
check("split while the editor is closed, then opened: the score is unchanged", score(s) == before, score(s))

s = Session(SETUP + ITEMS)
piano_roll(s, "table.insert(N, { 7680, 8640, 86, false, 90 })")   # (a note past the item, for the new one)
s.lua.execute("""local tr = MOCK.tracks[1]
  local it = { pos = 4.0, len = 2, notes = { { 0, 480, 88, false, 77 } }, ccs = {}, track = tr }
  it.take = { item = it }; table.insert(tr.items, it); MOCK.state_count = MOCK.state_count + 1""")
s.idle(3)
check("a new item with notes nobody wrote: in the score as it plays",
      layer(s, item=2) == ["0:88:480:77"], layer(s, item=2))

# A take's Score Editor data is kept between readings while only the editor changed anything
# (score_core/src/reads.rs, was score/source.lua's data_of): read again where it wrote, and all of it after anything else (an
# undo, another script: the state count moved)
TWO = """
require("score_undo")                             -- (the test's own edits as steps the editor keeps)
local Q = 960
local a, b = {}, {}
for i = 0, 15 do a[#a + 1] = { i * Q, (i + 1) * Q, 61, false }; b[#b + 1] = { i * Q, (i + 1) * Q, 66, false } end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 16, notes = a } } }, { name = "Oboe", items = { { pos = 0, len = 16, notes = b } } } }, {})
MOCK.ext["ScoreEditor/page"] = "1"
"""
s = Session(TWO)
s.idle(4)
s.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "st" then ST = v end end')
# (the reads of a take's data counted where the core makes them: REAPER's own function, reads.rs)
s.lua.execute('READS = 0; local f = reaper.__native.GetSetMediaItemTakeInfo_String; '
              'reaper.__native.GetSetMediaItemTakeInfo_String = function(t, k, v, set) if not set then READS = READS + 1 end; return f(t, k, v, set) end')
def step(name):                                              # (the first note's letter: 0 C# as read, 1 Db respelled)
    return s.lua.eval('(function() for _, h in ipairs(require("score_query").notes(ST.layout, {})) do '
                      'if ST.layout.staves[h.staff].name == "%s" and h.ev.tick == 0 then return h.note.step end end end)()' % name)
def reads():
    n = s.lua.eval("READS")
    s.lua.execute("READS = 0")
    return n
OUTSIDE = 'local take = MOCK.tracks[%d].items[1].take; take.ext = take.ext or {}; take.ext["P_EXT:ScoreEditor.spell"] = "%s"; MOCK.state_count = MOCK.state_count + 1'
first = step("Flute")
s.lua.execute(OUTSIDE % (1, "0:61:1"))
s.idle(3)
out1, r_out = step("Flute"), reads()
s.lua.execute(OUTSIDE % (1, "0:61:0"))
s.idle(3)
out2 = step("Flute")
reads()
s.lua.execute("""reaper.Undo_BeginBlock2(0)
  reaper.GetSetMediaItemTakeInfo_String(MOCK.tracks[1].items[1].take, "P_EXT:ScoreEditor.spell", "0:61:1", true)
  reaper.Undo_EndBlock2(0, "Score Editor: respell", -1)
  MOCK.reread()""")
s.idle(3)
own, r_own = step("Flute"), reads()
s.lua.execute(OUTSIDE % (2, "0:66:3"))
s.idle(3)
check("a take's data changed outside the editor (an undo, a script): read; changed by the editor itself: read too, "
      "the other takes' kept (fewer reads)",
      (first, out1, out2, own) == (0, 1, 0, 1) and r_own < r_out and step("Oboe") == 3 and step("Flute") == 1,
      (first, out1, out2, own, r_out, r_own, step("Oboe")))

print("FAILS:", fails)
sys.exit(1 if fails else 0)
