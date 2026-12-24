"""The Score Editor in the real REAPER on macOS (mac.lua, or driver.lua), with a throwaway configuration (-cfgfile), never the
user's: it has the built extension (dist, hosts/reaper/build_mac.sh), the license and the plug-in
caches (so nothing is scanned). Prints its results; pictures of the window are left in tests/out/reaper_rt.
usage: python3 tests/reaper_rt/mac.py [driver.lua|start.lua]   (REAPER closed; a REAPER window opens for about 30 s;
it takes the focus: leave the mouse and the keys alone meanwhile. driver.lua: that script of this folder instead of mac.lua; start.lua: the extension alone, as the package installs it)"""
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path



def stuck(trace):
    """what a REAPER that didn't quit was at, from its sample: a box of REAPER's own, or not"""
    if "MessageBox(HWND__" not in trace:
        return "no box of REAPER's: see hang.txt"
    if "Init_Audio" in trace:
        return "REAPER's own box as it starts: the audio device couldn't be set up, so nothing was checked"
    return "a box of REAPER's own is in the way: see hang.txt"


ROOT = Path(__file__).resolve().parents[2]
APP = Path("/Applications/REAPER.app/Contents/MacOS/REAPER")
USER = Path.home() / "Library/Application Support/REAPER"
if subprocess.run(["pgrep", "-ix", "reaper"], capture_output=True).returncode == 0:
    sys.exit("REAPER is running: close it first.")
driver = Path(__file__).resolve().with_name(sys.argv[1] if len(sys.argv) > 1 else "mac.lua")
work = Path(tempfile.mkdtemp(prefix="score_editor_rt"))
out = work / "rt_out"
try:
    if driver.name == "start.lua":
        (work / "Scripts").mkdir()
    else:                                        # (they open the editor themselves)
        shutil.copytree(ROOT / "hosts/reaper/scripts/ScoreEditor", work / "Scripts/ScoreEditor")
        (work / "reaper-extstate.ini").write_text("[ScoreEditor]\nautostart=0\n")
    (work / "UserPlugins").mkdir()
    shutil.copy(ROOT / "hosts/reaper/dist/UserPlugins/reaper_ScoreEditor.dylib", work / "UserPlugins")
    for f in USER.glob("reaper-*plugins*.ini"):
        shutil.copy(f, work)
    if (USER / "reaper-license.rk").exists():
        shutil.copy(USER / "reaper-license.rk", work)
    (work / "Scripts/__startup.lua").write_text(f"dofile([[{driver}]])\n")
    empty = work / "empty"
    empty.mkdir()
    (work / "reaper.ini").write_text(
        f"[REAPER]\nvstpath_arm64={empty}\nvstpath64={empty}\nclap_path_macos-aarch64={empty}\nau_scan=0\n"
        f"coreaudiobs=512\naudiodriver=0\n[verchk]\nlastt={int(time.time())}\n")
    p = subprocess.Popen([APP, "-newinst", "-nosplash", "-cfgfile", str(work / "reaper.ini")], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                         env={**os.environ, "RAVEL_OWN_PROFILES": str(ROOT / "tests/profiles")})       # (Sample, a read-only profile)
    end = time.time() + 75
    while p.poll() is None and time.time() < end:
        time.sleep(0.25)
        if (out / "done.txt").exists():          # (asked to quit: it has 10 s)
            end = min(end, time.time() + 10) if end - time.time() > 10 else end
    quit_itself = p.poll()
    keep = ROOT / "tests/out/reaper_rt"
    keep.mkdir(parents=True, exist_ok=True)
    if quit_itself is None:                      # (where it hangs)
        subprocess.run(["sample", str(p.pid), "1", "-file", str(keep / "hang.txt")], capture_output=True)
        p.kill()
        why = stuck((keep / "hang.txt").read_text(errors="replace")) if (keep / "hang.txt").exists() else "no trace"
    results = out / "results.txt"
    text = results.read_text() if results.exists() else "no results.txt (a dialog of REAPER's in the way?)\n"
    (keep / "results.txt").write_text(text)
    print(text, end="")
    print(("PASS" if quit_itself == 0 else "FAIL") + f" REAPER quit by itself  ({quit_itself if quit_itself is not None else why})")
    for f in out.glob("*.png"):
        shutil.copy(f, keep)
    sys.exit(0 if "FAILS: 0" in text and quit_itself == 0 else 1)
finally:
    shutil.rmtree(work, ignore_errors=True)
