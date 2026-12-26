"""Runs the tests that something changed for, and only those: .venv/bin/python tests/run.py

    tests/run.py                    what isn't known to pass as things are now
    tests/run.py undo cargo:        only the suites with one of these in their names
    tests/run.py -n                 says what would run and why, and runs nothing
    tests/run.py --all              everything, whatever is known
    tests/run.py -j 1               one Python suite at a time

The suites: each tests/test_*.py, and `cargo test` in each crate that has tests and builds here (cargo:<crate>).
The core's library that the Python suites load is built first (tools/luaenv.py), so it's never an old one;
--no-build leaves it as it is.

A suite that passes is kept with what it read (tests/trace_deps.py: modules, files, the tests' Lua, the core's
library), each by its content. While all of that is the same it isn't run again; the last few passes are kept,
so going back to an earlier state runs nothing either. Only passes are kept: what fails, skips itself, or had a
file change while it ran is run the next time.

  - Comments and layout in Python don't count, nor what an imported suite has for itself alone: a check added
    to test_editing.py's main() runs test_editing, not the forty suites that import its Session.
  - A change to the core that changes its library runs every suite that loads it: which of its functions a suite
    needs isn't followed.
  - A suite that runs other programs (test_app, test_mac_native) counts all the native sources as read.

Kept in tests/.cache, which can be deleted at any time."""
import argparse
import ast
import hashlib
import json
import os
import platform
import re
import subprocess
import sys
import tempfile
import time
import tomllib
from concurrent.futures import ThreadPoolExecutor, as_completed
from functools import cache
from importlib.metadata import distributions
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TESTS = ROOT / "tests"
CACHE = TESTS / ".cache"
KEPT = 8                                             # (passes kept for each suite)
MADE = {"target", "build", "dist", "out", "__pycache__", ".cache"}      # (folders of built things)
NATIVE = ("core", "macos", "hosts", "assets")
CORES = os.cpu_count() or 2


def digest(data):
    return hashlib.sha256(data).hexdigest()[:20]


# ---- what a suite read, by its content (each worked out once a run: `forget` before a suite's pass is kept) ----

@cache
def file_print(path):
    p = ROOT / path
    return digest(p.read_bytes()) if p.is_file() else "a folder" if p.is_dir() else "none"


@cache
def tree(top):
    """the sources under a folder: { path: content }"""
    out = {}
    for folder, folders, files in os.walk(ROOT / top):
        folders[:] = sorted(f for f in folders if f not in MADE)
        for f in sorted(files):
            if f not in (".DS_Store", ".gitignore"):
                path = (Path(folder) / f).relative_to(ROOT).as_posix()
                out[path] = file_print(path)
    return out


@cache
def parsed(path):
    return ast.parse((ROOT / path).read_bytes())


def names_in(node, bare):
    """the names a piece of Python uses; bare: its own module's too, not only those asked of another"""
    out = set()
    for n in ast.walk(node):
        if isinstance(n, ast.Attribute):
            out.add(n.attr)
        elif isinstance(n, ast.alias):
            out.add(n.name)
        elif isinstance(n, ast.Constant) and isinstance(n.value, str) and n.value.isidentifier():
            out.add(n.value)                         # (getattr, globals)
        elif bare and isinstance(n, ast.Name):
            out.add(n.id)
    return out


@cache
def asked_of_others(path):
    return names_in(parsed(path), False)


def is_main_guard(node):
    return isinstance(node, ast.If) and ast.unparse(node.test) == "__name__ == '__main__'" and not node.orelse


@cache
def module_print(path, wanted):
    """an imported module: all of it but its __main__ block and the functions nothing else reaches
    (wanted: the names the other modules ask for)"""
    body = [n for n in parsed(path).body if not is_main_guard(n)]
    plain = {id(n): n for n in body if isinstance(n, (ast.FunctionDef, ast.AsyncFunctionDef)) and not n.decorator_list}
    names, waiting = set(wanted), dict(plain)
    for n in body:
        if id(n) not in plain:
            names |= names_in(n, True)
    while reached := [k for k, n in waiting.items() if n.name in names or "*" in names]:
        for k in reached:
            names |= names_in(waiting.pop(k), True)
    return digest("\n".join(ast.dump(n) for n in body if id(n) not in waiting).encode())


