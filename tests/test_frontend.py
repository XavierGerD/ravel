"""The editor's drawing against the fake REAPER in mock_reaper.lua (run, which other suites import), and the checks that
need what only it has: a track's instrument, the project's old view setting, and on Windows the extension's own drawing
(examples/render, examples/host). The rest is checked in core/score_ffi/tests/{window,setup,pages,drawn}.rs (cargo test)."""
import json
import os
import re
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
from luaenv import runtime, to_py  # noqa: E402

SCRIPT = (ROOT / "tests" / "editor.lua").as_posix()
MOCK = (ROOT / "tests" / "mock_reaper.lua").as_posix()

sys.stdout.reconfigure(errors="replace")   # music-font characters in details
fails = 0
NV_STRINGS = False                         # (this suite's own runs: True, main; others importing run: gfx's alone)
SCORE_LEFT = 90     # (score glyphs right of this: the names gutter; pages: the note palette, 80 px)

_glyph_rt = runtime()
_glyphs = to_py(_glyph_rt.eval('(require("score_glyphs")).glyphs'))
_music_ascent = float(_glyph_rt.eval('(require("score_glyphs")).ascent')) / float(_glyph_rt.eval('(require("score_glyphs")).em'))
_dyn_text = _glyph_rt.eval('(function(s) return require("score_glyphs").dyn_text(s) end)')
_metro_text = _glyph_rt.eval('(function(s) return require("score_glyphs").metro.map[s] end)')
def glyph(name):
    return chr(_glyphs[name]["cp"])
NOTEHEADS = {glyph("noteheadBlack"), glyph("noteheadHalf"), glyph("noteheadWhole")}
NOTEHEAD_BLACK = glyph("noteheadBlack")
NOTEHEAD_HALF = glyph("noteheadHalf")
NOTEHEAD_BLACK_HEX = NOTEHEAD_BLACK.encode("utf-8").hex()
NOTEHEAD_HALF_HEX = NOTEHEAD_HALF.encode("utf-8").hex()
CLEFS = {glyph("clefG"), glyph("clefF")}
CLEF_G = glyph("clefG")
CLEF_F = glyph("clefF")
TIME_4 = glyph("time4")
PEDALS = {glyph("pedalPed"), glyph("pedalUp")}
METRO_CHARS = {_metro_text(s) for s in "qhe."}
METRO_MARKS = {_metro_text(s) for s in ("q", ".")}
METRO_MARK_HEX = {s.encode("utf-8").hex() for s in METRO_CHARS}

def decode_hex_text(line):
    try:
        return bytes.fromhex(line.split()[-1]).decode("utf-8")
    except Exception:
        return ""


def check(label, ok, detail=""):
    global fails
    fails += not ok
    print(("PASS " if ok else "FAIL ") + label + (f"  ({detail})" if detail else ""))


def run(lua_setup, frames=40, events=None):
    lua = runtime()
    mock = lua.execute(f'MOCK = dofile([[{MOCK}]]); return MOCK')
    def listing(path):                                      # (the resource folder's files: MOCK.fs)
        names = sorted(f for f in os.listdir(path) if os.path.isfile(os.path.join(path, f))) if os.path.isdir(path) else []
        return lua.table(*names)
    mock.fs = lua.table_from({"mkdir": lambda path: os.makedirs(path, exist_ok=True), "list": listing})
    if NV_STRINGS:                                          # (the native view's text in MOCK.strings)
        lua.execute("MOCK.nv_strings = true")
    lua.execute(lua_setup)
    lua.execute(f"MOCK.max_frames = {frames}")
    lua.execute(f'arg = nil; local f = assert(loadfile([[{SCRIPT}]])); f()')
    errors = None
    for frame in range(frames + 5):
        if events and frame in events:
            lua.execute(events[frame])
        fn = mock.deferred
        if fn is None:
            break
        mock.deferred = None
        try:
            fn()
        except Exception as e:  # Lua runtime error
            errors = str(e)
            break
    if mock.atexit:
        mock.atexit()
    return lua, mock, errors


