"""Drum sets (ROADMAP 191): the drums written where General MIDI's go, their heads and signs; put in by clicks
and letters; moved from drum to drum; their note's menu (another drum, the MIDI note written otherwise, kept with
the track); hands and feet in two voices; MusicXML; undone.

usage: python tests/test_drums.py [folder to keep the score's SVG in]"""
import re
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
sys.path.insert(0, str(Path(__file__).parent.parent / "tools"))
from luaenv import to_py  # noqa: E402
from test_editing import Session, SCORE_LEFT, frame_ops_e, music_center  # noqa: E402

fails = 0
folder = Path(sys.argv[1] if len(sys.argv) > 1 else tempfile.mkdtemp())


def check(label, ok, detail=""):
    global fails
    fails += not ok
    print(("PASS " if ok else "FAIL ") + label + (f"  ({detail})" if detail and not ok else ""))


CAPTURE = """for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end
  if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end"""
GLYPHS = {"\ue0a4": "black", "\ue0a9": "x", "\ue0db": "diamond", "\ue0d9": "half diamond", "\ue0be": "triangle", "\ue0b3": "circle x", "\ue5e7": "open"}
NAMES = {"\ue0a4": "noteheadBlack", "\ue0a9": "noteheadXBlack", "\ue0db": "noteheadDiamondBlack"}


def session(notes, name="Drum Kit"):
    rows = ", ".join(f"{{ {a}, {b}, {p}, false, 100, {c} }}" for a, b, p, c in notes)
    s = Session(f"""MOCK.setup({{ {{ name = "{name}", items = {{ {{ pos = 0, len = 8, notes = {{ {rows} }}, ccs = {{}} }} }} }} }}, {{ 1 }})
MOCK.ext["ScoreEditor/no_smooth"] = "1" """)
    s.idle(3)
    s.lua.execute(CAPTURE)
    return s


def drawn(s):
    """the drums' glyphs, left to right, top to bottom: (kind, centre x, y)"""
    ops = [o for o in frame_ops_e(s) if o["op"] == "text" and o.get("face") == "Leland" and o["s"] in GLYPHS and o["x"] > SCORE_LEFT]
    return sorted(((GLYPHS[o["s"]], *music_center(o, NAMES.get(o["s"], "noteheadBlack"))) for o in ops), key=lambda g: (round(g[1] / 8), g[2]))


def act(s, name, facts="{}"):
    n = len(to_py(s.mock.undo) or [])
    s.frame(f'MOCK.PV.act("{name}", {facts})')
    s.idle(2)
    return [u.replace("Score Editor: ", "") for u in (to_py(s.mock.undo) or [])[n:]]


def midi(s):
    return [(n[1], n[3], n[6] or 0) for n in s.lua.eval("MOCK.tracks[1].items[1].notes").values()]


def vels(s):
    """the notes' velocities, in time order"""
    return [n[1] for n in sorted((n[1], n[5]) for n in s.lua.eval("MOCK.tracks[1].items[1].notes").values())]


def kept(s):
    return s.lua.eval("MOCK.tracks[1].ext and MOCK.tracks[1].ext['P_EXT:ScoreEditor.drum_map']") or ""


def menu(s, xy, label=None):
    """the menu of the note at xy: its text; an item of it picked (the first one with this label after `label[0]`)"""
    s.lua.execute("MOCK.last_menu = nil; MOCK.menu_choice = 0")
    s.click(xy, 2)
    text = s.mock.last_menu or ""
    if label:
        k, seen = 0, False
        for item in text.split("|"):
            seen = seen or label[0] in item
            if item == "" or item.lstrip("#!<").startswith(">"):
                continue
            k += 1
            if seen and item.lstrip("#!<") == label[1]:
                s.lua.execute(f"MOCK.menu_choice = {k}")
                s.click(xy, 2)
                s.idle(2)
                s.lua.execute("MOCK.menu_choice = 0")
                return text
        raise SystemExit(f"no {label} in {text}")
    return text


Q = 960
# a bar of rock, then crash with a kick, ride bell, side stick, a half-note ride; a tom fill
ROCK = [(i * 480, i * 480 + 480, 46 if i == 7 else 42, 0) for i in range(8)] + [(0, Q, 36, 0), (Q, 2 * Q, 38, 0), (2 * Q, 3 * Q, 36, 0), (3 * Q, 4 * Q, 38, 0)]
MORE = [(4 * Q, 5 * Q, 49, 0), (4 * Q, 5 * Q, 36, 0), (5 * Q, int(5.5 * Q), 53, 0), (int(5.5 * Q), 6 * Q, 37, 0), (6 * Q, 8 * Q, 51, 0),
        *[(8 * Q + i * 240, 8 * Q + i * 240 + 240, p, 0) for i, p in enumerate([50, 50, 48, 48, 45, 45, 43, 41])], (10 * Q, 11 * Q, 56, 0), (11 * Q, 12 * Q, 44, 0)]

