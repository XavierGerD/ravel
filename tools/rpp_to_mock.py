"""A REAPER project as the fake REAPER's setup (tests/mock_reaper.lua), to measure or debug the
Score Editor on a real score: tracks (names, folders, Sample Player's settings, an
instrument), their items (position, length, mute; MIDI notes and CCs at 960 ppq from the item's
start, the take's start offset taken off), the Score Editor's data on takes and tracks (P_EXT,
also long values kept as BIN), on the master track (its layout_state: the layout as last edited),
the project's (ProjExtState) and the tempo map.

usage: python tools/rpp_to_mock.py <project.rpp> > setup.lua      (or import: lua_setup(path))
"""
import base64
import re
import sys
from pathlib import Path


def lua_str(s):
    return "[==[" + s + "]==]"


def parse(path):
    lines = Path(path).read_text(encoding="utf-8", errors="replace").splitlines()
    tracks, stack = [], []
    tr = item = None
    ext_target = None                 # the dict an <EXT> block's lines go to
    bin_key, bin_parts, bin_target = None, None, None
    js_next = False
    markers, projext, tempo = [], {}, (120.0, 4, 4)
    master_ext = {}                   # the master track's P_EXT (the layout's undo mirror, score_core's history.rs)
    ev_tick, on = 0, {}
    for raw in lines:
        t = raw.strip()
        if bin_parts is not None and t != ">":
            bin_parts.append(t)
            continue
        if t.startswith("<"):
            kind = t[1:].split()[0]
            stack.append(kind)
            if kind == "TRACK":
                tr = {"name": "", "isbus": (0, 0), "ext": {}, "fx": [], "instrument": False, "items": [],
                      "guid": (t.split()[1:2] or [None])[0]}     # (what staves are known by: hidden staves, line gaps)
                tracks.append(tr)
            elif kind == "ITEM" and tr is not None:
                item = {"pos": 0.0, "len": 0.0, "mute": 0, "loop": 0, "soffs_qn": 0.0, "ppq": 960, "midi": False,
                        "notes": [], "ccs": [], "ext": {}}
                tr["items"].append(item)
                ev_tick, on = 0, {}
            elif kind == "SOURCE" and item is not None:
                item["midi"] = t.split()[1:2] == ["MIDI"]
            elif kind == "EXT":
                ext_target = item["ext"] if item is not None else (tr["ext"] if tr is not None and len(stack) == 3 else None)
            elif kind == "EXT_MASTER" and tr is None:
                ext_target = master_ext
            elif kind == "BIN" and stack[-2:-1] in (["EXT"], ["EXT_MASTER"]):
                bin_key, bin_parts, bin_target = t.split()[1], [], ext_target
            elif kind == "BIN" and len(stack) >= 3 and stack[-3] == "EXTSTATE":   # (a long ProjExtState value)
                bin_key, bin_parts, bin_target = stack[-2].lower() + "/" + t.split()[1].lower(), [], projext
            elif kind == "JS" and tr is not None and "Sample Player" in t:
                js_next = True
            elif kind == "VST" and tr is not None and ("VSTi" in t or "VST3i" in t):
                tr["instrument"] = True
            elif kind == "EXTSTATE":
                pass
            continue
        if t == ">":
            kind = stack.pop() if stack else None
            if kind == "BIN" and bin_parts is not None:
                raw_val = base64.b64decode("".join(bin_parts)).decode("utf-8", "replace").rstrip("\x00")
                if bin_target is not None:
                    bin_target[bin_key] = raw_val
                bin_parts = None
            elif kind == "ITEM":
                item = None
            elif kind in ("EXT", "EXT_MASTER"):
                ext_target = None
            continue
        if js_next and tr is not None:
            vals = [None if v == "-" else float(v) for v in t.split()]
            tr["fx"].append({"ident": "JS: Sample/Sample Player.jsfx",
                             "params": {i: v for i, v in enumerate(vals) if v is not None}})
            js_next = False
            continue
        top = stack[-1] if stack else None
        if top in ("EXT", "EXT_MASTER") and ext_target is not None:
            m = re.match(r'^(\S+)\s+(.*)$', t)
            if m:
                v = m.group(2)
                if len(v) >= 2 and v[0] == '"' and v[-1] == '"':
                    v = v[1:-1]
                ext_target[m.group(1)] = v
            continue
        if top == "TRACK" and tr is not None:
            if t.startswith("NAME "):
                tr["name"] = t[5:].strip().strip('"')
            elif t.startswith("ISBUS "):
                a, b = t.split()[1:3]
                tr["isbus"] = (int(a), int(b))
            continue
        if top == "ITEM" and item is not None:
            parts = t.split()
            if parts[0] == "POSITION": item["pos"] = float(parts[1])
            elif parts[0] == "LENGTH": item["len"] = float(parts[1])
            elif parts[0] == "MUTE": item["mute"] = int(float(parts[1]))
            elif parts[0] == "LOOP": item["loop"] = int(parts[1])
            elif parts[0] == "SOFFS" and len(parts) > 2: item["soffs_qn"] = float(parts[2])
            continue
        if top == "SOURCE" and item is not None and item["midi"]:
            parts = t.split()
            if parts[0] == "HASDATA" and len(parts) > 2:
                item["ppq"] = int(parts[2])
            elif parts[0] in ("E", "e", "Em", "em") and len(parts) >= 5:
                ev_tick += int(parts[1])
                st, d1, d2 = int(parts[2], 16), int(parts[3], 16), int(parts[4], 16)
                kind, ch = st & 0xF0, st & 0x0F
                if kind == 0x90 and d2 > 0:
                    on.setdefault((ch, d1), []).append((ev_tick, d2))
                elif kind == 0x80 or (kind == 0x90 and d2 == 0):
                    if on.get((ch, d1)):
                        s0, v = on[(ch, d1)].pop(0)
                        item["notes"].append((s0, ev_tick, d1, v, ch))
                elif kind == 0xB0:
                    item["ccs"].append((ev_tick, d1, d2, ch, 0))
            elif parts[0] == "ENV" and len(parts) >= 2 and item["ccs"]:
                t0, d1, d2, ch, _ = item["ccs"][-1]                 # (the shape of the CC event before it)
                item["ccs"][-1] = (t0, d1, d2, ch, int(float(parts[1])))
            elif parts[0] in ("X", "x") and len(parts) >= 2:
                ev_tick += int(parts[1])
            continue
        if top == "TEMPOENVEX" and t.startswith("PT "):
            p = t.split()
            m = {"time": float(p[1]), "bpm": float(p[2]), "lin": len(p) > 3 and p[3] == "0"}
            if len(p) > 4 and int(p[4]) != 0:
                sig = int(p[4])
                m["num"], m["den"] = sig & 0xFFFF, sig >> 16
            markers.append(m)
            continue
        if top == "REAPER_PROJECT" and t.startswith("TEMPO "):
            p = t.split()
            tempo = (float(p[1]), int(p[2]), int(p[3]))
            continue
        if len(stack) >= 2 and stack[-2] == "EXTSTATE":
            m = re.match(r'^(\S+)\s+(.*)$', t)
            if m:
                projext[stack[-1].lower() + "/" + m.group(1).lower()] = m.group(2).strip('"')
    return tracks, markers, projext, tempo, master_ext


