"""MIDI profiles (tests/score_profiles.lua, on the core): JSON written and read back, profiles made from scratch."""
import json
import os
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
from luaenv import runtime, to_py  # noqa: E402

MOCK = (ROOT / "tests" / "mock_reaper.lua").as_posix()
fails = 0


def check(label, ok, detail=""):
    global fails
    fails += not ok
    print(("PASS " if ok else "FAIL ") + label + (f"  ({detail})" if detail else ""))


def session(resource):
    lua = runtime()
    lua.execute(f'MOCK = dofile([[{MOCK}]]); MOCK.resource_path = [[{resource}]]')
    def listing(path):
        names = sorted(f for f in os.listdir(path) if os.path.isfile(os.path.join(path, f))) if os.path.isdir(path) else []
        return lua.table(*names)
    lua.globals().MOCK.fs = lua.table_from({"mkdir": lambda path: os.makedirs(path, exist_ok=True), "list": listing})
    lua.execute('P = require("score_profiles")')
    return lua


with tempfile.TemporaryDirectory() as tmp:
    lua = session(tmp)
    # (JSON itself: the core's, profiles.rs and its tests, since the Lua's encode and decode went:
    # docs/HOSTS.md phase 6 step 5)
    # a profile from scratch: saved as a file of its own, every marking None
    made = to_py(lua.eval('{ P.create("  Spitfire Strings ") }'))
    path = Path(tmp) / "ScoreEditor" / "MIDI Profiles" / "Spitfire Strings.json"
    saved = json.loads(path.read_text()) if path.exists() else {}
    rules = saved.get("rules", {})
    check("New profile: saved as JSON in the resource folder, named as typed (trimmed)",
          isinstance(made, list) and made[0]["name"] == "Spitfire Strings" and saved.get("format") == "ScoreEditor MIDI profile"
          and saved.get("version") == 1 and saved.get("name") == "Spitfire Strings", (made, saved.get("name")))
    n = lua.eval("#P.rules('markings')")
    check("...a rule for every marking, each None", len(rules) == n and all(r == {"type": "none"} for r in rules.values()),
          (len(rules), n))
    # read back: the folder's profiles, files that aren't profiles left out
    (Path(tmp) / "ScoreEditor" / "MIDI Profiles" / "notes.json").write_text('{"hello": 1}')
    (Path(tmp) / "ScoreEditor" / "MIDI Profiles" / "broken.json").write_text('{"format": ')
    edited = dict(saved, rules=dict(rules, staccato={"type": "keyswitch", "note": 24}, nonsense={"type": "cc"},
                                     tenuto={"type": "teleport"}))
    del edited["rules"]["accent"]
    (Path(tmp) / "ScoreEditor" / "MIDI Profiles" / "Spitfire Strings.json").write_text(json.dumps(edited))
    listed = to_py(lua.eval("P.list()")) or []
    p = listed[1] if len(listed) > 1 else {"rules": {}}
    check("Profiles read back from their files: the editor's own first, then the user's (files that aren't profiles left out)",
          [(x["name"], x.get("factory")) for x in listed] == [("Sample", True), ("Spitfire Strings", None)],
          [(x.get("name"), x.get("factory")) for x in listed])
    check("...a rule read as written; unknown markings and types dropped, missing ones None",
          p["rules"].get("staccato") == {"type": "keyswitch", "note": 24} and "nonsense" not in p["rules"]
          and p["rules"].get("tenuto") == {"type": "none"} and p["rules"].get("accent") == {"type": "none"}, p["rules"].get("staccato"))
    shown = to_py(lua.eval('P.rules("rule_text", { rule = { type = "keyswitch", note = 24 } })'))
    check("...a keyswitch shown by its note name (24: C1, middle C C4)", shown == ["Keyswitch", "C1"], shown)
    # names: "None", the editor's profiles' and a profile's are taken, empty isn't one
    for name, why in (("spitfire strings", "already a profile"), ("Sample", "already a profile"), ("none", "already a profile"),
                      ("   ", "Give")):
        r = to_py(lua.eval(f'{{ P.create([[{name}]]) }}'))
        err = r.get(2) if isinstance(r, dict) else (r[1] if isinstance(r, list) and len(r) > 1 else None)
        check(f"...New profile refused for {name!r}", err and why in err, r)
    # a read-only profile (tests/profiles, by RAVEL_OWN_PROFILES)
    shipped = ROOT / "tests" / "profiles" / "Sample.json"
    lua.execute('NP = P.find(P.list(), "Sample")')
    np = to_py(lua.eval("NP.rules"))
    check("The editor's Sample profile: its own, read-only",
          lua.eval("NP.factory") is True and lua.eval("NP.file").endswith("Sample.json"), lua.eval("NP.file"))
    check("...the CCs the editor writes (dynamics on CC11; marking by marking: input.rs's cargo test)",
          np["staccato"] == {"type": "shorten", "length": 50, "cc": 15, "value": 3} and np["pizzicato"] == {"type": "cc", "cc": 18, "value": 12}
          and np["mf"] == {"type": "cc", "cc": 11, "value": 80} and np["tremolo_2"] == {"type": "repeat", "rate": "16ths"}
          # (ord., the keyswitch written when a marking with one ends: nothing for Sample,
          # which plays ordinarily again when a lane rests)
          and all(np.get(k, {}).get("type", "none") != "none" for k in rules if k != "ord"),
          [k for k in rules if k != "ord" and np.get(k, {}).get("type", "none") == "none"])
    # rules typed: notes by name or number, numbers in range, what each type asks for
    notes = to_py(lua.eval('(function() local o = {} for i, t in ipairs({ "C4", "c#4", "Db4", "C-1", "G9", "24", "G#9", "H2", "128", "" }) do o[i] = P.rules("parse_note", { text = t }) or false end return o end)()'))
    check("Notes typed by name (C4 = 60, sharps, flats, C-1 to G9) or number; others refused",
          notes == [60, 61, 61, 0, 127, 24, False, False, False, False], notes)
    def rule_from(mid, t, texts, dyn=11):
        lua.globals().texts_in = lua.table(*texts)
        r = to_py(lua.eval(f'P.rules("rule_from", {{ id = "{mid}", t = "{t}", texts = texts_in, dyn_cc = {dyn} }})'))
        return [r["rule"]] if "rule" in r else {2: r.get("error")}
    r = rule_from("staccato", "keyswitch", [" D#1 ", "90", "3"])
    check("...a keyswitch from its note, velocity, channel", r == [{"type": "keyswitch", "note": 27, "velocity": 90, "channel": 3}], r)
    r = rule_from("staccato", "cc", ["32", "128"])
    check("...a CC value out of range refused, said which", isinstance(r, dict) and "Value" in r.get(2, "") and "127" in r[2], r)
    r = rule_from("staccato", "keyswitch", ["X9", "90", "1"])
    check("...a note that isn't one refused", isinstance(r, dict) and r.get(2, "").startswith("Note:"), r)
    r = rule_from("pizzicato", "program", ["0"])
    check("...a program from 1 to 128", isinstance(r, dict) and "1 to 128" in r.get(2, ""), r)
    r = rule_from("hairpin", "cc", ["11"])
    check("...a hairpin's CC: only its controller, ramped", r == [{"type": "cc", "cc": 11, "ramp": True}], r)
    r = rule_from("fp", "cc", ["11", "96", "49"])
    check("...fp's CC: its value, then the one after", r == [{"type": "cc", "cc": 11, "value": 96, "after": 49}], r)
    r = rule_from("tremolo_2", "repeat", ["unmeasured"])
    check("...a tremolo's rate one of its rates", r == [{"type": "repeat", "rate": "unmeasured"}], r)
    r = rule_from("dyn_source", "velocity", [])
    check("...Velocity asks for nothing", r == [{"type": "velocity"}], r)
    defaults = to_py(lua.eval('(function() local o = {} for i, f in ipairs(P.rules("fields", { id = "mf", t = "cc", dyn_cc = 1, rule = { type = "none" } }).fields) do o[i] = f.text end return o end)()'))
    check("...a new CC rule on a dynamic starts on the profile's dynamics controller", defaults == ["1", "127"], defaults)
    # a rule set: saved in the profile's file at once; the built-in profile refused
    lua.execute('prof = P.find(P.list(), "Spitfire Strings")')
    ok = to_py(lua.eval('{ P.set_rule(prof, "tenuto", { type = "cc", cc = 24, value = 1 }) }'))
    saved = json.loads(path.read_text())
    check("A rule set is saved in the profile's file", ok == [True] and saved["rules"]["tenuto"] == {"type": "cc", "cc": 24, "value": 1}
          and saved["rules"]["staccato"] == {"type": "keyswitch", "note": 24}, (ok, saved["rules"]["tenuto"]))
    ok = to_py(lua.eval('{ P.set_rule(NP, "tenuto", { type = "none" }) }'))
    check("...the editor's own profile can't be changed (its file as it was)",
          ok == [False, "The editor's own profiles can't be changed."] and json.loads(shipped.read_text())["rules"]["tenuto"]["type"] == "cc", ok)
    # Duplicate, Rename, Delete
    def files():
        return sorted(f for f in os.listdir(folder) if f.endswith(".json") and f not in ("notes.json", "broken.json"))
    folder = Path(tmp) / "ScoreEditor" / "MIDI Profiles"
    lua.execute('prof = P.find(P.list(), "Spitfire Strings")')
    r = to_py(lua.eval('{ P.duplicate(prof, " Spitfire Strings 2 ") }'))
    dup = json.loads((folder / "Spitfire Strings 2.json").read_text()) if (folder / "Spitfire Strings 2.json").exists() else {}
    check("Duplicate: a copy under its new name, its own file, the same rules",
          isinstance(r, list) and r[0]["name"] == "Spitfire Strings 2" and dup.get("rules") == saved["rules"]
          and files() == ["Spitfire Strings 2.json", "Spitfire Strings.json"], (files(), dup.get("name")))
    lua.execute('copy = P.find(P.list(), "Spitfire Strings 2"); P.set_rule(copy, "tenuto", { type = "none" })')
    check("...a copy changed leaves the original as it was",
          json.loads(path.read_text())["rules"]["tenuto"] == {"type": "cc", "cc": 24, "value": 1}, json.loads(path.read_text())["rules"]["tenuto"])
    r = to_py(lua.eval('{ P.duplicate(NP, "NP Mine") }'))
    npc = json.loads((folder / "NP Mine.json").read_text())["rules"] if (folder / "NP Mine.json").exists() else {}
    check("...the editor's Sample duplicated: its rules in a profile of the user's, editable from there",
          npc.get("staccato") == {"type": "shorten", "length": 50, "cc": 15, "value": 3} and npc.get("mf") == {"type": "cc", "cc": 11, "value": 80}
          and lua.eval('P.find(P.list(), "NP Mine").factory') is None, npc.get("mf"))
    r = to_py(lua.eval('{ P.duplicate(prof, "spitfire strings") }'))
    check("...a name taken refused", isinstance(r, dict) and "already" in r.get(2, ""), r)
    r = to_py(lua.eval('{ P.rename(copy, "Strings Legato") }'))
    check("Rename: the profile and its file renamed",
          r == [True] and "Strings Legato.json" in files() and "Spitfire Strings 2.json" not in files()
          and json.loads((folder / "Strings Legato.json").read_text())["name"] == "Strings Legato", (r, files()))
    r = to_py(lua.eval('{ P.rename(copy, "STRINGS legato") }'))
    check("...a change of case only (the file renamed too)",
          r == [True] and "STRINGS legato.json" in files() and json.loads((folder / "STRINGS legato.json").read_text())["name"] == "STRINGS legato",
          (r, files()))
    r = to_py(lua.eval('{ P.rename(copy, "Spitfire Strings") }'))
    check("...to a name taken refused, the profile as it was",
          isinstance(r, list) and r[0] is False and "already" in r[1] and "STRINGS legato.json" in files(), (r, files()))
    r = to_py(lua.eval('{ P.rename(NP, "X") }'))
    check("...the editor's own profile can't be renamed", isinstance(r, list) and r[0] is False and shipped.is_file(), r)
    r = to_py(lua.eval('{ P.delete(copy) }'))
    check("Delete: its file removed, the others kept", r == [True] and files() == ["NP Mine.json", "Spitfire Strings.json"], (r, files()))
    r = to_py(lua.eval('{ P.delete(NP) }'))
    check("...the editor's own profile can't be deleted", isinstance(r, list) and r[0] is False and shipped.is_file(), r)
    # a file named apart from its profile (edited by hand): saved, renamed, deleted as that file
    (folder / "hand.json").write_text(json.dumps({"format": "ScoreEditor MIDI profile", "version": 1, "name": "By Hand", "rules": {}}))
    lua.execute('for _, p in ipairs(P.list()) do if p.name == "By Hand" then hand = p end end; P.set_rule(hand, "slur", { type = "cc", cc = 68, value = 127 })')
    check("...a profile whose file is named otherwise saved in that file (no second one)",
          "hand.json" in files() and "By Hand.json" not in files()
          and json.loads((folder / "hand.json").read_text())["rules"]["slur"]["cc"] == 68, files())
    lua.execute('P.delete(hand)')
    check("...and deleted as that file", "hand.json" not in files(), files())
    (folder / "mine.json").write_text(json.dumps({"format": "ScoreEditor MIDI profile", "version": 1, "name": "sAmple", "rules": {}}))
    nps = to_py(lua.eval('(function() local o = {} for _, p in ipairs(P.list()) do if p.name:lower() == "sample" then o[#o + 1] = p.factory or false end end return o end)()'))
    check("...a user's file named as one of the editor's profiles: the editor's kept, the user's left out", nps == [True], nps)
    (folder / "mine.json").unlink()

print(f"FAILS: {fails}")
sys.exit(1 if fails else 0)