s = session(ROCK + MORE)
g = drawn(s)
check("a rock bar: the hi-hats x, the open one's o, the kick and snare round", [k for k, *_ in g[:13]].count("x") == 8 and [k for k, *_ in g].count("open") == 1
      and [k for k, *_ in g[:2]] == ["x", "black"], g[:13])
check("a diamond for the bell and the half-note ride, a triangle for the cowbell", [[k for k, *_ in g].count(w) for w in ("diamond", "half diamond", "triangle")] == [1, 1, 1], g)
space = (g[1][2] - g[0][2]) / 4                                                 # (from the hi-hat's place to the kick's: 8 places)
snare = next(x for x in g if x[0] == "black" and x[1] > g[1][1] + 5)
check("the snare in the third space", abs((snare[2] - g[0][2]) / space - 2) < 0.1, (snare, g[0], space))
s.lua.execute(f'MOCK.user_input = [[{(folder / "drums").as_posix()}|svg]]; MOCK.ribbon("export"); MOCK.user_input = nil')
check("drawn in an exported page too", len(list(folder.glob("drums*.svg"))) == 1, list(folder.iterdir()))

# ---- put in, moved ----
s = session([(0, Q, 38, 0)])
(_, x, y), = drawn(s)
s.click((x, y))
s.idle(2)
steps = act(s, "steps", "{ by = 1 }")
check("a snare a place up: the next drum, a tom", steps == ["move notes"] and midi(s)[0][1] == 48, (steps, midi(s)))
act(s, "steps", "{ by = -3 }")
check("three places down: the floor tom", midi(s)[0][1] == 43, midi(s))
check("no accidental on a drum", act(s, "accidental", "{ alter = 1 }") == [] and midi(s)[0][1] == 43, midi(s))
s = session([(0, Q, 38, 0)])
(_, x, y), = drawn(s)
s.drag((x, y), (x, y - 2 * space))
s.idle(2)
check("dragged two spaces up: onto the hi-hat", midi(s)[0][1] == 42, midi(s))
act(s, "input", "{}")
s.lua.execute("MOCK.menu_choice = 0")
for letter in "fcga":
    act(s, "letter", f'{{ letter = "{letter}" }}')
got = sorted(midi(s))
check("letters: the kick, the snare, the hi-hat, the crash", [n[1] for n in got][-4:] == [36, 38, 42, 49], got)

# ---- the menu ----
s = session([(0, Q, 24, 0), (Q, 2 * Q, 42, 0), (2 * Q, 3 * Q, 42, 0)])
g = drawn(s)
text = menu(s, g[0][1:], ("Write MIDI note 24 as", "Bass drum"))
check("a note's menu: its drum, no accidentals", text.startswith(">Drum: MIDI note 24|") and "Alterations" not in text and "Respell" not in text, text[:200])
check("a MIDI note written as the kick, kept with the track", kept(s) == "24:1:o:f:-:36" and midi(s)[0][1] == 24, kept(s))
menu(s, drawn(s)[1][1:], ("Notehead", "Diamond"))
g = drawn(s)
check("every closed hi-hat a diamond", [k for k, *_ in g] == ["black", "diamond", "diamond"], (g, kept(s)))
menu(s, g[2][1:], ("Change the selected notes to", "Bass drum"))
check("one note changed to the kick: the MIDI note that plays it here", [n[1] for n in midi(s)] == [24, 42, 24], midi(s))
s.keys(26)
s.keys(26)
s.keys(26)
s.idle(2)
check("undone: the map as General MIDI has it (the fake REAPER keeps no notes to put back)", kept(s) == "", kept(s))

# ---- a track with nothing on it ----
s = Session("""MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 8, notes = { { 0, 960, 72, false } }, ccs = {} } } },
  { name = "Band", items = {} }, { name = "Drums", items = {}, parent = 2 }, { name = "Oboe", items = {} } }, {})
MOCK.tracks[4].ext["P_EXT:ScoreEditor.hidden"] = "1"
MOCK.ext["ScoreEditor/no_smooth"] = "1" """)
s.idle(3)
s.lua.execute(CAPTURE)
names = {o["s"]: o for o in frame_ops_e(s) if o["op"] == "text" and o["s"] in ("Flute", "Band", "Drums", "Oboe")}
check("an empty track is a staff; a folder and a hidden track aren't", set(names) == {"Flute", "Drums"}, set(names))
s.keys(ord("n"))
s.click((s.heads()[0][0], names["Drums"]["y"] + names["Drums"]["size"] / 2 - space / 2))
s.idle(2)
got = s.lua.eval("(function() local it = MOCK.tracks[3].items[1]; return it and it.notes[1] and it.notes[1][3] end)()")
check("a click there puts a snare in, its item made", got == 38, got)