def python_prints(suite, modules):
    out = {suite: digest(ast.dump(parsed(suite)).encode())}
    for m in modules:
        if not (ROOT / m).is_file():
            out[m] = "none"
            continue
        others = [asked_of_others(o) for o in {suite, *modules} - {m} if (ROOT / o).is_file()]
        defined = {n.name for n in parsed(m).body if isinstance(n, (ast.FunctionDef, ast.AsyncFunctionDef))} | {"*"}
        out[m] = module_print(m, frozenset(defined & set().union(*others)))
    return out


def forget():
    for f in (file_print, tree, parsed, asked_of_others, module_print):
        f.cache_clear()


@cache
def tool_version(*command):
    try:
        return subprocess.run(command, capture_output=True, text=True).stdout.strip()
    except OSError:
        return "none"


@cache
def surroundings():
    """what isn't a file of the project's: Python, its packages, the system, the variables the tests look at"""
    packages = sorted({f"{d.metadata['Name']} {d.version}" for d in distributions()})
    seen = {k: v for k, v in os.environ.items() if k.startswith(("SCORE_", "RAVEL_", "LC_", "PYTHON")) or k in ("LANG", "RUSTFLAGS")}
    return digest(json.dumps([sys.version, platform.platform(), packages, sorted(seen.items())]).encode())


@cache
def native():
    """what cargo is started through on an Apple Silicon Mac: from an Intel Python, under Rosetta, the compiler
    and linker would start as Intel's too, which the command line tools may not have"""
    arm = sys.platform == "darwin" and tool_version("/usr/sbin/sysctl", "-n", "hw.optional.arm64") == "1"
    return ["/usr/bin/arch", "-arm64"] if arm else []


# ---- the suites ----

class Suite:
    compiles = False

    def __init__(self, name):
        self.name = name
        self.file = CACHE / (re.sub(r"\W+", "_", name) + ".json")
        try:
            self.passes = json.loads(self.file.read_text())
        except (OSError, ValueError):
            self.passes = []                         # [{ prints, seconds, and what a Python suite read }], the latest first

    def why(self):
        """why it has to run, or None: it passed as things are now"""
        now = None
        for p in self.passes:
            prints = self.prints(p)
            if prints == p["prints"]:
                return None
            now = now or (p["prints"], prints)
        if not now:
            return "no pass kept"
        was, got = now
        changed = sorted(k for k in was.keys() | got.keys() if was.get(k) != got.get(k))
        return "changed: " + ", ".join(changed[:3]) + (f" and {len(changed) - 3} more" if len(changed) > 3 else "")

    def keep(self, entry, started, seconds):
        """a pass written down, unless a file it read changed while it ran"""
        prints = self.prints(entry)
        for k in prints:
            p = ROOT / k
            if p.is_file() and p.stat().st_mtime_ns > started:
                return f"not kept: {k} changed while it ran"
        self.passes = [{**entry, "prints": prints, "seconds": seconds}] + [p for p in self.passes if p["prints"] != prints]
        del self.passes[KEPT:]
        CACHE.mkdir(exist_ok=True)
        new = self.file.with_suffix(f".{os.getpid()}.new")
        new.write_text(json.dumps(self.passes))
        new.replace(self.file)
        return ""


