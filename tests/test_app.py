"""Run with .venv/bin/python tests/test_app.py on macOS: Ravel's app (hosts/app, docs/HOSTS.md phase 8), its own
code compiled with tests/app_window.m, which drives its window with AppKit's events: a MIDI file opened, edited by the
keys, undone, saved, played, another opened in its place, closed, opened again. The window is never seen. Its pictures
go to tests/out/app."""
import os
import shutil
import struct
import subprocess
import sys
from pathlib import Path
from PIL import Image, ImageChops

assert sys.platform == "darwin"
ROOT = Path(__file__).resolve().parent.parent
out = ROOT / "tests" / "out" / "app"
shutil.rmtree(out, ignore_errors=True)
out.mkdir(parents=True)
app, mac = ROOT / "hosts" / "app", ROOT / "macos" / "score_mac" / "appkit"
arm = subprocess.run(["/usr/sbin/sysctl", "-n", "hw.optional.arm64"], capture_output=True, text=True).stdout.strip() == "1"
arch = "arm64" if arm else "x86_64"
native = ["/usr/bin/arch", "-" + arch]
subprocess.run(native + ["/bin/sh", str(app / "build_mac.sh"), "--fast"], check=True, capture_output=True)
subprocess.run(native + ["/usr/bin/clang", "-arch", arch, "-mmacosx-version-min=10.13", "-O1", "-Wall", "-Wextra", "-Werror", "-fobjc-arc",
                "-framework", "Cocoa", "-framework", "CoreText", "-framework", "ImageIO",
                "-framework", "AVFoundation", "-framework", "CoreMedia", "-framework", "CoreVideo", "-framework", "AudioToolbox", "-framework", "CoreMIDI", "-o", str(out / "app_window"),
                str(ROOT / "tests" / "app_window.m"), str(app / "appkit" / "ravel_app.m"), str(app / "appkit" / "ravel_sound.m"),
                *[str(mac / f) for f in ("score_mac.m", "score_window.m", "score_export.m")], str(ROOT / "target" / "libravel_app.a")], check=True)

fails = 0
def check(what, ok, got=""):
    global fails
    print("PASS" if ok else "FAIL", what, "" if ok else got)
    fails += not ok

def var(n):
    b = [n & 127]
    while n := n >> 7: b.insert(0, n & 127 | 128)
    return bytes(b)
def track(events):
    d = b"".join(var(t) + m for t, m in events) + b"\0\xff\x2f\0"
    return b"MTrk" + struct.pack(">I", len(d)) + d
def part(name, pitches, ticks):
    return track([(0, b"\xff\x03" + bytes([len(name)]) + name)] + [e for p in pitches for e in ((0, bytes([0x90, p, 80])), (ticks, bytes([0x80, p, 0])))])
def midi(*parts):
    return b"MThd" + struct.pack(">IHHH", 6, 1, len(parts) + 1, 480) + track([(0, b"\xff\x51\x03\x07\xa1\x20"), (0, b"\xff\x58\x04\x04\x02\x18\x08")]) + b"".join(parts)
def pitches(path):
    """the pitches of the notes started, in the file's order (running status not written by Ravel)"""
    d, i, got = path.read_bytes(), 14, []
    while i < len(d):
        n = struct.unpack(">I", d[i + 4:i + 8])[0]
        j, end = i + 8, i + 8 + n
        while j < end:
            while d[j] & 128: j += 1
            j += 1
            s = d[j]
            if s >= 0xF0:
                j += 1 + (s == 0xFF)
                k = 0
                while d[j] & 128: k = (k | d[j] & 127) << 7; j += 1
                j += 1 + (k | d[j])
            else:
                if s & 0xF0 == 0x90 and d[j + 2]: got.append(d[j + 1])
                j += 2 if s & 0xE0 == 0xC0 else 3
        i = end
    return got

flute, cello = [72, 74, 76, 77] * 8, [48, 50, 52, 53] * 8
(out / "a.mid").write_bytes(midi(part(b"Flute", flute, 480), part(b"Cello", cello, 480)))
(out / "b.mid").write_bytes(midi(part(b"Oboe", [79, 77] * 8, 960), part(b"Bassoon", [43] * 8, 1920)))
(out / "bad.mid").write_bytes(b"not a MIDI file")
r = subprocess.run([str(out / "app_window")], capture_output=True, text=True, timeout=60, env={**os.environ, "RAVEL_TEST_DIR": str(out)})
print(r.stdout, end="")
if r.returncode: print("exit", r.returncode, r.stderr[-3000:])
fails += r.stdout.count("FAIL ") + (r.returncode not in (0, 1)) + bool(r.stderr.strip() and "FAILS: 0" not in r.stdout)
check("nothing printed as going wrong", "Score Editor" not in r.stderr and "panicked" not in r.stderr, r.stderr[-800:])
check("the MIDI file saved: every note a semitone up", sorted(pitches(out / "a.mid")) == sorted(p + 1 for p in flute + cello), pitches(out / "a.mid")[:8])

def ink(name):
    im = Image.open(out / f"{name}.png").convert("L")
    return im.size, sum(im.histogram()[:70])
def same(a, b): return ImageChops.difference(Image.open(out / f"{a}.png").convert("RGB"), Image.open(out / f"{b}.png").convert("RGB")).getbbox() is None
new = pitches(out / "new.mid")
check("the new score saved: its two instruments, no notes yet", new == [] and (out / "new.mid.rv").exists() and b"Drum set" in (out / "new.mid").read_bytes(), new)
check("the window drawn", ink("a")[1] > 3000, ink("a"))
check("...the edit too, and the other file", not same("a", "a_up") and not same("a", "b"))
tabs = ["view", "score", "filter", "layout"]
check("the ribbon's tabs clicked: each its own", all(not same(a, b) for i, a in enumerate(tabs) for b in tabs[i + 1:]))
print("FAILS:", fails)
sys.exit(fails > 0)