ORCH = """
local Q = 960
local function line(pitches, dur)
  local out, t = {}, 0
  for _, p in ipairs(pitches) do out[#out + 1] = { t, t + dur, p, p == 67 }; t = t + dur end
  return out
end
MOCK.setup({
  { name = "Strings" },                                                     -- folder
  { name = "Violins I", parent = 1, items = { { pos = 0, len = 8, notes = line({67, 69, 71, 72, 74, 72, 71, 69, 67, 66, 67}, Q // 2) } } },
  { name = "Violas", parent = 1, items = { { pos = 0, len = 8, notes = line({60, 62, 64, 62}, Q * 2) } } },
  { name = "Cellos", parent = 1, items = { { pos = 2, len = 6, notes = line({48, 43, 45, 50}, Q) } } },
  { name = "Piano", items = { { pos = 0, len = 8, notes = { {0, Q * 4, 60}, {0, Q * 4, 64}, {0, Q * 4, 67}, {0, Q * 4, 36} } } } },
}, { 1 })
"""

CAP_ST_PV = ('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
             'if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end\n')


def staff_point(setup, staff=1, names=False):
    """a screen point on a staff of the first line (its middle line): on its name,
    left of the line's music, or in its first bar"""
    lua, _, _ = run(setup, frames=6, events={4: CAP_ST_PV})
    return tuple(to_py(lua.eval(f"""(function()
      local st, PV = MOCK.ST, MOCK.PV
      local sy, lay = st.pages.systems[1], st.layout
      local x0 = require("score_where").system_rect(sy)
      local m = lay.measures[sy.m1]
      local x, y = require("score_where").screen_of(m.x + m.w * 0.5, lay.staves[{staff}].top + 2)
      return {{ {"x0 + 4" if names else "x"}, y }}
    end)()""")))


TOOLBAR = 94                                                # the ribbon's height


def main():
    global fails, NV_STRINGS
    NV_STRINGS = True
    # (a project kept following REAPER's selected tracks, a view since taken out: every track too)
    lua, mock, err = run(ORCH + 'MOCK.projext["ScoreEditor/view"] = "selected"\n', frames=5)
    names = [s for s in to_py(mock.strings) if s in ("Violins I", "Violas", "Cellos", "Piano", "Strings")]
    check("a project saved following the selected tracks: every MIDI track shown", names == ["Violins I", "Violas", "Cellos", "Piano"], names)
    # a Sample ensemble folder hosts the instrument: still no staff for it
    ens = ORCH.replace('{ name = "Strings" }', '{ name = "Strings", instrument = 0 }')
    lua, mock, err = run(ens, frames=5)
    names = [s for s in to_py(mock.strings) if s in ("Violins I", "Violas", "Cellos", "Piano", "Strings")]
    check("a folder track hosting an instrument gets no staff", err is None and "Strings" not in names and "Violins I" in names, (err, names))

    LONG = """
local Q = 960
local notes, t = {}, 0
for i = 1, 96 do notes[#notes + 1] = { t, t + Q, 60 + (i * 5) % 12, false }; t = t + Q end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 48, notes = notes } } } }, { 1 })
MOCK.ext["ScoreEditor/page"] = "1"; MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    NV = LONG + "MOCK.native_view()\n"
    out_dir = tempfile.mkdtemp().replace("\\", "/")     # (forward slashes: the path goes into a Lua string)
    # what it was sent, drawn by the extension's own drawing into a PNG (when it's built)
    render = ROOT / "hosts" / "reaper" / "score_view" / "target" / "release" / "examples" / "render.exe"
    if render.exists():
        import subprocess
        lua, mock, err = run(NV + 'MOCK.projext["ScoreEditor/credit_title"] = "Symphony No. 1"', frames=12,
                             events={4: "MOCK.cursor = 6.2", 10: f'MOCK.nv_dump([[{out_dir}/view.txt]])'})
        r = subprocess.run([str(render), f"{out_dir}/view.txt", f"{out_dir}/view.png"], capture_output=True, text=True)
        png = Path(f"{out_dir}/view.png")
        check("...what it was sent drawn offscreen by the extension's own drawing (examples/render: a PNG)",
              err is None and r.returncode == 0 and png.exists() and png.stat().st_size > 2000, (err, r.returncode, r.stderr[-200:]))
        print("     (that drawing: " + str(png) + ")")
        # on the view's own pixels (B55): staves of 4.5 mm, a zoom of 27 pixels a space: the staff lines
        # evenly apart and of one weight (recorded on a grid of their own first, at 11 pixels a mm,
        # then put on the view's, they were 25 to 28 pixels apart), a notehead in a space halfway
        # between its two lines, stems all one width, crisp (barlines theirs)
        from PIL import Image
        HD = """
