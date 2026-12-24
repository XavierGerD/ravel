"""Bugs noted in docs/ROADMAP.md and fixed 2026-12-24 (their numbers with each check): two voices' own lanes when
bars are copied, notes entered, heard and pushed; undo steps; tempos; exports; what's under the mouse.

usage: python tests/test_noted_bugs.py"""
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
sys.path.insert(0, str(Path(__file__).parent.parent / "tools"))
from luaenv import to_py  # noqa: E402
from test_editing import Session  # noqa: E402

fails = 0


def check(label, ok, detail=""):
    global fails
    fails += not ok
    print(("PASS " if ok else "FAIL ") + label + (f"  ({detail})" if detail != "" and not ok else ""))


def session(notes, ccs="", more="", length=16):
    s = Session('MOCK.setup({ { name = "Flute", items = { { pos = 0, len = %g, notes = { %s }, ccs = { %s } } } } }, {})\n' % (length, notes, ccs)
                + 'MOCK.ext["ScoreEditor/no_smooth"] = "1"\nMOCK.tracks[1].ext = { ["P_EXT:ScoreEditor.midi_profile"] = "Sample" }\n' + more)
    s.idle(3)
    s.lua.execute("""for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end
      if n == "PV" then MOCK.PV = v elseif n == "st" then MOCK.ST = v end end
    function PICK(want)
      for _, n in ipairs(MOCK.tracks[1].items[1].notes) do n[4] = want[n[1] .. ":" .. n[3]] or false end
      MOCK.state_count = (MOCK.state_count or 1) + 1
    end""")
    return s


def pick(s, *keys):
    s.lua.execute("PICK({ %s })" % ", ".join(f'["{k}"] = true' for k in keys))
    s.idle(3)


def act(s, name, facts=""):
    """an act's undo steps"""
    n = len(undos(s))
    s.frame(f'MOCK.PV.act("{name}", {{ {facts} }})')
    s.idle(3)
    return undos(s)[n:]


def undos(s):
    return [u.replace("Score Editor: ", "") for u in to_py(s.mock.undo) or []]


def notes(s):
    return sorted((n[0], n[1], n[2], n[5] if len(n) > 5 and n[5] else 0) for n in to_py(s.lua.eval("MOCK.tracks[1].items[1].notes")))


def lane(s, cc, chan):
    return sorted((round(c[0]), c[2]) for c in to_py(s.lua.eval("MOCK.tracks[1].items[1].ccs")) or [] if c[1] == cc and (c[4] if len(c) > 4 and c[4] else 0) == chan)


def ext(s, k):
    return s.lua.eval(f'(MOCK.tracks[1].items[1].take.ext or {{}})["P_EXT:ScoreEditor.{k}"]') or ""


# two voices, a bar and a half: voice 1 (channel 1) quarters, voice 2 (channel 2) quarters under them
V1 = ", ".join(f"{{ {i * 960}, {i * 960 + 960}, {76 + i % 3}, false, 100, 0 }}" for i in range(4))
V2 = ", ".join(f"{{ {i * 960}, {i * 960 + 960}, {60 + i % 3}, false, 90, 1 }}" for i in range(4))
STACC = 'name = "staccato", states = { { 15, 3 } }'

# 229: Push to MIDI goes by each note's own voice
s = session(V1 + ", " + V2)
pick(s, "960:61")
act(s, "artic", STACC)
is_short = lambda: [(n[2], n[1] - n[0]) for n in notes(s) if n[0] == 960]
check("a staccato on voice 2's note alone: it's short, voice 1's isn't", is_short() == [(61, 480), (77, 960)], is_short())
s.lua.execute("for _, n in ipairs(MOCK.tracks[1].items[1].notes) do if n[1] == 960 then n[2] = 1700 end end MOCK.state_count = MOCK.state_count + 1; MOCK.ext['ScoreEditor/link'] = 'push'")
pick(s, "960:61", "960:77")
act(s, "push", "say = true")
check("229: pushed, notes of both voices selected: each as its own voice has it", is_short() == [(61, 480), (77, 960)], is_short())
s.lua.execute("MOCK.ext['ScoreEditor/link'] = ''")

