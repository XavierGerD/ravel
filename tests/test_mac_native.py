"""Run with .venv/bin/python tests/test_mac_native.py on macOS.

Compiles the actual macOS renderer, checks an offscreen fixture and draws a Lua-native scene.
Pass --host separately to exercise AppKit window lifecycle (opens a short-lived test window).
"""
import os
import subprocess
import sys
from pathlib import Path
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
from luaenv import runtime  # noqa: E402

MOCK = (ROOT / "tests" / "mock_reaper.lua").as_posix()
SCRIPT = (ROOT / "tests" / "editor.lua").as_posix()
# (the orchestra: a folder of strings, a piano)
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


def run(lua_setup, frames=40, events=None):
    """the editor's script on the fake REAPER for some frames, `events` run before theirs: (lua, MOCK, a Lua error)"""
    lua = runtime()
    mock = lua.execute(f'MOCK = dofile([[{MOCK}]]); return MOCK')
    def listing(path):                                      # (the resource folder's files: MOCK.fs)
        names = sorted(f for f in os.listdir(path) if os.path.isfile(os.path.join(path, f))) if os.path.isdir(path) else []
        return lua.table(*names)
    mock.fs = lua.table_from({"mkdir": lambda path: os.makedirs(path, exist_ok=True), "list": listing})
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


assert sys.platform == 'darwin'
out = ROOT / 'tests' / 'out' / 'mac_native'
out.mkdir(parents=True, exist_ok=True)
crate = ROOT / 'macos' / 'score_mac'
# An Intel Python under Rosetta can otherwise select an Intel xcrun on an ARM-only CLT install
arm = 'host: aarch64-apple-darwin' in subprocess.run(['rustc', '-vV'], check=True, capture_output=True, text=True).stdout
native = ['/usr/bin/arch', '-arm64'] if arm else []
subprocess.run(native + ['cargo', 'build', '--release', '--offline', '--manifest-path', str(crate / 'Cargo.toml')], check=True)
binary = out / 'mac_native'
compiler = native + ['/usr/bin/clang']
subprocess.run(compiler + ['-fobjc-arc', '-O2', '-Wall', '-Wextra', '-Werror',
                '-framework', 'Cocoa', '-framework', 'CoreText', '-framework', 'ImageIO',
                str(ROOT / 'tests' / 'mac_native.m'), str(crate / 'appkit' / 'score_window.m'),
                str(ROOT / 'target' / 'release' / 'libscore_mac.a'),     # (the workspace's target/)
                '-o', str(binary)], check=True)
if '--host' in sys.argv:
    subprocess.run([str(binary), '--host'], check=True)
    sys.exit()
# (the core in the extension: its ScoreCore_* registered with REAPER, text measured by CoreText)
subprocess.run([str(binary), '--core'], check=True)

fixture = out / 'fixture.png'
subprocess.run([str(binary), str(fixture)], check=True)
im = Image.open(fixture).convert('RGB')
assert im.size == (120, 120)
assert im.getpixel((2, 2)) == (0, 0, 255), 'screen overlay transform'
assert im.getpixel((91, 81)) == (0, 255, 0), 'page overlay transform'
assert im.getpixel((42, 37)) == (255, 0, 0), 'clip interior'
assert im.getpixel((55, 37)) == (255, 255, 255), 'clip exterior'
assert im.getpixel((62, 47)) == (255, 0, 0), 'color survives unclip'
for y in (10, 20, 30):
    assert min(im.getpixel((75, y))) < 180, 'thin staff line remains visible'
assert sum(min(im.getpixel((x, y))) < 100 for x in range(20, 65) for y in range(55, 75)) > 10, 'CoreText text'
print('PASS native offscreen clips, color, thin strokes, text and overlay transforms')

dump = out / 'score.txt'
lua, mock, err = run(ORCH + 'MOCK.ext["ScoreEditor/page"] = "1"; MOCK.native_view()', frames=20,
                     events={18: f'MOCK.nv_dump([[{dump}]])'})
assert err is None, err
assert '\nE Leland ' in dump.read_text(), 'fixture must exercise baseline music glyphs'
png = out / 'score.png'
subprocess.run([str(binary), str(dump), str(png)], check=True)
score = Image.open(png).convert('RGB')
assert png.stat().st_size > 4000
assert sum(1 for r, g, b in score.get_flattened_data() if min(r,g,b) < 70) > 1000
print('PASS Lua page scene rendered by actual macOS backend:', png)
