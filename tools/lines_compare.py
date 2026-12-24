"""The native core's drawing of a page's lines against the Lua's: in a
golden dump's directory, lines.txt (what the editor sent the native view, each line after
"@line") against rust_lines.txt, and the pages' own drawing (scene.txt's "P i" blocks) against
rust_decor.txt; op by op, numbers within a tolerance (mm).
usage: lines_compare.py DIR [...] [--tol 0.002]"""
import sys
from pathlib import Path


def blocks(text, head):
    """the ops after each line starting with `head` (others: none), as token lists"""
    out, cur = [], None
    for ln in text.split("\n"):
        if not ln:
            continue
        if ln.startswith(head):
            cur = []
            out.append(cur)
        elif ln[0] in "GBWSI" and head == "P " and ln[1:2] == " " and cur is not None and ln.split()[0] in ("I",):
            cur = None                                 # (the scene's lines' places: not a page's drawing)
        elif cur is not None:
            cur.append(ln.split())
    return out


def same(a, b, tol):
    if len(a) != len(b) or a[0] != b[0]:
        return False
    for x, y in zip(a[1:], b[1:]):
        if x == y:
            continue
        try:
            if abs(float(x) - float(y)) > tol:
                return False
        except ValueError:
            return False
    return True


def compare(name, want, got, tol):
    bad = 0
    if len(want) != len(got):
        print(f"  {name}: {len(want)} in the Lua's, {len(got)} in the core's")
    for i, (w, g) in enumerate(zip(want, got)):
        diffs = [j for j in range(max(len(w), len(g))) if j >= len(w) or j >= len(g) or not same(w[j], g[j], tol)]
        if diffs or len(w) != len(g):
            bad += 1
            print(f"  {name} {i + 1}: {len(w)} ops / {len(g)}, {len(diffs)} differ")
            for j in diffs[:6]:
                print(f"     op {j + 1}  lua  {' '.join(w[j]) if j < len(w) else '-'}")
                print(f"     {' ' * len(str(j + 1))}     core {' '.join(g[j]) if j < len(g) else '-'}")
    return bad


def main():
    args, tol = sys.argv[1:], 0.002
    if "--tol" in args:
        i = args.index("--tol")
        tol = float(args[i + 1])
        args = args[:i] + args[i + 2:]
    failed = 0
    for d in map(Path, args):
        lw = blocks((d / "lines.txt").read_text(encoding="utf-8"), "@line")
        lg = blocks((d / "rust_lines.txt").read_text(encoding="utf-8"), "@line")
        pw = blocks((d / "scene.txt").read_text(encoding="utf-8"), "P ")
        pg = blocks((d / "rust_decor.txt").read_text(encoding="utf-8"), "P ")
        print(f"{d.name}:")
        bad = compare("line", lw, lg, tol) + compare("page", pw, pg, tol)
        n = sum(len(b) for b in lw)
        print(f"  {len(lw)} lines ({n} ops), {len(pw)} pages: {'the same' if not bad and len(lw) == len(lg) and len(pw) == len(pg) else f'{bad} differ'}")
        failed += bad or len(lw) != len(lg) or len(pw) != len(pg)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