# ---- voices ----
s = session(ROCK)
steps = act(s, "drum_voices", "{ staff = 1, two = true }")
check("hands and feet in two voices", steps == ["drums in two voices"] and {n[1] for n in midi(s) if n[2] == 1} == {36} and sum(n[2] for n in midi(s)) == 2, (steps, midi(s)))
s.lua.execute(f'MOCK.user_input = [[{(folder / "voices").as_posix()}|svg]]; MOCK.ribbon("export"); MOCK.user_input = nil')
act(s, "drum_voices", "{ staff = 1, two = false }")
check("...and all in one again", all(n[2] == 0 for n in midi(s)), midi(s))

# ---- MusicXML ----
s = session(ROCK + MORE)
before = sorted(n[:2] for n in midi(s))
s.lua.execute(f'MOCK.user_input = [[{(folder / "drums").as_posix()}|musicxml]]; MOCK.ribbon("export"); MOCK.user_input = nil')
x = (folder / "drums.musicxml").read_text(encoding="utf-8")
check("exported: heads, the open hi-hat, the drums named", x.count("<notehead>x</notehead>") == 12 and x.count("<open/>") == 1 and "<instrument-name>Snare</instrument-name>" in x, x.count("<notehead>x</notehead>"))
bare = re.sub(r"<instrument id=\"[^\"]*\"/>", "", x)                             # (as a program that names no MIDI notes writes it)
for name, text in (("named", x), ("bare", bare)):
    (folder / f"{name}.musicxml").write_text(text, encoding="utf-8")
    t = Session('MOCK.setup({}, {})\nMOCK.projext = MOCK.projext or {}')
    t.idle(3)
    t.lua.execute(CAPTURE)
    t.lua.execute(f'MOCK.user_file = [[{(folder / f"{name}.musicxml").as_posix()}]]; MOCK.ribbon("import")')
    t.idle(3)
    check(f"imported again ({name}): the same drums", sorted(n[:2] for n in midi(t)) == before, (sorted(n[:2] for n in midi(t)), before))

# ---- ghost notes ----
def spelled(s):
    e = to_py(s.lua.eval("MOCK.tracks[1].items[1].take.ext")) or {}
    return e.get("P_EXT:ScoreEditor.spell") or e.get("ScoreEditor.spell") or ""


s = session([(0, Q, 38, 0), (Q, 2 * Q, 38, 0)])
s.click(drawn(s)[1][1:])
s.idle(2)
steps = act(s, "ghost")
check("a ghost note, in one step", steps == ["ghost notes"] and spelled(s) == f"{Q}:38:7", (steps, spelled(s)))
check("...played at half its velocity, the other note as it was", vels(s) == [100, 50], vels(s))
s.lua.execute(f'MOCK.user_input = [[{(folder / "ghost").as_posix()}|musicxml]]; MOCK.ribbon("export"); MOCK.user_input = nil')
x = (folder / "ghost.musicxml").read_text(encoding="utf-8")
check("...exported in brackets, it alone", x.count('<notehead parentheses="yes">normal</notehead>') == 1, x.count("<notehead"))
s.lua.execute(f'MOCK.user_input = [[{(folder / "ghost").as_posix()}|svg]]; MOCK.ribbon("export"); MOCK.user_input = nil')
moved = x.replace('<midi-unpitched>39<', '<midi-unpitched>41<').replace("<display-step>C</display-step><display-octave>5<", "<display-step>E</display-step><display-octave>5<")
(folder / "ghost.musicxml").write_text(moved, encoding="utf-8")
t = Session('MOCK.setup({}, {})\nMOCK.projext = MOCK.projext or {}')
t.idle(3)
t.lua.execute(CAPTURE)
t.lua.execute(f'MOCK.user_file = [[{(folder / "ghost.musicxml").as_posix()}]]; MOCK.ribbon("import")')
t.idle(3)
check("imported: the file's own place for its drum, the brackets", kept(t) == "40:7:o:h:-:40" and [n[1] for n in midi(t)] == [40, 40] and spelled(t) == f"{Q}:40:7",
      (kept(t), midi(t), spelled(t)))
check("...the ghost note at half the other's velocity", vels(t)[1] * 2 == vels(t)[0], vels(t))
s.idle(2)                                   # (back from the other session: a frame first, as REAPER runs)
act(s, "ghost")
check("...and not one any more, as loud as before", spelled(s) == "" and vels(s) == [100, 100], (spelled(s), vels(s)))