class PythonSuite(Suite):
    def __init__(self, path):
        super().__init__(path.stem)
        self.path = path.relative_to(ROOT).as_posix()
        self.compiles = re.search(r"^import subprocess", path.read_text(encoding="utf-8"), re.M) is not None

    def prints(self, read):
        out = {"(Python, packages, system, variables)": surroundings(), **python_prints(self.path, read["modules"])}
        for p in read["files"]:
            out[p] = file_print(p)
        for p in read["asked"]:
            out.setdefault(p, "there" if (ROOT / p).exists() else "none")
        for p in read["listed"]:
            names = sorted(n for n in os.listdir(ROOT / p) if n not in MADE | {".DS_Store"}) if (ROOT / p).is_dir() else None
            out[p + "/"] = digest(json.dumps(names).encode())
        if read["programs"]:
            for top in NATIVE:
                out.update(tree(top))
            out.update({p.relative_to(ROOT).as_posix(): file_print(p.relative_to(ROOT).as_posix()) for p in TESTS.glob("*.m")})
            out["(rustc)"], out["(clang)"] = tool_version("rustc", "-vV"), tool_version("clang", "--version")
        return out

    def command(self, trace):
        return [sys.executable, str(TESTS / "trace_deps.py"), trace, str(ROOT / self.path)]

    def read(self, trace):
        """what the trace says it read, without what the tests and the builds make"""
        t = json.loads(Path(trace).read_text())
        rel = {k: [Path(os.path.relpath(p, ROOT)) for p in t[k]] for k in ("modules", "opened", "asked", "listed", "loaded")}
        source = lambda p: not (MADE - {"dist"}) & set(p.parts) and p.suffix != ".pyc"      # (dist: committed, and read)
        given = lambda p: "out" not in p.parts and "__pycache__" not in p.parts      # (a library's there or not: counts)
        modules = {p.as_posix() for p in rel["modules"] if p.suffix == ".py"} - {self.path}
        files = {p.as_posix() for p in rel["opened"] if source(p)} | {p.as_posix() for p in rel["loaded"]}
        return {"modules": sorted(modules), "files": sorted(files - modules - {self.path}),
                "asked": sorted(p.as_posix() for p in rel["asked"] if given(p)),
                "listed": sorted(p.as_posix() for p in rel["listed"] if source(p)), "programs": t["programs"]}


class CargoSuite(Suite):
    compiles = True

    def __init__(self, crate):
        super().__init__("cargo:" + crate.name)
        self.crate = crate

    def crates(self):
        """the crate and those it's built from"""
        found, waiting = [], [self.crate]
        while waiting:
            c = waiting.pop()
            if c in found:
                continue
            found.append(c)
            made = tomllib.loads((c / "Cargo.toml").read_text(encoding="utf-8"))
            for part in [made, *made.get("target", {}).values()]:
                for kind in ("dependencies", "dev-dependencies", "build-dependencies"):
                    waiting += [(c / d["path"]).resolve() for d in part.get(kind, {}).values() if isinstance(d, dict) and "path" in d]
        return found

    def prints(self, read):
        out = {"(Python, packages, system, variables)": surroundings(), "(rustc)": tool_version("rustc", "-vV"), **tree("assets"),
               **{p: file_print(p) for p in ("Cargo.toml", "Cargo.lock", ".cargo/config.toml")}}      # (the workspace's)
        for c in self.crates():
            out.update(tree(c.relative_to(ROOT).as_posix()))
        return out

    def command(self, trace):
        return [*native(), "cargo", "test", "--quiet", "--manifest-path", str(self.crate / "Cargo.toml")]

    def read(self, trace):
        return {}


def suites():
    out = [PythonSuite(p) for p in sorted(TESTS.glob("test_*.py"))]
    for toml in sorted(ROOT.glob("core/*/Cargo.toml")) + sorted(ROOT.glob("macos/*/Cargo.toml")) + sorted(ROOT.glob("windows/*/Cargo.toml")) + sorted(ROOT.glob("linux/*/Cargo.toml")) + sorted(ROOT.glob("hosts/**/Cargo.toml")):
        crate = toml.parent
        if MADE & set(crate.relative_to(ROOT).parts) or crate.name == "window_spike":
            continue
        if (crate.name == "score_view" or "windows" in crate.parts) and sys.platform != "win32" or "macos" in crate.parts and sys.platform != "darwin":
            continue
        if any("#[test]" in p.read_text(encoding="utf-8") for d in ("src", "tests") for p in (crate / d).rglob("*.rs")):
            out.append(CargoSuite(crate))
    return out