# 227 and 228: bars copied with both voices' lanes; a second voice's note with its text
pick(s, "0:60")
act(s, "custom", 'text = "dolce", effect = "none"')
s.frame('require("score.editor").bars({ op = "select", staff = 1, bar = 0, extend = false })')
s.idle(3)
s.frame('MOCK.PV.act("copy")')
s.frame('require("score.editor").bars({ op = "select", staff = 1, bar = 2, extend = false })')
s.idle(3)
act(s, "paste")
at = 2 * 3840
check("227: the bar pasted has voice 2's staccato, on it alone", (at + 959, 3) in lane(s, 15, 1) and (at + 959, 3) not in lane(s, 15, 0)
      and [(n[2], n[1] - n[0]) for n in notes(s) if n[0] == at + 960] == [(61, 480), (77, 960)], (lane(s, 15, 0), lane(s, 15, 1)))
s.frame('require("score.editor").bars({ op = "clear" })')
pick(s, "0:60")
s.frame('MOCK.PV.act("copy")')
pick(s, f"{at + 2880}:60")
act(s, "paste")
check("228: a second voice's note copied alone: its text goes with it", ext(s, "custom_marks").count("dolce") == 3, ext(s, "custom_marks"))

# 225: a note entered in voice 2, between two staccato ones, is plain; voice 1's lanes left alone
s = session("{ 0, 960, 60, false, 90, 1 }, { 1920, 2880, 62, false, 90, 1 }, " + V1)
for keys in (("0:60", "1920:62"), ("960:77",)):
    pick(s, *keys)
    act(s, "artic", STACC)
s.lua.execute("PICK({})")
s.idle(2)
before = lane(s, 15, 0)
pick(s, "0:76")                                     # (a note of voice 1 selected: not whose lanes count)
s.frame('MOCK.PV.act("input")')
s.lua.execute("MOCK.ST.voice, MOCK.ST.caret = 2, 960")
s.idle(2)
act(s, "letter", 'letter = "D"')
got = [(n[1] - n[0]) for n in notes(s) if n[0] == 960 and n[3] == 1]
check("225: a note entered in voice 2 is plain in voice 2's lanes, voice 1's as they were", got == [960] and lane(s, 15, 0) == before
      and [v for t, v in lane(s, 15, 1) if t <= 960][-1:] == [0], (got, before, lane(s, 15, 0), lane(s, 15, 1), notes(s)))

# 221: each voice's note clicked is heard with its own articulations
s = session(V1 + ", " + V2)
pick(s, "960:61")
act(s, "artic", STACC)
s.lua.execute("PICK({})")
s.idle(3)


heads = s.heads()
got = {}
for xy in heads:
    s.lua.execute("MOCK.stuffed = {}")
    s.click(xy)
    s.idle(3)
    sent = to_py(s.lua.eval("MOCK.stuffed")) or []
    for p in [c[3] for c in sent if c[2] == 0x90]:
        got.setdefault(p, []).append([c[4] for c in sent if c[2] == 0xB0 and c[3] == 15][:1])
check("221: voice 2's staccato note heard so, voice 1's at the same beat not", got.get(61, [])[:1] == [[3]] and all(v in ([], [0]) for v in got.get(77, [[9]])), got)

# 219: X on an articulation: not the one of a note held into its chord
s = session("{ 0, 1920, 60, false, 100, 0 }, { 960, 1920, 64, false, 100, 0 }")
pick(s, "0:60", "960:64")
act(s, "artic", 'name = "accent", states = { { 25, 8 } }')
s.lua.execute("PICK({})")
s.idle(3)
s.frame("""for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {})) do if m.kind == "artic" and m.tick == 960 then MOCK.ST.sel_mark = m end end""")
s.keys(ord("x"))
s.idle(3)
check("219: X on an accent: only the chord struck there", ext(s, "notation").count(":") > 0 and "960" in ext(s, "notation") and not ext(s, "notation").startswith("0"), ext(s, "notation"))

