"""The editor's undo on the core (core/score_core/src/undo.rs, score/undo.lua: docs/HOSTS.md
phase 7 step 1): an edit's writes made by the core itself, past the Lua, kept by
its undo step as when the Lua made them. A hairpin written as text: its track's data written, the
step keeping the tracks (5), undone and redone with it, the editor reading it again. Rubato: the
project's tempo text written, the step keeping the project's data (8 with the tracks: the tempo
map). Nested steps: one. Skipped when the core isn't built."""
import os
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


SETUP = '''
require("score_undo")                             -- (the test's own edits as steps the editor keeps)
local Q = 960
local fl = {}
for b = 0, 5 do
  for q = 0, 3 do fl[#fl + 1] = { b * 4 * Q + q * Q, b * 4 * Q + (q + 1) * Q, 72 + (q % 3), false } end
end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 12, notes = fl } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"
'''
PINS = "P_EXT:ScoreEditor.pins_text"
CAPTURE = '''for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end
  if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end'''
# (a hairpin as text over bar 2, chosen in the dynamics row)
HAIRPIN = '''MOCK.ST.dyn_span = { staff = 1, t1 = 960 * 4, t2 = 960 * 8, voice = 1 }; MOCK.PV.act("hairpin", { dir = %d, text = true })'''


def last(s, n=1):
    undo = to_py(s.lua.eval("MOCK.undo")) or {}
    flags = to_py(s.lua.eval("MOCK.undo_flags")) or {}
    undo = list(undo.values()) if isinstance(undo, dict) else undo
    flags = list(flags.values()) if isinstance(flags, dict) else flags
    return undo[-n:], flags[-n:]


def pins(s):
    return s.lua.eval(f'MOCK.tracks[1].ext["{PINS}"] or ""')


# ---- a hairpin as text: the track's data written by the core, kept by the step ----
s = Session(SETUP)
s.idle(3)
s.lua.execute(CAPTURE)
s.frame(HAIRPIN % 1)
s.idle()
written = pins(s)
names, flags = last(s)
check("a text hairpin: its track's data written by the core", written != "", written)
check("...one undo step, keeping the items and the tracks (5)", names == ["Score Editor: crescendo"] and flags == [5], (names, flags))
check("...nothing left open (depth 0)", s.lua.eval('reaper.ScoreCore_Undo("depth", "", 0)') == 0)
fresh = s.lua.eval(f'select(2, reaper.GetSetMediaTrackInfo_String(MOCK.tracks[1], "{PINS}", "", false))')
check("...read again by the editor as written", fresh == written, (fresh, written))
s.keys(26)                                           # (Ctrl+Z)
check("...undone: the track's data as before", pins(s) == "", pins(s))
s.keys(25)                                           # (Ctrl+Y)
check("...redone", pins(s) == written, pins(s))

# ---- rubato: the project's tempo text written by the core ----
s = Session(SETUP)
s.idle(3)
s.lua.execute(CAPTURE)
before = to_py(s.lua.eval('(function() local o = {} for k, v in pairs(MOCK.projext or {}) do o[k] = v end return o end)()')) or {}
s.frame('MOCK.PV.act("rubato", { m = 1 })')
s.idle()
after = to_py(s.lua.eval('(function() local o = {} for k, v in pairs(MOCK.projext or {}) do o[k] = v end return o end)()')) or {}
changed = sorted(k for k in after if after[k] != before.get(k))
names, flags = last(s)
check("rubato: the project's data written by the core", any(k.startswith("ScoreEditor/") for k in changed), changed)
check("...one undo step keeping the project's data and the tracks (the tempo map)",
      names == ["Score Editor: rubato"] and flags and flags[0] & 9 == 9, (names, flags))

# ---- nested steps: one, named by the outermost ----
s = Session(SETUP)
s.idle(3)
s.lua.execute(CAPTURE)
n0 = len(to_py(s.lua.eval("MOCK.undo")) or [])
s.frame('''reaper.Undo_BeginBlock2(0)
  %s
  reaper.Undo_EndBlock2(0, "Score Editor: outer", 4)''' % (HAIRPIN % -1))
s.idle()
undo = to_py(s.lua.eval("MOCK.undo")) or []
undo = list(undo.values()) if isinstance(undo, dict) else undo
names, flags = last(s)
check("an edit inside another's step: one step, the outer's, keeping the tracks the inner wrote (5)",
      len(undo) == n0 + 1 and names == ["Score Editor: outer"] and flags == [5], (undo[n0:], flags))

print("ALL PASS" if fails == 0 else f"{fails} FAILED")
sys.exit(1 if fails else 0)
