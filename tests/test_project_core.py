"""What the project keeps for the score, read by the core (core/score_core/src/project.rs,
ScoreCore_ProjectRead: docs/HOSTS.md, phase 3) through the host (the fake REAPER's functions): a
value longer than the host's first buffer read whole, and a credit's bytes that aren't UTF-8 kept.
(Its comparisons with the Lua's readers and writers went with them, 2026-12-11: docs/HOSTS.md,
phase 6 step 7.) Skipped when the core's library isn't built.

usage: python tests/test_project_core.py"""
import locale
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
from luaenv import BUILD, CRATE, DLL, core_functions, runtime  # noqa: E402

MOCK = (ROOT / "tests" / "mock_reaper.lua").as_posix()
fails = 0


def check(name, ok, detail=""):
    global fails
    print(("PASS " if ok else "FAIL ") + name + ("" if ok else f"  ({detail})"))
    if not ok:
        fails += 1


locale.setlocale(locale.LC_CTYPE, "C")          # (Lua as REAPER runs it)

if not DLL.exists():
    print(f"SKIP: no {DLL} (cargo {' '.join(BUILD)} in {CRATE.relative_to(ROOT).as_posix()})")
    sys.exit(0)

lua = runtime()
lua.execute(f'MOCK = dofile([[{MOCK}]]); MOCK_PORT = nil')
core = core_functions(lua)
for name in ("ProjectRead", "ProjectWrite", "Error"):
    lua.globals().reaper["ScoreCore_" + name] = core[name]
lua.execute(r'''
  S = require("score_reads")
  -- (a message's bytes past ASCII as \xNN: Python takes text as UTF-8)
  function clean(t) return (tostring(t):gsub("[\128-\255%z]", function(c) return string.format("\\x%02x", c:byte()) end)) end
''')

# a value longer than the host's first buffer, and bytes that aren't UTF-8
r = lua.eval(r'''(function()
  MOCK.projext = {}
  local list = {}
  for i = 1, 3000 do list[i] = "dyn|p|" .. (i * 240) .. "|{ABCDEF}:" .. (i % 3) end
  MOCK.projext["ScoreEditor/hidden_marks"] = table.concat(list, "\n")
  MOCK.projext["ScoreEditor/credit_title"] = "Caf\233 \255"
  local h, c = S.hidden_marks(0), S.credits(0)
  local n = 0
  for _ in pairs(h) do n = n + 1 end
  return n == 3000 and h["dyn|p|720000|{ABCDEF}:0"] == true and #MOCK.projext["ScoreEditor/hidden_marks"] > 60000
         and c.title == "Caf\233 \255", clean(n .. " keys, title " .. tostring(c.title))
end)()''')
check("a 60 KB value read whole through the host's NeedBig buffer; a credit's bytes that aren't UTF-8 kept", r[0], r[1])

print("FAILS:", fails)
sys.exit(1 if fails else 0)
