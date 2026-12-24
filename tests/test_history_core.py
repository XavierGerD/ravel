"""The layout's undo on the core (core/score_core/src/history.rs, docs/HOSTS.md phase 2; the
Lua's own, score/layout_history.lua's, gone since phase 6 step 14; its steps the core's too since
phase 7 step 1, score_core/src/undo.rs): the mirror on the master track
and the copying back after an undo or redo, through the core's host. Random histories (layout
settings written with any text, staff spacing held over several frames, writes that change
nothing, settings that aren't the layout's, undo and redo, another project's master track): every
setting undone and redone as the history had it, the core keeping the mirror (its calls counted),
nothing logged. (The Lua's and the core's projects compared step by step until the Lua went: the
same on 12 histories of 25 steps.) The core failing: an error. Skipped when the core isn't built."""
import os
import random
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
os.environ["SCORE_CORE"] = "1"                        # (the fake REAPER binds the core's functions)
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


SETUP = '''MOCK.setup({{name="Clarinet",items={{pos=0,len=8,notes={
 {0,240,60,false},{240,480,62,false},{480,720,64,false},{720,960,65,false}
}}}},{name="Horn",items={{pos=0,len=8,notes={{0,960,60,false}}}}}},{1})
MOCK.ext["ScoreEditor/no_smooth"]="1"
MOCK.ext["ScoreEditor/page"]="1"
local core = reaper.ScoreCore_UndoProject
if core then reaper.ScoreCore_UndoProject = function(...) MOCK.history_calls = (MOCK.history_calls or 0) + 1; return core(...) end end
require("score_undo")                             -- (the test's own edits as steps the editor keeps)
'''
KEYS = ["line_gaps", "breaks", "hide_staves", "hidden_marks", "bar_widths", "bar_numbers", "bar_numbers_dy",
        "credit_title", "credit_subtitle", "credit_composer", "credit_lyricist", "written", "score_key",
        "note_spacing", "staff_mm", "default_staff_gap", "default_group_gap"]
STATE = '''(function(keys)
  local out = {}
  for _, k in ipairs(keys) do out[k] = MOCK.projext["ScoreEditor/" .. k] or "" end
  out.baseline = MOCK.projext["ScoreEditor/layout_baseline"] or ""
  out.mirror = (MOCK.master and MOCK.master.ext["P_EXT:ScoreEditor.layout_state"]) or ""
  out.undo = table.concat(MOCK.undo or {}, "|")
  out.other = MOCK.projext["ScoreEditor/link"] or ""
  return out
end)'''


CAPTURE = '''for i = 1, 255 do
 local n, v = debug.getupvalue(MOCK.deferred, i)
 if not n then break end
 if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end
end'''


def session(step, pre=""):
    s = Session(SETUP + pre + f'MOCK.ext["ScoreEditor/port_history"] = "{step}"\n')
    s.idle()
    s.lua.execute(CAPTURE)
    return s


def state(s):
    return to_py(s.lua.eval(STATE)(s.lua.table_from(KEYS)))


TEXTS = ["", "6", "2.5", "0:page", "0:line=7;", "0:{guid-2}:0", "none", "Title: 12;\nSecond line", "1;3:abc",
         "Fantaisie élégante — 日本", "12:34:56", ";;;", "dynamic|pp|0|{guid-1}:0"]


def ops(rng, n):
    out = []
    for _ in range(n):
        r = rng.random()
        if r < 0.45:
            out.append(("set", rng.choice(KEYS), rng.choice(TEXTS)))
        elif r < 0.55:
            out.append(("gap", rng.choice([2, 3, 4, 7])))
        elif r < 0.62:
            out.append(("held", rng.choice([2, 4, 6])))
        elif r < 0.67:
            out.append(("other", rng.choice(TEXTS)))
        elif r < 0.82:
            out.append(("undo",))
        elif r < 0.95:
            out.append(("redo",))
        else:
            out.append(("project",))
    return out


def apply(s, op):
    s.lua.globals().op_text = op[2] if op[0] in ("set",) else (op[1] if op[0] == "other" else "")
    if op[0] == "set":
        s.frame(f'reaper.SetProjExtState(0, "ScoreEditor", "{op[1]}", op_text); MOCK.reread()')
    elif op[0] == "gap":
        s.frame(f'require("score_reads").set_line_gap(0, "0:line", {op[1]})')
    elif op[0] == "held":                                 # (a drag: one undo step at its end)
        s.frame('require("score.editor").press({ op = "press", facts = { kind = "none", moved = true, cap = 1, x = gfx.mouse_x, y = gfx.mouse_y } }); gfx.mouse_cap = 1\n'
                f'require("score_reads").set_line_gap(0, "0:{{guid-2}}:0", {op[1] - 1})')
        s.frame(f'require("score_reads").set_line_gap(0, "0:{{guid-2}}:0", {op[1]})')
        s.frame('require("score.editor").press({ op = "end" }); gfx.mouse_cap = 0\n'
                'reaper.Undo_OnStateChangeEx("Score Editor: space between staves", 8, -1)')
    elif op[0] == "other":                                # (not the layout's: no undo, no mirror)
        s.frame('reaper.SetProjExtState(0, "ScoreEditor", "link", op_text)')
    elif op[0] == "undo":
        s.keys(26)
    elif op[0] == "redo":
        s.keys(25)
    elif op[0] == "project":                              # (another project's master track, its mirror empty)
        s.frame('MOCK.master = { ext = {}, name = "MASTER" }')
    s.idle()


# the layout's settings after each step, as a model of the undo history has them (what each undo
# and redo brings back), against the project's
def expected_run(seq, start):
    hist, pos, cur = [dict(start)], 0, dict(start)
    out = []
    for op in seq:
        if op[0] == "set":
            if cur.get(op[1]) != op[2]:
                cur = dict(cur); cur[op[1]] = op[2]
                hist = hist[:pos + 1] + [cur]; pos += 1
        elif op[0] in ("undo", "redo"):
            pos = max(0, pos - 1) if op[0] == "undo" else min(len(hist) - 1, pos + 1)
            cur = dict(hist[pos])
        out.append(dict(cur))
    return out


rng = random.Random(5)
runs, steps, bad, calls = 0, 0, None, 0
for run in range(12):
    seq = [op for op in ops(rng, 25) if op[0] in ("set", "undo", "redo", "other")]   # (the model's: no held drags, no other project)
    s = session("1")
    start = {k: v for k, v in state(s).items() if k in KEYS}
    want = expected_run(seq, start)
    for i, op in enumerate(seq):
        apply(s, op)
        steps += 1
        got = {k: v for k, v in state(s).items() if k in KEYS}
        if got != want[i] and bad is None:
            bad = (run, i, op, {k: (got[k], want[i].get(k)) for k in got if got[k] != want[i].get(k)})
    runs += 1
    calls += s.lua.eval("MOCK.history_calls or 0")
check(f"every setting undone and redone as the history had it ({runs} histories, {steps} steps)", bad is None, bad)
check(f"the core kept the mirror ({calls} calls)", calls > runs * 5, calls)

# ---- the whole random histories (held drags, another project's master track): no error ----
for run in range(4):
    s = session("1")
    for op in ops(random.Random(20 + run), 25):
        apply(s, op)
check("the whole random histories: no error", True)


print("ALL PASS" if fails == 0 else f"{fails} FAILED")
sys.exit(1 if fails else 0)