# 222: a marking that plays something is one step
s = session(V1)
pick(s, "0:76")
got = act(s, "custom", 'text = "dolce p", effect = "p"')
check("222: a custom marking and the dynamic it plays: one undo step", got == ["custom marking dolce p"] and "dolce p" in ext(s, "custom_marks"), got)

# 231, 230: an instrument renamed, lyrics typed: one step each
n = len(undos(s))
s.lua.execute('MOCK.user_input = "Oboe"')
guid = s.lua.eval("reaper.GetTrackGUID(MOCK.tracks[1])")
s.frame(f'MOCK.PV.act("setup_name", {{ track = "{guid}", typed = {{ "Oboe" }} }})')
s.idle(3)
check("231: an instrument renamed: an undo step", undos(s)[n:] == ["rename instrument"] and s.lua.eval("MOCK.tracks[1].name") == "Oboe", undos(s)[n:])
pick(s, "0:76")
n = len(undos(s))
s.frame('MOCK.PV.act("lyric_start")')
for c in "la":
    s.keys(ord(c))
    s.idle(2)
during = undos(s)[n:]
s.keys(27)
s.idle(3)
lyr = s.lua.eval('MOCK.tracks[1].ext["P_EXT:ScoreEditor.lyrics"]') or ""
check("230: a syllable typed: no step for each letter, one at the end", during == [] and undos(s)[n:] == ["lyrics"] and "la" in lyr, (during, undos(s)[n:], lyr))

# 223: the beat a tempo is typed in, in its step
flags = lambda: to_py(s.lua.eval("MOCK.undo_flags"))[-1]
got = act(s, "tempo", 'm = 1, typed = { "q.", "60" }')
check("223: a tempo in dotted quarters: one step, with the project's data", len(got) == 1 and flags() & 8 == 8 and s.lua.eval('MOCK.projext["ScoreEditor/tempo_beats"]'), (got, flags()))

# 234, 235: an export over a file already there asks; a name with a dot keeps it
with tempfile.TemporaryDirectory(prefix="export_") as d:
    s = session(V1)
    s.frame(f'MOCK.PV.act("export_to", {{ typed = "{d}/Dr.Gradus|svg", pdf = false }})')
    s.idle(2)
    first = sorted(p.name for p in Path(d).iterdir())
    Path(d, "Dr.Gradus.svg").write_text("mine")
    s.frame(f'MOCK.PV.act("export_to", {{ typed = "{d}/Dr.Gradus|svg", pdf = false }})')
    s.idle(2)
    kept, said = Path(d, "Dr.Gradus.svg").read_text() == "mine", s.lua.eval("MOCK.ST.said and MOCK.ST.said.text") or ""
    s.keys(13)
    s.idle(2)
    check("235: a name with a dot keeps it", first == ["Dr.Gradus.svg"], first)
    check("234: a file already there: asked first, replaced on yes", kept and "is there already" in said and Path(d, "Dr.Gradus.svg").read_text() != "mine", (kept, said))

# 218: dynamics played by velocity: voice 2's reach its own notes only; its notes before any of its own follow voice 1's
s = session(V1 + ", " + V2)
s.lua.execute('MOCK.tracks[1].ext["P_EXT:ScoreEditor.midi_profile"] = nil')   # (no profile: the notes' velocities)
s.lua.execute("MOCK.state_count = (MOCK.state_count or 1) + 1")
s.idle(3)


def put(key, name):
    pick(s, key)
    act(s, "dynamic", f'name = "{name}"')
    return vels2()


def vels2():
    ns = sorted(to_py(s.lua.eval("MOCK.tracks[1].items[1].notes")))
    return [[n[4] for n in ns if (n[5] or 0) == c] for c in (0, 1)]


