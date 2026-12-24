"""The tempo edits, the core's (core/score_core/src/edits/tempo.rs, run by bar_acts.rs's,
tempo_acts.rs's and deletes.rs's acts: docs/HOSTS.md phase 7 step 3, the actions' seventh group; the
script's own, which this suite compared them with on 3,000 random tempo maps, gone since), in the
editor: random tempo maps (markers at times in order, on beats or between them, gradual changes, time
signatures), two tracks of items; on each, random edits one after another (a rit. or accel. and a bar's
tempo typed in their dialogs, a tempo, a fermata, rubato, a time signature, a tempo marking deleted),
on a bar, the bars or the notes selected. After each: one undo step of its name, keeping the tempo map
(and the score's tempo text), every item on the beats it was on, the time signatures as they were, the
tempo what was asked for. Then what a dialog refuses, and says. Skipped when the core isn't built.

usage: python tests/test_tempo_edits_core.py"""
import os
import random
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
os.environ["SCORE_CORE"] = "1"
from luaenv import BUILD, CRATE, DLL, to_py  # noqa: E402

if not DLL.exists():
    print(f"SKIP: no {DLL} (cargo {' '.join(BUILD)} in {CRATE.relative_to(ROOT).as_posix()})")
    sys.exit(0)

from test_editing import Session  # noqa: E402

fails = 0


def check(name, ok, detail=""):
    global fails
    print(("PASS " if ok else "FAIL ") + name + ("" if ok else f"  ({detail})"))
    if not ok:
        fails += 1


PRE = r'''
for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end
  if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end
SR = require("score_reads")
-- (a dialog's answer: what each field is given, then OK)
function ANSWER(...) MOCK.user_input = table.concat({ ... }, "|") end
function MARKS() return load(reaper.ScoreCore_SourceTempo("tempo_marks:" .. 960 * 64))() end
function ITEMS()
  local out = {}
  for _, tr in ipairs(MOCK.tracks) do for _, it in ipairs(tr.items) do
    out[#out + 1] = { reaper.TimeMap2_timeToQN(0, it.pos), reaper.TimeMap2_timeToQN(0, it.pos + it.len) }
  end end
  return out
end
function BARS()
  local out = {}
  for m = 0, 11 do local _, q1, q2, num, den = reaper.TimeMap_GetMeasureInfo(0, m); out[m + 1] = { q1, q2, num, den } end
  return out
end
-- the marking of a kind (by its place among them) selected and deleted: which, or none there
function DELETE(k)
  local l = {}
  for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {})) do if m.kind == "tempo" and m.tick > 0 then l[#l + 1] = m end end
  if #l == 0 then return end
  MOCK.ST.sel_mark = l[k % #l + 1]
  local name = MOCK.ST.sel_mark.name
  MOCK.PV.act("delete_mark")
  return name
end
'''


def project(r):
    tracks = []
    for _ in range(2):
        items, at = [], 0
        for _ in range(r.randint(1, 2)):
            length = r.choice([8, 12, 16])
            notes = ", ".join("{ %d, %d, %d, false }" % (q * 960, q * 960 + r.choice([480, 960, 1920]), r.randint(60, 80)) for q in range(0, length * 2 - 2, 2))
            items.append("{ pos = %d, len = %d, notes = { %s }, ccs = {} }" % (at, length, notes))
            at += length + r.choice([0, 2])
        tracks.append('{ name = "Flute", items = { %s } }' % ", ".join(items))
    # (by time, in order, as REAPER keeps them)
    markers, at = [], 0.0
    if r.random() < 0.3:
        markers.append("{ time = 0, bpm = %d, num = 4, den = 4 }" % r.choice([100, 80, 132]))
    for _ in range(r.randint(0, 5)):
        at += r.choice([0.5, 1, 1.5, 2, 2, 4, 0.25, 0.625])
        sig = r.random() < 0.3
        markers.append("{ time = %g, bpm = %g, num = %d, den = %d, lin = %s }" % (at, r.choice([60, 90, 120, 144, 72.5, 200, 45]),
                       r.choice([3, 4, 6, 2]) if sig else 0, r.choice([4, 8, 4]) if sig else 0, "true" if r.random() < 0.3 else "nil"))
    return 'MOCK.setup({ %s }, {})\nMOCK.markers = { %s }\nMOCK.ext["ScoreEditor/no_smooth"] = "1"\n' % (", ".join(tracks), ", ".join(markers))


