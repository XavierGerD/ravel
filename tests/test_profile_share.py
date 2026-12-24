"""MIDI profiles taken from one computer to another (core/score_core/src/profile_share.rs): MIDI Setup's
Import..., Export... and Export all..., with their questions; a file's profiles added or brought up to date,
the instruments of the same names given theirs and played by them, in one undo step."""
import json
import os
import sys
import tempfile
from pathlib import Path

from test_editing import Session
from luaenv import to_py

fails = 0
CAPTURE = """for i = 1, 255 do
 local n, v = debug.getupvalue(MOCK.deferred, i)
 if not n then break end
 if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end
end"""


def check(label, ok, detail=""):
    global fails
    fails += not ok
    print(("PASS " if ok else "FAIL ") + label + (f"  ({detail})" if detail and not ok else ""))


def computer(tmp, names):
    """an editor on a project of these instruments (a staccato note, a plain one), its profiles in this folder"""
    tracks = ", ".join("{ name = '%s', items = { { pos = 0, len = 4, notes = { {0,480,72,true}, {960,1920,74,true} }, "
                       "ccs = {} } } }" % n for n in names)
    s = Session(f"MOCK.setup({{ {tracks} }}, {{ 1, 2 }})\nMOCK.resource_path = [[{tmp}]]\nMOCK.ext[\"ScoreEditor/notation_lanes\"] = \"1\"\n")

    def listing(path):
        got = sorted(f for f in os.listdir(path) if os.path.isfile(os.path.join(path, f))) if os.path.isdir(path) else []
        return s.lua.table(*got)
    s.mock.fs = s.lua.table_from({"mkdir": lambda path: os.makedirs(path, exist_ok=True), "list": listing})
    s.idle(3)
    s.lua.execute(CAPTURE)
    # (a staccato on each first note, written by the editor: a take it never edited has nothing to render again)
    for i in range(len(names)):
        s.lua.execute(f"for k, t in ipairs(MOCK.tracks) do for j, n in ipairs(t.items[1].notes) do n[4] = k == {i + 1} and j == 1 end end; MOCK.state_count = (MOCK.state_count or 1) + 1")
        s.idle(2)
        s.lua.execute("MOCK.PV.act('artic', { name = 'staccato', states = { { 15, 3 } } })")
        s.idle(2)
    s.lua.execute("MOCK.PV.setup_open()")
    s.idle(2)
    s.setup_cell(1, "midi")
    return s


def folder(tmp):
    return Path(tmp) / "ScoreEditor" / "MIDI Profiles"


def keep(tmp, name, note):
    folder(tmp).mkdir(parents=True, exist_ok=True)
    rules = {"staccato": {"type": "keyswitch", "note": note, "velocity": 100}, "ord": {"type": "keyswitch", "note": 12, "velocity": 100}}
    (folder(tmp) / f"{name}.json").write_text(json.dumps({"format": "ScoreEditor MIDI profile", "version": 1, "name": name, "rules": rules}))


def note_of(tmp, name):
    return json.loads((folder(tmp) / f"{name}.json").read_text())["rules"]["staccato"].get("note")


def pick(s, item, typed="nil", file="nil"):
    """MIDI Setup's profile menu, an item of it; what its dialog, or REAPER's file dialog, is answered"""
    s.lua.execute(f"MOCK.menu_choice = {item!r}; MOCK.user_input = {typed}; MOCK.user_file = {file}; MOCK.PV.act('midi_profile'); "
                  "MOCK.menu_choice = 0; MOCK.user_input = nil; MOCK.user_file = nil")
    s.idle(3)


def lua(path):
    return f"[[{path}]]"


def given(s):
    return [s.lua.eval(f"(MOCK.tracks[{i}].ext or {{}})['P_EXT:ScoreEditor.midi_profile']") or "" for i in range(1, s.lua.eval("#MOCK.tracks") + 1)]


def switches(s, i):
    """the keyswitches in a track's item (the notes below C2)"""
    return sorted({n[2] for n in to_py(s.lua.eval(f"MOCK.tracks[{i}].items[1].notes")) if n[2] < 36})


said = lambda s: s.lua.eval("MOCK.ST.said and MOCK.ST.said.text") or ""
notice = lambda s: s.lua.eval("MOCK.ST.notice and MOCK.ST.notice.text") or ""
undos = lambda s: len(to_py(s.mock.undo) or [])