local Q = 960
local notes, t = {}, 0
for _, p in ipairs({ 57, 59, 60, 62, 64, 65, 67, 69, 71, 72, 74, 76, 77, 79, 81, 83, 84 }) do notes[#notes + 1] = { t, t + Q // 2, p, false }; t = t + Q // 2 end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 16, notes = notes, ccs = {} } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"; MOCK.ext["ScoreEditor/staff_mm"] = "4.5"
gfx.w, gfx.h = 1600, 700
MOCK.native_view()
"""
        lua, mock, err = run(HD, frames=16, events={8: "MOCK.nv_move(400, 350, 27)", 14: f'MOCK.nv_dump([[{out_dir}/heads.txt]])'})
        r = subprocess.run([str(render), f"{out_dir}/heads.txt", f"{out_dir}/heads.png"], capture_output=True, text=True)
        im = Image.open(f"{out_dir}/heads.png").convert("L")
        im = im.crop((80, TOOLBAR, *im.size))         # (the score's place)
        W, H = im.size
        pix = im.load()
        def runs(x):
            out, start = [], None
            for y in range(H):
                d = pix[x, y] < 110
                if d and start is None: start = y
                if not d and start is not None: out.append((start, y - 1)); start = None
            return out
        staff = next((rs for x in range(W - 1, 0, -1) for rs in [runs(x)] if len(rs) == 5 and all(b - a < 6 for a, b in rs)), None)
        gaps = [staff[i + 1][0] - staff[i][0] for i in range(4)] if staff else []
        weights = {b - a for a, b in staff} if staff else set()
        mids = [(a + b + 1) / 2 for a, b in staff] if staff else []
        offs = []                                       # (each notehead in a space inside the staff: off its middle)
        if staff:
            gap = (staff[4][0] - staff[0][0]) / 4
            cols = [(x, a, b) for x in range(300, W) for a, b in runs(x) if gap * 0.35 < b - a + 1 < gap * 1.6]  # (past the clef)
            for i in range(4):                          # (each head: its tallest column)
                lo, hi, mid = staff[i][1], staff[i + 1][0], (mids[i] + mids[i + 1]) / 2
                found = [(x, a, b) for x, a, b in cols if a >= lo - gap * 0.15 and b <= hi + gap * 0.15
                         and abs((a + b + 1) / 2 - mid) < gap * 0.35]
                found.sort()
                group = []
                for c in found + [None]:
                    if group and (c is None or c[0] - group[-1][0] > 2):
                        x, a, b = max(group, key=lambda g: g[2] - g[1])
                        offs.append((a + b + 1) / 2 - (mids[i] + mids[i + 1]) / 2)
                        group = []
                    if c is not None: group.append(c)
        stems = []                                    # (crisp runs across the middle spaces: stems, barlines)
        for y in ((mids[1] + mids[2]) / 2, (mids[2] + mids[3]) / 2) if staff else ():
            row = [pix[x, int(y)] for x in range(W)]
            x = 1
            while x < W - 1:
                if row[x] == 0:
                    x0 = x
                    while x < W and row[x] == 0: x += 1
                    if x < W and row[x0 - 1] == 255 and row[x] == 255 and x - x0 <= 6: stems.append(x - x0)
                x += 1
        check("...on the view's own pixels (4.5 mm staves, 27 pixels a space): the staff lines evenly apart, one weight; "
              "noteheads in spaces halfway between their lines; stems one width (B55)",
              err is None and r.returncode == 0 and staff is not None and max(gaps) - min(gaps) <= 1 and len(weights) == 1
              and offs and max(abs(o) for o in offs) <= (gaps[0] * 0.35 if gaps else 0.5)
              and set(stems) <= {round(0.12 * 27), round(0.16 * 27)}
              and stems.count(round(0.12 * 27)) >= 8, (gaps, weights, sorted(set(offs)), sorted(stems)))
    # the view in a window of its own titled Score Editor, off the screen (examples/host): attached,
    # drawn on the GPU, the wheel, Ctrl+wheel, middle and Alt drags moving it, the rest the window's
    host = ROOT / "hosts" / "reaper" / "score_view" / "target" / "release" / "examples" / "host.exe"
    if render.exists() and host.exists():
        r = subprocess.run([str(host), f"{out_dir}/view.txt"], capture_output=True, text=True, timeout=60)
        check("...in a window: attached, drawn on the GPU, panned and zoomed there (examples/host)",
              r.returncode == 0 and r.stdout.count("PASS") >= 10, [l for l in r.stdout.splitlines() if not l.startswith("PASS")][:4])

    print("FAILS:", fails)
    sys.exit(1 if fails else 0)


if __name__ == "__main__":
    main()