LABEL = {"rit": "rit.", "accel": "accel.", "atempo": "a tempo", "metro": "tempo change", "fermata": "fermata", "rubato": "rubato"}
near = lambda a, b, by=1e-6: abs(a - b) <= by * max(1, abs(b))
same = lambda a, b: len(a) == len(b) and all(near(x, y) for p, q in zip(a, b) for x, y in zip(p, q))


def went_back_to(marks, q):
    """the tempo "a tempo" at q goes back to: the one before the last rit. or accel."""
    back = None
    for m in marks:
        if m["tick"] < q * 960 - 0.5:
            if m["kind"] in ("rit", "accel"):
                back = back or m.get("qpm")
            elif m["kind"] in ("metro", "atempo"):
                back = None
    return back


did, bad = {}, []
for case in range(60):
    r = random.Random(500 + case)
    s = Session(project(r))
    s.idle(3)
    s.lua.execute(PRE)
    ev = lambda code: to_py(s.lua.eval(code))
    for step in range(5):
        bars, items, marks, undos = ev("BARS()"), ev("ITEMS()"), ev("MARKS()"), len(ev("MOCK.undo") or [])
        # where: a bar of a menu, the bars selected (two), or the notes there (in the first bars, which the
        # items have)
        m, where = r.randint(0, 3), r.choice(["bar", "bars", "notes"])
        q1, q2 = bars[m][0], bars[m][1]
        s.lua.execute("for _, tr in ipairs(MOCK.tracks) do for _, it in ipairs(tr.items) do for _, n in ipairs(it.notes) do n[4] = false end end end MOCK.ST.sel_bars = nil")
        facts = f"m = {m}"
        if where == "bars":
            s.lua.execute(f'require("score.editor").bars({{ op = "select", staff = 1, bar = {m}, extend = false }}); require("score.editor").bars({{ op = "select", staff = 1, bar = {m + 1}, extend = true }})')
            q2, facts = bars[m + 1][1], ""
        elif where == "notes":
            held = ev(f"""(function() local out = {{}}
              for _, it in ipairs(MOCK.tracks[1].items) do for i, n in ipairs(it.notes) do
                local a, b = reaper.MIDI_GetProjQNFromPPQPos(it.take, n[1]), reaper.MIDI_GetProjQNFromPPQPos(it.take, n[2])
                if a >= {q1} - 1e-6 and a < {q2} - 1e-6 then n[4] = true; out[#out + 1] = {{ a, b }} end
              end end MOCK.state_count = (MOCK.state_count or 1) + 1 return out end)()""") or []
            if not held:
                continue
            q1, q2, facts = held[0][0], max(h[1] for h in held), ""
        s.idle(2)
        at = lambda q: s.lua.eval(f"SR.qpm_at({q!r})")
        length = lambda a, b: s.lua.eval(f"reaper.TimeMap2_QNToTime(0, {b!r}) - reaper.TimeMap2_QNToTime(0, {a!r})")
        inside = [k for k in range(s.lua.eval("reaper.CountTempoTimeSigMarkers(0)"))
                  if q1 < s.lua.eval(f"reaper.TimeMap2_timeToQN(0, (select(2, reaper.GetTempoTimeSigMarker(0, {k}))))") < q2]
        kind = r.choice(["ramp", "ramp", "a_tempo", "fermata", "rubato", "tempo", "time_signature", "delete", "delete"])
        act = lambda name, more="": s.lua.execute(f'MOCK.PV.act("{name}", {{ {", ".join(x for x in (facts, more) if x)} }}); NOTICE = (MOCK.ST.notice or {{}}).text')
        now, name, ok, text = at(q1), None, lambda: True, False
        if kind == "ramp":
            by = r.choice([-1, 1])
            to = round(now * (0.7 if by < 0 else 1.4))
            metro = [x for x in marks if x["kind"] == "metro" and x["tick"] <= q1 * 960 + 0.001]
            num, den = next(b[2:] for b in bars if b[0] - 1e-6 <= q1 < b[1] - 1e-6)
            unit = metro and metro[-1].get("beat") or (1.5 if den == 8 and num in (6, 9, 12) else 1)
            s.lua.execute(f'ANSWER("{to / unit:.4f}")')
            act("ramp", f"dir = {by}")
            s.idle(3)
            name = "rit." if by < 0 else "accel."
            ok = lambda: near(at(q2), float(f"{to / unit:.4f}") * unit, 1e-3) or f"{at(q2)} at its end, {to} asked"
        elif kind == "a_tempo":
            back = went_back_to(marks, q1)
            act("a_tempo")
            name = "a tempo" if back else None
            ok = lambda: near(at(q1), back, 1e-4) if back else s.lua.eval('NOTICE') == "a tempo: there is no rit. or accel. before it to come back from." or (marks, s.lua.eval('NOTICE'))
        elif kind == "fermata":
            factor = r.choice([1.5, 2, 3])
            there = any(x["kind"] == "fermata" and near(x["tick"], q1 * 960) for x in marks)
            act("fermata", f"factor = {factor}")
            text = True
            if where == "notes":
                name = "fermata"
                f2 = max(h[1] for h in held if near(h[0], q1))
                ok = lambda: there or bool(inside) or near(length(q1, f2), 60 * (f2 - q1) * factor / now, 1e-4) or f"{length(q1, f2)} s, {60 * (f2 - q1) * factor / now} asked"
            elif where == "bars":
                continue                                 # (its notes are not selected with it here)
        elif kind == "rubato":
            act("rubato")
            name, text = "rubato", True
            ok = lambda: any(x["kind"] == "rubato" and near(x["tick"], q1 * 960) for x in ev("MARKS()"))
        elif kind == "tempo":
            beat, unit = r.choice([("q", 1), ("q.", 1.5), ("h", 2)])
            n = r.choice([50, 72, 90.5, 120])
            s.lua.execute(f'ANSWER("{beat}", "{n}")')
            s.lua.execute(f'MOCK.PV.act("tempo", {{ m = {m} }})')
            s.idle(3)
            qpm = n * unit
            name = f"tempo {qpm:g}" + (".0" if qpm == int(qpm) and not (beat != "q." and isinstance(n, int)) else "")
            ok = lambda: near(at(bars[m][0]), qpm, 1e-4) or f"{at(bars[m][0])}, {qpm} asked"
        elif kind == "time_signature":
            num, den = r.choice([(3, 4), (6, 8), (2, 4), (5, 4), (4, 4)])
            was = at(bars[m][0])
            s.lua.execute(f'MOCK.PV.act("time_signature", {{ m = {m}, num = {num}, den = {den} }})')
            name = f"time signature {num}/{den}"
            ok = lambda: ev("BARS()")[m][2:] == [num, den] and near(at(bars[m][0]), was, 1e-4) or (ev("BARS()")[m], was, at(bars[m][0]))
        else:
            what = ev(f"DELETE({r.randint(0, 9)})")
            if what is None:
                continue
            name, text = f"remove {LABEL[what]}", what in ("fermata", "rubato")
        s.idle(2)
        new, flags, said = (ev("MOCK.undo") or [])[undos:], (ev("MOCK.undo_flags") or [0])[-1], s.lua.eval("MOCK.ST.message")
        where_ = f"case {case} step {step}: {kind} on {where} at {q1:g}"
        did[kind] = did.get(kind, 0) + (name is not None)
        if new != ([f"Score Editor: {name}"] if name else []):
            bad.append(("steps", where_, name, new))
        elif name and not (flags & 1 and (flags & 8 or not text)):
            bad.append(("flags", where_, flags))
        if said:
            bad.append(("message", where_, said))
        if not same(ev("ITEMS()"), items):
            bad.append(("items", where_, items, ev("ITEMS()")))
        if kind != "time_signature" and not same(ev("BARS()"), bars):
            bad.append(("bars", where_, bars, ev("BARS()")))
        if ok() is not True:
            bad.append(("asked", where_, ok()))