got = [vels2(), put("1920:62", "ff"), put("0:76", "p"), put("1920:78", "f")]
check("218: a dynamic of voice 2: its notes alone", got[1] == [[100] * 4, [90, 90, 112, 112]], got)
check("218: one of voice 1: voice 2's notes too, up to its own first dynamic", got[2] == [[49] * 4, [49, 49, 112, 112]]
      and got[3] == [[49, 49, 96, 96], [49, 49, 112, 112]], got)

# 114: a note moved onto another of its pitch: both kept, on two channels of one voice, two heads on one stem
def chans():
    return sorted((n[0], n[2], n[5] or 0, bool(n[3])) for n in to_py(s.lua.eval("MOCK.tracks[1].items[1].notes")))


def drawn():
    """the notes at beat 1 as drawn: { x, pitch }, and how many events they're in"""
    return to_py(s.lua.eval("""(function() local o, evs = {}, {}
      for _, h in ipairs(require("score_query").notes(MOCK.ST.layout, { ids = true })) do
        if h.ev.tick == 0 then o[#o + 1] = { math.floor((h.x or h.x1) * 100), h.note.pitch } end end
      table.sort(o, function(a, b) return a[1] < b[1] end) return o end)()"""))


s = session("{ 0, 960, 72, false, 100, 0 }, { 0, 960, 74, false, 80, 0 }, { 960, 1920, 72, false, 100, 0 }")
pick(s, "0:72")
act(s, "transpose", "by = 2")
got, seen = chans(), drawn()
check("114: both notes kept, the one moved on channel 15, selected", got == [(0, 74, 0, False), (0, 74, 14, True), (960, 72, 0, False)], got)
check("114: two noteheads side by side", len(seen) == 2 and seen[0][1] == seen[1][1] == 74 and seen[1][0] - seen[0][0] > 80, seen)
act(s, "transpose", "by = 2")
check("114: moved on: back on the voice's channel, the other as it was", chans() == [(0, 74, 0, False), (0, 76, 0, True), (960, 72, 0, False)], chans())
act(s, "transpose", "by = -2")
pick(s, "0:74")                                        # (both of them)
act(s, "transpose", "by = -1")
check("114: moved together: still two", chans()[:2] == [(0, 73, 0, True), (0, 73, 14, True)], chans())
s.idle(5)
check("114: read again: still two in the score", len(drawn()) == 2, drawn())
s = session("{ 0, 3840, 72, false, 100, 0 }, { 960, 1920, 74, false, 80, 0 }")
pick(s, "960:74")
act(s, "transpose", "by = -2")
got = [(n[0], n[1], n[2], n[5] or 0) for n in sorted(to_py(s.lua.eval("MOCK.tracks[1].items[1].notes")))]
check("114: onto a held note: it isn't cut short", got == [(0, 3840, 72, 0), (960, 1920, 72, 14)], got)
s = session("{ 0, 960, 72, false, 100, 1 }, { 0, 960, 74, false, 80, 1 }, { 0, 960, 79, false, 80, 0 }")
pick(s, "0:72")
act(s, "transpose", "by = 2")
check("114: in voice 2: on channel 16, still voice 2", chans() == [(0, 74, 1, False), (0, 74, 15, True), (0, 79, 0, False)], chans())

# 237: the editor closed while bars play alone: the tracks' solos as they were
s = Session('MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 8, notes = { %s }, ccs = {} } } }, { name = "Oboe", items = {} } }, {})\nMOCK.ext["ScoreEditor/no_smooth"] = "1"\n' % V1)
s.idle(3)
s.frame('require("score.editor").bars({ op = "select", staff = 1, bar = 0, extend = false })')
s.lua.execute("MOCK.playing = true")
s.idle(3)
solo = lambda: s.lua.eval("reaper.GetMediaTrackInfo_Value(MOCK.tracks[1], 'I_SOLO')")
on = solo()
s.lua.execute("MOCK.atexit()")
check("237: closed while its bars play: not soloed any more", on == 2 and solo() == 0, (on, solo()))

print("FAILS:", fails)
sys.exit(1 if fails else 0)