# ---- the run ----

def run(suite):
    """(passed, skipped itself, its output, its entry, when it started, seconds)"""
    env = {**os.environ, "CARGO_BUILD_JOBS": str(max(1, CORES // 2)), "PYTHONIOENCODING": "utf-8"}
    with tempfile.TemporaryDirectory() as tmp:
        trace = os.path.join(tmp, "trace.json")
        started = time.time_ns()
        r = subprocess.run(suite.command(trace), cwd=ROOT, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        text = r.stdout.decode("utf-8", "replace")
        passed = r.returncode == 0 and not re.search(r"^FAIL\b", text, re.M)
        skipped = passed and re.search(r"^SKIP\b", text, re.M) is not None
        try:
            entry = suite.read(trace)
        except (OSError, ValueError):
            entry = None                             # (it ended without a trace: nothing to keep it by)
        return passed, skipped, text, entry, started, round((time.time_ns() - started) / 1e9, 1)


def build():
    """the core's library, from the sources as they are"""
    sys.path.insert(0, str(ROOT / "tools"))
    from luaenv import BUILD, CRATE
    print(f"Building the core ({CRATE.relative_to(ROOT).as_posix()})...", flush=True)
    r = subprocess.run([*native(), "cargo", *BUILD, "--quiet"], cwd=CRATE)
    if r.returncode:
        sys.exit("The core doesn't build: nothing run.")


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("names", nargs="*")
    a.add_argument("-n", "--dry-run", action="store_true")
    a.add_argument("--all", action="store_true")
    a.add_argument("--no-build", action="store_true")
    a.add_argument("-j", "--jobs", type=int, default=max(1, CORES // 2))
    a = a.parse_args()
    chosen = [s for s in suites() if not a.names or any(n in s.name for n in a.names)]
    if not chosen:
        sys.exit("No suite has that in its name.")
    if not a.no_build and any(isinstance(s, PythonSuite) for s in chosen):
        build()
    todo = [(s, why) for s in chosen if (why := "--all" if a.all else s.why())]
    print(f"{len(chosen) - len(todo)} of {len(chosen)} suites unchanged since they passed; {len(todo)} to run", flush=True)
    if a.dry_run:
        for s, why in todo:
            print(f"  {s.name}  ({why})")
        return 0
    todo.sort(key=lambda t: -t[0].passes[0]["seconds"] if t[0].passes else -1e9)      # (the longest first)
    failed, began = [], time.time()
    # (what compiles goes one at a time, on half the processor, beside the others)
    with ThreadPoolExecutor(max(1, a.jobs)) as pool, ThreadPoolExecutor(1) as compiling:
        jobs = {(compiling.submit(run, s) if s.compiles else pool.submit(run, s)): (s, why) for s, why in todo}
        try:
            for job in as_completed(jobs):
                s, why = jobs[job]
                passed, skipped, text, entry, started, seconds = job.result()
                note = ""
                if passed and not skipped:
                    forget()                         # (the files as they are now, not as they were when the run began)
                    note = s.keep(entry, started, seconds) if entry is not None else "not kept: no trace"
                print(f"{'SKIP' if skipped else 'PASS' if passed else 'FAIL'} {s.name}  {seconds} s  ({note or why})", flush=True)
                if not passed:
                    failed.append(s.name)
                    lines = text.rstrip().splitlines()
                    said = [x for x in lines if re.match(r"FAIL\b", x)]
                    print("\n".join("    " + x for x in (said if said and "Traceback" not in text else lines[-40:])), flush=True)
        except KeyboardInterrupt:
            pool.shutdown(cancel_futures=True, wait=False)
            compiling.shutdown(cancel_futures=True, wait=False)
            raise
    print(f"{len(todo) - len(failed)} passed, {len(failed)} failed, {len(chosen) - len(todo)} unchanged, {time.time() - began:.0f} s"
          + (": " + ", ".join(sorted(failed)) if failed else ""))
    return 1 if failed else 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyboardInterrupt:
        sys.exit(130)