of = lambda k: [b[1:] for b in bad if b[0] == k]
total = sum(did.values())
check(f"{total} edits of random tempo maps, each of them many times ({', '.join(f'{k} {v}' for k, v in sorted(did.items()))})",
      len(did) == 7 and min(did.values()) >= 5, did)
check("...one undo step each, of its name", not of("steps"), of("steps")[:4])
check("...keeping the tempo map, and the score's tempo text where it writes one", not of("flags"), of("flags")[:4])
check("...none of them failed", not of("message"), of("message")[:4])
check("...every item on the beats it was on, start and end", not of("items"), of("items")[:2])
check("...the bars and their time signatures as they were", not of("bars"), of("bars")[:2])
check("...the tempo what was asked for", not of("asked"), of("asked")[:4])

# what a dialog refuses: said there, nothing changed until what's typed is one
s = Session('MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 8, notes = { { 0, 960, 72, false }, { 3840, 4800, 74, false } }, ccs = {} } } } }, {})')
s.idle(3)
s.lua.execute(PRE)


def answered(act, facts, typed):
    """the act asked, its answer; what it's said wrong with what's typed, the undo steps then"""
    n = len(to_py(s.lua.eval("MOCK.undo")) or [])
    r = to_py(s.lua.eval(f'(function() local _, r = MOCK.PV.act("{act}", {{ {facts}, typed = {{ {typed} }} }}); return r end)()'))
    s.idle(2)
    return r.get("problem"), (to_py(s.lua.eval("MOCK.undo")) or [])[n:]


