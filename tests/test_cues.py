"""Cue notes (core/score_core/src/cues.rs): the flute's line written small in the oboe's part over the bars before
its entrance, from the bar menu; labelled; not in the score, nor in the oboe's MIDI; kept with the track, so read
again when the project is opened again; taken away, and undone.

usage: python tests/test_cues.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
sys.path.insert(0, str(Path(__file__).parent.parent / "tools"))
from luaenv import to_py  # noqa: E402
from test_editing import NOTEHEADS, SCORE_LEFT, Session  # noqa: E402

fails = 0


def check(label, ok, detail=""):
    global fails
    fails += not ok
    print(("PASS " if ok else "FAIL ") + label + (f"  ({detail})" if detail and not ok else ""))


# eight bars: the flute plays eighths in bars 2 and 3; the oboe rests until its whole note in bar 4
SETUP = """local fl, ob = {}, {}
for k = 0, 15 do fl[#fl + 1] = { 3840 + k * 480, 3840 + (k + 1) * 480, 72 + k % 5, false, 100, 0 } end
ob[1] = { 11520, 15360, 69, false, 100, 0 }
local function item(notes) return { { pos = 0, len = 16, notes = notes, ccs = {} } } end
MOCK.setup({ { name = "Flute", items = item(fl) }, { name = "Oboe", items = item(ob) } }, { 1 })
MOCK.ext["ScoreEditor/no_smooth"] = "1" """
CAPTURE = """for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end
  if n == "PV" then MOCK.PV = v elseif n == "st" then MOCK.ST = v end end"""


def session(extra=""):
    s = Session(SETUP + extra)
    s.idle(3)
    s.lua.execute(CAPTURE)
    return s


def act(s, name, facts):
    n = len(to_py(s.mock.undo) or [])
    s.frame(f'MOCK.PV.act("{name}", {facts})')
    s.idle(2)
    return [u.replace("Score Editor: ", "") for u in (to_py(s.mock.undo) or [])[n:]]


def drawn(s, glyphs=False):
    """a frame's noteheads (their sizes, left to right; glyphs: with their glyphs) and its texts"""
    s.idle()
    s.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
    ops = [o for o in to_py(s.mock.ops) or [] if o["op"] == "text" and o["x"] > SCORE_LEFT]
    heads = sorted((o for o in ops if o["face"] == "Leland" and o["s"] in NOTEHEADS), key=lambda o: o["x"])
    return [(round(o["size"], 1), o["s"]) if glyphs else round(o["size"], 1) for o in heads], [o["s"] for o in ops if o["face"] != "Leland"]


def kept(s):
    return s.lua.eval('MOCK.tracks[2].ext["P_EXT:ScoreEditor.cues"]') or ""


def oboe_midi(s):
    return to_py(s.lua.eval("(function() local o = {} for _, n in ipairs(MOCK.tracks[2].items[1].notes) do o[#o + 1] = { n[1], n[2], n[3] } end return o end)()"))


def menu(s, m, choice):
    """bar m's (0-based) menu on the oboe's staff, an item of it picked (its labels' path): its text, the steps added"""
    n = len(to_py(s.mock.undo) or [])
    s.lua.execute(f"MOCK.last_menu = nil; MOCK.menu_choice = {choice!r}")
    s.frame(f'MOCK.PV.act("bar_menu", {{ m = {m}, x = MOCK.ST.layout.measures[{m + 1}].x + 1, staff = 1 }})')
    s.idle()
    s.lua.execute("MOCK.menu_choice = 0")
    return s.mock.last_menu or "", [u.replace("Score Editor: ", "") for u in (to_py(s.mock.undo) or [])[n:]]


s = session()
midi = oboe_midi(s)
text, _ = menu(s, 1, 0)
check("the score's bar menu: no cue to make there", "Cue from" not in text, text)
act(s, "show_part", "{ tracks = { 1 } }")
heads, _ = drawn(s)
normal = heads[0] if heads else None
check("the oboe's part: its own note only", len(heads) == 1, heads)
text, undo = menu(s, 1, "Cue from>Flute")
check("its bar menu: a cue from the other instrument, and taken away", ">Cue from|<Flute|Remove cues from these bars" in text, text)
heads, texts = drawn(s)
small = [h for h in heads if h < normal]
check("Cue from > Flute on bar 2: one step, kept with the oboe's track",
      undo == ["cue from Fl."] and kept(s) == "4:8:{guid-1};", (undo, kept(s)))
check("...the flute's 8 eighths of bar 2 written small, about 0.5 of a note's size, the oboe's own as it was",
      len(small) == 8 and all(abs(h / normal - 0.5) < 0.05 for h in small) and len(heads) == 9, heads)
check("...labelled with the flute's abbreviation", texts.count("Fl.") == 1, texts)
got = act(s, "cue", "{ s1 = 1, s2 = 1, m1 = 1, m2 = 2, from = { 0 } }"), kept(s), drawn(s)[0]
check("over bars 2 and 3: the one there made one with it, bar 3's eighths too",
      got[0] == ["cue from Fl."] and got[1] == "4:12:{guid-1};" and len([h for h in got[2] if h < normal]) == 16, got)
check("...never the oboe's MIDI", oboe_midi(s) == midi, oboe_midi(s))
measures = to_py(s.lua.eval("(function() local o = {} for i, m in ipairs(MOCK.ST.layout.measures) do o[i] = m.multi or 0 end return o end)()"))
check("...its bars not in a multi-bar rest, the empty ones after the entrance still one", measures[1:3] == [0, 0] and measures[4] == 4, measures)



def page_setup(s, typed=None):
    """Page setup, this typed in it (None: cancelled): what it offered, what it said, the steps added"""
    n = len(to_py(s.mock.undo) or [])
    s.lua.execute("MOCK.last_input = nil; MOCK.user_input = " + ("nil" if typed is None else f"[[{typed}]]"))
    s.frame('MOCK.PV.act("page_setup")')
    s.lua.execute("MOCK.user_input = nil")
    s.idle()
    said = s.lua.eval('(function() local d = MOCK.ST.dialog; local e = d and d.error or ""; if d then require("score.editor").dialog({ op = "close" }) end return e end)()') or ""
    return s.lua.eval("MOCK.last_input and MOCK.last_input.defaults") or "", said, [u.replace("Score Editor: ", "") for u in (to_py(s.mock.undo) or [])[n:]]


offered, _, _ = page_setup(s)
check("Page setup: the cue notes' size, 0.5 unless set", offered.endswith("|0.5"), offered)
_, said, _ = page_setup(s, "7|0|3|||0.6")
heads, _ = drawn(s)
check("...0.6 typed: kept with the project and for new ones, the cue drawn that size",
      s.lua.eval('MOCK.projext["ScoreEditor/cue_scale"]') == "0.6" and s.lua.eval('MOCK.ext["ScoreEditor/cue_scale"]') == "0.6"
      and len([h for h in heads if abs(h / normal - 0.6) < 0.05]) == 16, (said, heads))
_, said, _ = page_setup(s, "7|0|3|||5")
check("...5: said, and left as it was", said.startswith("Enter the cue notes' size") and s.lua.eval('MOCK.projext["ScoreEditor/cue_scale"]') == "0.6", said)
page_setup(s, "7|0|3|||0.5")

act(s, "show_part", "{ tracks = {} }")
heads, texts = drawn(s)
check("the score: no cue", len(heads) == 17 and len(set(heads)) == 1 and "Fl." not in texts, (heads, texts))

# the project opened again: what the track keeps
saved = kept(s)
s = session(f"""MOCK.tracks[2].ext["P_EXT:ScoreEditor.cues"] = "{saved}"; MOCK.projext["ScoreEditor/part"] = "{{guid-2}}" """)
heads, texts = drawn(s)
check("opened again with the oboe's part: the cue as it was", len([h for h in heads if h < max(heads)]) == 16 and "Fl." in texts, (heads, texts))

# the flute's line edited: the cue follows it
s.frame('table.remove(MOCK.tracks[1].items[1].notes, 1); MOCK.reread()')
s.idle(2)
heads, _ = drawn(s)
check("a note of the flute's taken out: the cue one note less", len([h for h in heads if h < max(heads)]) == 15, heads)

text, undo = menu(s, 2, "Remove cues from these bars")
heads, _ = drawn(s)
check("Remove cues from bar 3: bar 2's kept", undo == ["remove cues"] and kept(s) == "4:8:{guid-1};" and len(heads) == 1 + 7, (undo, kept(s), heads))
act(s, "cue", "{ s1 = 1, s2 = 1, m1 = 0, m2 = 7, from = {} }")
heads, texts = drawn(s)
check("...and from every bar: none left", kept(s) == "" and len(heads) == 1 and "Fl." not in texts, (kept(s), heads))
s.keys(26)
s.idle(2)
check("undone: bar 2's again", kept(s) == "4:8:{guid-1};" and len(drawn(s)[0]) == 8, kept(s))

# the flute in two voices in bar 2: its eighths over two half notes on C, its second voice (channel 2)
s = session("""for h = 0, 1 do table.insert(MOCK.tracks[1].items[1].notes, { 3840 + h * 1920, 3840 + (h + 1) * 1920, 60, false, 100, 1 }) end
MOCK.reread()""")
act(s, "show_part", "{ tracks = { 1 } }")
text, undo = menu(s, 1, "Cue from>Flute")
check("an instrument in two voices: both cued, or either", ">Cue from|Flute|Flute (upper voice)|<Flute (lower voice)|Remove cues" in text, text)
heads, _ = drawn(s)
check("...both: its eighths and the two half notes on C, not C in every eighth",
      undo == ["cue from Fl."] and kept(s) == "4:8:{guid-1};" and len([h for h in heads if h < max(heads)]) == 10, (undo, kept(s), heads))
halves = [size for size, g in drawn(s, glyphs=True)[0] if g == "\ue0a3"]
check("...the C two half notes, small", len(halves) == 2 and all(h < max(heads) for h in halves), halves)
_, undo = menu(s, 1, "Cue from>Flute (upper voice)")
heads, _ = drawn(s)
check("the upper voice only: kept as such, its 8 eighths", undo == ["cue from Fl. (upper voice)"] and kept(s) == "4:8:{guid-1}:1;"
      and len([h for h in heads if h < max(heads)]) == 8, (undo, kept(s), heads))
_, undo = menu(s, 1, "Cue from>Flute (lower voice)")
heads, _ = drawn(s)
check("the lower voice only: its two half notes", undo == ["cue from Fl. (lower voice)"] and kept(s) == "4:8:{guid-1}:2;"
      and len([h for h in heads if h < max(heads)]) == 2, (undo, kept(s), heads))

print("FAILS:", fails)
sys.exit(1 if fails else 0)