def lua_setup(path, offsets=False):
    """offsets: each take's start offset kept as it is (the mock's item.soffs, QN) with its MIDI at
    the PPQ it has, notes before the item's start too, instead of taken off (the Score Editor's take
    data, keyed by PPQ, then still matches its notes)"""
    tracks, markers, projext, tempo, master_ext = parse(path)
    out = ["local tracks = {}"]
    folders = []                                  # open folder track indices
    for i, tr in enumerate(tracks, 1):
        parent = folders[-1] if folders else None
        items = []
        for it in tr["items"]:
            if not it["midi"]:
                continue
            k = 960 / it["ppq"]
            off = 0 if offsets else it["soffs_qn"] * 960
            notes = [f"{{{round(s * k - off)},{round(e * k - off)},{p},false,{v},{c}}}" for s, e, p, v, c in it["notes"]
                     if 0 <= s * k - off]
            ccs = [f"{{{round(t * k - off)},{cc},{v},{sh},{c}}}" for t, cc, v, c, sh in it["ccs"] if 0 <= t * k - off]
            ext = ", ".join(f"[ {lua_str('P_EXT:' + key)} ] = {lua_str(v)}" for key, v in it["ext"].items())
            soffs = f"soffs = {it['soffs_qn']!r}, " if offsets and it["soffs_qn"] else ""
            items.append(f"{{ pos = {it['pos']!r}, len = {it['len']!r}, loop = {it['loop']}, mute = {it['mute']}, {soffs}"
                         f"notes = {{{','.join(notes)}}}, ccs = {{{','.join(ccs)}}}, ext = {{{ext}}} }}")
        fx = ", ".join("{ ident = " + lua_str(f["ident"]) + ", params = {" +
                       ", ".join(f"[{i2}] = {v!r}" for i2, v in f["params"].items()) + "} }" for f in tr["fx"])
        text = ", ".join(f"[ {lua_str('P_EXT:' + key)} ] = {lua_str(v)}" for key, v in tr["ext"].items())
        if tr.get("guid"):
            out.append(f"local guid_{i} = {lua_str(tr['guid'])}")
        out.append(f"tracks[{i}] = {{ name = {lua_str(tr['name'])}, parent = {parent or 'nil'}, fx = {{{fx}}}, "
                   f"instrument = {0 if tr['instrument'] else -1}, track_ext = {{{text}}}, items = {{{', '.join(items)}}} }}")
        a, b = tr["isbus"]
        if a == 1:
            folders.append(i)
        elif a == 2 and b < 0:
            for _ in range(-b):
                if folders: folders.pop()
    out.append("MOCK.setup(tracks, {})")
    for i, tr in enumerate(tracks, 1):
        if tr.get("guid"):
            out.append(f"MOCK.tracks[{i}].guid = guid_{i}")
    out.append("for _, tr in ipairs(MOCK.tracks) do")
    out.append("  for k, v in pairs(tr.track_ext or {}) do tr.ext[k] = v end")
    out.append("  for _, it in ipairs(tr.items or {}) do it.take.ext = it.ext; it.ext = nil; it.B_MUTE = it.mute end")
    out.append("end")
    mk = ", ".join("{ time = %r, bpm = %r%s%s }" % (m["time"], m["bpm"], ", lin = true" if m["lin"] else "",
                   (", num = %d, den = %d" % (m["num"], m["den"])) if "num" in m else "") for m in markers)
    out.append(f"MOCK.markers = {{{mk}}}")
    for key, v in projext.items():
        out.append(f"MOCK.projext[ {lua_str(key.replace('scoreeditor/', 'ScoreEditor/'))} ] = {lua_str(v)}")
    # (the layout as last edited: without it the editor puts back layout_baseline, an older layout)
    ext = ", ".join(f"[ {lua_str('P_EXT:' + key)} ] = {lua_str(v)}" for key, v in master_ext.items())
    out.append(f'MOCK.master = {{ name = "MASTER", ext = {{{ext}}} }}')
    out.append('MOCK.ext["ScoreEditor/no_smooth"] = MOCK.ext["ScoreEditor/no_smooth"] or "0"')
    return "\n".join(out) + "\n"


if __name__ == "__main__":
    sys.stdout.write(lua_setup(sys.argv[1]))