got = [answered("time_signature", "m = 1", t) for t in ('"7/7"', '"0/4"', '" 7 / 8 "')]
bad_time = "Write the time signature as two numbers, e.g. 7/8 (the lower one 1, 2, 4, 8, 16 or 32)."
check("a time signature typed: 7/7 and 0/4 refused, 7/8 taken",
      got == [(bad_time, []), (bad_time, []), (None, ["Score Editor: time signature 7/8"])], got)
got = [answered("tempo", "m = 1", t) for t in ('"w", "60"', '"q", "0"', '"q", ""', '"Q.", " 60 "')]
bad_tempo = "Write the beat (q, q., h, h., e or e.: a dot for a dotted note) and the beats per minute, e.g. q. and 60."
check("a tempo typed: a beat that isn't one, 0 and nothing refused, q. = 60 taken (90 quarters)",
      got == [(bad_tempo, [])] * 3 + [(None, ["Score Editor: tempo 90.0"])] and near(s.lua.eval("SR.qpm_at(4)"), 90)
      and "4.000000:1.5000;" in s.lua.eval('MOCK.projext["ScoreEditor/tempo_beats"] or ""'), got)
got = [answered("ramp", "m = 0, dir = -1", t) for t in ('"120"', '"fast"', '"80"')]
bad_rit = "A rit. ends slower than the tempo it starts from (120): write the tempo it reaches, e.g. 90."
check("a rit. typed: the tempo it starts from and no number refused, 80 taken",
      got == [(bad_rit, []), (bad_rit, []), (None, ["Score Editor: rit."])], got)

print("FAILS:", fails)
sys.exit(1 if fails else 0)
