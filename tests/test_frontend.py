"""Exercise "Score Editor.lua" against the fake REAPER in mock_reaper.lua (no REAPER needed)."""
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
    # 1. a selected folder shows its children, layout renders with the music font, no errors
    lua, mock, err = run(ORCH, frames=30)
    check("runs 30 frames without Lua errors", err is None, err)
    calls = to_py(mock.calls)
    # (smooth drawing, the default: each glyph drawn once into a stamp with the music font, then copied)
    check("music glyphs drawn", (calls.get("music") or 0) + (calls.get("stamp") or 0) > 20,
          f"{calls.get('music')} glyphs, {calls.get('stamp')} stamps")
    strings = to_py(mock.strings)
    names = [s for s in strings if s in ("Violins I", "Violas", "Cellos", "Piano", "Strings")]
    check("default view: every MIDI track in project order (not the folder)", names == ["Violins I", "Violas", "Cellos", "Piano"], names)
    # (a project kept following REAPER's selected tracks, a view since taken out: every track too)
    lua, mock, err = run(ORCH + 'MOCK.projext["ScoreEditor/view"] = "selected"\n', frames=5)
    names = [s for s in to_py(mock.strings) if s in ("Violins I", "Violas", "Cellos", "Piano", "Strings")]
    check("a project saved following the selected tracks: every MIDI track shown", names == ["Violins I", "Violas", "Cellos", "Piano"], names)
    check("no error message", not any(str(s).startswith("Error") for s in strings), [s for s in strings if str(s).startswith("Error")])
    # a Sample ensemble folder hosts the instrument: still no staff for it
    ens = ORCH.replace('{ name = "Strings" }', '{ name = "Strings", instrument = 0 }')
    lua, mock, err = run(ens, frames=5)
    names = [s for s in to_py(mock.strings) if s in ("Violins I", "Violas", "Cellos", "Piano", "Strings")]
    check("a folder track hosting an instrument gets no staff", err is None and "Strings" not in names and "Violins I" in names, (err, names))

    # 2. interactions: wheel scroll, ctrl+wheel zoom, click (edit cursor), right-click menu, keys
    events = {
        3: "gfx.mouse_x, gfx.mouse_y = 600, 264; gfx.mouse_wheel = -240",
        5: "gfx.mouse_y = 184; gfx.mouse_cap = 4; gfx.mouse_wheel = 120",   # zoom anchored at the later click's height
        6: "gfx.mouse_cap = 0",
        8: "gfx.mouse_x, gfx.mouse_y = 500, 184; gfx.mouse_cap = 1",
        9: "gfx.mouse_cap = 0",
        11: "MOCK.chars = { 43, 45, 102, 1919379572, 1752132965, 32 }",
        18: "gfx.mouse_x, gfx.mouse_y = 100, 189; MOCK.menu_choice = 4; gfx.mouse_cap = 2",
        19: "gfx.mouse_cap = 0",
        25: "MOCK.playing = true; MOCK.play_pos = 7.5",
    }
    lua, mock, err = run(ORCH, frames=34, events=events)
    check("interactions run without errors", err is None, err)
    check("click moved the edit cursor", (mock.cursor or 0) > 0, f"cursor {mock.cursor}")
    check("space sent Transport: Play/stop", mock.last_command == 40044, mock.last_command)
    menu = mock.last_menu or ""
    check("right-click opened the key/clef menu", "Key signature" in menu and "Clef" in menu, menu[:80])
    viola = lua.eval("MOCK.tracks[3].ext")
    check("menu choice stored a key on the staff clicked (Violas)", "P_EXT:ScoreEditor.key" in to_py(viola), to_py(viola))
    _, m, _ = run(ORCH, frames=6, events={4: "MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1"})
    labels = [o["s"] for o in to_py(m.ops) or [] if o["op"] == "text" and o["y"] < TOOLBAR]
    check("toolbar has no Grid, Page or Note input button (always the automatic grid; page mode in the View menu; "
          "note input from a note value)",
          {"View", "Score", "Page setup"} <= set(labels) and not any(l.startswith(("Grid", "Note input", "Page mode")) for l in labels), labels)

    # 3. nothing selected and no MIDI editor: every MIDI track is shown; empty project shows a message
    lua, mock, err = run(ORCH.replace("}, { 1 })", "}, {})"), frames=5)
    strings = to_py(mock.strings)
    check("no selection: all MIDI tracks shown", {"Violins I", "Violas", "Cellos", "Piano"} <= set(strings), [s for s in strings if s in ("Violins I", "Violas", "Cellos", "Piano")])
    lua, mock, err = run("MOCK.setup({ { name = 'Audio' } }, {})", frames=5)
    strings = to_py(mock.strings)
    check("a track with nothing on it: shown", "Audio" in strings and not any("No instrument tracks" in str(s) for s in strings) and err is None, err)
    lua, mock, err = run("MOCK.setup({}, {})", frames=5)
    strings = to_py(mock.strings)
    check("empty project: hint message", any("No instrument tracks" in str(s) for s in strings) and err is None, err)

    # 4. idle pane: draws once, then only when something changes (mouse move, playback)
    lua, mock, err = run(ORCH, frames=30, events={10: "gfx.mouse_x = 300", 20: "MOCK.playing = true; MOCK.play_pos = 1.0",
                                                  22: "MOCK.play_pos = 1.5", 24: "MOCK.playing = false"})
    drawn = sorted(to_py(mock.drawn).keys()) if to_py(mock.drawn) else []
    # harness iteration i runs frame i + 2: expect startup, mouse move, play, cursor move, stop
    check("idle pane redraws only on change", err is None and drawn == [1, 12, 22, 24, 26], drawn)

    # 4b. no work for things that don't change the picture: a project change that leaves the music
    # alone (state count bumped, same MIDI) and the mouse moving about over the score
    lua, mock, err = run(ORCH, frames=30, events={12: "gfx.mouse_x, gfx.mouse_y = 600, 364",
                                                  16: "gfx.mouse_x, gfx.mouse_y = 650, 384",
                                                  20: "MOCK.state_count = (MOCK.state_count or 1) + 5"})
    drawn = sorted(to_py(mock.drawn).keys()) if to_py(mock.drawn) else []
    check("no redraw for mouse moves over the score or unrelated project changes", err is None and drawn == [1, 14], drawn)

    # 5. reopening: closing the window keeps a usable saved state; bad saved states are repaired
    lua, mock, err = run(ORCH, frames=5)
    saved = lua.eval('MOCK.ext["ScoreEditor/window"]')
    check("closing the window keeps the last real window state", saved == "1 120 120 1000 420", saved)
    for state, label in (("0 0 0 0 0", "an empty saved window opens at a usable size"),
                         ("0 5000 3000 800 400", "an off-screen window opens on the screen"),
                         ("", "first run opens docked")):
        lua, mock, err = run(ORCH + f'MOCK.ext["ScoreEditor/window"] = "{state}"\n', frames=3)
        init = to_py(mock.init)
        ok = init["w"] >= 300 and init["h"] >= 150 and 0 <= init["x"] < 1820 and 0 <= init["y"] < 960
        if state == "":
            ok = ok and init["d"] == 1
        check(label, ok, init)

    # 6. Score menu (toolbar) and bar menu (right-click on empty score): time signature, tempo, startup, shortcut
    # bar menu ids: 1-13 meters (2/4 3/4 4/4 ...), 14 Other..., 15 Tempo..., 16-30 keys (Cb .. C#); Score menu adds 31 palette, 32 startup, 33 shortcut (33 the toolbar button with the macOS extension)
    click = lambda x, y, cap, choice, extra="": {0: f"gfx.mouse_x, gfx.mouse_y = {x}, {y}; MOCK.menu_choice = {choice}; {extra} gfx.mouse_cap = {cap}",
                                                  1: "gfx.mouse_cap = 0"}
    def at(frame, ev):
        return {frame + k: v for k, v in ev.items()}
    # the toolbar's menus (found by their labels: View, Score, Layout, Filter) and their items
    def item_number(menu, label, header=None):
        n, inside = 0, header is None
        for part in menu.split("|"):
            if part.startswith(">"):
                inside = header is not None and part[1:].startswith(header)
                continue
            if part == "":
                continue
            n += 1
            if inside and part.lstrip("<!#").startswith(label):
                return n
            if "<" in part[:len(part) - len(part.lstrip("<!#"))]:      # (a submenu's last item)
                inside = header is None
    def pick(setup, where, label, header=None, frames=12, extra=None):
        lua0, mock0, err0 = run(setup, frames=8, events=at(4, click(where[0], where[1], TAB_CAP, 0)))
        n = item_number(mock0.last_menu or "", label, header)
        ev = at(4, click(where[0], where[1], TAB_CAP, n or 0))
        ev.update(extra or {})
        lua1, mock1, err1 = run(setup, frames=frames, events=ev)
        return lua1, mock1, err1, n, mock0.last_menu or ""
    TAB_CAP = 2                                             # (a tab's menu: a right-click on it)
    def toolbar_xy(prefix, setup=None):                     # a toolbar button, found by its label (in a session like setup's)
        _, m, _ = run(setup or ORCH, frames=6, events={4: "MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1"})
        texts = [o for o in to_py(m.ops) or [] if o["op"] == "text" and o["y"] < 30]
        o = [o for o in texts if o["s"].startswith(prefix)][0]
        return (o["x"] + 10, 15)
    VIEW, SCORE, LAYOUT, FILTER = toolbar_xy("View"), toolbar_xy("Score"), toolbar_xy("Layout"), toolbar_xy("Filter")
    lua, mock, err = run(ORCH, frames=12, events=at(4, click(*SCORE, TAB_CAP, 0)))
    menu = mock.last_menu or ""
    check("Score button opens the Score menu (the whole score's: credits, export; no bar or view items)",
          "Title, subtitle" in menu and "Export" in menu and "Time signature" not in menu and "Smooth" not in menu, menu[:80])
    check("Score menu no longer offers legacy whole-score fix-ups",
          "Play staccato notes short" not in menu and "Fix overlapping notes" not in menu
          and "Share dynamics and pedal" not in menu, menu)
    # the Link mode: a toolbar button, its setting as its label after a dot of its colour; a click, its menu
    def link_shown(setup=""):
        _, m, e = run(ORCH + setup, frames=6, events={4: "MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1"})
        ops_ = [o for o in to_py(m.ops) or [] if o.get("y", 99) < 40]
        label = [o for o in ops_ if o["op"] == "text" and o["s"].startswith("Link: ")]
        dot = [o for o in ops_ if o["op"] == "circle" and label and o["x"] < label[0]["x"] and o["x"] > label[0]["x"] - 30]
        dot.sort(key=lambda o: -o["x"])                       # (the dot: nearest the label; the button's corners are circles too)
        return e, label[0] if label else None, dot[0] if dot else None
    def rgb(c): return [round(v, 3) for v in c[:3]]
    th = to_py(runtime().eval('(require("score_theme"))'))
    seen = {}
    for mode in ("", "push", "pull", "off"):
        e, label, dot = link_shown(f'MOCK.ext["ScoreEditor/link"] = "{mode}"\n' if mode else "")
        seen[mode] = (label and label["s"], dot and rgb(dot["c"]), dot and dot["f"])
    want = {"": ("Link: Bidirectional", rgb(th["red"])), "push": ("Link: Push", rgb(th["yellow"])),
            "pull": ("Link: Pull", rgb(th["yellow"])), "off": ("Link: Off", rgb(th["accent_300"]))}
    check("Toolbar: the Link mode's button, its setting as its label, after a filled dot: red Bidirectional (the default), "
          "yellow Push / Pull, light lavender Off",
          all(seen[k][:2] == want[k] and seen[k][2] == 1 for k in want), seen)
    e, label, dot = link_shown()
    LINK = (label["x"] + 10, 15) if label else None
    if LINK:
        lua, mock, err = run(ORCH, frames=12, events=at(4, click(*LINK, 1, 0)))
        lmenu = mock.last_menu or ""
        check("...a click opens its menu, Bidirectional checked (none kept)",
              lmenu == "Off|Push (score to MIDI)|Pull (MIDI to score)|!Bidirectional"
              and lua.eval('MOCK.ext["ScoreEditor/link"]') in (None, ""), lmenu)
        lua, mock, err = run(ORCH, frames=12, events=at(4, click(*LINK, 1, 1)))
        check("...Off picked: kept as a setting", err is None and lua.eval('MOCK.ext["ScoreEditor/link"]') == "off",
              (err, lua.eval('MOCK.ext["ScoreEditor/link"]')))
        OFF = 'MOCK.ext["ScoreEditor/link"] = "off"\n'
        ev = at(4, click(*LINK, 1, 4))
        ev[9] = "MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1"
        lua, mock, err = run(ORCH + OFF, frames=11, events=ev)
        shown_now = [o["s"] for o in to_py(mock.ops) or [] if o["op"] == "text" and o["s"].startswith("Link: ")]
        check("...Bidirectional picked again: none kept (the default), the label follows at once",
              err is None and lua.eval('MOCK.ext["ScoreEditor/link"]') in (None, "") and shown_now == ["Link: Bidirectional"],
              (err, lua.eval('MOCK.ext["ScoreEditor/link"]'), shown_now))
    check("...no longer in the Score menu", "Link score and MIDI" not in menu, menu[-120:])
    odd = [link_shown(f'MOCK.ext["ScoreEditor/link"] = "{v}"\n')[1]["s"] for v in ("both", "PUSH")]
    check("...anything else kept: Bidirectional", odd == ["Link: Bidirectional"] * 2, odd)
    # Score > Instrument setup: a modal over the score, a row per MIDI track; a setting's menu sets it
    record = "MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1"
    lua, mock, err, n, _ = pick(ORCH, SCORE, "Instrument setup", frames=12, extra={8: record})
    ops = [o for o in to_py(mock.ops) or [] if o["op"] == "text"]
    title = [i for i, o in enumerate(ops) if o["s"] == "Instrument Setup"]           # (drawn after the score's names)
    rows = [o for o in ops[title[0]:] if o["s"] in ("Violins I", "Violas", "Cellos", "Piano")] if title else []
    check("Score > Instrument setup opens a modal listing every instrument",
          err is None and n and title and [o["s"] for o in rows] == ["Violins I", "Violas", "Cellos", "Piano"],
          (err, n, [o["s"] for o in rows]))
    violas = [o for o in rows if o["s"] == "Violas"]
    cells = sorted((o for o in ops if violas and o["y"] == violas[0]["y"] and o["x"] > violas[0]["x"]), key=lambda o: o["x"])
    abbr, clef = (cells + [None, None])[:2]                                 # (the columns after the name)
    check("...its abbreviation the usual one", abbr and abbr["s"] == "Vla.", abbr)
    check("...its clef shown as the default (the detected clef, plainly)", clef and clef["s"] == "Alto", clef)
    if abbr and n:
        ev = at(4, click(*SCORE, TAB_CAP, n))
        ev.update(at(8, click(abbr["x"] + 4, abbr["y"] + 4, 1, 0, 'MOCK.user_input = "Vle.";')))
        ev.update({10: record})
        lua, mock, err = run(ORCH, frames=12, events=ev)
        cell = [o["s"] for o in to_py(mock.ops) or [] if o["op"] == "text" and o["s"].startswith("Vle")]
        check("...an abbreviation typed is kept with the track and shown changed (*)",
              err is None and lua.eval('MOCK.tracks[3].ext["P_EXT:ScoreEditor.abbr"]') == "Vle." and cell == ["Vle. *"],
              (err, lua.eval('MOCK.tracks[3].ext["P_EXT:ScoreEditor.abbr"]'), cell))
    if clef and n:
        ev = at(4, click(*SCORE, TAB_CAP, n))
        ev.update(at(8, click(clef["x"] + 4, clef["y"] + 4, 1, 3)))          # 3: Bass
        ev.update({12: "MOCK.chars = { 27 }", 14: record})
        lua, mock, err = run(ORCH, frames=16, events=ev)
        violas_ext = lua.eval('MOCK.tracks[3].ext["P_EXT:ScoreEditor.clef"]')
        closed = not any(o["op"] == "text" and o["s"] == "Instrument Setup" for o in to_py(mock.ops) or [])
        check("...a setting clicked opens its menu (the Violas' clef set to bass), Esc closes it",
              err is None and violas_ext == "bass" and "Treble" in (mock.last_menu or "") and closed,
              (err, violas_ext, mock.last_menu, closed))
        ev = at(4, click(*SCORE, TAB_CAP, n))
        ev.update(at(8, click(clef["x"] + 4, clef["y"] + 4, 1, 3)))          # Bass, then Alto (its default) again
        ev.update(at(11, click(clef["x"] + 4, clef["y"] + 4, 1, 4)))
        ev.update({14: record})
        lua, mock, err = run(ORCH, frames=16, events=ev)
        violas_ext = lua.eval('MOCK.tracks[3].ext["P_EXT:ScoreEditor.clef"]')
        cell = [o["s"] for o in to_py(mock.ops) or [] if o["op"] == "text" and o["s"].startswith("Alto")]
        check("...a clef set back to the default: none set, no asterisk", err is None and not violas_ext and cell == ["Alto"],
              (err, violas_ext, cell))
    midi = cells[-1] if cells else None                                    # (the last column: MIDI Setup)
    check("...the MIDI Setup column: None to start with (no profile)", midi and midi["s"] == "None", midi)
    KEY = "P_EXT:ScoreEditor.midi_profile"
    def violas(m): return (to_py(m.tracks[3].ext) or {}).get(KEY)
    NPV = f'MOCK.tracks[3].ext = MOCK.tracks[3].ext or {{}}; MOCK.tracks[3].ext["{KEY}"] = "Sample"\n'   # (the Violas on Sample)
    if midi and n:
        def texts_of(m): return [o for o in to_py(m.ops) or [] if o["op"] == "text"]
        def opened(setup, frames=13, extra=None):                          # (Instrument Setup, then the Violas' MIDI Setup)
            ev = at(4, click(*SCORE, TAB_CAP, n))
            ev.update(at(8, click(midi["x"] + 4, midi["y"] + 4, 1, 0)))
            ev.update(extra or {11: record})
            return run(setup, frames=frames, events=ev)
        lua, mock, err = opened(ORCH)
        none_texts = texts_of(mock)
        strs = [o["s"] for o in none_texts]
        check("...MIDI Setup without a profile: None, every rule None, said so",
              err is None and "MIDI Setup: Violas" in strs and "None \u25bc" in strs and "CC11 = 80" not in strs
              and strs.count("None") >= 10 and any("No profile." in x for x in strs), (err, [x for x in strs if "\u25bc" in x]))
        lua, mock, err = opened(ORCH + NPV)
        texts = texts_of(mock)
        strs = [o["s"] for o in texts]
        check("...on the editor's Sample profile: its markings as Sample is written",
              err is None and "Sample \u25bc" in strs and "Dynamics" in strs and "CC11 = 80" in strs,
              (err, [s for s in strs if "MIDI" in s or "CC" in s or "\u25bc" in s][:8]))
        lua, mock, err = opened(ORCH + NPV, frames=17, extra={11: "MOCK.chars = { 1885824110, 1885824110, 1885824110, 1885824110 }", 15: record})
        strs = [o["s"] for o in texts_of(mock)]
        check("...Page Down scrolls to the rest (tremolo as repeated notes, the pedal)",
              err is None and "Repeated notes" in strs and "CC64 = 127" in strs, (err, strs[-6:]))
        EXT = '(function() local o = {} for i, t in ipairs(MOCK.tracks) do for k, v in pairs(t.ext or {}) do o[#o + 1] = i .. k .. tostring(v) end end table.sort(o) return table.concat(o, ";") end)()'
        mf = [o for o in texts if o["s"] == "CC11 = 80"]
        typ = [o for o in texts if mf and o["y"] == mf[0]["y"] and o["s"] == "CC"]
        if typ:
            lua, mock, err = opened(ORCH + NPV, frames=18, extra={14: "MOCK.chars = { 27 }", 16: record})
            before = lua.eval(EXT)
            lua, mock, err = opened(ORCH + NPV, frames=18,
                                    extra={**at(11, click(typ[0]["x"] + 4, typ[0]["y"] + 4, 1, 2)), 14: "MOCK.chars = { 27 }", 16: record})
            strs = [o["s"] for o in texts_of(mock)]
            check("...the editor's profile can't be changed (a type clicked: no menu, nothing kept); Esc goes back to Instrument Setup",
                  err is None and "Keyswitch" not in (mock.last_menu or "") and lua.eval(EXT) == before
                  and "Instrument Setup" in strs and "MIDI Setup: Violas" not in strs and "Sample *" in strs,
                  (err, mock.last_menu, "Instrument Setup" in strs, [x for x in strs if "Sample" in x]))
        prof = [o for o in none_texts if o["s"] == "None \u25bc"]
        with tempfile.TemporaryDirectory() as tmp:
            res = f"MOCK.resource_path = [[{tmp}]]\n"
            folder = os.path.join(tmp, "ScoreEditor", "MIDI Profiles")
            path = os.path.join(folder, "My Strings.json")
            def menu_steps(steps, setup="", then=None):                    # (a press on the profile button each)
                ev = at(4, click(*SCORE, TAB_CAP, n))
                ev.update(at(8, click(midi["x"] + 4, midi["y"] + 4, 1, 0)))
                f = 11
                for choice, lua_pre in steps:
                    ev.update(at(f, click(prof[0]["x"] + 4, prof[0]["y"] + 4, 1, choice, lua_pre)))
                    f += 3
                if then:                                                   # (then a key: a question answered)
                    ev.update({f: then})
                    f += 3
                ev.update({f: record})
                lua, mock, err = run(ORCH + res + setup, frames=f + 2, events=ev)
                return mock, err, [o["s"] for o in texts_of(mock)]
            if prof:
                # (menu with None shown: 1 None, 2 Sample (built in), 3 New, 4 Duplicate, 5 Rename, 6 Delete)
                mock, err, strs = menu_steps([(3, 'MOCK.user_input = "My Strings";')])
                check("...New profile: named, saved as JSON, the instrument's, shown with every rule None",
                      err is None and os.path.isfile(path) and "My Strings \u25bc" in strs and strs.count("None") >= 10
                      and violas(mock) == "My Strings" and "New profile..." in (mock.last_menu or ""),
                      (err, os.path.isfile(path), [x for x in strs if "\u25bc" in x], violas(mock)))
                check("...the menu: None, the editor's Sample, then New (Duplicate, Rename, Delete greyed for None)",
                      (mock.last_menu or "").startswith("!None||Sample (built in)||New profile...|#Duplicate...|#Rename...|#Delete...||Import...|#Export...|Export all..."),
                      mock.last_menu)
                mock, err, strs = menu_steps([(0, "")])
                check("...the profile menu lists it after a restart (read back from its file)",
                      err is None and "|My Strings|" in (mock.last_menu or ""), (err, mock.last_menu))
            # a user profile's rules: a type picked asks for what it needs, checks it, saves it
            pp = [o for o in texts if o["s"] == "CC11 = 33"]
            pptyp = [o for o in texts if pp and o["y"] == pp[0]["y"] and o["s"] == "CC"]
            if prof and typ and pptyp:
                # (menu: 1 None, 2 Sample, 3 My Strings, 4 New, 5 Duplicate, 6 Rename, 7 Delete)
                def edit(cell, choice, typed, frames=19):
                    ev = at(4, click(*SCORE, TAB_CAP, n))
                    ev.update(at(8, click(midi["x"] + 4, midi["y"] + 4, 1, 0)))
                    ev.update(at(11, click(prof[0]["x"] + 4, prof[0]["y"] + 4, 1, 3)))     # (My Strings)
                    ev.update(at(14, click(cell["x"] + 4, cell["y"] + 4, 1, choice, f'MOCK.user_input = "{typed}";')))
                    ev.update({17: record})
                    lua, mock, err = run(ORCH + res, frames=frames, events=ev)
                    rules = json.load(open(path))["rules"]
                    return lua, mock, err, rules, [o["s"] for o in texts_of(mock)]
                lua, mock, err, rules, strs = edit(typ[0], 2, "C1|90|2")                   # mf: 2 Keyswitch
                check("...a user profile's type picked (mf: Keyswitch), its note, velocity, channel typed: saved, shown",
                      err is None and rules["mf"] == {"type": "keyswitch", "note": 24, "velocity": 90, "channel": 2}
                      and "C1, vel 90, ch 2" in strs and "Keyswitch" in strs
                      and mock.last_input and "Note" in mock.last_input["captions"],
                      (err, [x for x in strs if x.startswith("C1")], "Keyswitch" in strs, mock.last_input and mock.last_input["captions"]))
                lua, mock, err, rules, strs = edit(pptyp[0], 3, "200|5")                   # pp: 3 CC, controller out of range
                check("...what can't be one refused (CC 200): said why, nothing kept",
                      err is None and rules["pp"] == {"type": "none"}
                      and ("Controller" in (mock.last_mb or "") or any("Controller" in x for x in strs))   # (a banner: PV.say)
                      and rules["mf"]["type"] == "keyswitch", (err, rules["pp"], mock.last_mb, [x for x in strs if "Controller" in x]))
                lua, mock, err, rules, strs = edit(pptyp[0], 1, "")                        # pp: 1 None
                check("...None set at once (nothing asked)", err is None and rules["pp"] == {"type": "none"}, rules["pp"])
                # Duplicate / Rename / Delete
                mock, err, strs = menu_steps([(3, ""), (5, 'MOCK.user_input = "My Strings 2";')])
                dup = os.path.join(folder, "My Strings 2.json")
                check("...Duplicate: a copy of the profile shown, its rules, the instrument's, shown",
                      err is None and os.path.isfile(dup) and json.load(open(dup))["rules"]["mf"]["type"] == "keyswitch"
                      and "My Strings 2 \u25bc" in strs and violas(mock) == "My Strings 2",
                      (err, sorted(os.listdir(folder)), [x for x in strs if "\u25bc" in x]))
                # (menu: 1 None, 2 Sample, 3 My Strings, 4 My Strings 2, 5 New, 6 Duplicate, 7 Rename, 8 Delete)
                mock, err, strs = menu_steps([(4, ""), (7, 'MOCK.user_input = "Brass";')])
                check("...Rename: the profile and its file renamed, the instrument on it following, shown",
                      err is None and sorted(os.listdir(folder)) == ["Brass.json", "My Strings.json"] and "Brass \u25bc" in strs
                      and violas(mock) == "Brass", (err, sorted(os.listdir(folder)), [x for x in strs if "\u25bc" in x], violas(mock)))
                # (menu: 1 None, 2 Sample, 3 Brass, 4 My Strings, ... 8 Delete)
                # (asked in a banner, PV.ask: Delete (Enter), Cancel (Esc); the lines of its text in a row)
                mock, err, strs = menu_steps([(3, ""), (8, "")])
                asked = " ".join(strs)
                check("...Delete asks first, says how many instruments use it (nothing removed yet)",
                      err is None and "Brass.json" in os.listdir(folder) and violas(mock) == "Brass"
                      and 'Delete the MIDI profile "Brass"?' in asked and "1 instrument in this project uses it; it goes back to None." in asked
                      and "Delete (Enter)" in strs and "Cancel (Esc)" in strs and not mock.last_mb,
                      (err, os.listdir(folder), [x for x in strs if "Brass" in x or "instrument" in x], mock.last_mb))
                mock, err, strs = menu_steps([(3, ""), (8, "")], then="MOCK.chars = { 27 }")
                check("...Delete answered No (Esc): nothing removed", err is None and "Brass.json" in os.listdir(folder)
                      and violas(mock) == "Brass" and "Delete (Enter)" not in strs, (err, os.listdir(folder)))
                mock, err, strs = menu_steps([(3, ""), (8, "")], then="MOCK.chars = { 13 }")
                check("...Delete confirmed (Enter): its file removed; the instruments on it back to None",
                      err is None and sorted(os.listdir(folder)) == ["My Strings.json"] and "None \u25bc" in strs and not violas(mock),
                      (err, os.listdir(folder), [x for x in strs if "\u25bc" in x]))
                # (menu: 1 None, 2 Sample, 3 My Strings, 4 New, 5 Duplicate, 6 Rename, 7 Delete)
                mock, err, strs = menu_steps([(2, ""), (5, 'MOCK.user_input = "Sample copy";')])
                npc = os.path.join(folder, "Sample copy.json")
                check("...the editor's Sample duplicated: its CCs in a profile of the user's (Rename / Delete greyed for it)",
                      err is None and os.path.isfile(npc) and json.load(open(npc))["rules"]["staccato"] == {"type": "shorten", "length": 50, "cc": 15, "value": 3}
                      and "#Rename" in (mock.last_menu or "") and "#Delete" in (mock.last_menu or "")
                      and violas(mock) == "Sample copy", (err, os.listdir(folder), mock.last_menu))
                # the instrument's profile: kept with its track, shown in Instrument Setup
                # (menu: 1 None, 2 Sample, 3 My Strings, 4 Sample copy, 5 New, ...)
                ev = at(4, click(*SCORE, TAB_CAP, n))
                ev.update(at(8, click(midi["x"] + 4, midi["y"] + 4, 1, 0)))
                ev.update(at(11, click(prof[0]["x"] + 4, prof[0]["y"] + 4, 1, 3)))
                ev.update({14: "MOCK.chars = { 27 }", 16: record})
                lua, mock, err = run(ORCH + res, frames=18, events=ev)
                strs = [o["s"] for o in texts_of(mock)]
                others = [(to_py(mock.tracks[i].ext) or {}).get(KEY) for i in (2, 4, 5)]
                check("...a profile picked is the instrument's (kept with its track, the others' untouched), shown changed (*)",
                      err is None and violas(mock) == "My Strings" and others == [None, None, None] and "My Strings *" in strs
                      and strs.count("None") == 3, (err, violas(mock), others, [x for x in strs if "Strings" in x or x == "None"]))
                lua, mock, err = opened(ORCH + res + f'MOCK.tracks[3].ext = {{ ["{KEY}"] = "my strings" }}\n')
                strs = [o["s"] for o in texts_of(mock)]
                check("...MIDI Setup opens on the instrument's profile (found by name, case aside)",
                      err is None and "My Strings \u25bc" in strs and "C1, vel 90, ch 2" in strs, [x for x in strs if "\u25bc" in x])
                mock, err, strs = menu_steps([(3, ""), (1, "")])
                check("...None picked: none kept", err is None and not violas(mock) and "None \u25bc" in strs, violas(mock))
                gone = f'MOCK.tracks[3].ext = {{ ["{KEY}"] = "Gone" }}\n'
                lua, mock, err = run(ORCH + res + gone, frames=9, events={**at(4, click(*SCORE, TAB_CAP, n)), 7: record})
                strs = [o["s"] for o in texts_of(mock)]
                lua, mock, err2 = opened(ORCH + res + gone)
                strs2 = [o["s"] for o in texts_of(mock)]
                check("...a profile whose file is gone: said so in Instrument Setup and in MIDI Setup",
                      err is None and err2 is None and "Gone (missing)" in strs
                      and any('"Gone" was not found' in x for x in strs2), ([x for x in strs if "Gone" in x], [x for x in strs2 if "Gone" in x]))
                # (phase 3, step 3: what MIDI Setup warns of, worked out in the core: SCORE_CORE=1; on
                # the dynamics' rows, the first shown)
                with open(os.path.join(folder, "Clash.json"), "w") as f:
                    json.dump({"format": "ScoreEditor MIDI profile", "name": "Clash", "version": 1,
                               "rules": {"pp": {"type": "keyswitch", "note": 62}, "p": {"type": "keyswitch", "note": 62},
                                         "mf": {"type": "keyswitch", "note": 24}}}, f)
                lua, mock, err = opened(ORCH + res + f'MOCK.tracks[3].ext = {{ ["{KEY}"] = "Clash" }}\n')
                strs = [o["s"] for o in texts_of(mock)]
                if True:
                    foot = [x for x in strs if x.startswith("! ") and len(x) > 8]   # (the footer, not a row's value)
                    check("...MIDI Setup warns: pp's and p's keyswitch on a note the Violas play (D4, shared too), its footer the first; mf's C1, below them, not",
                          err is None and strs.count("! D4") == 2 and "C1" in strs and "! C1" not in strs
                          and foot == ["! pp: keyswitch D4 is a note this instrument plays (+2 more)"],
                          (err, foot, [x for x in strs if "D4" in x or "C1" in x]))
    lua, mock, err, n, vmenu = pick(ORCH, VIEW, "Open at startup")
    check("View menu: Open at startup switched off", n and lua.eval('MOCK.ext["ScoreEditor/autostart"]') == "0",
          (n, lua.eval('MOCK.ext["ScoreEditor/autostart"]')))
    check("...View menu: no Smooth switch (always anti-aliased)", vmenu and "Smooth" not in vmenu, vmenu[:60])
    lua, mock, err, n, _ = pick(ORCH, VIEW, "Shortcut to open/close")
    check("View menu: shortcut dialog for the script's action", mock.shortcut_dialog == 55555, mock.shortcut_dialog)
    TB = "function reaper.ScoreEditor_ToolbarButton(cmd, add) MOCK.tb_calls = (MOCK.tb_calls or '') .. cmd .. (add and '+' or '-') .. ' ' return add and 1 or 0 end\n"
    lua, mock, err, n, _ = pick(ORCH + TB, VIEW, "Button in REAPER")
    check("View menu: the button in REAPER's main toolbar switched off (removed, remembered)",
          err is None and "Button in REAPER's main toolbar" in (mock.last_menu or "") and mock.tb_calls == "55555- "
          and lua.eval('MOCK.ext["ScoreEditor/toolbar_button"]') == "0",
          (err, mock.tb_calls, lua.eval('MOCK.ext["ScoreEditor/toolbar_button"]')))
    lua, mock, err, n, _ = pick(ORCH + TB + 'MOCK.ext["ScoreEditor/toolbar_button"] = "0"\n', VIEW, "Button in REAPER")
    check("...and on again (added)", err is None and mock.tb_calls == "55555+ " and lua.eval('MOCK.ext["ScoreEditor/toolbar_button"]') == "1",
          (err, mock.tb_calls))
    check("...not in the menu without the extension (Windows: the install adds the button)",
          "Button in REAPER's main toolbar" not in vmenu, vmenu[-200:])
    # right-click in bar 2 of the score, away from notes
    lua, mock, err = run(ORCH, frames=12, events=at(4, click(700, 364, 2, 2)))
    markers = to_py(mock.markers) or []
    check("bar menu: 3/4 from the clicked bar", err is None and len(markers) == 1 and markers[0]["num"] == 3
          and markers[0]["den"] == 4 and markers[0]["time"] > 0, (err, markers))
    lua, mock, err = run(ORCH, frames=12, events=at(4, click(700, 364, 2, 15, 'MOCK.user_input = "q|90";')))
    markers = to_py(mock.markers) or []
    check("bar menu: tempo 90 from the clicked bar", err is None and len(markers) == 1 and abs(markers[0]["bpm"] - 90) < 1e-6,
          (err, markers))
    lua, mock, err = run(ORCH, frames=12, events=at(4, click(700, 364, 2, 14, 'MOCK.user_input = "7/8";')))
    markers = to_py(mock.markers) or []
    check("bar menu: Other... 7/8", len(markers) == 1 and markers[0]["num"] == 7 and markers[0]["den"] == 8, markers)
    lua, mock, err = run(ORCH, frames=12, events=at(4, click(700, 364, 2, 24)))
    check("bar menu: key signature G major from the clicked bar", (lua.eval('MOCK.projext["ScoreEditor/keys"]') or "").endswith(":1"),
          lua.eval('MOCK.projext["ScoreEditor/keys"]'))
    lua, mock, err = run(ORCH, frames=12, events=at(4, click(700, 364, 2, 14, 'MOCK.user_input = "7/5";')))
    said = [x for x in (to_py(mock.strings) or []) if str(x).startswith("Write the time signature")]   # (a banner: PV.say)
    check("bar menu: a bad time signature is refused with a message", not (to_py(mock.markers) or []) and (mock.last_mb or said),
          (mock.last_mb, said[:1]))

    # 7. no Tracks menu
    lua, mock, err = run(ORCH, frames=8, events={4: "MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1"})
    check("no Tracks button in the toolbar", not [o for o in to_py(mock.ops) or [] if o["op"] == "text" and o["y"] < TOOLBAR
                                                  and o["s"].startswith("Tracks")])
    # 8. grouping two tracks into one braced instrument (staff menu: 1-16 key, 17-24 clef, 25 group / ungroup)
    PIANO = """
MOCK.setup({
  { name = "Piano RH", items = { { pos = 0, len = 8, notes = { {0, 960, 72}, {960, 1920, 76} } } } },
  { name = "Piano LH", items = { { pos = 0, len = 8, notes = { {0, 1920, 48} } } } },
}, {})
"""
    lua, mock, err = run(PIANO + "MOCK.tracks[1].ext['P_EXT:ScoreEditor.group'] = 'g'; MOCK.tracks[2].ext['P_EXT:ScoreEditor.group'] = 'g'\n", frames=5)
    names = [s for s in to_py(mock.strings) if s in ("Piano RH", "Piano LH")]
    check("grouped tracks: one braced instrument under the first name", err is None and "Piano RH" in names and "Piano LH" not in names
          and (to_py(mock.calls).get("triangle") or 0) > 20, (err, names))
    vx, vy = staff_point(ORCH, 1, names=True)   # (the first staff's name)
    lua, mock, err = run(ORCH, frames=12, events=at(4, click(vx, vy, 2, 25)))
    g2, g3 = lua.eval("MOCK.tracks[2].ext['P_EXT:ScoreEditor.group']"), lua.eval("MOCK.tracks[3].ext['P_EXT:ScoreEditor.group']")
    check("staff menu: Group with the next instrument", "Group with the next instrument" in (mock.last_menu or "") and g2 and g2 == g3,
          (g2, g3))
    # (the right-click on the first staff's middle, where it's drawn: its staff lines, the first five)
    grouped = PIANO + "MOCK.tracks[1].ext['P_EXT:ScoreEditor.group'] = 'g'; MOCK.tracks[2].ext['P_EXT:ScoreEditor.group'] = 'g'\n"
    lua, mock, err = run(grouped, frames=6, events={4: "MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1"})
    ys = sorted({o["y"] for o in to_py(mock.ops) or [] if o["op"] == "rect" and o["w"] > 300 and o["h"] <= 2 and o["y"] > TOOLBAR})
    y_mid = round((ys[0] + ys[4]) / 2) if len(ys) >= 5 else 125
    gx = staff_point(grouped, 1, names=True)[0]
    lua, mock, err = run(grouped, frames=12, events=at(4, click(gx, y_mid, 2, 25)))
    check("staff menu: Ungroup", "Ungroup" in (mock.last_menu or "") and
          lua.eval("MOCK.tracks[1].ext['P_EXT:ScoreEditor.group']") == "" and lua.eval("MOCK.tracks[2].ext['P_EXT:ScoreEditor.group']") == "",
          mock.last_menu)

    # 9. opening shows the edit cursor's place; zooming keeps the point under the mouse in place
    TALL = """
local notes = {}
for i = 0, 159 do notes[#notes + 1] = { i * 960, (i + 1) * 960, 60 + i % 12 } end
local tracks = {}
for k = 1, 10 do tracks[k] = { name = "Track " .. k, items = { { pos = 0, len = 80, notes = notes } } } end
MOCK.setup(tracks, {})
MOCK.cursor = 60                                  -- 120 bpm: QN 120, bar 31
"""
    record = "MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1"

    def edit_cursor(ops):
        rects = [o for o in ops if o["op"] == "rect" and [round(v, 2) for v in o["c"]] == [0.5, 0.5, 0.5, 0.8]]
        return rects[0] if rects else None

    lua, mock, err = run(TALL, frames=8, events={5: record})
    cur = edit_cursor(to_py(mock.ops) or [])
    want = 220 + 2.5 * 9 + (1100 - 220) * 0.25
    # (pages: in the view, its line in it)
    rect = to_py(lua.eval("MOCK.nv.rect")) or [0, 0, 0, 0]
    check("on open the edit cursor (bar 31) is in view",
          err is None and cur is not None and rect[0] <= cur["x"] <= rect[0] + rect[2]
          and rect[1] <= cur["y"] <= rect[1] + rect[3], (err, cur, rect))
    if cur:
        mx, my = cur["x"], 400
        for label, ev, ratio in (("Ctrl+wheel", {4: f"gfx.mouse_x, gfx.mouse_y = {mx}, {my}; gfx.mouse_cap = 4; gfx.mouse_wheel = 120",
                                                 5: "gfx.mouse_cap = 0"}, 1.1),
                                 ("+ key", {4: f"gfx.mouse_x, gfx.mouse_y = {mx}, {my}; MOCK.chars = {{ 43 }}"}, 1.15)):
            ev[7] = record
            lua, mock, err = run(TALL, frames=10, events=ev)
            new = edit_cursor(to_py(mock.ops) or [])
            ok = err is None and new is not None and abs(new["x"] - mx) <= 1.5 \
                and abs((new["y"] - my) - (cur["y"] - my) * ratio) <= 2
            check(f"{label} zoom keeps the point under the mouse in place (both axes)", ok,
                  (err, new and (new["x"], new["y"]), (mx, my + (cur["y"] - my) * ratio)))

        # the note palette, drawn with the music fonts: its dynamics all at one size, ppp's (each fitted to its
        # own button, p was twice ppp's size), the values' stems on their heads' right edge, every icon inside
        # its button (80 px wide: two 35 px buttons a row; 1x and Retina)
        for label, extra, scale in (("", "", 1), (" (Retina)", "MOCK.retina = 2; gfx.w, gfx.h = 2200, 1120; ", 2)):
            lua, mock, err = run(TALL + extra, frames=6, events={4: record})
            ops = to_py(mock.ops) or []
            pal_w = 80 * scale
            dyn = [o for o in ops if o["op"] == "text" and o["face"] == "Leland Text" and o["x"] < pal_w]
            check("palette: its dynamics all at one size, in two columns" + label, err is None and len(dyn) == 10 and len({round(o["size"], 2) for o in dyn}) == 1
                  and all((o["x"] < pal_w / 2) == (i % 2 == 0) for i, o in enumerate(dyn)), (err, [(o["s"], o["x"], o["size"]) for o in dyn]))
            heads = [o for o in ops if o["op"] == "text" and o["face"] == "Leland" and o["x"] < pal_w
                     and o["s"] in (NOTEHEAD_BLACK, NOTEHEAD_HALF) and o["y"] < (TOOLBAR + 150) * scale]   # (the values' group, not the beams' icons)
            stems = [o for o in ops if o["op"] == "rect" and o["f"] == 1 and o["x"] < pal_w and o["w"] <= 2 * scale and o["h"] > 6 * scale]
            rows = []
            for hd in heads:
                mine = [s for s in stems if hd["x"] <= s["x"] <= hd["x"] + hd["size"]]   # (its column: two icons a row)
                st_ = min(mine, key=lambda s: abs(s["y"] + s["h"] - (hd["y"] + _music_ascent * hd["size"])), default=None)
                head_w = _glyphs["noteheadBlack"]["x1"] / float(_glyph_rt.eval('(require("score_glyphs")).em'))   # (em)
                right = hd["x"] + int(head_w * hd["size"] + 0.5)
                first = (TOOLBAR + 6) * scale
                row = int((st_["y"] - first) // (30 * scale)) if st_ else -1
                top, bottom = first + row * 30 * scale, first + row * 30 * scale + 27 * scale
                rows.append((st_ and st_["x"] + st_["w"] == right, st_ and top <= st_["y"] and st_["y"] + st_["h"] + 0.6 * hd["size"] / 4 <= bottom))
            check("palette: each value's stem stands on its notehead's edge" + label,
                  err is None and len(rows) == 6 and all(r[0] for r in rows), (err, len(rows), rows))
            check("palette: the 32nd and 64th fit their buttons" + label,
                  err is None and len(rows) == 6 and all(r[1] for r in rows), rows)

        # Retina: the window has twice the pixels (its scale 2); everything is drawn twice as large
        RETINA = "MOCK.retina = 2; gfx.w, gfx.h = 2200, 1120"
        lua, mock, err = run(TALL + RETINA, frames=8, events={5: record})
        ops2 = to_py(mock.ops) or []
        cur2 = edit_cursor(ops2)
        bar = [o for o in ops2 if o["op"] == "rect" and o["f"] == 1 and o["x"] == 0 and o["y"] == 0 and o["w"] == 2200
               and o["h"] < 200]                                     # (the toolbar, not the window's background)
        check("Retina: everything drawn at twice the size (toolbar, score)",
              err is None and bar and bar[0]["h"] == 2 * TOOLBAR
              and cur2 is not None and abs(cur2["x"] - 2 * cur["x"]) <= 3 and abs(cur2["y"] - 2 * cur["y"]) <= 3,
              (err, bar and bar[0]["h"], cur2 and (cur2["x"], cur2["y"]), (2 * cur["x"], 2 * cur["y"])))
        lua, mock, err = run(TALL + RETINA, frames=8, events={4: f"gfx.mouse_x, gfx.mouse_y = {2 * mx}, {2 * my}; gfx.mouse_cap = 4; gfx.mouse_wheel = 120",
                                                          5: "gfx.mouse_cap = 0"})
        check("Retina: the zoom is saved in points (Ctrl+wheel from 9: 9.9, not 19.8)",
              err is None and abs(float(lua.eval('MOCK.ext["ScoreEditor/space"]') or 0) - 9.9) < 1e-6,
              (err, lua.eval('MOCK.ext["ScoreEditor/space"]')))

        # trackpad pinch (macOS), through a fake reaper_ScoreEditor extension: +10 %
        EXT_API = """
MOCK.pinch = 1
function reaper.ScoreEditor_Pinch() local z = MOCK.pinch; MOCK.pinch = 1; MOCK.pinch_reads = (MOCK.pinch_reads or 0) + 1; return z end
"""
        lua, mock, err = run(TALL + EXT_API, frames=10,
                             events={4: f"gfx.mouse_x, gfx.mouse_y = {mx}, {my}; MOCK.pinch = 1.1", 7: record})
        new = edit_cursor(to_py(mock.ops) or [])
        ok = err is None and new is not None and abs(new["x"] - mx) <= 1.5 \
            and abs((new["y"] - my) - (cur["y"] - my) * 1.1) <= 2
        check("trackpad pinch zooms around the mouse (macOS extension)", ok,
              (err, new and (new["x"], new["y"]), (mx, my + (cur["y"] - my) * 1.1)))
        check("...read once a frame, nothing zooms without a pinch",
              (mock.pinch_reads or 0) >= 8 and abs(float(lua.eval('MOCK.ext["ScoreEditor/space"]')) - 9.9) < 1e-6,
              (mock.pinch_reads, lua.eval('MOCK.ext["ScoreEditor/space"]')))

        # zoomed far out (an overview): down to 1.5 points per space, text too small to read left out
        lua, mock, err = run(ORCH + EXT_API, frames=10,
                             events={4: "MOCK.pinch = 0.01", 7: record})
        ops3 = to_py(mock.ops) or []
        tiny = [o for o in ops3 if o["op"] == "text" and o["face"] == "Times New Roman" and o["size"] < 4.5]
        check("zoom out goes down to 1.5 points per space (an overview of the score), no further",
              err is None and abs(float(lua.eval('MOCK.ext["ScoreEditor/space"]') or 0) - 1.5) < 1e-6,
              (err, lua.eval('MOCK.ext["ScoreEditor/space"]')))
        check("...the score still drawn there (staff lines), unreadable text left out",
              any(o["op"] == "rect" and o["h"] == 1 and o["w"] > 50 and o["y"] > TOOLBAR for o in ops3) and not tiny,
              (len(ops3), tiny[:2]))

    # Score menu > Title, subtitle, composer, lyricist: kept with the project, at the head of page 1
    def sub_number_menu(menu, header, label):
        n, inside = 0, False
        for part in menu.split("|"):
            if part.startswith(">"):
                inside = part[1:].startswith(header)
                continue
            if part == "":
                continue
            n += 1
            if inside and part.lstrip("<!#").startswith(label):
                return n
    def menu_number(menu, label):
        n = 0
        for part in menu.split("|"):
            if part == "" or part.startswith(">"):
                continue
            n += 1
            if part.lstrip("<!#").startswith(label):
                return n
    lua, mock, err = run(ORCH, frames=8, events=at(4, click(*SCORE, TAB_CAP, 0)))
    title_id = menu_number(mock.last_menu or "", "Title, subtitle")
    PAGE = ORCH + 'MOCK.ext["ScoreEditor/page"] = "1";; gfx.h = 624\n'
    lua, mock, err = run(PAGE + 'MOCK.user_input = "Symphony No. 1|in C|J. Doe|A. Poet"', frames=16,
                         events={**at(4, click(*SCORE, TAB_CAP, title_id or 0)), 12: record})
    ops = to_py(mock.ops) or []
    texts = {o["s"]: o for o in ops if o["op"] == "text" and o["face"] == "Times New Roman"}
    stored = [lua.eval(f'MOCK.projext["ScoreEditor/credit_{k}"]') for k in ("title", "subtitle", "composer", "lyricist")]
    t, sub, comp, lyr = (texts.get(k) for k in ("Symphony No. 1", "in C", "J. Doe", "A. Poet"))
    check("credits: set from the Score menu, kept with the project",
          err is None and title_id and stored == ["Symphony No. 1", "in C", "J. Doe", "A. Poet"], (err, title_id, stored))
    check("...drawn at the head of page 1: the title largest, the subtitle under it, the lyricist left and the "
          "composer right under them", t and sub and comp and lyr and t["size"] > sub["size"] > comp["size"]
          and t["y"] < sub["y"] < comp["y"] and abs(comp["y"] - lyr["y"]) < 1 and lyr["x"] < t["x"] < comp["x"],
          [(k, o["x"], o["y"], o["size"]) for k, o in texts.items()])
    # (on the page: where it's copied, plus the view's scroll, the line kept in view)
    scroll = {7: 'for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "st" then MOCK.ST = v end end'}
    # (the core's pages: the first line's top on the screen)
    first_y = lambda l: [l.eval("MOCK.PV and select(2, require('score_where').system_rect(MOCK.ST.pages.systems[1]))")]
    lua, mock, err = run(PAGE, frames=10, events={6: CAP_ST_PV})
    plain = first_y(lua)
    lua, mock, err = run(PAGE + 'MOCK.projext["ScoreEditor/credit_title"] = "Symphony No. 1"', frames=10, events={6: CAP_ST_PV + record})
    titled = first_y(lua)
    ops = to_py(mock.ops) or []
    credit = [o["y"] + o["size"] for o in ops if o["op"] == "text" and o["s"] == "Symphony No. 1"]
    staff1 = min((o["y"] for o in ops if o["op"] == "rect" and o["h"] <= 2 and o["w"] > 300 and o["y"] > TOOLBAR), default=0)
    check("...the first line starts below them", titled and plain and titled[0] > plain[0] + 5 and credit
          and staff1 > max(credit), (plain, titled, credit, staff1))

    # a name's menu > Select this instrument: all its bars as the passage (the piano: both staves)
    lua, mock, err = run(ORCH, frames=8, events=at(4, click(100, 459, 2, 0)))
    sel_id = menu_number(mock.last_menu or "", "Select this instrument")
    lua, mock, err = run(ORCH, frames=10, events=at(4, click(100, 459, 2, sel_id or 0)))
    piano = [n for n in (to_py(lua.eval("MOCK.tracks[5].items[1].notes")) or [])]
    others = [n for t in (2, 3, 4) for n in (to_py(lua.eval(f"MOCK.tracks[{t}].items[1].notes")) or [])]
    check("a name's menu > Select this instrument (the piano): its notes on both staves selected, no other",
          err is None and sel_id and piano and all(n[3] for n in piano) and not any(n[3] for n in others),
          (err, sel_id, [n[3] for n in piano][:4]))

    # page mode: Hide empty staves (Score menu, the edit cursor's bar: bar 5): that line leaves out the
    # oboe (no notes there), its staves closed up, the next lines moved up; again: shown again
    S3 = '''
local Q = 960
local fl, cl = {}, {}
for i = 0, 119 do fl[#fl + 1] = { i * Q, (i + 1) * Q, 72 + i % 5, false }; cl[#cl + 1] = { i * Q, (i + 1) * Q, 64 - i % 4, false } end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 120, notes = fl } } },
             { name = "Oboe", items = { { pos = 0, len = 120, notes = { {0, 2 * Q, 67, false} } } } },
             { name = "Clarinet", items = { { pos = 0, len = 120, notes = cl } } } }, {})
MOCK.ext["ScoreEditor/page"] = "1"; MOCK.ext["ScoreEditor/space"] = "5"; MOCK.cursor = 8.5
'''
    def line_origins_fe(ops):                           # page mode: each line image's place on the screen
        at_, cur = {}, None                              # (copied straight, or through the scratch image 1011,
        for o in ops:                                    #  from the rows on the screen: sy)
            if o["op"] != "blit":
                continue
            if 900 <= o["src"] <= 999 and o.get("dest") == 1011:
                cur = (o["src"], o["sy"])
            elif o["src"] == 1011 and o.get("dest", -1) == -1 and cur is not None and o["sy"] == 0:
                at_[cur[0]], cur = (o["dx"], o["dy"] - cur[1]), None
            elif 900 <= o["src"] <= 999 and o.get("dest", -1) == -1 and o["src"] not in at_:
                at_[o["src"]] = (o["dx"], o["dy"] - o["sy"])
        return at_
    # (on the core's pages: the formatting tools are the core's alone since docs/HOSTS.md phase 6
    # step 23; a staff picked from the layout, the lines' heights from the pages)
    S3N = S3 + "MOCK.native_view()\n"
    CAP_PV = ('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
              'if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end\n')

    def pick_bar5(staff):                                      # bar 5, that staff's middle line, on its line
        return CAP_PV + f"""local st, PV = MOCK.ST, MOCK.PV
local lay, sy = st.layout
for _, s in ipairs(st.pages.systems) do if s.m1 <= 5 and s.m2 >= 5 then sy = s end end
local _, _, _, _, ox, oy = require("score_where").system_rect(sy)
local fold = require("score_where").line_fold(sy, lay)
gfx.mouse_x = ox + (lay.measures[5].first_x + 2.5) * st.sp
gfx.mouse_y = oy + (lay.staves[{staff}].top + 2 - (fold and fold.dy[{staff}] or 0)) * st.sp
gfx.mouse_cap = 1"""

    # (each line: its page, top, height, staves hidden; kept by an event while the editor runs)
    LINES = CAP_PV + """MOCK.LINES = {} for k, sy in ipairs(MOCK.ST.pages.systems) do
            local hid = {} for i, h in pairs(sy.hidden or {}) do if h then hid[#hid + 1] = i end end
            table.sort(hid)
            MOCK.LINES[k] = { sy.page, sy.y, sy.h or MOCK.ST.layout.height, hid } end"""

    def page_lines(lua_):
        return to_py(lua_.eval("MOCK.LINES"))

    lua, mock, err = run(S3N, frames=8, events=at(4, click(*LAYOUT, TAB_CAP, 0)))
    hide_id = menu_number(mock.last_menu or "", "Hide empty staves")
    lua, mock, err = run(S3N, frames=10, events={8: LINES})
    before = page_lines(lua)
    lua, mock, err = run(S3N, frames=16, events={**at(4, click(*LAYOUT, TAB_CAP, hide_id or 0)), 12: LINES})
    check("Layout > Hide empty staves with nothing selected: nothing hidden (select the bars of the staves first)",
          err is None and hide_id and (lua.eval('MOCK.projext["ScoreEditor/hide_staves"]') or "") == ""
          and all(not l[3] for l in page_lines(lua)), lua.eval('MOCK.projext["ScoreEditor/hide_staves"]'))
    lua, mock, err = run(S3N, frames=20, events={4: pick_bar5(2), 5: "gfx.mouse_cap = 0",
                                                 **at(10, click(*LAYOUT, TAB_CAP, hide_id or 0)), 16: LINES})
    after = page_lines(lua)
    stored = lua.eval('MOCK.projext["ScoreEditor/hide_staves"]') or ""
    k5 = next((k for k, l in enumerate(after) if l[3]), None)  # (the line hiding the oboe: bar 5's)
    check("...bar 5 of the oboe selected, Layout > Hide empty staves: that staff hidden on its line (kept with the project)",
          err is None and stored.startswith("4:") and stored.count(" ") == 0, (err, stored))
    check("...its line with its empty staff folded out, the others whole",
          k5 is not None and after[k5][3] == [2] and all(not l[3] for k, l in enumerate(after) if k != k5),
          [l[3] for l in after])
    check("...that line shorter (the oboe's room gone), the next line moved up by as much",
          k5 is not None and k5 + 1 < len(after) and after[k5 + 1][0] == after[k5][0]
          and after[k5][2] < before[k5][2] - 3
          and abs((before[k5 + 1][1] - after[k5 + 1][1]) - (before[k5][2] - after[k5][2])) < 1e-6,
          (before[:4], after[:4]))
    show_id = (hide_id or 0) + 1                               # (Show a hidden staff > Oboe: right after it, when a line hides some)
    lua, mock, err = run(S3N + f'MOCK.projext["ScoreEditor/hide_staves"] = "{stored}"\n', frames=20,
                         events={4: pick_bar5(1), 5: "gfx.mouse_cap = 0", **at(10, click(*LAYOUT, TAB_CAP, show_id)), 16: LINES})
    again = page_lines(lua)
    check("...Layout > Show a hidden staff > Oboe (the instruments the line hides): shown again",
          ">Show a hidden staff|<Oboe" in (mock.last_menu or "")
          and lua.eval('MOCK.projext["ScoreEditor/hide_staves"]') == ""
          and all(not l[3] for l in again), (lua.eval('MOCK.projext["ScoreEditor/hide_staves"]'), [l[3] for l in again]))
    HIDE_ALL = S3 + '''
MOCK.projext["ScoreEditor/hide_staves"] = "4:{guid-2}:0 8:{guid-3}:0"
MOCK.tracks[1].ext["P_EXT:ScoreEditor.hidden"] = "1"
'''
    lua, mock, err = run(HIDE_ALL, frames=8, events={6: record})
    toolbar = [o for o in to_py(mock.ops) or [] if o["op"] == "text" and o["y"] < TOOLBAR and o["s"] == "Unhide all"]
    unhide_xy = (toolbar[0]["x"] + 3, toolbar[0]["y"] + 3) if toolbar else (0, 0)
    check("the ribbon's Layout tab offers Unhide all when per-system staves are hidden",
          err is None and len(toolbar) == 1, (err, toolbar))
    lua, mock, err = run(HIDE_ALL + "MOCK.native_view()\n", frames=10, events=at(4, click(*unhide_xy, 1, 0)))
    check("Unhide staves clears all per-system hidden-staff entries in one undoable action",
          err is None and lua.eval('MOCK.projext["ScoreEditor/hide_staves"]') == ""
          and lua.eval("MOCK.undo[#MOCK.undo]") == "Score Editor: show all staves"
          and lua.eval('MOCK.tracks[1].ext["P_EXT:ScoreEditor.hidden"]') == "1",
          (err, lua.eval('MOCK.projext["ScoreEditor/hide_staves"]'), lua.eval("MOCK.undo[#MOCK.undo]"),
           lua.eval('MOCK.tracks[1].ext["P_EXT:ScoreEditor.hidden"]')))
    # one staff after another (F51): the oboe hidden, then the bassoon (its staff where the line has
    # closed up): both hidden, the line shorter again
    S4 = S3N.replace('{ name = "Clarinet", items = { { pos = 0, len = 120, notes = cl } } } }, {})',
                     '{ name = "Clarinet", items = { { pos = 0, len = 120, notes = cl } } },\n'
                     '             { name = "Bassoon", items = { { pos = 0, len = 120, notes = { {0, 2 * Q, 48, false} } } } } }, {})')
    assert S4 != S3N
    lua, mock, err = run(S4, frames=20, events={4: pick_bar5(2), 5: "gfx.mouse_cap = 0",
                                                **at(10, click(*LAYOUT, TAB_CAP, hide_id or 0)), 16: LINES})
    one = lua.eval('MOCK.projext["ScoreEditor/hide_staves"]') or ""
    one_lines = page_lines(lua)
    lua, mock, err = run(S4 + f'MOCK.projext["ScoreEditor/hide_staves"] = "{one}"\n', frames=20,
                         events={4: pick_bar5(4), 5: "gfx.mouse_cap = 0",
                                 **at(10, click(*LAYOUT, TAB_CAP, hide_id or 0)), 16: LINES})
    two = lua.eval('MOCK.projext["ScoreEditor/hide_staves"]') or ""
    two_lines = page_lines(lua)
    k5 = next((k for k, l in enumerate(two_lines) if l[3]), None)
    check("Hide empty staves one staff after another (F51): the oboe, then the bassoon: both hidden, the line shorter again",
          err is None and len(one.split()) == 1 and len(two.split()) == 2 and one in two.split()
          and k5 is not None and two_lines[k5][3] == [2, 4] and two_lines[k5][2] < one_lines[k5][2] - 3,
          (err, one, two, [l[2:] for l in one_lines[:3]], [l[2:] for l in two_lines[:3]]))
    # ...Layout > Show a hidden staff: the line's hidden instruments to pick from (the oboe, the
    # bassoon; not the others); the bassoon picked: only it shown again, the oboe still hidden
    lua, mock, err = run(S4 + f'MOCK.projext["ScoreEditor/hide_staves"] = "{two}"\n', frames=20,
                         events={4: pick_bar5(1), 5: "gfx.mouse_cap = 0",
                                 **at(10, click(*LAYOUT, TAB_CAP, (hide_id or 0) + 2))})
    left = lua.eval('MOCK.projext["ScoreEditor/hide_staves"]') or ""
    check("...Layout > Show a hidden staff: only the line's hidden instruments offered (Oboe, Bassoon); Bassoon picked: "
          "it shown again, the oboe still hidden",
          err is None and ">Show a hidden staff|Oboe|<Bassoon" in (mock.last_menu or "") and left == one,
          (err, (mock.last_menu or "")[-120:], left, one))

    # a section's first staff hidden on a line (a string section in a folder: bracketed, its barlines
    # through): the line's start draws none of it (no clef's top above the next staff), its system
    # barline and bracket from the first staff it shows; its barlines too (no stub reaching up)
    STR = """
local Q = 960
local function part(base, from, to)
  local notes = {}
  for i = from, to do notes[#notes + 1] = { i * Q, (i + 1) * Q, base + (i * 2) % 7, false } end
  return notes
end
MOCK.setup({ { name = "Strings", items = {} },
             { name = "Violin", parent = 1, items = { { pos = 0, len = 24, notes = part(74, 0, 7) } } },
             { name = "Viola", parent = 1, items = { { pos = 0, len = 24, notes = part(62, 0, 47) } } },
             { name = "Cello", parent = 1, items = { { pos = 0, len = 24, notes = part(48, 0, 47) } } } }, {})
MOCK.ext["ScoreEditor/page"] = "1"; MOCK.ext["ScoreEditor/no_smooth"] = "1"
MOCK.projext["ScoreEditor/hide_staves"] = "4:{guid-2}:0"
gfx.h = 624
"""
    # (the core's drawing: the line's own, on the screen)
    lua, mock, err = run(STR, frames=10, events={6: CAP_PV + record})
    rects_ = to_py(lua.eval("(function() local o = {} for i, sy in ipairs(MOCK.ST.pages.systems) do "
                            "o[i] = { require('score_where').system_rect(sy) } o[i][5] = sy.hidden and 1 or 0 end return o end)()")) or []
    sp = lua.eval("MOCK.ST.sp")
    k = next((k for k, r in enumerate(rects_) if r[4]), None)
    ops = [o for o in to_py(mock.ops) or [] if o["op"] in ("rect", "text")]
    def top_of(o):                                   # (a glyph: its baseline)
        return o["y"] + (o["size"] * 2.012 if o["op"] == "text" and o["face"] == "Leland" else 0)
    inl = [o for o in ops if k and rects_[k - 1][1] + rects_[k - 1][3] <= top_of(o) <= rects_[k][1] + rects_[k][3]]
    lines = sorted({o["y"] for o in inl if o["op"] == "rect" and o["h"] <= 2 and o["w"] > 100})
    t = lines[::5]
    glyphs = [top_of(o) for o in inl if o["op"] == "text" and o["face"] == "Leland"]
    bars = [o["y"] for o in inl if o["op"] == "rect" and o["w"] < sp and o["h"] > 3 * sp]
    check("a section's first staff hidden on a line: its start draws none of that staff, its system barline and bracket "
          "from the viola, its barlines too (from the viola down)",
          err is None and k is not None and len(lines) == 10 and glyphs and min(glyphs) > t[0] - 3 * sp
          and bars and min(bars) >= t[0] - 0.01, (err, k, t, glyphs and min(glyphs), bars))

    # (the core's pages: the lines' hidden staves)
    lua, mock, err = run(S3 + 'MOCK.projext["ScoreEditor/hide_staves"] = "4"\n', frames=10, events={6: LINES})
    hid = [list(l[3].values()) if isinstance(l[3], dict) else l[3] for l in page_lines(lua)[:3]]
    check("...an older score's flag (a bar alone): every empty staff of its line hidden, as before",
          err is None and hid == [[], [2], []], (err, hid))

    # Score menu > Export (page mode): without the macOS extension, SVG pages (the title, the notes,
    # the staff lines, A4); with it, its list of the page's drawing handed over for PDF / PNG
    # (tempfile, os: imported at the top)
    out_dir = tempfile.mkdtemp().replace("\\", "/")     # (forward slashes: the path goes into a Lua string)
    lua, mock, err = run(PAGE, frames=8, events=at(4, click(*SCORE, TAB_CAP, 0)))
    export_id = menu_number(mock.last_menu or "", "Export")
    lua, mock, err = run(PAGE + f'MOCK.projext["ScoreEditor/credit_title"] = "Symphony No. 1"; MOCK.user_input = "{out_dir}/score|svg"',
                         frames=12, events=at(4, click(*SCORE, TAB_CAP, export_id or 0)))
    svg = open(f"{out_dir}/score.svg", encoding="utf-8").read() if os.path.exists(f"{out_dir}/score.svg") else ""
    check("Export to SVG (no extension): one page, A4, with the title, the noteheads and the staff lines",
          err is None and export_id and 'width="210.000mm"' in svg and "Symphony No. 1" in svg
          and svg.count(NOTEHEAD_BLACK) >= 10 and svg.count("<rect") > 20, (err, export_id, len(svg), svg.count(NOTEHEAD_BLACK)))
    NATIVE = '''
function reaper.ScoreEditor_Export(list, out, fmt, dpi)
  local f = io.open(list); MOCK.export_list = f:read("a"); f:close()
  MOCK.export_args = { out = out, fmt = fmt, dpi = dpi }
  return 1
end
'''
    lua, mock, err = run(PAGE + NATIVE + f'MOCK.user_input = "{out_dir}/score|pdf"', frames=12,
                         events=at(4, click(*SCORE, TAB_CAP, export_id or 0)))
    lst = str(mock.export_list or "")
    args = to_py(mock.export_args) or {}
    check("Export to PDF (with the extension): the page's drawing list handed over (page, rects, text in Leland, "
          "polygons), the list file removed after",
          err is None and args.get("fmt") == "pdf" and args.get("out") == f"{out_dir}/score.pdf" and lst.startswith("P 595.276 841.890")
          and "\nR " in lst and ("\nE Leland " in lst or "\nT Leland " in lst) and "\nG " in lst
          and not os.path.exists(f"{out_dir}/score.scorelist.txt"),
          (err, args, lst[:60]))
    with open(f"{out_dir}/list.txt", "w") as fh:
        fh.write(lst)

    # multi-bar rests (page mode): bars 3-6 empty on every staff are one bar with an H-bar (and the
    # count over it); their numbers 4-6 not shown
    MR = '''
local Q = 960
local fl = {}
for i = 0, 7 do fl[#fl + 1] = { i * Q, (i + 1) * Q, 72 + i % 5, false } end
for i = 24, 31 do fl[#fl + 1] = { i * Q, (i + 1) * Q, 72 + i % 5, false } end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 32, notes = fl } } },
             { name = "Oboe", items = { { pos = 0, len = 32, notes = { { 0, 4 * Q, 67, false } } } } } }, {})
MOCK.ext["ScoreEditor/space"] = "7";
'''
    def bar_numbers(ops):
        return sorted({int(o["s"]) for o in ops if o["op"] == "text" and o["face"] == "Arial" and o["s"].isdigit()})
    def hbars(ops):                                     # thick horizontal bars (H-bars: 0.64 space)
        return [o for o in ops if o["op"] == "rect" and o["f"] == 1 and 3 <= o["h"] <= 6 and o["w"] > 30]
    lua, mock, err = run(MR + 'MOCK.ext["ScoreEditor/page"] = "1"', frames=10, events={6: record})
    ops = to_py(mock.ops) or []
    check("multi-bar rests wait for parts: page mode keeps every bar for now", err is None and not hbars(ops)
          and {4, 5, 6} <= set(bar_numbers(ops)), (err, len(hbars(ops)), bar_numbers(ops)))
    FORCE = f'''
local frame = reaper.ScoreCore_EditorFrame
reaper.ScoreCore_EditorFrame = function(json) return frame(json:sub(1, -2) .. ',"multirest":true}}') end
'''
    lua, mock, err = run(MR + FORCE + 'MOCK.ext["ScoreEditor/page"] = "1"', frames=14, events={2: "MOCK.reread()", 10: record})
    ops = to_py(mock.ops) or []
    nums = bar_numbers(ops)
    check("...the layout's multi-bar rests (opts.multirest, for parts): bars 3-6 one bar (an H-bar on each staff), numbers 4-6 not shown",
          err is None and len(hbars(ops)) >= 2 and len(hbars(ops)) % 2 == 0 and 3 in nums and 7 in nums and not ({4, 5, 6} & set(nums)),
          (err, len(hbars(ops)), nums))

    # manual breaks and spacing (page mode): a line break after bar 2 (the bar's menu) starts a line at
    # bar 3; a page break puts it at the top of page 2; room below a staff (its name's menu) and
    # between lines (Score menu) by hand
    BR = '''
local Q = 960
local fl = {}
for b = 0, 29 do fl[#fl + 1] = { b * 4 * Q, b * 4 * Q + Q, 72, false } end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 120, notes = fl } } },
             { name = "Oboe", items = { { pos = 0, len = 120, notes = { {0, 2 * Q, 67, false} } } } } }, {})
MOCK.ext["ScoreEditor/space"] = "5";; MOCK.ext["ScoreEditor/no_smooth"] = "1"
'''
    PBR = BR + 'MOCK.ext["ScoreEditor/page"] = "1"\n'
    first_line_heads = {}
    def lines_of(extra):
        # (the core's pages: each line's top and height on the screen)
        lua, mock, err = run(PBR + extra, frames=10, events={6: CAP_ST_PV + record})
        rects_ = to_py(lua.eval("(function() local o = {} for i, sy in ipairs(MOCK.ST.pages.systems) do "
                                "o[i] = { require('score_where').system_rect(sy) } end return o end)()")) or []
        sp = lua.eval("MOCK.ST.sp")
        heads = [(o["x"], o["y"] + o["size"] * 2.012) for o in to_py(mock.ops) or []
                 if o["op"] == "text" and o["face"] == "Leland" and o["s"] in NOTEHEADS]
        x, y, w, h = rects_[0][:4] if rects_ else (0, 0, 0, 0)
        first_line_heads[extra] = len([1 for hx, hy in heads if x <= hx <= x + w and y - 4 * sp <= hy <= y + h + 4 * sp])
        return err, [[(round(r[1], 3), round(r[3], 3))] for r in rects_]
    err0, plain = lines_of("")
    # (the bar menu: a right-click on bar 2's staff; its Line break item)
    lua, mock, err = run(PBR, frames=8, events=at(4, click(480, 185, 2, 0)))
    lb_id = menu_number(mock.last_menu or "", "Line break after this bar")
    lua, mock, err = run(PBR, frames=14, events=at(4, click(480, 185, 2, lb_id or 0)))
    stored = lua.eval('MOCK.projext["ScoreEditor/breaks"]')
    key = f'MOCK.projext["ScoreEditor/breaks"] = "{stored}"'
    err1, broken = lines_of(key)
    check("bar menu > Line break after this bar (the bar clicked): kept with the project, the first line ending there "
          "(its noteheads: one a bar on the flute, and the oboe's)", err0 is None and err1 is None and lb_id and stored and stored.endswith(":line")
          and first_line_heads[key] == int(stored.split(":")[0]) + 2 and first_line_heads[""] > first_line_heads[key],
          (lb_id, stored, first_line_heads))
    err2, paged = lines_of('MOCK.projext["ScoreEditor/breaks"] = "1:page"')
    check("...a page break there: the next line at the top of the next page (the first line's height)",
          err2 is None and len(paged) >= 2 and paged[1][0][0] == paged[0][0][0] and len(plain) >= 2 and plain[1][0][0] > plain[0][0][0],
          ([l[0][0] for l in paged[:3]], [l[0][0] for l in plain[:3]]))
    # the room over a line, by hand (its first staff dragged; kept by the line's first bar, 0-based, and
    # "line"): that line 2 spaces lower, the next as much; the old Space between lines setting gone
    err3, spaced = lines_of('MOCK.projext["ScoreEditor/breaks"] = "1:line"; MOCK.projext["ScoreEditor/line_gaps"] = "2:line=2;"')
    err4, broken1 = lines_of('MOCK.projext["ScoreEditor/breaks"] = "1:line"')
    err5, old = lines_of('MOCK.projext["ScoreEditor/system_gap"] = "2"')
    check("the room over a line by hand (2 spaces): that line 10 px lower (5 px a space), the first where it was; "
          "the old Space between lines setting no longer read",
          err3 is None and len(spaced) >= 3 and spaced[0][0][0] == broken1[0][0][0] and spaced[1][0][0] - broken1[1][0][0] == 10
          and spaced[2][0][0] - broken1[2][0][0] == 10 and old[1][0][0] == plain[1][0][0],
          ([l[0][0] for l in spaced[:3]], [l[0][0] for l in broken1[:3]], old[1][0][0], plain[1][0][0]))
    GAP_VIEW = '''
local Q = 960
local function notes(p) local out = {} for b = 0, 11 do out[#out + 1] = { b * 4 * Q, (b + 1) * 4 * Q, p, false } end return out end
MOCK.setup({ { name = "Strings" },
             { name = "Violin", parent = 1, items = { { pos = 0, len = 48, notes = notes(72), ccs = {} } } },
             { name = "Cello", parent = 1, items = { { pos = 0, len = 48, notes = notes(48), ccs = {} } } } }, { 1 })
MOCK.ext["ScoreEditor/page"] = "1"; MOCK.ext["ScoreEditor/no_smooth"] = "0"; MOCK.record_all = true
'''
    gap0 = None
    gap1 = None
    select_moved_staff = '''
for i = 1, 255 do
  local n, v = debug.getupvalue(MOCK.deferred, i)
  if not n then break end
  if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end
end
local ST, PV, s = MOCK.ST, MOCK.PV, MOCK.ST.layout.staves[2]
require("score.editor").bars({ op = "select", staff = 2, bar = 0, extend = false })
local sy = ST.pages.systems[1]
local _, _, _, _, _, oy = require("score_where").system_rect(sy)
MOCK.selection_y = oy + (s.top - 1 - require("score_where").line_fold(sy, ST.layout).dy[2]) * ST.sp
MOCK.record_frame, MOCK.ops, gfx.h = MOCK.frames + 1, {}, gfx.h + 1
'''
    lua, mock, err = run(GAP_VIEW + 'MOCK.projext["ScoreEditor/line_gaps"] = "0:{guid-3}:0=6;"\n',
                         frames=10, events={6: select_moved_staff})
    ops = to_py(mock.ops) or []
    sel = [round(v, 2) for v in to_py(lua.eval('require("score_theme").sel'))]
    boxes = [o for o in ops if o["op"] == "rect" and o.get("nv") and [round(v, 2) for v in o["c"]] == sel + [0.1]]
    # (its shading: placed on a whole pixel; the staff moved 6 spaces, far more)
    check("page-mode selection box follows the moved staff",
          err is None and len(boxes) == 1 and abs(boxes[0]["y"] - lua.eval("MOCK.selection_y")) <= 1,
          (err, [(o["y"], o["h"]) for o in boxes], lua.eval("MOCK.selection_y")))
    def staff_tops(extra):
        lua, mock, err = run(BR + extra, frames=10, events={6: record})
        ys = sorted({o["y"] for o in to_py(mock.ops) or [] if o["op"] == "rect" and o["w"] > 300 and o["h"] <= 2 and o["y"] > TOOLBAR})
        return err, [ys[k] for k in range(0, len(ys), 5)]
    nx, ny = staff_point(BR, 1, names=True)   # (the first staff's name)
    lua, mock, err = run(BR, frames=8, events=at(4, click(nx, ny, 2, 0)))
    more_id = sub_number_menu(mock.last_menu or "", "Space below this staff", "More")
    lua, mock, err = run(BR, frames=10, events=at(4, click(nx, ny, 2, more_id or 0)))
    gap = lua.eval('MOCK.tracks[1].ext["P_EXT:ScoreEditor.gap"]')
    e1, t0 = staff_tops("")
    e2, t1 = staff_tops(f'MOCK.tracks[1].ext["P_EXT:ScoreEditor.gap"] = "{gap}"')
    check("a name's menu > Space below this staff > More: kept with the track, the next staff a space lower (5 px)",
          more_id and gap == "1" and len(t0) >= 2 and (t1[1] - t1[0]) - (t0[1] - t0[0]) == 5, (more_id, gap, t0[:2], t1[:2]))

    # a folder of instruments (a section: Strings) is bracketed, its barlines run through it; the
    # piano keeps its brace, its own barlines
    lua, mock, err = run(ORCH + 'MOCK.ext["ScoreEditor/no_smooth"] = "1"', frames=8, events={4: record})
    ops = to_py(mock.ops) or []
    rects = [o for o in ops if o["op"] == "rect" and o["f"] == 1 and o.get("dest", -1) == -1]
    staff_lines = sorted({o["y"] for o in rects if o["w"] > 300 and o["h"] <= 2 and o["y"] > TOOLBAR})
    tops = [staff_lines[k] for k in range(0, len(staff_lines), 5)]       # each staff's top line
    def span(o):
        xs, ys = o["pts"][0::2], o["pts"][1::2]
        return min(xs), max(xs), min(ys), max(ys)
    # (filled as its horns are: not a rect snapped to the pixels apart from them; a tenth of a space into them)
    br = [span(o) for o in ops if o["op"] == "tri" and o["pts"][0] < 250 and span(o)[3] - span(o)[2] > 100]
    check("section bracket: a thick line from the first violin's top line to the cello's bottom line, filled as its horns",
          len(br) >= 1 and all(3 <= b[1] - b[0] <= 6 for b in br) and abs(min(b[2] for b in br) - tops[0]) <= 2
          and abs(max(b[3] for b in br) - (tops[2] + 36)) <= 2 and not [o for o in rects if 3 <= o["w"] <= 6 and o["h"] > 100 and o["x"] < 250],
          (br, tops[:4]))
    horns = [o for o in ops if o["op"] == "tri" and o["pts"][0] < 250]
    check("...with its horns at both ends (curved strips) and the piano's brace", len(horns) >= 2 * 2 * 24, len(horns))
    bars = [o for o in rects if o["w"] <= 2 and o["x"] > 400 and o["h"] > 30]
    check("...the barlines run through the section (one from the violins' top to the cellos' bottom), not into the piano",
          any(abs(o["y"] - tops[0]) <= 1 and abs(o["y"] + o["h"] - (tops[2] + 36)) <= 1 for o in bars)
          and not any(o["y"] < tops[2] and o["y"] + o["h"] > tops[3] for o in bars), [(o["y"], o["h"]) for o in bars][:6])

    # page mode zoomed out (several lines in view), a bar selected: its box on its own line only
    # (drawn over the lines' images, it showed again on every other line in view)
    LONG = '''
local Q = 960
local fl = {}
for b = 0, 29 do fl[#fl + 1] = { b * 4 * Q, b * 4 * Q + Q, 72, false } end   -- (a note in every bar: no multi-bar rests)
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 120, notes = fl } } },
             { name = "Oboe", items = { { pos = 0, len = 120, notes = { {0, 2 * Q, 67, false} } } } } }, {})
MOCK.ext["ScoreEditor/page"] = "1"; MOCK.ext["ScoreEditor/space"] = "5"; MOCK.record_all = true
'''
    lua, mock, err = run(LONG.replace("MOCK.record_all = true", ""), frames=16,
                         events={4: "gfx.mouse_x, gfx.mouse_y = 480, 315; gfx.mouse_cap = 1", 5: "gfx.mouse_cap = 0", 9: record})
    ops = to_py(mock.ops) or []
    sel = [round(v, 2) for v in to_py(lua.eval('require("score_theme").sel'))]
    boxes = [o for o in ops if o["op"] == "rect" and o["f"] == 0 and [round(v, 2) for v in o["c"][:3]] == sel]
    check("page mode, several lines in view, a bar selected on the second line: one box, on its line (none on the others)",
          err is None and len(boxes) == 1, (err, [(o["x"], o["y"], o.get("dest")) for o in boxes]))


    # selected notes: drawn in the selection colour, nothing behind them
    lua, mock, err = run(ORCH + 'MOCK.selected = { 1, 5 }; MOCK.ext["ScoreEditor/no_smooth"] = "1"', frames=6,
                         events={4: "MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1"})
    sel = [round(v, 2) for v in to_py(lua.eval('require("score_theme").sel'))]
    light = [round(v, 2) for v in to_py(lua.eval('require("score_theme").accent_200'))]
    ops = to_py(mock.ops) or []
    check("selected notes: their fill in the selection colour, no box behind them",
          err is None and any(o["op"] == "text" and [round(v, 2) for v in o["c"][:3]] == sel for o in ops)
          and not any(o["op"] in ("rect", "circle") and [round(v, 2) for v in o["c"][:3]] == light for o in ops), err)

    # the staff lines end exactly at the final barline's thick line, at any zoom
    ends = []
    for sp in (4, 5, 6.5, 7, 9, 12.3, 18, 30):
        lua, mock, err = run(ORCH + f'MOCK.ext["ScoreEditor/space"] = "{sp}"; MOCK.cursor = 0', frames=6,
                             events={4: "MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1"})
        rects = [o for o in to_py(mock.ops) or [] if o["op"] == "rect" and o["f"] == 1 and o["y"] > TOOLBAR and o.get("dest", -1) == -1
                 and max(o["c"][:3]) < 0.1]   # (black: not a scrollbar's thumb)
        lines = [o["x"] + o["w"] for o in rects if o["h"] <= 3 and o["w"] > 100]
        line_ys = {o["y"] for o in rects if o["h"] <= 3 and o["w"] > 100}
        bars = [o["x"] + o["w"] for o in rects if o["h"] > 3 * sp and o["w"] < 0.7 * sp + 2
                and any(o["y"] <= ly <= o["y"] + o["h"] for ly in line_ys)]   # (across the staff: not the zoom bar's dividers)
        ends.append((sp, max(lines) if lines else None, max(bars) if bars else None))
    check("staff lines end flush with the final barline (no spill past it, at any zoom)",
          all(l is not None and b is not None and abs(l - b) < 1e-6 for _, l, b in ends
              if l is not None and l <= (1099.5)), ends)   # (the end in view; pages: not cut by the view's edge)   # (the end in view)

    # 10. instruments of different folders are set apart (3 staff spaces more than inside a folder)
    FOLDERS = """
local function line() local o = {} for i = 0, 7 do o[#o + 1] = { i * 960, (i + 1) * 960, 72 } end return o end
MOCK.setup({
  { name = "Winds" }, { name = "Flute 1", parent = 1, items = { { pos = 0, len = 8, notes = line() } } },
  { name = "Flute 2", parent = 1, items = { { pos = 0, len = 8, notes = line() } } },
  { name = "Strings" }, { name = "Violin 1", parent = 4, items = { { pos = 0, len = 8, notes = line() } } },
  { name = "Violin 2", parent = 4, items = { { pos = 0, len = 8, notes = line() } } },
}, {})
"""
    def staff_ys(ops):                                  # each instrument's place: its name's (pages: its staff's top line)
        lines = sorted({o["y"] for o in ops if o["op"] == "rect" and o["w"] > 300 and o["h"] <= 2 and o["y"] > TOOLBAR})
        return dict(zip(("Flute 1", "Flute 2", "Violin 1", "Violin 2"), lines[::5]))
    lua, mock, err = run(FOLDERS, frames=8, events={5: record})
    ys = staff_ys(to_py(mock.ops) or [])
    ok = err is None and len(ys) == 4
    if ok:
        inside, inside2, between = ys["Flute 2"] - ys["Flute 1"], ys["Violin 2"] - ys["Violin 1"], ys["Violin 1"] - ys["Flute 2"]
        ok = abs(inside - inside2) < 0.5 and abs(between - inside - 27) < 0.5
    check("staves of different folders are 3 spaces further apart", ok, (err, ys))
    custom_spacing = 'MOCK.ext["ScoreEditor/default_staff_gap"] = "2"; MOCK.ext["ScoreEditor/default_group_gap"] = "5"\n'
    lua, mock, err = run(FOLDERS + custom_spacing, frames=8, events={5: record})
    custom_ys = staff_ys(to_py(mock.ops) or [])
    if err is None and len(custom_ys) == 4 and len(ys) == 4:
        inside = ys["Flute 2"] - ys["Flute 1"]
        custom_inside = custom_ys["Flute 2"] - custom_ys["Flute 1"]
        custom_between = custom_ys["Violin 1"] - custom_ys["Flute 2"]
        ok = abs(custom_inside - inside - 18) < 0.5 and abs(custom_between - custom_inside - 45) < 0.5
    else:
        ok = False
        inside = custom_inside = custom_between = None
    check("custom default staff and group spacing changes the Lua layout",
          ok, (err, custom_ys, inside, custom_inside, custom_between))
    lua, mock, err = run(FOLDERS + custom_spacing + 'MOCK.tracks[2].ext["P_EXT:ScoreEditor.gap"] = "0"\n',
                         frames=8, events={5: record})
    override_ys = staff_ys(to_py(mock.ops) or [])
    override_inside = override_ys.get("Flute 2", 0) - override_ys.get("Flute 1", 0)
    check("an explicit per-staff zero overrides a nonzero default",
          err is None and abs(override_inside - (ys["Flute 2"] - ys["Flute 1"])) < 0.5,
          (err, override_ys, override_inside, ys))

    # 11. each staff of a grand staff has its own clef (staff menu of the lower staff: 1-16 key,
    # 17 treble, 18 bass, 19 alto, 20 tenor, 21 one staff)
    GRAND = ('MOCK.setup({ { name = "Piano", items = { { pos = 0, len = 8, notes = { {0, 3840, 72}, {0, 3840, 50} } } } } }, {})\n'
             'MOCK.ext["ScoreEditor/no_smooth"] = "1"\n')            # glyphs as text (smooth mode stamps them)

    def clefs(ops):
        drawn = [o for o in ops if o["op"] == "text" and o["face"] == "Leland" and o["s"] in CLEFS and o["x"] > SCORE_LEFT]
        return sorted((o["s"], o["y"]) for o in drawn)

    lua, mock, err = run(GRAND, frames=8, events={5: record})
    before = clefs(to_py(mock.ops) or [])
    bass = [y for s, y in before if s == CLEF_F]
    check("piano: a treble and a bass clef", [s for s, _ in before] == [CLEF_G, CLEF_F], before)
    if bass:
        y = bass[0] + 50                                     # the clef glyph's cell top -> middle of its staff
        gx, y = staff_point(GRAND, 2, names=True)   # (pages: the lower staff's name)
        lua, mock, err = run(GRAND, frames=14, events={**at(4, click(gx, y, 2, 17)), 10: record})
        menu = mock.last_menu or ""
        after = clefs(to_py(mock.ops) or [])
        check("lower staff menu: its own clef choices", "Clef (lower staff)" in menu and "One staff" in menu, menu[-120:])
        check("lower staff set to treble: two treble clefs, the upper staff untouched",
              lua.eval("MOCK.tracks[1].ext['P_EXT:ScoreEditor.clef_lower']") == "treble"
              and not lua.eval("MOCK.tracks[1].ext['P_EXT:ScoreEditor.clef_upper']")
              and [s for s, _ in after] == [CLEF_G, CLEF_G], after)
        lua, mock, err = run(GRAND, frames=14, events={**at(4, click(gx, y, 2, 21)), 10: record})
        after = clefs(to_py(mock.ops) or [])
        check("One staff: the piano on a single staff", lua.eval("MOCK.tracks[1].ext['P_EXT:ScoreEditor.clef']") == "single"
              and len(after) == 1, after)

    # 12. smooth mode: music glyphs are stamped (subtractive blits of cached 4x-supersampled images);
    # each stamp is drawn once, not every frame; off: glyphs are drawn as text on the screen
    lua, mock, err = run(ORCH, frames=12, events={5: record, 8: "gfx.mouse_x = 300", 9: "gfx.mouse_x = 320"})
    ops = to_py(mock.ops) or []
    stamped = [o for o in ops if o["op"] == "blit" and o.get("dest") == -1 and o.get("mode") == 3 and o.get("a") == -1]
    on_screen_text = [o for o in ops if o["op"] == "text" and o["face"] == "Leland" and o.get("dest") == -1
                      and o["x"] > 220 and o["s"] in (NOTEHEADS | CLEFS)]
    stamps1 = to_py(mock.calls).get("stamp") or 0
    lua2, mock2, err2 = run(ORCH, frames=30, events={8: "gfx.mouse_x = 300", 16: "gfx.mouse_x = 320", 24: "gfx.h = gfx.h + 1"})
    stamps2 = to_py(mock2.calls).get("stamp") or 0
    lua, mock, err = run(ORCH + 'MOCK.ext["ScoreEditor/no_smooth"] = "1"\n', frames=8, events={5: record})
    ops = to_py(mock.ops) or []
    check("smooth off: glyphs drawn as text on the screen", err is None and
          len([o for o in ops if o["op"] == "text" and o["face"] == "Leland" and o.get("dest") == -1]) > 20)

    # 13. magic margin: once the start of the score is scrolled away, each staff's clef and the time
    # signature stay at the left edge; clicks there act like the names gutter

    # 14. a keyboard instrument as a folder of tracks ("Piano" with "R.H." and "L.H."): one braced
    # instrument under the folder's name, a staff per track (R.H. treble, L.H. bass); shared,
    # unassigned dynamics default to the top staff, pedal marks go under the bottom one
    HANDS = """
MOCK.setup({
  { name = "Piano" },
  { name = "R.H.", parent = 1, items = { { pos = 0, len = 8, notes = { {0, 960, 72}, {960, 1920, 76} },
    ccs = { {0, 11, 96, 0}, {0, 64, 127, 0}, {1900, 64, 0, 0} } } } },
  { name = "L.H.", parent = 1, items = { { pos = 0, len = 8, notes = { {0, 1920, 64} },
    ccs = { {0, 11, 96, 0}, {0, 64, 127, 0}, {1900, 64, 0, 0} } } } },
}, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    # (the markings' staves, as the layout has them: MOCK.owners)
    owners = '''for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i) if not n then break end if n == "st" then MOCK.ST = v end end
local o = {}
for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {})) do
  if m.kind == "dyn" or m.kind == "pedal" then o[#o + 1] = m.kind .. ":" .. tostring(m.staff) end
end
table.sort(o)
MOCK.owners = table.concat(o, " ")'''
    lua, mock, err = run(HANDS, frames=8, events={5: record, 6: owners})
    ops = to_py(mock.ops) or []
    names = [o["s"] for o in ops if o["op"] == "text" and o["s"] in ("Piano", "R.H.", "L.H.")]
    clefs_drawn = sorted((o["y"], o["s"]) for o in ops if o["op"] == "text" and o["face"] == "Leland" and o["s"] in CLEFS and o["x"] > SCORE_LEFT)
    dyn = [o for o in ops if o["op"] == "text" and o["face"] == "Leland Text" and o["x"] > SCORE_LEFT]
    peds = [o for o in ops if o["op"] == "text" and o["face"] == "Leland" and o["s"] in PEDALS and o["x"] > SCORE_LEFT]
    check("Piano folder: one braced instrument named Piano, R.H. treble over L.H. bass",
          err is None and names == ["Piano"] and [c[1] for c in clefs_drawn] == [CLEF_G, CLEF_F]
          and (to_py(mock.calls).get("triangle") or 0) > 20,
          (err, names, clefs_drawn))
    # (the staves only as far apart as their notes need, markings taking no room: the f under the
    # top staff, wherever that falls; the pedal's mark and release under the bottom one)
    check("...one f (top staff) and one pedal (under the bottom staff)", len(dyn) == 1 and len(peds) == 2
          and dyn[0]["y"] < min(p["y"] for p in peds) and lua.eval("MOCK.owners") == "dyn:1 pedal:2",
          ([d["y"] for d in dyn], [p["y"] for p in peds], lua.eval("MOCK.owners")))

    # 15. splitting a one-track grand staff into a folder with R.H. and L.H. tracks (grand-staff menu:
    # 1-16 key, 17-20 clefs, 21 one staff, 22 split), here a piano that is the last track of a folder
    SPLIT = """
MOCK.setup({
  { name = "Ensemble" },
  { name = "Violins", parent = 1, items = { { pos = 0, len = 8, notes = { {0, 960, 76} } } } },
  { name = "Piano", parent = 1, items = { { pos = 0, len = 8, notes = { {0, 960, 72}, {0, 960, 48}, {960, 1920, 76}, {960, 1920, 43} },
    ccs = { {0, 11, 96, 0}, {0, 64, 127, 0}, {1900, 64, 0, 0} } } } },
}, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    lua, mock, err = run(SPLIT, frames=8, events={5: record})
    bass = [o for o in to_py(mock.ops) or [] if o["op"] == "text" and o["face"] == "Leland" and o["s"] == CLEF_F and o["x"] > SCORE_LEFT]
    y = bass[-1]["y"] + 50 if bass else 300   # the piano's lower staff (its F line)
    lua, mock, err = run(SPLIT, frames=16, events={**at(4, click(100, y, 2, 22)), 12: record})
    tracks = to_py(lua.eval("""(function() local o = {} for _, t in ipairs(MOCK.tracks) do
        local ps = {} for _, it in ipairs(t.items or {}) do for _, n in ipairs(it.notes) do ps[#ps + 1] = n[3] end end
        local p = reaper.GetParentTrack(t)
        o[#o + 1] = { t.name, t.I_FOLDERDEPTH, ps, p and p.name or "", #(((t.items or {})[1] or {}).ccs or {}) } end return o end)()"""))
    shape = [(t[0], t[1], t[3]) for t in tracks]
    check("split: a Piano folder inside the ensemble with R.H. and L.H.",
          err is None and shape == [("Ensemble", 1, ""), ("Violins", 0, "Ensemble"), ("Piano", 1, "Ensemble"),
                                    ("R.H.", 0, "Piano"), ("L.H.", -2, "Piano")], (err, shape, (mock.last_menu or "")[-80:]))
    if len(tracks) == 5:
        check("split: upper notes stay on R.H., the lower ones move to L.H. (CCs copied)",
              sorted(tracks[3][2]) == [72, 76] and sorted(tracks[4][2]) == [43, 48] and tracks[4][4] == 3, tracks[3:])
        send = to_py(lua.eval("(function() local s = (MOCK.tracks[5].sends or {})[1] or {} "
                              "return { (s.dest or {}).name or '', s.I_SRCCHAN or 0, MOCK.tracks[5].B_MAINSEND or 1 } end)()"))
        check("split: L.H. sends its MIDI (only) to R.H., not to the folder", send == ["R.H.", -1, 0], send)
        names = [o["s"] for o in to_py(mock.ops) or [] if o["op"] == "text" and o["s"] in ("Piano", "R.H.", "L.H.")]
        check("split: still shown as one braced Piano", names == ["Piano"], names)
        check("split: one undo step", "Score Editor: split into R.H. and L.H." in (to_py(mock.undo) or []))

    # 17. the old global note-spacing setting is ignored; the Layout menu no longer offers it
    base = ORCH + 'MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.projext["ScoreEditor/note_spacing"] = "1.3"\n'
    events = at(4, click(*LAYOUT, TAB_CAP, 0))
    events[6] = 'for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "st" then MOCK.ST = v end end'
    lua, mock, err = run(base, frames=8, events=events)
    menu = mock.last_menu or ""
    check("Layout menu no longer offers global note spacing",
          "Note spacing" not in menu and "Fit to window" not in menu, menu)
    check("saved global note spacing is ignored; default spacing is always used",
          lua.eval("MOCK.ST.spacing") == 1, lua.eval("MOCK.ST.spacing"))

    # the native view (Windows: reaper_score_view.dll; faked here, MOCK.native_view): in page mode
    # the pages aren't drawn with gfx; the scene, each line's drawing and what goes over the lines
    # are sent; a line again only when it changes; the view moved there is taken on
    LONG = """
local Q = 960
local notes, t = {}, 0
for i = 1, 96 do notes[#notes + 1] = { t, t + Q, 60 + (i * 5) % 12, false }; t = t + Q end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 48, notes = notes } } } }, { 1 })
MOCK.ext["ScoreEditor/page"] = "1"; MOCK.ext["ScoreEditor/no_smooth"] = "1"
"""
    NV = LONG + "MOCK.native_view()\n"
    # what the editor asks of its layout (score/query.lua), asked everywhere: an answer a line
    ASKED = r'''
      local st = MOCK.ST                         -- (the script's state: an event takes it while it runs)
      local Q, lay, out = require("score_query"), st.layout, {}
      local WH = require("score_where")
      local function f(v) return string.format("%.3f", v) end
      local function note(h)
        if not h then return "-" end
        local n, e = h.note, h.ev
        return table.concat({ h.staff, e.tick, e.dur, tostring(e.voice), tostring(e.cross), tostring(n.pitch), tostring(n.pos),
                              tostring(n.sel and true or false), tostring(n.tie_end and true or false), n.id and n.id.index or "x",
                              f(h.x1), f(h.y1), f(h.x2), f(h.y2) }, ",")
      end
      local function mark(m)
        if not m then return "-" end
        return table.concat({ m.kind, tostring(m.staff), tostring(m.tick), tostring(m.label or m.name), f(m.x1), f(m.y1), f(m.x2), f(m.y2) }, ",")
      end
      local function list(l, of) local t = {}; for i, x in ipairs(l) do t[i] = of(x) end; return table.concat(t, ";") end
      local top, bottom = lay.staves[1].top - 4, lay.staves[#lay.staves].top + 8
      for x = 0, lay.width, 1.3 do
        for y = top, bottom, 0.45 do
          local h = WH.note_at(lay, x, y)
          out[#out + 1] = note(h) .. " " .. mark(WH.mark_at(lay, x, y)) .. " " .. tostring(h == WH.note_at(lay, x, y))
        end
      end
      for mi, m in ipairs(lay.measures) do
        out[#out + 1] = list(Q.notes(lay, { box = { x1 = m.x, y1 = top, x2 = m.x + m.w, y2 = bottom } }), note)
        local t1 = lay.mticks[mi].start
        out[#out + 1] = list(Q.notes(lay, { ids = true, starts = true, staff = 1, t1 = t1, t2 = t1 + lay.mticks[mi].len }), note)
        out[#out + 1] = f(Q.x_at(lay, t1 + 300)) .. " " .. f(Q.tick_at(lay, m.x + 1)) .. " " .. Q.clef_at(lay, 1, t1)
      end
      out[#out + 1] = list(Q.marks(lay, {}), mark)
      out[#out + 1] = list(Q.marks(lay, { kinds = { dyn = true, slur = true }, s1 = 1, s2 = 1, t1 = 0, t2 = 20000 }), mark)
      local all = Q.notes(lay, { ids = true })
      for k = 1, #all, 7 do out[#out + 1] = list(Q.pieces(lay, all[k].note.id), note) end
      -- the selection shown again in place: some notes of the first take
      local ED = require("score.editor")
      ED.act({ act = "click_note", i = all[3].i, how = "only", shown = true })
      ED.act({ act = "click_note", i = all[4].i, how = "add", shown = true })
      out[#out + 1] = list(Q.notes(lay, { ids = true }), note)
      return table.concat(out, "\n")
    '''
    def seq(v):                                            # (a Lua list, as Python's)
        v = to_py(v) or []
        return [v[k] for k in sorted(v)] if isinstance(v, dict) else list(v)
    def nv_state(lua):
        n_lines = lua.eval("(function() local n = 0 for _ in pairs(MOCK.nv.lines) do n = n + 1 end return n end)()")
        scene = str(lua.eval("MOCK.nv.scene") or "")
        placed = [l.split() for l in scene.split("\n") if l.startswith("I ")]
        return n_lines, scene, placed
    lua, mock, err = run(NV, frames=16, events={4: "MOCK.cursor = 6.2", 12: record})
    ops = to_py(mock.ops) or []
    n_lines, scene, placed = nv_state(lua)
    rect = seq(lua.eval("MOCK.nv.rect"))
    check("native view: attached to the editor's window, over the score area",
          err is None and len(rect) == 4 and rect[0] >= 0 and rect[1] > 0 and rect[0] + rect[2] == 1100 and rect[1] + rect[3] == lua.eval("gfx.h"),
          (err, rect))
    lua0, mock0, _ = run(LONG, frames=16, events={12: record})
    plain_lines = line_origins_fe(to_py(mock0.ops) or [])
    music = [o for o in ops if o["op"] == "text" and o.get("face") == "Leland" and o.get("dest", -1) == -1
             and rect and o["x"] >= rect[0] and o["y"] >= rect[1] and not o.get("nv")]   # (the palette's are its own)
    lines_copied = [o for o in ops if o["op"] == "blit" and 900 <= o["src"] <= 999]
    # (no gfx pages to compare with: the view's from the start)
    plain_lines = {k: None for k in range(len([l for l in scene.split("\n") if l.startswith("I ")]))}
    check("...the pages not drawn with gfx (no line images, no music on the window)",
          not music and not lines_copied and len(plain_lines) >= 2, (len(music), len(lines_copied), len(plain_lines)))
    head = scene.split("\n", 1)[0].split()
    ids = [int(pl[4]) for pl in placed]
    check("...the scene: the pages (A4, in mm), every line placed on its page, its drawing sent",
          head[:4] == ["G", "1", "210.0000", "297.0000"] and len(placed) >= len(plain_lines) >= 2
          and len(set(ids)) == len(ids) and n_lines >= len(ids)
          and all(lua.eval(f"MOCK.nv.lines[{i}] ~= nil") for i in ids)
          and [float(pl[3]) for pl in placed] == sorted(float(pl[3]) for pl in placed), (head[:4], len(placed), len(plain_lines), n_lines))
    first = str(lua.eval(f"MOCK.nv.lines[{ids[0]}]") if ids else "")
    space = float(head[6]) if len(head) > 6 else 0
    ems = [float(l.split()[2]) for l in first.split("\n")
           if l.startswith("E Leland ") and not any(s in METRO_CHARS for s in decode_hex_text(l))]
    check("...a line's drawing: the staff, kept to its line (mm from its corner), the music glyphs at the font's "
          "own size on their baselines (4 spaces to the em: not the size measured for pixels, its hinting)",
          "\nR " in "\n" + first and "\nK " in "\n" + first and "\nT Leland " not in "\n" + first and ems
          and all(abs(e - 4 * space) < 0.002 for e in ems)
          and all(0 <= float(l.split()[5]) < 200 for l in first.split("\n") if l[:2] in ("T ", "E ")), (space, sorted(set(ems))[:4]))
    overlay = str(lua.eval("MOCK.nv.overlay") or "")
    check("...what goes over the lines: the edit cursor on its page (grey), then the window's drawing (W)",
          overlay.startswith("P 1\n") and "C 0.500 0.500 0.500 0.800\nR " in overlay and "\nW\n" in overlay, overlay[:120])

    lua, mock, err = run(NV, frames=24, events={10: "MOCK.n10 = MOCK.nv.calls.SetLine",
                                                14: "MOCK.n14 = MOCK.nv.calls.SetLine; MOCK.sc14 = MOCK.nv.scene; MOCK.tracks[1].items[1].notes[2][4] = true; MOCK.state_count = MOCK.state_count + 1",
                                                20: "MOCK.n20 = MOCK.nv.calls.SetLine"})
    n10, n14, n20 = (lua.eval(f"MOCK.n{k}") for k in (10, 14, 20))
    _, scene2, placed2 = nv_state(lua)
    placed = [l.split() for l in str(lua.eval("MOCK.sc14") or "").split("\n") if l.startswith("I ")]   # (before the selection)
    sent = seq(lua.eval("MOCK.nv.sent"))
    check("...a line sent once: frames with nothing new send none; a note selected: only its line again",
          err is None and bool(placed) and n10 and n10 == n14 and n20 == n14 + 1 and bool(placed2)
          and int(placed2[0][4]) == sent[-1] and [pl[4] for pl in placed2[1:]] == [pl[4] for pl in placed[1:]],
          (err, n10, n14, n20, [pl[4] for pl in placed2], sent[-3:]))

    lua, mock, err = run(NV, frames=30, events={10: "MOCK.n10 = MOCK.nv.calls.SetLine; MOCK.sc10 = MOCK.nv.scene",
                                                14: "MOCK.tracks[1].items[1].notes[95][4] = true; MOCK.state_count = MOCK.state_count + 1",
                                                22: "MOCK.n22 = MOCK.nv.calls.SetLine; MOCK.c22 = MOCK.nv.calls.SetScene or 0",
                                                28: "MOCK.c28 = MOCK.nv.calls.SetScene or 0"})
    before = [l.split() for l in str(lua.eval("MOCK.sc10") or "").split("\n") if l.startswith("I ")]
    _, _, after = nv_state(lua)
    sent = seq(lua.eval("MOCK.nv.sent"))
    check("...a note selected on a line out of view: that line keyed after the frame's drawing and sent, the "
          "others kept; then nothing more to do (no scene sent again)",
          err is None and len(before) >= 4 and len(after) == len(before)
          and lua.eval("MOCK.n22") == lua.eval("MOCK.n10") + 1 and int(after[-1][4]) == sent[-1] != int(before[-1][4])
          and [pl[4] for pl in after[:-1]] == [pl[4] for pl in before[:-1]] and lua.eval("MOCK.c28") == lua.eval("MOCK.c22"),
          (err, len(before), lua.eval("MOCK.n10"), lua.eval("MOCK.n22"), [pl[4] for pl in before], [pl[4] for pl in after]))

    lua, mock, err = run(NV, frames=16, events={4: "MOCK.cursor = 6.2", 8: "MOCK.o8 = MOCK.nv.overlay",
                                                9: "MOCK.nv_move(40, 30)", 11: "MOCK.o11 = MOCK.nv.overlay",
                                                12: "MOCK.nv_move(40, 30, 11)", 14: "MOCK.o14 = MOCK.nv.overlay"})
    view = seq(lua.eval("MOCK.nv.view"))
    cur = lambda o: [l for l in str(o or "").split("\n") if l.startswith("R ")][:1]
    o8, o11, o14 = lua.eval("MOCK.o8"), lua.eval("MOCK.o11"), lua.eval("MOCK.o14")
    check("...the view moved there (scroll, zoom) taken on, not sent back; the zoom kept",
          err is None and view == [40, 30, 11] and lua.eval('MOCK.ext["ScoreEditor/space"]') == "11.0",
          (err, view, lua.eval('MOCK.ext["ScoreEditor/space"]')))
    check("...what goes over the lines placed on the page: a scroll leaves it where it is there, a zoom redraws it",
          cur(o8) and cur(o8) == cur(o11) and cur(o14) != cur(o8), (cur(o8), cur(o11), cur(o14)))
    lua, mock, err = run(NV, frames=14, events={4: "MOCK.v4 = MOCK.nv.view[1] .. ',' .. MOCK.nv.view[2]",
                                                6: "gfx.mouse_x, gfx.mouse_y = 500, 364; gfx.mouse_cap = 64",
                                                8: "gfx.mouse_x, gfx.mouse_y = 420, 264", 10: "gfx.mouse_cap = 0",
                                                12: "MOCK.v12 = MOCK.nv.view[1] .. ',' .. MOCK.nv.view[2]"})
    v4, v12 = ([float(v) for v in str(lua.eval(f"MOCK.v{k}") or "0,0").split(",")] for k in (4, 12))
    check("...a middle drag over it: the view pans itself, by the drag (the script doesn't move it more)",
          err is None and v12 == [v4[0] + 80, v4[1] + 100], (err, v4, v12))
    # a rubber band over the native view: drawn once over it, in the window's pixels, not on each line (cut to the line, moved with a line's folded bands: off the mouse)
    lua, mock, err = run(NV, frames=14, events={6: "gfx.mouse_x, gfx.mouse_y = 700, 464; gfx.mouse_cap = 1",
                                                7: "gfx.mouse_x, gfx.mouse_y = 740, 489", 8: "gfx.mouse_x, gfx.mouse_y = 780, 514",
                                                9: "gfx.mouse_x, gfx.mouse_y = 820, 539",
                                                11: "MOCK.ov11 = MOCK.nv.overlay",
                                                12: "gfx.mouse_cap = 0"})
    ov = str(lua.eval("MOCK.ov11") or "")
    pages_part, _, view_part = ov.partition("\nW\n")
    box = "R 700.000 464.000 120.000 75.000"
    check("a rubber band over the native view: drawn once over it at the mouse (its own pixels), not on the lines",
          err is None and box in view_part and "120.000 75.000" not in pages_part and " 23.333 14.583" not in pages_part,
          (err, box, [l for l in view_part.split("\n") if l.startswith("R ")][:3]))

    # following playback waits while the view is dragged over the native view (the view takes those
    # buttons: it says so, ScoreView_Panning); let go, the play position brought into view
    view_of = "MOCK.nv.view[1] .. ',' .. MOCK.nv.view[2]"
    lua, mock, err = run(NV, frames=26, events={4: "MOCK.playing = true; MOCK.play_pos = 2",
                                                8: "MOCK.nv.panning = true; MOCK.v8 = " + view_of,
                                                9: "MOCK.play_pos = 80",
                                                16: "MOCK.v16 = " + view_of + "; MOCK.nv.panning = false",
                                                22: "MOCK.v22 = " + view_of + "; MOCK.playing = false"})
    v8, v16, v22 = lua.eval("MOCK.v8"), lua.eval("MOCK.v16"), lua.eval("MOCK.v22")
    check("following playback waits while the native view is dragged, and brings the play position into view once let go",
          err is None and v8 == v16 and v22 != v16, (err, v8, v16, v22))

    # always on where the extension is: no View menu item for it, and the old setting that turned it off
    # (ScoreEditor/native = 0) left alone
    nv_view = toolbar_xy("View", NV)                        # (with the native view: the ribbon, where the core has it)
    _, vmock, verr = run(NV, frames=10, events=at(4, click(*nv_view, TAB_CAP, 0)))
    toolbar_xy("View")
    lua, mock, err = run(NV + 'MOCK.ext["ScoreEditor/native"] = "0"', frames=12, events={8: record})
    check("...always on: no View menu item for it, the old ScoreEditor/native = 0 leaves it on (attached, no pages drawn with gfx)",
          verr is None and err is None and vmock.last_menu and "drawn on the GPU" not in vmock.last_menu
          and (lua.eval("MOCK.nv.calls.Attach") or 0) >= 1 and seq(lua.eval("MOCK.nv.rect"))[2:] != [0, 0] and not line_origins_fe(to_py(mock.ops) or []),
          (verr, err, lua.eval("MOCK.nv.calls.Attach"), seq(lua.eval("MOCK.nv.rect")), (vmock.last_menu or "")[:60]))
    lua, mock, err = run(NV.replace('MOCK.ext["ScoreEditor/page"] = "1"', 'MOCK.ext["ScoreEditor/page"] = "0"'), frames=12, events={8: record})
    lua, mock, err = run(NV, frames=14, events={4: "MOCK.nv_window = false", 12: record})
    check("...its window not found: "
          + "looked for again a second later (not every frame)",
          err is None and lua.eval("MOCK.nv.calls.Attach") <= 6, (err, lua.eval("MOCK.nv.calls.Attach")))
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
    # a line's start (clefs, key: drawn over the paper hiding the score before its bars) ends where
    # that paper does, at every staff size: its staff lines meet the bars' (B30: the start was placed
    # from the names' column, rounded down, the paper's end rounded on its own: up to a unit apart)
    WINDS = """
local Q = 960
local function part(base)
  local notes = {}
  for i = 0, 95 do notes[#notes + 1] = { i * Q, (i + 1) * Q, base + ({0, 2, 4, 5, 7, 9, 10, 12})[i % 8 + 1], false } end
  return notes
end
local tr = {}
for i, n in ipairs({ "Flute 1", "Oboe 1", "Clarinet 1", "Bassoon 1" }) do
  tr[#tr + 1] = { name = n, items = { { pos = 0, len = 48, notes = part(({ 77, 72, 65, 53 })[i]), ccs = {} } } }
end
MOCK.setup(tr, {})
MOCK.ext["ScoreEditor/page"] = "1"
MOCK.native_view()
"""
    def start_gap(text):                              # the paper's end less where the start's staff lines end
        paper, ends, white = None, [], False
        for l in text.split("\n"):
            p_ = l.split()
            if p_ and p_[0] == "C":
                white = p_[1:4] == ["1.000", "1.000", "1.000"]
            elif p_ and p_[0] == "R":
                x, y, w, h = map(float, p_[1:5])
                if white and x == 0 and h > 5:
                    paper = x + w
                elif paper is not None and h < 0.3 and x > 0 and x + w < paper + 3:
                    ends.append(x + w)
        return paper - min(ends) if paper is not None and ends else None
    found = []
    for mm in ("3.5", "4.1", "5", "6.3"):
        lua, mock, err = run(WINDS + f'MOCK.ext["ScoreEditor/staff_mm"] = "{mm}"\n', frames=10)
        scene = str(lua.eval("MOCK.nv.scene") or "")
        for lid in [int(l.split()[4]) for l in scene.split("\n") if l.startswith("I ")][1:5]:
            g = start_gap(str(lua.eval(f"MOCK.nv.lines[{lid}]") or ""))
            if g is not None:
                found.append((mm, lid, round(g, 3)))
    check("a line's start ends where the paper before its bars does, its staff lines meeting theirs (B30), at each staff size",
          len(found) >= 8 and all(abs(g) < 0.002 for _, _, g in found), [f for f in found if abs(f[2]) >= 0.002] or len(found))

    # the native core (in the view's DLL, when it's built): page mode on
    # the view built and drawn by it, through edits, the same as with Lua
    from luaenv import DLL
    if DLL.exists():
        edits = {4: "MOCK.tracks[1].items[1].notes[2][4] = true; MOCK.state_count = MOCK.state_count + 1",
                 8: "MOCK.tracks[1].items[1].notes[30][3] = 79; MOCK.state_count = MOCK.state_count + 1",
                 12: 'MOCK.projext["ScoreEditor/breaks"] = "3:line"; MOCK.state_count = MOCK.state_count + 1',
                 16: "MOCK.tracks[1].items[1].notes[2][4] = false; MOCK.state_count = MOCK.state_count + 1",
                 20: 'for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                     'if n == "st" then MOCK.ST = v end end'}
        def shown(core):                                   # (what the view shows: its scene, its lines' drawing)
            was = os.environ.get("SCORE_CORE")
            os.environ["SCORE_CORE"] = "1" if core else "0"
            try:
                lua, _, err = run(NV + 'MOCK.projext["ScoreEditor/credit_title"] = "Symphony No. 1"', frames=22, events=edits)
            finally:
                os.environ["SCORE_CORE"] = was or ""
            scene = str(lua.eval("MOCK.nv.scene") or "")
            placed = [l.split() for l in scene.split("\n") if l.startswith("I ")]
            lines = [str(lua.eval(f"MOCK.nv.lines[{pl[4]}]") or "") for pl in placed]
            return (err, scene.split("\nI ")[0], [pl[1:4] for pl in placed], lines, lua.eval("MOCK.nv.calls.SetLine"),
                    str(lua.execute(ASKED)).split("\n"))
        e1, decor1, places1, lines1, _, asked1 = shown(False)
        e2, decor2, places2, lines2, calls, asked2 = shown(True)
        check("...with the native core: the pages, their lines' places and drawing the same as with Lua, through "
              "edits (a note selected, one moved, a line break, the note let go)",
              e1 is None and e2 is None and bool(calls) and decor1 == decor2 and places1 == places2 and lines1 == lines2,
              (e1, e2, calls, decor1 == decor2, places1 == places2, sum(a != b for a, b in zip(lines1, lines2)), len(lines1), len(lines2)))
        diff = [(a, b) for a, b in zip(asked1, asked2) if a != b]
        check("...the same answers to what the editor asks (score/query.lua): the note and marking at each point, "
              "boxes, passages, a note's pieces, the selection (shown again in place too)",
              len(asked1) > 1000 and len(asked1) == len(asked2) and not diff, (len(asked1), len(asked2), diff[:3]))
        # a tempo on a dotted-note beat (F52): bar 2 at 90 quarters, its beat a dotted quarter, drawn
        # "q. = 60" by the core as by Lua
        BEAT = NV + 'require("score_acts")(MOCK.tracks, "tempo", { m = 1, typed = { "q.", "60" } })\n'
        def beat_lines(core):
            was = os.environ.get("SCORE_CORE")
            os.environ["SCORE_CORE"] = "1" if core else "0"
            try:
                lua, _, err = run(BEAT, frames=10)
            finally:
                os.environ["SCORE_CORE"] = was or ""
            placed = [l.split() for l in str(lua.eval("MOCK.nv.scene") or "").split("\n") if l.startswith("I ")]
            return err, [str(lua.eval(f"MOCK.nv.lines[{pl[4]}]") or "") for pl in placed[:2]]
        b1, b2 = beat_lines(False), beat_lines(True)
        def metro(lines):
            glyphs, text = [], []
            for l in lines[0].split("\n"):
                if l.startswith("E Leland "):
                    for s in decode_hex_text(l):
                        if s in METRO_MARKS:
                            glyphs.append(s)
                elif l.startswith("T Arial "):
                    s = decode_hex_text(l)
                    if s.startswith("="):
                        text.append(s)
            return " ".join(glyphs), " ".join(text)
        check("...a tempo on a dotted-note beat drawn by the core as by Lua (q. = 60) (F52)",
              b1[0] is None and b2[0] is None and b1[1] == b2[1] and METRO_MARKS <= set(metro(b1[1])[0].split())
              and "= 60" in metro(b1[1])[1],
              (b1[0], b2[0], b1[1] == b2[1], metro(b1[1]), metro(b2[1])))
        # an 8va line over bars 2-3 (F29): the notes written an octave lower and the line drawn by the
        # core as by Lua
        OTT = NV + 'MOCK.tracks[1].ext = MOCK.tracks[1].ext or {}; MOCK.tracks[1].ext["P_EXT:ScoreEditor.ottava"] = "4:12:1;"\n'
        def ott_lines(core):
            was = os.environ.get("SCORE_CORE")
            os.environ["SCORE_CORE"] = "1" if core else "0"
            try:
                lua, _, err = run(OTT, frames=10)
            finally:
                os.environ["SCORE_CORE"] = was or ""
            placed = [l.split() for l in str(lua.eval("MOCK.nv.scene") or "").split("\n") if l.startswith("I ")]
            return err, [str(lua.eval(f"MOCK.nv.lines[{pl[4]}]") or "") for pl in placed[:2]]
        o1, o2 = ott_lines(False), ott_lines(True)
        has8 = lambda lines: any(l.startswith("T ") and l.split()[-1] == "387661" for l in lines[0].split("\n"))
        check("...an 8va line drawn by the core as by Lua (the notes under it an octave lower) (F29)",
              o1[0] is None and o2[0] is None and o1[1] == o2[1] and has8(o1[1]),
              (o1[0], o2[0], o1[1] == o2[1], sum(a != b for a, b in zip(o1[1][0].split("\n"), o2[1][0].split("\n"))), has8(o1[1])))
        # lyrics (F27): syllables under their notes, a hyphen, an extender, the dynamics' row under
        # them: drawn by the core as by Lua
        LYR = NV + ('MOCK.tracks[1].ext = MOCK.tracks[1].ext or {}; '
                    'MOCK.tracks[1].ext["P_EXT:ScoreEditor.lyrics"] = "0\\t-\\tHel\\n1\\t\\tlo\\n2\\t_\\tworld\\n5\\t\\tend\\n"\n')
        def lyr_lines(core):
            was = os.environ.get("SCORE_CORE")
            os.environ["SCORE_CORE"] = "1" if core else "0"
            try:
                lua, _, err = run(LYR, frames=10)
            finally:
                os.environ["SCORE_CORE"] = was or ""
            placed = [l.split() for l in str(lua.eval("MOCK.nv.scene") or "").split("\n") if l.startswith("I ")]
            return err, [str(lua.eval(f"MOCK.nv.lines[{pl[4]}]") or "") for pl in placed[:2]]
        l1, l2 = lyr_lines(False), lyr_lines(True)
        words = lambda lines: [bytes.fromhex(l.split()[-1]).decode("utf-8") for l in lines[0].split("\n")
                               if l.startswith("T ") and l.split()[-1] in ("48656c", "6c6f", "776f726c64")]
        # a line hiding a section's first staff: its start, barlines and bracket the shown staves', the
        # core as Lua
        def hid_lines(core):
            was = os.environ.get("SCORE_CORE")
            os.environ["SCORE_CORE"] = "1" if core else "0"
            try:
                lua, _, err = run(STR + "MOCK.native_view()\n", frames=10)
            finally:
                os.environ["SCORE_CORE"] = was or ""
            placed = [l.split() for l in str(lua.eval("MOCK.nv.scene") or "").split("\n") if l.startswith("I ")]
            return err, [str(lua.eval(f"MOCK.nv.lines[{pl[4]}]") or "") for pl in placed]
        h1, h2 = hid_lines(False), hid_lines(True)
        # ...the staves a line hides given to the editor by the core as by Lua: the bar menu's Show
        # a hidden staff offers the violin on that line (F62)
        def hidden_offer(core):
            was = os.environ.get("SCORE_CORE")
            os.environ["SCORE_CORE"] = "1" if core else "0"
            try:
                lua, _, err = run(STR + "MOCK.native_view()\n", frames=10, events={8: (
                    'for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                    'if n == "PV" then MOCK.PV = v end end')})
            finally:
                os.environ["SCORE_CORE"] = was or ""
            lua.execute("MOCK.menu_choice = 0; MOCK.PV.act('bar_menu', { m = 4, staff = 1, x = 0 })")
            offered = re.findall(r">Show a hidden staff \(this line\)((?:\|[^<|]*)*\|<[^|]*)", lua.eval("MOCK.last_menu") or "")
            return err, offered
        o2 = hidden_offer(True)                               # (the core's alone: docs/HOSTS.md phase 6 step 23)
        check("...the staves a line hides known to the editor from the core (Show a hidden staff offers the violin)",
              o2 == (None, ["|<Violin"]), o2)
        check("...a line hiding a section's first staff drawn by the core as by Lua",
              h1[0] is None and h2[0] is None and len(h1[1]) >= 2 and h1[1] == h2[1],
              (h1[0], h2[0], len(h1[1]), [sum(a != b for a, b in zip(x.split("\n"), y.split("\n"))) for x, y in zip(h1[1], h2[1])]))
        # room by hand above staves on the first line only (F58, page mode): the viola's more, the
        # cello's less (and the violin hidden on a later line), the core as Lua
        def gap_lines(core, gaps):
            was = os.environ.get("SCORE_CORE")
            os.environ["SCORE_CORE"] = "1" if core else "0"
            try:
                lua, _, err = run(STR + f'MOCK.projext["ScoreEditor/line_gaps"] = "{gaps}"\nMOCK.native_view()\n', frames=10)
            finally:
                os.environ["SCORE_CORE"] = was or ""
            placed = [l.split() for l in str(lua.eval("MOCK.nv.scene") or "").split("\n") if l.startswith("I ")]
            return err, [str(lua.eval(f"MOCK.nv.lines[{pl[4]}]") or "") for pl in placed], [pl[1:4] for pl in placed]
        GAPS = "0:line=2;0:{guid-3}:0=3;0:{guid-4}:0=-2;"
        g1, g2, g0 = gap_lines(False, GAPS), gap_lines(True, GAPS), gap_lines(False, "")
        check("...room by hand above staves on one line drawn by the core as by Lua, that line only changed (F58)",
              g1[0] is None and g2[0] is None and len(g1[1]) >= 2 and g1[1] == g2[1] and g1[2] == g2[2]
              and g1[1][0] != g0[1][0] and g1[1][1:] == g0[1][1:] and g1[2] != g0[2],
              (g1[0], g2[0], len(g1[1]), g1[1] == g2[1], g1[2] == g2[2], g1[1][0] != g0[1][0], g1[1][1:] == g0[1][1:]))
        # a piano's lower staff given room on line 1 (F58): the line drawn whole, cut only to its own
        # rect (one clip: the score's staff lines run its length), not at the staves' bands (what
        # comes close shows), each staff's prims with it; a beam across the
        # staves kept with the upper staff, whole, the stems of the notes crossed onto the lower
        # staff stretched from it to them; less room: the upper staff's low notes all still drawn.
        # The core as Lua
        PIANO = """
local Q = 960
local rh, lh = {}, {}
for b = 0, 23 do
  for k = 0, 3 do rh[#rh + 1] = { b * 4 * Q + k * 240, b * 4 * Q + (k + 1) * 240, ({ 72, 50, 53, 76 })[k + 1], false } end
  rh[#rh + 1] = { b * 4 * Q + Q, b * 4 * Q + 4 * Q, 55, false }
  lh[#lh + 1] = { b * 4 * Q + Q, b * 4 * Q + 4 * Q, 48, false }
end
MOCK.setup({
  { name = "Piano" },
  { name = "R.H.", parent = 1, items = { { pos = 0, len = 96, notes = rh, ccs = {} } } },
  { name = "L.H.", parent = 1, items = { { pos = 0, len = 96, notes = lh, ccs = {} } } },
}, {})
MOCK.tracks[2].items[1].take.ext = { ["P_EXT:ScoreEditor.cross"] = "240:1 480:1" }
MOCK.ext["ScoreEditor/page"] = "1"; MOCK.ext["ScoreEditor/no_smooth"] = "1"
MOCK.native_view()
"""
        def piano_line(core, gaps):
            was = os.environ.get("SCORE_CORE")
            os.environ["SCORE_CORE"] = "1" if core else "0"
            try:
                lua, _, err = run(PIANO + f'MOCK.projext["ScoreEditor/line_gaps"] = "{gaps}"\n', frames=10)
            finally:
                os.environ["SCORE_CORE"] = was or ""
            placed = [l.split() for l in str(lua.eval("MOCK.nv.scene") or "").split("\n") if l.startswith("I ")]
            return err, str(lua.eval(f"MOCK.nv.lines[{placed[0][4]}]") or "") if placed else ""
        def group1(line):                                  # (bar 1's beam group: its heads, stems, beams)
            ops = [l.split() for l in line.split("\n") if len(l.split()) >= 5]
            heads = sorted((float(o[5]), float(o[6])) for o in ops if o[:2] == ["E", "Leland"] and o[-1] == NOTEHEAD_BLACK_HEX
                           and 26 < float(o[5]) < 38)
            stems = sorted((float(o[1]), float(o[2]), float(o[2]) + float(o[4])) for o in ops if o[0] == "R"   # (a stem: 0.12
                           and abs(float(o[3]) - 0.12 * 1.764) < 0.01 and float(o[4]) > 1 and 26 < float(o[1]) < 38)   #  spaces, as recorded)
            rect_beams = [(float(o[2]), float(o[4])) for o in ops if o[0] == "R" and float(o[3]) > 8 and 0.5 < float(o[4]) < 1.2
                          and 26 < float(o[1]) < 28]
            poly_beams = []
            for o in ops:
                if o[0] == "G" and len(o) >= 10:
                    pts = [float(v) for v in o[2:]]
                    xs, ys = pts[0::2], pts[1::2]
                    if min(xs) < 28 and max(xs) > 37 and 0.5 < max(ys) - min(ys) < 8:
                        poly_beams.append((min(ys), max(ys) - min(ys)))
            beams = sorted(rect_beams or poly_beams)
            return heads, stems, beams
        e0, flat = piano_line(False, "")
        e1, roomy = piano_line(False, "0:{guid-3}:0=4;")
        e2, roomy_core = piano_line(True, "0:{guid-3}:0=4;")
        e3, tight = piano_line(False, "0:{guid-3}:0=-3;")
        e4, tight_core = piano_line(True, "0:{guid-3}:0=-3;")
        (h0, s0, b0), (h1, s1, b1) = group1(flat), group1(roomy)
        sp4 = 4 * 1.764
        crossed = [k for k in range(len(h0)) if h1[k][1] - h0[k][1] > 1]
        stems_ok = all(any(b1[0][0] < st[1] < b1[0][0] + b1[0][1] and abs(st[2] - h1[k][1]) < 1.0 for st in s1) for k in crossed)   # (inside the beam: not on its edge)
        heads = lambda line: sum(1 for l in line.split("\n") if l.startswith("E Leland") and l.split()[-1] in (NOTEHEAD_BLACK_HEX, NOTEHEAD_HALF_HEX))
        clips = lambda line: sum(1 for l in line.split("\n") if l.startswith("K "))
        def frac(line, beams):                             # (the beams' middle between the two staves, 0 to 1)
            ys = sorted({float(l.split()[2]) for l in line.split("\n") if l.startswith("R ") and float(l.split()[3]) > 100})
            if len(ys) < 6 or not beams: return None
            return ((beams[0][0] + beams[-1][0] + beams[-1][1]) / 2 - ys[4]) / (ys[5] - ys[4])
        f0, f1 = frac(flat, b0), frac(roomy, b1)
        check("...a piano's lower staff given room on one line: drawn whole (cut to its rect only), the notes crossed onto it "
              "moved with it, the beam across the staves kept in its place in the room between them (as far down it as "
              "before), whole, every stem into it; less room: every note still drawn; the core as Lua",
              not any((e0, e1, e2, e3, e4)) and clips(roomy) == 1 and clips(tight) == 1 and len(crossed) == 2
              and all(abs(h1[k][1] - h0[k][1] - sp4) < 0.1 for k in crossed)   # (to the grid: within a unit)
              and f0 is not None and f1 is not None and abs(f0 - f1) < 0.02 and len(b1) == len(b0) and stems_ok
              and heads(tight) == heads(flat) and roomy == roomy_core and tight == tight_core,
              (crossed, [(h0[k], h1[k]) for k in crossed], b0, b1, f0, f1, s1, heads(tight), heads(flat),
               roomy == roomy_core, tight == tight_core))
        # a strings section, its first staff given 6 spaces' more room on line 1, the cello 10: the edit cursor one line
        # across it as drawn (not one a band, broken where the room was added); every staff line of
        # the same weight (the viola's last and the cello's first too); the bracket's horns their
        # shape (moved whole with their staves, not stretched across the room). The core as Lua
        SEC = """
local Q = 960
local function part(base, from, to)
  local notes = {}
  for i = from, to do notes[#notes + 1] = { i * Q, (i + 1) * Q, base + (i * 2) % 7, false } end
  return notes
end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 24, notes = part(76, 0, 47) } } },
             { name = "Strings", items = {} },
             { name = "Violin I", parent = 2, items = { { pos = 0, len = 24, notes = part(74, 0, 47) } } },
             { name = "Violin II", parent = 2, items = { { pos = 0, len = 24, notes = part(67, 0, 47) } } },
             { name = "Viola", parent = 2, items = { { pos = 0, len = 24, notes = part(62, 0, 47) } } },
             { name = "Cello", parent = 2, items = { { pos = 0, len = 24, notes = part(48, 0, 47) } } } }, {})
MOCK.ext["ScoreEditor/page"] = "1"; MOCK.ext["ScoreEditor/no_smooth"] = "1"
MOCK.cursor = 1.0
MOCK.native_view(); gfx.h = 1300
"""
        def sec_line(core, gaps):
            was = os.environ.get("SCORE_CORE")
            os.environ["SCORE_CORE"] = "1" if core else "0"
            try:
                lua, _, err = run(SEC + f'MOCK.projext["ScoreEditor/line_gaps"] = "{gaps}"\n', frames=10)
            finally:
                os.environ["SCORE_CORE"] = was or ""
            placed = [l.split() for l in str(lua.eval("MOCK.nv.scene") or "").split("\n") if l.startswith("I ")]
            line = str(lua.eval(f"MOCK.nv.lines[{placed[0][4]}]") or "") if placed else ""
            over = str(lua.eval("MOCK.nv.overlay") or "").split("\nP ")[0]
            return err, line, over
        def cursor_rects(over):                            # (after the edit cursor's grey)
            out, on = [], False
            for l in over.split("\n"):
                f = l.split()
                if f[:1] == ["C"]:
                    on = f[1:5] == ["0.500", "0.500", "0.500", "0.800"]
                elif f[:1] == ["R"] and on:
                    out.append(float(f[4]))
            return out
        def staff_weights(line):
            return sorted({l.split()[4] for l in line.split("\n") if l.startswith("R ") and float(l.split()[3]) > 100})
        def horns(line):                                   # (the small filled strips left of the staves: their shape)
            out = []
            for l in line.split("\n"):
                f = l.split()
                if f[:1] == ["G"]:
                    q = [float(v) for v in f[2:]]
                    ys = q[1::2]
                    if max(ys) - min(ys) < 5 and min(q[0::2]) < 25:
                        out.append(tuple(round(v - (q[1] if k % 2 else q[0]), 2) for k, v in enumerate(q)))
            return sorted(out)
        # ...a dynamic of the viola's selected on that line: its box drawn once, whole, moved with its
        # staff (not band by band: cut where the staves' bands meet)
        def sel_box(gaps):
            lua, _, err = run(SEC.replace('MOCK.cursor = 1.0', 'MOCK.cursor = 1.0; MOCK.tracks[5].items[1].ccs = { {0, 11, 96, 0} }')
                              + f'MOCK.projext["ScoreEditor/line_gaps"] = "{gaps}"\n', frames=12, events={
                6: 'for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                   'if n == "st" then MOCK.ST = v end end',
                7: 'for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, { kinds = { dyn = true } })) do '
                   'MOCK.ST.sel_mark = MOCK.ST.sel_mark or m end'})
            over = str(lua.eval("MOCK.nv.overlay") or "").split("\nP ")[0].split("\n")
            fills = [over[k + 1] for k, l in enumerate(over[:-1]) if l.startswith("C ") and l.split()[4] == "0.180"]
            return err, fills
        sb0, sb1 = sel_box(""), sel_box("0:{guid-3}:0=6;0:{guid-6}:0=10;")
        check("...a dynamic selected on a line given room: its box drawn once, whole (not cut where the staves' bands meet)",
              sb0[0] is None and sb1[0] is None and len(sb0[1]) == 1 and len(sb1[1]) == 1
              and sb0[1][0].split()[4] == sb1[1][0].split()[4], (sb0, sb1))
        se0, sflat, sover0 = sec_line(False, "")
        se1, sroomy, sover1 = sec_line(False, "0:{guid-3}:0=6;0:{guid-6}:0=10;")
        se2, sroomy_core, sover2 = sec_line(True, "0:{guid-3}:0=6;0:{guid-6}:0=10;")
        same_shape = lambda a, b: len(a) == len(b) and all(len(x) == len(y) and max(abs(u - v) for u, v in zip(x, y)) < 0.02
                                                           for x, y in zip(a, b))   # (to the output's rounding)
        c0, c1 = cursor_rects(sover0), cursor_rects(sover1)
        check("...a staff given room on a line: the edit cursor one line across it as drawn (not broken where the room "
              "is), every staff line of one weight, the bracket's horns their shape; the core as Lua",
              not any((se0, se1, se2)) and len(c1) == 1 and len(c0) == 1 and c1[0] > c0[0] + 9 * 1.75
              and len(staff_weights(sroomy)) == 1 and staff_weights(sroomy) == staff_weights(sflat)
              and len(horns(sflat)) >= 2 and same_shape(horns(sroomy), horns(sflat)) and sroomy == sroomy_core,
              (c0, c1, staff_weights(sflat), staff_weights(sroomy), len(horns(sflat)), same_shape(horns(sroomy), horns(sflat)),
               sroomy == sroomy_core))
        # markings moved up or down by hand (F59): the f, a staccato and technique text, drawn moved by
        # the core as by Lua
        LIFT = NV + ('MOCK.tracks[1].items[1].ccs = { {0, 11, 96, 0}, {959, 15, 3, 0} }; '
                     'MOCK.tracks[1].ext = MOCK.tracks[1].ext or {}; '
                     'MOCK.tracks[1].ext["P_EXT:ScoreEditor.marks_dy"] = "OFFS"\n')
        def lift_lines(core, offs):
            was = os.environ.get("SCORE_CORE")
            os.environ["SCORE_CORE"] = "1" if core else "0"
            try:
                lua, _, err = run(LIFT.replace('"OFFS"', '"' + offs + '"'), frames=10)
            finally:
                os.environ["SCORE_CORE"] = was or ""
            placed = [l.split() for l in str(lua.eval("MOCK.nv.scene") or "").split("\n") if l.startswith("I ")]
            return err, str(lua.eval(f"MOCK.nv.lines[{placed[0][4]}]") or "") if placed else ""
        OFFS = "dyn:0:f=-3;text:960:pizz.=2.5;"
        f1, f2, f0 = lift_lines(False, OFFS), lift_lines(True, OFFS), lift_lines(False, "")
        dyn_y = lambda line: [float(l.split()[6]) for l in line.split("\n") if l.startswith("E Leland_Text")][:1]
        check("...markings moved up or down by hand (a dynamic, technique text) drawn by the core as by Lua (F59)",
              f1[0] is None and f2[0] is None and f1[1] == f2[1] and f1[1] != f0[1] and dyn_y(f0[1]) and dyn_y(f1[1])
              and abs(dyn_y(f0[1])[0] - dyn_y(f1[1])[0] - 3 * 1.75) < 0.1,
              (f1[0], f2[0], f1[1] == f2[1], f1[1] != f0[1], dyn_y(f0[1]), dyn_y(f1[1])))
        # a beam's ends and a flag's stem moved by hand (F63): drawn by the core as by Lua, its beam's
        # anchors (what the editor drags) the same
        BMS = """
local notes = {}
for b = 0, 11 do
  for k = 0, 3 do notes[#notes + 1] = { b * 3840 + k * 480, b * 3840 + (k + 1) * 480, 72 + k * 2, false } end
  notes[#notes + 1] = { b * 3840 + 1920, b * 3840 + 2400, 77, false }
end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 48, notes = notes, ccs = {} } } } }, {})
MOCK.ext["ScoreEditor/page"] = "1"; MOCK.ext["ScoreEditor/no_smooth"] = "1"
MOCK.tracks[1].ext = { ["P_EXT:ScoreEditor.marks_dy"] = "OFFS" }
MOCK.native_view()
"""
        def beam_lines(core, offs):
            was = os.environ.get("SCORE_CORE")
            os.environ["SCORE_CORE"] = "1" if core else "0"
            try:
                lua, _, err = run(BMS.replace("OFFS", offs), frames=10, events={8: (
                    'for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                    'if n == "st" then MOCK.ST = v end end')})
            finally:
                os.environ["SCORE_CORE"] = was or ""
            placed = [l.split() for l in str(lua.eval("MOCK.nv.scene") or "").split("\n") if l.startswith("I ")]
            line = str(lua.eval(f"MOCK.nv.lines[{placed[0][4]}]") or "") if placed else ""
            anchors = to_py(lua.eval('(function() local o = {} for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, '
                                     '{ kinds = { beam = true, flag = true } })) do o[#o + 1] = { m.kind, m.tick, m.anchors[2] } end '
                                     'return o end)()')) or []
            return err, line, [(k, t, round(y, 3)) for k, t, y in anchors[:4]]
        BOFFS = "beam:0:1.1=-2;beam:0:1.2=1;stem:1920:1=-1.5;"
        q1, q2, q0 = beam_lines(False, BOFFS), beam_lines(True, BOFFS), beam_lines(False, "")
        check("...a beam's ends and a flag's stem moved by hand drawn by the core as by Lua, the anchors the editor drags "
              "the same (F63)",
              q1[0] is None and q2[0] is None and q1[1] == q2[1] and q1[1] != q0[1] and q1[2] == q2[2] and len(q1[2]) >= 2
              and q1[2] != q0[2],
              (q1[0], q2[0], q1[1] == q2[1], q1[1] != q0[1], q1[2], q2[2], q0[2]))
        # an articulation flipped by hand (F66, "a" in the take's notation flags): the staccato on the
        # stem's side, drawn by the core as by Lua
        AF = NV + ('MOCK.tracks[1].items[1].ccs = { {0, 15, 3, 0} }\n'
                   'MOCK.tracks[1].items[1].take.ext = MOCK.tracks[1].items[1].take.ext or {}\n'
                   'MOCK.tracks[1].items[1].take.ext["P_EXT:ScoreEditor.notation"] = "LOOK"\n')
        def flip_lines(core, look):
            was = os.environ.get("SCORE_CORE")
            os.environ["SCORE_CORE"] = "1" if core else "0"
            try:
                lua, _, err = run(AF.replace("LOOK", look), frames=10)
            finally:
                os.environ["SCORE_CORE"] = was or ""
            placed = [l.split() for l in str(lua.eval("MOCK.nv.scene") or "").split("\n") if l.startswith("I ")]
            return err, str(lua.eval(f"MOCK.nv.lines[{placed[0][4]}]") or "") if placed else ""
        a1, a2, a0 = flip_lines(False, "0:a"), flip_lines(True, "0:a"), flip_lines(False, "")
        check("...an articulation flipped by hand drawn by the core as by Lua (F66)",
              a1[0] is None and a2[0] is None and a1[1] == a2[1] and a1[1] != a0[1],
              (a1[0], a2[0], a1[1] == a2[1], a1[1] != a0[1]))
        # let ring (F65, the editor's CC103): "let ring" where it starts, "ord." where it stops, drawn by
        # the core as by Lua
        RG = NV + 'MOCK.tracks[1].items[1].ccs = { {0, 103, 1, 0}, {7680, 103, 0, 0} }\n'
        def ring_lines(core):
            was = os.environ.get("SCORE_CORE")
            os.environ["SCORE_CORE"] = "1" if core else "0"
            try:
                lua, _, err = run(RG, frames=10)
            finally:
                os.environ["SCORE_CORE"] = was or ""
            placed = [l.split() for l in str(lua.eval("MOCK.nv.scene") or "").split("\n") if l.startswith("I ")]
            return err, str(lua.eval(f"MOCK.nv.lines[{placed[0][4]}]") or "") if placed else ""
        r1, r2 = ring_lines(False), ring_lines(True)
        said = lambda line: [bytes.fromhex(l.split()[-1]).decode() for l in line.split("\n")
                             if l.startswith("T ") and l.split()[-1] in ("6c65742072696e67", "6f72642e")]
        check("...let ring and its end drawn by the core as by Lua (F65)",
              r1[0] is None and r2[0] is None and r1[1] == r2[1] and said(r1[1]) == ["let ring", "ord."],
              (r1[0], r2[0], r1[1] == r2[1], said(r1[1]), said(r2[1])))
        # room by hand above a staff whose staff above is hidden on the line (B44: more, then less),
        # laid out by the core as by Lua
        UND = """
local Q = 960
local fl, cl = {}, {}
for i = 0, 47 do fl[#fl + 1] = { i * Q, (i + 1) * Q, 72 + i % 5, false }; cl[#cl + 1] = { i * Q, (i + 1) * Q, 67 + i % 5, false } end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 48, notes = fl, ccs = {} } } },
             { name = "Oboe", items = { { pos = 0, len = 48, notes = { {40 * Q, 41 * Q, 72, false} }, ccs = {} } } },
             { name = "Clarinet", items = { { pos = 0, len = 48, notes = cl, ccs = {} } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"
MOCK.projext["ScoreEditor/hide_staves"] = "0:{guid-2}:0"
MOCK.native_view()
"""
        def und_lines(core, gaps):
            was = os.environ.get("SCORE_CORE")
            os.environ["SCORE_CORE"] = "1" if core else "0"
            try:
                lua, _, err = run(UND + f'MOCK.projext["ScoreEditor/line_gaps"] = "{gaps}"\n', frames=10)
            finally:
                os.environ["SCORE_CORE"] = was or ""
            placed = [l.split() for l in str(lua.eval("MOCK.nv.scene") or "").split("\n") if l.startswith("I ")]
            return err, str(lua.eval(f"MOCK.nv.lines[{placed[0][4]}]") or "") if placed else "", [pl[1:4] for pl in placed]
        u0 = und_lines(False, "")
        same = []
        for g in ("0:{guid-3}:0=2;", "0:{guid-3}:0=-3;"):
            ul, uc = und_lines(False, g), und_lines(True, g)
            same.append(ul[0] is None and uc[0] is None and ul[1] == uc[1] and ul[2] == uc[2] and ul[1] != u0[1])
        check("...room by hand above a staff whose staff above is hidden (more, less) laid out by the core as by Lua (B44)",
              all(same), same)
        # the first line hiding the flute (page mode): the paper over what's before its start as tall
        # as the line is drawn, not the whole score (B47: white spilling under the page), and the
        # score's own start (its system barline) from the first staff it shows (B48: from the hidden
        # flute's, not drawn); the core as Lua
        TOPH = """
local Q = 960
local fl, ob, cl = {}, {}, {}
for i = 0, 47 do fl[#fl + 1] = { i * Q, (i + 1) * Q, 72 + i % 5, false }; ob[#ob + 1] = { i * Q, (i + 1) * Q, 69 + i % 5, false }
  cl[#cl + 1] = { i * Q, (i + 1) * Q, 67 + i % 5, false } end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 48, notes = { {40 * Q, 41 * Q, 72, false} }, ccs = {} } } },
             { name = "Oboe", items = { { pos = 0, len = 48, notes = ob, ccs = {} } } },
             { name = "Clarinet", items = { { pos = 0, len = 48, notes = cl, ccs = {} } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"
MOCK.projext["ScoreEditor/hide_staves"] = "HIDE"
MOCK.native_view()
"""
        # (the core's line: its staff lines, its system barline)
        def first_line(hide):
            lua, _, err = run(TOPH.replace("HIDE", hide), frames=10)
            placed = [l.split() for l in str(lua.eval("MOCK.nv.scene") or "").split("\n") if l.startswith("I ")]
            line = str(lua.eval(f"MOCK.nv.lines[{placed[0][4]}]") or "") if placed else ""
            rs = [[float(v) for v in l.split()[1:5]] for l in line.split("\n") if l.startswith("R ")]
            ys = sorted({r[1] for r in rs if r[2] > 50 and r[3] < 0.5})
            tall = [r for r in rs if r[3] > 3 and r[2] < 1]
            bar = min(tall, key=lambda r: r[0]) if tall else None
            return err, ys, bar
        hid, whole = first_line("0:{guid-1}:0"), first_line("")
        def spans(r):                               # (its system barline from its first staff's top to its last's bottom)
            return r[2] is not None and len(r[1]) >= 10 and abs(r[2][1] - r[1][0]) < 0.3 and abs(r[2][1] + r[2][3] - r[1][-1]) < 0.3
        check("...the first line hiding the flute: its system barline from the oboe (B48)",
              hid[0] is None and whole[0] is None and len(hid[1]) == 10 and len(whole[1]) == 15 and spans(hid) and spans(whole),
              (hid[0], len(hid[1]), len(whole[1]), hid[2], whole[2], hid[1][:1], hid[1][-1:]))
        # 6/8 as two beats of three (B50): an 8th on each beat, its rests by 8ths both times; a quarter
        # and a 16th from the second 8th; drawn by the core as by Lua
        SIXR = """
local Q = 960
MOCK.markers = { { time = 0, bpm = 120, num = 6, den = 8 } }
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 6, notes = {
  { 0, Q // 2, 72, false }, { 3 * Q // 2, 2 * Q, 74, false }, { 7 * Q // 2, 9 * Q // 2 + Q // 4, 76, false } }, ccs = {} } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"
MOCK.native_view()
"""
        def six_lines(core):
            was = os.environ.get("SCORE_CORE")
            os.environ["SCORE_CORE"] = "1" if core else "0"
            try:
                lua, _, err = run(SIXR, frames=10)
            finally:
                os.environ["SCORE_CORE"] = was or ""
            placed = [l.split() for l in str(lua.eval("MOCK.nv.scene") or "").split("\n") if l.startswith("I ")]
            return err, str(lua.eval(f"MOCK.nv.lines[{placed[0][4]}]") or "") if placed else ""
        x1, x2 = six_lines(False), six_lines(True)
        check("...6/8 as two beats of three (rests by 8ths on both beats, a quarter on the second 8th) drawn by the core "
              "as by Lua (B50)", x1[0] is None and x2[0] is None and x1[1] != "" and x1[1] == x2[1], (x1[0], x2[0], x1[1] == x2[1]))
        # a bar of two voices: each one's articulations on its stem's side (B52), drawn by the core as
        # by Lua
        TWA = """
local Q = 960
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 8, notes = {
  { 0, 2 * Q, 72, false }, { 2 * Q, 4 * Q, 76, false },
  { 0, Q, 69, false, 90, 1 }, { Q, 2 * Q, 67, false, 90, 1 }, { 2 * Q, 4 * Q, 65, false, 90, 1 } },
  ccs = { {0, 15, 3, 0}, {959, 15, 0, 0}, {0, 15, 2, 0, 1}, {959, 15, 0, 0, 1} } } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"
MOCK.native_view()
"""
        def twa_lines(core):
            was = os.environ.get("SCORE_CORE")
            os.environ["SCORE_CORE"] = "1" if core else "0"
            try:
                lua, _, err = run(TWA, frames=10)
            finally:
                os.environ["SCORE_CORE"] = was or ""
            placed = [l.split() for l in str(lua.eval("MOCK.nv.scene") or "").split("\n") if l.startswith("I ")]
            return err, str(lua.eval(f"MOCK.nv.lines[{placed[0][4]}]") or "") if placed else ""
        y1, y2 = twa_lines(False), twa_lines(True)
        check("...a bar of two voices, each one's articulations on its stem's side, drawn by the core as by Lua (B52)",
              y1[0] is None and y2[0] is None and y1[1] != "" and y1[1] == y2[1], (y1[0], y2[0], y1[1] == y2[1]))
        # bar numbers at the start of each line only, moved up a space and a half (F67): drawn by the
        # core as by Lua, the same ones clickable
        BNS = """
local Q = 960
local fl = {}
for i = 0, 95 do fl[#fl + 1] = { i * Q, (i + 1) * Q, 72 + i % 5, false } end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 96, notes = fl, ccs = {} } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"
MOCK.projext["ScoreEditor/bar_numbers"] = "MODE"; MOCK.projext["ScoreEditor/bar_numbers_dy"] = "-1.5"
MOCK.native_view()
"""
        def bn_lines(core, mode):
            was = os.environ.get("SCORE_CORE")
            os.environ["SCORE_CORE"] = "1" if core else "0"
            try:
                lua, _, err = run(BNS.replace("MODE", mode), frames=10, events={8: (
                    'for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                    'if n == "st" then MOCK.ST = v end end')})
            finally:
                os.environ["SCORE_CORE"] = was or ""
            placed = [l.split() for l in str(lua.eval("MOCK.nv.scene") or "").split("\n") if l.startswith("I ")]
            lines = [str(lua.eval(f"MOCK.nv.lines[{pl[4]}]") or "") for pl in placed]
            nums = to_py(lua.eval("""(function() local o = {}
                for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, { kinds = { barnum = true } })) do
                  o[#o + 1] = m.name .. "@" .. string.format("%.2f", m.y1) end
                table.sort(o) return o end)()""")) or []
            return err, lines, nums
        n1, n2, n0 = bn_lines(False, "system"), bn_lines(True, "system"), bn_lines(False, "")
        check("...bar numbers at the start of each line only, moved up: drawn by the core as by Lua, the same ones "
              "clickable (F67)",
              n1[0] is None and n2[0] is None and n1[1] and n1[1] == n2[1] and n1[2] == n2[2] and 0 < len(n1[2]) < len(n0[2]),
              (n1[0], n2[0], n1[1] == n2[1], n1[2], n2[2], len(n0[2])))
        # a slur from a cross-staff note (B54), the room between the hands made larger by hand on the
        # line: drawn by the core as by Lua
        SLC = """
local Q = 960
local rh, lh = {}, {}
for b = 0, 11 do
  for k, p in ipairs({ 55, 60, 64, 67 }) do rh[#rh + 1] = { b * 4 * Q + (k - 1) * 240, b * 4 * Q + k * 240, p, false } end
  rh[#rh + 1] = { b * 4 * Q + Q, (b + 1) * 4 * Q, 72, false }; lh[#lh + 1] = { b * 4 * Q + Q, (b + 1) * 4 * Q, 48, false }
end
MOCK.setup({ { name = "Piano" }, { name = "R.H.", parent = 1, items = { { pos = 0, len = 48, notes = rh, ccs = { {0, 19, 127, 0}, {719, 19, 0, 0} } } } },
             { name = "L.H.", parent = 1, items = { { pos = 0, len = 48, notes = lh, ccs = {} } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"
MOCK.tracks[2].items[1].take.ext = { ["P_EXT:ScoreEditor.cross"] = "0:1 240:1" }
MOCK.projext["ScoreEditor/line_gaps"] = "GAPS"
MOCK.native_view()
"""
        def slc_lines(core, gaps):
            was = os.environ.get("SCORE_CORE")
            os.environ["SCORE_CORE"] = "1" if core else "0"
            try:
                lua, _, err = run(SLC.replace("GAPS", gaps), frames=10)
            finally:
                os.environ["SCORE_CORE"] = was or ""
            placed = [l.split() for l in str(lua.eval("MOCK.nv.scene") or "").split("\n") if l.startswith("I ")]
            return err, str(lua.eval(f"MOCK.nv.lines[{placed[0][4]}]") or "") if placed else ""
        g1, g2, g0 = slc_lines(False, "0:{guid-3}:0=3;"), slc_lines(True, "0:{guid-3}:0=3;"), slc_lines(False, "")
        check("...a slur from a cross-staff note, more room between the hands: drawn by the core as by Lua (B54)",
              g1[0] is None and g2[0] is None and g1[1] != "" and g1[1] == g2[1] and g1[1] != g0[1], (g1[0], g2[0], g1[1] == g2[1]))
        # slurs and ties across a line break, arched above and below the staves (high and low notes):
        # on the next line, nothing of them before its bars start, over its names and header (B60:
        # the paper there covers only the staves); the core as Lua
        SPL = """
local Q = 960
local fl, vc, ccs = {}, {}, {}
for b = 0, 23 do
  local s = b * 4 * Q
  fl[#fl + 1] = { s + Q, s + 3 * Q, 89, false }; fl[#fl + 1] = { s + 3 * Q, s + 5 * Q, 93, false }
  vc[#vc + 1] = { s + Q, s + 3 * Q, 36, false }; vc[#vc + 1] = { s + 3 * Q, s + 5 * Q, 33, false }
  if b % 2 == 0 then ccs[#ccs + 1] = { s + 2 * Q, 19, 127, 0 }; ccs[#ccs + 1] = { s + 7 * Q - 1, 19, 0, 0 } end
end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 96, notes = fl, ccs = ccs } } },
             { name = "Violoncello", items = { { pos = 0, len = 96, notes = vc, ccs = ccs } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"
MOCK.native_view()
"""
        def spl_lines(core):
            was = os.environ.get("SCORE_CORE")
            os.environ["SCORE_CORE"] = "1" if core else "0"
            try:
                lua, _, err = run(SPL, frames=10)
            finally:
                os.environ["SCORE_CORE"] = was or ""
            placed = [l.split() for l in str(lua.eval("MOCK.nv.scene") or "").split("\n") if l.startswith("I ")]
            lines = [str(lua.eval(f"MOCK.nv.lines[{pl[4]}]") or "") for pl in placed]
            curves = early = 0                              # (the curves: slurs and ties, the only shapes here)
            for text in lines[1:]:
                start, white, lefts = None, False, []
                for l in text.split("\n"):
                    p_ = l.split()
                    if p_ and p_[0] == "C":
                        white = p_[1:4] == ["1.000", "1.000", "1.000"]
                    elif p_ and p_[0] == "R" and white and start is None and float(p_[1]) == 0:
                        start = float(p_[3])               # (the paper over its names and header, drawn after the score)
                    elif p_ and p_[0] == "G" and not white:
                        lefts.append(min(float(v) for v in p_[2:2 + 2 * int(p_[1]):2]))
                curves += len(lefts)
                early += sum(x < start - 1e-3 for x in lefts) if start is not None else len(lefts) + 1000
            return err, lines, curves, early
        sp1, sp2 = spl_lines(False), spl_lines(True)
        check("...slurs and ties across a line break: nothing of them before the next line's bars start, over its "
              "header (B60); drawn by the core as by Lua",
              sp1[0] is None and sp2[0] is None and len(sp1[1]) > 1 and sp1[2] > 0 and sp1[3] == 0 and sp1[1] == sp2[1],
              (sp1[0], sp2[0], len(sp1[1]), sp1[2], sp1[3], sp2[3], sp1[1] == sp2[1]))
        # how close a page line may come to the one before (B59: where their notes meet), worked out
        # from the core's drawings (the core's alone since docs/HOSTS.md phase 6 step 23)
        LCF = """
local Q = 960
local fl = {}
for i = 0, 95 do fl[#fl + 1] = { i * Q, (i + 1) * Q, 64 + (i * 3) % 17, false } end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 96, notes = fl, ccs = {} } } } }, {})
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"
MOCK.native_view()
"""
        def room_min(core):
            was = os.environ.get("SCORE_CORE")
            os.environ["SCORE_CORE"] = "1" if core else "0"
            try:
                lua, _, err = run(LCF, frames=10, events={8: (
                    'for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                    'if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end; '
                    'MOCK.RM = load(reaper.ScoreCore_Spacing("{\\"k\\":2}"))()')})
            finally:
                os.environ["SCORE_CORE"] = was or ""
            return err, lua.eval("MOCK.RM")
        r2 = room_min(True)
        check("...how close a page line may come to the one before (where their notes meet), from the core's drawings "
              "(B59)", r2[0] is None and r2[1] is not None and r2[1] < -1.5, r2)
        check("...lyrics (a hyphen, an extender) drawn by the core as by Lua (F27)",
              l1[0] is None and l2[0] is None and l1[1] == l2[1] and words(l1[1]) == ["Hel", "lo", "world"],
              (l1[0], l2[0], l1[1] == l2[1], sum(a != b for a, b in zip(l1[1][0].split("\n"), l2[1][0].split("\n"))), words(l1[1])))
    else:
        print("     (the native core not checked: no " + str(DLL) + ")")

    lua, mock, err = run(ORCH, frames=6)
    print("FAILS:", fails)
    sys.exit(1 if fails else 0)


if __name__ == "__main__":
    main()
