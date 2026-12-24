"""Read-only health check of the MIDI in a REAPER project: per track and item, the notes, note-ons
that never get a note-off (REAPER draws those to the end of the item: "infinitely long"), notes
longer than `--long` bars, same-pitch overlaps and duplicate note-ons, and the Score Editor's
take data (spellings, written lengths).

usage: python tools/scan_rpp.py <project.rpp> [--long 8] [--detail]
"""
import re
import sys
from pathlib import Path

LONG = 8
if "--long" in sys.argv:
    LONG = float(sys.argv[sys.argv.index("--long") + 1])

lines = Path(sys.argv[1]).read_text(encoding="utf-8", errors="replace").splitlines()

tracks = []           # { name, depth, items: [ { pos, len, ppq, events, ext } ] }
stack = []            # open chunks
cur_track = cur_item = cur_src = None
for raw in lines:
    s = raw.strip()
    if s.startswith("<"):
        kind = s[1:].split()[0]
        stack.append(kind)
        if kind == "TRACK":
            cur_track = {"name": "", "depth": 0, "items": []}
            tracks.append(cur_track)
        elif kind == "ITEM" and cur_track is not None:
            cur_item = {"pos": 0.0, "len": 0.0, "ppq": 960, "events": [], "ext": {}, "pool": None, "soffs": 0.0}
            cur_track["items"].append(cur_item)
        elif kind == "SOURCE" and "MIDI" in s:
            cur_src = True
        continue
    if s == ">":
        kind = stack.pop() if stack else None
        if kind == "SOURCE":
            cur_src = None
        elif kind == "ITEM":
            cur_item = None
        continue
    if not stack:
        continue
    top = stack[-1]
    if top == "TRACK":
        if s.startswith("NAME "):
            cur_track["name"] = s[5:].strip().strip('"')
        elif s.startswith("ISBUS "):
            cur_track["depth"] = int(s.split()[2]) if s.split()[1] == "1" else int(s.split()[2])
    elif top == "ITEM" and cur_item is not None:
        if s.startswith("POSITION "):
            cur_item["pos"] = float(s.split()[1])
        elif s.startswith("LENGTH "):
            cur_item["len"] = float(s.split()[1])
        elif s.startswith("SOFFS "):
            cur_item["soffs"] = float(s.split()[1])
    elif top == "SOURCE" and cur_src and cur_item is not None:
        if s.startswith("HASDATA "):
            cur_item["ppq"] = int(s.split()[2])
        elif s.startswith("POOLEDEVTS "):
            cur_item["pool"] = s.split()[1]
        elif s[:2] in ("E ", "e ") or s[:3] in ("Em ", "em "):
            p = s.split()
            cur_item["events"].append((int(p[1]), [int(x, 16) for x in p[2:5]]))
    elif top == "EXT" and cur_item is not None:
        m = re.match(r'(\S+)\s+(.*)', s)
        if m:
            cur_item["ext"][m.group(1)] = m.group(2)

print(f"{len(tracks)} tracks")
total_bad = 0
for ti, tr in enumerate(tracks):
    for ii, it in enumerate(tr["items"]):
        if not it["events"]:
            continue
        ppq, t = it["ppq"], 0
        open_notes, notes, dup_on, offs_unmatched = {}, [], 0, 0
        for delta, (st, d1, d2) in it["events"]:
            t += delta
            kind, ch = st & 0xF0, st & 0x0F
            if kind == 0x90 and d2 > 0:
                key = (ch, d1)
                if open_notes.get(key):
                    dup_on += 1
                open_notes.setdefault(key, []).append(t)
            elif kind == 0x80 or (kind == 0x90 and d2 == 0):
                key = (ch, d1)
                if open_notes.get(key):
                    s0 = open_notes[key].pop(0)
                    notes.append((s0, t, ch, d1))
                else:
                    offs_unmatched += 1
        end = t
        unended = [(s0, ch, p) for (ch, p), starts in open_notes.items() for s0 in starts]
        bar = 4 * ppq
        long = [n for n in notes if n[1] - n[0] > LONG * bar]
        overl = 0
        by = {}
        for n in sorted(notes):
            k = (n[2], n[3])
            if k in by and by[k] > n[0]:
                overl += 1
            by[k] = max(by.get(k, 0), n[1])
        bad = unended or long or dup_on or offs_unmatched
        if "--detail" in sys.argv:
            lo = sum(1 for n in notes if n[3] < 60)
            print(f"  track {ti} '{tr['name']}' item {ii}: pos {it['pos']:.3f} s, len {it['len']:.3f} s, start offset {it['soffs']:.3f}, "
                  f"pool {it['pool']}, {len(notes)} notes ({lo} below middle C, {len(notes) - lo} from it), source end {end / ppq:.2f} QN")
        total_bad += bool(bad)
        if bad or overl:
            print(f"track {ti} '{tr['name']}' item {ii}: {len(notes)} notes, source end {end / ppq:.2f} QN, "
                  f"note-ons never ended {len(unended)}, notes > {LONG:g} bars {len(long)}, overlapping same-pitch {overl}, "
                  f"note-on while already on {dup_on}, note-offs with no note-on {offs_unmatched}")
            for s0, ch, p in unended[:6]:
                print(f"    never ended: pitch {p} ch {ch + 1} from QN {s0 / ppq:.3f}")
            for n in long[:6]:
                print(f"    long: pitch {n[3]} QN {n[0] / ppq:.3f} - {n[1] / ppq:.3f}")
print("items with problems:", total_bad)