s = session([(0, Q, 38, 0), (Q, 2 * Q, 38, 0)])
s.click(drawn(s)[1][1:])
s.idle(2)
act(s, "ghost")
s.click(drawn(s)[0][1:])
s.idle(2)
act(s, "dynamic", '{ name = "p" }')
check("a dynamic over a ghost note: it plays at half the dynamic's velocity", vels(s) == [49, 25], vels(s))

# ---- a kit in the MIDI profile (MIDI Setup's Drums) ----
import json
import os


def kit_session(tmp, notes, kit, lanes=True):
    """a Drum Kit track on the user's profile "Kit", its drum map kit (lanes: the notation lanes on)"""
    folder = os.path.join(tmp, "ScoreEditor", "MIDI Profiles")
    os.makedirs(folder, exist_ok=True)
    with open(os.path.join(folder, "Kit.json"), "w", encoding="utf-8") as f:
        json.dump({"format": "ScoreEditor MIDI profile", "name": "Kit", "rules": {}, "settings": {"drum_map": kit}, "version": 1}, f)
    rows = ", ".join(f"{{ {a}, {b}, {p}, false, 100, 0 }}" for a, b, p in notes)
    t = Session(f"""MOCK.resource_path = [[{tmp}]]
MOCK.setup({{ {{ name = "Drum Kit", items = {{ {{ pos = 0, len = 8, notes = {{ {rows} }}, ccs = {{}} }} }} }} }}, {{ 1 }})
MOCK.tracks[1].ext = {{ ["P_EXT:ScoreEditor.midi_profile"] = "Kit" }}
MOCK.ext["ScoreEditor/no_smooth"] = "1"
MOCK.ext["ScoreEditor/notation_lanes"] = "{1 if lanes else 0}" """)
    t.mock.fs = t.lua.table_from({"mkdir": lambda path: os.makedirs(path, exist_ok=True),
                                  "list": lambda path: t.lua.table(*sorted(os.listdir(path)) if os.path.isdir(path) else [])})
    t.idle(3)
    t.lua.execute(CAPTURE)
    return t, os.path.join(folder, "Kit.json")


def kit_kept(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f).get("settings", {}).get("drum_map", "")


with tempfile.TemporaryDirectory() as tmp:
    gm = session([(0, Q, 36, 0), (Q, 2 * Q, 38, 0)])
    k, path = kit_session(tmp, [(0, Q, 24), (Q, 2 * Q, 38)], "24:1:o:f:-:36;38:5:d:h:-:38")
    g, d = drawn(gm), drawn(k)
    check("a kit in the profile: its kick on 24 where General MIDI's goes, its snare a diamond",
          [x[0] for x in d] == ["black", "diamond"] and abs(d[0][2] - g[0][2]) < 0.5, (d, g))
    k.lua.execute("MOCK.PV.setup_open()")
    k.setup_cell(1, "midi")
    k.idle(2)
    got = (k.setup_text(2, "type", "midi"), k.setup_text(2, "value", "midi"))
    check("...MIDI Setup lists it first: the drum it's written as, how", got == ("Bass drum *", "space 1, normal, feet"), got)
    k.lua.execute('MOCK.PV.act("kit_look", { pitch = 38, picked = 1 })')
    k.idle(3)
    check("...the snare's head made normal again: kept in the profile, drawn so", kit_kept(path) == "24:1:o:f:-:36"
          and [x[0] for x in drawn(k)] == ["black", "black"], (kit_kept(path), drawn(k)))
    k.lua.execute('MOCK.PV.act("kit_drum", { pitch = 40, picked = 8 })')
    k.idle(2)
    check("...another note written as a drum (40: the closed hi-hat)", kit_kept(path) == "24:1:o:f:-:36;40:9:x:h:-:42", kit_kept(path))
    k.lua.execute('MOCK.PV.act("kit_look", { pitch = 24, picked = 15 })')
    k.idle(2)
    check("...a note as General MIDI has it again", kit_kept(path) == "40:9:x:h:-:42", kit_kept(path))

with tempfile.TemporaryDirectory() as tmp:
    k, path = kit_session(tmp, [(0, Q, 24), (Q, 2 * Q, 38)], "24:1:o:f:-:36;38:5:d:h:-:38", lanes=False)
    k.lua.execute("MOCK.PV.setup_open()")
    k.setup_cell(1, "midi")
    k.idle(2)
    k.lua.execute('MOCK.PV.act("kit_look", { pitch = 38, picked = 1 })')
    k.idle(3)
    check("the notation lanes off: the kit changed is drawn at once too", kit_kept(path) == "24:1:o:f:-:36"
          and [x[0] for x in drawn(k)] == ["black", "black"], (kit_kept(path), drawn(k)))

print("FAILS:", fails)
sys.exit(1 if fails else 0)