with tempfile.TemporaryDirectory() as one, tempfile.TemporaryDirectory() as two, tempfile.TemporaryDirectory() as out:
    keep(one, "Strings", 24)
    keep(one, "Winds", 26)
    a = computer(one, ["Violins I", "Oboe"])
    pick(a, "Strings")
    a.lua.execute("MOCK.tracks[2].ext = MOCK.tracks[2].ext or {}; MOCK.tracks[2].ext['P_EXT:ScoreEditor.midi_profile'] = 'Winds'; MOCK.state_count = (MOCK.state_count or 1) + 1")
    a.idle(3)
    check("the first computer's instruments on their profiles", given(a) == ["Strings", "Winds"] and 24 in switches(a, 1), (given(a), switches(a, 1)))

    alone, every = f"{out}/Strings.json", f"{out}/All.json"
    pick(a, "Export...", lua(alone))
    check("Export: the profile shown, in a file of its own", os.path.isfile(alone) and json.loads(Path(alone).read_text())["name"] == "Strings", notice(a))
    before = Path(alone).read_bytes()
    pick(a, "Export...", lua(alone))
    check("...over a file there: asked first", "Replace it?" in said(a), said(a))
    a.keys(27)
    check("...Esc: left as it was", not said(a) and Path(alone).read_bytes() == before)
    pick(a, "Export all...", lua(f"{out}/All"))
    got = json.loads(Path(every).read_text()) if os.path.isfile(every) else {}
    check("Export all: every profile of the user's, and the instruments'", [p["name"] for p in got.get("profiles", [])] == ["Strings", "Winds"]
          and got["instruments"] == {"Violins I": "Strings", "Oboe": "Winds"}, got)

    # the other computer: its own Strings, another project
    keep(two, "Strings", 30)
    b = computer(two, ["Oboe", "Violins I", "Flute"])
    was, n = given(b), undos(b)
    pick(b, "Import...")
    check("Import cancelled: nothing", given(b) == was and not said(b) and undos(b) == n)
    pick(b, "Import...", file=lua(every))
    check("Import: asked first, as it changes a profile and instruments", "changes 1 profile there already (Strings)" in said(b) and "gives 2 instruments" in said(b), said(b))
    b.keys(27)
    check("...Esc: nothing", given(b) == was and note_of(two, "Strings") == 30 and sorted(os.listdir(folder(two))) == ["Strings.json"], (given(b), os.listdir(folder(two))))
    pick(b, "Import...", file=lua(every))
    b.keys(13)
    b.idle(3)
    check("...Import: added and updated, the instruments given theirs", given(b) == ["Winds", "Strings", was[2]] and note_of(two, "Strings") == 24
          and note_of(two, "Winds") == 26, (given(b), os.listdir(folder(two)), said(b)))
    check("...played by them at once, in one undo step", 26 in switches(b, 1) and 24 in switches(b, 2) and undos(b) == n + 1, (switches(b, 1), switches(b, 2), to_py(b.mock.undo)))
    check("...what was done, said", "1 profile added, 1 updated" in notice(b) and "2 instruments given theirs" in notice(b), notice(b))
    n = undos(b)
    pick(b, "Import...", file=lua(every))
    check("again: nothing to change, nothing asked", not said(b) and undos(b) == n and "2 the same already" in notice(b), (said(b), notice(b), undos(b) - n))

    # a profile brought up to date: every instrument on it
    text = json.loads(Path(alone).read_text())
    text["rules"]["staccato"]["note"] = 28
    Path(alone).write_text(json.dumps(text))
    pick(b, "Winds")
    pick(b, "Import...", file=lua(alone))
    b.keys(13)
    b.idle(3)
    check("a profile updated: the instruments on it played by the new one; the one shown put on it", note_of(two, "Strings") == 28 and given(b)[:2] == ["Strings", "Strings"]
          and 28 in switches(b, 1) and 28 in switches(b, 2) and 24 not in switches(b, 2), (given(b), switches(b, 1), switches(b, 2)))

    bad = f"{out}/bad.json"
    for what in ("", "[1, 2]", '{"format": "something else"}'):
        Path(bad).write_text(what)
        pick(b, "Import...", file=lua(bad))
        ok = said(b).startswith("bad.json could not be imported")
        b.keys(13)
        check(f"a file that isn't one ({what!r}): said, nothing changed", ok and note_of(two, "Strings") == 28, said(b))

print("\nAll passed." if not fails else f"\n{fails} failed.")
sys.exit(fails > 0)
