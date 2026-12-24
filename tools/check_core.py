"""The native core's small pieces against the Lua's, on every input or many random ones: spelling, and
Lua's sort (the order it leaves equal items in). usage: check_core.py   (builds core/score_core's examples/check)"""
import json
import random
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
from luaenv import runtime, to_lua, to_py  # noqa: E402

CORE = ROOT / "core" / "score_core"
cargo = Path.home() / ".cargo" / "bin" / "cargo.exe"
subprocess.run([str(cargo), "build", "--release", "--example", "check", "-q"], cwd=CORE, check=True)
exe = CORE / "target" / "release" / "examples" / "check.exe"

lua = runtime()
T = lua.eval('(require("score_theory"))')
lua_sort = lua.eval('''function(items)
  local t = {}
  for i, p in ipairs(items) do t[i] = { p[1], p[2] } end
  table.sort(t, function(a, b) return a[1] < b[1] end)
  local out = {}
  for i, p in ipairs(t) do out[i] = p[2] end
  return out
end''')
random.seed(7)
qs, want = [], []


def ask(q, w):
    qs.append(q)
    want.append(w)


for p in range(0, 128):
    for f in range(-7, 8):
        for minor in (False, True):
            ask(["spell", p, f, minor], list(T.spell(p, f, minor)))
for _ in range(400):
    n = random.randint(2, 160)
    items = [[random.randint(0, random.choice([2, 5, 50])), i] for i in range(n)]
    ask(["sort", items], to_py(lua_sort(to_lua(lua, items))))

r = subprocess.run([str(exe)], input="\n".join(json.dumps(q) for q in qs) + "\n", capture_output=True, text=True)
got = [json.loads(l) for l in r.stdout.splitlines()]
bad = [(q, w, g) for q, w, g in zip(qs, want, got) if w != g]
by = {}
for q, w, g in bad:
    by.setdefault(q[0], []).append((q, w, g))
for k in sorted({q[0] for q in qs}):
    n = sum(1 for q in qs if q[0] == k)
    print(f"{k}: {n - len(by.get(k, []))}/{n} the same")
    for q, w, g in by.get(k, [])[:4]:
        print(f"   {json.dumps(q)[:120]}  lua {w}  core {g}")
sys.exit(1 if bad or len(got) != len(qs) else 0)
