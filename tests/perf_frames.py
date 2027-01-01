"""Frame costs on a real REAPER project (tools/rpp_to_mock.py): idle frames, mouse moves, note input, a
click, drags, scrolling, zooming and playback. For each, the time per frame (mean, worst: the script and
the core's, without the view's drawing) and what the native view is sent (calls a frame, the overlay's size).
usage: python tests/perf_frames.py <project.rpp> [profile <scenario>]"""
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
sys.path.insert(0, str(ROOT / "tests"))
from rpp_to_mock import lua_setup  # noqa: E402
from luaenv import runtime, to_py  # noqa: E402

MOCK = (ROOT / "tests" / "mock_reaper.lua").as_posix()
SCRIPT = (ROOT / "tests" / "editor.lua").as_posix()
_glyph_rt = runtime()
_glyphs = to_py(_glyph_rt.eval('(require("score_glyphs")).glyphs'))
_music_em = float(_glyph_rt.eval('(require("score_glyphs")).em'))
_music_ascent = float(_glyph_rt.eval('(require("score_glyphs")).ascent')) / _music_em
NOTEHEADS = {chr(_glyphs[n]["cp"]) for n in ("noteheadBlack", "noteheadHalf", "noteheadWhole")}
SCORE_LEFT = 90       # (pages: no names gutter; the note palette, 80 px, then the pages)


def music_center(o, name):
    g = _glyphs[name]
    sp = o["size"] / _music_em
    return (o["x"] + (g["x0"] + g["x1"]) * sp / 2,
            o["y"] + _music_ascent * o["size"] - (g["y0"] + g["y1"]) * sp / 2)


class Session:
    """The real script running against the fake REAPER, one frame at a time."""

    def __init__(self, setup):
        self.lua = runtime()
        self.mock = self.lua.execute(f"MOCK = dofile([[{MOCK}]]); return MOCK")
        self.lua.execute('MOCK.ext["ScoreEditor/radial_menu"] = "0"')
        self.lua.execute(setup)
        self.lua.execute("MOCK.max_frames = 1000000")
        self.lua.execute(f"local f = assert(loadfile([[{SCRIPT}]])); f()")

    def frame(self, snippet=None):
        if snippet:
            self.lua.execute(snippet)
        fn = self.mock.deferred
        self.mock.deferred = None
        fn()

    def idle(self, n=2):
        for _ in range(n):
            self.frame()

    def heads(self):
        """screen centres of the drawn noteheads, in reading order: line by line (MOCK.system_at), left to right"""
        self.idle()
        self.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
        ops = to_py(self.mock.ops) or []
        pts = [music_center(o, "noteheadBlack") for o in ops if o["op"] == "text" and o["face"] == "Leland"
               and o["s"] in NOTEHEADS and o["x"] > SCORE_LEFT]      # (not the note palette's icons)
        if not pts:
            return pts
        lines = to_py(self.lua.eval("(function() return { " + ", ".join(f"MOCK.system_at({x:.3f}, {y:.3f})" for x, y in pts) + " } end)()")) or []
        return [p for _, p in sorted(zip(lines, pts), key=lambda t: (t[0], t[1][0], t[1][1]))]

profile = sys.argv[3] if len(sys.argv) > 3 and sys.argv[2] == "profile" else None
setup = (lua_setup(sys.argv[1]) + 'MOCK.ext["ScoreEditor/page"] = "1"; MOCK.native_view(); gfx.w, gfx.h = 1600, 900' + chr(10))
PROFILE = """
PROF = {}
debug.sethook(function()
  local info = debug.getinfo(2, "Sln")
  if info then
    local k = (info.short_src:match("([%w_ ]+%.lua)") or "?") .. ":" .. (info.linedefined or 0) .. " " .. tostring(info.name)
    PROF[k] = (PROF[k] or 0) + 1
  end
end, "", 1000)
"""


def heads():
    """the noteheads' screen places"""
    s = Session(setup)
    s.idle(4)
    hs = s.heads()
    h = s.lua.eval("gfx.h")
    return [xy for xy in hs if 80 < xy[1] < h - 30 and xy[0] > 260]


def scenarios(h):
    x, y = h[len(h) // 2]
    mv = lambda px, py: f"gfx.mouse_x, gfx.mouse_y = {px:.1f}, {py:.1f}"
    return {
        "idle": [None] * 30,
        "hover over the score": [mv(300 + 30 * i, 300 + 5 * i) for i in range(30)],
        "hover over the toolbar": [mv(300 + 30 * i, 15) for i in range(30)],
        "note input, the mouse moving": ["MOCK.chars = { 110 }"] + [mv(x + 6 * i, y + (i % 5) * 4) for i in range(30)] + ["MOCK.chars = { 27 }"],
        "a click on a note": [mv(x, y) + "; gfx.mouse_cap = 1", "gfx.mouse_cap = 0", None, None],
        "a note dragged up": [mv(x, y) + "; gfx.mouse_cap = 1"] + [mv(x, y - 4 * i) for i in range(1, 12)] + ["gfx.mouse_cap = 0", None],
        "a rubber band": [mv(x - 60, y - 70) + "; gfx.mouse_cap = 1"] + [mv(x - 60 + 15 * i, y - 70 + 10 * i) for i in range(1, 16)]
                         + ["gfx.mouse_cap = 0", None],
        "scrolling (wheel)": [mv(x, y) + "; gfx.mouse_wheel = -120"] * 15 + [None] * 3,
        "zooming (Ctrl+wheel)": [mv(x, y) + "; gfx.mouse_cap = 4; gfx.mouse_wheel = 120"] * 4 + ["gfx.mouse_cap = 0"] + [None] * 10,
        "playback (the cursor moving)": ["MOCK.playing = true"] + [f"MOCK.play_pos = {2 + 0.03 * i}" for i in range(40)]
                                        + ["MOCK.playing = false"],
    }


h = heads()
s = Session(setup)
s.idle(4)
print(f"{len(h)} noteheads in the window")
for name, frames in scenarios(h).items():
    if profile and profile not in name:
        continue
    s.lua.execute("MOCK.nv.calls = {}")
    if profile:
        s.lua.execute(PROFILE)
    times = []
    for snippet in frames:
        if snippet:
            s.lua.execute(snippet)
        t0 = time.perf_counter()
        s.frame()
        times.append((time.perf_counter() - t0) * 1000)
        s.lua.execute("gfx.mouse_wheel = 0")
    calls = {k: v for k, v in (to_py(s.lua.eval("MOCK.nv.calls")) or {}).items() if k.startswith("Set")}
    n = len(frames)
    top = ", ".join(f"{k} {v / n:.1f}" for k, v in sorted(calls.items(), key=lambda kv: -kv[1]))
    print(f"{name:32s} {sum(times) / n:6.1f} ms/frame (worst {max(times):5.1f})   the overlay {len(s.lua.eval('MOCK.nv.overlay')) / 1024:3.0f} KB   sent per frame: {top}")
    if profile:
        print(s.lua.execute("""
debug.sethook()
local list = {}
for k, v in pairs(PROF) do list[#list + 1] = { k, v } end
table.sort(list, function(a, b) return a[2] > b[2] end)
local out = {}
for i = 1, math.min(30, #list) do out[#out + 1] = string.format("%6d  %s", list[i][2], list[i][1]) end
return table.concat(out, string.char(10))
"""))
