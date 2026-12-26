"""Run with .venv/bin/python tests/test_mac_native.py on macOS.

Compiles the actual macOS renderer, checks an offscreen fixture and draws a Lua-native scene.
Pass --host separately to exercise AppKit window lifecycle (opens a short-lived test window).
"""
import subprocess
import sys
from pathlib import Path
from PIL import Image
from test_frontend import run, ORCH, ROOT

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
