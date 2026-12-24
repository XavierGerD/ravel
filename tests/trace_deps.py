"""Runs one suite as `python tests/<suite>.py` would, and writes down what it read: tests/run.py's.

    python tests/trace_deps.py <trace.json> <suite.py>

The trace: the project's Python modules imported, the files opened (by Python or by the tests' Lua) or
asked for, the folders listed, the libraries loaded, and whether another program was run. Files asked for
and not there count too: one made later changes what the suite does."""
import json
import os
import runpy
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
APART = (REPO / ".venv", REPO / ".git")
opened, asked, listed, loaded = set(), set(), set(), set()
programs = False

# the tests' Lua opens its files itself, past Python: told of here, then opened as ever
LUA = """
local told = ...
local open, load, run = io.open, loadfile, dofile
io.open = function(path, ...) told(path); return open(path, ...) end
loadfile = function(path, ...) if path then told(path) end return load(path, ...) end
dofile = function(path) if path then told(path) end return run(path) end
table.insert(package.searchers, 1, function(name)
  local path = package.searchpath(name, package.path)
  if path then told(path) end
end)
"""


def note(into, path):
    if isinstance(path, (str, bytes, os.PathLike)):
        into.add(os.path.abspath(os.fsdecode(path)))


def heard(event, args):
    # (an import lists sys.path's folders: what it finds there is among the modules)
    global programs
    if event == "open":
        note(opened, args[0])
    elif event in ("os.listdir", "os.scandir") and "importlib" not in sys._getframe(1).f_code.co_filename:
        note(listed, args[0] if args[0] is not None else ".")
    elif event == "ctypes.dlopen":
        note(loaded, args[0])
    elif event in ("subprocess.Popen", "os.system", "os.posix_spawn", "os.exec"):
        programs = True


def asking(real):
    def ask(path):
        note(asked, path)
        return real(path)
    return ask


def main():
    out, suite = sys.argv[1], os.path.abspath(sys.argv[2])
    from lupa import lua54
    runtime = lua54.LuaRuntime

    def traced(*args, **kw):
        lua = runtime(*args, **kw)
        lua.execute(LUA, lambda path: note(opened, path))
        return lua
    lua54.LuaRuntime = traced
    os.path.exists, os.path.isfile = asking(os.path.exists), asking(os.path.isfile)
    sys.addaudithook(heard)
    sys.argv = [suite]
    try:
        runpy.run_path(suite, run_name="__main__")
    finally:
        modules = {os.path.abspath(f) for m in list(sys.modules.values()) if (f := getattr(m, "__file__", None))}
        trace = {"modules": modules - {os.path.abspath(__file__)}, "opened": opened, "asked": asked, "listed": listed, "loaded": loaded}
        trace = {k: sorted(p for p in v if Path(p).is_relative_to(REPO) and not any(Path(p).is_relative_to(a) for a in APART)) for k, v in trace.items()}
        Path(out).write_text(json.dumps({**trace, "programs": programs}))


if __name__ == "__main__":
    main()
